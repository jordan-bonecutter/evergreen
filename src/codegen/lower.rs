use super::asm::{Asm, Cond, Label, Mem, Reg, Width};
use super::layout::{self, Layout, align_up};
use super::runtime::{SYSCALL_ARGS, syscall};
use super::{Generator, Instance};
use crate::diagnostics::{Diagnostic, Result};
use crate::model::decls::*;
use crate::model::resolve::scope::{GenericInScope, Resolved, Scope};
use crate::model::types::*;
use crate::program::loader::ModuleId;
use crate::source::Span;
use crate::syntax::ast::{self, BinaryOp, Expr, ExprKind, Pattern, Stmt, StmtKind, UnaryOp};

#[derive(Clone, Copy)]
enum Storage {
    Frame(i32),
    Indirect { slot: i32, offset: i32 },
}

struct Local {
    name: String,
    ty: Type,
    storage: Storage,
    moved: bool,
}

const RETURN_SLOT: i32 = -8;
const SELF_SLOT: i32 = 16;

struct Lowering<'g, 'a> {
    generator: &'g mut Generator<'a>,
    module: ModuleId,
    generics: Vec<GenericInScope>,
    bindings: Vec<(ParamId, GenericArg)>,
    self_type: Option<Type>,
    scopes: Vec<Vec<Local>>,
    frame: i32,
    epilogue: Label,
    ret: Type,
}

enum Callee {
    Function { id: FnId, bindings: Vec<(ParamId, GenericArg)>, self_type: Option<Type>, receiver: Option<Expr> },
    Variant(Type, String),
    Alias(Type),
    Builtin(Builtin),
    Uninit,
    IntegerFrom,
}

pub fn lower_function(generator: &mut Generator, instance: &Instance) -> Result<()> {
    let decl = generator.program.fn_decl(instance.id);
    let (outer, module) = match decl.owner {
        Some(Owner::Impl(imp)) => (generator.program.impl_decl(imp).generics.clone(), generator.program.impl_decl(imp).module),
        Some(Owner::Trait(t)) => (generator.program.trait_decl(t).generics.clone(), generator.program.trait_decl(t).module),
        None => (Vec::new(), decl.module),
    };
    let generics = outer.iter().chain(decl.generics.iter()).map(|g| GenericInScope { name: g.name.clone(), id: g.id, kind: g.kind.clone() }).collect();
    let epilogue = generator.asm.label();
    let mut lowering = Lowering { generator, module, generics, bindings: instance.bindings.clone(), self_type: instance.self_type.clone(), scopes: vec![Vec::new()], frame: -16, epilogue, ret: Type::Unit };
    lowering.ret = lowering.subst(&decl.ret);
    lowering.function(instance.id)
}

impl<'g, 'a> Lowering<'g, 'a> {
    fn program(&self) -> &'a Program {
        self.generator.program
    }

    fn layout(&self, ty: &Type) -> Layout {
        layout::layout(&self.generator.types, ty)
    }

    fn subst(&self, ty: &Type) -> Type {
        let ty = match &self.self_type {
            Some(self_type) => ty.substitute_self(self_type),
            None => ty.clone(),
        };
        ty.substitute_params(&self.bindings)
    }

    fn scope(&self) -> Scope<'a> {
        Scope { program: self.generator.program, module: self.module, generics: self.generics.clone(), self_type: self.self_type.clone(), inner_types: Vec::new(), infer_missing: true }
    }

    fn lower_type(&self, ty: &ast::TypeExpr) -> Result<Type> {
        Ok(self.subst(&self.scope().lower_type(ty)?))
    }

    fn alloc(&mut self, layout: Layout) -> i32 {
        let size = align_up(layout.size.max(1), 8) as i32;
        self.frame -= size;
        self.frame
    }

    fn function(&mut self, id: FnId) -> Result<()> {
        let decl = self.program().fn_decl(id);
        let asm = &mut self.generator.asm;
        asm.push(Reg::Rbp);
        asm.mov_rr(Reg::Rbp, Reg::Rsp);
        asm.sub_ri(Reg::Rsp, 0);
        let frame_patch = asm.position() - 4;
        asm.store(Mem::new(Reg::Rbp, RETURN_SLOT), Reg::Rdi, Width::B8);
        let mut offset = SELF_SLOT;
        if decl.receiver != ast::Receiver::None {
            let self_type = self.self_type.clone().expect("method has a self type");
            self.scopes[0].push(Local { name: "self".to_owned(), ty: self_type, storage: Storage::Indirect { slot: SELF_SLOT, offset: 0 }, moved: false });
            offset += 8;
        }
        for param in &decl.params {
            let ty = self.subst(&param.ty);
            let size = self.layout(&ty).padded() as i32;
            self.scopes[0].push(Local { name: param.name.clone(), ty, storage: Storage::Frame(offset), moved: false });
            offset += size.max(8);
        }
        match &decl.body {
            ast::FnBody::Block(block) => {
                let ret = self.subst(&decl.ret);
                let result = self.alloc(self.layout(&ret));
                let tail_type = self.block(block, Some(result))?;
                if !matches!(tail_type, Type::Never) {
                    self.store_result(result, &ret);
                }
            }
            ast::FnBody::Extern(_) => self.intrinsic(id)?,
            ast::FnBody::Abstract => return Err(Diagnostic::new(decl.span, format!("`{}` has no body to compile", decl.name))),
        }
        let asm = &mut self.generator.asm;
        asm.bind(self.epilogue);
        asm.mov_rr(Reg::Rsp, Reg::Rbp);
        asm.pop(Reg::Rbp);
        asm.ret();
        let frame_size = align_up((-self.frame) as u32, 16);
        asm.code[frame_patch..frame_patch + 4].copy_from_slice(&(frame_size as i32).to_le_bytes());
        Ok(())
    }

    fn store_result(&mut self, from: i32, ty: &Type) {
        let size = self.layout(ty).size;
        if size == 0 {
            return;
        }
        let asm = &mut self.generator.asm;
        asm.load(Reg::Rdi, Mem::new(Reg::Rbp, RETURN_SLOT), Width::B8, false);
        asm.lea(Reg::Rsi, Mem::new(Reg::Rbp, from));
        asm.mov_ri(Reg::Rcx, size as i64);
        asm.rep_movsb();
    }

    fn intrinsic(&mut self, id: FnId) -> Result<()> {
        let decl = self.program().fn_decl(id);
        let module_name = self.program().module_path(decl.module);
        if module_name == "std::sys" {
            let (number, slots) = syscall(&decl.name).ok_or_else(|| Diagnostic::new(decl.span, format!("unknown system call `{}`", decl.name)))?;
            let asm = &mut self.generator.asm;
            for (reg, slot) in SYSCALL_ARGS.iter().zip(slots) {
                asm.load(*reg, Mem::new(Reg::Rbp, SELF_SLOT + 8 * *slot as i32), Width::B8, false);
            }
            asm.mov_ri(Reg::Rax, number);
            asm.syscall();
            if !matches!(decl.ret, Type::Unit | Type::Never) {
                asm.load(Reg::Rdi, Mem::new(Reg::Rbp, RETURN_SLOT), Width::B8, false);
                asm.store(Mem::new(Reg::Rdi, 0), Reg::Rax, Width::B8);
            }
            return Ok(());
        }
        let element = decl.generics.first().and_then(|g| self.bindings.iter().find(|(p, _)| *p == g.id)).and_then(|(_, arg)| match arg {
            GenericArg::Type(ty) => Some(ty.clone()),
            GenericArg::Ideal(_) => None,
        });
        let element_size = element.as_ref().map_or(0, |ty| self.layout(ty).size) as i64;
        let asm = &mut self.generator.asm;
        let result = |asm: &mut Asm, value: Reg| {
            asm.load(Reg::Rdi, Mem::new(Reg::Rbp, RETURN_SLOT), Width::B8, false);
            asm.store(Mem::new(Reg::Rdi, 0), value, Width::B8);
        };
        match (module_name.as_str(), decl.name.as_str()) {
            ("std::mem", "load") => {
                asm.load(Reg::Rax, Mem::new(Reg::Rbp, SELF_SLOT), Width::B8, false);
                asm.load(Reg::Rax, Mem::new(Reg::Rax, 0), Width::B8, false);
                result(asm, Reg::Rax);
            }
            ("std::mem", "store") => {
                asm.load(Reg::Rdi, Mem::new(Reg::Rbp, SELF_SLOT), Width::B8, false);
                asm.load(Reg::Rax, Mem::new(Reg::Rbp, SELF_SLOT + 8), Width::B8, false);
                asm.store(Mem::new(Reg::Rdi, 0), Reg::Rax, Width::B8);
            }
            ("std::alloc", "place") => {
                asm.load(Reg::Rdi, Mem::new(Reg::Rbp, SELF_SLOT + 8), Width::B8, false);
                asm.lea(Reg::Rsi, Mem::new(Reg::Rbp, SELF_SLOT + 16));
                asm.mov_ri(Reg::Rcx, element_size);
                asm.rep_movsb();
                asm.load(Reg::Rax, Mem::new(Reg::Rbp, SELF_SLOT + 8), Width::B8, false);
                result(asm, Reg::Rax);
            }
            ("std::alloc", "claim_array") => {
                asm.load(Reg::Rdx, Mem::new(Reg::Rbp, SELF_SLOT + 16), Width::B8, false);
                asm.load(Reg::Rcx, Mem::new(Reg::Rbp, SELF_SLOT + 24), Width::B8, false);
                asm.store(Mem::new(Reg::Rdx, 0), Reg::Rcx, Width::B8);
                asm.load(Reg::Rax, Mem::new(Reg::Rbp, SELF_SLOT + 8), Width::B8, false);
                result(asm, Reg::Rax);
            }
            ("std::alloc", "address") => {
                asm.load(Reg::Rdx, Mem::new(Reg::Rbp, SELF_SLOT + 8), Width::B8, false);
                asm.load(Reg::Rax, Mem::new(Reg::Rdx, 0), Width::B8, false);
                result(asm, Reg::Rax);
            }
            ("std::alloc", "disown") => {
                asm.load(Reg::Rax, Mem::new(Reg::Rbp, SELF_SLOT + 8), Width::B8, false);
                result(asm, Reg::Rax);
            }
            ("std::alloc", "relocate") => {
                asm.load(Reg::Rdx, Mem::new(Reg::Rbp, SELF_SLOT + 8), Width::B8, false);
                asm.load(Reg::Rsi, Mem::new(Reg::Rdx, 0), Width::B8, false);
                asm.load(Reg::Rdi, Mem::new(Reg::Rbp, SELF_SLOT + 24), Width::B8, false);
                asm.mov_rr(Reg::R8, Reg::Rdi);
                let same = asm.label();
                asm.cmp_rr(Reg::Rsi, Reg::Rdi);
                asm.jcc(Cond::Eq, same);
                asm.load(Reg::Rcx, Mem::new(Reg::Rbp, SELF_SLOT + 16), Width::B8, false);
                asm.load(Reg::Rcx, Mem::new(Reg::Rcx, 0), Width::B8, false);
                asm.mov_ri(Reg::Rax, element_size);
                asm.imul_rr(Reg::Rcx, Reg::Rax);
                asm.rep_movsb();
                asm.bind(same);
                asm.load(Reg::Rdx, Mem::new(Reg::Rbp, SELF_SLOT + 8), Width::B8, false);
                asm.store(Mem::new(Reg::Rdx, 0), Reg::R8, Width::B8);
                asm.load(Reg::Rdx, Mem::new(Reg::Rbp, SELF_SLOT + 16), Width::B8, false);
                asm.load(Reg::Rcx, Mem::new(Reg::Rbp, SELF_SLOT + 32), Width::B8, false);
                asm.store(Mem::new(Reg::Rdx, 0), Reg::Rcx, Width::B8);
            }
            _ => return Err(Diagnostic::new(decl.span, format!("no runtime implementation for extern `{}::{}`", module_name, decl.name))),
        }
        Ok(())
    }

    fn lookup(&self, name: &str) -> Option<&Local> {
        self.scopes.iter().rev().flat_map(|scope| scope.iter().rev()).find(|local| local.name == name)
    }

    fn mark_moved(&mut self, name: &str) {
        if let Some(local) = self.scopes.iter_mut().rev().flat_map(|scope| scope.iter_mut().rev()).find(|local| local.name == name) {
            local.moved = true;
        }
    }

    fn note_move(&mut self, expr: &Expr) {
        if let ExprKind::Path(path) = &expr.kind {
            if let [single] = path.segments.as_slice() {
                let Some(local) = self.lookup(&single.name.name) else { return };
                let ty = local.ty.clone();
                if !self.generator.types.copiable(&ty) || matches!(ty, Type::Shared(..)) {
                    self.mark_moved(&single.name.name);
                }
            }
        }
    }

    fn block(&mut self, block: &ast::Block, dest: Option<i32>) -> Result<Type> {
        self.scopes.push(Vec::new());
        let mut diverged = false;
        for stmt in &block.stmts {
            if self.stmt(stmt)? {
                diverged = true;
                break;
            }
        }
        let ty = match (&block.tail, diverged) {
            (_, true) => Type::Never,
            (Some(tail), false) => {
                let ty = self.type_of(tail)?;
                match dest {
                    Some(dest) => self.emit_into(tail, dest, &ty)?,
                    None => self.discard(tail, &ty)?,
                }
                self.note_move(tail);
                ty
            }
            (None, false) => Type::Unit,
        };
        if !diverged {
            self.drop_scope(self.scopes.len() - 1);
        }
        self.scopes.pop();
        Ok(ty)
    }

    fn discard(&mut self, expr: &Expr, ty: &Type) -> Result<()> {
        let temp = self.alloc(self.layout(ty));
        self.emit_into(expr, temp, ty)?;
        if self.needs_drop(ty) && !self.is_place(expr) {
            self.generator.asm.lea(Reg::Rax, Mem::new(Reg::Rbp, temp));
            self.emit_drop(ty);
        }
        Ok(())
    }

    fn is_place(&self, expr: &Expr) -> bool {
        matches!(expr.kind, ExprKind::Path(_) | ExprKind::Field(..) | ExprKind::Index(..) | ExprKind::SelfValue | ExprKind::Unary(UnaryOp::Deref, _))
    }

    fn stmt(&mut self, stmt: &Stmt) -> Result<bool> {
        match &stmt.kind {
            StmtKind::Let { ideal: true, .. } | StmtKind::Fact(_) | StmtKind::Prop { .. } => Ok(false),
            StmtKind::Let { pattern, ty, init, .. } => {
                self.let_stmt(pattern, ty.as_ref(), init)?;
                Ok(false)
            }
            StmtKind::While { condition, body } => {
                let top = self.generator.asm.label();
                let end = self.generator.asm.label();
                self.generator.asm.bind(top);
                self.emit_scalar(condition)?;
                self.generator.asm.test_rr(Reg::Rax, Reg::Rax);
                self.generator.asm.jcc(Cond::Eq, end);
                self.block(body, None)?;
                self.generator.asm.jmp(top);
                self.generator.asm.bind(end);
                Ok(false)
            }
            StmtKind::Return(value) => {
                let ret = self.ret_type();
                if let Some(value) = value {
                    let temp = self.alloc(self.layout(&ret));
                    self.emit_into(value, temp, &ret)?;
                    self.note_move(value);
                    self.store_result(temp, &ret);
                }
                for scope in (0..self.scopes.len()).rev() {
                    self.drop_scope(scope);
                }
                self.generator.asm.jmp(self.epilogue);
                Ok(true)
            }
            StmtKind::Assign { target, value } => {
                self.assign(target, value)?;
                Ok(false)
            }
            StmtKind::Expr { expr, .. } => {
                let ty = self.type_of(expr)?;
                if matches!(ty, Type::Never) {
                    self.emit_scalar(expr)?;
                    return Ok(true);
                }
                self.discard(expr, &ty)?;
                Ok(false)
            }
        }
    }

    fn ret_type(&self) -> Type {
        self.ret.clone()
    }

    fn let_stmt(&mut self, pattern: &Pattern, ty: Option<&ast::TypeExpr>, init: &Expr) -> Result<()> {
        match pattern {
            Pattern::Binding(name) => {
                let ty = match ty {
                    Some(ty) => self.lower_type(ty)?,
                    None => match self.type_of(init)? {
                        Type::Integer => self.machine_named("usize"),
                        other => other,
                    },
                };
                let slot = self.alloc(self.layout(&ty));
                self.emit_into(init, slot, &ty)?;
                self.note_move(init);
                self.scopes.last_mut().unwrap().push(Local { name: name.name.clone(), ty, storage: Storage::Frame(slot), moved: false });
            }
            Pattern::Destructure(names) => {
                let source_type = self.type_of(init)?;
                let (storage, aggregate) = self.place_storage(init, &source_type)?;
                let fields = self.generator.types.struct_fields(&aggregate).ok_or_else(|| Diagnostic::new(init.span, "destructuring needs a struct"))?;
                for name in names {
                    let (offset, field_ty) = layout::field_offset(&self.generator.types, &aggregate, &name.name).ok_or_else(|| Diagnostic::new(name.span, format!("no field `{}`", name.name)))?;
                    let field_storage = match storage {
                        Storage::Frame(disp) => Storage::Frame(disp + offset as i32),
                        Storage::Indirect { slot, offset: base } => Storage::Indirect { slot, offset: base + offset as i32 },
                    };
                    self.scopes.last_mut().unwrap().push(Local { name: name.name.clone(), ty: field_ty, storage: field_storage, moved: false });
                }
                let _ = fields;
                if let ExprKind::Path(path) = &init.kind {
                    self.mark_moved(&path.segments[0].name.name);
                }
                if matches!(init.kind, ExprKind::SelfValue) {
                    self.mark_moved("self");
                }
            }
        }
        Ok(())
    }

    fn place_storage(&mut self, expr: &Expr, ty: &Type) -> Result<(Storage, Type)> {
        match &expr.kind {
            ExprKind::SelfValue => {
                let local = self.lookup("self").ok_or_else(|| Diagnostic::new(expr.span, "no `self`"))?;
                let storage = local.storage;
                let ty = local.ty.clone();
                Ok(self.through_pointer(storage, ty))
            }
            ExprKind::Path(path) if path.segments.len() == 1 => {
                let local = self.lookup(&path.segments[0].name.name).ok_or_else(|| Diagnostic::new(expr.span, "destructuring needs a local"))?;
                let storage = local.storage;
                let ty = local.ty.clone();
                Ok(self.through_pointer(storage, ty))
            }
            _ => {
                let slot = self.alloc(self.layout(ty));
                self.emit_into(expr, slot, ty)?;
                Ok((Storage::Frame(slot), ty.clone()))
            }
        }
    }

    fn through_pointer(&mut self, storage: Storage, ty: Type) -> (Storage, Type) {
        match (&ty, storage) {
            (Type::Ref(_, inner) | Type::Unique(inner, _) | Type::Shared(inner, _), Storage::Frame(disp)) => (Storage::Indirect { slot: disp, offset: 0 }, (**inner).clone()),
            (Type::Ref(_, inner) | Type::Unique(inner, _) | Type::Shared(inner, _), Storage::Indirect { .. }) => {
                let slot = self.alloc(layout::POINTER);
                self.address_of_storage(storage);
                self.generator.asm.load(Reg::Rax, Mem::new(Reg::Rax, 0), Width::B8, false);
                self.generator.asm.store(Mem::new(Reg::Rbp, slot), Reg::Rax, Width::B8);
                (Storage::Indirect { slot, offset: 0 }, (**inner).clone())
            }
            _ => (storage, ty),
        }
    }

    fn address_of_storage(&mut self, storage: Storage) {
        let asm = &mut self.generator.asm;
        match storage {
            Storage::Frame(disp) => asm.lea(Reg::Rax, Mem::new(Reg::Rbp, disp)),
            Storage::Indirect { slot, offset } => {
                asm.load(Reg::Rax, Mem::new(Reg::Rbp, slot), Width::B8, false);
                if offset != 0 {
                    asm.add_ri(Reg::Rax, offset);
                }
            }
        }
    }

    fn assign(&mut self, target: &Expr, value: &Expr) -> Result<()> {
        let ty = self.type_of(target)?;
        let value_type = self.type_of(value)?;
        let stored = if matches!(value_type, Type::Integer) || value_type.has_params() { ty.clone() } else { value_type };
        let size = self.layout(&stored).size;
        if self.is_scalar(&stored) {
            self.emit_scalar(value)?;
            self.generator.asm.push(Reg::Rax);
            self.emit_address(target)?;
            self.generator.asm.pop(Reg::Rcx);
            if let Some(width) = Width::of_size(size) {
                self.generator.asm.store(Mem::new(Reg::Rax, 0), Reg::Rcx, width);
            }
        } else {
            let temp = self.alloc(self.layout(&stored));
            self.emit_into(value, temp, &stored)?;
            self.emit_address(target)?;
            let asm = &mut self.generator.asm;
            asm.mov_rr(Reg::Rdi, Reg::Rax);
            asm.lea(Reg::Rsi, Mem::new(Reg::Rbp, temp));
            asm.mov_ri(Reg::Rcx, size as i64);
            asm.rep_movsb();
        }
        self.note_move(value);
        Ok(())
    }

    fn machine_named(&self, name: &str) -> Type {
        match self.program().prelude.get(name) {
            Some(ItemRef::Type(id)) => Type::Machine(*id),
            _ => Type::Integer,
        }
    }

    fn bool_type(&self) -> Type {
        self.machine_named("bool")
    }

    fn is_scalar(&self, ty: &Type) -> bool {
        match ty {
            Type::Machine(_) | Type::Integer | Type::Null | Type::Ref(..) | Type::Unique(..) | Type::Shared(..) | Type::Fn { .. } | Type::Unit | Type::Never => true,
            Type::Shape(inner) => self.is_scalar(inner),
            Type::Union(members) => members.iter().all(|m| self.is_scalar(m)),
            Type::Named(..) => self.generator.types.underlying(ty).is_some_and(|inner| self.is_scalar(&inner)),
            Type::ArrayHead { .. } | Type::Param(_) | Type::SelfType => false,
        }
    }

    fn scalar_width(&self, ty: &Type) -> Option<(Width, bool)> {
        let size = self.layout(ty).size;
        let signed = self.generator.types.machine(ty).is_some_and(|m| matches!(m.repr, Repr::Integral { signed: true, .. }));
        Width::of_size(size).map(|w| (w, signed))
    }

    fn is_signed(&self, ty: &Type) -> bool {
        self.generator.types.machine(ty).is_some_and(|m| matches!(m.repr, Repr::Integral { signed: true, .. }))
    }

    fn needs_drop(&self, ty: &Type) -> bool {
        match ty {
            Type::Unique(..) => true,
            Type::Shared(..) | Type::ArrayHead { .. } | Type::Union(_) => false,
            Type::Named(..) => !self.generator.types.no_drop(ty),
            _ => false,
        }
    }

    fn global_free(&mut self, pointee: &Type) -> Label {
        let program = self.program();
        let (id, decl) = program
            .fns
            .iter()
            .enumerate()
            .find(|(_, decl)| decl.name == "free" && matches!(decl.owner, Some(Owner::Impl(imp)) if matches!(&program.impl_decl(imp).target, Type::Named(id, _) if program.type_decl(*id).name == "Global")))
            .expect("Global::free");
        let Some(Owner::Impl(imp)) = decl.owner else { unreachable!() };
        let target = program.impl_decl(imp).target.clone();
        let bindings = vec![(decl.generics[0].id, GenericArg::Type(pointee.clone().erase_places()))];
        self.generator.instance(Instance { id: FnId(id as u32), bindings, self_type: Some(target) })
    }

    fn emit_drop(&mut self, ty: &Type) {
        match ty {
            Type::Unique(inner, _) => {
                let asm = &mut self.generator.asm;
                asm.push(Reg::Rax);
                asm.load(Reg::Rax, Mem::new(Reg::Rax, 0), Width::B8, false);
                asm.push(Reg::Rax);
                self.emit_drop(inner);
                let free = self.global_free(inner);
                let asm = &mut self.generator.asm;
                asm.pop(Reg::Rax);
                asm.sub_ri(Reg::Rsp, 32);
                asm.store(Mem::new(Reg::Rsp, 8), Reg::Rax, Width::B8);
                asm.mov_rr(Reg::Rax, Reg::Rsp);
                asm.store(Mem::new(Reg::Rsp, 0), Reg::Rax, Width::B8);
                asm.lea(Reg::Rdi, Mem::new(Reg::Rsp, 16));
                asm.call(free);
                asm.add_ri(Reg::Rsp, 32);
                asm.pop(Reg::Rax);
            }
            Type::Named(..) => {
                if let Some(imp) = self.generator.types.drop_impl(ty) {
                    let decl = self.program().impl_decl(imp);
                    let method = decl.methods.iter().copied().find(|m| self.program().fn_decl(*m).name == "drop").expect("drop method");
                    let mut bindings = Vec::new();
                    self.generator.types.unify(&decl.target, ty, &mut bindings);
                    let label = self.generator.instance(Instance { id: method, bindings, self_type: Some(ty.clone()) });
                    let asm = &mut self.generator.asm;
                    asm.sub_ri(Reg::Rsp, 16);
                    asm.store(Mem::new(Reg::Rsp, 0), Reg::Rax, Width::B8);
                    asm.lea(Reg::Rdi, Mem::new(Reg::Rsp, 8));
                    asm.call(label);
                    asm.add_ri(Reg::Rsp, 16);
                    return;
                }
                if let Some(inner) = self.generator.types.underlying(ty) {
                    return self.emit_drop(&inner);
                }
                if let Some(fields) = self.generator.types.struct_fields(ty) {
                    for (name, field_ty, _) in fields {
                        if !self.needs_drop(&field_ty) {
                            continue;
                        }
                        let (offset, _) = layout::field_offset(&self.generator.types, ty, &name).expect("field");
                        self.generator.asm.push(Reg::Rax);
                        self.generator.asm.add_ri(Reg::Rax, offset as i32);
                        self.emit_drop(&field_ty);
                        self.generator.asm.pop(Reg::Rax);
                    }
                    return;
                }
                if let Some(variants) = self.generator.types.variants(ty) {
                    for (k, (_, payload)) in variants.iter().enumerate() {
                        let Some(payload) = payload else { continue };
                        if !self.needs_drop(payload) {
                            continue;
                        }
                        let skip = self.generator.asm.label();
                        let asm = &mut self.generator.asm;
                        asm.load(Reg::Rcx, Mem::new(Reg::Rax, 0), Width::B8, false);
                        asm.cmp_ri(Reg::Rcx, k as i32);
                        asm.jcc(Cond::Ne, skip);
                        asm.push(Reg::Rax);
                        asm.add_ri(Reg::Rax, layout::payload_offset() as i32);
                        self.emit_drop(payload);
                        self.generator.asm.pop(Reg::Rax);
                        self.generator.asm.bind(skip);
                    }
                }
            }
            _ => {}
        }
    }

    fn drop_scope(&mut self, index: usize) {
        let locals: Vec<(Storage, Type)> = self.scopes[index].iter().rev().filter(|l| !l.moved && l.name != "self").map(|l| (l.storage, l.ty.clone())).collect();
        for (storage, ty) in locals {
            if !self.needs_drop(&ty) {
                continue;
            }
            self.address_of_storage(storage);
            self.emit_drop(&ty);
        }
    }

    fn emit_into(&mut self, expr: &Expr, dest: i32, ty: &Type) -> Result<()> {
        match &expr.kind {
            ExprKind::StructLit { ty: lit_type, fields } => {
                let lit_type = self.lower_type(lit_type)?;
                let lit_type = self.infer_struct(&lit_type, fields)?;
                for (name, init) in fields {
                    let (offset, field_ty) = layout::field_offset(&self.generator.types, &lit_type, &name.name).ok_or_else(|| Diagnostic::new(name.span, format!("no field `{}`", name.name)))?;
                    self.emit_into(init, dest + offset as i32, &field_ty)?;
                    self.note_move(init);
                }
                Ok(())
            }
            ExprKind::Str(text) => {
                let str_type = self.type_of(expr)?;
                let (data, _) = layout::field_offset(&self.generator.types, &str_type, "data").expect("str data");
                let (len, _) = layout::field_offset(&self.generator.types, &str_type, "len").expect("str len");
                let label = self.generator.string(text.as_bytes());
                let asm = &mut self.generator.asm;
                asm.mov_label_address(Reg::Rax, label);
                asm.store(Mem::new(Reg::Rbp, dest + data as i32), Reg::Rax, Width::B8);
                asm.mov_ri(Reg::Rax, text.len() as i64);
                asm.store(Mem::new(Reg::Rbp, dest + len as i32), Reg::Rax, Width::B8);
                Ok(())
            }
            ExprKind::Block(block) => self.block(block, Some(dest)).map(|_| ()),
            ExprKind::Update { body, .. } => self.block(body, Some(dest)).map(|_| ()),
            ExprKind::If { condition, then, otherwise } => self.emit_if(condition, then, otherwise.as_deref(), Some(dest), ty),
            ExprKind::Call { callee, args } => {
                let callee = self.resolve_callee(callee, args)?;
                self.emit_call(callee, args, Some(dest), ty, expr.span)
            }
            ExprKind::MethodCall { receiver, method, generics, args } => {
                let callee = self.resolve_method(receiver, method, generics, args)?;
                self.emit_call(callee, args, Some(dest), ty, expr.span)
            }
            ExprKind::Cast(inner, target) if self.variant_cast(inner, target)?.is_some() => {
                let size = self.layout(ty).size;
                self.emit_address(expr)?;
                self.copy_from_rax(dest, size);
                Ok(())
            }
            _ if self.is_scalar(ty) => {
                self.emit_scalar(expr)?;
                if let Some((width, _)) = self.scalar_width(ty) {
                    self.generator.asm.store(Mem::new(Reg::Rbp, dest), Reg::Rax, width);
                }
                Ok(())
            }
            ExprKind::Path(_) | ExprKind::Field(..) | ExprKind::Index(..) | ExprKind::SelfValue | ExprKind::Unary(UnaryOp::Deref, _) | ExprKind::Cast(..) => {
                let size = self.layout(ty).size;
                self.emit_address(expr)?;
                self.copy_from_rax(dest, size);
                Ok(())
            }
            ExprKind::Associated(..) => Ok(()),
            _ => Err(Diagnostic::new(expr.span, "this expression cannot be compiled into a value")),
        }
    }

    fn copy_from_rax(&mut self, dest: i32, size: u32) {
        if size == 0 {
            return;
        }
        let asm = &mut self.generator.asm;
        asm.mov_rr(Reg::Rsi, Reg::Rax);
        asm.lea(Reg::Rdi, Mem::new(Reg::Rbp, dest));
        asm.mov_ri(Reg::Rcx, size as i64);
        asm.rep_movsb();
    }

    fn infer_variant(&self, ty: &Type, variant: &str, args: &[Expr], expected: Option<&Type>) -> Result<Type> {
        let placeholders = self.generator.types.placeholders_of(ty);
        if placeholders.is_empty() {
            return Ok(ty.clone());
        }
        let mut bindings = Vec::new();
        if let (Some((_, Some(payload))), Some(arg)) = (layout::variant_index(&self.generator.types, ty, variant), args.first()) {
            let actual = match self.type_of(arg)? {
                Type::Integer => self.machine_named("usize"),
                other => other,
            };
            self.generator.types.unify_infer(&payload, &actual, &mut bindings, &placeholders);
        }
        if let Some(expected) = expected {
            let inferred = ty.clone().substitute_params(&bindings);
            self.generator.types.unify_infer(&inferred, expected, &mut bindings, &placeholders);
        }
        Ok(ty.substitute_params(&bindings))
    }

    fn infer_struct(&self, ty: &Type, fields: &[(ast::Ident, Expr)]) -> Result<Type> {
        let Some(pattern_fields) = self.generator.types.struct_fields(ty) else { return Ok(ty.clone()) };
        let mut bindings = Vec::new();
        let placeholders = self.generator.types.placeholders_of(ty);
        for (name, field_ty, _) in &pattern_fields {
            if let Some((_, init)) = fields.iter().find(|(f, _)| f.name == *name) {
                let actual = match self.type_of(init)? {
                    Type::Integer => self.machine_named("usize"),
                    other => other,
                };
                self.generator.types.unify_infer(field_ty, &actual, &mut bindings, &placeholders);
            }
        }
        Ok(ty.substitute_params(&bindings))
    }

    fn emit_if(&mut self, condition: &Expr, then: &ast::Block, otherwise: Option<&Expr>, dest: Option<i32>, ty: &Type) -> Result<()> {
        let else_label = self.generator.asm.label();
        let end = self.generator.asm.label();
        self.emit_scalar(condition)?;
        self.generator.asm.test_rr(Reg::Rax, Reg::Rax);
        self.generator.asm.jcc(Cond::Eq, else_label);
        self.block(then, dest)?;
        self.generator.asm.jmp(end);
        self.generator.asm.bind(else_label);
        if let Some(otherwise) = otherwise {
            match dest {
                Some(dest) => self.emit_into(otherwise, dest, ty)?,
                None => {
                    let other_type = self.type_of(otherwise)?;
                    self.discard(otherwise, &other_type)?;
                }
            }
        }
        self.generator.asm.bind(end);
        Ok(())
    }

    fn emit_scalar(&mut self, expr: &Expr) -> Result<()> {
        let asm = &mut self.generator.asm;
        match &expr.kind {
            ExprKind::Match { .. } => Err(Diagnostic::new(expr.span, "`match` is only supported in propositions for now")),
            ExprKind::Slice { .. } => Err(Diagnostic::new(expr.span, "a slice must be borrowed: write `&a[low..high]`")),
            ExprKind::Integer(value) => {
                let value: i64 = i64::try_from(value).or_else(|_| u64::try_from(value).map(|v| v as i64)).map_err(|_| Diagnostic::new(expr.span, "integer literal does not fit in 64 bits"))?;
                asm.mov_ri(Reg::Rax, value);
                Ok(())
            }
            ExprKind::Bool(value) => {
                asm.mov_ri(Reg::Rax, *value as i64);
                Ok(())
            }
            ExprKind::Unit => Ok(()),
            ExprKind::Path(path) if path.segments.len() == 1 && self.lookup(&path.segments[0].name.name).is_some() => self.load_place(expr),
            ExprKind::SelfValue | ExprKind::Field(..) | ExprKind::Index(..) => self.load_place(expr),
            ExprKind::Path(_) | ExprKind::Associated(..) => self.emit_item_value(expr),
            ExprKind::Unary(UnaryOp::Deref, inner) => {
                let ty = self.type_of(expr)?;
                self.emit_scalar(inner)?;
                if let Some((width, signed)) = self.scalar_width(&ty) {
                    self.generator.asm.load(Reg::Rax, Mem::new(Reg::Rax, 0), width, signed);
                }
                Ok(())
            }
            ExprKind::Unary(UnaryOp::Ref(_), inner) => self.emit_address(inner),
            ExprKind::Unary(UnaryOp::Not, inner) => {
                self.emit_scalar(inner)?;
                self.generator.asm.mov_ri(Reg::Rcx, 1);
                self.generator.asm.xor_rr(Reg::Rax, Reg::Rcx);
                Ok(())
            }
            ExprKind::Unary(UnaryOp::Negate, inner) => {
                self.emit_scalar(inner)?;
                self.generator.asm.neg(Reg::Rax);
                Ok(())
            }
            ExprKind::Binary(op, left, right) => self.emit_binary(*op, left, right),
            ExprKind::Cast(inner, target) => {
                if self.variant_cast(inner, target)?.is_some() {
                    return self.load_place(expr);
                }
                self.emit_scalar(inner)
            }
            ExprKind::Is(subject, path) => {
                let subject_type = self.type_of(subject)?;
                let (index, _) = layout::variant_index(&self.generator.types, &subject_type, &path.segments.last().unwrap().name.name)
                    .ok_or_else(|| Diagnostic::new(path.span, "unknown variant"))?;
                self.emit_address(subject)?;
                let asm = &mut self.generator.asm;
                asm.load(Reg::Rax, Mem::new(Reg::Rax, 0), Width::B8, false);
                asm.cmp_ri(Reg::Rax, index as i32);
                asm.setcc(Cond::Eq, Reg::Rax);
                Ok(())
            }
            ExprKind::Call { .. } | ExprKind::MethodCall { .. } | ExprKind::Block(_) | ExprKind::If { .. } | ExprKind::Update { .. } | ExprKind::Str(_) | ExprKind::StructLit { .. } => {
                let ty = self.type_of(expr)?;
                let temp = self.alloc(self.layout(&ty));
                self.emit_into(expr, temp, &ty)?;
                if let Some((width, signed)) = self.scalar_width(&ty) {
                    self.generator.asm.load(Reg::Rax, Mem::new(Reg::Rbp, temp), width, signed);
                }
                Ok(())
            }
            ExprKind::TypeOf(_) | ExprKind::Old(_) | ExprKind::Plane(_) | ExprKind::Forall { .. } | ExprKind::Type(_) => {
                Err(Diagnostic::new(expr.span, "ideal expressions have no runtime value"))
            }
        }
    }

    fn load_place(&mut self, expr: &Expr) -> Result<()> {
        let ty = self.type_of(expr)?;
        self.emit_address(expr)?;
        if let Some((width, signed)) = self.scalar_width(&ty) {
            self.generator.asm.load(Reg::Rax, Mem::new(Reg::Rax, 0), width, signed);
        }
        Ok(())
    }

    fn emit_item_value(&mut self, expr: &Expr) -> Result<()> {
        let (ty, segment) = match &expr.kind {
            ExprKind::Associated(ty, segments) => (self.lower_type(ty)?, segments.last().cloned()),
            ExprKind::Path(path) => match self.scope().resolve_path(path)? {
                Resolved::Item(ItemRef::Const(id)) => {
                    let decl = self.program().const_decl(id);
                    return self.emit_scalar(&decl.value);
                }
                Resolved::Associated(ty, rest) => (self.subst(&ty), rest.last().cloned()),
                _ => return Err(Diagnostic::new(expr.span, "this path is not a runtime value")),
            },
            _ => unreachable!(),
        };
        let Some(segment) = segment else { return Err(Diagnostic::new(expr.span, "expected an associated item")) };
        let name = segment.name.name.as_str();
        if let Some(machine) = self.generator.types.machine(&ty).cloned() {
            let value = match name {
                "MAX" => machine.max(),
                "MIN" => machine.min(),
                _ => return Err(Diagnostic::new(expr.span, format!("unknown associated value `{name}`"))),
            };
            let value: i64 = i64::try_from(&value).unwrap_or_else(|_| value.iter_u64_digits().next().unwrap_or(0) as i64);
            self.generator.asm.mov_ri(Reg::Rax, value);
            return Ok(());
        }
        if matches!(ty, Type::Null) && name == "null" {
            self.generator.asm.mov_ri(Reg::Rax, 0);
            return Ok(());
        }
        if let Type::Named(id, _) | Type::Machine(id) = &ty {
            for (_, imp) in self.program().impls_of(*id) {
                if let Some(constant) = imp.consts.iter().copied().find(|c| self.program().const_decl(*c).name == name) {
                    let decl = self.program().const_decl(constant);
                    return self.emit_scalar(&decl.value);
                }
            }
        }
        Err(Diagnostic::new(expr.span, format!("`{}` has no runtime value `{name}`", self.program().type_name(&ty))))
    }

    fn emit_binary(&mut self, op: BinaryOp, left: &Expr, right: &Expr) -> Result<()> {
        match op {
            BinaryOp::And | BinaryOp::Or => {
                let end = self.generator.asm.label();
                self.emit_scalar(left)?;
                self.generator.asm.test_rr(Reg::Rax, Reg::Rax);
                self.generator.asm.jcc(if op == BinaryOp::And { Cond::Eq } else { Cond::Ne }, end);
                self.emit_scalar(right)?;
                self.generator.asm.bind(end);
                return Ok(());
            }
            BinaryOp::Implies | BinaryOp::Iff => return Err(Diagnostic::new(left.span, "logical connectives have no runtime value")),
            _ => {}
        }
        let left_type = self.type_of(left)?;
        let right_type = self.type_of(right)?;
        let operand_type = if matches!(left_type, Type::Integer) { right_type } else { left_type };
        let signed = self.is_signed(&operand_type);
        self.emit_scalar(left)?;
        self.generator.asm.push(Reg::Rax);
        self.emit_scalar(right)?;
        let asm = &mut self.generator.asm;
        asm.mov_rr(Reg::Rcx, Reg::Rax);
        asm.pop(Reg::Rax);
        match op {
            BinaryOp::Add => asm.add_rr(Reg::Rax, Reg::Rcx),
            BinaryOp::Sub => asm.sub_rr(Reg::Rax, Reg::Rcx),
            BinaryOp::Mul => asm.imul_rr(Reg::Rax, Reg::Rcx),
            BinaryOp::Div => asm.div_r(Reg::Rcx, signed),
            BinaryOp::Rem => {
                asm.div_r(Reg::Rcx, signed);
                asm.mov_rr(Reg::Rax, Reg::Rdx);
            }
            BinaryOp::Eq | BinaryOp::Ne | BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge => {
                asm.cmp_rr(Reg::Rax, Reg::Rcx);
                let cond = match (op, signed) {
                    (BinaryOp::Eq, _) => Cond::Eq,
                    (BinaryOp::Ne, _) => Cond::Ne,
                    (BinaryOp::Lt, true) => Cond::Lt,
                    (BinaryOp::Le, true) => Cond::Le,
                    (BinaryOp::Gt, true) => Cond::Gt,
                    (BinaryOp::Ge, true) => Cond::Ge,
                    (BinaryOp::Lt, false) => Cond::Below,
                    (BinaryOp::Le, false) => Cond::BelowEq,
                    (BinaryOp::Gt, false) => Cond::Above,
                    (BinaryOp::Ge, false) => Cond::AboveEq,
                    _ => unreachable!("comparison operator"),
                };
                asm.setcc(cond, Reg::Rax);
            }
            BinaryOp::And | BinaryOp::Or | BinaryOp::Implies | BinaryOp::Iff => unreachable!(),
        }
        Ok(())
    }

    fn emit_address(&mut self, expr: &Expr) -> Result<()> {
        match &expr.kind {
            ExprKind::Slice { base, low, .. } => {
                let first = Expr { span: expr.span, kind: ExprKind::Index(base.clone(), low.clone()) };
                self.emit_address(&first)
            }
            ExprKind::SelfValue => {
                let storage = self.lookup("self").ok_or_else(|| Diagnostic::new(expr.span, "no `self` here"))?.storage;
                self.address_of_storage(storage);
                Ok(())
            }
            ExprKind::Path(path) if path.segments.len() == 1 => {
                let name = &path.segments[0].name.name;
                let storage = self.lookup(name).ok_or_else(|| Diagnostic::new(expr.span, format!("`{name}` is not a local")))?.storage;
                self.address_of_storage(storage);
                Ok(())
            }
            ExprKind::Field(base, name) => {
                let base_type = self.type_of(base)?;
                let (aggregate, through_pointer) = self.deref_type(&base_type);
                if through_pointer {
                    self.emit_scalar(base)?;
                } else {
                    self.emit_address(base)?;
                }
                let (offset, _) = layout::field_offset(&self.generator.types, &aggregate, &name.name).ok_or_else(|| Diagnostic::new(name.span, format!("no field `{}` on `{}`", name.name, self.program().type_name(&aggregate))))?;
                if offset != 0 {
                    self.generator.asm.add_ri(Reg::Rax, offset as i32);
                }
                Ok(())
            }
            ExprKind::Index(base, index) => {
                let base_type = self.type_of(base)?;
                let (aggregate, through_pointer) = self.deref_type(&base_type);
                let element = match &aggregate {
                    other => {
                        if through_pointer {
                            self.emit_scalar(base)?;
                        } else {
                            self.emit_address(base)?;
                        }
                        match other {
                            Type::ArrayHead { element, .. } => (**element).clone(),
                            _ => return Err(Diagnostic::new(expr.span, format!("`{}` cannot be indexed", self.program().type_name(other)))),
                        }
                    }
                };
                let size = self.layout(&element).size as i64;
                self.generator.asm.push(Reg::Rax);
                self.emit_scalar(index)?;
                let asm = &mut self.generator.asm;
                asm.mov_ri(Reg::Rcx, size);
                asm.imul_rr(Reg::Rax, Reg::Rcx);
                asm.pop(Reg::Rcx);
                asm.add_rr(Reg::Rax, Reg::Rcx);
                Ok(())
            }
            ExprKind::Unary(UnaryOp::Deref, inner) => self.emit_scalar(inner),
            ExprKind::Cast(inner, target) => {
                self.emit_address(inner)?;
                if let Some((_, payload_offset)) = self.variant_cast(inner, target)? {
                    self.generator.asm.add_ri(Reg::Rax, payload_offset as i32);
                }
                Ok(())
            }
            _ => {
                let ty = self.type_of(expr)?;
                let temp = self.alloc(self.layout(&ty));
                self.emit_into(expr, temp, &ty)?;
                self.generator.asm.lea(Reg::Rax, Mem::new(Reg::Rbp, temp));
                Ok(())
            }
        }
    }

    fn variant_cast(&self, inner: &Expr, target: &ast::TypeExpr) -> Result<Option<(Type, u32)>> {
        let ast::TypeKind::Path(path) = &target.kind else { return Ok(None) };
        let [segment] = path.segments.as_slice() else { return Ok(None) };
        let source = self.type_of(inner)?;
        let (aggregate, _) = self.deref_type(&source);
        Ok(layout::variant_index(&self.generator.types, &aggregate, &segment.name.name).map(|(_, payload)| (payload.unwrap_or(Type::Unit), layout::payload_offset())))
    }

    fn deref_type(&self, ty: &Type) -> (Type, bool) {
        match ty {
            Type::Ref(_, inner) | Type::Unique(inner, _) | Type::Shared(inner, _) => ((**inner).clone(), true),
            Type::Union(members) => members
                .iter()
                .find_map(|m| match m {
                    Type::Ref(_, inner) | Type::Unique(inner, _) | Type::Shared(inner, _) => Some(((**inner).clone(), true)),
                    _ => None,
                })
                .unwrap_or((ty.clone(), false)),
            Type::Named(..) => match self.generator.types.underlying(ty) {
                Some(inner) if matches!(inner, Type::Ref(..) | Type::Unique(..) | Type::Shared(..) | Type::Union(_)) => self.deref_type(&inner),
                _ => (ty.clone(), false),
            },
            other => (other.clone(), false),
        }
    }

    fn type_of(&self, expr: &Expr) -> Result<Type> {
        Ok(match &expr.kind {
            ExprKind::Match { .. } => return Err(Diagnostic::new(expr.span, "`match` is only supported in propositions for now")),
            ExprKind::Integer(_) => Type::Integer,
            ExprKind::Bool(_) | ExprKind::Is(..) => self.bool_type(),
            ExprKind::Str(_) => match self.program().prelude.get("str") {
                Some(ItemRef::Type(id)) => Type::Named(*id, Vec::new()),
                _ => return Err(Diagnostic::new(expr.span, "string literals need `std::str`")),
            },
            ExprKind::Slice { base, .. } => match self.deref_type(&self.type_of(base)?).0 {
                Type::ArrayHead { element, .. } => Type::ArrayHead { element, length: Place { root: PlaceRoot::Result, projections: Vec::new() } },
                other => return Err(Diagnostic::new(expr.span, format!("`{}` cannot be sliced", self.program().type_name(&other)))),
            },
            ExprKind::Unit => Type::Unit,
            ExprKind::SelfValue => self.lookup("self").map(|l| l.ty.clone()).ok_or_else(|| Diagnostic::new(expr.span, "no `self` here"))?,
            ExprKind::Path(path) => {
                if let [single] = path.segments.as_slice() {
                    if let Some(local) = self.lookup(&single.name.name) {
                        return Ok(local.ty.clone());
                    }
                }
                match self.scope().resolve_path(path)? {
                    Resolved::Item(ItemRef::Const(id)) => self.program().const_decl(id).ty.clone(),
                    Resolved::Associated(ty, rest) => self.associated_type(&self.subst(&ty), rest.last().map(|s| s.name.name.as_str()).unwrap_or(""), expr.span)?,
                    _ => return Err(Diagnostic::new(expr.span, "this path is not a runtime value")),
                }
            }
            ExprKind::Associated(ty, segments) => {
                let ty = self.lower_type(ty)?;
                self.associated_type(&ty, segments.last().map(|s| s.name.name.as_str()).unwrap_or(""), expr.span)?
            }
            ExprKind::Field(base, name) => {
                let (aggregate, _) = self.deref_type(&self.type_of(base)?);
                layout::field_offset(&self.generator.types, &aggregate, &name.name).map(|(_, ty)| ty).ok_or_else(|| Diagnostic::new(name.span, format!("no field `{}` on `{}`", name.name, self.program().type_name(&aggregate))))?
            }
            ExprKind::Index(base, _) => {
                let (aggregate, _) = self.deref_type(&self.type_of(base)?);
                match aggregate {
                    Type::ArrayHead { element, .. } => *element,
                    other => return Err(Diagnostic::new(expr.span, format!("`{}` cannot be indexed", self.program().type_name(&other)))),
                }
            }
            ExprKind::Call { callee, args } => self.callee_return_type(&self.resolve_callee(callee, args)?, args)?,
            ExprKind::MethodCall { receiver, method, generics, args } => self.callee_return_type(&self.resolve_method(receiver, method, generics, args)?, args)?,
            ExprKind::Unary(UnaryOp::Deref, inner) => match self.deref_type(&self.type_of(inner)?) {
                (inner, true) => inner,
                (other, false) => return Err(Diagnostic::new(expr.span, format!("`{}` cannot be dereferenced", self.program().type_name(&other)))),
            },
            ExprKind::Unary(UnaryOp::Ref(kind), inner) => Type::Ref(*kind, Box::new(self.type_of(inner)?)),
            ExprKind::Unary(UnaryOp::Not, _) => self.bool_type(),
            ExprKind::Unary(UnaryOp::Negate, inner) => self.type_of(inner)?,
            ExprKind::Binary(op, left, right) => match op {
                BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Rem => {
                    let left = self.type_of(left)?;
                    if matches!(left, Type::Integer) { self.type_of(right)? } else { left }
                }
                _ => self.bool_type(),
            },
            ExprKind::Cast(inner, target) => match self.variant_cast(inner, target)? {
                Some((payload, _)) => payload,
                None => self.lower_type(target)?,
            },
            ExprKind::StructLit { ty, fields } => {
                let ty = self.lower_type(ty)?;
                self.infer_struct(&ty, fields)?
            }
            ExprKind::Block(block) | ExprKind::Update { body: block, .. } => match &block.tail {
                Some(tail) => self.block_type(block, tail)?,
                None if block.stmts.iter().any(|s| matches!(s.kind, StmtKind::Return(_))) => Type::Never,
                None => Type::Unit,
            },
            ExprKind::If { then, otherwise, .. } => match (&then.tail, otherwise) {
                (Some(tail), _) => self.block_type(then, tail)?,
                (None, Some(otherwise)) => self.type_of(otherwise)?,
                (None, None) => Type::Unit,
            },
            ExprKind::TypeOf(_) | ExprKind::Old(_) | ExprKind::Plane(_) | ExprKind::Forall { .. } | ExprKind::Type(_) => {
                return Err(Diagnostic::new(expr.span, "ideal expressions have no runtime type"));
            }
        })
    }

    fn block_type(&self, _block: &ast::Block, tail: &Expr) -> Result<Type> {
        self.type_of(tail)
    }

    fn associated_type(&self, ty: &Type, name: &str, span: Span) -> Result<Type> {
        if self.generator.types.machine(ty).is_some() && matches!(name, "MAX" | "MIN") {
            return Ok(ty.clone());
        }
        if matches!(ty, Type::Null) && name == "null" {
            return Ok(Type::Null);
        }
        if let Type::Named(id, _) | Type::Machine(id) = ty {
            for (_, imp) in self.program().impls_of(*id) {
                if let Some(constant) = imp.consts.iter().copied().find(|c| self.program().const_decl(*c).name == name) {
                    return Ok(self.program().const_decl(constant).ty.clone());
                }
            }
        }
        Err(Diagnostic::new(span, format!("`{}` has no runtime value `{name}`", self.program().type_name(ty))))
    }

    fn callee_return_type(&self, callee: &Callee, args: &[Expr]) -> Result<Type> {
        Ok(match callee {
            Callee::Function { id, bindings, self_type, .. } => {
                let decl = self.program().fn_decl(*id);
                let ret = match self_type {
                    Some(self_type) => decl.ret.substitute_self(self_type),
                    None => decl.ret.clone(),
                };
                ret.substitute_params(bindings)
            }
            Callee::Variant(ty, variant) => self.infer_variant(&ty, &variant, args, None)?,
            Callee::Alias(ty) => ty.clone(),
            Callee::Builtin(Builtin::Panic) => Type::Never,
            Callee::Builtin(Builtin::SizeOf) => self.machine_named("usize"),
            Callee::Builtin(Builtin::ShareCount) | Callee::IntegerFrom => Type::Integer,
            Callee::Builtin(_) => Type::Unit,
            Callee::Uninit => Type::Unit,
        })
    }

    fn resolve_callee(&self, callee: &Expr, args: &[Expr]) -> Result<Callee> {
        match &callee.kind {
            ExprKind::Path(path) => match self.scope().resolve_path(path)? {
                Resolved::Item(ItemRef::Fn(id)) => {
                    let bindings = self.infer_bindings(id, &[], None, &path.segments.last().unwrap().generics, args)?;
                    Ok(Callee::Function { id, bindings, self_type: None, receiver: None })
                }
                Resolved::Item(ItemRef::Builtin(builtin)) => Ok(Callee::Builtin(builtin)),
                Resolved::Item(ItemRef::Type(id)) => Ok(Callee::Alias(self.scope().named_type(id, path.segments.last().unwrap())?)),
                Resolved::Associated(ty, rest) => self.resolve_associated(&self.subst(&ty), rest.last().unwrap(), args),
                Resolved::SelfType => Ok(Callee::Alias(self.self_type.clone().ok_or_else(|| Diagnostic::new(callee.span, "no `Self` here"))?)),
                _ => Err(Diagnostic::new(callee.span, "this is not callable")),
            },
            ExprKind::Associated(ty, segments) => {
                let ty = self.lower_type(ty)?;
                self.resolve_associated(&ty, segments.last().ok_or_else(|| Diagnostic::new(callee.span, "expected an associated function"))?, args)
            }
            _ => Err(Diagnostic::new(callee.span, "this expression is not callable")),
        }
    }

    fn resolve_associated(&self, ty: &Type, segment: &ast::PathSegment, args: &[Expr]) -> Result<Callee> {
        let name = segment.name.name.as_str();
        if let Type::Shape(_) = ty {
            if name == "uninit" {
                return Ok(Callee::Uninit);
            }
        }
        if matches!(ty, Type::Integer) && name == "from" {
            return Ok(Callee::IntegerFrom);
        }
        if layout::variant_index(&self.generator.types, ty, name).is_some() {
            return Ok(Callee::Variant(ty.clone(), name.to_owned()));
        }
        if let Type::Named(id, _) | Type::Machine(id) = ty {
            let placeholders = self.generator.types.placeholders_of(ty);
            for (_, imp) in self.program().impls_of(*id) {
                let mut impl_bindings = Vec::new();
                if !self.generator.types.unify_infer(&imp.target, ty, &mut impl_bindings, &placeholders) {
                    continue;
                }
                if let Some(method) = imp.methods.iter().copied().find(|m| self.program().fn_decl(*m).name == name) {
                    let bindings = self.infer_bindings(method, &impl_bindings, Some(ty), &segment.generics, args)?;
                    let self_type = ty.substitute_params(&bindings);
                    return Ok(Callee::Function { id: method, bindings, self_type: Some(self_type), receiver: None });
                }
            }
        }
        Err(Diagnostic::new(segment.name.span, format!("`{}` has no associated function `{name}`", self.program().type_name(ty))))
    }

    fn resolve_method(&self, receiver: &Expr, method: &ast::Ident, generics: &[ast::GenericArg], args: &[Expr]) -> Result<Callee> {
        if let ExprKind::Path(path) = &receiver.kind {
            if path.segments.len() == 1 && self.lookup(&path.segments[0].name.name).is_none() {
                if let Ok(Resolved::Item(ItemRef::Type(id))) = self.scope().resolve_path(path) {
                    let ty = self.scope().named_type(id, &path.segments[0])?;
                    return self.resolve_associated(&self.subst(&ty), &ast::PathSegment { name: method.clone(), generics: generics.to_vec() }, args);
                }
            }
        }
        if let ExprKind::Type(ty) = &receiver.kind {
            let ty = self.lower_type(ty)?;
            return self.resolve_associated(&ty, &ast::PathSegment { name: method.clone(), generics: generics.to_vec() }, args);
        }
        let mut ty = self.type_of(receiver)?;
        loop {
            if let Type::Named(id, _) | Type::Machine(id) = &ty {
                for (_, imp) in self.program().impls_of(*id) {
                    let mut impl_bindings = Vec::new();
                    if !self.generator.types.unify(&imp.target, &ty, &mut impl_bindings) {
                        continue;
                    }
                    if let Some(found) = imp.methods.iter().copied().find(|m| self.program().fn_decl(*m).name == method.name) {
                        let bindings = self.infer_bindings(found, &impl_bindings, Some(&ty), generics, args)?;
                        return Ok(Callee::Function { id: found, bindings, self_type: Some(ty.clone()), receiver: Some(receiver.clone()) });
                    }
                }
            }
            match self.deref_type(&ty) {
                (inner, true) => ty = inner,
                _ => return Err(Diagnostic::new(method.span, format!("no method `{}` on `{}`", method.name, self.program().type_name(&ty)))),
            }
        }
    }

    fn infer_bindings(&self, id: FnId, impl_bindings: &[(ParamId, GenericArg)], self_type: Option<&Type>, explicit: &[ast::GenericArg], args: &[Expr]) -> Result<Vec<(ParamId, GenericArg)>> {
        let decl = self.program().fn_decl(id);
        let mut bindings = impl_bindings.to_vec();
        for (param, arg) in decl.generics.iter().zip(explicit) {
            if let ast::GenericValue::Type(ty) = &arg.value {
                bindings.push((param.id, GenericArg::Type(self.lower_type(ty)?)));
            }
        }
        let placeholders = self_type.map(|t| self.generator.types.placeholders_of(t)).unwrap_or_default();
        for (param, arg) in decl.params.iter().zip(args) {
            let actual = match self.type_of(arg)? {
                Type::Integer => self.machine_named("usize"),
                other => other,
            };
            let pattern = match self_type {
                Some(self_type) => param.ty.substitute_self(self_type),
                None => param.ty.clone(),
            };
            self.generator.types.unify_infer(&pattern, &actual, &mut bindings, &placeholders);
        }
        Ok(bindings)
    }

    fn emit_call(&mut self, callee: Callee, args: &[Expr], dest: Option<i32>, ty: &Type, span: Span) -> Result<()> {
        match callee {
            Callee::Variant(variant_type, variant) => {
                let dest = dest.ok_or_else(|| Diagnostic::new(span, "variant construction needs a destination"))?;
                let variant_type = self.infer_variant(&variant_type, &variant, args, Some(ty))?;
                let (index, payload) = layout::variant_index(&self.generator.types, &variant_type, &variant).expect("variant exists");
                self.generator.asm.mov_ri(Reg::Rax, index as i64);
                self.generator.asm.store(Mem::new(Reg::Rbp, dest), Reg::Rax, Width::B8);
                if let (Some(payload), Some(arg)) = (payload, args.first()) {
                    self.emit_into(arg, dest + layout::payload_offset() as i32, &payload)?;
                    self.note_move(arg);
                }
                Ok(())
            }
            Callee::Alias(alias) => {
                let [arg] = args else { return Err(Diagnostic::new(span, "a type constructor takes one argument")) };
                let inner = self.generator.types.underlying(&alias).unwrap_or(alias);
                match dest {
                    Some(dest) => self.emit_into(arg, dest, &inner),
                    None => self.emit_scalar(arg),
                }
            }
            Callee::Uninit => Ok(()),
            Callee::IntegerFrom => {
                let [arg] = args else { return Err(Diagnostic::new(span, "`integer::from` takes one argument")) };
                self.emit_scalar(arg)?;
                self.store_to(dest, ty);
                Ok(())
            }
            Callee::Builtin(builtin) => {
                self.emit_builtin(builtin, args, span)?;
                if matches!(builtin, Builtin::SizeOf | Builtin::ShareCount) {
                    self.store_to(dest, ty);
                }
                Ok(())
            }
            Callee::Function { id, bindings, self_type, receiver } => self.emit_user_call(id, bindings, self_type, receiver.as_ref(), args, dest, ty),
        }
    }

    fn store_to(&mut self, dest: Option<i32>, ty: &Type) {
        if let Some(dest) = dest {
            let width = Width::of_size(self.layout(ty).size).unwrap_or(Width::B8);
            self.generator.asm.store(Mem::new(Reg::Rbp, dest), Reg::Rax, width);
        }
    }

    fn emit_builtin(&mut self, builtin: Builtin, args: &[Expr], span: Span) -> Result<()> {
        match builtin {
            Builtin::Panic => {
                self.generator.asm.call(self.generator.runtime.panic);
                Ok(())
            }
            Builtin::Drop => {
                let [arg] = args else { return Err(Diagnostic::new(span, "`drop` takes one argument")) };
                let ty = match self.type_of(arg)? {
                    Type::Union(members) => members.into_iter().find(|m| !m.is_shape()).unwrap_or(Type::Unit),
                    other => other,
                };
                if self.needs_drop(&ty) {
                    self.emit_address(arg)?;
                    self.emit_drop(&ty);
                }
                self.note_move(arg);
                Ok(())
            }
            Builtin::Forget => {
                if let [arg] = args {
                    self.note_move(arg);
                }
                Ok(())
            }
            Builtin::SwapTypes => {
                let [a, b] = args else { return Err(Diagnostic::new(span, "`swap_types` takes two arguments")) };
                let size = self.layout(&self.type_of(a)?).size;
                let temp = self.alloc(Layout::new(size, 8));
                self.emit_address(a)?;
                self.generator.asm.push(Reg::Rax);
                self.emit_address(b)?;
                let asm = &mut self.generator.asm;
                asm.pop(Reg::Rdx);
                asm.push(Reg::Rax);
                asm.push(Reg::Rdx);
                asm.mov_rr(Reg::Rsi, Reg::Rdx);
                asm.lea(Reg::Rdi, Mem::new(Reg::Rbp, temp));
                asm.mov_ri(Reg::Rcx, size as i64);
                asm.rep_movsb();
                asm.pop(Reg::Rdi);
                asm.load(Reg::Rsi, Mem::new(Reg::Rsp, 0), Width::B8, false);
                asm.mov_ri(Reg::Rcx, size as i64);
                asm.rep_movsb();
                asm.pop(Reg::Rdi);
                asm.lea(Reg::Rsi, Mem::new(Reg::Rbp, temp));
                asm.mov_ri(Reg::Rcx, size as i64);
                asm.rep_movsb();
                Ok(())
            }
            Builtin::SizeOf => {
                let [arg] = args else { return Err(Diagnostic::new(span, "`size_of` takes one argument")) };
                let ty = match &arg.kind {
                    ExprKind::Type(ty) => self.lower_type(ty)?,
                    ExprKind::Path(path) => self.lower_type(&ast::TypeExpr { span: arg.span, kind: ast::TypeKind::Path(path.clone()) })?,
                    ExprKind::SelfValue => self.self_type.clone().ok_or_else(|| Diagnostic::new(span, "no `Self` here"))?,
                    _ => return Err(Diagnostic::new(span, "`size_of` needs a type")),
                };
                let size = self.layout(&ty).size;
                self.generator.asm.mov_ri(Reg::Rax, size as i64);
                Ok(())
            }
            Builtin::ShareCount => {
                self.generator.asm.mov_ri(Reg::Rax, 0);
                Ok(())
            }
            other => Err(Diagnostic::new(span, format!("`{other:?}` cannot be called at runtime"))),
        }
    }

    fn emit_user_call(&mut self, id: FnId, bindings: Vec<(ParamId, GenericArg)>, self_type: Option<Type>, receiver: Option<&Expr>, args: &[Expr], dest: Option<i32>, ty: &Type) -> Result<()> {
        let decl = self.program().fn_decl(id);
        let substitute = |t: &Type| -> Type {
            let t = match &self_type {
                Some(self_type) => t.substitute_self(self_type),
                None => t.clone(),
            };
            t.substitute_params(&bindings)
        };
        let mut staged: Vec<(i32, u32)> = Vec::new();
        if let Some(receiver) = receiver {
            let temp = self.alloc(layout::POINTER);
            self.receiver_address(receiver, self_type.as_ref().expect("method self type"))?;
            self.generator.asm.store(Mem::new(Reg::Rbp, temp), Reg::Rax, Width::B8);
            staged.push((temp, 8));
            if decl.receiver == ast::Receiver::Value {
                self.note_move(receiver);
            }
        }
        for (param, arg) in decl.params.iter().zip(args) {
            let param_type = substitute(&param.ty);
            let size = self.layout(&param_type).padded().max(8);
            let temp = self.alloc(Layout::new(size, 8));
            if let Type::Ref(..) = param_type {
                self.emit_scalar(arg)?;
                self.generator.asm.store(Mem::new(Reg::Rbp, temp), Reg::Rax, Width::B8);
            } else {
                self.emit_into(arg, temp, &param_type)?;
                self.note_move(arg);
            }
            staged.push((temp, size));
        }
        let total: u32 = staged.iter().map(|(_, size)| size).sum();
        let result = match dest {
            Some(dest) => dest,
            None => self.alloc(self.layout(ty)),
        };
        let label = self.generator.instance(Instance { id, bindings, self_type });
        let asm = &mut self.generator.asm;
        asm.sub_ri(Reg::Rsp, total as i32);
        let mut offset = 0;
        for (temp, size) in &staged {
            asm.lea(Reg::Rdi, Mem::new(Reg::Rsp, offset));
            asm.lea(Reg::Rsi, Mem::new(Reg::Rbp, *temp));
            asm.mov_ri(Reg::Rcx, *size as i64);
            asm.rep_movsb();
            offset += *size as i32;
        }
        asm.lea(Reg::Rdi, Mem::new(Reg::Rbp, result));
        asm.call(label);
        asm.add_ri(Reg::Rsp, total as i32);
        Ok(())
    }

    fn receiver_address(&mut self, receiver: &Expr, self_type: &Type) -> Result<()> {
        let mut ty = self.type_of(receiver)?;
        self.emit_address(receiver)?;
        while !self.generator.types.same(&ty.erase_places(), &self_type.erase_places()) {
            match self.deref_type(&ty) {
                (inner, true) => {
                    self.generator.asm.load(Reg::Rax, Mem::new(Reg::Rax, 0), Width::B8, false);
                    ty = inner;
                }
                _ => break,
            }
        }
        Ok(())
    }
}

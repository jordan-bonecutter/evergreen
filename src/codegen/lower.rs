use super::ir::{FnRef, Function, Inst, Operand, RETURN_SLOT, SELF_SLOT, Width};
use super::layout::{self, Layout, align_up};
use super::{Generator, Instance};
use crate::check::types::operator;
use crate::ideal::value::Value;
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
    moved_fields: Vec<Vec<String>>,
}

struct Lowering<'g, 'a> {
    generator: &'g mut Generator<'a>,
    module: ModuleId,
    generics: Vec<GenericInScope>,
    bindings: Vec<(ParamId, GenericArg)>,
    self_type: Option<Type>,
    scopes: Vec<Vec<Local>>,
    frame: i32,
    ret: Type,
    blocks: Vec<Vec<Inst>>,
    inferred: std::cell::RefCell<Vec<(String, Type)>>,
    loop_scopes: Vec<usize>,
    expected: Option<Type>,
    temps: Vec<i32>,
}

enum Callee {
    Function { id: FnId, bindings: Vec<(ParamId, GenericArg)>, self_type: Option<Type>, receiver: Option<Expr> },
    Variant(Type, String),
    Alias(Type),
    Builtin(Builtin),
    Uninit(Type),
    IntegerFrom,
}

const POINTEE: &str = "*";

pub fn lower_function(generator: &mut Generator, instance: &Instance) -> Result<Function> {
    let decl = generator.program.fn_decl(instance.id);
    let (outer, module) = match decl.owner {
        Some(Owner::Impl(imp)) => (generator.program.impl_decl(imp).generics.clone(), generator.program.impl_decl(imp).module),
        Some(Owner::Trait(t)) => (generator.program.trait_decl(t).generics.clone(), generator.program.trait_decl(t).module),
        None => (Vec::new(), decl.module),
    };
    let generics = outer.iter().chain(decl.generics.iter()).map(|g| GenericInScope { name: g.name.clone(), id: g.id, kind: g.kind.clone() }).collect();
    let mut lowering = Lowering { generator, module, generics, bindings: instance.bindings.clone(), self_type: instance.self_type.clone(), scopes: vec![Vec::new()], frame: -16, ret: Type::Unit, blocks: vec![Vec::new()], inferred: std::cell::RefCell::new(Vec::new()), loop_scopes: Vec::new(), expected: None, temps: Vec::new() };
    lowering.ret = lowering.subst(&decl.ret);
    lowering.function(instance.id)?;
    let body = lowering.blocks.pop().expect("function body");
    Ok(Function { body, frame_size: align_up((-lowering.frame) as u32, 16) })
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

    fn emit(&mut self, inst: Inst) {
        self.blocks.last_mut().expect("open block").push(inst);
    }

    fn open(&mut self) {
        self.blocks.push(Vec::new());
    }

    fn close(&mut self) -> Vec<Inst> {
        self.blocks.pop().expect("open block")
    }

    fn function(&mut self, id: FnId) -> Result<()> {
        let decl = self.program().fn_decl(id);
        let mut offset = SELF_SLOT;
        if decl.receiver != ast::Receiver::None {
            let self_type = self.self_type.clone().expect("method has a self type");
            self.scopes[0].push(Local { name: "self".to_owned(), ty: self_type, storage: Storage::Indirect { slot: SELF_SLOT, offset: 0 }, moved: false, moved_fields: Vec::new() });
            offset += 8;
        }
        for param in &decl.params {
            let ty = self.subst(&param.ty);
            let size = self.layout(&ty).padded() as i32;
            self.scopes[0].push(Local { name: param.name.clone(), ty, storage: Storage::Frame(offset), moved: false, moved_fields: Vec::new() });
            offset += size.max(8);
        }
        match &decl.body {
            ast::FnBody::Block(block) => {
                let ret = self.subst(&decl.ret);
                let result = self.alloc(self.layout(&ret));
                let tail_type = self.block(block, Some(result), Some(&ret))?;
                if !matches!(tail_type, Type::Never) {
                    self.store_result(result, &ret);
                    self.drop_scope(0);
                }
            }
            ast::FnBody::Extern(_) | ast::FnBody::Op(_) if decl.op.is_some() => {
                let operands = self.scopes[0]
                    .iter()
                    .map(|local| match local.storage {
                        Storage::Frame(offset) | Storage::Indirect { slot: offset, .. } => Operand { offset, size: self.layout(&local.ty).size.clamp(1, 8) },
                    })
                    .collect();
                let produces = !matches!(decl.ret, Type::Unit | Type::Never);
                let op = self.generator.op(id, &self.bindings);
                self.emit(Inst::Op { op, operands, produces });
                if produces {
                    self.store_scalar_result(self.layout(&self.subst(&decl.ret)).size);
                }
            }
            ast::FnBody::Extern(_) | ast::FnBody::Op(_) => self.intrinsic(id)?,
            ast::FnBody::Lemma(_) => {}
            ast::FnBody::Abstract => return Err(Diagnostic::new(decl.span, format!("`{}` has no body to compile", decl.name))),
        }
        Ok(())
    }

    fn store_result(&mut self, from: i32, ty: &Type) {
        let size = self.layout(ty).size;
        if size == 0 {
            return;
        }
        self.emit(Inst::LoadFrame { offset: RETURN_SLOT, width: self.pointer() });
        self.emit(Inst::CopyFromFrame { offset: from, size });
    }

    fn store_scalar_result(&mut self, size: u32) {
        self.emit(Inst::ToB);
        self.emit(Inst::LoadFrame { offset: RETURN_SLOT, width: self.pointer() });
        self.emit(Inst::Store { width: Width::of_size(size).unwrap_or(Width::B8) });
    }

    fn load_slot(&mut self, slot: i32, width: Width) {
        self.emit(Inst::LoadFrame { offset: slot, width });
    }

    fn intrinsic(&mut self, id: FnId) -> Result<()> {
        let decl = self.program().fn_decl(id);
        let module_name = self.program().module_path(decl.module);
        let element = decl.generics.first().and_then(|g| self.bindings.iter().find(|(p, _)| *p == g.id)).and_then(|(_, arg)| match arg {
            GenericArg::Type(ty) => Some(ty.clone()),
            GenericArg::Ideal(_) => None,
        });
        let element_size = element.as_ref().map_or(0, |ty| self.layout(ty).size);
        let (pointer, word) = (self.pointer(), self.size_word());
        match (module_name.as_str(), decl.name.as_str()) {
            ("std::alloc", "place") => {
                self.load_slot(SELF_SLOT + 8, word);
                self.emit(Inst::CopyFromFrame { offset: SELF_SLOT + 16, size: element_size });
                self.load_slot(SELF_SLOT + 8, word);
                self.store_scalar_result(pointer.bytes());
            }
            ("std::alloc", "claim_array") => {
                self.load_slot(SELF_SLOT + 24, word);
                self.emit(Inst::ToB);
                self.load_slot(SELF_SLOT + 16, pointer);
                self.emit(Inst::Store { width: word });
                self.load_slot(SELF_SLOT + 8, word);
                self.store_scalar_result(pointer.bytes());
            }
            ("std::alloc", "address") => {
                self.load_slot(SELF_SLOT + 8, pointer);
                self.emit(Inst::Load { offset: 0, width: pointer });
                self.store_scalar_result(word.bytes());
            }
            ("std::alloc", "disown") => {
                self.load_slot(SELF_SLOT + 8, pointer);
                self.store_scalar_result(word.bytes());
            }
            ("std::alloc", "relocate") => {
                self.load_slot(SELF_SLOT + 8, pointer);
                self.emit(Inst::Load { offset: 0, width: pointer });
                self.emit(Inst::ToB);
                self.load_slot(SELF_SLOT + 24, word);
                self.emit(Inst::Unequal);
                self.open();
                self.load_slot(SELF_SLOT + 16, pointer);
                self.emit(Inst::Load { offset: 0, width: word });
                self.emit(Inst::ToB);
                self.emit(Inst::Const(element_size as i64));
                self.emit(Inst::Multiply);
                self.emit(Inst::Push);
                self.load_slot(SELF_SLOT + 8, pointer);
                self.emit(Inst::Load { offset: 0, width: pointer });
                self.emit(Inst::ToB);
                self.load_slot(SELF_SLOT + 24, word);
                self.emit(Inst::CopyN);
                let then = self.close();
                self.emit(Inst::If { then, otherwise: Vec::new() });
                self.load_slot(SELF_SLOT + 24, word);
                self.emit(Inst::ToB);
                self.load_slot(SELF_SLOT + 8, pointer);
                self.emit(Inst::Store { width: pointer });
                self.load_slot(SELF_SLOT + 32, word);
                self.emit(Inst::ToB);
                self.load_slot(SELF_SLOT + 16, pointer);
                self.emit(Inst::Store { width: word });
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
        if let ExprKind::Cast(inner, _) = &expr.kind {
            return self.note_move(inner);
        }
        let mut path = Vec::new();
        let mut root = expr;
        if let ExprKind::Unary(UnaryOp::Deref, inner) = &root.kind {
            if !matches!(self.type_of(inner), Ok(Type::Unique(..))) {
                return;
            }
            path.push(POINTEE.to_owned());
            root = inner;
        }
        while let ExprKind::Field(base, name) = &root.kind {
            path.push(name.name.clone());
            root = base;
        }
        path.reverse();
        let name = match &root.kind {
            ExprKind::Path(root_path) if root_path.segments.len() == 1 => root_path.segments[0].name.name.clone(),
            ExprKind::SelfValue => "self".to_owned(),
            _ => return,
        };
        let Some(local) = self.lookup(&name) else { return };
        let moved_type = if path.is_empty() { Some(local.ty.clone()) } else { self.type_of(expr).ok() };
        let Some(ty) = moved_type else { return };
        if self.generator.types.copiable(&ty) && !matches!(ty, Type::Shared(..)) {
            return;
        }
        let Some(local) = self.scopes.iter_mut().rev().flat_map(|scope| scope.iter_mut().rev()).find(|local| local.name == name) else { return };
        if path.is_empty() {
            local.moved = true;
        } else {
            local.moved_fields.push(path);
        }
    }

    fn block(&mut self, block: &ast::Block, dest: Option<i32>, expected: Option<&Type>) -> Result<Type> {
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
                let ty = if ty.has_params() || ty.is_literal() { expected.cloned().unwrap_or(ty) } else { ty };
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
            self.emit(Inst::Frame(temp));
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
                self.open();
                self.emit_scalar(condition)?;
                let condition = self.close();
                self.open();
                self.loop_scopes.push(self.scopes.len());
                self.block(body, None, None)?;
                self.loop_scopes.pop();
                let body = self.close();
                self.emit(Inst::Loop { condition, body });
                Ok(false)
            }
            StmtKind::Break | StmtKind::Continue => {
                let depth = *self.loop_scopes.last().ok_or_else(|| Diagnostic::new(stmt.span, "`break` and `continue` only make sense inside a loop"))?;
                for scope in (depth..self.scopes.len()).rev() {
                    self.drop_scope(scope);
                }
                self.emit(if matches!(stmt.kind, StmtKind::Break) { Inst::Break } else { Inst::Continue });
                Ok(true)
            }
            StmtKind::Return(value) => {
                let ret = self.ret.clone();
                if let Some(value) = value {
                    let temp = self.alloc(self.layout(&ret));
                    self.emit_into(value, temp, &ret)?;
                    self.note_move(value);
                    self.store_result(temp, &ret);
                }
                for scope in (0..self.scopes.len()).rev() {
                    self.drop_scope(scope);
                }
                self.emit(Inst::Return);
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

    fn let_stmt(&mut self, pattern: &Pattern, ty: Option<&ast::TypeExpr>, init: &Expr) -> Result<()> {
        match pattern {
            Pattern::Binding(name) => {
                let ty = match ty {
                    Some(ty) => self.lower_type(ty)?,
                    None => match self.type_of(init)? {
                        Type::Integer => self.machine_named("usize"),
                Type::Rational => self.machine_named("f64"),
                        other => other,
                    },
                };
                let slot = self.alloc(self.layout(&ty));
                self.emit_into(init, slot, &ty)?;
                self.note_move(init);
                self.scopes.last_mut().unwrap().push(Local { name: name.name.clone(), ty, storage: Storage::Frame(slot), moved: false, moved_fields: Vec::new() });
            }
            Pattern::Destructure(names) => {
                let source_type = self.type_of(init)?;
                let (storage, aggregate) = self.place_storage(init, &source_type)?;
                for name in names {
                    let (offset, field_ty) = layout::field_offset(&self.generator.types, &aggregate, &name.name).ok_or_else(|| Diagnostic::new(name.span, format!("no field `{}`", name.name)))?;
                    let field_storage = match storage {
                        Storage::Frame(disp) => Storage::Frame(disp + offset as i32),
                        Storage::Indirect { slot, offset: base } => Storage::Indirect { slot, offset: base + offset as i32 },
                    };
                    self.scopes.last_mut().unwrap().push(Local { name: name.name.clone(), ty: field_ty, storage: field_storage, moved: false, moved_fields: Vec::new() });
                }
                let mut source = init;
                while let ExprKind::Cast(inner, _) = &source.kind {
                    source = inner;
                }
                if let ExprKind::Path(path) = &source.kind {
                    self.mark_moved(&path.segments[0].name.name);
                }
                if matches!(source.kind, ExprKind::SelfValue) {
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
                let slot = self.alloc(layout::SLOT);
                self.address_of_storage(storage);
                self.emit(Inst::Load { offset: 0, width: self.pointer() });
                self.emit(Inst::StoreFrame { offset: slot, width: self.pointer() });
                (Storage::Indirect { slot, offset: 0 }, (**inner).clone())
            }
            _ => (storage, ty),
        }
    }

    fn address_of_storage(&mut self, storage: Storage) {
        match storage {
            Storage::Frame(disp) => self.emit(Inst::Frame(disp)),
            Storage::Indirect { slot, offset } => {
                self.load_slot(slot, self.pointer());
                if offset != 0 {
                    self.emit(Inst::AddConst(offset as i64));
                }
            }
        }
    }

    fn assign(&mut self, target: &Expr, value: &Expr) -> Result<()> {
        let ty = self.type_of(target)?;
        let value_type = self.type_of(value)?;
        let stored = if value_type.is_literal() || value_type.has_params() { ty.clone() } else { value_type };
        let size = self.layout(&stored).size;
        if self.is_scalar(&stored) {
            self.expected = Some(stored.clone());
            self.emit_scalar(value)?;
            self.emit(Inst::Push);
            self.drop_previous(target, &ty)?;
            self.emit_address(target)?;
            self.emit(Inst::Pop);
            if let Some(width) = Width::of_size(size) {
                self.emit(Inst::Store { width });
            }
        } else {
            let temp = self.alloc(self.layout(&stored));
            self.emit_into(value, temp, &stored)?;
            self.drop_previous(target, &ty)?;
            self.emit_address(target)?;
            self.emit(Inst::CopyFromFrame { offset: temp, size });
        }
        self.note_move(value);
        Ok(())
    }

    fn drop_previous(&mut self, target: &Expr, ty: &Type) -> Result<()> {
        if !self.needs_drop(ty) {
            return Ok(());
        }
        let mut path = Vec::new();
        let mut root = target;
        while let ExprKind::Field(base, name) = &root.kind {
            path.push(name.name.clone());
            root = base;
        }
        path.reverse();
        let name = match &root.kind {
            ExprKind::Path(root_path) if root_path.segments.len() == 1 => Some(root_path.segments[0].name.name.clone()),
            ExprKind::SelfValue => Some("self".to_owned()),
            _ => None,
        };
        let Some(local) = name.as_deref().and_then(|name| self.lookup(name)) else {
            self.emit_address(target)?;
            self.emit_drop(ty);
            return Ok(());
        };
        let (moved, fields, storage, local_ty) = (local.moved, local.moved_fields.clone(), local.storage, local.ty.clone());
        if moved || fields.iter().any(|f| path.starts_with(f)) {
            self.clear_moves(name.as_deref().unwrap_or_default(), &path);
            return Ok(());
        }
        let nested: Vec<Vec<String>> = fields.iter().filter(|f| f.starts_with(&path) && f.len() > path.len()).map(|f| f[path.len()..].to_vec()).collect();
        if nested.is_empty() {
            self.emit_address(target)?;
            self.emit_drop(ty);
        } else if let Some((place, place_ty)) = self.field_place(storage, &local_ty, &path) {
            self.drop_remaining(place, &place_ty, &nested, &[]);
        }
        self.clear_moves(name.as_deref().unwrap_or_default(), &path);
        Ok(())
    }

    fn clear_moves(&mut self, name: &str, path: &[String]) {
        if let Some(local) = self.scopes.iter_mut().rev().flat_map(|scope| scope.iter_mut().rev()).find(|local| local.name == name) {
            if path.is_empty() {
                local.moved = false;
                local.moved_fields.clear();
            } else {
                local.moved_fields.retain(|f| !f.starts_with(path));
            }
        }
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
            Type::Machine(_) | Type::Integer | Type::Rational | Type::Null | Type::Ref(..) | Type::Unique(..) | Type::Shared(..) | Type::Fn { .. } | Type::Unit | Type::Never => true,
            Type::Shape(inner) => self.is_scalar(inner),
            Type::Union(members) => members.iter().all(|m| self.is_scalar(m)),
            Type::Named(..) => self.generator.types.underlying(ty).is_some_and(|inner| self.is_scalar(&inner)),
            Type::ArrayHead { .. } | Type::Param(_) | Type::SelfType => false,
        }
    }

    fn scalar_width(&self, ty: &Type) -> Option<Width> {
        Width::of_size(self.layout(ty).size)
    }

    fn pointer(&self) -> Width {
        Width::of_size(self.program().pointer).expect("the resolver checked the pointer size")
    }

    fn size_word(&self) -> Width {
        self.scalar_width(&self.machine_named("usize")).unwrap_or(Width::B8)
    }

    fn missing_op(&self, name: &str, symbol: &str, types: &[&Type], span: Span) -> Diagnostic {
        let shown = types.iter().map(|ty| self.program().type_name(ty)).collect::<Vec<_>>().join(", ");
        Diagnostic::new(span, format!("the target has no `op {name}` for `{symbol}` on ({shown})"))
    }

    fn needs_drop(&self, ty: &Type) -> bool {
        match ty {
            Type::Unique(..) => true,
            Type::Shared(..) | Type::ArrayHead { .. } | Type::Union(_) => false,
            Type::Named(..) => !self.generator.types.no_drop(ty),
            _ => false,
        }
    }

    fn global_free(&mut self, pointee: &Type) -> FnRef {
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

    fn emit_release(&mut self, inner: &Type) {
        self.emit(Inst::Push);
        self.emit(Inst::Load { offset: 0, width: self.pointer() });
        let free = self.global_free(inner);
        self.emit(Inst::Reserve(32));
        self.emit(Inst::ToB);
        self.emit(Inst::Outgoing(8));
        self.emit(Inst::Store { width: self.pointer() });
        self.emit(Inst::Outgoing(0));
        self.emit(Inst::ToB);
        self.emit(Inst::Store { width: self.pointer() });
        self.emit(Inst::Outgoing(16));
        self.emit(Inst::Call(free));
        self.emit(Inst::Release(32));
        self.emit(Inst::PopA);
    }

    fn emit_drop(&mut self, ty: &Type) {
        match ty {
            Type::Unique(inner, _) => {
                self.emit(Inst::Push);
                self.emit(Inst::Load { offset: 0, width: self.pointer() });
                self.emit(Inst::Push);
                self.emit_drop(inner);
                let free = self.global_free(inner);
                self.emit(Inst::PopA);
                self.emit(Inst::Reserve(32));
                self.emit(Inst::ToB);
                self.emit(Inst::Outgoing(8));
                self.emit(Inst::Store { width: self.pointer() });
                self.emit(Inst::Outgoing(0));
                self.emit(Inst::ToB);
                self.emit(Inst::Store { width: self.pointer() });
                self.emit(Inst::Outgoing(16));
                self.emit(Inst::Call(free));
                self.emit(Inst::Release(32));
                self.emit(Inst::PopA);
            }
            Type::Named(..) => {
                if let Some(imp) = self.generator.types.drop_impl(ty) {
                    let decl = self.program().impl_decl(imp);
                    let method = decl.methods.iter().copied().find(|m| self.program().fn_decl(*m).name == "drop").expect("drop method");
                    let mut bindings = Vec::new();
                    self.generator.types.unify(&decl.target, ty, &mut bindings);
                    let callee = self.generator.instance(Instance { id: method, bindings, self_type: Some(ty.clone()) });
                    self.emit(Inst::Reserve(16));
                    self.emit(Inst::ToB);
                    self.emit(Inst::Outgoing(0));
                    self.emit(Inst::Store { width: self.pointer() });
                    self.emit(Inst::Outgoing(8));
                    self.emit(Inst::Call(callee));
                    self.emit(Inst::Release(16));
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
                        self.emit(Inst::Push);
                        self.emit(Inst::AddConst(offset as i64));
                        self.emit_drop(&field_ty);
                        self.emit(Inst::PopA);
                    }
                    return;
                }
                if let Some(variants) = self.generator.types.variants(ty) {
                    for (k, (_, payload)) in variants.iter().enumerate() {
                        let Some(payload) = payload else { continue };
                        if !self.needs_drop(payload) {
                            continue;
                        }
                        self.emit(Inst::Push);
                        self.emit(Inst::Load { offset: 0, width: Width::B8 });
                        self.emit(Inst::ToB);
                        self.emit(Inst::Const(k as i64));
                        self.emit(Inst::Equal);
                        self.open();
                        self.emit(Inst::PopA);
                        self.emit(Inst::Push);
                        self.emit(Inst::AddConst(layout::payload_offset() as i64));
                        self.emit_drop(payload);
                        self.emit(Inst::PopA);
                        self.emit(Inst::Push);
                        let then = self.close();
                        self.emit(Inst::If { then, otherwise: Vec::new() });
                        self.emit(Inst::PopA);
                    }
                }
            }
            _ => {}
        }
    }

    fn drop_scope(&mut self, index: usize) {
        let locals: Vec<(Storage, Type, Vec<Vec<String>>)> = self.scopes[index].iter().rev().filter(|l| !l.moved && l.name != "self").map(|l| (l.storage, l.ty.clone(), l.moved_fields.clone())).collect();
        for (storage, ty, moved) in locals {
            if !self.needs_drop(&ty) {
                continue;
            }
            if moved.is_empty() {
                self.address_of_storage(storage);
                self.emit_drop(&ty);
            } else {
                self.drop_remaining(storage, &ty, &moved, &[]);
            }
        }
    }

    fn drop_remaining(&mut self, storage: Storage, ty: &Type, moved: &[Vec<String>], prefix: &[String]) {
        let pointee: Vec<String> = prefix.iter().cloned().chain([POINTEE.to_owned()]).collect();
        if moved.contains(&pointee) {
            if let Type::Unique(inner, _) = ty {
                self.address_of_storage(storage);
                self.emit_release(inner);
            }
            return;
        }
        let fields = self.generator.types.struct_fields(ty).expect("partial moves come from structs");
        for (name, field_ty, _) in fields {
            let path: Vec<String> = prefix.iter().cloned().chain([name.clone()]).collect();
            if moved.contains(&path) {
                continue;
            }
            let (offset, _) = layout::field_offset(&self.generator.types, ty, &name).expect("field");
            let field_storage = match storage {
                Storage::Frame(disp) => Storage::Frame(disp + offset as i32),
                Storage::Indirect { slot, offset: base } => Storage::Indirect { slot, offset: base + offset as i32 },
            };
            if moved.iter().any(|m| m.starts_with(&path)) {
                self.drop_remaining(field_storage, &field_ty, moved, &path);
            } else if self.needs_drop(&field_ty) {
                self.address_of_storage(field_storage);
                self.emit_drop(&field_ty);
            }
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
                let blob = self.generator.data(text.as_bytes());
                self.emit(Inst::Data(blob));
                self.emit(Inst::StoreFrame { offset: dest + data as i32, width: self.pointer() });
                self.emit(Inst::Const(text.len() as i64));
                self.emit(Inst::StoreFrame { offset: dest + len as i32, width: self.size_word() });
                Ok(())
            }
            ExprKind::Block(block) => self.block(block, Some(dest), Some(ty)).map(|_| ()),
            ExprKind::Update { body, .. } => self.block(body, Some(dest), Some(ty)).map(|_| ()),
            ExprKind::If { condition, then, otherwise } => self.emit_if(condition, then, otherwise.as_deref(), Some(dest), ty),
            ExprKind::Call { callee, args } if self.compile_time(expr).is_none() => {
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
                self.copy_to_frame(dest, size);
                Ok(())
            }
            ExprKind::Path(path) if self.path_variant(path)?.is_some() => {
                let (variant_type, variant) = self.path_variant(path)?.expect("variant");
                self.emit_call(Callee::Variant(variant_type, variant), &[], Some(dest), ty, expr.span)
            }
            _ if self.is_scalar(ty) => {
                self.expected = Some(ty.clone());
                self.emit_scalar(expr)?;
                if let Some(width) = self.scalar_width(ty) {
                    self.emit(Inst::StoreFrame { offset: dest, width });
                }
                Ok(())
            }
            ExprKind::Path(_) | ExprKind::Field(..) | ExprKind::Index(..) | ExprKind::SelfValue | ExprKind::Unary(UnaryOp::Deref, _) | ExprKind::Cast(..) => {
                let size = self.layout(ty).size;
                self.emit_address(expr)?;
                self.copy_to_frame(dest, size);
                Ok(())
            }
            ExprKind::Associated(..) => Ok(()),
            ExprKind::Match { scrutinee, arms } => {
                let desugared = self.desugared_match(scrutinee, arms, expr.span)?;
                self.emit_into(&desugared, dest, ty)
            }
            _ => Err(Diagnostic::new(expr.span, "this expression cannot be compiled into a value")),
        }
    }

    fn copy_to_frame(&mut self, dest: i32, size: u32) {
        if size != 0 {
            self.emit(Inst::CopyToFrame { offset: dest, size });
        }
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
                Type::Rational => self.machine_named("f64"),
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
                Type::Rational => self.machine_named("f64"),
                    other => other,
                };
                self.generator.types.unify_infer(field_ty, &actual, &mut bindings, &placeholders);
            }
        }
        Ok(ty.substitute_params(&bindings))
    }

    fn emit_if(&mut self, condition: &Expr, then: &ast::Block, otherwise: Option<&Expr>, dest: Option<i32>, ty: &Type) -> Result<()> {
        self.emit_scalar(condition)?;
        let before = self.moves();
        self.open();
        let then_type = self.block(then, dest, Some(ty))?;
        let mut then_insts = self.close();
        let after_then = self.moves();
        self.restore_moves(&before);
        self.open();
        let mut else_type = Type::Unit;
        if let Some(otherwise) = otherwise {
            else_type = self.type_of(otherwise)?;
            match dest {
                Some(dest) => self.emit_into(otherwise, dest, ty)?,
                None => self.discard(otherwise, &else_type)?,
            }
        }
        let mut else_insts = self.close();
        let after_else = self.moves();
        match (matches!(then_type, Type::Never), matches!(else_type, Type::Never)) {
            (false, false) => {
                self.open();
                self.equalize(&after_then, &after_else);
                then_insts.extend(self.close());
                self.open();
                self.equalize(&after_else, &after_then);
                else_insts.extend(self.close());
                self.merge_moves(&after_then, &after_else);
            }
            (true, _) => self.restore_moves(&after_else),
            (false, true) => self.restore_moves(&after_then),
        }
        self.emit(Inst::If { then: then_insts, otherwise: else_insts });
        Ok(())
    }

    fn moves(&self) -> Vec<(bool, Vec<Vec<String>>)> {
        self.scopes.iter().flatten().map(|local| (local.moved, local.moved_fields.clone())).collect()
    }

    fn restore_moves(&mut self, moves: &[(bool, Vec<Vec<String>>)]) {
        for (local, (moved, fields)) in self.scopes.iter_mut().flatten().zip(moves) {
            local.moved = *moved;
            local.moved_fields = fields.clone();
        }
    }

    fn merge_moves(&mut self, a: &[(bool, Vec<Vec<String>>)], b: &[(bool, Vec<Vec<String>>)]) {
        for (local, ((moved_a, fields_a), (moved_b, fields_b))) in self.scopes.iter_mut().flatten().zip(a.iter().zip(b)) {
            local.moved = *moved_a || *moved_b;
            local.moved_fields = fields_a.iter().chain(fields_b.iter().filter(|f| !fields_a.contains(f))).cloned().collect();
        }
    }

    fn equalize(&mut self, mine: &[(bool, Vec<Vec<String>>)], other: &[(bool, Vec<Vec<String>>)]) {
        let locals: Vec<(String, Storage, Type)> = self.scopes.iter().flatten().map(|l| (l.name.clone(), l.storage, l.ty.clone())).collect();
        for (k, (name, storage, ty)) in locals.into_iter().enumerate() {
            let ((moved_here, fields_here), (moved_there, fields_there)) = (&mine[k], &other[k]);
            if name == "self" || *moved_here || !self.needs_drop(&ty) {
                continue;
            }
            if *moved_there {
                if fields_here.is_empty() {
                    self.address_of_storage(storage);
                    self.emit_drop(&ty);
                } else {
                    self.drop_remaining(storage, &ty, fields_here, &[]);
                }
                continue;
            }
            for path in fields_there.iter().filter(|p| !fields_here.iter().any(|q| p.starts_with(q))) {
                let nested: Vec<Vec<String>> = fields_here.iter().filter(|q| q.starts_with(path) && q.len() > path.len()).map(|q| q[path.len()..].to_vec()).collect();
                let Some((field_storage, field_ty)) = self.field_place(storage, &ty, path) else { continue };
                if nested.is_empty() {
                    if self.needs_drop(&field_ty) {
                        self.address_of_storage(field_storage);
                        self.emit_drop(&field_ty);
                    }
                } else {
                    self.drop_remaining(field_storage, &field_ty, &nested, &[]);
                }
            }
        }
    }

    fn field_place(&self, storage: Storage, ty: &Type, path: &[String]) -> Option<(Storage, Type)> {
        path.iter().try_fold((storage, ty.clone()), |(storage, ty), name| {
            let (offset, field_ty) = layout::field_offset(&self.generator.types, &ty, name)?;
            let storage = match storage {
                Storage::Frame(disp) => Storage::Frame(disp + offset as i32),
                Storage::Indirect { slot, offset: base } => Storage::Indirect { slot, offset: base + offset as i32 },
            };
            Some((storage, field_ty))
        })
    }

    fn emit_literal(&mut self, value: Value, expected: Option<Type>, span: Span) -> Result<()> {
        let default = if matches!(value, Value::Rational(_)) { "f64" } else { "usize" };
        let ty = expected.filter(|ty| self.generator.types.machine(ty).is_some()).unwrap_or_else(|| self.machine_named(default));
        let name = self.program().type_name(&self.generator.types.scalar_base(&ty));
        let bytes = self.generator.evaluator.literal(&name, &value, span)?;
        self.emit(Inst::Literal(bytes));
        Ok(())
    }

    fn temp(&mut self) -> i32 {
        self.temps.pop().unwrap_or_else(|| self.alloc(layout::SLOT))
    }

    fn emit_op(&mut self, id: FnId, bindings: &[(ParamId, GenericArg)], arguments: &[(&Expr, Type)]) -> Result<()> {
        let mut operands = Vec::new();
        for (argument, ty) in arguments {
            let size = self.layout(ty).size;
            let width = Width::of_size(size).ok_or_else(|| Diagnostic::new(argument.span, "an op takes values that fit a register"))?;
            let offset = self.temp();
            self.expected = Some(ty.clone());
            self.emit_scalar(argument)?;
            self.emit(Inst::StoreFrame { offset, width });
            operands.push(Operand { offset, size });
        }
        self.temps.extend(operands.iter().map(|operand| operand.offset));
        let op = self.generator.op(id, bindings);
        self.emit(Inst::Op { op, operands, produces: true });
        Ok(())
    }

    fn compile_time(&self, expr: &Expr) -> Option<Result<Value>> {
        if written_decimal(expr) && !matches!(expr.kind, ExprKind::Rational(_)) {
            return Some(crate::ideal::eval::Evaluator::new(&self.program().world).evaluate(expr, None));
        }
        crate::ideal::eval::compile_time(&self.program().world, &self.scope(), expr)
    }

    fn emit_scalar(&mut self, expr: &Expr) -> Result<()> {
        let expected = self.expected.take();
        if let Some(value) = self.compile_time(expr) {
            return match value? {
                Value::Boolean(value) => self.emit_literal(Value::Boolean(value), Some(self.bool_type()), expr.span),
                value => self.emit_literal(value, expected, expr.span),
            };
        }
        match &expr.kind {
            ExprKind::Match { scrutinee, arms } => {
                let desugared = self.desugared_match(scrutinee, arms, expr.span)?;
                self.expected = expected;
                self.emit_scalar(&desugared)
            }
            ExprKind::Slice { .. } => Err(Diagnostic::new(expr.span, "a slice must be borrowed: write `&a[low..high]`")),
            ExprKind::Integer(value) => self.emit_literal(Value::Integer(value.clone()), expected, expr.span),
            ExprKind::Unary(UnaryOp::Negate, inner) if matches!(inner.kind, ExprKind::Integer(_)) => {
                let ExprKind::Integer(value) = &inner.kind else { unreachable!() };
                self.emit_literal(Value::Integer(-value.clone()), expected, expr.span)
            }
            ExprKind::Bool(value) => self.emit_literal(Value::Boolean(*value), Some(self.bool_type()), expr.span),
            ExprKind::Rational(value) => self.emit_literal(Value::Rational(value.clone()), expected, expr.span),
            ExprKind::Unary(UnaryOp::Negate, inner) if matches!(inner.kind, ExprKind::Rational(_)) => {
                let ExprKind::Rational(value) = &inner.kind else { unreachable!() };
                self.emit_literal(Value::Rational(-value.clone()), expected, expr.span)
            }
            ExprKind::Char(_) | ExprKind::Interpolated(_) | ExprKind::List(_) => Err(Diagnostic::new(expr.span, "this only exists in ideal code")),
            ExprKind::Unit => Ok(()),
            ExprKind::Path(path) if path.segments.len() == 1 && self.lookup(&path.segments[0].name.name).is_some() => self.load_place(expr),
            ExprKind::SelfValue | ExprKind::Field(..) | ExprKind::Index(..) => self.load_place(expr),
            ExprKind::Path(_) | ExprKind::Associated(..) => self.emit_item_value(expr),
            ExprKind::Unary(UnaryOp::Deref, inner) => {
                let ty = self.type_of(expr)?;
                self.emit_scalar(inner)?;
                if let Some(width) = self.scalar_width(&ty) {
                    self.emit(Inst::Load { offset: 0, width });
                }
                Ok(())
            }
            ExprKind::Unary(UnaryOp::Ref(_), inner) => self.emit_address(inner),
            ExprKind::Unary(UnaryOp::Not, inner) => {
                self.emit_scalar(inner)?;
                self.emit(Inst::ToB);
                self.emit(Inst::Const(0));
                self.emit(Inst::Equal);
                Ok(())
            }
            ExprKind::Unary(UnaryOp::Negate, inner) => {
                let ty = self.type_of(inner)?;
                let base = self.generator.types.scalar_base(&ty);
                let (id, bindings) = self.generator.types.op_for("neg", std::slice::from_ref(&base), None).ok_or_else(|| self.missing_op("neg", "-", &[&ty], expr.span))?;
                self.emit_op(id, &bindings, &[(inner, ty)])
            }
            ExprKind::Binary(op, left, right) => self.emit_binary(*op, left, right, expected),
            ExprKind::Cast(inner, target) => {
                if self.variant_cast(inner, target)?.is_some() {
                    return self.load_place(expr);
                }
                let source = self.type_of(inner)?;
                let target = self.lower_type(target)?;
                let (from, to) = (self.generator.types.scalar_base(&source), self.generator.types.scalar_base(&target));
                let converts = self.generator.types.machine(&from).is_some() && self.generator.types.machine(&to).is_some() && from != to;
                if !converts {
                    self.expected = Some(target);
                    return self.emit_scalar(inner);
                }
                let (id, bindings) = self.generator.types.op_for("cast", std::slice::from_ref(&from), Some(&to)).ok_or_else(|| self.missing_op("cast", "as", &[&source, &target], expr.span))?;
                self.emit_op(id, &bindings, &[(inner, source)])
            }
            ExprKind::Is(subject, path) => {
                let subject_type = self.aggregate_type(subject)?;
                let (index, _) = layout::variant_index(&self.generator.types, &subject_type, &path.segments.last().unwrap().name.name)
                    .ok_or_else(|| Diagnostic::new(path.span, "unknown variant"))?;
                self.emit_aggregate_address(subject)?;
                self.emit(Inst::Load { offset: 0, width: Width::B8 });
                self.emit(Inst::ToB);
                self.emit(Inst::Const(index as i64));
                self.emit(Inst::Equal);
                Ok(())
            }
            ExprKind::Call { .. } | ExprKind::MethodCall { .. } | ExprKind::Block(_) | ExprKind::If { .. } | ExprKind::Update { .. } | ExprKind::Str(_) | ExprKind::StructLit { .. } => {
                let ty = match (self.type_of(expr)?, expected) {
                    (Type::Integer | Type::Rational, Some(expected)) => expected,
                    (ty, _) => ty,
                };
                let temp = self.alloc(self.layout(&ty));
                self.emit_into(expr, temp, &ty)?;
                if let Some(width) = self.scalar_width(&ty) {
                    self.emit(Inst::LoadFrame { offset: temp, width });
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
        if let Some(width) = self.scalar_width(&ty) {
            self.emit(Inst::Load { offset: 0, width });
        }
        Ok(())
    }

    fn emit_item_value(&mut self, expr: &Expr) -> Result<()> {
        let (ty, segment) = match &expr.kind {
            ExprKind::Associated(ty, segments) => (self.lower_type(ty)?, segments.last().cloned()),
            ExprKind::Path(path) => match self.scope().resolve_path(path)? {
                Resolved::Item(ItemRef::Const(id)) => {
                    let decl = self.program().const_decl(id);
                    self.expected = Some(decl.ty.clone());
                    return self.emit_scalar(&decl.value);
                }
                Resolved::Associated(ty, rest) => (self.subst(&ty), rest.last().cloned()),
                _ => return Err(Diagnostic::new(expr.span, "this path is not a runtime value")),
            },
            _ => unreachable!(),
        };
        let Some(segment) = segment else { return Err(Diagnostic::new(expr.span, "expected an associated item")) };
        let name = segment.name.name.as_str();
        if matches!(ty, Type::Null) && name == "null" {
            self.emit(Inst::Const(0));
            return Ok(());
        }
        if let Type::Named(id, _) | Type::Machine(id) = &ty {
            for (_, imp) in self.program().impls_of(*id) {
                if let Some(constant) = imp.consts.iter().copied().find(|c| self.program().const_decl(*c).name == name) {
                    let decl = self.program().const_decl(constant);
                    self.expected = Some(decl.ty.substitute_self(&ty));
                    return self.emit_scalar(&decl.value);
                }
            }
        }
        Err(Diagnostic::new(expr.span, format!("`{}` has no runtime value `{name}`", self.program().type_name(&ty))))
    }

    fn emit_binary(&mut self, op: BinaryOp, left: &Expr, right: &Expr, expected: Option<Type>) -> Result<()> {
        match op {
            BinaryOp::And | BinaryOp::Or => {
                self.emit_scalar(left)?;
                self.open();
                self.emit_scalar(right)?;
                let rest = self.close();
                let (then, otherwise) = if op == BinaryOp::And { (rest, Vec::new()) } else { (Vec::new(), rest) };
                self.emit(Inst::If { then, otherwise });
                return Ok(());
            }
            BinaryOp::Implies | BinaryOp::Iff => return Err(Diagnostic::new(left.span, "logical connectives have no runtime value")),
            _ => {}
        }
        let left_type = self.type_of(left)?;
        let right_type = self.type_of(right)?;
        let operand_type = if left_type.is_literal() && !(right_type.is_literal() && matches!(left_type, Type::Rational)) { right_type } else { left_type };
        if matches!(op, BinaryOp::Eq | BinaryOp::Ne) && self.scalar_width(&operand_type).is_none() && self.layout(&operand_type).size > 0 {
            return self.emit_equality(op == BinaryOp::Ne, left, right, &operand_type);
        }
        let operand_type = match (&operand_type, expected) {
            (Type::Integer | Type::Rational, Some(expected)) if self.generator.types.machine(&expected).is_some() => expected,
            (Type::Integer, _) => self.machine_named("usize"),
            (Type::Rational, _) => self.machine_named("f64"),
            _ => operand_type,
        };
        let base = self.generator.types.scalar_base(&operand_type);
        let (name, symbol) = operator(op).ok_or_else(|| Diagnostic::new(left.span, "this operator only exists in ideal code"))?;
        if let Some((id, bindings)) = self.generator.types.op_for(name, &[base.clone(), base], None) {
            return self.emit_op(id, &bindings, &[(left, operand_type.clone()), (right, operand_type)]);
        }
        let compare = match op {
            BinaryOp::Eq => Inst::Equal,
            BinaryOp::Ne => Inst::Unequal,
            _ => return Err(self.missing_op(name, symbol, &[&operand_type, &operand_type], left.span)),
        };
        self.expected = Some(operand_type.clone());
        self.emit_scalar(left)?;
        self.emit(Inst::Push);
        self.expected = Some(operand_type);
        self.emit_scalar(right)?;
        self.emit(Inst::Pop);
        self.emit(compare);
        Ok(())
    }

    fn emit_equality(&mut self, negated: bool, left: &Expr, right: &Expr, ty: &Type) -> Result<()> {
        let size = self.layout(ty).size;
        let first = self.alloc(Layout::new(size, 8));
        let second = self.alloc(Layout::new(size, 8));
        self.emit_into(left, first, ty)?;
        self.emit_into(right, second, ty)?;
        self.emit_frame_equal(ty, first, second)?;
        if negated {
            self.emit(Inst::Push);
            self.emit(Inst::Const(0));
            self.emit(Inst::Pop);
            self.emit(Inst::Equal);
        }
        Ok(())
    }

    fn emit_frame_equal(&mut self, ty: &Type, first: i32, second: i32) -> Result<()> {
        if let Some(width) = self.scalar_width(ty) {
            self.emit(Inst::LoadFrame { offset: first, width });
            self.emit(Inst::Push);
            self.emit(Inst::LoadFrame { offset: second, width });
            self.emit(Inst::Pop);
            self.emit(Inst::Equal);
            return Ok(());
        }
        match ty {
            Type::Union(members) => {
                let member = members.iter().find(|m| !m.is_shape()).unwrap_or(&members[0]).clone();
                return self.emit_frame_equal(&member, first, second);
            }
            Type::Shape(inner) => return self.emit_frame_equal(inner, first, second),
            Type::Named(..) => {
                if let Some(inner) = self.generator.types.underlying(ty) {
                    return self.emit_frame_equal(&inner, first, second);
                }
                if let Some(fields) = self.generator.types.struct_fields(ty) {
                    let compared: Vec<(u32, Type)> = fields
                        .iter()
                        .filter_map(|(name, _, _)| layout::field_offset(&self.generator.types, ty, name))
                        .filter(|(_, field_ty)| self.layout(field_ty).size > 0)
                        .collect();
                    return self.emit_fields_equal(&compared, first, second);
                }
                if let Some(variants) = self.generator.types.variants(ty) {
                    self.emit(Inst::LoadFrame { offset: first, width: Width::B8 });
                    self.emit(Inst::Push);
                    self.emit(Inst::LoadFrame { offset: second, width: Width::B8 });
                    self.emit(Inst::Pop);
                    self.emit(Inst::Equal);
                    let payloads: Vec<(usize, Type)> = variants.into_iter().enumerate().filter_map(|(k, (_, payload))| payload.map(|p| (k, p))).filter(|(_, p)| self.layout(p).size > 0).collect();
                    if payloads.is_empty() {
                        return Ok(());
                    }
                    self.open();
                    self.emit_payloads_equal(&payloads, first, second)?;
                    let then = self.close();
                    self.emit(Inst::If { then, otherwise: Vec::new() });
                    return Ok(());
                }
            }
            _ => {}
        }
        self.emit(Inst::Const(1));
        Ok(())
    }

    fn emit_fields_equal(&mut self, fields: &[(u32, Type)], first: i32, second: i32) -> Result<()> {
        let Some(((offset, field_ty), rest)) = fields.split_first() else {
            self.emit(Inst::Const(1));
            return Ok(());
        };
        self.emit_frame_equal(field_ty, first + *offset as i32, second + *offset as i32)?;
        if rest.is_empty() {
            return Ok(());
        }
        self.open();
        self.emit_fields_equal(rest, first, second)?;
        let then = self.close();
        self.emit(Inst::If { then, otherwise: Vec::new() });
        Ok(())
    }

    fn emit_payloads_equal(&mut self, payloads: &[(usize, Type)], first: i32, second: i32) -> Result<()> {
        let Some(((index, payload), rest)) = payloads.split_first() else {
            self.emit(Inst::Const(1));
            return Ok(());
        };
        self.emit(Inst::LoadFrame { offset: first, width: Width::B8 });
        self.emit(Inst::Push);
        self.emit(Inst::Const(*index as i64));
        self.emit(Inst::Pop);
        self.emit(Inst::Equal);
        let offset = layout::payload_offset() as i32;
        self.open();
        self.emit_frame_equal(payload, first + offset, second + offset)?;
        let then = self.close();
        self.open();
        self.emit_payloads_equal(rest, first, second)?;
        let otherwise = self.close();
        self.emit(Inst::If { then, otherwise });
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
                let aggregate = self.emit_aggregate_address(base)?;
                let (offset, _) = layout::field_offset(&self.generator.types, &aggregate, &name.name).ok_or_else(|| Diagnostic::new(name.span, format!("no field `{}` on `{}`", name.name, self.program().type_name(&aggregate))))?;
                if offset != 0 {
                    self.emit(Inst::AddConst(offset as i64));
                }
                Ok(())
            }
            ExprKind::Index(base, index) => {
                let aggregate = self.emit_aggregate_address(base)?;
                let element = match &aggregate {
                    Type::ArrayHead { element, .. } => (**element).clone(),
                    other => return Err(Diagnostic::new(expr.span, format!("`{}` cannot be indexed", self.program().type_name(other)))),
                };
                let size = self.layout(&element).size as i64;
                self.emit(Inst::Push);
                self.emit_scalar(index)?;
                self.emit(Inst::ToB);
                self.emit(Inst::Const(size));
                self.emit(Inst::Multiply);
                self.emit(Inst::Pop);
                self.emit(Inst::Add);
                Ok(())
            }
            ExprKind::Unary(UnaryOp::Deref, inner) => self.emit_scalar(inner),
            ExprKind::Cast(inner, target) => {
                self.emit_address(inner)?;
                if let Some((_, payload_offset)) = self.variant_cast(inner, target)? {
                    self.emit(Inst::AddConst(payload_offset as i64));
                }
                Ok(())
            }
            _ => {
                let ty = self.type_of(expr)?;
                let temp = self.alloc(self.layout(&ty));
                self.emit_into(expr, temp, &ty)?;
                self.emit(Inst::Frame(temp));
                Ok(())
            }
        }
    }

    fn path_variant(&self, path: &ast::Path) -> Result<Option<(Type, String)>> {
        if path.segments.len() == 1 && self.lookup(&path.segments[0].name.name).is_some() {
            return Ok(None);
        }
        let Ok(Resolved::Associated(ty, rest)) = self.scope().resolve_path(path) else { return Ok(None) };
        let ty = self.subst(&ty);
        let Some(segment) = rest.last() else { return Ok(None) };
        Ok(layout::variant_index(&self.generator.types, &ty, &segment.name.name).map(|_| (ty, segment.name.name.clone())))
    }

    fn desugared_match(&self, scrutinee: &Expr, arms: &[ast::MatchArm], span: Span) -> Result<Expr> {
        let aggregate = self.aggregate_type(scrutinee)?;
        let variants = self.generator.types.variants(&aggregate).ok_or_else(|| Diagnostic::new(scrutinee.span, format!("`{}` is not a pattern type", self.program().type_name(&aggregate))))?;
        let names: Vec<String> = variants.into_iter().map(|(name, _)| name).collect();
        crate::syntax::desugar::match_to_if(scrutinee, arms, &names, span)
    }

    fn emit_aggregate_address(&mut self, base: &Expr) -> Result<Type> {
        let base_type = self.type_of(base)?;
        let (mut ty, through_pointer) = self.deref_type(&base_type);
        if through_pointer {
            self.emit_scalar(base)?;
        } else {
            self.emit_address(base)?;
        }
        loop {
            match self.deref_type(&ty) {
                (inner, true) => {
                    self.emit(Inst::Load { offset: 0, width: self.pointer() });
                    ty = inner;
                }
                _ => return Ok(ty),
            }
        }
    }

    fn aggregate_type(&self, base: &Expr) -> Result<Type> {
        let mut ty = self.type_of(base)?;
        loop {
            match self.deref_type(&ty) {
                (inner, true) => ty = inner,
                (ty, false) => return Ok(ty),
            }
        }
    }

    fn variant_cast(&self, inner: &Expr, target: &ast::TypeExpr) -> Result<Option<(Type, u32)>> {
        let ast::TypeKind::Path(path) = &target.kind else { return Ok(None) };
        let [segment] = path.segments.as_slice() else { return Ok(None) };
        let aggregate = self.aggregate_type(inner)?;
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
            ExprKind::Match { scrutinee, arms } => self.type_of(&self.desugared_match(scrutinee, arms, expr.span)?)?,
            ExprKind::Integer(_) => Type::Integer,
            ExprKind::Rational(_) => Type::Rational,
            ExprKind::Char(_) | ExprKind::Interpolated(_) | ExprKind::List(_) => return Err(Diagnostic::new(expr.span, "this only exists in ideal code")),
            ExprKind::Bool(_) | ExprKind::Is(..) => self.bool_type(),
            ExprKind::Str(_) => match self.program().prelude.get("str") {
                Some(ItemRef::Type(id)) => Type::Named(*id, Vec::new()),
                _ => return Err(Diagnostic::new(expr.span, "string literals need `std::str`")),
            },
            ExprKind::Slice { base, .. } => match self.aggregate_type(base)? {
                Type::ArrayHead { element, .. } => Type::ArrayHead { element, length: Place { root: PlaceRoot::Result, projections: Vec::new() } },
                other => return Err(Diagnostic::new(expr.span, format!("`{}` cannot be sliced", self.program().type_name(&other)))),
            },
            ExprKind::Unit => Type::Unit,
            ExprKind::SelfValue => self.lookup("self").map(|l| l.ty.clone()).ok_or_else(|| Diagnostic::new(expr.span, "no `self` here"))?,
            ExprKind::Path(path) => {
                if let [single] = path.segments.as_slice() {
                    if let Some((_, ty)) = self.inferred.borrow().iter().rev().find(|(name, _)| *name == single.name.name) {
                        return Ok(ty.clone());
                    }
                    if let Some(local) = self.lookup(&single.name.name) {
                        return Ok(local.ty.clone());
                    }
                }
                if let Some((ty, variant)) = self.path_variant(path)? {
                    return self.infer_variant(&ty, &variant, &[], None);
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
                let aggregate = self.aggregate_type(base)?;
                layout::field_offset(&self.generator.types, &aggregate, &name.name).map(|(_, ty)| ty).ok_or_else(|| Diagnostic::new(name.span, format!("no field `{}` on `{}`", name.name, self.program().type_name(&aggregate))))?
            }
            ExprKind::Index(base, _) => {
                let aggregate = self.aggregate_type(base)?;
                match aggregate {
                    Type::ArrayHead { element, .. } => *element,
                    other => return Err(Diagnostic::new(expr.span, format!("`{}` cannot be indexed", self.program().type_name(&other)))),
                }
            }
            _ if self.compile_time(expr).is_some() => match self.compile_time(expr).expect("checked above")? {
                Value::Boolean(_) => self.bool_type(),
                Value::Rational(_) => Type::Rational,
                _ => Type::Integer,
            },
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
                BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Rem | BinaryOp::BitAnd | BinaryOp::BitOr | BinaryOp::BitXor | BinaryOp::Shl | BinaryOp::Shr => {
                    let left = self.type_of(left)?;
                    if left.is_literal() { self.type_of(right)? } else { left }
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
            ExprKind::Block(block) | ExprKind::Update { body: block, .. } => self.block_type(block)?,
            ExprKind::If { then, otherwise, .. } => {
                let then_type = self.block_type(then)?;
                match otherwise {
                    Some(otherwise) => {
                        let else_type = self.type_of(otherwise)?;
                        if matches!(then_type, Type::Never) { else_type } else { then_type }
                    }
                    None if then.tail.is_some() && !matches!(then_type, Type::Never) => then_type,
                    None => Type::Unit,
                }
            }
            ExprKind::TypeOf(_) | ExprKind::Old(_) | ExprKind::Plane(_) | ExprKind::Forall { .. } | ExprKind::Type(_) => {
                return Err(Diagnostic::new(expr.span, "ideal expressions have no runtime type"));
            }
        })
    }

    fn block_type(&self, block: &ast::Block) -> Result<Type> {
        let mark = self.inferred.borrow().len();
        for stmt in &block.stmts {
            let StmtKind::Let { ideal: false, pattern, ty, init } = &stmt.kind else { continue };
            match pattern {
                Pattern::Binding(name) => {
                    let ty = match ty {
                        Some(ty) => self.lower_type(ty)?,
                        None => match self.type_of(init)? {
                            Type::Integer => self.machine_named("usize"),
                Type::Rational => self.machine_named("f64"),
                            other => other,
                        },
                    };
                    self.inferred.borrow_mut().push((name.name.clone(), ty));
                }
                Pattern::Destructure(names) => {
                    let (aggregate, _) = self.deref_type(&self.type_of(init)?);
                    for name in names {
                        if let Some((_, field_ty)) = layout::field_offset(&self.generator.types, &aggregate, &name.name) {
                            self.inferred.borrow_mut().push((name.name.clone(), field_ty));
                        }
                    }
                }
            }
        }
        let result = match &block.tail {
            Some(tail) => self.type_of(tail),
            None if block.stmts.iter().any(|s| self.diverges(s)) => Ok(Type::Never),
            None => Ok(Type::Unit),
        };
        self.inferred.borrow_mut().truncate(mark);
        result
    }

    fn diverges(&self, stmt: &Stmt) -> bool {
        match &stmt.kind {
            StmtKind::Return(_) | StmtKind::Break | StmtKind::Continue => true,
            StmtKind::Expr { expr, .. } => matches!(self.type_of(expr), Ok(Type::Never)),
            _ => false,
        }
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
            Callee::Variant(ty, variant) => self.infer_variant(ty, variant, args, None)?,
            Callee::Alias(ty) => ty.clone(),
            Callee::Builtin(Builtin::Panic) => Type::Never,
            Callee::Builtin(Builtin::SizeOf) => self.machine_named("usize"),
            Callee::Builtin(Builtin::ShareCount) | Callee::IntegerFrom => Type::Integer,
            Callee::Builtin(_) => Type::Unit,
            Callee::Uninit(ty) => ty.clone(),
        })
    }

    fn resolve_callee(&self, callee: &Expr, args: &[Expr]) -> Result<Callee> {
        match &callee.kind {
            ExprKind::Path(path) => match self.scope().resolve_path(path)? {
                Resolved::Item(ItemRef::Fn(id)) => {
                    let bindings = if matches!(self.program().fn_decl(id).body, ast::FnBody::Lemma(_)) { Vec::new() } else { self.infer_bindings(id, &[], None, &path.segments.last().unwrap().generics, args)? };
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
                return Ok(Callee::Uninit(ty.clone()));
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
                    let bindings = if matches!(self.program().fn_decl(method).body, ast::FnBody::Lemma(_)) { impl_bindings } else { self.infer_bindings(method, &impl_bindings, Some(ty), &segment.generics, args)? };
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
                Type::Rational => self.machine_named("f64"),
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
                self.emit(Inst::Const(index as i64));
                self.emit(Inst::StoreFrame { offset: dest, width: Width::B8 });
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
                    None => {
                        self.expected = Some(inner);
                        self.emit_scalar(arg)
                    }
                }
            }
            Callee::Uninit(_) => Ok(()),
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
            self.emit(Inst::StoreFrame { offset: dest, width });
        }
    }

    fn emit_builtin(&mut self, builtin: Builtin, args: &[Expr], span: Span) -> Result<()> {
        match builtin {
            Builtin::Panic => {
                self.emit(Inst::Panic);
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
                self.emit_address(b)?;
                self.emit(Inst::Push);
                self.emit_address(a)?;
                self.emit(Inst::CopyToFrame { offset: temp, size });
                self.emit(Inst::Pop);
                self.emit(Inst::Copy(size));
                self.emit(Inst::Swap);
                self.emit(Inst::CopyFromFrame { offset: temp, size });
                for arg in [a, b] {
                    let ExprKind::Path(path) = &arg.kind else { continue };
                    let [single] = path.segments.as_slice() else { continue };
                    let dead = self.generator.program.swapped_dead.lock().expect("swapped set").contains(&arg.span);
                    let Some(local) = self.scopes.iter_mut().rev().flat_map(|scope| scope.iter_mut().rev()).find(|local| local.name == single.name.name) else { continue };
                    local.moved = dead;
                    if !dead {
                        local.ty = match local.ty.clone() {
                            Type::Shape(inner) => *inner,
                            other => other,
                        };
                    }
                }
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
                self.emit(Inst::Const(size as i64));
                Ok(())
            }
            Builtin::ShareCount => {
                self.emit(Inst::Const(0));
                Ok(())
            }
            other => Err(Diagnostic::new(span, format!("`{other:?}` cannot be called at runtime"))),
        }
    }

    fn emit_user_call(&mut self, id: FnId, mut bindings: Vec<(ParamId, GenericArg)>, mut self_type: Option<Type>, receiver: Option<&Expr>, args: &[Expr], dest: Option<i32>, ty: &Type) -> Result<()> {
        let decl = self.program().fn_decl(id);
        if matches!(decl.body, ast::FnBody::Lemma(_)) {
            return Ok(());
        }
        let ret = match &self_type {
            Some(self_type) => decl.ret.substitute_self(self_type),
            None => decl.ret.clone(),
        }
        .substitute_params(&bindings);
        if ret.has_params() && !ty.has_params() {
            let placeholders = self_type.as_ref().map(|t| self.generator.types.placeholders_of(t)).unwrap_or_default();
            self.generator.types.unify_infer(&ret, ty, &mut bindings, &placeholders);
            self_type = self_type.map(|t| t.substitute_params(&bindings));
        }
        let substitute = |t: &Type| -> Type {
            let t = match &self_type {
                Some(self_type) => t.substitute_self(self_type),
                None => t.clone(),
            };
            t.substitute_params(&bindings)
        };
        let mut staged: Vec<(i32, u32)> = Vec::new();
        if let Some(receiver) = receiver {
            let temp = self.alloc(layout::SLOT);
            self.receiver_address(receiver, self_type.as_ref().expect("method self type"))?;
            self.emit(Inst::StoreFrame { offset: temp, width: self.pointer() });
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
                self.emit(Inst::StoreFrame { offset: temp, width: self.pointer() });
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
        let callee = self.generator.instance(Instance { id, bindings, self_type });
        self.emit(Inst::Reserve(total as i32));
        let mut offset = 0;
        for (temp, size) in &staged {
            self.emit(Inst::Frame(*temp));
            self.emit(Inst::CopyToOutgoing { offset, size: *size });
            offset += *size as i32;
        }
        self.emit(Inst::Frame(result));
        self.emit(Inst::Call(callee));
        self.emit(Inst::Release(total as i32));
        Ok(())
    }

    fn receiver_address(&mut self, receiver: &Expr, self_type: &Type) -> Result<()> {
        let mut ty = self.type_of(receiver)?;
        self.emit_address(receiver)?;
        while !self.generator.types.same(&ty.erase_places(), &self_type.erase_places()) {
            match self.deref_type(&ty) {
                (inner, true) => {
                    self.emit(Inst::Load { offset: 0, width: self.pointer() });
                    ty = inner;
                }
                _ => break,
            }
        }
        Ok(())
    }
}

fn written(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Integer(_) | ExprKind::Rational(_) => true,
        ExprKind::Unary(UnaryOp::Negate, inner) => written(inner),
        ExprKind::Binary(_, left, right) => written(left) && written(right),
        _ => false,
    }
}

fn mentions_decimal(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Rational(_) => true,
        ExprKind::Unary(_, inner) => mentions_decimal(inner),
        ExprKind::Binary(_, left, right) => mentions_decimal(left) || mentions_decimal(right),
        _ => false,
    }
}

fn written_decimal(expr: &Expr) -> bool {
    written(expr) && mentions_decimal(expr)
}

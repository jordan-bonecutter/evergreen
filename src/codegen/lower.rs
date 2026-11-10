use super::core::{self, Body, LocalId, Location, Statement, Value, ValueKind};
use super::ir::{FnRef, Width};
use super::layout::{self, Layout};
use super::{Generator, Instance};
use crate::check::types::operator;
use crate::diagnostics::{Diagnostic, Result};
use crate::ideal::value::Value as Ideal;
use crate::model::decls::*;
use crate::model::resolve::scope::{GenericInScope, Resolved, Scope};
use crate::model::types::*;
use crate::program::loader::ModuleId;
use crate::source::Span;
use crate::syntax::ast::{self, BinaryOp, Expr, ExprKind, Pattern, Stmt, StmtKind, UnaryOp};
use crate::syntax::desugar;

struct Local {
    name: String,
    ty: Type,
    place: core::Location,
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
    locals: Vec<core::Local>,
    receiver: Option<LocalId>,
    parameters: Vec<LocalId>,
    ret: Type,
    blocks: Vec<Vec<Statement>>,
    inferred: std::cell::RefCell<Vec<(String, Type)>>,
    loop_scopes: Vec<usize>,
    allocator: Option<core::Location>,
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
const NOTHING: Layout = Layout::new(0, 1);

pub fn lower_function(generator: &mut Generator, instance: &Instance) -> Result<core::Function> {
    let decl = generator.program.fn_decl(instance.id);
    let (outer, module) = match decl.owner {
        Some(Owner::Impl(imp)) => (generator.program.impl_decl(imp).generics.clone(), generator.program.impl_decl(imp).module),
        Some(Owner::Trait(t)) => (generator.program.trait_decl(t).generics.clone(), generator.program.trait_decl(t).module),
        None => (Vec::new(), decl.module),
    };
    let generics = outer.iter().chain(decl.generics.iter()).map(|g| GenericInScope { name: g.name.clone(), id: g.id, kind: g.kind.clone() }).collect();
    let mut lowering = Lowering { generator, module, generics, bindings: instance.bindings.clone(), self_type: instance.self_type.clone(), scopes: vec![Vec::new()], locals: Vec::new(), receiver: None, parameters: Vec::new(), ret: Type::Unit, blocks: vec![Vec::new()], inferred: std::cell::RefCell::new(Vec::new()), loop_scopes: Vec::new(), allocator: None };
    lowering.ret = lowering.subst(&decl.ret);
    let body = lowering.function(instance.id)?;
    let result = lowering.layout(&lowering.ret);
    Ok(core::Function { locals: lowering.locals, receiver: lowering.receiver, parameters: lowering.parameters, result, body })
}

fn direct(place: &Location) -> bool {
    match place {
        Location::Local(_) => true,
        Location::Offset(base, _) => direct(base),
        Location::Element { .. } | Location::Pointee(_) => false,
    }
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

    fn local(&mut self, name: &str, layout: Layout) -> LocalId {
        self.locals.push(core::Local { name: name.to_owned(), layout });
        LocalId(self.locals.len() as u32 - 1)
    }

    fn temp(&mut self, ty: &Type) -> Location {
        let layout = self.layout(ty);
        Location::Local(self.local("", layout))
    }

    fn pointer(&self) -> Layout {
        layout::pointer(&self.generator.types)
    }

    fn truth(&self) -> Layout {
        self.layout(&self.bool_type())
    }

    fn read(&self, place: &Location, ty: &Type) -> Value {
        place.clone().read(self.layout(ty))
    }

    fn word(&self, word: i64, layout: Layout) -> Value {
        Value { kind: ValueKind::Word(word), layout }
    }

    fn emit(&mut self, statement: Statement) {
        self.blocks.last_mut().expect("open block").push(statement);
    }

    fn store(&mut self, place: Location, value: Value) {
        self.emit(Statement::Assign { place, value });
    }

    fn open(&mut self) {
        self.blocks.push(Vec::new());
    }

    fn close(&mut self) -> Vec<Statement> {
        self.blocks.pop().expect("open block")
    }

    fn mark(&self) -> usize {
        self.blocks.last().expect("open block").len()
    }

    fn settled(&self, value: &Value) -> bool {
        match &value.kind {
            ValueKind::Nothing | ValueKind::Literal(_) | ValueKind::Word(_) | ValueKind::Data(_) => true,
            ValueKind::Read(Location::Local(id)) => self.locals[id.0 as usize].name.is_empty(),
            ValueKind::Resized(inner) => self.settled(inner),
            _ => false,
        }
    }

    fn settle(&mut self, values: &mut [Value], mark: usize) {
        if self.mark() == mark {
            return;
        }
        let mut at = mark;
        for value in values.iter_mut() {
            if self.settled(value) {
                continue;
            }
            let kept = Location::Local(self.local("", value.layout));
            let taken = std::mem::replace(value, kept.clone().read(value.layout));
            self.blocks.last_mut().expect("open block").insert(at, Statement::Assign { place: kept, value: taken });
            at += 1;
        }
    }

    fn pinned(&mut self, place: Location) -> Location {
        if place.stable() {
            return place;
        }
        let pointer = self.pointer();
        let held = Location::Local(self.local("", pointer));
        self.store(held.clone(), Value { kind: ValueKind::Address(place), layout: pointer });
        Location::pointee(held.read(pointer))
    }

    fn pinned_before(&mut self, mark: usize, place: Location) -> Location {
        if self.mark() == mark || direct(&place) {
            return place;
        }
        let pointer = self.pointer();
        let held = Location::Local(self.local("", pointer));
        self.blocks.last_mut().expect("open block").insert(mark, Statement::Assign { place: held.clone(), value: Value { kind: ValueKind::Address(place), layout: pointer } });
        Location::pointee(held.read(pointer))
    }

    fn function(&mut self, id: FnId) -> Result<Body> {
        let decl = self.program().fn_decl(id);
        if decl.receiver != ast::Receiver::None {
            let self_type = self.self_type.clone().expect("method has a self type");
            let pointer = self.pointer();
            let held = self.local("self", pointer);
            self.receiver = Some(held);
            self.scopes[0].push(Local { name: "self".to_owned(), ty: self_type, place: Location::pointee(Location::Local(held).read(pointer)), moved: false, moved_fields: Vec::new() });
        }
        for param in &decl.params {
            let ty = self.subst(&param.ty);
            let held = self.local(&param.name, self.layout(&ty));
            self.parameters.push(held);
            self.scopes[0].push(Local { name: param.name.clone(), ty, place: Location::Local(held), moved: false, moved_fields: Vec::new() });
        }
        match &decl.body {
            ast::FnBody::Block(block) => {
                let ret = self.ret.clone();
                let result = self.temp(&ret);
                let tail_type = self.block(block, Some(&result), Some(&ret))?;
                if !matches!(tail_type, Type::Never) {
                    self.drop_scope(0);
                    let value = self.read(&result, &ret);
                    self.emit(Statement::Return(Some(value)));
                }
                Ok(Body::Statements(self.close()))
            }
            ast::FnBody::Extern(_) | ast::FnBody::Op(_) if decl.op.is_some() => {
                let bindings = self.bindings.clone();
                Ok(Body::Op { op: self.generator.op(id, &bindings), produces: !matches!(decl.ret, Type::Unit | Type::Never) })
            }
            ast::FnBody::Extern(_) | ast::FnBody::Op(_) => self.intrinsic(id),
            ast::FnBody::Lemma(_) => Ok(Body::Statements(Vec::new())),
            ast::FnBody::Abstract => Err(Diagnostic::new(decl.span, format!("`{}` has no body to compile", decl.name))),
        }
    }

    fn intrinsic(&mut self, id: FnId) -> Result<Body> {
        let decl = self.program().fn_decl(id);
        let module_name = self.program().module_path(decl.module);
        let element = decl.generics.first().and_then(|g| self.bindings.iter().find(|(p, _)| *p == g.id)).and_then(|(_, arg)| match arg {
            GenericArg::Type(ty) => Some(self.layout(ty)),
            GenericArg::Ideal(_) => None,
        });
        let element = element.unwrap_or(NOTHING);
        let (pointer, word) = (self.pointer(), self.layout(&self.machine_named("usize")));
        let passed: Vec<Location> = self.parameters.iter().map(|id| Location::Local(*id)).collect();
        let behind = |held: &Location| Location::pointee(held.clone().read(pointer));
        match (module_name.as_str(), decl.name.as_str(), passed.as_slice()) {
            ("std::alloc", "place", [address, value]) => {
                self.store(Location::pointee(address.clone().read(word)), value.clone().read(element));
                self.emit(Statement::Return(Some(address.clone().read(word).resized(pointer))));
            }
            ("std::alloc", "claim_array", [address, length, count]) => {
                self.store(behind(length), count.clone().read(word));
                self.emit(Statement::Return(Some(address.clone().read(word).resized(pointer))));
            }
            ("std::alloc", "address", [data]) => self.emit(Statement::Return(Some(behind(data).read(pointer).resized(word)))),
            ("std::alloc", "disown", [data]) => self.emit(Statement::Return(Some(data.clone().read(pointer).resized(word)))),
            ("std::alloc", "relocate", [data, length, address, count]) => {
                let moved = ValueKind::Differ(Box::new(behind(data).read(pointer)), Box::new(address.clone().read(word)));
                let copy = Statement::Copy { to: Location::pointee(address.clone().read(word)), from: Location::pointee(behind(data).read(pointer)), count: behind(length).read(word), stride: element.size };
                self.emit(Statement::If { condition: Value { kind: moved, layout: self.truth() }, then: vec![copy], otherwise: Vec::new() });
                self.store(behind(data), address.clone().read(word).resized(pointer));
                self.store(behind(length), count.clone().read(word));
            }
            _ => return Err(Diagnostic::new(decl.span, format!("no runtime implementation for extern `{}::{}`", module_name, decl.name))),
        }
        Ok(Body::Statements(self.close()))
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

    fn block(&mut self, block: &ast::Block, dest: Option<&Location>, expected: Option<&Type>) -> Result<Type> {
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
                    Some(dest) => self.into(tail, dest, &ty)?,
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
        let temp = self.temp(ty);
        self.into(expr, &temp, ty)?;
        if self.needs_drop(ty) && !self.is_place(expr) {
            self.drop_at(temp, ty);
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
                let condition = self.scalar(condition, None)?;
                let test = self.close();
                self.open();
                self.loop_scopes.push(self.scopes.len());
                self.block(body, None, None)?;
                self.loop_scopes.pop();
                let body = self.close();
                self.emit(Statement::Loop { test, condition, body });
                Ok(false)
            }
            StmtKind::Break | StmtKind::Continue => {
                let depth = *self.loop_scopes.last().ok_or_else(|| Diagnostic::new(stmt.span, "`break` and `continue` only make sense inside a loop"))?;
                for scope in (depth..self.scopes.len()).rev() {
                    self.drop_scope(scope);
                }
                self.emit(if matches!(stmt.kind, StmtKind::Break) { Statement::Break } else { Statement::Continue });
                Ok(true)
            }
            StmtKind::Return(value) => {
                let ret = self.ret.clone();
                let returned = match value {
                    Some(value) => {
                        let temp = self.temp(&ret);
                        self.into(value, &temp, &ret)?;
                        self.note_move(value);
                        Some(self.read(&temp, &ret))
                    }
                    None => None,
                };
                for scope in (0..self.scopes.len()).rev() {
                    self.drop_scope(scope);
                }
                self.emit(Statement::Return(returned));
                Ok(true)
            }
            StmtKind::Assign { target, value } => {
                self.assign(target, value)?;
                Ok(false)
            }
            StmtKind::Expr { expr, .. } => {
                let ty = self.type_of(expr)?;
                if matches!(ty, Type::Never) {
                    self.scalar(expr, None)?;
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
                let place = Location::Local(self.local(&name.name, self.layout(&ty)));
                self.into(init, &place, &ty)?;
                self.note_move(init);
                self.scopes.last_mut().unwrap().push(Local { name: name.name.clone(), ty, place, moved: false, moved_fields: Vec::new() });
            }
            Pattern::Destructure(names) => {
                let source_type = self.type_of(init)?;
                let (place, aggregate) = self.source(init, &source_type)?;
                for name in names {
                    let (offset, field_ty) = layout::field_offset(&self.generator.types, &aggregate, &name.name).ok_or_else(|| Diagnostic::new(name.span, format!("no field `{}`", name.name)))?;
                    self.scopes.last_mut().unwrap().push(Local { name: name.name.clone(), ty: field_ty, place: place.clone().offset(offset), moved: false, moved_fields: Vec::new() });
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

    fn source(&mut self, expr: &Expr, ty: &Type) -> Result<(Location, Type)> {
        let known = match &expr.kind {
            ExprKind::SelfValue => Some(self.lookup("self").ok_or_else(|| Diagnostic::new(expr.span, "no `self`"))?),
            ExprKind::Path(path) if path.segments.len() == 1 => Some(self.lookup(&path.segments[0].name.name).ok_or_else(|| Diagnostic::new(expr.span, "destructuring needs a local"))?),
            _ => None,
        };
        match known.map(|local| (local.place.clone(), local.ty.clone())) {
            Some((place, ty)) => Ok(self.through_pointer(place, ty)),
            None => {
                let temp = self.temp(ty);
                self.into(expr, &temp, ty)?;
                Ok((temp, ty.clone()))
            }
        }
    }

    fn through_pointer(&mut self, place: Location, ty: Type) -> (Location, Type) {
        let pointer = self.pointer();
        match &ty {
            Type::Ref(_, inner) | Type::Unique(inner, _) | Type::Shared(inner, _) if direct(&place) => (Location::pointee(place.read(pointer)), (**inner).clone()),
            Type::Ref(_, inner) | Type::Unique(inner, _) | Type::Shared(inner, _) => {
                let held = Location::Local(self.local("", pointer));
                self.store(held.clone(), place.read(pointer));
                (Location::pointee(held.read(pointer)), (**inner).clone())
            }
            _ => (place, ty),
        }
    }

    fn assign(&mut self, target: &Expr, value: &Expr) -> Result<()> {
        let ty = self.type_of(target)?;
        let value_type = self.type_of(value)?;
        let stored = if value_type.is_literal() || value_type.has_params() { ty.clone() } else { value_type };
        let direct_store = self.is_scalar(&stored) && !self.needs_drop(&ty);
        if direct_store {
            let mut evaluated = [self.scalar(value, Some(stored.clone()))?.resized(self.layout(&stored))];
            let mark = self.mark();
            let place = self.place(target)?;
            self.settle(&mut evaluated, mark);
            let [evaluated] = evaluated;
            self.store(place, evaluated);
        } else {
            let temp = self.temp(&stored);
            self.into(value, &temp, &stored)?;
            self.drop_previous(target, &ty)?;
            let place = self.place(target)?;
            let kept = self.read(&temp, &stored);
            self.store(place, kept);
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
            let place = self.place(target)?;
            self.drop_at(place, ty);
            return Ok(());
        };
        let (moved, fields, held, local_ty) = (local.moved, local.moved_fields.clone(), local.place.clone(), local.ty.clone());
        if moved || fields.iter().any(|f| path.starts_with(f)) {
            self.clear_moves(name.as_deref().unwrap_or_default(), &path);
            return Ok(());
        }
        let nested: Vec<Vec<String>> = fields.iter().filter(|f| f.starts_with(&path) && f.len() > path.len()).map(|f| f[path.len()..].to_vec()).collect();
        if nested.is_empty() {
            let place = self.place(target)?;
            self.drop_at(place, ty);
        } else if let Some((place, place_ty)) = self.field_place(held, &local_ty, &path) {
            self.drop_remaining(&place, &place_ty, &nested, &[]);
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
        self.generator.machine_named(name)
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

    fn free(&mut self, place: &Location, pointee: &Type) {
        let callee = self.global_free(pointee);
        let pointer = self.pointer();
        let allocator = match &self.allocator {
            Some(allocator) => allocator.clone(),
            None => {
                let allocator = Location::Local(self.local("", NOTHING));
                self.allocator = Some(allocator.clone());
                allocator
            }
        };
        let receiver = Value { kind: ValueKind::Address(allocator), layout: pointer };
        self.emit(Statement::Call { callee, receiver: Some(receiver), arguments: vec![place.clone().read(pointer)], result: None, returns: NOTHING });
    }

    fn drop_at(&mut self, place: Location, ty: &Type) {
        let place = self.pinned(place);
        self.drop_glue(&place, ty);
    }

    fn pointee_of(&mut self, place: &Location) -> Location {
        let pointer = self.pointer();
        if direct(place) {
            return Location::pointee(place.clone().read(pointer));
        }
        let held = Location::Local(self.local("", pointer));
        self.store(held.clone(), place.clone().read(pointer));
        Location::pointee(held.read(pointer))
    }

    fn drop_glue(&mut self, place: &Location, ty: &Type) {
        match ty {
            Type::Unique(inner, _) => {
                let pointee = self.pointee_of(place);
                self.drop_glue(&pointee, inner);
                self.free(place, inner);
            }
            Type::Named(..) => {
                if let Some(imp) = self.generator.types.drop_impl(ty) {
                    let decl = self.program().impl_decl(imp);
                    let method = decl.methods.iter().copied().find(|m| self.program().fn_decl(*m).name == "drop").expect("drop method");
                    let mut bindings = Vec::new();
                    self.generator.types.unify(&decl.target, ty, &mut bindings);
                    let callee = self.generator.instance(Instance { id: method, bindings, self_type: Some(ty.clone()) });
                    let receiver = Value { kind: ValueKind::Address(place.clone()), layout: self.pointer() };
                    self.emit(Statement::Call { callee, receiver: Some(receiver), arguments: Vec::new(), result: None, returns: NOTHING });
                    return;
                }
                if let Some(inner) = self.generator.types.underlying(ty) {
                    return self.drop_glue(place, &inner);
                }
                if let Some(fields) = self.generator.types.struct_fields(ty) {
                    for (name, field_ty, _) in fields {
                        if !self.needs_drop(&field_ty) {
                            continue;
                        }
                        let (offset, _) = layout::field_offset(&self.generator.types, ty, &name).expect("field");
                        self.drop_glue(&place.clone().offset(offset), &field_ty);
                    }
                    return;
                }
                if let Some(variants) = self.generator.types.variants(ty) {
                    let mut arms = Vec::new();
                    for (k, (_, payload)) in variants.iter().enumerate() {
                        let Some(payload) = payload.as_ref().filter(|payload| self.needs_drop(payload)) else { continue };
                        self.open();
                        self.drop_glue(&place.clone().offset(layout::payload_offset()), payload);
                        arms.push((k as i64, self.close()));
                    }
                    if !arms.is_empty() {
                        self.emit(Statement::Switch { on: place.clone().read(layout::TAG), arms, otherwise: Vec::new() });
                    }
                }
            }
            _ => {}
        }
    }

    fn tagged(&self, place: &Location, index: usize) -> Value {
        let tag = place.clone().read(layout::TAG);
        Value { kind: ValueKind::Same(Box::new(tag), Box::new(self.word(index as i64, layout::TAG))), layout: self.truth() }
    }

    fn drop_scope(&mut self, index: usize) {
        let locals: Vec<(Location, Type, Vec<Vec<String>>)> = self.scopes[index].iter().rev().filter(|l| !l.moved && l.name != "self").map(|l| (l.place.clone(), l.ty.clone(), l.moved_fields.clone())).collect();
        for (place, ty, moved) in locals {
            if !self.needs_drop(&ty) {
                continue;
            }
            if moved.is_empty() {
                self.drop_at(place, &ty);
            } else {
                self.drop_remaining(&place, &ty, &moved, &[]);
            }
        }
    }

    fn drop_remaining(&mut self, place: &Location, ty: &Type, moved: &[Vec<String>], prefix: &[String]) {
        let pointee: Vec<String> = prefix.iter().cloned().chain([POINTEE.to_owned()]).collect();
        if moved.contains(&pointee) {
            if let Type::Unique(inner, _) = ty {
                let place = self.pinned(place.clone());
                self.free(&place, inner);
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
            let field = place.clone().offset(offset);
            if moved.iter().any(|m| m.starts_with(&path)) {
                self.drop_remaining(&field, &field_ty, moved, &path);
            } else if self.needs_drop(&field_ty) {
                self.drop_at(field, &field_ty);
            }
        }
    }

    fn composed(&self, expr: &Expr) -> Result<bool> {
        Ok(match &expr.kind {
            ExprKind::StructLit { .. } | ExprKind::Str(_) | ExprKind::Block(_) | ExprKind::Update { .. } | ExprKind::If { .. } | ExprKind::MethodCall { .. } | ExprKind::Match { .. } => true,
            ExprKind::Call { .. } => self.compile_time(expr).is_none(),
            ExprKind::Path(path) => self.path_variant(path)?.is_some(),
            _ => false,
        })
    }

    fn value(&mut self, expr: &Expr, ty: &Type) -> Result<Value> {
        if self.composed(expr)? {
            let temp = self.temp(ty);
            self.into(expr, &temp, ty)?;
            return Ok(self.read(&temp, ty));
        }
        self.plain(expr, ty)
    }

    fn plain(&mut self, expr: &Expr, ty: &Type) -> Result<Value> {
        match &expr.kind {
            ExprKind::Cast(inner, target) if self.variant_cast(inner, target)?.is_some() => {
                let place = self.place(expr)?;
                Ok(self.read(&place, ty))
            }
            _ if self.is_scalar(ty) => Ok(self.scalar(expr, Some(ty.clone()))?.resized(self.layout(ty))),
            ExprKind::Path(_) | ExprKind::Field(..) | ExprKind::Index(..) | ExprKind::SelfValue | ExprKind::Unary(UnaryOp::Deref, _) | ExprKind::Cast(..) => {
                let place = self.place(expr)?;
                Ok(self.read(&place, ty))
            }
            ExprKind::Associated(..) => Ok(Value::nothing()),
            _ => Err(Diagnostic::new(expr.span, "this expression cannot be compiled into a value")),
        }
    }

    fn into(&mut self, expr: &Expr, dest: &Location, ty: &Type) -> Result<()> {
        match &expr.kind {
            ExprKind::StructLit { ty: lit_type, fields } => {
                let lit_type = self.lower_type(lit_type)?;
                let lit_type = self.infer_struct(&lit_type, fields)?;
                for (name, init) in fields {
                    let (offset, field_ty) = layout::field_offset(&self.generator.types, &lit_type, &name.name).ok_or_else(|| Diagnostic::new(name.span, format!("no field `{}`", name.name)))?;
                    self.into(init, &dest.clone().offset(offset), &field_ty)?;
                    self.note_move(init);
                }
                Ok(())
            }
            ExprKind::Str(text) => {
                let str_type = self.type_of(expr)?;
                let (data, _) = layout::field_offset(&self.generator.types, &str_type, "data").expect("str data");
                let (len, _) = layout::field_offset(&self.generator.types, &str_type, "len").expect("str len");
                let blob = self.generator.data(text.as_bytes());
                self.store(dest.clone().offset(data), Value { kind: ValueKind::Data(blob), layout: self.pointer() });
                let length = self.word(text.len() as i64, self.layout(&self.machine_named("usize")));
                self.store(dest.clone().offset(len), length);
                Ok(())
            }
            ExprKind::Block(block) => self.block(block, Some(dest), Some(ty)).map(|_| ()),
            ExprKind::Update { body, .. } => self.block(body, Some(dest), Some(ty)).map(|_| ()),
            ExprKind::If { condition, then, otherwise } => self.branch(condition, then, otherwise.as_deref(), Some(dest), ty),
            ExprKind::Call { callee, args } if self.compile_time(expr).is_none() => {
                let callee = self.resolve_callee(callee, args)?;
                self.call(callee, args, dest, ty, expr.span)
            }
            ExprKind::MethodCall { receiver, method, generics, args } => {
                let callee = self.resolve_method(receiver, method, generics, args)?;
                self.call(callee, args, dest, ty, expr.span)
            }
            ExprKind::Path(path) if self.path_variant(path)?.is_some() => {
                let (variant_type, variant) = self.path_variant(path)?.expect("variant");
                self.call(Callee::Variant(variant_type, variant), &[], dest, ty, expr.span)
            }
            ExprKind::Match { scrutinee, arms } => self.switch(scrutinee, arms, dest, ty, expr.span),
            _ => {
                let value = self.plain(expr, ty)?;
                self.store(dest.clone(), value);
                Ok(())
            }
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

    fn branch(&mut self, condition: &Expr, then: &ast::Block, otherwise: Option<&Expr>, dest: Option<&Location>, ty: &Type) -> Result<()> {
        let condition = self.scalar(condition, None)?;
        let before = self.moves();
        self.open();
        let then_type = self.block(then, dest, Some(ty))?;
        let mut then_statements = self.close();
        let after_then = self.moves();
        self.restore_moves(&before);
        self.open();
        let mut else_type = Type::Unit;
        if let Some(otherwise) = otherwise {
            else_type = self.type_of(otherwise)?;
            match dest {
                Some(dest) => self.into(otherwise, dest, ty)?,
                None => self.discard(otherwise, &else_type)?,
            }
        }
        let mut else_statements = self.close();
        let after_else = self.moves();
        match (matches!(then_type, Type::Never), matches!(else_type, Type::Never)) {
            (false, false) => {
                self.open();
                self.equalize(&after_then, &after_else);
                then_statements.extend(self.close());
                self.open();
                self.equalize(&after_else, &after_then);
                else_statements.extend(self.close());
                self.merge_moves(&after_then, &after_else);
            }
            (true, _) => self.restore_moves(&after_else),
            (false, true) => self.restore_moves(&after_then),
        }
        self.emit(Statement::If { condition, then: then_statements, otherwise: else_statements });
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
        let locals: Vec<(String, Location, Type)> = self.scopes.iter().flatten().map(|l| (l.name.clone(), l.place.clone(), l.ty.clone())).collect();
        for (k, (name, place, ty)) in locals.into_iter().enumerate() {
            let ((moved_here, fields_here), (moved_there, fields_there)) = (&mine[k], &other[k]);
            if name == "self" || *moved_here || !self.needs_drop(&ty) {
                continue;
            }
            if *moved_there {
                if fields_here.is_empty() {
                    self.drop_at(place, &ty);
                } else {
                    self.drop_remaining(&place, &ty, fields_here, &[]);
                }
                continue;
            }
            for path in fields_there.iter().filter(|p| !fields_here.iter().any(|q| p.starts_with(q))) {
                let nested: Vec<Vec<String>> = fields_here.iter().filter(|q| q.starts_with(path) && q.len() > path.len()).map(|q| q[path.len()..].to_vec()).collect();
                let Some((field, field_ty)) = self.field_place(place.clone(), &ty, path) else { continue };
                if nested.is_empty() {
                    if self.needs_drop(&field_ty) {
                        self.drop_at(field, &field_ty);
                    }
                } else {
                    self.drop_remaining(&field, &field_ty, &nested, &[]);
                }
            }
        }
    }

    fn field_place(&self, place: Location, ty: &Type, path: &[String]) -> Option<(Location, Type)> {
        path.iter().try_fold((place, ty.clone()), |(place, ty), name| {
            let (offset, field_ty) = layout::field_offset(&self.generator.types, &ty, name)?;
            Some((place.offset(offset), field_ty))
        })
    }

    fn literal(&mut self, value: Ideal, expected: Option<Type>, span: Span) -> Result<Value> {
        let default = if matches!(value, Ideal::Rational(_)) { "f64" } else { "usize" };
        let ty = expected.filter(|ty| self.generator.types.machine(ty).is_some()).unwrap_or_else(|| self.machine_named(default));
        let name = self.program().type_name(&self.generator.types.scalar_base(&ty));
        let bytes = self.generator.evaluator.literal(&name, &value, span)?;
        Ok(Value { kind: ValueKind::Literal(bytes), layout: self.layout(&ty) })
    }

    fn operands(&mut self, parts: &[(&Expr, Type)]) -> Result<Vec<Value>> {
        let mut values = Vec::new();
        for (expr, ty) in parts {
            let mark = self.mark();
            let value = self.scalar(expr, Some(ty.clone()))?.resized(self.layout(ty));
            self.settle(&mut values, mark);
            values.push(value);
        }
        Ok(values)
    }

    fn operate(&mut self, id: FnId, bindings: &[(ParamId, GenericArg)], arguments: &[(&Expr, Type)]) -> Result<Value> {
        if let Some((argument, _)) = arguments.iter().find(|(_, ty)| self.scalar_width(ty).is_none()) {
            return Err(Diagnostic::new(argument.span, "an op takes values that fit a register"));
        }
        let arguments = self.operands(arguments)?;
        let op = self.generator.op(id, bindings);
        Ok(Value { kind: ValueKind::Op { op, arguments }, layout: layout::SLOT })
    }

    fn compile_time(&self, expr: &Expr) -> Option<Result<Ideal>> {
        if written_decimal(expr) && !matches!(expr.kind, ExprKind::Rational(_)) {
            return Some(crate::ideal::eval::Evaluator::new(&self.program().world).evaluate(expr, None));
        }
        crate::ideal::eval::compile_time(&self.program().world, &self.scope(), expr)
    }

    fn scalar(&mut self, expr: &Expr, expected: Option<Type>) -> Result<Value> {
        if let Some(value) = self.compile_time(expr) {
            return match value? {
                Ideal::Boolean(value) => self.literal(Ideal::Boolean(value), Some(self.bool_type()), expr.span),
                value => self.literal(value, expected, expr.span),
            };
        }
        match &expr.kind {
            ExprKind::Slice { .. } => Err(Diagnostic::new(expr.span, "a slice must be borrowed: write `&a[low..high]`")),
            ExprKind::Integer(value) => self.literal(Ideal::Integer(value.clone()), expected, expr.span),
            ExprKind::Bool(value) => self.literal(Ideal::Boolean(*value), Some(self.bool_type()), expr.span),
            ExprKind::Rational(value) => self.literal(Ideal::Rational(value.clone()), expected, expr.span),
            ExprKind::Unary(UnaryOp::Negate, inner) if matches!(inner.kind, ExprKind::Integer(_) | ExprKind::Rational(_)) => match &inner.kind {
                ExprKind::Integer(value) => self.literal(Ideal::Integer(-value.clone()), expected, expr.span),
                ExprKind::Rational(value) => self.literal(Ideal::Rational(-value.clone()), expected, expr.span),
                _ => Err(Diagnostic::new(expr.span, "only a written number is negated here")),
            },
            ExprKind::Char(_) | ExprKind::Interpolated(_) | ExprKind::List(_) => Err(Diagnostic::new(expr.span, "this only exists in ideal code")),
            ExprKind::Unit => Ok(Value::nothing()),
            ExprKind::Path(path) if path.segments.len() == 1 && self.lookup(&path.segments[0].name.name).is_some() => self.load(expr),
            ExprKind::SelfValue | ExprKind::Field(..) | ExprKind::Index(..) => self.load(expr),
            ExprKind::Path(_) | ExprKind::Associated(..) => self.item_value(expr),
            ExprKind::Unary(UnaryOp::Deref, inner) => {
                let ty = self.type_of(expr)?;
                let pointer = self.scalar(inner, None)?;
                Ok(Location::pointee(pointer).read(self.layout(&ty)))
            }
            ExprKind::Unary(UnaryOp::Ref(_), inner) => {
                let place = self.place(inner)?;
                Ok(Value { kind: ValueKind::Address(place), layout: self.pointer() })
            }
            ExprKind::Unary(UnaryOp::Not, inner) => {
                let inner = self.scalar(inner, None)?;
                Ok(Value { kind: ValueKind::Not(Box::new(inner)), layout: self.truth() })
            }
            ExprKind::Unary(UnaryOp::Negate, inner) => {
                let ty = self.type_of(inner)?;
                let base = self.generator.types.scalar_base(&ty);
                let (id, bindings) = self.generator.types.op_for("neg", std::slice::from_ref(&base), None).ok_or_else(|| self.missing_op("neg", "-", &[&ty], expr.span))?;
                self.operate(id, &bindings, &[(inner, ty)])
            }
            ExprKind::Binary(op, left, right) => self.binary(*op, left, right, expected),
            ExprKind::Cast(inner, target) => {
                if self.variant_cast(inner, target)?.is_some() {
                    return self.load(expr);
                }
                let source = self.type_of(inner)?;
                let target = self.lower_type(target)?;
                let (from, to) = (self.generator.types.scalar_base(&source), self.generator.types.scalar_base(&target));
                let converts = self.generator.types.machine(&from).is_some() && self.generator.types.machine(&to).is_some() && from != to;
                if !converts {
                    return self.scalar(inner, Some(target));
                }
                let (id, bindings) = self.generator.types.op_for("cast", std::slice::from_ref(&from), Some(&to)).ok_or_else(|| self.missing_op("cast", "as", &[&source, &target], expr.span))?;
                self.operate(id, &bindings, &[(inner, source)])
            }
            ExprKind::Is(subject, path) => {
                let subject_type = self.aggregate_type(subject)?;
                let (index, _) = layout::variant_index(&self.generator.types, &subject_type, &path.segments.last().unwrap().name.name).ok_or_else(|| Diagnostic::new(path.span, "unknown variant"))?;
                let (place, _) = self.aggregate(subject)?;
                Ok(self.tagged(&place, index))
            }
            ExprKind::Call { .. } | ExprKind::MethodCall { .. } | ExprKind::Block(_) | ExprKind::If { .. } | ExprKind::Match { .. } | ExprKind::Update { .. } | ExprKind::Str(_) | ExprKind::StructLit { .. } => {
                let ty = match (self.type_of(expr)?, expected) {
                    (Type::Integer | Type::Rational, Some(expected)) => expected,
                    (ty, _) => ty,
                };
                let temp = self.temp(&ty);
                self.into(expr, &temp, &ty)?;
                Ok(self.read(&temp, &ty))
            }
            ExprKind::TypeOf(_) | ExprKind::Old(_) | ExprKind::Plane(_) | ExprKind::Forall { .. } | ExprKind::Type(_) => Err(Diagnostic::new(expr.span, "ideal expressions have no runtime value")),
        }
    }

    fn load(&mut self, expr: &Expr) -> Result<Value> {
        let ty = self.type_of(expr)?;
        let place = self.place(expr)?;
        Ok(self.read(&place, &ty))
    }

    fn item_value(&mut self, expr: &Expr) -> Result<Value> {
        let (ty, segment) = match &expr.kind {
            ExprKind::Associated(ty, segments) => (self.lower_type(ty)?, segments.last().cloned()),
            ExprKind::Path(path) => match self.scope().resolve_path(path)? {
                Resolved::Item(ItemRef::Const(id)) => {
                    let decl = self.program().const_decl(id);
                    return self.scalar(&decl.value, Some(decl.ty.clone()));
                }
                Resolved::Associated(ty, rest) => (self.subst(&ty), rest.last().cloned()),
                _ => return Err(Diagnostic::new(expr.span, "this path is not a runtime value")),
            },
            _ => return Err(Diagnostic::new(expr.span, "this is not a named value")),
        };
        let Some(segment) = segment else { return Err(Diagnostic::new(expr.span, "expected an associated item")) };
        let name = segment.name.name.as_str();
        if matches!(ty, Type::Null) && name == "null" {
            return Ok(self.word(0, self.pointer()));
        }
        if let Type::Named(id, _) | Type::Machine(id) = &ty {
            for (_, imp) in self.program().impls_of(*id) {
                if let Some(constant) = imp.consts.iter().copied().find(|c| self.program().const_decl(*c).name == name) {
                    let decl = self.program().const_decl(constant);
                    return self.scalar(&decl.value, Some(decl.ty.substitute_self(&ty)));
                }
            }
        }
        Err(Diagnostic::new(expr.span, format!("`{}` has no runtime value `{name}`", self.program().type_name(&ty))))
    }

    fn binary(&mut self, op: BinaryOp, left: &Expr, right: &Expr, expected: Option<Type>) -> Result<Value> {
        match op {
            BinaryOp::And | BinaryOp::Or => {
                let truth = self.truth();
                let held = Location::Local(self.local("", truth));
                let first = self.scalar(left, None)?.resized(truth);
                match (op, super::prune::known(&first)) {
                    (BinaryOp::And, Some(false)) | (BinaryOp::Or, Some(true)) => return Ok(first),
                    (_, Some(_)) => return Ok(self.scalar(right, None)?.resized(truth)),
                    (_, None) => {}
                }
                self.store(held.clone(), first);
                self.open();
                let second = self.scalar(right, None)?.resized(truth);
                self.store(held.clone(), second);
                let rest = self.close();
                let (then, otherwise) = if op == BinaryOp::And { (rest, Vec::new()) } else { (Vec::new(), rest) };
                self.emit(Statement::If { condition: held.clone().read(truth), then, otherwise });
                return Ok(held.read(truth));
            }
            BinaryOp::Implies | BinaryOp::Iff => return Err(Diagnostic::new(left.span, "logical connectives have no runtime value")),
            _ => {}
        }
        let left_type = self.type_of(left)?;
        let right_type = self.type_of(right)?;
        let operand_type = if left_type.is_literal() && !(right_type.is_literal() && matches!(left_type, Type::Rational)) { right_type } else { left_type };
        if matches!(op, BinaryOp::Eq | BinaryOp::Ne) && self.scalar_width(&operand_type).is_none() && self.layout(&operand_type).size > 0 {
            return self.equality(op == BinaryOp::Ne, left, right, &operand_type);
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
            return self.operate(id, &bindings, &[(left, operand_type.clone()), (right, operand_type)]);
        }
        if !matches!(op, BinaryOp::Eq | BinaryOp::Ne) {
            return Err(self.missing_op(name, symbol, &[&operand_type, &operand_type], left.span));
        }
        let mut both = self.operands(&[(left, operand_type.clone()), (right, operand_type)])?.into_iter().map(Box::new);
        let (first, second) = (both.next().expect("two operands"), both.next().expect("two operands"));
        let kind = if op == BinaryOp::Eq { ValueKind::Same(first, second) } else { ValueKind::Differ(first, second) };
        Ok(Value { kind, layout: self.truth() })
    }

    fn equality(&mut self, negated: bool, left: &Expr, right: &Expr, ty: &Type) -> Result<Value> {
        let truth = self.truth();
        let (first, second) = (self.temp(ty), self.temp(ty));
        self.into(left, &first, ty)?;
        self.into(right, &second, ty)?;
        let out = Location::Local(self.local("", truth));
        self.same(ty, &first, &second, &out);
        let equal = out.read(truth);
        Ok(if negated { Value { kind: ValueKind::Not(Box::new(equal)), layout: truth } } else { equal })
    }

    fn same(&mut self, ty: &Type, first: &Location, second: &Location, out: &Location) {
        let truth = self.truth();
        if self.scalar_width(ty).is_some() {
            let equal = ValueKind::Same(Box::new(self.read(first, ty)), Box::new(self.read(second, ty)));
            return self.store(out.clone(), Value { kind: equal, layout: truth });
        }
        match ty {
            Type::Union(members) => {
                let member = members.iter().find(|m| !m.is_shape()).unwrap_or(&members[0]).clone();
                return self.same(&member, first, second, out);
            }
            Type::Shape(inner) => return self.same(inner, first, second, out),
            Type::Named(..) => {
                if let Some(inner) = self.generator.types.underlying(ty) {
                    return self.same(&inner, first, second, out);
                }
                if let Some(fields) = self.generator.types.struct_fields(ty) {
                    let compared: Vec<(u32, Type)> = fields.iter().filter_map(|(name, _, _)| layout::field_offset(&self.generator.types, ty, name)).filter(|(_, field_ty)| self.layout(field_ty).size > 0).collect();
                    return self.fields_same(&compared, first, second, out);
                }
                if let Some(variants) = self.generator.types.variants(ty) {
                    let tags = ValueKind::Same(Box::new(first.clone().read(layout::TAG)), Box::new(second.clone().read(layout::TAG)));
                    self.store(out.clone(), Value { kind: tags, layout: truth });
                    let payloads: Vec<(usize, Type)> = variants.into_iter().enumerate().filter_map(|(k, (_, payload))| payload.map(|p| (k, p))).filter(|(_, p)| self.layout(p).size > 0).collect();
                    if payloads.is_empty() {
                        return;
                    }
                    self.open();
                    self.payloads_same(&payloads, first, second, out);
                    let then = self.close();
                    return self.emit(Statement::If { condition: out.clone().read(truth), then, otherwise: Vec::new() });
                }
            }
            _ => {}
        }
        self.store(out.clone(), self.word(1, truth));
    }

    fn fields_same(&mut self, fields: &[(u32, Type)], first: &Location, second: &Location, out: &Location) {
        let truth = self.truth();
        let Some(((offset, field_ty), rest)) = fields.split_first() else {
            return self.store(out.clone(), self.word(1, truth));
        };
        self.same(field_ty, &first.clone().offset(*offset), &second.clone().offset(*offset), out);
        if rest.is_empty() {
            return;
        }
        self.open();
        self.fields_same(rest, first, second, out);
        let then = self.close();
        self.emit(Statement::If { condition: out.clone().read(truth), then, otherwise: Vec::new() });
    }

    fn payloads_same(&mut self, payloads: &[(usize, Type)], first: &Location, second: &Location, out: &Location) {
        let offset = layout::payload_offset();
        let arms = payloads
            .iter()
            .map(|(index, payload)| {
                self.open();
                self.same(payload, &first.clone().offset(offset), &second.clone().offset(offset), out);
                (*index as i64, self.close())
            })
            .collect();
        self.emit(Statement::Switch { on: first.clone().read(layout::TAG), arms, otherwise: Vec::new() });
    }

    fn switch(&mut self, scrutinee: &Expr, arms: &[ast::MatchArm], dest: &Location, ty: &Type, span: Span) -> Result<()> {
        let aggregate = self.aggregate_type(scrutinee)?;
        let variants = self.generator.types.variants(&aggregate).ok_or_else(|| Diagnostic::new(scrutinee.span, format!("`{}` is not a pattern type", self.program().type_name(&aggregate))))?;
        let names: Vec<String> = variants.into_iter().map(|(name, _)| name).collect();
        desugar::covers(scrutinee, arms, &names, span)?;
        let (place, _) = self.aggregate(scrutinee)?;
        let before = self.moves();
        let mut seen = vec![false; names.len()];
        let mut lowered = Vec::new();
        for arm in arms {
            let index = arm.variant.as_ref().and_then(|variant| names.iter().position(|name| *name == variant.name));
            if index.is_some_and(|index| std::mem::replace(&mut seen[index], true)) {
                continue;
            }
            self.restore_moves(&before);
            self.open();
            let arm_type = self.block(&desugar::arm_body(scrutinee, arm), Some(dest), Some(ty))?;
            lowered.push((index, self.close(), self.moves(), matches!(arm_type, Type::Never)));
            if index.is_none() {
                break;
            }
        }
        let mut ending = lowered.iter().filter(|(_, _, _, diverged)| !diverged).map(|(_, _, after, _)| after);
        if let Some(first) = ending.next() {
            self.restore_moves(first);
            for after in ending {
                let merged = self.moves();
                self.merge_moves(&merged, after);
            }
        }
        let merged = self.moves();
        for (_, statements, after, diverged) in &mut lowered {
            if !*diverged {
                self.open();
                self.equalize(after, &merged);
                statements.extend(self.close());
            }
        }
        let (_, otherwise, _, _) = lowered.pop().expect("a match has an arm");
        let arms: Vec<(i64, Vec<Statement>)> = lowered.into_iter().filter_map(|(index, statements, _, _)| index.map(|index| (index as i64, statements))).collect();
        match arms.is_empty() {
            true => otherwise.into_iter().for_each(|statement| self.emit(statement)),
            false => self.emit(Statement::Switch { on: place.read(layout::TAG), arms, otherwise }),
        }
        Ok(())
    }

    fn place(&mut self, expr: &Expr) -> Result<Location> {
        match &expr.kind {
            ExprKind::Slice { base, low, .. } => {
                let first = Expr { span: expr.span, kind: ExprKind::Index(base.clone(), low.clone()) };
                self.place(&first)
            }
            ExprKind::SelfValue => Ok(self.lookup("self").ok_or_else(|| Diagnostic::new(expr.span, "no `self` here"))?.place.clone()),
            ExprKind::Path(path) if path.segments.len() == 1 => {
                let name = &path.segments[0].name.name;
                Ok(self.lookup(name).ok_or_else(|| Diagnostic::new(expr.span, format!("`{name}` is not a local")))?.place.clone())
            }
            ExprKind::Field(base, name) => {
                let (place, aggregate) = self.aggregate(base)?;
                let (offset, _) = layout::field_offset(&self.generator.types, &aggregate, &name.name).ok_or_else(|| Diagnostic::new(name.span, format!("no field `{}` on `{}`", name.name, self.program().type_name(&aggregate))))?;
                Ok(place.offset(offset))
            }
            ExprKind::Index(base, index) => {
                let (place, aggregate) = self.aggregate(base)?;
                let element = match &aggregate {
                    Type::ArrayHead { element, .. } => (**element).clone(),
                    other => return Err(Diagnostic::new(expr.span, format!("`{}` cannot be indexed", self.program().type_name(other)))),
                };
                let stride = self.layout(&element).size;
                let mark = self.mark();
                let index = self.scalar(index, None)?;
                let place = self.pinned_before(mark, place);
                Ok(Location::Element { base: Box::new(place), index: Box::new(index), stride })
            }
            ExprKind::Unary(UnaryOp::Deref, inner) => Ok(Location::pointee(self.scalar(inner, None)?)),
            ExprKind::Cast(inner, target) => {
                let place = self.place(inner)?;
                Ok(match self.variant_cast(inner, target)? {
                    Some((_, payload_offset)) => place.offset(payload_offset),
                    None => place,
                })
            }
            _ => {
                let ty = self.type_of(expr)?;
                let temp = self.temp(&ty);
                self.into(expr, &temp, &ty)?;
                Ok(temp)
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

    fn aggregate(&mut self, base: &Expr) -> Result<(Location, Type)> {
        let base_type = self.type_of(base)?;
        let (mut ty, through_pointer) = self.deref_type(&base_type);
        let mut place = if through_pointer { Location::pointee(self.scalar(base, None)?) } else { self.place(base)? };
        loop {
            match self.deref_type(&ty) {
                (inner, true) => {
                    place = Location::pointee(place.read(self.pointer()));
                    ty = inner;
                }
                _ => return Ok((place, ty)),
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
                Ideal::Boolean(_) => self.bool_type(),
                Ideal::Rational(_) => Type::Rational,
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

    fn call(&mut self, callee: Callee, args: &[Expr], dest: &Location, ty: &Type, span: Span) -> Result<()> {
        match callee {
            Callee::Variant(variant_type, variant) => {
                let variant_type = self.infer_variant(&variant_type, &variant, args, Some(ty))?;
                let (index, payload) = layout::variant_index(&self.generator.types, &variant_type, &variant).expect("variant exists");
                self.store(dest.clone(), self.word(index as i64, layout::TAG));
                if let (Some(payload), Some(arg)) = (payload, args.first()) {
                    self.into(arg, &dest.clone().offset(layout::payload_offset()), &payload)?;
                    self.note_move(arg);
                }
                Ok(())
            }
            Callee::Alias(alias) => {
                let [arg] = args else { return Err(Diagnostic::new(span, "a type constructor takes one argument")) };
                let inner = self.generator.types.underlying(&alias).unwrap_or(alias);
                self.into(arg, dest, &inner)
            }
            Callee::Uninit(_) => Ok(()),
            Callee::IntegerFrom => {
                let [arg] = args else { return Err(Diagnostic::new(span, "`integer::from` takes one argument")) };
                let value = self.scalar(arg, None)?.resized(self.stored(ty));
                self.store(dest.clone(), value);
                Ok(())
            }
            Callee::Builtin(builtin) => {
                let value = self.builtin(builtin, args, span)?;
                if matches!(builtin, Builtin::SizeOf | Builtin::ShareCount) {
                    self.store(dest.clone(), value.resized(self.stored(ty)));
                }
                Ok(())
            }
            Callee::Function { id, bindings, self_type, receiver } => self.user_call(id, bindings, self_type, receiver.as_ref(), args, dest, ty),
        }
    }

    fn stored(&self, ty: &Type) -> Layout {
        let layout = self.layout(ty);
        Width::of_size(layout.size).map_or(layout::SLOT, |_| layout)
    }

    fn builtin(&mut self, builtin: Builtin, args: &[Expr], span: Span) -> Result<Value> {
        match builtin {
            Builtin::Panic => {
                self.emit(Statement::Panic);
                Ok(Value::nothing())
            }
            Builtin::Drop => {
                let [arg] = args else { return Err(Diagnostic::new(span, "`drop` takes one argument")) };
                let ty = match self.type_of(arg)? {
                    Type::Union(members) => members.into_iter().find(|m| !m.is_shape()).unwrap_or(Type::Unit),
                    other => other,
                };
                if self.needs_drop(&ty) {
                    let place = self.place(arg)?;
                    self.drop_at(place, &ty);
                }
                self.note_move(arg);
                Ok(Value::nothing())
            }
            Builtin::Forget => {
                if let [arg] = args {
                    self.note_move(arg);
                }
                Ok(Value::nothing())
            }
            Builtin::SwapTypes => {
                let [a, b] = args else { return Err(Diagnostic::new(span, "`swap_types` takes two arguments")) };
                let layout = self.layout(&self.type_of(a)?);
                let second = self.place(b)?;
                let first = self.place(a)?;
                self.emit(Statement::Swap { first, second, layout });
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
                Ok(Value::nothing())
            }
            Builtin::SizeOf => {
                let [arg] = args else { return Err(Diagnostic::new(span, "`size_of` takes one argument")) };
                let ty = match &arg.kind {
                    ExprKind::Type(ty) => self.lower_type(ty)?,
                    ExprKind::Path(path) => self.lower_type(&ast::TypeExpr { span: arg.span, kind: ast::TypeKind::Path(path.clone()) })?,
                    ExprKind::SelfValue => self.self_type.clone().ok_or_else(|| Diagnostic::new(span, "no `Self` here"))?,
                    _ => return Err(Diagnostic::new(span, "`size_of` needs a type")),
                };
                Ok(self.word(self.layout(&ty).size as i64, layout::SLOT))
            }
            Builtin::ShareCount => Ok(self.word(0, layout::SLOT)),
            other => Err(Diagnostic::new(span, format!("`{other:?}` cannot be called at runtime"))),
        }
    }

    fn user_call(&mut self, id: FnId, mut bindings: Vec<(ParamId, GenericArg)>, mut self_type: Option<Type>, receiver: Option<&Expr>, args: &[Expr], dest: &Location, ty: &Type) -> Result<()> {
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
        let mut passed = Vec::new();
        if let Some(receiver) = receiver {
            passed.push(self.receiver_address(receiver, self_type.as_ref().expect("method self type"))?);
            if decl.receiver == ast::Receiver::Value {
                self.note_move(receiver);
            }
        }
        for (param, arg) in decl.params.iter().zip(args) {
            let param_type = substitute(&param.ty);
            let mark = self.mark();
            let value = match param_type {
                Type::Ref(..) => self.scalar(arg, None)?.resized(self.pointer()),
                _ => {
                    let value = self.value(arg, &param_type)?;
                    self.note_move(arg);
                    value
                }
            };
            self.settle(&mut passed, mark);
            passed.push(value);
        }
        let held = receiver.map(|_| passed.remove(0));
        let callee = self.generator.instance(Instance { id, bindings, self_type });
        self.emit(Statement::Call { callee, receiver: held, arguments: passed, result: Some(dest.clone()), returns: self.layout(ty) });
        Ok(())
    }

    fn receiver_address(&mut self, receiver: &Expr, self_type: &Type) -> Result<Value> {
        let mut ty = self.type_of(receiver)?;
        let mut place = self.place(receiver)?;
        while !self.generator.types.same(&ty.erase_places(), &self_type.erase_places()) {
            match self.deref_type(&ty) {
                (inner, true) => {
                    place = Location::pointee(place.read(self.pointer()));
                    ty = inner;
                }
                _ => break,
            }
        }
        Ok(Value { kind: ValueKind::Address(place), layout: self.pointer() })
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

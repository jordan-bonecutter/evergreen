use crate::model::decls::*;
use crate::model::resolve::scope::{GenericInScope, Resolved, Scope};
use crate::model::types::*;
use crate::syntax::ast::{Block, Expr, ExprKind, FnBody, Receiver, StmtKind};

pub fn may_panic(program: &Program) -> Vec<bool> {
    let mut result: Vec<bool> = program.fns.iter().map(|decl| !decl.ensures.is_empty() && decl.ensures.iter().any(mentions_panic)).collect();
    loop {
        let mut changed = false;
        for (k, decl) in program.fns.iter().enumerate() {
            if result[k] || !decl.ensures.is_empty() {
                continue;
            }
            let FnBody::Block(body) = &decl.body else { continue };
            let scope = scope_of(program, decl);
            let mut found = false;
            walk_block(body, &mut |expr| {
                let before = found;
                found |= match &expr.kind {
                    ExprKind::Call { callee, .. } => match &callee.kind {
                        ExprKind::Path(path) if path.segments.len() == 1 && path.segments[0].name.name == "panic" => true,
                        ExprKind::Path(path) => match scope.resolve_path(path) {
                            Ok(Resolved::Item(ItemRef::Fn(id))) => result[id.0 as usize],
                            Ok(Resolved::Associated(ty, segments)) => associated(program, &result, &ty, &segments.last().unwrap().name.name),
                            _ => false,
                        },
                        ExprKind::Associated(ty, segments) => {
                            let name = &segments.last().unwrap().name.name;
                            match scope.lower_type(ty) {
                                Ok(ty) => associated(program, &result, &ty, name),
                                Err(_) => method_named(program, &result, name),
                            }
                        }
                        _ => true,
                    },
                    ExprKind::MethodCall { receiver, method, .. } => match receiver_type(program, decl, &scope, receiver) {
                        Some(ty) => associated(program, &result, &ty, &method.name),
                        None => method_named(program, &result, &method.name),
                    },
                    _ => false,
                };
                if found && !before && std::env::var_os("EVG_TRACE").is_some() {
                    eprintln!("may panic: {} because of a call at byte {}", decl.name, expr.span.start);
                }
            });
            if found {
                result[k] = true;
                changed = true;
            }
        }
        if !changed {
            return result;
        }
    }
}

fn scope_of<'a>(program: &'a Program, decl: &FnDecl) -> Scope<'a> {
    let (outer, self_type) = match decl.owner {
        Some(Owner::Impl(imp)) => (program.impl_decl(imp).generics.clone(), Some(program.impl_decl(imp).target.clone())),
        Some(Owner::Trait(_)) | None => (Vec::new(), None),
    };
    let generics = outer.iter().chain(decl.generics.iter()).map(|g| GenericInScope { name: g.name.clone(), id: g.id, kind: g.kind.clone() });
    Scope::new(program, decl.module).with_generics(generics).with_self(self_type)
}

fn receiver_type(program: &Program, decl: &FnDecl, scope: &Scope, receiver: &Expr) -> Option<Type> {
    let ty = match &receiver.kind {
        ExprKind::SelfValue => scope.self_type.clone()?,
        ExprKind::Path(path) if path.segments.len() == 1 => decl.params.iter().find(|p| p.name == path.segments[0].name.name)?.ty.clone(),
        ExprKind::Field(base, field) => {
            let base_type = receiver_type(program, decl, scope, base)?;
            let fields = crate::check::types::Types { program }.struct_fields(&pointee(base_type))?;
            fields.into_iter().find(|(name, _, _)| *name == field.name)?.1
        }
        ExprKind::Unary(crate::syntax::ast::UnaryOp::Ref(_) | crate::syntax::ast::UnaryOp::Deref, inner) => receiver_type(program, decl, scope, inner)?,
        ExprKind::Cast(inner, target) => {
            let base_type = pointee(receiver_type(program, decl, scope, inner)?);
            let crate::syntax::ast::TypeKind::Path(path) = &target.kind else { return None };
            let [segment] = path.segments.as_slice() else { return None };
            let variants = crate::check::types::Types { program }.variants(&base_type)?;
            variants.into_iter().find(|(name, _)| *name == segment.name.name)?.1?
        }
        ExprKind::MethodCall { receiver: inner, method, .. } => {
            let owner = receiver_type(program, decl, scope, inner)?;
            let id = match &owner {
                Type::Named(id, _) | Type::Machine(id) => *id,
                _ => return None,
            };
            let callee = program.impls_of(id).flat_map(|(_, imp)| imp.methods.iter().copied()).find(|m| program.fn_decl(*m).name == method.name)?;
            program.fn_decl(callee).ret.substitute_self(&owner)
        }
        _ => return None,
    };
    let ty = pointee(ty);
    match &ty {
        Type::Named(..) | Type::Machine(_) => Some(ty),
        Type::Union(members) if members.iter().filter(|m| !m.is_shape()).count() == 1 => members.iter().find(|m| !m.is_shape()).cloned(),
        _ => None,
    }
}

fn pointee(ty: Type) -> Type {
    match ty {
        Type::Ref(_, inner) | Type::Unique(inner, _) | Type::Shared(inner, _) => pointee(*inner),
        other => other,
    }
}

fn associated(program: &Program, result: &[bool], ty: &Type, name: &str) -> bool {
    match ty {
        Type::Named(id, _) | Type::Machine(id) => program.impls_of(*id).any(|(_, imp)| imp.methods.iter().any(|m| result[m.0 as usize] && program.fn_decl(*m).name == name)),
        _ => method_named(program, result, name),
    }
}

fn method_named(program: &Program, result: &[bool], name: &str) -> bool {
    program.fns.iter().zip(result).any(|(decl, may)| *may && decl.receiver != Receiver::None && decl.name == name)
}

pub fn mentions_panic(expr: &Expr) -> bool {
    let mut found = false;
    walk_expr(expr, &mut |e| found |= matches!(&e.kind, ExprKind::Path(path) if path.segments.len() == 1 && path.segments[0].name.name == "panic"));
    found
}

fn walk_block(block: &Block, f: &mut impl FnMut(&Expr)) {
    for stmt in &block.stmts {
        match &stmt.kind {
            StmtKind::Let { init, .. } => walk_expr(init, f),
            StmtKind::While { condition, body } => {
                walk_expr(condition, f);
                walk_block(body, f);
            }
            StmtKind::Return(Some(expr)) | StmtKind::Expr { expr, .. } => walk_expr(expr, f),
            StmtKind::Assign { target, value } => {
                walk_expr(target, f);
                walk_expr(value, f);
            }
            StmtKind::Return(None) | StmtKind::Break | StmtKind::Continue | StmtKind::Fact(_) | StmtKind::Prop { .. } => {}
        }
    }
    if let Some(tail) = &block.tail {
        walk_expr(tail, f);
    }
}

pub fn walk_expr(expr: &Expr, f: &mut impl FnMut(&Expr)) {
    f(expr);
    match &expr.kind {
        ExprKind::Integer(_) | ExprKind::Rational(_) | ExprKind::Char(_) | ExprKind::Interpolated(_) | ExprKind::Bool(_) | ExprKind::Str(_) | ExprKind::Unit | ExprKind::SelfValue | ExprKind::Path(_) | ExprKind::Type(_) | ExprKind::Associated(..) => {}
        ExprKind::Field(base, _) => walk_expr(base, f),
        ExprKind::Index(base, index) => {
            walk_expr(base, f);
            walk_expr(index, f);
        }
        ExprKind::Slice { base, low, high } => {
            walk_expr(base, f);
            walk_expr(low, f);
            high.iter().for_each(|h| walk_expr(h, f));
        }
        ExprKind::Call { callee, args } => {
            walk_expr(callee, f);
            args.iter().for_each(|a| walk_expr(a, f));
        }
        ExprKind::MethodCall { receiver, args, .. } => {
            walk_expr(receiver, f);
            args.iter().for_each(|a| walk_expr(a, f));
        }
        ExprKind::Unary(_, inner) | ExprKind::Cast(inner, _) | ExprKind::Is(inner, _) | ExprKind::TypeOf(inner) | ExprKind::Old(inner) | ExprKind::Plane(inner) => walk_expr(inner, f),
        ExprKind::Binary(_, a, b) => {
            walk_expr(a, f);
            walk_expr(b, f);
        }
        ExprKind::Forall { condition, body, .. } => {
            condition.iter().for_each(|c| walk_expr(c, f));
            walk_expr(body, f);
        }
        ExprKind::StructLit { fields, .. } => fields.iter().for_each(|(_, e)| walk_expr(e, f)),
        ExprKind::List(items) => items.iter().for_each(|item| walk_expr(item, f)),
        ExprKind::Block(block) | ExprKind::Update { body: block, .. } => walk_block(block, f),
        ExprKind::If { condition, then, otherwise } => {
            walk_expr(condition, f);
            walk_block(then, f);
            otherwise.iter().for_each(|o| walk_expr(o, f));
        }
        ExprKind::Match { scrutinee, arms } => {
            walk_expr(scrutinee, f);
            arms.iter().for_each(|arm| walk_expr(&arm.body, f));
        }
    }
}

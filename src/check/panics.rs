use crate::model::decls::*;
use crate::syntax::ast::{Block, Expr, ExprKind, FnBody, StmtKind};

pub fn may_panic(program: &Program) -> Vec<bool> {
    let mut result: Vec<bool> = program.fns.iter().map(|decl| !decl.ensures.is_empty() && decl.ensures.iter().any(mentions_panic)).collect();
    loop {
        let mut changed = false;
        for (k, decl) in program.fns.iter().enumerate() {
            if result[k] || !decl.ensures.is_empty() {
                continue;
            }
            let FnBody::Block(body) = &decl.body else { continue };
            let mut found = false;
            walk_block(body, &mut |expr| {
                found |= match &expr.kind {
                    ExprKind::Call { callee, .. } => match &callee.kind {
                        ExprKind::Path(path) => {
                            let name = &path.segments.last().unwrap().name.name;
                            name == "panic" || named(program, &result, name)
                        }
                        ExprKind::Associated(_, segments) => named(program, &result, &segments.last().unwrap().name.name),
                        _ => true,
                    },
                    ExprKind::MethodCall { method, .. } => named(program, &result, &method.name),
                    _ => false,
                };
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

fn named(program: &Program, result: &[bool], name: &str) -> bool {
    program.fns.iter().zip(result).any(|(decl, may)| *may && decl.name == name)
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

fn walk_expr(expr: &Expr, f: &mut impl FnMut(&Expr)) {
    f(expr);
    match &expr.kind {
        ExprKind::Integer(_) | ExprKind::Bool(_) | ExprKind::Str(_) | ExprKind::Unit | ExprKind::SelfValue | ExprKind::Path(_) | ExprKind::Type(_) | ExprKind::Associated(..) => {}
        ExprKind::Field(base, _) => walk_expr(base, f),
        ExprKind::Index(base, index) => {
            walk_expr(base, f);
            walk_expr(index, f);
        }
        ExprKind::Slice { base, low, high } => {
            walk_expr(base, f);
            walk_expr(low, f);
            walk_expr(high, f);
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

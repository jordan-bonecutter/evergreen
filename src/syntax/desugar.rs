use crate::diagnostics::{Diagnostic, Result};
use crate::source::Span;
use crate::syntax::ast::*;

pub fn covers(scrutinee: &Expr, arms: &[MatchArm], variants: &[String], span: Span) -> Result<bool> {
    if arms.is_empty() {
        return Err(Diagnostic::new(span, "`match` needs at least one arm"));
    }
    if !matches!(scrutinee.kind, ExprKind::Path(_) | ExprKind::Field(..) | ExprKind::SelfValue | ExprKind::Unary(UnaryOp::Deref, _) | ExprKind::Index(..)) {
        return Err(Diagnostic::new(scrutinee.span, "a runtime `match` needs a place; bind the value with `let` first"));
    }
    let mut covered = vec![false; variants.len()];
    let mut wildcard = false;
    for arm in arms {
        match &arm.variant {
            None => wildcard = true,
            Some(name) => {
                let index = variants.iter().position(|v| *v == name.name).ok_or_else(|| Diagnostic::new(name.span, format!("no variant `{}`", name.name)))?;
                covered[index] = true;
            }
        }
    }
    if !wildcard && covered.iter().any(|c| !c) {
        let missing: Vec<&str> = variants.iter().zip(&covered).filter(|(_, c)| !**c).map(|(v, _)| v.as_str()).collect();
        return Err(Diagnostic::new(span, format!("`match` does not cover {}", missing.join(", "))));
    }
    Ok(wildcard)
}

pub fn match_to_if(scrutinee: &Expr, arms: &[MatchArm], variants: &[String], span: Span) -> Result<Expr> {
    let wildcard = covers(scrutinee, arms, variants, span)?;
    let mut chain: Option<Expr> = None;
    for (k, arm) in arms.iter().enumerate().rev() {
        let body = arm_body(scrutinee, arm);
        let last = k == arms.len() - 1;
        chain = Some(match (&arm.variant, chain) {
            (Some(name), rest) if !(last && !wildcard) || rest.is_some() => {
                let condition = Expr { span: arm.span, kind: ExprKind::Is(Box::new(scrutinee.clone()), variant_path(name)) };
                Expr { span: arm.span, kind: ExprKind::If { condition: Box::new(condition), then: body, otherwise: rest.map(Box::new) } }
            }
            _ => Expr { span: arm.span, kind: ExprKind::Block(body) },
        });
    }
    chain.ok_or_else(|| Diagnostic::new(span, "`match` needs at least one arm"))
}

pub fn arm_body(scrutinee: &Expr, arm: &MatchArm) -> Block {
    let mut stmts = Vec::new();
    if let (Some(variant), Some(binding)) = (&arm.variant, &arm.binding) {
        let target = TypeExpr { span: variant.span, kind: TypeKind::Path(variant_path(variant)) };
        let init = Expr { span: arm.span, kind: ExprKind::Cast(Box::new(scrutinee.clone()), target) };
        stmts.push(Stmt { span: arm.span, kind: StmtKind::Let { ideal: false, pattern: Pattern::Binding(binding.clone()), ty: None, init } });
    }
    Block { stmts, tail: Some(Box::new(arm.body.clone())), span: arm.span }
}

fn variant_path(name: &Ident) -> Path {
    Path { segments: vec![PathSegment { name: name.clone(), generics: Vec::new() }], span: name.span }
}

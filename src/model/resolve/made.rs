use std::collections::BTreeMap;

use num_bigint::BigInt;

use crate::diagnostics::{Diagnostic, Result};
use crate::ideal::eval::Evaluator;
use crate::ideal::value::Value;
use crate::ideal::world::{Made, World, facts, functions, implemented};
use crate::model::types::{MachineType, Repr};
use crate::syntax::ast::*;

#[derive(Default)]
struct Bounds {
    min: Option<BigInt>,
    max: Option<BigInt>,
}

pub fn machine_types(world: &World) -> Result<BTreeMap<String, MachineType>> {
    let evaluator = Evaluator::new(world);
    world
        .made
        .iter()
        .map(|(name, made)| {
            let span = made.size.span;
            let layout = evaluator.layout(name, span)?;
            let repr = match world.literal_kind(name) {
                Some("Boolean") => Repr::Boolean,
                _ => integral(&evaluator, name, made)?,
            };
            Ok((name.clone(), MachineType { size: layout.size, align: layout.alignment, repr }))
        })
        .collect()
}

fn integral(evaluator: &Evaluator, name: &str, made: &Made) -> Result<Repr> {
    let mut bounds = Bounds::default();
    made.constraints.iter().try_for_each(|constraint| bound(evaluator, &constraint.proposition, &mut bounds))?;
    match (bounds.min, bounds.max) {
        (Some(min), Some(max)) => Ok(Repr::Integral { min, max }),
        _ => Err(Diagnostic::new(made.size.span, format!("`{name}` must say which integers it holds: `where low <= Integer::from(self) && Integer::from(self) <= high`"))),
    }
}

fn views_self(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::SelfValue => true,
        ExprKind::Call { callee, args } => {
            let converts = matches!(&callee.kind, ExprKind::Path(path) if path.segments.iter().map(|segment| segment.name.name.as_str()).eq(["Integer", "from"]));
            converts && matches!(args.as_slice(), [Expr { kind: ExprKind::SelfValue, .. }])
        }
        _ => false,
    }
}

fn bound(evaluator: &Evaluator, proposition: &Expr, bounds: &mut Bounds) -> Result<()> {
    let unsupported = || Diagnostic::new(proposition.span, "a made type's `where` may only bound `Integer::from(self)` with `<=`, `<`, `>=`, `>` and `&&`");
    let ExprKind::Binary(operator, left, right) = &proposition.kind else {
        return match &proposition.kind {
            ExprKind::Is(..) => Ok(()),
            _ => Err(unsupported()),
        };
    };
    if *operator == BinaryOp::And {
        return bound(evaluator, left, bounds).and_then(|()| bound(evaluator, right, bounds));
    }
    let (limit, flipped) = match (views_self(left), views_self(right)) {
        (true, false) => (right, false),
        (false, true) => (left, true),
        _ => return Err(unsupported()),
    };
    let limit = evaluator.evaluate(limit, None)?.as_integer().ok_or_else(unsupported)?;
    let operator = match (operator, flipped) {
        (BinaryOp::Le, true) => BinaryOp::Ge,
        (BinaryOp::Lt, true) => BinaryOp::Gt,
        (BinaryOp::Ge, true) => BinaryOp::Le,
        (BinaryOp::Gt, true) => BinaryOp::Lt,
        (operator, _) => *operator,
    };
    match operator {
        BinaryOp::Le => bounds.max = Some(limit),
        BinaryOp::Lt => bounds.max = Some(limit - 1),
        BinaryOp::Ge => bounds.min = Some(limit),
        BinaryOp::Gt => bounds.min = Some(limit + 1),
        _ => return Err(unsupported()),
    }
    Ok(())
}

pub fn validate(world: &World) -> Result<()> {
    world.impls.iter().try_for_each(|decl| conforms(world, decl))?;
    let evaluator = Evaluator::new(world);
    evaluator.check_facts()?;
    world.made.iter().filter(|(name, _)| world.literal_kind(name) == Some("Boolean")).try_for_each(|(name, made)| {
        [false, true].into_iter().try_for_each(|value| {
            let span = made.size.span;
            let actual = evaluator.actual(name, &Value::Boolean(value), span)?;
            made.constraints.iter().try_for_each(|constraint| match evaluator.run_with_self(&constraint.proposition, actual.clone())? {
                Value::Boolean(true) => Ok(()),
                _ => Err(Diagnostic::new(constraint.span, format!("the literal `{value}` breaks the `where` of `{name}`"))),
            })
        })
    })
}

fn conforms(world: &World, decl: &ImplDecl) -> Result<()> {
    let Some(implemented) = implemented(decl) else { return Ok(()) };
    let path = decl.trait_path.as_ref().expect("an implemented trait has a path");
    let Some(contract) = world.traits.get(implemented.name) else {
        return Err(Diagnostic::new(path.span, format!("`{}` is not an ideal trait", implemented.name)));
    };
    contract.members.iter().try_for_each(|member| match &member.kind {
        MemberKind::Fn(required) => match functions(decl).find(|function| function.name.name == required.name.name) {
            Some(function) if function.params.len() == required.params.len() => Ok(()),
            Some(function) => Err(Diagnostic::new(function.name.span, format!("`{}` takes {} arguments in `{}`", required.name.name, required.params.len(), implemented.name))),
            None => Err(Diagnostic::new(path.span, format!("this impl is missing `{}`", required.name.name))),
        },
        MemberKind::RequiredFact(required) => match facts(decl).any(|fact| fact.name.as_ref().is_some_and(|name| name.name == required.name)) {
            true => Ok(()),
            false => Err(Diagnostic::new(path.span, format!("this impl must state `fact {}`: proving it is part of implementing `{}`", required.name, implemented.name))),
        },
        _ => Ok(()),
    })
}

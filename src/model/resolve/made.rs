use std::collections::BTreeMap;

use crate::check::cache::{Cache, fingerprint};
use crate::diagnostics::{Diagnostic, Result};
use crate::ideal::eval::Evaluator;
use crate::ideal::value::Value;
use crate::ideal::world::{Made, World, functions, implemented};
use crate::model::types::{MachineType, Repr};
use crate::syntax::ast::*;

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
                Some("Rational") => Repr::Float,
                _ => integral(&evaluator, name, made)?,
            };
            Ok((name.clone(), MachineType { size: layout.size, align: layout.alignment, repr }))
        })
        .collect()
}

fn integral(evaluator: &Evaluator, name: &str, made: &Made) -> Result<Repr> {
    let bound = |constant: &str| {
        evaluator
            .written(name, constant, made.size.span)?
            .and_then(|value| value.as_integer())
            .ok_or_else(|| Diagnostic::new(made.size.span, format!("`{name}` reads as an `Integer`, so it needs `const {constant}: Self` in `impl {name}`")))
    };
    Ok(Repr::Integral { min: bound("MIN")?, max: bound("MAX")? })
}

pub fn validate(world: &World) -> Result<()> {
    let key = fingerprint(&format!("{world:?}"));
    let mut proven = Cache::named("ideal");
    if !proven.contains(key) {
        prove(world)?;
        proven.record(key);
    }
    Ok(())
}

fn prove(world: &World) -> Result<()> {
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
        _ => Ok(()),
    })
}

pub fn pointer_size(world: &World) -> Result<u32> {
    let size = Evaluator::new(world).machine("pointer_size", Vec::new())?;
    match size.as_usize() {
        Some(size @ (1 | 2 | 4 | 8)) => Ok(size as u32),
        _ => Err(Diagnostic::unlocated(format!("a machine's `pointer_size` must be 1, 2, 4 or 8 bytes, found {}", size.show()))),
    }
}

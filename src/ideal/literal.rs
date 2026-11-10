use std::rc::Rc;

use crate::diagnostics::{Diagnostic, Result};
use crate::ideal::eval::{Evaluator, Frame, settle};
use crate::ideal::value::Value;
use crate::ideal::world::{facts, functions, implemented, type_ref};
use crate::source::Span;
use crate::syntax::ast::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub size: u32,
    pub alignment: u32,
}

impl<'w> Evaluator<'w> {
    pub fn layout(&self, ty: &str, span: Span) -> Result<Layout> {
        let made = self.world.made.get(ty).ok_or_else(|| Diagnostic::new(span, format!("`{ty}` is not made with `make_type`, so it has no size here")))?;
        let measure = |expr: &'w Expr| {
            self.evaluate(expr, None)?.as_usize().and_then(|size| u32::try_from(size).ok()).ok_or_else(|| Diagnostic::new(expr.span, "expected a small non-negative `Integer`"))
        };
        Ok(Layout { size: measure(&made.size)?, alignment: measure(&made.alignment)? })
    }

    pub fn literal(&self, ty: &str, value: &Value, span: Span) -> Result<Vec<u8>> {
        let kind = value.kind();
        let wider = (kind == "Integer").then(|| self.world.literal_impl(ty, "Rational")).flatten();
        let decl = self.world.literal_impl(ty, &kind).or(wider).ok_or_else(|| {
            Diagnostic::new(span, format!("`{ty}` cannot be written as this literal: it has no `FromLiteral<{kind}>`, `TryFromLiteral<{kind}>` or `TryFromLossy<{kind}>`"))
        })?;
        let fallible = implemented(decl).is_some_and(|implemented| implemented.name != "FromLiteral");
        let made = self.call(member(decl, if fallible { "try_from" } else { "from" })?, Some(decl), vec![value.clone()], span)?;
        let encoded = match (fallible, made) {
            (false, encoded) => encoded,
            (true, Value::Variant { name, payload: Some(payload) }) if name == "Ok" => (*payload).clone(),
            (true, Value::Variant { name, payload: Some(payload) }) if name == "Err" => {
                return Err(Diagnostic::new(span, payload.as_text().unwrap_or_else(|| payload.show())));
            }
            (true, other) => return Err(Diagnostic::new(span, format!("`try_from` returned {}", other.show()))),
        };
        let bytes = encoded.as_bytes().ok_or_else(|| Diagnostic::new(span, format!("expected bytes, found {}", encoded.show())))?;
        let layout = self.layout(ty, span)?;
        if bytes.len() != layout.size as usize {
            return Err(Diagnostic::new(span, format!("`{ty}` is {} bytes but this literal made {}", layout.size, bytes.len())));
        }
        Ok(bytes)
    }

    pub fn ideal(&self, ty: &str, bytes: &[u8], kind: &str, span: Span) -> Result<Value> {
        let decl = self
            .world
            .literal_impl(ty, kind)
            .ok_or_else(|| Diagnostic::new(span, format!("`{ty}` has no literal impl for `{kind}` to read it back")))?;
        let read = self.call(member(decl, "into")?, Some(decl), vec![Value::bytes(bytes)], span)?;
        match (implemented(decl).is_some_and(|implemented| implemented.name == "TryFromLossy"), read) {
            (false, read) => Ok(read),
            (true, Value::Variant { name, payload: Some(payload) }) if name == "Some" => Ok((*payload).clone()),
            (true, _) => Err(Diagnostic::new(span, format!("this `{ty}` is not a `{kind}`"))),
        }
    }

    pub fn constant(&self, name: &str, span: Span) -> Result<Value> {
        let constant = &self.world.constants[name];
        match self.constants.borrow().get(name) {
            Some(Some(value)) => return Ok(value.clone()),
            Some(None) => return Err(Diagnostic::new(span, format!("`{name}` depends on itself")).note_at(constant.name.span, "defined here")),
            None => {}
        }
        self.constants.borrow_mut().insert(name.to_owned(), None);
        let computed = self.evaluate(&constant.value, None).and_then(|value| self.conform(value, &constant.ty, None).map_err(|problem| Diagnostic::new(constant.name.span, problem)));
        match &computed {
            Ok(value) => self.constants.borrow_mut().insert(name.to_owned(), Some(value.clone())),
            Err(_) => self.constants.borrow_mut().remove(name),
        };
        computed
    }

    pub fn actual(&self, ty: &str, value: &Value, span: Span) -> Result<Value> {
        self.literal(ty, value, span).map(|bytes| Value::Actual { ty: ty.to_owned(), bytes: Rc::new(bytes) })
    }

    pub fn machine(&self, name: &str, arguments: Vec<Value>) -> Result<Value> {
        let (decl, function) = self
            .world
            .inhabited()
            .find_map(|decl| functions(decl).find(|function| function.name.name == name).map(|function| (decl, function)))
            .ok_or_else(|| Diagnostic::unlocated(format!("neither the machine nor the platform says how to `{name}`")))?;
        let key = (function as *const FnDecl as usize, arguments);
        if let Some(known) = self.memo.borrow().get(&key) {
            return Ok(known.clone());
        }
        let result = self.call(function, Some(decl), key.1.clone(), function.name.span)?;
        self.memo.borrow_mut().insert(key, result.clone());
        Ok(result)
    }

    pub fn written(&self, ty: &str, name: &str, span: Span) -> Result<Option<Value>> {
        let Some(constant) = self.world.associated.get(&(ty.to_owned(), name.to_owned())) else {
            return Ok(None);
        };
        let key = format!("{ty}::{name}");
        match self.constants.borrow().get(&key) {
            Some(Some(value)) => return Ok(Some(value.clone())),
            Some(None) => return Err(Diagnostic::new(span, format!("`{key}` depends on itself")).note_at(constant.name.span, "defined here")),
            None => {}
        }
        self.constants.borrow_mut().insert(key.clone(), None);
        let computed = self.evaluate(&constant.value, None);
        match &computed {
            Ok(value) => self.constants.borrow_mut().insert(key, Some(value.clone())),
            Err(_) => self.constants.borrow_mut().remove(&key),
        };
        computed.map(Some)
    }

    pub fn check_facts(&self) -> Result<()> {
        self.world.impls.iter().try_for_each(|decl| {
            let contract = self.world.contract(decl);
            let bound = contract.map_or(Vec::new(), |contract| {
                let arguments = implemented(decl).map_or(Vec::new(), |implemented| implemented.arguments);
                contract.generics.params.iter().zip(arguments).filter_map(|(parameter, argument)| Some((parameter.name.name.clone(), type_ref(argument)?.name.to_owned()))).collect()
            });
            let promised = contract.map_or(&[][..], |contract| &contract.members);
            facts(&decl.members).chain(facts(promised)).try_for_each(|fact| self.prove_fact(decl, fact, &bound))
        })
    }

    fn prove_fact(&self, owner: &'w ImplDecl, fact: &'w FactDecl, bound: &[(String, String)]) -> Result<()> {
        let mut frame = Frame { locals: Vec::new(), types: bound.to_vec(), owner: Some(owner) };
        let over = match &fact.proposition.kind {
            ExprKind::Forall { ty, .. } => type_ref(ty).map(|ty| self.resolve(ty.name, &frame).to_owned()),
            _ => None,
        };
        match over.as_deref() {
            Some("Integer" | "list") => self.prove_forall(owner, fact, bound),
            _ => match settle(self.eval(&fact.proposition, &mut frame))? {
                Value::Boolean(true) => Ok(()),
                _ => Err(Diagnostic::new(fact.span, "this fact is false").note_at(owner.trait_path.as_ref().map_or(fact.span, |path| path.span), "for this impl")),
            },
        }
    }
}

fn member<'w>(decl: &'w ImplDecl, name: &str) -> Result<&'w FnDecl> {
    functions(decl).find(|function| function.name.name == name).ok_or_else(|| {
        let span = decl.trait_path.as_ref().map(|path| path.span);
        match span {
            Some(span) => Diagnostic::new(span, format!("this impl is missing `{name}`")),
            None => Diagnostic::unlocated(format!("an impl is missing `{name}`")),
        }
    })
}

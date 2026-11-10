use std::rc::Rc;

use crate::diagnostics::{Diagnostic, Result};
use crate::ideal::eval::{Evaluator, Flow, Frame, settle};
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
        let decl = self.world.literal_impl(ty, &kind).ok_or_else(|| {
            Diagnostic::new(span, format!("`{ty}` cannot be written as this literal: it implements neither `FromLiteral<{kind}>` nor `TryFromLiteral<{kind}>`"))
        })?;
        let fallible = implemented(decl).is_some_and(|implemented| implemented.name == "TryFromLiteral");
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
        facts(decl).try_for_each(|fact| self.fact_instance(decl, fact, value, span))?;
        Ok(bytes)
    }

    fn fact_instance(&self, decl: &'w ImplDecl, fact: &'w FactDecl, value: &Value, span: Span) -> Result<()> {
        let ExprKind::Forall { binder, ty, condition, body } = &fact.proposition.kind else {
            return Ok(());
        };
        if type_ref(ty).is_none_or(|ty| ty.name != value.kind()) {
            return Ok(());
        }
        let label = fact.name.as_ref().map_or("a fact", |name| name.name.as_str());
        match self.instance(binder, value.clone(), condition.as_deref(), body, &mut Frame::empty(Some(decl))) {
            Ok(true) => Ok(()),
            Ok(false) | Err(Flow::Return(_)) => Err(Diagnostic::new(span, format!("`{label}` fails for {}", value.show())).note_at(fact.span, "stated here")),
            Err(Flow::Fail(diagnostic)) => Err(diagnostic.note_at(span, format!("while checking `{label}` for this literal"))),
        }
    }

    pub fn ideal(&self, ty: &str, bytes: &[u8], kind: &str, span: Span) -> Result<Value> {
        let decl = self
            .world
            .literal_impl(ty, kind)
            .ok_or_else(|| Diagnostic::new(span, format!("`{ty}` has no `FromLiteral<{kind}>` or `TryFromLiteral<{kind}>` to read it back")))?;
        self.call(member(decl, "into")?, Some(decl), vec![Value::bytes(bytes)], span)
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
        let decl = self.world.machine().ok_or_else(|| Diagnostic::unlocated("the target does not say what kind of machine it is: it needs an `ideal impl RegisterMachine` or `ideal impl StackMachine`"))?;
        let function = member(decl, name)?;
        let key = (function as *const FnDecl as usize, arguments);
        if let Some(known) = self.memo.borrow().get(&key) {
            return Ok(known.clone());
        }
        let result = self.call(function, Some(decl), key.1.clone(), function.name.span)?;
        self.memo.borrow_mut().insert(key, result.clone());
        Ok(result)
    }

    pub fn check_facts(&self) -> Result<()> {
        self.world.impls.iter().flat_map(|decl| facts(decl).map(move |fact| (decl, fact))).try_for_each(|(decl, fact)| {
            let enumerable = match &fact.proposition.kind {
                ExprKind::Forall { ty, .. } => type_ref(ty).is_some_and(|ty| matches!(ty.name, "Boolean" | "Byte")),
                _ => true,
            };
            let holds = !enumerable || matches!(settle(self.eval(&fact.proposition, &mut Frame::empty(Some(decl))))?, Value::Boolean(true));
            match holds {
                true => Ok(()),
                false => Err(Diagnostic::new(fact.span, "this fact is false")),
            }
        })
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

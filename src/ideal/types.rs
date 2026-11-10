use std::rc::Rc;

use num_traits::ToPrimitive;

use crate::ideal::eval::{Evaluator, Step, fail};
use crate::ideal::value::{Number, Value};
use crate::ideal::world::type_ref;
use crate::source::Span;
use crate::syntax::ast::*;

impl<'w> Evaluator<'w> {
    pub fn conform(&self, value: Value, ty: &TypeExpr, owner: Option<&ImplDecl>) -> std::result::Result<Value, String> {
        let Some(wanted) = type_ref(ty) else {
            return Err("this type has no ideal values".to_owned());
        };
        let own = owner.and_then(|owner| owner.target.as_ref()).and_then(type_ref);
        let name = match (wanted.name, &own) {
            ("Self", Some(target)) => target.name,
            (name, _) => name,
        };
        let mismatch = |value: &Value| Err(format!("expected `{name}`, found {}", value.show()));
        match (name, &value) {
            ("Integer", Value::Symbol(_)) | ("Boolean", Value::Truth(_)) => Ok(value),
            ("Byte", Value::Symbol(term)) if self.is_byte(term) => Ok(value),
            ("Byte", Value::Symbol(_)) => Err("cannot prove this value is a `Byte`".to_owned()),
            ("Integer", Value::Integer(_)) | ("Char", Value::Char(_)) | ("Boolean", Value::Boolean(_)) | ("Byte", Value::Byte(_)) => Ok(value),
            ("Integer", Value::Byte(byte)) => Ok(Value::integer(*byte)),
            ("Byte", Value::Integer(integer)) => integer.to_u8().map(Value::Byte).map_or_else(|| mismatch(&value), Ok),
            ("Rational", _) => value.number().map(|number| Value::Rational(number.rational())).map_or_else(|| mismatch(&value), Ok),
            ("list", Value::List(elements)) => match wanted.arguments.first() {
                Some(element) => elements.iter().map(|value| self.conform(value.clone(), element, owner)).collect::<std::result::Result<Vec<_>, _>>().map(Value::list),
                None => Err("`list` needs an element type".to_owned()),
            },
            ("Integer" | "Char" | "Boolean" | "Byte" | "list", _) => mismatch(&value),
            (_, Value::Actual { ty: found, .. }) if self.world.made.contains_key(name) && found == name => Ok(value),
            _ => match self.world.types.get(name) {
                None => Err(format!("`{name}` is not an ideal type")),
                Some(decl) => match (&decl.body.kind, &value) {
                    (TypeKind::Struct { .. }, Value::Record { ty: found, .. }) if found == name => Ok(value),
                    (TypeKind::Pattern { variants }, Value::Variant { name: found, payload }) => {
                        let Some(variant) = variants.iter().find(|variant| variant.name.name == *found) else {
                            return mismatch(&value);
                        };
                        let expected = variant.payload.as_ref().and_then(|payload| substitute(payload, &decl.generics, &wanted.arguments));
                        match (expected, payload) {
                            (Some(expected), Some(payload)) => self
                                .conform((**payload).clone(), &expected, owner)
                                .map(|payload| Value::Variant { name: found.clone(), payload: Some(Rc::new(payload)) }),
                            _ => Ok(value),
                        }
                    }
                    (TypeKind::Struct { .. } | TypeKind::Pattern { .. }, _) => mismatch(&value),
                    _ => self.conform(value, &decl.body, owner),
                },
            },
        }
    }

    pub(super) fn convert(&self, target: &str, element: Option<&TypeExpr>, mut arguments: Vec<Value>, span: Span) -> Step<Value> {
        let (Some(value), true) = (arguments.pop(), arguments.is_empty()) else {
            return fail(span, "`from` takes one value");
        };
        if let Value::Actual { ty: actual, bytes } = &value {
            return match target {
                "list" => Ok(Value::bytes(bytes)),
                _ => Ok(self.ideal(actual, bytes, target, span)?),
            };
        }
        let converted = match (target, &value, value.number()) {
            ("Integer", Value::Symbol(_), _) => Some(value.clone()),
            ("Byte", Value::Symbol(term), _) => self.is_byte(term).then(|| value.clone()),
            ("Integer", Value::Char(c), _) => Some(Value::integer(*c as u32)),
            ("Integer", _, Some(Number::Integer(integer))) => Some(Value::Integer(integer)),
            ("Integer", _, Some(Number::Rational(rational))) if rational.is_integer() => Some(Value::Integer(rational.to_integer())),
            ("Byte", _, Some(Number::Integer(integer))) => integer.to_u8().map(Value::Byte),
            ("Char", _, Some(Number::Integer(integer))) => integer.to_u32().and_then(char::from_u32).map(Value::Char),
            ("Rational", _, Some(number)) => Some(Value::Rational(number.rational())),
            ("Boolean", Value::Boolean(_), _) => Some(value.clone()),
            ("list", Value::List(elements), _) => element.and_then(|element| elements.iter().map(|value| self.conform(value.clone(), element, None).ok()).collect::<Option<Vec<_>>>()).map(Value::list),
            _ => None,
        };
        converted.map_or_else(|| fail(span, format!("{} does not fit in `{target}`", value.show())), Ok)
    }
}

fn substitute(ty: &TypeExpr, parameters: &Generics, arguments: &[&TypeExpr]) -> Option<TypeExpr> {
    let wanted = type_ref(ty)?;
    match parameters.params.iter().position(|parameter| parameter.name.name == wanted.name) {
        Some(index) => arguments.get(index).map(|argument| (*argument).clone()),
        None if wanted.arguments.iter().all(|argument| substitute(argument, parameters, &[]).is_some()) => Some(ty.clone()),
        None => None,
    }
}

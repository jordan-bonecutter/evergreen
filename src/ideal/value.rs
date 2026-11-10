use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::rc::Rc;

use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::ToPrimitive;

use crate::logic::term::{Prop, TermRef, int, sexp_prop, sexp_term};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Value {
    Unit,
    Integer(BigInt),
    Rational(BigRational),
    Char(char),
    Byte(u8),
    Boolean(bool),
    List(Rc<Vec<Value>>),
    Record { ty: String, fields: Rc<BTreeMap<String, Value>> },
    Variant { name: String, payload: Option<Rc<Value>> },
    Actual { ty: String, bytes: Rc<Vec<u8>> },
    Symbol(TermRef),
    Truth(Prop),
}

pub enum Number {
    Integer(BigInt),
    Rational(BigRational),
}

impl Value {
    pub fn text(text: &str) -> Value {
        Value::list(text.chars().map(Value::Char).collect())
    }

    pub fn list(values: Vec<Value>) -> Value {
        Value::List(Rc::new(values))
    }

    pub fn bytes(bytes: &[u8]) -> Value {
        Value::list(bytes.iter().copied().map(Value::Byte).collect())
    }

    pub fn integer(value: impl Into<BigInt>) -> Value {
        Value::Integer(value.into())
    }

    pub fn number(&self) -> Option<Number> {
        match self {
            Value::Integer(value) => Some(Number::Integer(value.clone())),
            Value::Byte(value) => Some(Number::Integer(BigInt::from(*value))),
            Value::Rational(value) => Some(Number::Rational(value.clone())),
            _ => None,
        }
    }

    pub fn as_integer(&self) -> Option<BigInt> {
        match self.number() {
            Some(Number::Integer(value)) => Some(value),
            _ => None,
        }
    }

    pub fn as_usize(&self) -> Option<usize> {
        self.as_integer().and_then(|value| value.to_usize())
    }

    pub fn as_bytes(&self) -> Option<Vec<u8>> {
        match self {
            Value::List(values) => values.iter().map(|value| value.as_integer().and_then(|byte| byte.to_u8())).collect(),
            _ => None,
        }
    }

    pub fn as_text(&self) -> Option<String> {
        match self {
            Value::List(values) => values
                .iter()
                .map(|value| match value {
                    Value::Char(c) => Some(*c),
                    _ => None,
                })
                .collect(),
            _ => None,
        }
    }

    pub fn field(&self, name: &str) -> Option<&Value> {
        match self {
            Value::Record { fields, .. } => fields.get(name),
            _ => None,
        }
    }

    pub fn kind(&self) -> String {
        match self {
            Value::Unit => "nothing".to_owned(),
            Value::Integer(_) | Value::Symbol(_) => "Integer".to_owned(),
            Value::Rational(_) => "Rational".to_owned(),
            Value::Char(_) => "Char".to_owned(),
            Value::Byte(_) => "Byte".to_owned(),
            Value::Boolean(_) | Value::Truth(_) => "Boolean".to_owned(),
            Value::List(_) => "list".to_owned(),
            Value::Record { ty, .. } | Value::Actual { ty, .. } => ty.clone(),
            Value::Variant { name, .. } => name.clone(),
        }
    }

    pub fn show(&self) -> String {
        match self {
            Value::Unit => "()".to_owned(),
            Value::Integer(value) => value.to_string(),
            Value::Rational(value) => value.to_string(),
            Value::Char(value) => format!("{value:?}"),
            Value::Byte(value) => value.to_string(),
            Value::Boolean(value) => value.to_string(),
            Value::List(values) => match self.as_text().filter(|_| !values.is_empty()) {
                Some(text) => format!("{text:?}"),
                None => format!("[{}]", values.iter().map(Value::show).collect::<Vec<_>>().join(", ")),
            },
            Value::Record { ty, fields } => {
                let fields = fields.iter().map(|(name, value)| format!("{name}: {}", value.show())).collect::<Vec<_>>().join(", ");
                format!("{ty} {{{fields}}}")
            }
            Value::Variant { name, payload } => match payload {
                Some(payload) => format!("{name}({})", payload.show()),
                None => name.clone(),
            },
            Value::Actual { ty, bytes } => format!("{ty}{bytes:?}"),
            Value::Symbol(term) => {
                let mut shown = String::new();
                sexp_term(term, &mut shown);
                shown
            }
            Value::Truth(prop) => {
                let mut shown = String::new();
                sexp_prop(prop, &mut shown);
                shown
            }
        }
    }

    pub fn term(&self) -> Option<TermRef> {
        match self {
            Value::Symbol(term) => Some(term.clone()),
            other => other.as_integer().map(int),
        }
    }

    pub fn symbolic(&self) -> bool {
        match self {
            Value::Symbol(_) | Value::Truth(_) => true,
            Value::List(values) => values.iter().any(Value::symbolic),
            Value::Record { fields, .. } => fields.values().any(Value::symbolic),
            Value::Variant { payload, .. } => payload.as_ref().is_some_and(|payload| payload.symbolic()),
            _ => false,
        }
    }
}

pub fn compare(left: &Value, right: &Value) -> Option<Ordering> {
    match (left, right) {
        (Value::Char(a), Value::Char(b)) => Some(a.cmp(b)),
        (Value::Boolean(a), Value::Boolean(b)) => Some(a.cmp(b)),
        (Value::Unit, Value::Unit) => Some(Ordering::Equal),
        (Value::List(a), Value::List(b)) => a
            .iter()
            .zip(b.iter())
            .map(|(x, y)| compare(x, y))
            .find(|ordering| *ordering != Some(Ordering::Equal))
            .unwrap_or_else(|| Some(a.len().cmp(&b.len()))),
        (Value::Record { ty: a, fields: x }, Value::Record { ty: b, fields: y }) if a == b => {
            x.values().zip(y.values()).map(|(x, y)| compare(x, y)).find(|ordering| *ordering != Some(Ordering::Equal)).unwrap_or(Some(Ordering::Equal))
        }
        (Value::Variant { name: a, payload: x }, Value::Variant { name: b, payload: y }) => match (a == b, x, y) {
            (true, Some(x), Some(y)) => compare(x, y),
            (true, None, None) => Some(Ordering::Equal),
            _ => None,
        },
        (Value::Actual { ty: a, bytes: x }, Value::Actual { ty: b, bytes: y }) if a == b && x == y => Some(Ordering::Equal),
        _ => match (left.number()?, right.number()?) {
            (Number::Integer(a), Number::Integer(b)) => Some(a.cmp(&b)),
            (a, b) => Some(a.rational().cmp(&b.rational())),
        },
    }
}

pub fn same(left: &Value, right: &Value) -> bool {
    compare(left, right) == Some(Ordering::Equal)
}

impl Number {
    pub fn rational(self) -> BigRational {
        match self {
            Number::Integer(value) => BigRational::from_integer(value),
            Number::Rational(value) => value,
        }
    }
}

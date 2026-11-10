use std::cmp::Ordering;

use num_bigint::BigInt;
use num_integer::Integer;
use num_rational::BigRational;
use num_traits::{Signed, ToPrimitive, Zero};

use crate::ideal::eval::{Evaluator, Frame, Step, fail};
use crate::ideal::value::{Number, Value, compare, same};
use crate::source::Span;
use crate::syntax::ast::*;

impl<'w> Evaluator<'w> {
    pub(super) fn unary(&self, operator: UnaryOp, operand: Value, span: Span) -> Step<Value> {
        if let Some(symbolic) = self.symbolic_unary(operator, &operand) {
            return Ok(symbolic);
        }
        match (operator, operand.number(), &operand) {
            (UnaryOp::Not, _, Value::Boolean(value)) => Ok(Value::Boolean(!value)),
            (UnaryOp::Negate, Some(Number::Integer(value)), _) => Ok(Value::Integer(-value)),
            (UnaryOp::Negate, Some(Number::Rational(value)), _) => Ok(Value::Rational(-value)),
            _ => fail(span, format!("this operator does not apply to {}", operand.show())),
        }
    }

    pub(super) fn binary(&self, operator: BinaryOp, left: &'w Expr, right: &'w Expr, frame: &mut Frame<'w>, span: Span) -> Step<Value> {
        let decides = match operator {
            BinaryOp::And | BinaryOp::Implies => Some(false),
            BinaryOp::Or => Some(true),
            _ => None,
        };
        if let Some(decides) = decides {
            let first = self.truth(left, frame)?;
            return match (first == decides, operator) {
                (true, BinaryOp::Implies) => Ok(Value::Boolean(true)),
                (true, _) => Ok(Value::Boolean(decides)),
                (false, _) => self.truth(right, frame).map(Value::Boolean),
            };
        }
        let left = self.eval(left, frame)?;
        let right = self.eval(right, frame)?;
        let mismatch = || fail(span, format!("this operator does not apply to {} and {}", left.show(), right.show()));
        if operator != BinaryOp::Concat && (left.symbolic() || right.symbolic()) {
            return self.symbolic_binary(operator, &left, &right).map_or_else(mismatch, Ok);
        }
        match operator {
            BinaryOp::Iff => match (&left, &right) {
                (Value::Boolean(a), Value::Boolean(b)) => Ok(Value::Boolean(a == b)),
                _ => mismatch(),
            },
            BinaryOp::Eq => Ok(Value::Boolean(same(&left, &right))),
            BinaryOp::Ne => Ok(Value::Boolean(!same(&left, &right))),
            BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge => {
                let ordered = matches!((&left, &right), (Value::Char(_), Value::Char(_))) || (left.number().is_some() && right.number().is_some());
                match compare(&left, &right).filter(|_| ordered) {
                    Some(ordering) => Ok(Value::Boolean(match operator {
                        BinaryOp::Lt => ordering == Ordering::Less,
                        BinaryOp::Le => ordering != Ordering::Greater,
                        BinaryOp::Gt => ordering == Ordering::Greater,
                        _ => ordering != Ordering::Less,
                    })),
                    None => mismatch(),
                }
            }
            BinaryOp::Concat => match (&left, &right) {
                (Value::List(a), Value::List(b)) => Ok(Value::list(a.iter().chain(b.iter()).cloned().collect())),
                _ => mismatch(),
            },
            _ => match (left.number(), right.number()) {
                (Some(Number::Integer(a)), Some(Number::Integer(b))) => integers(operator, a, b).map_or_else(mismatch, Ok),
                (Some(a), Some(b)) => rationals(operator, a.rational(), b.rational()).map_or_else(mismatch, Ok),
                _ => mismatch(),
            },
        }
    }
}

fn integers(operator: BinaryOp, a: BigInt, b: BigInt) -> Option<Value> {
    match operator {
        BinaryOp::Add => Some(Value::Integer(a + b)),
        BinaryOp::Sub => Some(Value::Integer(a - b)),
        BinaryOp::Mul => Some(Value::Integer(a * b)),
        BinaryOp::Div if !b.is_zero() => Some(Value::Rational(BigRational::new(a, b))),
        BinaryOp::Rem if !b.is_zero() => Some(Value::Integer(a.mod_floor(&b))),
        BinaryOp::BitAnd => Some(Value::Integer(a & b)),
        BinaryOp::BitOr => Some(Value::Integer(a | b)),
        BinaryOp::BitXor => Some(Value::Integer(a ^ b)),
        BinaryOp::Shl if !b.is_negative() => b.to_usize().map(|bits| Value::Integer(a << bits)),
        BinaryOp::Shr if !b.is_negative() => b.to_usize().map(|bits| Value::Integer(a >> bits)),
        _ => None,
    }
}

fn rationals(operator: BinaryOp, a: BigRational, b: BigRational) -> Option<Value> {
    match operator {
        BinaryOp::Add => Some(Value::Rational(a + b)),
        BinaryOp::Sub => Some(Value::Rational(a - b)),
        BinaryOp::Mul => Some(Value::Rational(a * b)),
        BinaryOp::Div if !b.is_zero() => Some(Value::Rational(a / b)),
        _ => None,
    }
}

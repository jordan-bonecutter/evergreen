use std::sync::Arc;

use num_bigint::BigInt;
use num_rational::BigRational;

use crate::check::Ctx;
use crate::check::eval::Operand;
use crate::diagnostics::{Diagnostic, Result};
use crate::ideal::eval::Evaluator;
use crate::ideal::value::Value;
use crate::ideal::world::type_ref;
use crate::logic::term::{Func, Prop, Term, TermRef, int, named};
use crate::model::types::*;
use crate::source::Span;
use crate::syntax::ast::{self, BinaryOp, Expr, ExprKind};

const RATIO: &str = "ratio";

pub fn rational_term(value: &BigRational) -> TermRef {
    match value.is_integer() {
        true => int(value.to_integer()),
        false => named(RATIO, vec![int(value.numer().clone()), int(value.denom().clone())]),
    }
}

pub fn rational_of(term: &TermRef) -> Option<BigRational> {
    match &**term {
        Term::Int(value) => Some(BigRational::from_integer(value.clone())),
        Term::App(Func::Named(name), parts) if &**name == RATIO => match (parts.first().map(|part| &**part), parts.get(1).map(|part| &**part)) {
            (Some(Term::Int(numerator)), Some(Term::Int(denominator))) => Some(BigRational::new(numerator.clone(), denominator.clone())),
            _ => None,
        },
        _ => None,
    }
}

pub fn truth(term: TermRef) -> Prop {
    match &*term {
        Term::True => Prop::True,
        Term::False => Prop::False,
        _ => Prop::Holds(term),
    }
}

fn boolean(value: bool) -> TermRef {
    Arc::new(if value { Term::True } else { Term::False })
}

impl Ctx<'_> {
    fn evaluator(&self) -> Evaluator<'_> {
        Evaluator::new(&self.program().world)
    }

    fn made_name(&self, ty: &Type) -> String {
        self.program().type_name(&self.types().scalar_base(ty))
    }

    fn float_bits(&self, ty: &str, bytes: &[u8], span: Span) -> Result<BigInt> {
        self.float_side(ty, "bits", Value::bytes(bytes), span)?.as_integer().ok_or_else(|| Diagnostic::new(span, format!("`{ty}::bits` must return an `Integer`")))
    }

    fn float_bytes(&self, ty: &str, bits: &BigInt, span: Span) -> Result<Vec<u8>> {
        self.float_side(ty, "bytes", Value::Integer(bits.clone()), span)?.as_bytes().ok_or_else(|| Diagnostic::new(span, format!("`{ty}::bytes` must return bytes")))
    }

    fn float_side(&self, ty: &str, name: &str, argument: Value, span: Span) -> Result<Value> {
        let world = &self.program().world;
        let (owner, function) = world.associated(ty, name).ok_or_else(|| Diagnostic::new(span, format!("`{ty}` needs an `ideal impl BinaryFloat` so the compiler can reason about its values")))?;
        Evaluator::new(world).call(function, Some(owner), vec![argument], span)
    }

    pub fn known(&self, term: &TermRef, ty: &Type, ideal: bool, span: Span) -> Option<Value> {
        let repr = self.types().machine(ty).map(|machine| machine.repr.clone());
        match (ty, repr, &**term) {
            (Type::Integer, _, Term::Int(value)) => Some(Value::Integer(value.clone())),
            (Type::Rational, _, _) => rational_of(term).map(Value::Rational),
            (_, Some(Repr::Integral { .. }), Term::Int(value)) if ideal => Some(Value::Integer(value.clone())),
            (_, Some(Repr::Integral { .. }), Term::Int(value)) => self.evaluator().actual(&self.made_name(ty), &Value::Integer(value.clone()), span).ok(),
            (_, Some(Repr::Boolean), Term::True | Term::False) if ideal => Some(Value::Boolean(matches!(&**term, Term::True))),
            (_, Some(Repr::Boolean), Term::True | Term::False) => self.evaluator().actual(&self.made_name(ty), &Value::Boolean(matches!(&**term, Term::True)), span).ok(),
            (_, Some(Repr::Float), Term::Int(bits)) => {
                let name = self.made_name(ty);
                self.float_bytes(&name, bits, span).ok().map(|bytes| Value::Actual { ty: name, bytes: std::rc::Rc::new(bytes) })
            }
            _ => None,
        }
    }

    pub fn operand_of(&self, value: Value, span: Span) -> Result<Operand> {
        match value {
            Value::Integer(value) => Ok(Operand::Value(int(value), Type::Integer)),
            Value::Rational(value) => Ok(Operand::Value(rational_term(&value), Type::Rational)),
            Value::Boolean(value) => Ok(Operand::Value(boolean(value), self.bool_type())),
            Value::Actual { ty, bytes } => {
                let made = self.machine_named(&ty);
                let repr = self.types().machine(&made).map(|machine| machine.repr.clone());
                let term = match repr {
                    Some(Repr::Float) => int(self.float_bits(&ty, &bytes, span)?),
                    Some(Repr::Boolean) => match self.evaluator().ideal(&ty, &bytes, "Boolean", span)? {
                        Value::Boolean(value) => boolean(value),
                        other => return Err(Diagnostic::new(span, format!("expected a `Boolean`, found {}", other.show()))),
                    },
                    _ => int(self.evaluator().ideal(&ty, &bytes, "Integer", span)?.as_integer().ok_or_else(|| Diagnostic::new(span, format!("`{ty}` does not read as an `Integer`")))?),
                };
                Ok(Operand::Value(term, made))
            }
            other => Err(Diagnostic::new(span, format!("{} is ideal: it has no runtime form", other.show()))),
        }
    }

    pub fn coerce(&mut self, term: TermRef, value: &Type, target: &Type, span: Span) -> Result<TermRef> {
        let Some(machine) = self.types().machine(target).filter(|_| value.is_literal()).cloned() else {
            return Ok(term);
        };
        let name = self.made_name(target);
        match (&machine.repr, self.known(&term, value, true, span)) {
            (Repr::Float, Some(literal)) => {
                let bytes = self.evaluator().literal(&name, &literal, span)?;
                Ok(int(self.float_bits(&name, &bytes, span)?))
            }
            (Repr::Float, None) => Err(Diagnostic::new(span, format!("only a number written out can become a `{name}` here; convert with `as`"))),
            (_, _) if matches!(value, Type::Rational) => Err(Diagnostic::new(span, format!("expected `{name}`, found a decimal"))),
            (_, _) if self.in_proposition => Ok(term),
            (_, Some(literal)) => self.evaluator().literal(&name, &literal, span).map(|_| term),
            (_, None) => {
                let fits = Prop::and([Prop::Le(int(machine.min()), term.clone()), Prop::Le(term.clone(), int(machine.max()))]);
                self.prove(&fits, span, &format!("the value fits `{name}`")).map(|()| term)
            }
        }
    }

    pub fn float_operands(&mut self, (a, ta): (TermRef, Type), (b, tb): (TermRef, Type), span: Span) -> Result<Option<(TermRef, TermRef, Type)>> {
        let Some(ty) = [&ta, &tb].into_iter().find(|ty| self.types().is_float(ty)).cloned() else {
            return Ok(None);
        };
        let matches = |other: &Type| other.is_literal() || self.types().same(&self.types().scalar_base(other), &self.types().scalar_base(&ty));
        if !matches(&ta) || !matches(&tb) {
            return Err(Diagnostic::new(span, format!("mismatched operand types `{}` and `{}`", self.program().type_name(&ta), self.program().type_name(&tb))));
        }
        let a = self.coerce(a, &ta, &ty, span)?;
        let b = self.coerce(b, &tb, &ty, span)?;
        Ok(Some((a, b, ty)))
    }

    pub fn float_equality(&mut self, a: (TermRef, Type), b: (TermRef, Type), span: Span) -> Result<Option<Prop>> {
        if let Some(Operand::Value(decided, _)) = self.exact(BinaryOp::Eq, &a, &b, span)? {
            return Ok(Some(truth(decided)));
        }
        let held = self.types().holds_float(&a.1) || self.types().holds_float(&b.1);
        match self.float_operands(a, b, span)? {
            Some((a, b, _)) if !self.executing => Ok(Some(Prop::eq(a, b))),
            Some((a, b, ty)) => self.apply_op("eq", "==", vec![(a, ty.clone()), (b, ty)], None, span).map(|(holds, _)| Some(truth(holds))),
            None if held && self.executing => Err(Diagnostic::new(span, "`==` is not defined on a value that holds floats; compare its fields")),
            None => Ok(None),
        }
    }

    pub fn exact(&self, op: BinaryOp, (a, ta): &(TermRef, Type), (b, tb): &(TermRef, Type), span: Span) -> Result<Option<Operand>> {
        let decimal = matches!(ta, Type::Rational) || matches!(tb, Type::Rational);
        if !decimal || self.types().is_float(ta) || self.types().is_float(tb) {
            return Ok(None);
        }
        let (Some(a), Some(b)) = (rational_of(a).filter(|_| ta.is_literal()), rational_of(b).filter(|_| tb.is_literal())) else {
            return Err(Diagnostic::new(span, "exact decimals only combine with other written numbers; a float is not its decimal"));
        };
        let zero = BigRational::from_integer(BigInt::from(0));
        let value = |value: BigRational| Ok(Some(Operand::Value(rational_term(&value), Type::Rational)));
        let decided = |holds: bool| Ok(Some(Operand::Value(boolean(holds), self.bool_type())));
        match op {
            BinaryOp::Add => value(a + b),
            BinaryOp::Sub => value(a - b),
            BinaryOp::Mul => value(a * b),
            BinaryOp::Div if b != zero => value(a / b),
            BinaryOp::Eq => decided(a == b),
            BinaryOp::Ne => decided(a != b),
            BinaryOp::Lt => decided(a < b),
            BinaryOp::Le => decided(a <= b),
            BinaryOp::Gt => decided(a > b),
            BinaryOp::Ge => decided(a >= b),
            _ => Err(Diagnostic::new(span, "this operator does not apply to exact decimals")),
        }
    }

    pub fn negated(&self, term: &TermRef) -> Option<TermRef> {
        rational_of(term).map(|value| rational_term(&(-value)))
    }

    pub fn ideal_call(&mut self, expr: &Expr) -> Option<Result<Operand>> {
        let ExprKind::Call { callee, args } = &expr.kind else { return None };
        let ExprKind::Path(path) = &callee.kind else { return None };
        let [segment] = path.segments.as_slice() else { return None };
        let function = self.program().world.functions.get(&segment.name.name)?;
        if self.scope().resolve_path(path).is_ok() {
            return None;
        }
        Some(self.apply_ideal(function, segment, args, expr.span))
    }

    fn apply_ideal(&mut self, function: &ast::FnDecl, segment: &ast::PathSegment, args: &[Expr], span: Span) -> Result<Operand> {
        let name = &function.name.name;
        if args.len() != function.params.len() {
            return Err(Diagnostic::new(span, format!("`{name}` takes {} arguments, {} supplied", function.params.len(), args.len())));
        }
        let explicit = segment
            .generics
            .iter()
            .filter_map(|argument| match &argument.value {
                ast::GenericValue::Type(ty) => Some(self.lower_type(ty)),
                _ => None,
            })
            .collect::<Result<Vec<Type>>>()?;
        let mut terms = Vec::new();
        let mut types = Vec::new();
        let mut values = Vec::new();
        for (parameter, argument) in function.params.iter().zip(args) {
            let ideal = type_ref(&parameter.ty).is_some_and(|ty| crate::ideal::world::BUILTIN.contains(&ty.name));
            let computed = self.evaluator().evaluate(argument, None).ok();
            let (term, ty) = match computed.clone().map(|value| self.operand_of(value, argument.span)) {
                Some(Ok(Operand::Value(term, ty))) => (term, ty),
                _ => self.in_ghost(|ctx| ctx.eval_value(argument))?,
            };
            values.push(computed.filter(|_| ideal).or_else(|| self.known(&term, &ty, ideal, argument.span)));
            terms.push(term);
            types.push(ty);
        }
        if let Some(values) = values.into_iter().collect::<Option<Vec<_>>>() {
            let named: Vec<String> = explicit.iter().map(|ty| self.made_name(ty)).collect();
            let result = self.evaluator().call_with(function, None, named, values, span)?;
            return self.operand_of(result, span);
        }
        let generic = |ty: &ast::TypeExpr| type_ref(ty).and_then(|ty| function.generics.params.iter().position(|parameter| parameter.name.name == ty.name));
        let result = match function.ret.as_ref().and_then(type_ref).map(|ty| ty.name) {
            Some("Boolean") => self.bool_type(),
            Some("Integer") => Type::Integer,
            Some("Rational") => Type::Rational,
            _ => {
                let position = function.ret.as_ref().and_then(generic);
                let inferred = position.and_then(|position| function.params.iter().zip(&types).find(|(parameter, _)| generic(&parameter.ty) == Some(position)).map(|(_, ty)| ty.clone()));
                position
                    .and_then(|position| explicit.get(position).cloned())
                    .or(inferred)
                    .ok_or_else(|| Diagnostic::new(span, format!("cannot tell what `{name}` returns here; it only has a runtime form when its result is a number, a `Boolean` or one of its type parameters")))?
            }
        };
        let shown: Vec<String> = explicit.iter().map(|ty| self.program().type_name(ty)).collect();
        let label = if shown.is_empty() { format!("ideal::{name}") } else { format!("ideal::{name}::<{}>", shown.join(", ")) };
        Ok(Operand::Value(named(&label, terms), result))
    }
}

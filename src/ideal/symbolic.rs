use num_bigint::BigInt;
use num_traits::{One, Signed, ToPrimitive, Zero};

use crate::diagnostics::{Diagnostic, Result};
use crate::ideal::eval::{Evaluator, Flow, Frame, Step, fail, settle};
use crate::ideal::world::type_ref;
use crate::ideal::value::Value;
use crate::logic::term::{Func, Prop, TermRef, Var, add, app, int, mul, sexp_prop, sub, var};
use crate::logic::{Outcome, prove};
use crate::source::Span;
use crate::syntax::ast::*;

#[derive(Clone, Copy)]
struct Decision {
    taken: bool,
    open: bool,
}

#[derive(Default)]
pub struct Session {
    assumptions: Vec<Prop>,
    decisions: Vec<Decision>,
    cursor: usize,
    divisions: Vec<(TermRef, BigInt, TermRef, TermRef)>,
    variables: u32,
}

fn mask_width(mask: &BigInt) -> Option<BigInt> {
    let modulus: BigInt = mask + 1;
    (mask.is_positive() && (&modulus & mask).is_zero()).then_some(modulus)
}

impl<'w> Evaluator<'w> {
    fn proved(&self, goal: &Prop) -> bool {
        let session = self.session.borrow();
        let assumptions = session.as_ref().map_or(&[][..], |session| &session.assumptions);
        prove(assumptions, goal) == Outcome::Proved
    }

    fn fresh(&self) -> TermRef {
        let mut session = self.session.borrow_mut();
        let session = session.as_mut().expect("symbols only exist inside a proof");
        session.variables += 1;
        var(Var(session.variables))
    }

    fn assume(&self, prop: Prop) {
        if let Some(session) = self.session.borrow_mut().as_mut() {
            session.assumptions.push(prop);
        }
    }

    pub(super) fn decide(&self, prop: Prop) -> bool {
        let replayed = {
            let mut session = self.session.borrow_mut();
            let session = session.as_mut().expect("a symbolic truth only exists inside a proof");
            let replayed = session.decisions.get(session.cursor).copied();
            session.cursor += 1;
            replayed
        };
        let decision = replayed.unwrap_or_else(|| {
            let decision = if self.proved(&prop) {
                Decision { taken: true, open: false }
            } else if self.proved(&prop.clone().not()) {
                Decision { taken: false, open: false }
            } else {
                Decision { taken: true, open: true }
            };
            self.session.borrow_mut().as_mut().expect("still inside the proof").decisions.push(decision);
            decision
        });
        self.assume(if decision.taken { prop } else { prop.not() });
        decision.taken
    }

    fn divide(&self, whole: &TermRef, modulus: &BigInt) -> (TermRef, TermRef) {
        let known = self
            .session
            .borrow()
            .as_ref()
            .and_then(|session| session.divisions.iter().find(|(term, by, ..)| term == whole && by == modulus).map(|(_, _, quotient, remainder)| (quotient.clone(), remainder.clone())));
        known.unwrap_or_else(|| {
            let (quotient, remainder) = (self.fresh(), self.fresh());
            self.assume(Prop::eq(whole.clone(), add(mul(int(modulus.clone()), quotient.clone()), remainder.clone())));
            self.assume(Prop::Le(int(0), remainder.clone()));
            self.assume(Prop::Lt(remainder.clone(), int(modulus.clone())));
            if let Some(session) = self.session.borrow_mut().as_mut() {
                session.divisions.push((whole.clone(), modulus.clone(), quotient.clone(), remainder.clone()));
            }
            (quotient, remainder)
        })
    }

    pub(super) fn is_byte(&self, term: &TermRef) -> bool {
        self.proved(&Prop::and([Prop::Le(int(0), term.clone()), Prop::Le(term.clone(), int(255))]))
    }

    pub(super) fn symbolic_binary(&self, operator: BinaryOp, left: &Value, right: &Value) -> Option<Value> {
        if matches!(operator, BinaryOp::Eq | BinaryOp::Ne) {
            let equal = equate(left, right)?;
            return Some(truth(if operator == BinaryOp::Eq { equal } else { equal.not() }));
        }
        if let (BinaryOp::Iff, Some(a), Some(b)) = (operator, proposition(left), proposition(right)) {
            return Some(truth(a.iff(b)));
        }
        let (a, b) = (left.term()?, right.term()?);
        let constant = right.as_integer();
        let power = |bits: &BigInt| bits.to_usize().map(|bits| BigInt::one() << bits);
        match (operator, constant) {
            (BinaryOp::Lt, _) => Some(truth(Prop::Lt(a, b))),
            (BinaryOp::Le, _) => Some(truth(Prop::Le(a, b))),
            (BinaryOp::Gt, _) => Some(truth(Prop::Lt(b, a))),
            (BinaryOp::Ge, _) => Some(truth(Prop::Le(b, a))),
            (BinaryOp::Add, _) => Some(Value::Symbol(add(a, b))),
            (BinaryOp::Sub, _) => Some(Value::Symbol(sub(a, b))),
            (BinaryOp::Mul, _) => Some(Value::Symbol(mul(a, b))),
            (BinaryOp::Rem, Some(modulus)) if modulus.is_positive() => Some(Value::Symbol(self.divide(&a, &modulus).1)),
            (BinaryOp::BitAnd, Some(mask)) => mask_width(&mask).map(|modulus| Value::Symbol(self.divide(&a, &modulus).1)),
            (BinaryOp::Shr, Some(bits)) if !bits.is_negative() => power(&bits).map(|modulus| Value::Symbol(self.divide(&a, &modulus).0)),
            (BinaryOp::Shl, Some(bits)) if !bits.is_negative() => power(&bits).map(|factor| Value::Symbol(mul(a, int(factor)))),
            _ => None,
        }
    }

    pub(super) fn symbolic_unary(&self, operator: UnaryOp, operand: &Value) -> Option<Value> {
        match (operator, operand) {
            (UnaryOp::Not, Value::Truth(prop)) => Some(truth(prop.clone().not())),
            (UnaryOp::Negate, Value::Symbol(term)) => Some(Value::Symbol(app(Func::Neg, vec![term.clone()]))),
            _ => None,
        }
    }

    pub fn prove_forall(&self, owner: &'w ImplDecl, fact: &'w FactDecl, bound: &[(String, String)]) -> Result<()> {
        let ExprKind::Forall { binder, ty, condition, body } = &fact.proposition.kind else {
            return Ok(());
        };
        let frame = || Frame { locals: Vec::new(), types: bound.to_vec(), owner: Some(owner) };
        let length = match type_ref(ty).map(|ty| ty.name) {
            Some("list") => Some(self.fixed_length(binder, condition.as_deref(), &mut frame())?),
            _ => None,
        };
        let within = |diagnostic: Diagnostic| diagnostic.note_at(owner.trait_path.as_ref().map_or(fact.span, |path| path.span), "while proving this for every value of this impl");
        let mut decisions: Vec<Decision> = Vec::new();
        loop {
            *self.session.borrow_mut() = Some(Session { decisions, ..Session::default() });
            let subject = match length {
                Some(length) => Value::list((0..length).map(|_| self.unknown_byte()).collect()),
                None => Value::Symbol(self.fresh()),
            };
            let outcome = self.instance(binder, subject, condition.as_deref(), body, &mut frame());
            let session = self.session.borrow_mut().take().expect("the proof owns its session");
            match outcome {
                Ok(true) => {}
                Ok(false) | Err(Flow::Return(_)) => return Err(within(unproven(fact, &session.assumptions))),
                Err(Flow::Fail(diagnostic)) => return Err(within(diagnostic)),
            }
            decisions = session.decisions;
            while decisions.last().is_some_and(|decision| !decision.open) {
                decisions.pop();
            }
            match decisions.last_mut() {
                Some(last) => *last = Decision { taken: !last.taken, open: false },
                None => return Ok(()),
            }
        }
    }

    fn unknown_byte(&self) -> Value {
        let byte = self.fresh();
        self.assume(Prop::Le(int(0), byte.clone()));
        self.assume(Prop::Le(byte.clone(), int(255)));
        Value::Symbol(byte)
    }

    fn fixed_length(&self, binder: &'w Ident, condition: Option<&'w Expr>, frame: &mut Frame<'w>) -> Result<usize> {
        let unsized_list = || Diagnostic::new(binder.span, format!("a `forall` over a list must fix its length: `where {}.len() == n`", binder.name));
        let Some(Expr { kind: ExprKind::Binary(BinaryOp::Eq, measured, length), .. }) = condition else {
            return Err(unsized_list());
        };
        let measures = matches!(&measured.kind, ExprKind::MethodCall { receiver, method, args, .. }
            if method.name == "len" && args.is_empty() && matches!(&receiver.kind, ExprKind::Path(path) if path.segments.len() == 1 && path.segments[0].name.name == binder.name));
        if !measures {
            return Err(unsized_list());
        }
        settle(self.eval(length, frame))?.as_usize().ok_or_else(unsized_list)
    }

    pub(super) fn symbolic_truth(&self, value: Value, span: Span) -> Step<bool> {
        match value {
            Value::Boolean(value) => Ok(value),
            Value::Truth(prop) => Ok(self.decide(prop)),
            other => fail(span, format!("expected a `Boolean`, found {}", other.show())),
        }
    }
}

fn unproven(fact: &FactDecl, assumptions: &[Prop]) -> Diagnostic {
    let mut shown = String::new();
    assumptions.iter().for_each(|assumption| {
        shown.push_str("\n    ");
        sexp_prop(assumption, &mut shown);
    });
    Diagnostic::new(fact.span, "cannot prove this fact for every value").note(format!("it can fail when:{shown}"))
}

fn truth(prop: Prop) -> Value {
    match prop {
        Prop::True => Value::Boolean(true),
        Prop::False => Value::Boolean(false),
        prop => Value::Truth(prop),
    }
}

fn proposition(value: &Value) -> Option<Prop> {
    match value {
        Value::Boolean(true) => Some(Prop::True),
        Value::Boolean(false) => Some(Prop::False),
        Value::Truth(prop) => Some(prop.clone()),
        _ => None,
    }
}

fn equate(left: &Value, right: &Value) -> Option<Prop> {
    match (left, right) {
        (Value::List(a), Value::List(b)) if a.len() != b.len() => Some(Prop::False),
        (Value::List(a), Value::List(b)) => a.iter().zip(b.iter()).map(|(x, y)| equate(x, y)).collect::<Option<Vec<_>>>().map(Prop::and),
        (Value::Variant { name: a, payload: x }, Value::Variant { name: b, payload: y }) => match (a == b, x, y) {
            (false, ..) => Some(Prop::False),
            (true, Some(x), Some(y)) => equate(x, y),
            (true, ..) => Some(Prop::True),
        },
        _ => match (proposition(left), proposition(right)) {
            (Some(a), Some(b)) => Some(a.iff(b)),
            _ => Some(Prop::eq(left.term()?, right.term()?)),
        },
    }
}

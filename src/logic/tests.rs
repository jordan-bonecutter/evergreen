use super::term::*;
use super::{Outcome, prove};

fn v(n: u32) -> TermRef {
    var(Var(n))
}

fn proved(hypotheses: &[Prop], goal: &Prop) -> bool {
    prove(hypotheses, goal) == Outcome::Proved
}

#[test]
fn linear_arithmetic() {
    let (x, y) = (v(1), v(2));
    let hyps = [Prop::Lt(x.clone(), y.clone()), Prop::Le(int(0), x.clone())];
    assert!(proved(&hyps, &Prop::Le(int(1), y.clone())));
    assert!(!proved(&hyps, &Prop::Le(int(2), y)));
}

#[test]
fn integer_tightening() {
    let x = v(1);
    let hyps = [Prop::Lt(int(0), mul(int(2), x.clone())), Prop::Lt(mul(int(2), x.clone()), int(4))];
    assert!(proved(&hyps, &Prop::Eq(x, int(1))));
}

#[test]
fn congruence_through_functions() {
    let (a, b) = (v(1), v(2));
    let f = |t: TermRef| named("f", vec![t]);
    assert!(proved(&[Prop::Eq(a.clone(), b.clone())], &Prop::Eq(f(a.clone()), f(b.clone()))));
    assert!(!proved(&[], &Prop::Eq(f(a), f(b))));
}

#[test]
fn read_over_write() {
    let (array, i, j, value) = (v(1), v(2), v(3), v(4));
    let updated = store(array.clone(), i.clone(), value.clone());
    assert!(proved(&[], &Prop::Eq(select(updated.clone(), i.clone()), value.clone())));
    assert!(proved(&[Prop::ne(i.clone(), j.clone())], &Prop::Eq(select(updated.clone(), j.clone()), select(array, j.clone()))));
    assert!(!proved(&[], &Prop::Eq(select(updated, j), value)));
}

#[test]
fn arithmetic_index_equality() {
    let (array, len, i) = (v(1), v(2), v(3));
    let hyps = [Prop::Le(len.clone(), i.clone()), Prop::Lt(i.clone(), add(len.clone(), int(1)))];
    assert!(proved(&hyps, &Prop::Eq(select(array.clone(), i), select(array, len))));
}

#[test]
fn vec_push_preserves_initialized_prefix() {
    let (types, len, cap, item_type, shape_type, i) = (v(1), v(2), v(3), constant("T"), constant("shape T"), Var(10));
    let before = Prop::forall(
        i,
        Prop::and([Prop::Le(int(0), v(10)), Prop::Lt(v(10), cap.clone())])
            .implies(Prop::Eq(select(types.clone(), v(10)), item_type.clone()).iff(Prop::Lt(v(10), len.clone()))),
    );
    let vacant = Prop::Eq(select(types.clone(), len.clone()), shape_type);
    let length_fits = Prop::Lt(len.clone(), cap.clone());
    let after_types = store(types, len.clone(), item_type.clone());
    let after_len = add(len, int(1));
    let goal = Prop::forall(
        i,
        Prop::and([Prop::Le(int(0), v(10)), Prop::Lt(v(10), cap)])
            .implies(Prop::Eq(select(after_types, v(10)), item_type).iff(Prop::Lt(v(10), after_len))),
    );
    assert_eq!(prove(&[before, vacant, length_fits], &goal), Outcome::Proved);
}

#[test]
fn quantifier_instantiation_at_mentioned_index() {
    let (array, k, i) = (v(1), v(2), Var(10));
    let all_positive = Prop::forall(i, Prop::Lt(int(0), select(array.clone(), v(10))));
    assert!(proved(&[all_positive], &Prop::Le(int(1), select(array, k))));
}

#[test]
fn division_bounds() {
    let (x, c) = (v(1), int(2));
    let half = app(Func::Div, vec![x.clone(), c.clone()]);
    let hyps = [Prop::Le(int(0), x.clone()), Prop::Le(x.clone(), int(9))];
    assert!(proved(&hyps, &Prop::Le(mul(c, half), x)));
}

#[test]
fn boolean_atoms() {
    let flag = v(1);
    let holds = Prop::Holds(flag.clone());
    assert!(proved(&[holds.clone()], &Prop::Eq(flag.clone(), std::sync::Arc::new(Term::True))));
    assert!(!proved(&[], &holds));
}

#[test]
fn failure_reports_open_branch() {
    let x = v(1);
    match prove(&[], &Prop::Lt(x, int(0))) {
        Outcome::Open(props) => assert!(!props.is_empty()),
        other => panic!("expected an open branch, got {other:?}"),
    }
}

#[test]
fn equality_through_zero_addition() {
    let (x, y) = (v(1), v(2));
    assert!(proved(&[Prop::Eq(y.clone(), x.clone())], &Prop::Eq(x.clone(), add(y.clone(), int(0)))));
    let utf8 = |n: TermRef| Prop::Holds(named("std::str::utf8", vec![v(3), n]));
    let body = |n: TermRef| Prop::or([Prop::Eq(n.clone(), int(0)), Prop::and([Prop::Le(int(1), n.clone()), utf8(sub(n, int(1)))])]);
    let hyps = [utf8(x.clone()), utf8(x.clone()).implies(body(x.clone())), body(x.clone()).implies(utf8(x.clone())), Prop::Eq(y.clone(), x.clone())];
    assert!(proved(&hyps, &Prop::Eq(x, add(y, int(0)))));
}

#[test]
fn eight_bytes_rebuild_the_integer() {
    let x = v(1);
    let quotient = |k: u32| v(10 + k);
    let remainder = |k: u32| v(20 + k);
    let limit = num_bigint::BigInt::from(1) << 64;
    let mut hyps = vec![Prop::Le(int(0), x.clone()), Prop::Lt(x.clone(), int(limit))];
    for k in 0..8 {
        let whole = if k == 0 { x.clone() } else { quotient(k - 1) };
        hyps.push(Prop::eq(whole, add(mul(int(256), quotient(k)), remainder(k))));
        hyps.push(Prop::Le(int(0), remainder(k)));
        hyps.push(Prop::Lt(remainder(k), int(256)));
    }
    let rebuilt = (0..8).rev().fold(int(0), |rest, k| add(remainder(k), mul(int(256), rest)));
    assert!(proved(&hyps, &Prop::eq(rebuilt.clone(), x.clone())));
    assert!(!proved(&hyps[2..], &Prop::eq(rebuilt, x)));
}

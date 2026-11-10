use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use num_bigint::BigInt;
use num_traits::{One, Signed, Zero};

use crate::logic::arith::{Linear, System};
use crate::logic::congruence::{Congruence, NodeId};
use crate::logic::term::{Func, Prop, Term, TermRef, mentions, select, subterms, var, Var};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Proved,
    Open(Vec<Prop>),
    Exhausted,
}

pub struct Prover {
    budget: usize,
    next_var: u32,
    relevance: HashMap<Symbol, u8>,
    goal_atoms: HashSet<TermRef>,
    goal_indices: Vec<TermRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Symbol {
    Var(Var),
    Named(Arc<str>),
}

const FAR: u8 = 8;

fn symbols(term: &TermRef, out: &mut Vec<Symbol>) {
    match &**term {
        Term::Var(v) => out.push(Symbol::Var(*v)),
        Term::App(Func::Named(name), args) => {
            if &**name != "type" {
                out.push(Symbol::Named(name.clone()));
            }
            args.iter().for_each(|a| symbols(a, out));
        }
        Term::App(_, args) => args.iter().for_each(|a| symbols(a, out)),
        _ => {}
    }
}

fn prop_symbols(prop: &Prop) -> Vec<Symbol> {
    let mut out = Vec::new();
    for term in prop.terms() {
        symbols(&term, &mut out);
    }
    out
}

fn relevance_map(hypotheses: &[Prop], goal: &Prop) -> HashMap<Symbol, u8> {
    let mut distance: HashMap<Symbol, u8> = prop_symbols(goal).into_iter().map(|s| (s, 0)).collect();
    let literal_symbols: Vec<Vec<Symbol>> = hypotheses.iter().map(prop_symbols).collect();
    for hop in 0..3u8 {
        for symbols in &literal_symbols {
            if symbols.iter().any(|s| distance.get(s) == Some(&hop)) {
                for symbol in symbols {
                    distance.entry(symbol.clone()).or_insert(hop + 1);
                }
            }
        }
    }
    distance
}

pub const BUDGET: usize = 20_000;
const INSTANTIATION_ROUNDS: usize = 5;
const UNFOLDING_LIMIT: usize = 3;
const EAGER_PAIRS: usize = 40;
pub static TRACE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn trace_enabled() -> bool {
    TRACE.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn prove(hypotheses: &[Prop], goal: &Prop) -> Outcome {
    prove_counted(hypotheses, goal).0
}

pub fn prove_counted(hypotheses: &[Prop], goal: &Prop) -> (Outcome, usize) {
    prove_within(hypotheses, goal, BUDGET)
}

pub fn prove_within(hypotheses: &[Prop], goal: &Prop, budget: usize) -> (Outcome, usize) {
    let next_var = hypotheses.iter().chain([goal]).flat_map(|p| p.terms()).map(|t| max_var(&t)).max().unwrap_or(0) + 1;
    let goal_atoms = goal.terms().iter().flat_map(|t| { let mut out = Vec::new(); subterms(t, &mut out); out }).filter(crate::logic::term::predicate).collect();
    let mut goal_indices = Vec::new();
    for term in goal.terms() {
        indices(&term, &mut goal_indices);
    }
    let mut prover = Prover { budget, next_var, relevance: relevance_map(hypotheses, goal), goal_atoms, goal_indices };
    let mut branch = Branch::default();
    branch.order = 1;
    hypotheses.iter().for_each(|h| branch.add(h.clone(), true, &mut prover));
    branch.add(goal.clone(), false, &mut prover);
    let outcome = prover.refute(branch);
    (outcome, budget - prover.budget)
}

fn max_var(term: &TermRef) -> u32 {
    match &**term {
        Term::Var(v) => v.0,
        Term::App(_, args) => args.iter().map(max_var).max().unwrap_or(0),
        _ => 0,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Lit {
    Eq(TermRef, TermRef),
    Ne(TermRef, TermRef),
    Le(TermRef, TermRef),
    Lt(TermRef, TermRef),
}

impl Lit {
    fn prop(&self) -> Prop {
        match self {
            Lit::Eq(a, b) => Prop::Eq(a.clone(), b.clone()),
            Lit::Ne(a, b) => Prop::ne(a.clone(), b.clone()),
            Lit::Le(a, b) => Prop::Le(a.clone(), b.clone()),
            Lit::Lt(a, b) => Prop::Lt(a.clone(), b.clone()),
        }
    }
}

fn disjuncts(prop: Prop) -> Vec<Prop> {
    match prop {
        Prop::Or(ps) => ps.into_iter().flat_map(disjuncts).collect(),
        Prop::Not(inner) => match *inner {
            Prop::And(ps) => ps.into_iter().flat_map(|p| disjuncts(p.not())).collect(),
            other => vec![other.not()],
        },
        other => vec![other],
    }
}

fn refuted(branch: &Branch, theory: &Theory, prop: &Prop) -> bool {
    if let Some(lit) = literal_of(prop) {
        return branch.seen.contains(&negate(&lit)) || refutes_lit(branch, theory, &lit);
    }
    match prop {
        Prop::And(ps) => ps.iter().any(|p| refuted(branch, theory, p)),
        Prop::Or(ps) => ps.iter().all(|p| refuted(branch, theory, p)),
        Prop::Not(inner) => entailed(branch, theory, inner),
        _ => false,
    }
}

fn entailed(branch: &Branch, theory: &Theory, prop: &Prop) -> bool {
    if let Some(lit) = literal_of(prop) {
        return branch.seen.contains(&lit) || refutes_lit(branch, theory, &negate(&lit));
    }
    match prop {
        Prop::And(ps) => ps.iter().all(|p| entailed(branch, theory, p)),
        Prop::Or(ps) => ps.iter().any(|p| entailed(branch, theory, p)),
        Prop::Not(inner) => refuted(branch, theory, inner),
        _ => false,
    }
}

fn refutes_lit(branch: &Branch, theory: &Theory, lit: &Lit) -> bool {
    let known = branch.answers.borrow().get(lit).copied();
    match known {
        Some(None) => return true,
        Some(Some(at)) => {
            let own = prop_symbols(&lit.prop());
            let touched = branch.literals[at..].iter().any(|l| prop_symbols(&l.prop()).iter().any(|s| own.contains(s)));
            if !touched {
                return false;
            }
        }
        None => {}
    }
    let result = theory.refutes(lit);
    branch.answers.borrow_mut().insert(lit.clone(), if result { None } else { Some(branch.literals.len()) });
    result
}

struct Trigger {
    array: TermRef,
    pattern: TermRef,
}

fn triggers(v: Var, body: &Prop) -> Vec<Trigger> {
    let mut out = Vec::new();
    for term in body.terms() {
        collect_triggers(&term, v, &mut out);
    }
    out
}

fn collect_triggers(term: &TermRef, v: Var, out: &mut Vec<Trigger>) {
    if let Term::App(func, args) = &**term {
        if matches!(func, Func::Select | Func::Store) && mentions(&args[1], v) {
            let array = strip_stores(&args[0]);
            if !out.iter().any(|t| t.array == array && t.pattern == args[1]) {
                out.push(Trigger { array, pattern: args[1].clone() });
            }
        }
        args.iter().for_each(|arg| collect_triggers(arg, v, out));
    }
}

fn solve(pattern: &TermRef, v: Var, index: &TermRef) -> Option<TermRef> {
    let is_v = |t: &TermRef| matches!(&**t, Term::Var(x) if *x == v);
    match &**pattern {
        Term::Var(x) if *x == v => Some(index.clone()),
        Term::App(Func::Add, args) if is_v(&args[0]) && !mentions(&args[1], v) => Some(crate::logic::term::sub(index.clone(), args[1].clone())),
        Term::App(Func::Add, args) if is_v(&args[1]) && !mentions(&args[0], v) => Some(crate::logic::term::sub(index.clone(), args[0].clone())),
        Term::App(Func::Sub, args) if is_v(&args[0]) && !mentions(&args[1], v) => Some(crate::logic::term::add(index.clone(), args[1].clone())),
        _ => None,
    }
}

fn indices(term: &TermRef, out: &mut Vec<TermRef>) {
    if let Term::App(func, args) = &**term {
        if matches!(func, Func::Select | Func::Store) && !out.contains(&args[1]) {
            out.push(args[1].clone());
        }
        args.iter().for_each(|arg| indices(arg, out));
    }
}

fn strip_stores(term: &TermRef) -> TermRef {
    match &**term {
        Term::App(Func::Store, args) => strip_stores(&args[0]),
        _ => term.clone(),
    }
}

fn literal_of(prop: &Prop) -> Option<Lit> {
    match prop {
        Prop::Eq(a, b) => Some(Lit::Eq(a.clone(), b.clone())),
        Prop::Le(a, b) => Some(Lit::Le(a.clone(), b.clone())),
        Prop::Lt(a, b) => Some(Lit::Lt(a.clone(), b.clone())),
        Prop::Holds(t) => Some(Lit::Eq(t.clone(), Arc::new(Term::True))),
        Prop::Not(inner) => match &**inner {
            Prop::Eq(a, b) => Some(Lit::Ne(a.clone(), b.clone())),
            Prop::Le(a, b) => Some(Lit::Lt(b.clone(), a.clone())),
            Prop::Lt(a, b) => Some(Lit::Le(b.clone(), a.clone())),
            Prop::Holds(t) => Some(Lit::Eq(t.clone(), Arc::new(Term::False))),
            Prop::Not(inner) => literal_of(inner),
            _ => None,
        },
        _ => None,
    }
}

fn negate(lit: &Lit) -> Lit {
    match lit {
        Lit::Eq(a, b) => Lit::Ne(a.clone(), b.clone()),
        Lit::Ne(a, b) => Lit::Eq(a.clone(), b.clone()),
        Lit::Le(a, b) => Lit::Lt(b.clone(), a.clone()),
        Lit::Lt(a, b) => Lit::Le(b.clone(), a.clone()),
    }
}

#[derive(Clone)]
struct Split {
    alternatives: Vec<Prop>,
    order: u8,
}

#[derive(Default, Clone)]
struct Branch {
    literals: Vec<Lit>,
    seen: HashSet<Lit>,
    quantified: Vec<(Var, Prop)>,
    splits: Vec<Split>,
    order: u8,
    instances: HashSet<(usize, TermRef)>,
    expanded: HashSet<(TermRef, TermRef)>,
    arithmetic_splits: HashSet<Lit>,
    unfoldings: Vec<(TermRef, bool, Prop)>,
    witnesses: Vec<TermRef>,
    focus: Vec<TermRef>,
    answers: std::cell::RefCell<HashMap<Lit, Option<usize>>>,
    unfolded: HashSet<(TermRef, bool)>,
    rounds: usize,
    closed: bool,
}



impl Branch {
    fn add(&mut self, prop: Prop, positive: bool, prover: &mut Prover) {
        match (prop, positive) {
            (Prop::True, true) | (Prop::False, false) => {}
            (Prop::True, false) | (Prop::False, true) => self.closed = true,
            (Prop::Eq(a, b), true) => self.literal(Lit::Eq(a, b)),
            (Prop::Eq(a, b), false) => self.literal(Lit::Ne(a, b)),
            (Prop::Le(a, b), true) => self.literal(Lit::Le(a, b)),
            (Prop::Le(a, b), false) => self.literal(Lit::Lt(b, a)),
            (Prop::Lt(a, b), true) => self.literal(Lit::Lt(a, b)),
            (Prop::Lt(a, b), false) => self.literal(Lit::Le(b, a)),
            (Prop::Holds(t), true) => self.literal(Lit::Eq(t, Arc::new(Term::True))),
            (Prop::Holds(t), false) => self.literal(Lit::Eq(t, Arc::new(Term::False))),
            (Prop::Not(p), positive) => self.add(*p, !positive, prover),
            (Prop::And(ps), true) => ps.into_iter().for_each(|p| self.add(p, true, prover)),
            (Prop::And(ps), false) => self.split(ps.into_iter().map(Prop::not).collect()),
            (Prop::Or(ps), true) => self.split(ps),
            (Prop::Or(ps), false) => ps.into_iter().for_each(|p| self.add(p, false, prover)),
            (Prop::Implies(a, b), true) => self.split(vec![a.not(), *b]),
            (Prop::Implies(a, b), false) => {
                self.add(*a, true, prover);
                self.add(*b, false, prover);
            }
            (Prop::Definition(atom, body), true) => {
                self.unfoldings.push((atom.clone(), true, (*body).clone()));
                self.unfoldings.push((atom, false, body.not()));
            }
            (Prop::Definition(atom, body), false) => self.add(Prop::Holds(atom).iff(*body), false, prover),
            (Prop::Iff(a, b), true) => self.split(vec![Prop::and([(*a).clone(), (*b).clone()]), Prop::and([a.not(), b.not()])]),
            (Prop::Iff(a, b), false) => self.split(vec![Prop::and([(*a).clone(), b.clone().not()]), Prop::and([a.not(), *b])]),
            (Prop::Forall(v, body), true) => self.quantified.push((v, *body)),
            (Prop::Forall(v, body), false) => {
                let witness = var(prover.fresh());
                self.witnesses.push(witness.clone());
                self.add(body.substitute(v, &witness), false, prover);
            }
        }
    }

    fn split(&mut self, alternatives: Vec<Prop>) {
        let alternatives: Vec<Prop> = alternatives.into_iter().flat_map(disjuncts).collect();
        let literals: Vec<Lit> = alternatives.iter().filter_map(literal_of).collect();
        if literals.iter().any(|lit| literals.contains(&negate(lit))) {
            return;
        }
        self.splits.push(Split { alternatives, order: self.order });
    }

    fn literal(&mut self, lit: Lit) {
        if self.seen.insert(lit.clone()) {
            self.literals.push(lit);
        }
    }

    fn open_props(&self) -> Vec<Prop> {
        self.literals.iter().map(Lit::prop).collect()
    }
}

impl Prover {
    fn fresh(&mut self) -> Var {
        self.next_var += 1;
        Var(self.next_var)
    }

    fn refute(&mut self, mut branch: Branch) -> Outcome {
        loop {
            if branch.closed {
                return Outcome::Proved;
            }
            if self.budget == 0 {
                return Outcome::Exhausted;
            }
            self.budget -= 1;
            let pending: Vec<TermRef> = branch.splits.iter().flat_map(|s| s.alternatives.iter()).flat_map(Prop::terms).collect();
            let priority: Vec<TermRef> = self.goal_indices.iter().chain(&branch.witnesses).cloned().collect();
            let mut theory = Theory::new(&branch.literals, &pending, &priority);
            if theory.contradiction() {
                return Outcome::Proved;
            }
            let mut propagated = false;
            loop {
                let Some(units) = self.units(&mut branch, &theory) else { return Outcome::Proved };
                if units.is_empty() {
                    break;
                }
                units.into_iter().for_each(|unit| branch.add(unit, true, self));
                propagated = true;
            }
            if propagated {
                continue;
            }
            let witnesses: Vec<TermRef> = branch.witnesses.iter().chain(&branch.focus).cloned().collect();
            if self.instantiate_at(&mut branch, &theory, &witnesses) {
                continue;
            }
            if let Some((expected, body)) = theory.next_unfolding(&mut branch, Some(&self.goal_atoms)) {
                for term in body.terms() {
                    indices(&term, &mut branch.focus);
                }
                branch.order = if expected { 0 } else { 2 };
                branch.add(body, true, self);
                branch.order = 1;
                continue;
            }
            if let Some(remaining) = self.next_split(&mut branch, &theory) {
                return self.split(&branch, remaining);
            }
            if let Some(alternatives) = theory.array_split(&mut branch) {
                return self.split(&branch, alternatives);
            }
            if self.saturate(&mut branch, &theory) {
                continue;
            }
            if let Some(alternatives) = theory.disequality_split(&mut branch) {
                return self.split(&branch, alternatives);
            }
            return Outcome::Open(branch.open_props());
        }
    }

    fn saturate(&mut self, branch: &mut Branch, theory: &Theory) -> bool {
        if branch.rounds < INSTANTIATION_ROUNDS && self.instantiate(branch, theory) {
            branch.rounds += 1;
            return true;
        }
        if let Some((_, body)) = theory.next_unfolding(branch, None) {
            branch.add(body, true, self);
            return true;
        }
        if let Some((x, y)) = theory.forced_equality() {
            branch.add(Prop::eq(x, y), true, self);
            return true;
        }
        false
    }

    fn units(&self, branch: &mut Branch, theory: &Theory) -> Option<Vec<Prop>> {
        let mut units = Vec::new();
        let mut k = 0;
        while k < branch.splits.len() {
            if branch.splits[k].alternatives.iter().any(|a| entailed(branch, theory, a)) {
                branch.splits.swap_remove(k);
                continue;
            }
            let mut remaining = branch.splits[k].alternatives.iter().filter(|a| !refuted(branch, theory, a));
            let first = remaining.next().cloned();
            if remaining.next().is_some() {
                k += 1;
                continue;
            }
            branch.splits.swap_remove(k);
            units.push(first?);
        }
        Some(units)
    }

    fn next_split(&self, branch: &mut Branch, theory: &Theory) -> Option<Vec<Prop>> {
        let score = |alternatives: &Vec<Prop>| -> u8 {
            alternatives.iter().flat_map(prop_symbols).map(|s| *self.relevance.get(&s).unwrap_or(&FAR)).min().unwrap_or(0)
        };
        let mut counts: HashMap<Lit, usize> = HashMap::new();
        for lit in branch.splits.iter().flat_map(|s| s.alternatives.iter()).filter_map(literal_of) {
            *counts.entry(negate(&lit)).or_default() += 1;
            *counts.entry(lit).or_default() += 1;
        }
        let frequency = |alternatives: &Vec<Prop>| -> usize {
            alternatives.iter().filter_map(literal_of).map(|lit| counts.get(&lit).copied().unwrap_or(0)).max().unwrap_or(0)
        };
        let key = |k: usize| (branch.splits[k].order, score(&branch.splits[k].alternatives), usize::MAX - frequency(&branch.splits[k].alternatives));
        let best = (0..branch.splits.len()).min_by_key(|k| key(*k))?;
        let chosen = branch.splits.swap_remove(best);
        Some(chosen.alternatives.into_iter().filter(|a| !refuted(branch, theory, a)).collect())
    }

    fn split(&mut self, branch: &Branch, alternatives: Vec<Prop>) -> Outcome {
        if trace_enabled() {
            eprintln!("    split (budget {}, {} lits, {} pending): {}", self.budget, branch.literals.len(), branch.splits.len(), alternatives.iter().map(|a| a.to_string()).collect::<Vec<_>>().join("  ||  "));
        }
        let mut excluded: Vec<Prop> = Vec::new();
        for alternative in alternatives {
            let mut child = branch.clone();
            for earlier in &excluded {
                child.add(earlier.clone(), false, self);
            }
            child.add(alternative.clone(), true, self);
            match self.refute(child) {
                Outcome::Proved => {}
                other => return other,
            }
            if literal_of(&alternative).is_some() {
                excluded.push(alternative);
            }
        }
        Outcome::Proved
    }

    fn instantiate(&mut self, branch: &mut Branch, theory: &Theory) -> bool {
        let mut added = false;
        for (k, (v, body)) in branch.quantified.clone().into_iter().enumerate() {
            let triggers = triggers(v, &body);
            let candidates = theory.index_candidates(&triggers, v);
            added |= self.instantiate_one(branch, k, v, &body, &candidates);
        }
        added
    }

    fn instantiate_at(&mut self, branch: &mut Branch, theory: &Theory, indices: &[TermRef]) -> bool {
        let mut added = false;
        for (k, (v, body)) in branch.quantified.clone().into_iter().enumerate() {
            let mut candidates: Vec<TermRef> = Vec::new();
            for trigger in triggers(v, &body) {
                let present = theory.indices_of(&trigger.array);
                for index in indices.iter().filter(|i| present.contains(i)) {
                    if let Some(candidate) = solve(&trigger.pattern, v, index).or(Some(index.clone())) {
                        if !candidates.contains(&candidate) {
                            candidates.push(candidate);
                        }
                    }
                }
            }
            added |= self.instantiate_one(branch, k, v, &body, &candidates);
        }
        added
    }

    fn instantiate_one(&mut self, branch: &mut Branch, k: usize, v: Var, body: &Prop, candidates: &[TermRef]) -> bool {
        let mut added = false;
        for candidate in candidates {
            if branch.instances.insert((k, candidate.clone())) {
                branch.add(body.substitute(v, candidate), true, self);
                added = true;
            }
        }
        added
    }
}

struct Theory {
    cc: Congruence,
    system: System,
    disequalities: Vec<(NodeId, NodeId)>,
    ordered: HashSet<NodeId>,
    linear: Vec<Option<Linear>>,
    refutations: std::cell::RefCell<HashMap<Lit, bool>>,
    priority: HashSet<NodeId>,
}

fn is_arithmetic_func(func: Option<&Func>) -> bool {
    matches!(func, Some(Func::Add | Func::Sub | Func::Mul | Func::Div | Func::Rem | Func::Neg))
}

impl Theory {
    fn new(literals: &[Lit], pending: &[TermRef], priority: &[TermRef]) -> Self {
        let mut cc = Congruence::default();
        let mut disequalities = Vec::new();
        let mut pending_order = Vec::new();
        for term in pending {
            cc.intern(term);
        }
        let priority: HashSet<NodeId> = priority.iter().map(|t| cc.intern(t)).collect();
        for lit in literals {
            match lit {
                Lit::Eq(a, b) => {
                    let (x, y) = (cc.intern(a), cc.intern(b));
                    cc.merge(x, y);
                }
                Lit::Ne(a, b) => disequalities.push((cc.intern(a), cc.intern(b))),
                Lit::Le(a, b) | Lit::Lt(a, b) => pending_order.push((cc.intern(a), cc.intern(b), matches!(lit, Lit::Lt(..)))),
            }
        }
        let mut theory = Theory { cc, system: System::default(), disequalities, ordered: HashSet::new(), linear: Vec::new(), refutations: Default::default(), priority };
        theory.rebuild_system(&pending_order);
        theory.propagate_equalities(&pending_order);
        theory.ordered = pending_order.iter().flat_map(|(a, b, _)| [theory.cc.find(*a), theory.cc.find(*b)]).collect();
        theory.tighten_disequalities();
        theory
    }

    fn tighten_disequalities(&mut self) {
        for _ in 0..2 {
            let mut changed = false;
            for (a, b) in self.disequalities.clone() {
                let (Some(x), Some(y)) = (self.linear[a.0 as usize].clone(), self.linear[b.0 as usize].clone()) else { continue };
                if !self.arithmetic(a) || !self.arithmetic(b) {
                    continue;
                }
                if self.system.implies_le(x.clone(), y.clone()) && !self.system.implies_le(x.clone().plus(1), y.clone()) {
                    self.system.assert_lt(x, y);
                    changed = true;
                } else if self.system.implies_le(y.clone(), x.clone()) && !self.system.implies_le(y.clone().plus(1), x.clone()) {
                    self.system.assert_lt(y, x);
                    changed = true;
                }
            }
            if !changed {
                return;
            }
        }
    }

    fn rebuild_system(&mut self, order: &[(NodeId, NodeId, bool)]) {
        self.linear = self.cc.ids().map(|id| self.linearize(id)).collect();
        let mut system = System::default();
        for (a, b, strict) in order {
            let (Some(x), Some(y)) = (self.linear[a.0 as usize].clone(), self.linear[b.0 as usize].clone()) else { continue };
            if *strict { system.assert_lt(x, y) } else { system.assert_le(x, y) }
        }
        for id in self.cc.ids() {
            let rep = self.cc.find(id);
            if rep == id {
                continue;
            }
            if let (Some(x), Some(y)) = (self.linear[id.0 as usize].clone(), self.linear[rep.0 as usize].clone()) {
                system.assert_eq(x, y);
            }
        }
        for id in self.cc.ids() {
            self.division_axioms(id, &mut system);
        }
        self.system = system;
    }

    fn division_axioms(&self, id: NodeId, system: &mut System) {
        let (Some(func), [x, divisor]) = (self.cc.func(id), self.cc.args(id)) else { return };
        let (Some(x), Some(result)) = (self.linear[x.0 as usize].clone(), self.linear[id.0 as usize].clone()) else { return };
        let Some(c) = self.cc.constant_of(*divisor).filter(|c| c.is_positive()).cloned() else {
            let Some(divisor) = self.linear[divisor.0 as usize].clone() else { return };
            if *func == Func::Rem && system.implies_le(Linear::constant(BigInt::one()), divisor.clone()) {
                system.assert_le(Linear::constant(BigInt::zero()), result.clone());
                system.assert_lt(result, divisor);
            }
            return;
        };
        match func {
            Func::Div => {
                system.assert_le(result.clone().scale(&c), x.clone());
                system.assert_le(x, result.scale(&c).add(&Linear::constant(&c - 1)));
            }
            Func::Rem => {
                system.assert_le(Linear::constant(BigInt::zero()), result.clone());
                system.assert_le(result, Linear::constant(&c - 1));
            }
            _ => {}
        }
    }

    fn linearize(&self, id: NodeId) -> Option<Linear> {
        let rep = self.cc.find(id);
        let term = self.cc.term(id);
        match &**term {
            Term::Int(n) => Some(Linear::constant(n.clone())),
            Term::True | Term::False => None,
            Term::Var(_) => Some(Linear::atom(rep)),
            Term::App(func, _) => {
                let args = self.cc.args(id);
                let arg = |k: usize| self.linearize(args[k]);
                match (func, args.len()) {
                    (Func::Add, 2) => Some(arg(0)?.add(&arg(1)?)),
                    (Func::Sub, 2) => Some(arg(0)?.sub(&arg(1)?)),
                    (Func::Neg, 1) => Some(arg(0)?.negate()),
                    (Func::Mul, 2) => {
                        let (a, b) = (arg(0)?, arg(1)?);
                        match (a.as_constant(), b.as_constant()) {
                            (Some(k), _) => Some(b.scale(k)),
                            (_, Some(k)) => Some(a.scale(k)),
                            _ => Some(Linear::atom(rep)),
                        }
                    }
                    (Func::Div | Func::Rem, 2) => {
                        let (a, b) = (arg(0)?, arg(1)?);
                        match (a.as_constant(), b.as_constant()) {
                            (Some(x), Some(y)) if !y.is_zero() && *func == Func::Div => Some(Linear::constant(num_integer::Integer::div_floor(x, y))),
                            (Some(x), Some(y)) if !y.is_zero() => Some(Linear::constant(num_integer::Integer::mod_floor(x, y))),
                            _ => Some(Linear::atom(rep)),
                        }
                    }
                    _ => Some(Linear::atom(rep)),
                }
            }
        }
    }

    fn propagate_equalities(&mut self, order: &[(NodeId, NodeId, bool)]) {
        for _ in 0..4 {
            if !self.system.feasible() {
                return;
            }
            let mut merged = false;
            let solved = self.system.solved();
            let pairs = self.index_pairs();
            let eager = pairs.len() <= EAGER_PAIRS;
            for (a, b, named) in pairs {
                if self.cc.same(a, b) {
                    continue;
                }
                let (Some(x), Some(y)) = (&self.linear[a.0 as usize], &self.linear[b.0 as usize]) else { continue };
                let difference = solved.canonical(&x.clone().sub(y));
                if difference.coefficients.is_empty() {
                    if difference.constant.is_zero() {
                        self.cc.merge(a, b);
                        merged = true;
                    }
                    continue;
                }
                let prioritized = self.priority.iter().any(|p| self.cc.same(*p, a) || self.cc.same(*p, b));
                if (named || eager || prioritized) && !difference.coefficients.keys().any(|v| !solved.two_sided(*v)) && self.system.implies_eq(x, y) {
                    self.cc.merge(a, b);
                    merged = true;
                }
            }
            if !merged {
                return;
            }
            self.rebuild_system(order);
        }
    }

    fn forced_equality(&self) -> Option<(TermRef, TermRef)> {
        let solved = self.system.solved();
        for (a, b, _) in self.index_pairs() {
            if self.cc.same(a, b) {
                continue;
            }
            let (Some(x), Some(y)) = (&self.linear[a.0 as usize], &self.linear[b.0 as usize]) else { continue };
            let difference = solved.canonical(&x.clone().sub(y));
            if difference.coefficients.is_empty() || difference.coefficients.keys().any(|v| !solved.two_sided(*v)) {
                continue;
            }
            if self.system.implies_eq(x, y) {
                return Some((self.cc.term(a).clone(), self.cc.term(b).clone()));
            }
        }
        None
    }

    fn index_pairs(&self) -> Vec<(NodeId, NodeId, bool)> {
        let mut by_array: BTreeMap<NodeId, Vec<NodeId>> = BTreeMap::new();
        for id in self.cc.ids().filter(|id| matches!(self.cc.func(*id), Some(Func::Select | Func::Store))) {
            let [array, index] = self.cc.args(id) else { continue };
            let base = self.cc.find(self.base_array(*array));
            let group = by_array.entry(base).or_default();
            if !group.contains(index) {
                group.push(*index);
            }
        }
        let mut pairs = Vec::new();
        for group in by_array.into_values() {
            for (k, a) in group.iter().enumerate() {
                for b in &group[k + 1..] {
                    pairs.push((*a, *b, false));
                }
            }
        }
        let mut named: BTreeMap<Arc<str>, Vec<NodeId>> = BTreeMap::new();
        for id in self.cc.ids() {
            if let Some(Func::Named(name)) = self.cc.func(id) {
                named.entry(name.clone()).or_default().push(id);
            }
        }
        for group in named.into_values() {
            for (k, a) in group.iter().enumerate() {
                for b in &group[k + 1..] {
                    let (x, y) = (self.cc.args(*a), self.cc.args(*b));
                    if x.len() != y.len() {
                        continue;
                    }
                    let differing: Vec<(NodeId, NodeId)> = x.iter().zip(y).filter(|(p, q)| !self.cc.same(**p, **q)).map(|(p, q)| (*p, *q)).collect();
                    if let [(p, q)] = differing[..] {
                        pairs.push((p, q, true));
                    }
                }
            }
        }
        pairs
    }

    fn refutes(&self, lit: &Lit) -> bool {
        if let Some(known) = self.refutations.borrow().get(lit) {
            return *known;
        }
        let result = self.refutes_fresh(lit);
        self.refutations.borrow_mut().insert(lit.clone(), result);
        result
    }

    fn refutes_fresh(&self, lit: &Lit) -> bool {
        let (a, b) = match lit {
            Lit::Eq(a, b) | Lit::Ne(a, b) | Lit::Le(a, b) | Lit::Lt(a, b) => (self.cc.lookup(a), self.cc.lookup(b)),
        };
        let (Some(a), Some(b)) = (a, b) else { return false };
        let linear = |id: NodeId| self.linear.get(id.0 as usize).cloned().flatten();
        match lit {
            Lit::Eq(..) => self.disequalities.iter().any(|(x, y)| self.cc.same(*x, a) && self.cc.same(*y, b) || self.cc.same(*x, b) && self.cc.same(*y, a))
                || self.cc.conflicting(a, b)
                || linear(a).zip(linear(b)).is_some_and(|(x, y)| self.system.implies_le(x.clone().plus(1), y.clone()) || self.system.implies_le(y.plus(1), x)),
            Lit::Ne(..) => self.cc.same(a, b) || linear(a).zip(linear(b)).is_some_and(|(x, y)| self.system.implies_eq(&x, &y)),
            Lit::Le(..) => linear(a).zip(linear(b)).is_some_and(|(x, y)| self.system.implies_le(y.plus(1), x)),
            Lit::Lt(..) => linear(a).zip(linear(b)).is_some_and(|(x, y)| self.system.implies_le(y, x)),
        }
    }

    fn contradiction(&mut self) -> bool {
        self.cc.conflicting_constants()
            || self.disequalities.iter().any(|(a, b)| self.cc.same(*a, *b))
            || !self.system.feasible()
            || self.disequalities.iter().any(|(a, b)| self.forced_equal(*a, *b))
    }

    fn forced_equal(&self, a: NodeId, b: NodeId) -> bool {
        let (Some(x), Some(y)) = (&self.linear[a.0 as usize], &self.linear[b.0 as usize]) else { return false };
        let difference = x.clone().sub(y);
        difference.coefficients.is_empty() && difference.constant.is_zero() || self.arithmetic(a) && self.arithmetic(b) && self.system.implies_eq(x, y)
    }

    fn array_split(&self, branch: &mut Branch) -> Option<Vec<Prop>> {
        for sel in self.cc.ids().filter(|id| self.cc.func(*id) == Some(&Func::Select)) {
            let [array, index] = self.cc.args(sel) else { continue };
            for store in self.cc.members(*array).filter(|m| self.cc.func(*m) == Some(&Func::Store)) {
                let [base, written, value] = self.cc.args(store) else { continue };
                let key = (self.cc.term(sel).clone(), self.cc.term(store).clone());
                if branch.expanded.contains(&key) {
                    continue;
                }
                branch.expanded.insert(key);
                let (i, j) = (self.cc.term(*written).clone(), self.cc.term(*index).clone());
                let result = self.cc.term(sel).clone();
                let hit = Prop::and([Prop::eq(i.clone(), j.clone()), Prop::eq(result.clone(), self.cc.term(*value).clone())]);
                let miss = Prop::and([Prop::ne(i, j.clone()), Prop::eq(result, select(self.cc.term(*base).clone(), j))]);
                return Some(vec![hit, miss]);
            }
        }
        None
    }

    fn next_unfolding(&self, branch: &mut Branch, only: Option<&HashSet<TermRef>>) -> Option<(bool, Prop)> {
        if branch.unfolded.len() >= UNFOLDING_LIMIT {
            return None;
        }
        let truth = self.cc.lookup(&Arc::new(Term::True));
        let falsity = self.cc.lookup(&Arc::new(Term::False));
        let holds = |atom: &TermRef, expected: bool| {
            let value = if expected { truth } else { falsity };
            matches!((self.cc.lookup(atom), value), (Some(id), Some(value)) if self.cc.same(id, value))
        };
        let wanted = |atom: &TermRef| only.is_none_or(|atoms| atoms.contains(atom));
        let position = branch.unfoldings.iter().position(|(atom, expected, _)| !branch.unfolded.contains(&(atom.clone(), *expected)) && holds(atom, *expected) && wanted(atom))?;
        let (atom, expected, body) = branch.unfoldings[position].clone();
        branch.unfolded.insert((atom, expected));
        Some((expected, body))
    }

    fn disequality_split(&self, branch: &mut Branch) -> Option<Vec<Prop>> {
        for (a, b) in &self.disequalities {
            let lit = Lit::Ne(self.cc.term(*a).clone(), self.cc.term(*b).clone());
            if branch.arithmetic_splits.contains(&lit) || !self.arithmetic(*a) || !self.arithmetic(*b) {
                continue;
            }
            branch.arithmetic_splits.insert(lit);
            let (x, y) = (self.cc.term(*a).clone(), self.cc.term(*b).clone());
            return Some(vec![Prop::Lt(x.clone(), y.clone()), Prop::Lt(y, x)]);
        }
        None
    }

    fn arithmetic(&self, id: NodeId) -> bool {
        let rep = self.cc.find(id);
        if self.cc.members(id).any(|m| matches!(&**self.cc.term(m), Term::App(Func::Named(n), _) if &**n == "type")) {
            return false;
        }
        self.ordered.contains(&rep)
            || self.cc.members(id).any(|m| matches!(&**self.cc.term(m), Term::Int(_)) || is_arithmetic_func(self.cc.func(m)))
            || self.cc.ids().any(|other| {
                let indexed = matches!(self.cc.func(other), Some(Func::Select | Func::Store)) && self.cc.args(other).get(1).is_some_and(|i| self.cc.find(*i) == rep);
                indexed || is_arithmetic_func(self.cc.func(other)) && self.cc.args(other).iter().any(|a| self.cc.find(*a) == rep)
            })
    }

    fn index_candidates(&self, triggers: &[Trigger], v: Var) -> Vec<TermRef> {
        let mut candidates: Vec<TermRef> = Vec::new();
        for trigger in triggers {
            for index in self.indices_of(&trigger.array) {
                if let Some(candidate) = solve(&trigger.pattern, v, &index).or(Some(index)) {
                    if !candidates.contains(&candidate) {
                        candidates.push(candidate);
                    }
                }
            }
        }
        candidates
    }

    fn indices_of(&self, array: &TermRef) -> Vec<TermRef> {
        let class = self.cc.lookup(array).map(|id| self.cc.find(id));
        let mut out = Vec::new();
        for id in self.cc.ids() {
            if !matches!(self.cc.func(id), Some(Func::Select | Func::Store)) {
                continue;
            }
            let target = self.cc.args(id)[0];
            let matches = class.is_some_and(|class| self.cc.same(class, target) || self.cc.same(class, self.base_array(target))) || *array == self.base_term(target);
            if matches {
                let index = self.cc.term(self.cc.args(id)[1]).clone();
                if !out.contains(&index) {
                    out.push(index);
                }
            }
        }
        out
    }


    fn base_array(&self, mut id: NodeId) -> NodeId {
        while self.cc.func(id) == Some(&Func::Store) {
            id = self.cc.args(id)[0];
        }
        id
    }

    fn base_term(&self, id: NodeId) -> TermRef {
        self.cc.term(self.base_array(id)).clone()
    }
}

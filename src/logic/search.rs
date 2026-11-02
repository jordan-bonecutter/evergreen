use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use num_bigint::BigInt;
use num_traits::{One, Signed, Zero};

use crate::logic::arith::{Linear, System};
use crate::logic::congruence::{Congruence, NodeId};
use crate::logic::term::{Func, Prop, Term, TermRef, mentions, select, var, Var};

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
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Symbol {
    Var(Var),
    Named(Rc<str>),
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
    let literal_symbols: Vec<Vec<Symbol>> = hypotheses.iter().filter(|h| literal_of(h).is_some()).map(prop_symbols).collect();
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

const BUDGET: usize = 20_000;
const INSTANTIATION_ROUNDS: usize = 3;

pub static TRACE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn trace_enabled() -> bool {
    TRACE.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn prove(hypotheses: &[Prop], goal: &Prop) -> Outcome {
    prove_counted(hypotheses, goal).0
}

pub fn prove_counted(hypotheses: &[Prop], goal: &Prop) -> (Outcome, usize) {
    let next_var = hypotheses.iter().chain([goal]).flat_map(|p| p.terms()).map(|t| max_var(&t)).max().unwrap_or(0) + 1;
    let mut prover = Prover { budget: BUDGET, next_var, relevance: relevance_map(hypotheses, goal) };
    let mut branch = Branch::default();
    hypotheses.iter().for_each(|h| branch.add(h.clone(), true, &mut prover));
    branch.add(goal.clone(), false, &mut prover);
    let outcome = prover.refute(branch);
    (outcome, BUDGET - prover.budget)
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

fn refuted(branch: &Branch, theory: &Theory, prop: &Prop) -> bool {
    if let Some(lit) = literal_of(prop) {
        return branch.seen.contains(&negate(&lit)) || theory.refutes(&lit);
    }
    match prop {
        Prop::And(ps) => ps.iter().any(|p| refuted(branch, theory, p)),
        Prop::Not(inner) => match &**inner {
            Prop::And(ps) => ps.iter().all(|p| literal_of(p).is_some_and(|lit| branch.seen.contains(&lit) || theory.refutes(&negate(&lit)))),
            Prop::Or(ps) => ps.iter().any(|p| literal_of(p).is_some_and(|lit| branch.seen.contains(&lit) || theory.refutes(&negate(&lit)))),
            _ => false,
        },
        Prop::Or(ps) => ps.iter().all(|p| refuted(branch, theory, p)),
        _ => false,
    }
}

fn triggers(v: Var, body: &Prop) -> Vec<TermRef> {
    let mut out = Vec::new();
    for term in body.terms() {
        collect_triggers(&term, v, &mut out);
    }
    out
}

fn collect_triggers(term: &TermRef, v: Var, out: &mut Vec<TermRef>) {
    if let Term::App(func, args) = &**term {
        if matches!(func, Func::Select | Func::Store) && mentions(&args[1], v) {
            let base = strip_stores(&args[0]);
            if !out.contains(&base) {
                out.push(base);
            }
        }
        args.iter().for_each(|arg| collect_triggers(arg, v, out));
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
        Prop::Holds(t) => Some(Lit::Eq(t.clone(), Rc::new(Term::True))),
        Prop::Not(inner) => match &**inner {
            Prop::Eq(a, b) => Some(Lit::Ne(a.clone(), b.clone())),
            Prop::Le(a, b) => Some(Lit::Lt(b.clone(), a.clone())),
            Prop::Lt(a, b) => Some(Lit::Le(b.clone(), a.clone())),
            Prop::Holds(t) => Some(Lit::Eq(t.clone(), Rc::new(Term::False))),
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

#[derive(Default, Clone)]
struct Branch {
    literals: Vec<Lit>,
    seen: HashSet<Lit>,
    quantified: Vec<(Var, Prop)>,
    splits: Vec<Vec<Prop>>,
    instances: HashSet<(usize, TermRef)>,
    expanded: HashSet<(TermRef, TermRef)>,
    arithmetic_splits: HashSet<Lit>,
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
            (Prop::Holds(t), true) => self.literal(Lit::Eq(t, Rc::new(Term::True))),
            (Prop::Holds(t), false) => self.literal(Lit::Eq(t, Rc::new(Term::False))),
            (Prop::Not(p), positive) => self.add(*p, !positive, prover),
            (Prop::And(ps), true) => ps.into_iter().for_each(|p| self.add(p, true, prover)),
            (Prop::And(ps), false) => self.splits.push(ps.into_iter().map(Prop::not).collect()),
            (Prop::Or(ps), true) => self.splits.push(ps),
            (Prop::Or(ps), false) => ps.into_iter().for_each(|p| self.add(p, false, prover)),
            (Prop::Implies(a, b), true) => self.splits.push(vec![a.not(), *b]),
            (Prop::Implies(a, b), false) => {
                self.add(*a, true, prover);
                self.add(*b, false, prover);
            }
            (Prop::Iff(a, b), true) => self.splits.push(vec![Prop::and([(*a).clone(), (*b).clone()]), Prop::and([a.not(), b.not()])]),
            (Prop::Iff(a, b), false) => self.splits.push(vec![Prop::and([(*a).clone(), b.clone().not()]), Prop::and([a.not(), *b])]),
            (Prop::Forall(v, body), true) => self.quantified.push((v, *body)),
            (Prop::Forall(v, body), false) => {
                let witness = var(prover.fresh());
                self.add(body.substitute(v, &witness), false, prover);
            }
        }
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
            let mut theory = Theory::new(&branch.literals);
            if theory.contradiction() {
                return Outcome::Proved;
            }
            if let Some(alternatives) = self.next_split(&mut branch) {
                if alternatives.iter().any(|a| literal_of(a).is_some_and(|lit| branch.seen.contains(&lit))) {
                    continue;
                }
                let remaining = self.prune(&branch, &theory, alternatives);
                match remaining.len() {
                    0 => return Outcome::Proved,
                    1 => {
                        branch.add(remaining.into_iter().next().unwrap(), true, self);
                        continue;
                    }
                    _ => return self.split(&branch, remaining),
                }
            }
            if let Some(alternatives) = theory.array_split(&mut branch) {
                return self.split(&branch, alternatives);
            }
            if branch.rounds < INSTANTIATION_ROUNDS && self.instantiate(&mut branch, &theory) {
                branch.rounds += 1;
                continue;
            }
            if let Some(alternatives) = theory.disequality_split(&mut branch) {
                return self.split(&branch, alternatives);
            }
            return Outcome::Open(branch.open_props());
        }
    }

    fn next_split(&self, branch: &mut Branch) -> Option<Vec<Prop>> {
        if branch.splits.is_empty() {
            return None;
        }
        let score = |alternatives: &Vec<Prop>| -> u8 {
            alternatives.iter().flat_map(prop_symbols).map(|s| *self.relevance.get(&s).unwrap_or(&FAR)).min().unwrap_or(0)
        };
        let best = (0..branch.splits.len()).min_by_key(|k| score(&branch.splits[*k])).unwrap();
        Some(branch.splits.swap_remove(best))
    }

    fn prune(&mut self, branch: &Branch, theory: &Theory, alternatives: Vec<Prop>) -> Vec<Prop> {
        alternatives.into_iter().filter(|alternative| !refuted(branch, theory, alternative)).collect()
    }

    fn split(&mut self, branch: &Branch, alternatives: Vec<Prop>) -> Outcome {
        if trace_enabled() && self.budget % 50 == 0 {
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
            let candidates = theory.index_candidates(&triggers);
            for candidate in &candidates {
                if branch.instances.insert((k, candidate.clone())) {
                    branch.add(body.substitute(v, candidate), true, self);
                    added = true;
                }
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
    literals: Vec<Lit>,
}

fn is_arithmetic_func(func: Option<&Func>) -> bool {
    matches!(func, Some(Func::Add | Func::Sub | Func::Mul | Func::Div | Func::Rem | Func::Neg))
}

impl Theory {
    fn new(literals: &[Lit]) -> Self {
        let mut cc = Congruence::default();
        let mut disequalities = Vec::new();
        let mut pending_order = Vec::new();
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
        let mut theory = Theory { cc, system: System::default(), disequalities, ordered: HashSet::new(), linear: Vec::new(), literals: literals.to_vec() };
        theory.rebuild_system(&pending_order);
        theory.propagate_equalities(&pending_order);
        theory.ordered = pending_order.iter().flat_map(|(a, b, _)| [theory.cc.find(*a), theory.cc.find(*b)]).collect();
        theory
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
            for (a, b) in self.index_pairs() {
                if self.cc.same(a, b) {
                    continue;
                }
                let (Some(x), Some(y)) = (&self.linear[a.0 as usize], &self.linear[b.0 as usize]) else { continue };
                if self.system.implies_eq(x, y) {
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

    fn index_pairs(&self) -> Vec<(NodeId, NodeId)> {
        let indices: Vec<NodeId> = self
            .cc
            .ids()
            .filter(|id| matches!(self.cc.func(*id), Some(Func::Select | Func::Store)))
            .map(|id| self.cc.args(id)[1])
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        let mut pairs = Vec::new();
        for (k, a) in indices.iter().enumerate() {
            for b in &indices[k + 1..] {
                pairs.push((*a, *b));
            }
        }
        pairs
    }

    fn refutes(&self, lit: &Lit) -> bool {
        let mut literals = self.literals.clone();
        literals.push(lit.clone());
        Theory::new(&literals).contradiction()
    }

    fn contradiction(&mut self) -> bool {
        self.cc.conflicting_constants()
            || self.disequalities.iter().any(|(a, b)| self.cc.same(*a, *b))
            || !self.system.feasible()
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

    fn index_candidates(&self, triggers: &[TermRef]) -> Vec<TermRef> {
        let candidates = self.matching_indices(triggers);
        if candidates.is_empty() && !triggers.is_empty() { self.matching_indices(&[]) } else { candidates }
    }

    fn matching_indices(&self, triggers: &[TermRef]) -> Vec<TermRef> {
        let mut candidates: Vec<TermRef> = Vec::new();
        let mut seen = HashSet::new();
        let trigger_classes: Vec<Option<NodeId>> = triggers.iter().map(|t| self.cc.lookup(t).map(|id| self.cc.find(id))).collect();
        for id in self.cc.ids() {
            if !matches!(self.cc.func(id), Some(Func::Select | Func::Store)) {
                continue;
            }
            let array = self.cc.args(id)[0];
            let matches_trigger = triggers.is_empty()
                || trigger_classes.iter().any(|class| class.is_some_and(|class| self.cc.same(class, array) || self.cc.same(class, self.base_array(array))))
                || triggers.iter().any(|t| *t == self.base_term(array));
            if !matches_trigger {
                continue;
            }
            let index = self.cc.term(self.cc.args(id)[1]).clone();
            if seen.insert(index.clone()) {
                candidates.push(index);
            }
        }
        candidates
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

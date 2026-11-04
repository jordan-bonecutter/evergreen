use std::collections::{HashMap, HashSet};
use std::fmt::Write;

use crate::check::state::{State, Symbols};
use crate::diagnostics::Diagnostic;
use crate::logic::term::{variables, Func, Prop, Term, TermRef};
use crate::logic::{BUDGET, Outcome, prove_within};
use crate::model::decls::Program;
use crate::source::Span;

pub fn query(state: &State, goal: &Prop) -> bool {
    let started = crate::check::tracing().then(std::time::Instant::now);
    let proved = matches!(attempt(&state.hyps, goal, QUERY_BUDGET).0, Outcome::Proved);
    if let Some(started) = started {
        let mut text = String::new();
        crate::logic::term::sexp_prop(goal, &mut text);
        eprintln!("      [{:8.3}s] query {:?} {} hyps: {text}", crate::check::elapsed(), started.elapsed(), state.hyps.len());
    }
    proved
}

const QUERY_BUDGET: usize = 400;
const HOPS: usize = 3;

fn attempt(hyps: &[Prop], goal: &Prop, budget: usize) -> (Outcome, usize) {
    let near = relevant(hyps, goal);
    let (outcome, checks) = prove_within(&near, goal, budget);
    if outcome == Outcome::Proved || near.len() == hyps.len() {
        return (outcome, checks);
    }
    let (outcome, more) = prove_within(hyps, goal, budget);
    (outcome, checks + more)
}

fn relevant(hyps: &[Prop], goal: &Prop) -> Vec<Prop> {
    let classes = Equalities::of(hyps);
    let keys = |prop: &Prop| -> Vec<TermRef> {
        let mut vars = Vec::new();
        prop.terms().iter().for_each(|t| variables(t, &mut vars));
        vars.iter().map(|v| classes.root(v)).collect()
    };
    let hyp_keys: Vec<Vec<TermRef>> = hyps.iter().map(keys).collect();
    let mut near: HashSet<TermRef> = keys(goal).into_iter().collect();
    let mut chosen: Vec<bool> = hyp_keys.iter().map(Vec::is_empty).collect();
    for _ in 0..HOPS {
        let mut reached = Vec::new();
        for (k, keys) in hyp_keys.iter().enumerate() {
            if !chosen[k] && keys.iter().any(|key| near.contains(key)) {
                chosen[k] = true;
                reached.extend(keys.iter().cloned());
            }
        }
        near.extend(reached);
    }
    hyps.iter().zip(&chosen).filter(|(_, chosen)| **chosen).map(|(h, _)| h.clone()).collect()
}


pub struct Equalities {
    parent: HashMap<TermRef, TermRef>,
}

impl Equalities {
    pub fn of(hyps: &[Prop]) -> Self {
        let mut out = Equalities { parent: HashMap::new() };
        for hyp in hyps {
            out.absorb(hyp);
        }
        out
    }

    fn absorb(&mut self, prop: &Prop) {
        match prop {
            Prop::Eq(a, b) => {
                let (a, b) = (self.root(a), self.root(b));
                if a != b {
                    self.parent.insert(a, b);
                }
            }
            Prop::And(props) => props.iter().for_each(|p| self.absorb(p)),
            _ => {}
        }
    }

    pub fn root(&self, term: &TermRef) -> TermRef {
        let mut current = term.clone();
        while let Some(next) = self.parent.get(&current) {
            current = next.clone();
        }
        current
    }

    pub fn same(&self, a: &TermRef, b: &TermRef) -> bool {
        self.root(a) == self.root(b)
    }
}

pub fn entailed_counted(state: &State, goal: &Prop) -> (Result<(), Outcome>, usize) {
    let (outcome, checks) = attempt(&state.hyps, goal, BUDGET);
    (match outcome {
        Outcome::Proved => Ok(()),
        other => Err(other),
    }, checks)
}

pub fn failure(program: &Program, state: &State, span: Span, what: &str, goal: &Prop, outcome: Outcome) -> Diagnostic {
    let symbols = state.symbols.borrow();
    let mut diagnostic = Diagnostic::new(span, format!("cannot prove {what}: {}", render_prop(program, &symbols, goal)));
    match outcome {
        Outcome::Exhausted => diagnostic = diagnostic.note("proof search exhausted its budget"),
        Outcome::Open(_) if matches!(goal, Prop::False) => {}
        Outcome::Open(literals) => {
            let shown: Vec<String> = literals.iter().take(40).map(|l| render_prop(program, &symbols, l)).collect();
            if !shown.is_empty() {
                diagnostic = diagnostic.note(format!("the goal is false when:\n    {}", shown.join("\n    ")));
            }
        }
        Outcome::Proved => {}
    }
    diagnostic
}

pub fn render_prop(program: &Program, symbols: &Symbols, prop: &Prop) -> String {
    let mut out = String::new();
    write_prop(program, symbols, prop, &mut out);
    out
}

fn write_prop(program: &Program, symbols: &Symbols, prop: &Prop, out: &mut String) {
    match prop {
        Prop::True => out.push_str("true"),
        Prop::False => out.push_str("false"),
        Prop::Eq(a, b) => {
            write_term(program, symbols, a, out);
            out.push_str(" == ");
            write_term(program, symbols, b, out);
        }
        Prop::Le(a, b) => {
            write_term(program, symbols, a, out);
            out.push_str(" <= ");
            write_term(program, symbols, b, out);
        }
        Prop::Lt(a, b) => {
            write_term(program, symbols, a, out);
            out.push_str(" < ");
            write_term(program, symbols, b, out);
        }
        Prop::Holds(t) => write_term(program, symbols, t, out),
        Prop::Not(inner) => match &**inner {
            Prop::Eq(a, b) => {
                write_term(program, symbols, a, out);
                out.push_str(" != ");
                write_term(program, symbols, b, out);
            }
            other => {
                out.push_str("!(");
                write_prop(program, symbols, other, out);
                out.push(')');
            }
        },
        Prop::And(ps) => join(program, symbols, ps, " && ", out),
        Prop::Or(ps) => join(program, symbols, ps, " || ", out),
        Prop::Implies(a, b) => {
            out.push('(');
            write_prop(program, symbols, a, out);
            out.push_str(") => (");
            write_prop(program, symbols, b, out);
            out.push(')');
        }
        Prop::Iff(a, b) => {
            out.push('(');
            write_prop(program, symbols, a, out);
            out.push_str(") <=> (");
            write_prop(program, symbols, b, out);
            out.push(')');
        }
        Prop::Definition(atom, body) => {
            write_term(program, symbols, atom, out);
            out.push_str(" := (");
            write_prop(program, symbols, body, out);
            out.push(')');
        }
        Prop::Forall(v, body) => {
            write!(out, "forall {}. ", symbols.names.get(v.0 as usize).map_or_else(|| format!("?{}", v.0), |n| n.clone())).unwrap();
            write_prop(program, symbols, body, out);
        }
    }
}

fn join(program: &Program, symbols: &Symbols, props: &[Prop], separator: &str, out: &mut String) {
    out.push('(');
    for (k, prop) in props.iter().enumerate() {
        if k > 0 {
            out.push_str(separator);
        }
        write_prop(program, symbols, prop, out);
    }
    out.push(')');
}

pub fn render_term(program: &Program, symbols: &Symbols, term: &TermRef) -> String {
    let mut out = String::new();
    write_term(program, symbols, term, &mut out);
    out
}

fn write_term(program: &Program, symbols: &Symbols, term: &TermRef, out: &mut String) {
    match &**term {
        Term::Int(n) => write!(out, "{n}").unwrap(),
        Term::True => out.push_str("true"),
        Term::False => out.push_str("false"),
        Term::Var(v) => match symbols.names.get(v.0 as usize) {
            Some(name) if symbols.ambiguous(name) => write!(out, "{name}#{}", v.0).unwrap(),
            Some(name) => out.push_str(name),
            None => write!(out, "?{}", v.0).unwrap(),
        },
        Term::App(Func::Named(name), args) if &**name == "type" => match args.first().map(|a| &**a) {
            Some(Term::Int(index)) => {
                let index: usize = index.try_into().unwrap_or(usize::MAX);
                match symbols.tags.get(index) {
                    Some(ty) => out.push_str(&program.type_name(ty)),
                    None => out.push_str("<type>"),
                }
            }
            _ => out.push_str("<type>"),
        },
        Term::App(func, args) => {
            let binary = |symbol: &str, out: &mut String| {
                out.push('(');
                write_term(program, symbols, &args[0], out);
                write!(out, " {symbol} ").unwrap();
                write_term(program, symbols, &args[1], out);
                out.push(')');
            };
            match (func, args.len()) {
                (Func::Add, 2) => binary("+", out),
                (Func::Sub, 2) => binary("-", out),
                (Func::Mul, 2) => binary("*", out),
                (Func::Div, 2) => binary("/", out),
                (Func::Rem, 2) => binary("%", out),
                (Func::Neg, 1) => {
                    out.push('-');
                    write_term(program, symbols, &args[0], out);
                }
                (Func::Select, 2) => {
                    write_term(program, symbols, &args[0], out);
                    out.push('[');
                    write_term(program, symbols, &args[1], out);
                    out.push(']');
                }
                (Func::Store, 3) => {
                    write_term(program, symbols, &args[0], out);
                    out.push('[');
                    write_term(program, symbols, &args[1], out);
                    out.push_str(" := ");
                    write_term(program, symbols, &args[2], out);
                    out.push(']');
                }
                (Func::Named(name), 0) => out.push_str(name),
                (Func::Named(name), _) => {
                    out.push_str(name);
                    out.push('(');
                    for (k, arg) in args.iter().enumerate() {
                        if k > 0 {
                            out.push_str(", ");
                        }
                        write_term(program, symbols, arg, out);
                    }
                    out.push(')');
                }
                _ => write!(out, "{term}").unwrap(),
            }
        }
    }
}

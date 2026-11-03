use std::fmt;
use std::rc::Rc;

use num_bigint::BigInt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Var(pub u32);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Func {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Neg,
    Select,
    Store,
    Named(Rc<str>),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Term {
    Int(BigInt),
    True,
    False,
    Var(Var),
    App(Func, Vec<TermRef>),
}

pub type TermRef = Rc<Term>;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Prop {
    True,
    False,
    Eq(TermRef, TermRef),
    Le(TermRef, TermRef),
    Lt(TermRef, TermRef),
    Holds(TermRef),
    Not(Box<Prop>),
    And(Vec<Prop>),
    Or(Vec<Prop>),
    Implies(Box<Prop>, Box<Prop>),
    Iff(Box<Prop>, Box<Prop>),
    Definition(TermRef, Box<Prop>),
    Forall(Var, Box<Prop>),
}

pub fn int(value: impl Into<BigInt>) -> TermRef {
    Rc::new(Term::Int(value.into()))
}

pub fn var(v: Var) -> TermRef {
    Rc::new(Term::Var(v))
}

pub fn app(func: Func, args: Vec<TermRef>) -> TermRef {
    Rc::new(Term::App(func, args))
}

pub fn add(a: TermRef, b: TermRef) -> TermRef {
    app(Func::Add, vec![a, b])
}

pub fn sub(a: TermRef, b: TermRef) -> TermRef {
    app(Func::Sub, vec![a, b])
}

pub fn mul(a: TermRef, b: TermRef) -> TermRef {
    app(Func::Mul, vec![a, b])
}

pub fn select(array: TermRef, index: TermRef) -> TermRef {
    app(Func::Select, vec![array, index])
}

pub fn store(array: TermRef, index: TermRef, value: TermRef) -> TermRef {
    app(Func::Store, vec![array, index, value])
}

pub fn named(name: &str, args: Vec<TermRef>) -> TermRef {
    app(Func::Named(Rc::from(name)), args)
}

pub fn project(term: &TermRef, k: usize) -> TermRef {
    match &**term {
        Term::App(Func::Named(name), args) if &**name == "record" && k < args.len() => args[k].clone(),
        _ => named(&format!("field{k}"), vec![term.clone()]),
    }
}

pub fn predicate(term: &TermRef) -> bool {
    matches!(&**term, Term::App(Func::Named(name), _) if name.contains("::"))
}

pub fn constant(name: &str) -> TermRef {
    named(name, Vec::new())
}

impl Prop {
    pub fn definitional(&self) -> bool {
        matches!(self, Prop::Definition(..))
    }

    pub fn eq(a: TermRef, b: TermRef) -> Prop {
        match (&*a, &*b) {
            _ if a == b => Prop::True,
            (Term::Int(x), Term::Int(y)) => {
                if x == y { Prop::True } else { Prop::False }
            }
            _ => Prop::Eq(a, b),
        }
    }

    pub fn ne(a: TermRef, b: TermRef) -> Prop {
        Prop::Not(Box::new(Prop::Eq(a, b)))
    }

    pub fn not(self) -> Prop {
        match self {
            Prop::Not(inner) => *inner,
            Prop::True => Prop::False,
            Prop::False => Prop::True,
            other => Prop::Not(Box::new(other)),
        }
    }

    pub fn and(props: impl IntoIterator<Item = Prop>) -> Prop {
        let mut flat = Vec::new();
        for prop in props {
            match prop {
                Prop::True => {}
                Prop::And(inner) => flat.extend(inner),
                other => flat.push(other),
            }
        }
        match flat.len() {
            0 => Prop::True,
            1 => flat.pop().unwrap(),
            _ => Prop::And(flat),
        }
    }

    pub fn or(props: impl IntoIterator<Item = Prop>) -> Prop {
        let mut flat = Vec::new();
        for prop in props {
            match prop {
                Prop::False => {}
                Prop::Or(inner) => flat.extend(inner),
                other => flat.push(other),
            }
        }
        match flat.len() {
            0 => Prop::False,
            1 => flat.pop().unwrap(),
            _ => Prop::Or(flat),
        }
    }

    pub fn implies(self, other: Prop) -> Prop {
        match (self, other) {
            (Prop::False, _) | (_, Prop::True) => Prop::True,
            (Prop::True, other) => other,
            (this, other) => Prop::Implies(Box::new(this), Box::new(other)),
        }
    }

    pub fn iff(self, other: Prop) -> Prop {
        Prop::Iff(Box::new(self), Box::new(other))
    }

    pub fn definition(atom: TermRef, body: Prop) -> Prop {
        Prop::Definition(atom, Box::new(body))
    }

    pub fn forall(v: Var, body: Prop) -> Prop {
        Prop::Forall(v, Box::new(body))
    }

    pub fn substitute(&self, from: Var, to: &TermRef) -> Prop {
        self.map_terms(&|term| substitute_term(term, from, to))
    }

    pub fn map_terms(&self, f: &dyn Fn(&TermRef) -> TermRef) -> Prop {
        match self {
            Prop::True => Prop::True,
            Prop::False => Prop::False,
            Prop::Eq(a, b) => Prop::Eq(f(a), f(b)),
            Prop::Le(a, b) => Prop::Le(f(a), f(b)),
            Prop::Lt(a, b) => Prop::Lt(f(a), f(b)),
            Prop::Holds(t) => Prop::Holds(f(t)),
            Prop::Not(p) => Prop::Not(Box::new(p.map_terms(f))),
            Prop::And(ps) => Prop::And(ps.iter().map(|p| p.map_terms(f)).collect()),
            Prop::Or(ps) => Prop::Or(ps.iter().map(|p| p.map_terms(f)).collect()),
            Prop::Implies(a, b) => Prop::Implies(Box::new(a.map_terms(f)), Box::new(b.map_terms(f))),
            Prop::Iff(a, b) => Prop::Iff(Box::new(a.map_terms(f)), Box::new(b.map_terms(f))),
            Prop::Definition(atom, body) => Prop::Definition(f(atom), Box::new(body.map_terms(f))),
            Prop::Forall(v, body) => Prop::Forall(*v, Box::new(body.map_terms(f))),
        }
    }

    pub fn terms(&self) -> Vec<TermRef> {
        let mut out = Vec::new();
        self.collect_terms(&mut out);
        out
    }

    fn collect_terms(&self, out: &mut Vec<TermRef>) {
        match self {
            Prop::True | Prop::False => {}
            Prop::Eq(a, b) | Prop::Le(a, b) | Prop::Lt(a, b) => {
                out.push(a.clone());
                out.push(b.clone());
            }
            Prop::Holds(t) => out.push(t.clone()),
            Prop::Definition(atom, body) => {
                out.push(atom.clone());
                body.collect_terms(out);
            }
            Prop::Not(p) | Prop::Forall(_, p) => p.collect_terms(out),
            Prop::And(ps) | Prop::Or(ps) => ps.iter().for_each(|p| p.collect_terms(out)),
            Prop::Implies(a, b) | Prop::Iff(a, b) => {
                a.collect_terms(out);
                b.collect_terms(out);
            }
        }
    }
}

pub fn substitute_term(term: &TermRef, from: Var, to: &TermRef) -> TermRef {
    match &**term {
        Term::Var(v) if *v == from => to.clone(),
        Term::App(func, args) => {
            let mapped: Vec<TermRef> = args.iter().map(|arg| substitute_term(arg, from, to)).collect();
            if mapped.iter().zip(args).all(|(a, b)| Rc::ptr_eq(a, b)) { term.clone() } else { app(func.clone(), mapped) }
        }
        _ => term.clone(),
    }
}

pub fn subterms(term: &TermRef, out: &mut Vec<TermRef>) {
    out.push(term.clone());
    if let Term::App(_, args) = &**term {
        args.iter().for_each(|arg| subterms(arg, out));
    }
}

pub fn variables(term: &TermRef, out: &mut Vec<TermRef>) {
    match &**term {
        Term::Var(_) => out.push(term.clone()),
        Term::App(_, args) => args.iter().for_each(|a| variables(a, out)),
        _ => {}
    }
}

pub fn mentions(term: &TermRef, v: Var) -> bool {
    match &**term {
        Term::Var(w) => *w == v,
        Term::App(_, args) => args.iter().any(|arg| mentions(arg, v)),
        _ => false,
    }
}

impl fmt::Display for Term {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Term::Int(n) => write!(f, "{n}"),
            Term::True => write!(f, "true"),
            Term::False => write!(f, "false"),
            Term::Var(v) => write!(f, "?{}", v.0),
            Term::App(func, args) => match (func, args.as_slice()) {
                (Func::Add, [a, b]) => write!(f, "({a} + {b})"),
                (Func::Sub, [a, b]) => write!(f, "({a} - {b})"),
                (Func::Mul, [a, b]) => write!(f, "({a} * {b})"),
                (Func::Div, [a, b]) => write!(f, "({a} / {b})"),
                (Func::Rem, [a, b]) => write!(f, "({a} % {b})"),
                (Func::Neg, [a]) => write!(f, "-{a}"),
                (Func::Select, [a, i]) => write!(f, "{a}[{i}]"),
                (Func::Store, [a, i, v]) => write!(f, "{a}[{i} := {v}]"),
                (Func::Named(name), []) => write!(f, "{name}"),
                (Func::Named(name), args) => {
                    write!(f, "{name}(")?;
                    for (k, arg) in args.iter().enumerate() {
                        if k > 0 {
                            write!(f, ", ")?;
                        }
                        write!(f, "{arg}")?;
                    }
                    write!(f, ")")
                }
                (func, args) => write!(f, "{func:?}{args:?}"),
            },
        }
    }
}

impl fmt::Display for Prop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Prop::True => write!(f, "true"),
            Prop::False => write!(f, "false"),
            Prop::Eq(a, b) => write!(f, "{a} == {b}"),
            Prop::Le(a, b) => write!(f, "{a} <= {b}"),
            Prop::Lt(a, b) => write!(f, "{a} < {b}"),
            Prop::Holds(t) => write!(f, "{t}"),
            Prop::Not(p) => write!(f, "!({p})"),
            Prop::And(ps) => join(f, ps, " && "),
            Prop::Or(ps) => join(f, ps, " || "),
            Prop::Implies(a, b) => write!(f, "({a}) => ({b})"),
            Prop::Iff(a, b) => write!(f, "({a}) <=> ({b})"),
            Prop::Definition(atom, body) => write!(f, "{atom} := ({body})"),
            Prop::Forall(v, body) => write!(f, "forall ?{}. ({body})", v.0),
        }
    }
}

fn join(f: &mut fmt::Formatter<'_>, props: &[Prop], separator: &str) -> fmt::Result {
    write!(f, "(")?;
    for (k, prop) in props.iter().enumerate() {
        if k > 0 {
            write!(f, "{separator}")?;
        }
        write!(f, "{prop}")?;
    }
    write!(f, ")")
}

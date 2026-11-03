use std::fmt::Write;

use crate::check::state::{State, Symbols};
use crate::diagnostics::Diagnostic;
use crate::logic::term::{Func, Prop, Term, TermRef};
use crate::logic::{Outcome, prove_counted, prove_within};
use crate::model::decls::Program;
use crate::source::Span;

pub fn query(state: &State, goal: &Prop) -> bool {
    matches!(prove_within(&state.hyps, goal, QUERY_BUDGET).0, Outcome::Proved)
}

const QUERY_BUDGET: usize = 400;

pub fn entailed_counted(state: &State, goal: &Prop) -> (Result<(), Outcome>, usize) {
    let (outcome, checks) = prove_counted(&state.hyps, goal);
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

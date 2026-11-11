use crate::check::Ctx;
use crate::check::frame::Written;
use crate::check::state::{Content, Link, PlaneId};
use crate::logic::term::{Func, Term, TermRef};
use crate::source::{FileId, Span};
use crate::syntax::ast::{BinaryOp, Expr, ExprKind, Ident, Path, PathSegment, UnaryOp};
use num_bigint::BigInt;

#[derive(Clone, PartialEq, Eq)]
pub enum Root {
    Receiver,
    Pointee(String),
    Value(String),
}

#[derive(Clone, PartialEq, Eq)]
pub enum Step {
    Field(String),
    Deref,
}

#[derive(Clone, PartialEq, Eq)]
pub enum Index {
    Literal(BigInt),
    Held(Box<Reach>),
    Combined(BinaryOp, Box<Index>, Box<Index>),
}

#[derive(Clone, PartialEq, Eq)]
pub enum Extent {
    Whole,
    Reseat,
    Element(Index),
    Range(Index, Option<Index>),
}

#[derive(Clone, PartialEq, Eq)]
pub struct Reach {
    pub root: Root,
    pub steps: Vec<Step>,
    pub extent: Extent,
}

impl Root {
    pub fn own(&self) -> Expr {
        match self {
            Root::Receiver => synthetic(ExprKind::SelfValue),
            Root::Pointee(name) => deref(named(name)),
            Root::Value(name) => named(name),
        }
    }
}

impl Index {
    fn value(&self, root: &dyn Fn(&Root) -> Option<Expr>) -> Option<Expr> {
        match self {
            Index::Literal(value) => Some(synthetic(ExprKind::Integer(value.clone()))),
            Index::Held(holder) => holder.place(root),
            Index::Combined(op, left, right) => Some(synthetic(ExprKind::Binary(*op, Box::new(left.value(root)?), Box::new(right.value(root)?)))),
        }
    }
}

impl Reach {
    pub fn covers(&self, other: &Reach) -> bool {
        self == other || (self.root == other.root && self.extent == Extent::Whole && other.steps.starts_with(&self.steps))
    }

    pub fn widened(&self) -> Option<Reach> {
        let over = |steps: &[Step], extent: Extent| Reach { root: self.root.clone(), steps: steps.to_vec(), extent };
        match (&self.extent, self.steps.split_last()) {
            (Extent::Whole, None) => None,
            (Extent::Whole, Some((_, shorter))) => Some(over(shorter, Extent::Whole)),
            _ => Some(over(&self.steps, Extent::Whole)),
        }
    }

    pub fn place(&self, root: &dyn Fn(&Root) -> Option<Expr>) -> Option<Expr> {
        let reached = self.steps.iter().fold(root(&self.root)?, |base, step| match step {
            Step::Field(name) => synthetic(ExprKind::Field(Box::new(base), ident(name))),
            Step::Deref => deref(base),
        });
        let reached = Box::new(reached);
        Some(match &self.extent {
            Extent::Whole => *reached,
            Extent::Reseat => synthetic(ExprKind::Plane(reached)),
            Extent::Element(index) => synthetic(ExprKind::Index(reached, Box::new(index.value(root)?))),
            Extent::Range(low, None) => synthetic(ExprKind::Slice { base: reached, low: Box::new(low.value(root)?), high: None }),
            Extent::Range(low, Some(high)) => synthetic(ExprKind::Slice { base: reached, low: Box::new(low.value(root)?), high: Some(Box::new(high.value(root)?)) }),
        })
    }
}

impl std::fmt::Display for Root {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Root::Receiver => write!(f, "self"),
            Root::Pointee(name) => write!(f, "*{name}"),
            Root::Value(name) => write!(f, "{name}"),
        }
    }
}

impl std::fmt::Display for Index {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Index::Literal(value) => write!(f, "{value}"),
            Index::Held(holder) => write!(f, "old({holder})"),
            Index::Combined(BinaryOp::Add, left, right) => write!(f, "{left} + {right}"),
            Index::Combined(BinaryOp::Sub, left, right) => write!(f, "{left} - ({right})"),
            Index::Combined(_, left, right) => write!(f, "({left}) * ({right})"),
        }
    }
}

impl std::fmt::Display for Reach {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let reached = self.steps.iter().fold(self.root.to_string(), |base, step| match step {
            Step::Field(name) if base.starts_with('*') => format!("({base}).{name}"),
            Step::Field(name) => format!("{base}.{name}"),
            Step::Deref => format!("*{base}"),
        });
        match &self.extent {
            Extent::Whole => write!(f, "{reached}"),
            Extent::Reseat => write!(f, "plane({reached})"),
            Extent::Element(index) => write!(f, "({reached})[{index}]"),
            Extent::Range(low, None) => write!(f, "({reached})[{low}..]"),
            Extent::Range(low, Some(high)) => write!(f, "({reached})[{low}..{high}]"),
        }
    }
}

fn nowhere() -> Span {
    Span::new(FileId(0), 0, 0)
}

fn synthetic(kind: ExprKind) -> Expr {
    Expr { span: nowhere(), kind }
}

fn ident(name: &str) -> Ident {
    Ident { name: name.to_owned(), span: nowhere() }
}

fn named(name: &str) -> Expr {
    synthetic(ExprKind::Path(Path { segments: vec![PathSegment { name: ident(name), generics: Vec::new() }], span: nowhere() }))
}

fn deref(inner: Expr) -> Expr {
    synthetic(ExprKind::Unary(UnaryOp::Deref, Box::new(inner)))
}

impl Ctx<'_> {
    pub fn note(&mut self, writes: &[Written]) {
        let reaches: Vec<Reach> = writes.iter().filter_map(|write| self.reach(write)).collect();
        for reach in reaches {
            if !self.reached.iter().any(|known| known.covers(&reach)) {
                self.reached.retain(|known| !reach.covers(known));
                self.reached.push(reach);
            }
        }
    }

    pub fn landed(&mut self, reach: &Reach, root: &dyn Fn(&Root) -> Option<Expr>) -> Option<Written> {
        std::iter::successors(Some(reach.clone()), Reach::widened).find_map(|reach| self.declared_writes(&[reach.place(root)?]).ok()?.into_iter().next())
    }

    fn reach(&self, write: &Written) -> Option<Reach> {
        let (mut plane, mut extent) = match write {
            Written::Plane(plane) => (*plane, Extent::Whole),
            Written::Reseat(plane) => (*plane, Extent::Reseat),
            Written::Element(array, index) => (*array, self.index(index).map_or(Extent::Whole, Extent::Element)),
            Written::Range(array, low, high) => (*array, self.index(low).map_or(Extent::Whole, |low| Extent::Range(low, high.as_ref().and_then(|high| self.index(high))))),
        };
        self.state.planes.get(&plane)?;
        while let Some((array, index)) = self.enclosing_element(plane) {
            (plane, extent) = (array, self.index(&index).map_or(Extent::Whole, Extent::Element));
        }
        self.route(plane, extent)
    }

    pub fn written(&self) -> Vec<Reach> {
        let borrowed = |root: &Root| self.reach_roots.iter().any(|(plane, named)| named == root && self.frame_roots.contains(plane));
        self.reached.iter().filter(|reach| borrowed(&reach.root)).cloned().collect()
    }

    fn enclosing_element(&self, plane: PlaneId) -> Option<(PlaneId, TermRef)> {
        std::iter::successors(Some(plane), |current| self.state.planes.get(current)?.parent.as_ref().map(|(parent, _)| *parent)).find_map(|current| match self.state.planes.get(&current)?.parent.clone()? {
            (array, Link::Element(index)) => Some((array, index)),
            _ => None,
        })
    }

    fn route(&self, plane: PlaneId, extent: Extent) -> Option<Reach> {
        let (mut steps, mut current) = (Vec::new(), plane);
        loop {
            if let Some((_, root)) = self.reach_roots.iter().find(|(root, _)| *root == current) {
                steps.reverse();
                return Some(Reach { root: root.clone(), steps, extent });
            }
            let (parent, link) = self.state.planes.get(&current)?.parent.clone()?;
            match link {
                Link::Field(name) => steps.push(Step::Field(name)),
                Link::Deref => steps.push(Step::Deref),
                Link::Element(_) => return None,
            }
            current = parent;
        }
    }

    fn index(&self, term: &TermRef) -> Option<Index> {
        let combined = |op: BinaryOp, left: &TermRef, right: &TermRef| Some(Index::Combined(op, Box::new(self.index(left)?), Box::new(self.index(right)?)));
        self.holder(term).map(|holder| Index::Held(Box::new(holder))).or_else(|| match &**term {
            Term::Int(value) => Some(Index::Literal(value.clone())),
            Term::App(Func::Add, sides) => combined(BinaryOp::Add, &sides[0], &sides[1]),
            Term::App(Func::Sub, sides) => combined(BinaryOp::Sub, &sides[0], &sides[1]),
            Term::App(Func::Mul, sides) => combined(BinaryOp::Mul, &sides[0], &sides[1]),
            _ => None,
        })
    }

    fn holder(&self, term: &TermRef) -> Option<Reach> {
        let holds = |plane: &PlaneId| matches!(&self.state.plane(*plane).content, Content::Scalar(held) if held == term);
        let mut holders: Vec<PlaneId> = self.state.planes.keys().filter(|plane| holds(plane)).copied().collect();
        holders.sort();
        holders.into_iter().find_map(|plane| self.route(plane, Extent::Whole).filter(|reach| self.unwritten(plane, term, reach)))
    }

    fn unwritten(&self, plane: PlaneId, term: &TermRef, reach: &Reach) -> bool {
        match self.entry.as_ref().and_then(|entry| entry.planes.get(&plane)) {
            Some(before) => matches!(&before.content, Content::Scalar(held) if held == term),
            None => !self.reached.iter().any(|written| written.covers(reach)),
        }
    }
}

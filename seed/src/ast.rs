use std::rc::Rc;

use crate::fault::Span;

#[derive(Debug)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unary {
    Neg,
    Not,
    Deref,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Binary {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    BitAnd,
    BitOr,
    BitXor,
    Shl,
    Shr,
    Concat,
    And,
    Or,
    Implies,
    Iff,
}

#[derive(Debug)]
pub enum ExprKind {
    Int(i128),
    Str(Rc<Vec<u8>>),
    Format(Vec<Piece>),
    Bool(bool),
    Unit,
    Name(String),
    Path(Box<Expr>, String),
    Field(Box<Expr>, String),
    Call(Box<Expr>, Vec<Arg>),
    Index(Box<Expr>, Box<Expr>),
    Slice(Box<Expr>, Box<Expr>),
    Unary(Unary, Box<Expr>),
    Ref(bool, Box<Expr>),
    Binary(Binary, Box<Expr>, Box<Expr>),
    As(Box<Expr>, Box<Expr>),
    Literal(Box<Expr>, Vec<(String, Expr)>),
    List(Vec<Expr>),
    Repeat(Box<Expr>, Box<Expr>),
    If(Box<Expr>, Block, Option<Box<Expr>>),
    Block(Block),
    Struct(Rc<Body>),
    MakeType(Vec<Arg>, Rc<Body>),
    Fn(Rc<FnDecl>),
    Forall,
    Try(Box<Expr>),
}

#[derive(Debug)]
pub enum Piece {
    Text(Rc<Vec<u8>>),
    Hole(Expr),
}

#[derive(Debug)]
pub struct Arg {
    pub name: Option<String>,
    pub value: Expr,
}

#[derive(Debug, Default)]
pub struct Body {
    pub fields: Vec<(String, Expr)>,
    pub items: Vec<Rc<Item>>,
}

#[derive(Debug)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub tail: Option<Box<Expr>>,
}

#[derive(Debug)]
pub struct Stmt {
    pub kind: StmtKind,
    pub span: Span,
}

#[derive(Debug)]
pub enum StmtKind {
    Let(String, Option<Expr>, Expr),
    Assign(Expr, Expr),
    Expr(Expr),
    While(Expr, Block),
    For(String, Expr, Expr, Block),
    Each(String, Expr, Block),
    Break,
    Continue,
    Return(Option<Expr>),
}

#[derive(Debug)]
pub enum Item {
    Use { path: Vec<String>, glob: bool, span: Span },
    Const { name: String, value: Expr, annotation: Option<Expr> },
    Fn(Rc<FnDecl>),
}

#[derive(Debug)]
pub struct FnDecl {
    pub name: String,
    pub ideal: bool,
    pub generic: bool,
    pub params: Vec<(String, Expr)>,
    pub bounds: Vec<(String, Expr)>,
    pub defaults: Vec<Expr>,
    pub result: Option<Expr>,
    pub body: FnBody,
    pub span: Span,
}

#[derive(Debug)]
pub enum FnBody {
    Block(Block),
    Op(Expr),
}

impl Item {
    pub fn name(&self) -> Option<&str> {
        match self {
            Item::Use { path, glob: false, .. } => path.last().map(String::as_str),
            Item::Use { glob: true, .. } => None,
            Item::Const { name, .. } => Some(name),
            Item::Fn(decl) => Some(&decl.name),
        }
    }
}

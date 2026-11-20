use num_bigint::BigInt;
use num_rational::BigRational;

use crate::source::Span;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Ident {
    pub name: String,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct Path {
    pub segments: Vec<PathSegment>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct PathSegment {
    pub name: Ident,
    pub generics: Vec<GenericArg>,
}

#[derive(Debug, Clone)]
pub struct GenericArg {
    pub name: Option<Ident>,
    pub value: GenericValue,
}

#[derive(Debug, Clone)]
pub enum GenericValue {
    Type(TypeExpr),
    Ideal(Expr),
    Expr(Expr),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visibility {
    Public,
    Private,
}

#[derive(Debug)]
pub struct Module {
    pub items: Vec<Item>,
}

#[derive(Debug)]
pub struct Item {
    pub visibility: Visibility,
    pub span: Span,
    pub kind: ItemKind,
}

#[derive(Debug)]
pub enum ItemKind {
    Use(Path),
    Type(TypeDecl),
    Tag(Ident),
    Trait(TraitDecl),
    Impl(ImplDecl),
    Fn(FnDecl),
    Const(ConstDecl),
    Prop(PropDecl),
}

#[derive(Debug, Clone, Default)]
pub struct Generics {
    pub params: Vec<GenericParam>,
}

#[derive(Debug, Clone)]
pub struct GenericParam {
    pub name: Ident,
    pub kind: GenericKind,
    pub default: Option<TypeExpr>,
}

#[derive(Debug, Clone)]
pub enum GenericKind {
    Type { bounds: Vec<Path> },
    IdealValue(TypeExpr),
    IdealType,
}

#[derive(Debug, Clone)]
pub struct TypeDecl {
    pub opaque: bool,
    pub name: Ident,
    pub generics: Generics,
    pub body: TypeExpr,
    pub constraints: Vec<FactDecl>,
}

#[derive(Debug, Clone)]
pub struct FactDecl {
    pub name: Option<Ident>,
    pub proposition: Expr,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct TypeExpr {
    pub span: Span,
    pub kind: TypeKind,
}

#[derive(Debug, Clone)]
pub enum TypeKind {
    Path(Path),
    SelfType,
    Unit,
    Never,
    Struct { fields: Vec<Field>, inner_types: Vec<TypeDecl> },
    Pattern { variants: Vec<Variant> },
    Union(Vec<TypeExpr>),
    Shape(Box<TypeExpr>),
    Ref { kind: RefKind, inner: Box<TypeExpr> },
    Pointer(Box<TypeExpr>),
    Array { element: Box<TypeExpr>, length: Box<Expr> },
    Ideal(Box<TypeExpr>),
    Fn { params: Vec<TypeExpr>, ret: Option<Box<TypeExpr>> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RefKind {
    Perfect,
    Mutable,
    Const,
}

#[derive(Debug, Clone)]
pub struct Field {
    pub name: Ident,
    pub ty: TypeExpr,
    pub constraints: Vec<FactDecl>,
}

#[derive(Debug, Clone)]
pub struct Variant {
    pub name: Ident,
    pub payload: Option<TypeExpr>,
}

#[derive(Debug, Clone)]
pub struct TraitDecl {
    pub ideal: bool,
    pub name: Ident,
    pub generics: Generics,
    pub constraints: Vec<FactDecl>,
    pub members: Vec<Member>,
}

#[derive(Debug, Clone)]
pub struct ImplDecl {
    pub ideal: bool,
    pub generics: Generics,
    pub trait_path: Option<Path>,
    pub target: Option<TypeExpr>,
    pub members: Vec<Member>,
}

#[derive(Debug, Clone)]
pub struct Member {
    pub visibility: Visibility,
    pub span: Span,
    pub kind: MemberKind,
}

#[derive(Debug, Clone)]
pub enum MemberKind {
    Fn(FnDecl),
    Const(ConstDecl),
    Type(TypeDecl),
    Fact(FactDecl),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Receiver {
    None,
    Value,
    Perfect,
    Mutable,
    Const,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FnKind {
    Actual,
    Ideal,
}

#[derive(Debug, Clone)]
pub struct Modified {
    pub place: Expr,
    pub when: Option<Expr>,
}

#[derive(Debug, Clone)]
pub struct FnDecl {
    pub kind: FnKind,
    pub name: Ident,
    pub generics: Generics,
    pub receiver: Receiver,
    pub params: Vec<Param>,
    pub ret: Option<TypeExpr>,
    pub requires: Vec<Expr>,
    pub ensures: Vec<Expr>,
    pub modifies: Vec<Modified>,
    pub body: FnBody,
}

#[derive(Debug, Clone)]
pub enum FnBody {
    Block(Block),
    Lemma(Block),
    Extern(Proof),
    Op(Registration),
    Abstract,
}

#[derive(Debug, Clone)]
pub struct Registration {
    pub emitter: Path,
    pub operands: Option<Expr>,
    pub result: Option<Expr>,
    pub clobbers: Option<Expr>,
    pub atomic: bool,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct Param {
    pub name: Ident,
    pub ty: TypeExpr,
}

#[derive(Debug, Clone)]
pub struct PropDecl {
    pub name: Ident,
    pub params: Vec<Ident>,
    pub body: Expr,
}

#[derive(Debug, Clone)]
pub struct ConstDecl {
    pub name: Ident,
    pub ty: TypeExpr,
    pub value: Expr,
}

#[derive(Debug, Clone)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub tail: Option<Box<Expr>>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct Stmt {
    pub span: Span,
    pub kind: StmtKind,
}

#[derive(Debug, Clone)]
pub enum StmtKind {
    Let { ideal: bool, pattern: Pattern, ty: Option<TypeExpr>, init: Expr },
    Fact(FactStmt),
    Prop { name: Ident, proposition: Expr },
    While { condition: Expr, body: Block },
    Return(Option<Expr>),
    Break,
    Continue,
    Assign { target: Expr, value: Expr },
    Expr { expr: Expr, terminated: bool },
}

#[derive(Debug, Clone)]
pub struct FactStmt {
    pub name: Option<Ident>,
    pub proposition: Expr,
    pub proof: Option<Proof>,
}

#[derive(Debug, Clone)]
pub struct Proof {
    pub steps: Vec<Expr>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum Pattern {
    Binding(Ident),
    Destructure(Vec<Ident>),
}

#[derive(Debug, Clone)]
pub struct Expr {
    pub span: Span,
    pub kind: ExprKind,
}

#[derive(Debug, Clone)]
pub enum ExprKind {
    Integer(BigInt),
    Rational(BigRational),
    Bool(bool),
    Char(char),
    Str(String),
    Interpolated(Vec<Part>),
    List(Vec<Expr>),
    Unit,
    SelfValue,
    Path(Path),
    Field(Box<Expr>, Ident),
    Index(Box<Expr>, Box<Expr>),
    Slice { base: Box<Expr>, low: Box<Expr>, high: Option<Box<Expr>> },
    Call { callee: Box<Expr>, args: Vec<Expr> },
    MethodCall { receiver: Box<Expr>, method: Ident, generics: Vec<GenericArg>, args: Vec<Expr> },
    Unary(UnaryOp, Box<Expr>),
    Binary(BinaryOp, Box<Expr>, Box<Expr>),
    Cast(Box<Expr>, TypeExpr),
    Is(Box<Expr>, Path),
    TypeOf(Box<Expr>),
    Old(Box<Expr>),
    Plane(Box<Expr>),
    Type(TypeExpr),
    Associated(TypeExpr, Vec<PathSegment>),
    Forall { binder: Ident, ty: TypeExpr, condition: Option<Box<Expr>>, body: Box<Expr> },
    StructLit { ty: TypeExpr, fields: Vec<(Ident, Expr)> },
    Block(Block),
    If { condition: Box<Expr>, then: Block, otherwise: Option<Box<Expr>> },
    Update { facts: Vec<Expr>, with: Vec<Expr>, body: Block },
    Match { scrutinee: Box<Expr>, arms: Vec<MatchArm> },
}

#[derive(Debug, Clone)]
pub enum Part {
    Text(String),
    Code(Expr),
}

#[derive(Debug, Clone)]
pub struct MatchArm {
    pub variant: Option<Ident>,
    pub binding: Option<Ident>,
    pub body: Expr,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Deref,
    Not,
    Negate,
    Ref(RefKind),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    BitAnd,
    BitOr,
    BitXor,
    Shl,
    Shr,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
    Iff,
    Implies,
    Concat,
}

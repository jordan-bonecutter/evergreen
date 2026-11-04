use std::collections::HashMap;

use crate::model::types::*;
use crate::program::loader::ModuleId;
use crate::source::Span;
use crate::syntax::ast;

pub struct TypeDecl {
    pub name: String,
    pub module: ModuleId,
    pub generics: Vec<GenericParam>,
    pub body: TypeBody,
    pub facts: Vec<Fact>,
    pub tags: Vec<TagId>,
    pub opaque: bool,
    pub public: bool,
    pub span: Span,
}

pub enum TypeBody {
    Alias(Type),
    Struct(Struct),
    Pattern(Vec<Variant>),
    Machine(MachineType),
    Unresolved(ast::TypeExpr),
}

pub struct Struct {
    pub fields: Vec<Field>,
    pub inner_types: Vec<(String, Type)>,
}

pub struct Field {
    pub name: String,
    pub ty: Type,
    pub facts: Vec<Fact>,
}

pub struct Variant {
    pub name: String,
    pub payload: Option<Type>,
}

#[derive(Clone)]
pub struct Fact {
    pub name: Option<String>,
    pub proposition: ast::Expr,
    pub span: Span,
}

#[derive(Clone)]
pub struct GenericParam {
    pub id: ParamId,
    pub name: String,
    pub kind: GenericKind,
    pub default: Option<Type>,
}

#[derive(Clone)]
pub enum GenericKind {
    Type { bounds: Vec<Bound> },
    IdealValue(Type),
    IdealType,
}

#[derive(Clone)]
pub enum Bound {
    Trait(TraitId, Vec<GenericArg>),
    Tag(TagId),
}

pub struct FnDecl {
    pub name: String,
    pub module: ModuleId,
    pub owner: Option<Owner>,
    pub generics: Vec<GenericParam>,
    pub receiver: ast::Receiver,
    pub params: Vec<Param>,
    pub ret: Type,
    pub requires: Vec<ast::Expr>,
    pub ensures: Vec<ast::Expr>,
    pub modifies: Vec<ast::Expr>,
    pub body: ast::FnBody,
    pub public: bool,
    pub span: Span,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    Impl(ImplId),
    Trait(TraitId),
}

pub struct Param {
    pub name: String,
    pub ty: Type,
    pub span: Span,
}

pub struct TraitDecl {
    pub name: String,
    pub module: ModuleId,
    pub generics: Vec<GenericParam>,
    pub methods: Vec<FnId>,
    pub tags: Vec<TagId>,
    pub facts: Vec<Fact>,
    pub span: Span,
}

pub struct ImplDecl {
    pub module: ModuleId,
    pub generics: Vec<GenericParam>,
    pub trait_ref: Option<(TraitId, Vec<GenericArg>)>,
    pub target: Type,
    pub methods: Vec<FnId>,
    pub consts: Vec<ConstId>,
    pub facts: Vec<Fact>,
    pub span: Span,
}

pub struct ConstDecl {
    pub name: String,
    pub module: ModuleId,
    pub owner: Option<ImplId>,
    pub ty: Type,
    pub value: ast::Expr,
    pub span: Span,
}

pub struct PropDecl {
    pub name: String,
    pub module: ModuleId,
    pub params: Vec<String>,
    pub body: ast::Expr,
    pub span: Span,
}

pub struct TagDecl {
    pub name: String,
    pub module: ModuleId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemRef {
    Type(TypeId),
    Fn(FnId),
    Trait(TraitId),
    Tag(TagId),
    Const(ConstId),
    Prop(PropId),
    Module(ModuleId),
    Builtin(Builtin),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Builtin {
    Null,
    Integer,
    Never,
    Shape,
    Unique,
    Shared,
    MakeType,
    Drop,
    Panic,
    Forget,
    SwapTypes,
    ShareCount,
    SizeOf,
    ReprModule,
    BuiltinModule,
    DropTrait,
    NonCopiable,
    Copiable,
    NoDrop,
}

#[derive(Default)]
pub struct Namespace {
    pub items: HashMap<String, ItemRef>,
    pub imports: HashMap<String, ItemRef>,
}

#[derive(Default)]
pub struct Program {
    pub types: Vec<TypeDecl>,
    pub fns: Vec<FnDecl>,
    pub traits: Vec<TraitDecl>,
    pub impls: Vec<ImplDecl>,
    pub consts: Vec<ConstDecl>,
    pub props: Vec<PropDecl>,
    pub tags: Vec<TagDecl>,
    pub namespaces: Vec<Namespace>,
    pub module_paths: Vec<Vec<String>>,
    pub roots: HashMap<String, ModuleId>,
    pub prelude: HashMap<String, ItemRef>,
    pub next_param: u32,
    pub swapped_dead: std::cell::RefCell<std::collections::HashSet<Span>>,
}

impl Program {
    pub fn type_decl(&self, id: TypeId) -> &TypeDecl {
        &self.types[id.0 as usize]
    }

    pub fn fn_decl(&self, id: FnId) -> &FnDecl {
        &self.fns[id.0 as usize]
    }

    pub fn trait_decl(&self, id: TraitId) -> &TraitDecl {
        &self.traits[id.0 as usize]
    }

    pub fn impl_decl(&self, id: ImplId) -> &ImplDecl {
        &self.impls[id.0 as usize]
    }

    pub fn const_decl(&self, id: ConstId) -> &ConstDecl {
        &self.consts[id.0 as usize]
    }

    pub fn prop_decl(&self, id: PropId) -> &PropDecl {
        &self.props[id.0 as usize]
    }

    pub fn tag_decl(&self, id: TagId) -> &TagDecl {
        &self.tags[id.0 as usize]
    }

    pub fn module_path(&self, id: ModuleId) -> String {
        self.module_paths[id.0 as usize].join("::")
    }

    pub fn fresh_param(&mut self) -> ParamId {
        self.next_param += 1;
        ParamId(self.next_param)
    }

    pub fn machine(&self, ty: &Type) -> Option<&MachineType> {
        match ty {
            Type::Machine(id) => match &self.type_decl(*id).body {
                TypeBody::Machine(machine) => Some(machine),
                _ => None,
            },
            _ => None,
        }
    }

    pub fn impls_of(&self, id: TypeId) -> impl Iterator<Item = (ImplId, &ImplDecl)> {
        self.impls.iter().enumerate().filter(move |(_, imp)| matches!(&imp.target, Type::Named(target, _) | Type::Machine(target) if *target == id)).map(|(k, imp)| (ImplId(k as u32), imp))
    }

    pub fn type_name(&self, ty: &Type) -> String {
        match ty {
            Type::Machine(id) => self.type_decl(*id).name.clone(),
            Type::Named(id, args) if args.is_empty() => self.type_decl(*id).name.clone(),
            Type::Named(id, args) => {
                let args: Vec<String> = args
                    .iter()
                    .map(|arg| match arg {
                        GenericArg::Type(t) => self.type_name(t),
                        GenericArg::Ideal(place) => format!("ideal {place}"),
                    })
                    .collect();
                format!("{}<{}>", self.type_decl(*id).name, args.join(", "))
            }
            Type::Integer => "integer".to_owned(),
            Type::Null => "Null".to_owned(),
            Type::Unit => "()".to_owned(),
            Type::Never => "never".to_owned(),
            Type::Union(members) => members.iter().map(|m| self.type_name(m)).collect::<Vec<_>>().join(" | "),
            Type::Shape(inner) => format!("shape({})", self.type_name(inner)),
            Type::Ref(kind, inner) => {
                if let Type::ArrayHead { element, length } = &**inner {
                    let constructor = if matches!(kind, ast::RefKind::Mutable) { "array mut" } else { "array" };
                    return format!("{constructor}(type: {}, n: ideal {length})", self.type_name(element));
                }
                let prefix = match kind {
                    ast::RefKind::Perfect => "&",
                    ast::RefKind::Mutable => "&mut ",
                    ast::RefKind::Const => "&const ",
                };
                format!("{prefix}{}", self.type_name(inner))
            }
            Type::Unique(inner, place) => format!("unique({}, allocator: ideal {place})", self.pointee_name(inner)),
            Type::Shared(inner, place) => format!("shared({}, allocator: ideal {place})", self.pointee_name(inner)),
            Type::ArrayHead { element, length } => format!("array(type: {}, n: ideal {length})", self.type_name(element)),
            Type::Param(id) => self.param_name(*id),
            Type::SelfType => "Self".to_owned(),
            Type::Fn { params, ret } => format!("fn({}) -> {}", params.iter().map(|p| self.type_name(p)).collect::<Vec<_>>().join(", "), self.type_name(ret)),
        }
    }

    fn pointee_name(&self, inner: &Type) -> String {
        match inner {
            Type::ArrayHead { element, length } => format!("type: {}, n: ideal {length}", self.type_name(element)),
            other => format!("type: {}", self.type_name(other)),
        }
    }

    fn param_name(&self, id: ParamId) -> String {
        let all = self
            .types
            .iter()
            .flat_map(|t| t.generics.iter())
            .chain(self.fns.iter().flat_map(|f| f.generics.iter()))
            .chain(self.impls.iter().flat_map(|i| i.generics.iter()))
            .chain(self.traits.iter().flat_map(|t| t.generics.iter()));
        all.filter(|p| p.id == id).map(|p| p.name.clone()).next().unwrap_or_else(|| format!("?{}", id.0))
    }
}

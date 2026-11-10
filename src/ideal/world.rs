use std::collections::{BTreeMap, BTreeSet};

use crate::diagnostics::{Diagnostic, Result};
use crate::syntax::ast::*;

pub const BUILTIN: [&str; 6] = ["Integer", "Rational", "Char", "Byte", "Boolean", "list"];

#[derive(Default, Debug)]
pub struct World {
    pub types: BTreeMap<String, TypeDecl>,
    pub made: BTreeMap<String, Made>,
    pub functions: BTreeMap<String, FnDecl>,
    pub constants: BTreeMap<String, ConstDecl>,
    pub traits: BTreeMap<String, TraitDecl>,
    pub impls: Vec<ImplDecl>,
    pub variants: BTreeMap<String, (String, Variant)>,
    pub associated: BTreeMap<(String, String), ConstDecl>,
}

#[derive(Debug)]
pub struct Made {
    pub size: Expr,
    pub alignment: Expr,
    pub constraints: Vec<FactDecl>,
}

pub struct TypeRef<'a> {
    pub name: &'a str,
    pub arguments: Vec<&'a TypeExpr>,
}

pub fn type_ref(ty: &TypeExpr) -> Option<TypeRef<'_>> {
    match &ty.kind {
        TypeKind::SelfType => Some(TypeRef { name: "Self", arguments: Vec::new() }),
        TypeKind::Path(path) => path_ref(path),
        _ => None,
    }
}

pub fn path_ref(path: &Path) -> Option<TypeRef<'_>> {
    let [segment] = path.segments.as_slice() else { return None };
    let arguments = segment
        .generics
        .iter()
        .filter_map(|argument| match &argument.value {
            GenericValue::Type(ty) => Some(ty),
            _ => None,
        })
        .collect();
    Some(TypeRef { name: &segment.name.name, arguments })
}

pub fn made_arguments(body: &TypeExpr) -> Option<Result<Made>> {
    let TypeKind::Path(path) = &body.kind else { return None };
    let [segment] = path.segments.as_slice() else { return None };
    if segment.name.name != "make_type" {
        return None;
    }
    let argument = |wanted: &str| {
        segment
            .generics
            .iter()
            .find(|argument| argument.name.as_ref().is_some_and(|name| name.name == wanted))
            .and_then(|argument| match &argument.value {
                GenericValue::Expr(expr) | GenericValue::Ideal(expr) => Some(expr.clone()),
                GenericValue::Type(_) => None,
            })
            .ok_or_else(|| Diagnostic::new(segment.name.span, format!("`make_type` needs an `{wanted}` value")))
    };
    let extra = segment.generics.iter().find(|argument| argument.name.as_ref().is_none_or(|name| !matches!(name.name.as_str(), "size" | "alignment")));
    Some(match extra {
        Some(_) => Err(Diagnostic::new(segment.name.span, "`make_type` takes exactly `size` and `alignment`")),
        None => argument("size").and_then(|size| Ok(Made { size, alignment: argument("alignment")?, constraints: Vec::new() })),
    })
}

fn mentions(ty: &TypeExpr, names: &BTreeSet<String>) -> bool {
    let within = |inner: &TypeExpr| mentions(inner, names);
    match &ty.kind {
        TypeKind::Path(path) => path.segments.iter().any(|segment| {
            names.contains(&segment.name.name) || segment.generics.iter().any(|argument| matches!(&argument.value, GenericValue::Type(inner) if within(inner)))
        }),
        TypeKind::Struct { fields, .. } => fields.iter().any(|field| within(&field.ty)),
        TypeKind::Pattern { variants } => variants.iter().any(|variant| variant.payload.as_ref().is_some_and(within)),
        TypeKind::Union(members) => members.iter().any(within),
        TypeKind::Shape(inner) | TypeKind::Ref { inner, .. } | TypeKind::Pointer(inner) | TypeKind::Ideal(inner) => within(inner),
        TypeKind::Array { element, .. } => within(element),
        TypeKind::Fn { params, ret } => params.iter().any(within) || ret.as_deref().is_some_and(within),
        TypeKind::SelfType | TypeKind::Unit | TypeKind::Never => false,
    }
}

pub fn ideal_type_names<'a>(decls: impl Iterator<Item = &'a TypeDecl> + Clone) -> BTreeSet<String> {
    let mut names: BTreeSet<String> = BUILTIN.iter().map(|name| (*name).to_owned()).collect();
    loop {
        let found = decls.clone().filter(|decl| !names.contains(&decl.name.name) && mentions(&decl.body, &names)).map(|decl| decl.name.name.clone()).collect::<Vec<_>>();
        if found.is_empty() {
            return names;
        }
        names.extend(found);
    }
}

pub fn is_ideal_type(ty: &TypeExpr, names: &BTreeSet<String>) -> bool {
    mentions(ty, names)
}

impl World {
    pub fn add_type(&mut self, decl: TypeDecl) -> Result<()> {
        if let Some(earlier) = self.types.get(&decl.name.name) {
            return Err(duplicate(&decl.name, &earlier.name));
        }
        if let TypeKind::Pattern { variants } = &decl.body.kind {
            variants.iter().try_for_each(|variant| match self.variants.get(&variant.name.name) {
                Some((_, earlier)) => Err(duplicate(&variant.name, &earlier.name)),
                None => {
                    self.variants.insert(variant.name.name.clone(), (decl.name.name.clone(), variant.clone()));
                    Ok(())
                }
            })?;
        }
        self.types.insert(decl.name.name.clone(), decl);
        Ok(())
    }

    pub fn add_function(&mut self, decl: FnDecl) -> Result<()> {
        match self.functions.get(&decl.name.name) {
            Some(earlier) => Err(duplicate(&decl.name, &earlier.name)),
            None => {
                self.functions.insert(decl.name.name.clone(), decl);
                Ok(())
            }
        }
    }

    pub fn add_constant(&mut self, decl: ConstDecl) -> Result<()> {
        match self.constants.get(&decl.name.name) {
            Some(earlier) => Err(duplicate(&decl.name, &earlier.name)),
            None => {
                self.constants.insert(decl.name.name.clone(), decl);
                Ok(())
            }
        }
    }

    pub fn add_trait(&mut self, decl: TraitDecl) -> Result<()> {
        match self.traits.get(&decl.name.name) {
            Some(earlier) => Err(duplicate(&decl.name, &earlier.name)),
            None => {
                self.traits.insert(decl.name.name.clone(), decl);
                Ok(())
            }
        }
    }

    pub fn add_associated(&mut self, decl: &ImplDecl) {
        let Some(target) = decl.target.as_ref().and_then(type_ref).filter(|_| decl.trait_path.is_none()) else { return };
        let constants = decl.members.iter().filter_map(|member| match &member.kind {
            MemberKind::Const(constant) => Some(constant),
            _ => None,
        });
        self.associated.extend(constants.map(|constant| ((target.name.to_owned(), constant.name.name.clone()), constant.clone())));
    }

    pub fn contract<'a>(&'a self, decl: &'a ImplDecl) -> Option<&'a TraitDecl> {
        implemented(decl).and_then(|implemented| self.traits.get(implemented.name))
    }

    pub fn impls_for<'a>(&'a self, ty: &'a str) -> impl Iterator<Item = &'a ImplDecl> {
        self.impls.iter().filter(move |decl| decl.target.as_ref().and_then(type_ref).is_some_and(|target| target.name == ty))
    }

    pub fn associated<'a>(&'a self, ty: &'a str, name: &'a str) -> Option<(&'a ImplDecl, &'a FnDecl)> {
        self.impls_for(ty).find_map(|decl| functions(decl).find(|function| function.name.name == name).map(|function| (decl, function)))
    }

    pub fn inhabited(&self) -> impl Iterator<Item = &ImplDecl> {
        self.impls.iter().filter(|decl| decl.target.is_none())
    }

    pub fn inhabits(&self, contract: &str) -> bool {
        self.inhabited().filter_map(implemented).any(|implemented| implemented.name == contract)
    }

    pub fn literal_impl<'a>(&'a self, ty: &'a str, literal: &'a str) -> Option<&'a ImplDecl> {
        self.impls_for(ty).find(|decl| {
            implemented(decl).is_some_and(|implemented| {
                matches!(implemented.name, "FromLiteral" | "TryFromLiteral" | "TryFromLossy") && implemented.arguments.first().and_then(|argument| type_ref(argument)).is_some_and(|argument| argument.name == literal)
            })
        })
    }

    pub fn literal_kind(&self, ty: &str) -> Option<&'static str> {
        ["Boolean", "Integer", "Char", "Rational"].into_iter().find(|kind| self.literal_impl(ty, kind).is_some())
    }
}

pub fn implemented(decl: &ImplDecl) -> Option<TypeRef<'_>> {
    decl.trait_path.as_ref().and_then(path_ref)
}

pub fn functions(decl: &ImplDecl) -> impl Iterator<Item = &FnDecl> {
    functions_of(&decl.members)
}

pub fn functions_of(members: &[Member]) -> impl Iterator<Item = &FnDecl> {
    members.iter().filter_map(|member| match &member.kind {
        MemberKind::Fn(function) => Some(function),
        _ => None,
    })
}

pub fn facts(members: &[Member]) -> impl Iterator<Item = &FactDecl> {
    members.iter().filter_map(|member| match &member.kind {
        MemberKind::Fact(fact) => Some(fact),
        _ => None,
    })
}

fn duplicate(name: &Ident, earlier: &Ident) -> Diagnostic {
    Diagnostic::new(name.span, format!("`{}` is already defined in ideal code", name.name)).note_at(earlier.span, "first defined here")
}

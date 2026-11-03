use crate::diagnostics::{Diagnostic, Result};
use crate::model::decls::{GenericKind, ItemRef, Program};
use crate::model::types::*;
use crate::program::loader::ModuleId;
use crate::syntax::ast;

#[derive(Clone)]
pub struct GenericInScope {
    pub name: String,
    pub id: ParamId,
    pub kind: GenericKind,
}

pub struct Scope<'a> {
    pub program: &'a Program,
    pub module: ModuleId,
    pub generics: Vec<GenericInScope>,
    pub self_type: Option<Type>,
    pub inner_types: Vec<(String, Type)>,
    pub infer_missing: bool,
}

pub enum Resolved<'p> {
    Item(ItemRef),
    Param(ParamId),
    SelfType,
    Associated(Type, &'p [ast::PathSegment]),
}

impl<'a> Scope<'a> {
    pub fn new(program: &'a Program, module: ModuleId) -> Self {
        Scope { program, module, generics: Vec::new(), self_type: None, inner_types: Vec::new(), infer_missing: false }
    }

    pub fn with_generics(mut self, generics: impl IntoIterator<Item = GenericInScope>) -> Self {
        self.generics.extend(generics);
        self
    }

    pub fn with_self(mut self, self_type: Option<Type>) -> Self {
        self.self_type = self_type;
        self
    }

    pub fn lookup_name(&self, name: &str) -> Option<ItemRef> {
        let namespace = &self.program.namespaces[self.module.0 as usize];
        namespace
            .items
            .get(name)
            .or_else(|| namespace.imports.get(name))
            .or_else(|| self.program.prelude.get(name))
            .copied()
            .or_else(|| self.program.roots.get(name).map(|id| ItemRef::Module(*id)))
    }

    pub fn generic(&self, name: &str) -> Option<&GenericInScope> {
        self.generics.iter().rev().find(|g| g.name == name)
    }

    pub fn resolve_path<'p>(&self, path: &'p ast::Path) -> Result<Resolved<'p>> {
        let first = &path.segments[0];
        let mut current = if first.name.name == "Self" {
            if path.segments.len() == 1 {
                return Ok(Resolved::SelfType);
            }
            return Ok(Resolved::Associated(self.self_type.clone().unwrap_or(Type::SelfType), &path.segments[1..]));
        } else if let Some(generic) = self.generic(&first.name.name) {
            if path.segments.len() == 1 {
                return Ok(Resolved::Param(generic.id));
            }
            return Ok(Resolved::Associated(Type::Param(generic.id), &path.segments[1..]));
        } else if let Some(inner) = self.inner_types.iter().find(|(name, _)| *name == first.name.name) {
            if path.segments.len() == 1 {
                return Ok(Resolved::Associated(inner.1.clone(), &[]));
            }
            return Ok(Resolved::Associated(inner.1.clone(), &path.segments[1..]));
        } else {
            self.lookup_name(&first.name.name).ok_or_else(|| Diagnostic::new(first.name.span, format!("cannot find `{}`", first.name.name)))?
        };
        for (k, segment) in path.segments.iter().enumerate().skip(1) {
            match current {
                ItemRef::Module(module) => {
                    let namespace = &self.program.namespaces[module.0 as usize];
                    current = *namespace.items.get(&segment.name.name).ok_or_else(|| {
                        Diagnostic::new(segment.name.span, format!("module `{}` has no item `{}`", self.program.module_path(module), segment.name.name))
                    })?;
                }
                ItemRef::Type(id) => {
                    let ty = self.named_type(id, &path.segments[k - 1])?;
                    return Ok(Resolved::Associated(ty, &path.segments[k..]));
                }
                ItemRef::Builtin(_) => return Ok(Resolved::Associated(self.builtin_type(&path.segments[k - 1])?, &path.segments[k..])),
                other => return Err(Diagnostic::new(segment.name.span, format!("`{}` is not a module or type", describe(other)))),
            }
        }
        Ok(Resolved::Item(current))
    }
}

pub fn describe(item: ItemRef) -> &'static str {
    match item {
        ItemRef::Type(_) => "type",
        ItemRef::Fn(_) => "function",
        ItemRef::Trait(_) => "trait",
        ItemRef::Tag(_) => "tag",
        ItemRef::Const(_) => "constant",
        ItemRef::Prop(_) => "proposition",
        ItemRef::Module(_) => "module",
        ItemRef::Builtin(_) => "builtin",
    }
}

use num_traits::ToPrimitive;

use super::scope::{Resolved, Scope};
use crate::diagnostics::{Diagnostic, Result};
use crate::model::decls::*;
use crate::model::types::*;
use crate::syntax::ast;

impl Scope<'_> {
    fn lower_pointee(&self, ty: &ast::TypeExpr) -> Result<Type> {
        match &ty.kind {
            ast::TypeKind::Array { element, length } => Ok(Type::ArrayHead { element: Box::new(self.lower_type(element)?), length: self.lower_place(length)? }),
            _ => self.lower_type(ty),
        }
    }

    fn lower_raw_pointee(&self, ty: &ast::TypeExpr) -> Result<Type> {
        match &ty.kind {
            ast::TypeKind::Pointer(inner) => self.lower_type(inner),
            ast::TypeKind::Array { .. } => self.lower_pointee(ty),
            _ => Err(Diagnostic::new(ty.span, "`unique` and `shared` wrap a raw pointer: write `*T` or `array_head(type: T, n: ideal len)`")),
        }
    }

    pub fn lower_type(&self, ty: &ast::TypeExpr) -> Result<Type> {
        match &ty.kind {
            ast::TypeKind::Path(path) => self.lower_type_path(path),
            ast::TypeKind::SelfType => Ok(self.self_type.clone().unwrap_or(Type::SelfType)),
            ast::TypeKind::Unit => Ok(Type::Unit),
            ast::TypeKind::Never => Ok(Type::Never),
            ast::TypeKind::Union(members) => Ok(Type::Union(members.iter().map(|m| self.lower_type(m)).collect::<Result<_>>()?)),
            ast::TypeKind::Shape(inner) => Ok(self.lower_type(inner)?.shape()),
            ast::TypeKind::Ref { kind, inner } => Ok(Type::reference(*kind, self.lower_pointee(inner)?)),
            ast::TypeKind::Pointer(_) => Err(Diagnostic::new(ty.span, "a raw pointer `*T` only exists inside `unique(..)` or `shared(..)`")),
            ast::TypeKind::Array { .. } => Err(Diagnostic::new(ty.span, "`array_head(..)` only exists behind `&`, `&mut`, `&const`, `unique(..)` or `shared(..)`")),
            ast::TypeKind::Ideal(inner) => self.lower_type(inner),
            ast::TypeKind::Fn { params, ret } => Ok(Type::Fn {
                params: params.iter().map(|p| self.lower_type(p)).collect::<Result<_>>()?,
                ret: Box::new(ret.as_ref().map_or(Ok(Type::Unit), |r| self.lower_type(r))?),
            }),
            ast::TypeKind::Struct { .. } | ast::TypeKind::Pattern { .. } => {
                Err(Diagnostic::new(ty.span, "struct and pattern bodies are only allowed in type declarations"))
            }
        }
    }

    fn lower_type_path(&self, path: &ast::Path) -> Result<Type> {
        let last = path.segments.last().unwrap();
        match self.resolve_path(path)? {
            Resolved::SelfType => Ok(self.self_type.clone().unwrap_or(Type::SelfType)),
            Resolved::Param(id) => Ok(Type::Param(id)),
            Resolved::Item(ItemRef::Type(id)) => self.named_type(id, last),
            Resolved::Item(ItemRef::Builtin(_)) => self.builtin_type(last),
            Resolved::Item(other) => Err(Diagnostic::new(path.span, format!("expected a type, found {}", super::scope::describe(other)))),
            Resolved::Associated(ty, rest) if rest.is_empty() => Ok(ty),
            Resolved::Associated(ty, rest) => self.inner_type(&ty, rest, path.span),
        }
    }

    fn inner_type(&self, owner: &Type, rest: &[ast::PathSegment], span: crate::source::Span) -> Result<Type> {
        let [segment] = rest else { return Err(Diagnostic::new(span, "nested associated types are not supported")) };
        let Type::Named(id, args) = owner else {
            return Err(Diagnostic::new(segment.name.span, format!("`{}` has no associated type `{}`", self.program.type_name(owner), segment.name.name)));
        };
        let decl = self.program.type_decl(*id);
        let TypeBody::Struct(body) = &decl.body else {
            return Err(Diagnostic::new(segment.name.span, format!("`{}` has no associated type `{}`", decl.name, segment.name.name)));
        };
        let inner = body.inner_types.iter().find(|(name, _)| *name == segment.name.name).ok_or_else(|| {
            Diagnostic::new(segment.name.span, format!("`{}` has no associated type `{}`", decl.name, segment.name.name))
        })?;
        let bindings: Vec<(ParamId, GenericArg)> = decl.generics.iter().map(|g| g.id).zip(args.iter().cloned()).collect();
        Ok(inner.1.substitute_params(&bindings))
    }

    pub fn named_type(&self, id: TypeId, segment: &ast::PathSegment) -> Result<Type> {
        let decl = self.program.type_decl(id);
        if matches!(decl.body, TypeBody::Machine(_)) {
            if !segment.generics.is_empty() {
                return Err(Diagnostic::new(segment.name.span, format!("`{}` takes no generic arguments", decl.name)));
            }
            return Ok(Type::Machine(id));
        }
        let args = self.lower_generic_args(&decl.generics, &segment.generics, segment.name.span, &decl.name)?;
        Ok(Type::Named(id, args))
    }

    pub fn builtin_type(&self, segment: &ast::PathSegment) -> Result<Type> {
        let Some(ItemRef::Builtin(builtin)) = self.lookup_name(&segment.name.name) else {
            return Err(Diagnostic::new(segment.name.span, format!("`{}` is not a builtin type", segment.name.name)));
        };
        let span = segment.name.span;
        let arg = |position: usize, name: &str| -> Result<&ast::GenericValue> {
            segment
                .generics
                .iter()
                .find(|a| a.name.as_ref().is_some_and(|n| n.name == name))
                .or_else(|| segment.generics.iter().filter(|a| a.name.is_none()).nth(position))
                .map(|a| &a.value)
                .ok_or_else(|| Diagnostic::new(span, format!("`{}` requires a `{name}` argument", segment.name.name)))
        };
        let lower_place_arg = |value: &ast::GenericValue| match value {
            ast::GenericValue::Ideal(expr) => self.lower_place(expr),
            _ => Err(Diagnostic::new(span, "expected an `ideal` place argument")),
        };
        match builtin {
            Builtin::Null => Ok(Type::Null),
            Builtin::Integer => Ok(Type::Integer),
            Builtin::Never => Ok(Type::Never),
            Builtin::Unique | Builtin::Shared => {
                let inner = match arg(0, "pointee")? {
                    ast::GenericValue::Type(ty) => self.lower_raw_pointee(ty)?,
                    _ => return Err(Diagnostic::new(span, "expected a type argument")),
                };
                let allocator = lower_place_arg(arg(1, "allocator")?)?;
                Ok(if matches!(builtin, Builtin::Unique) { Type::Unique(Box::new(inner), allocator) } else { Type::Shared(Box::new(inner), allocator) })
            }
            Builtin::MakeType => Err(Diagnostic::new(span, "`make_type` is only allowed as the body of a type declaration")),
            other => Err(Diagnostic::new(span, format!("`{other:?}` is not a type"))),
        }
    }

    pub fn lower_generic_args(&self, params: &[GenericParam], args: &[ast::GenericArg], span: crate::source::Span, owner: &str) -> Result<Vec<GenericArg>> {
        let mut lowered = Vec::new();
        for (position, param) in params.iter().enumerate() {
            let supplied = args
                .iter()
                .find(|a| a.name.as_ref().is_some_and(|n| n.name == param.name))
                .or_else(|| args.iter().filter(|a| a.name.is_none()).nth(position));
            let arg = match (supplied, &param.kind, &param.default) {
                (Some(ast::GenericArg { value: ast::GenericValue::Type(ty), .. }), GenericKind::Type { .. } | GenericKind::IdealType, _) => GenericArg::Type(self.lower_type(ty)?),
                (Some(ast::GenericArg { value: ast::GenericValue::Ideal(expr), .. }), GenericKind::IdealValue(_), _) => GenericArg::Ideal(self.lower_place(expr)?),
                (Some(ast::GenericArg { value: ast::GenericValue::Type(ast::TypeExpr { kind: ast::TypeKind::Path(path), .. }), .. }), GenericKind::IdealValue(_), _) => {
                    GenericArg::Ideal(self.lower_place_path(path)?)
                }
                (Some(other), _, _) => return Err(Diagnostic::new(span, format!("generic argument for `{}` of `{owner}` has the wrong kind: {}", param.name, describe_arg(other)))),
                (None, _, Some(default)) if !self.infer_missing || !args.is_empty() => GenericArg::Type(default.clone()),
                (None, _, _) if self.infer_missing => GenericArg::Type(Type::Param(param.id)),
                (None, _, _) => return Err(Diagnostic::new(span, format!("missing generic argument `{}` for `{owner}`", param.name))),
            };
            lowered.push(arg);
        }
        if args.len() > params.len() {
            return Err(Diagnostic::new(span, format!("`{owner}` takes {} generic arguments, {} supplied", params.len(), args.len())));
        }
        Ok(lowered)
    }

    pub fn lower_place(&self, expr: &ast::Expr) -> Result<Place> {
        match &expr.kind {
            ast::ExprKind::SelfValue => Ok(Place::self_value()),
            ast::ExprKind::Path(path) => self.lower_place_path(path),
            ast::ExprKind::Field(base, name) => Ok(self.lower_place(base)?.field(&name.name)),
            ast::ExprKind::Unary(ast::UnaryOp::Deref, base) => Ok(self.lower_place(base)?.deref()),
            _ => Err(Diagnostic::new(expr.span, "an ideal reference must name a place: `self`, a parameter, fields, or dereferences")),
        }
    }

    fn lower_place_path(&self, path: &ast::Path) -> Result<Place> {
        match path.segments.as_slice() {
            [single] if single.generics.is_empty() && single.name.name == "result" => Ok(Place { root: PlaceRoot::Result, projections: Vec::new() }),
            [single] if single.generics.is_empty() => Ok(Place { root: PlaceRoot::Param(single.name.name.clone()), projections: Vec::new() }),
            _ => Err(Diagnostic::new(path.span, "an ideal reference must name a local place")),
        }
    }

    pub fn lower_machine_type(&self, body: &ast::TypeExpr) -> Result<Option<MachineType>> {
        let ast::TypeKind::Path(path) = &body.kind else { return Ok(None) };
        let [segment] = path.segments.as_slice() else { return Ok(None) };
        if segment.name.name != "make_type" || !matches!(self.lookup_name("make_type"), Some(ItemRef::Builtin(Builtin::MakeType))) {
            return Ok(None);
        }
        let field = |name: &str| -> Result<&ast::Expr> {
            segment
                .generics
                .iter()
                .find(|a| a.name.as_ref().is_some_and(|n| n.name == name))
                .and_then(|a| match &a.value {
                    ast::GenericValue::Expr(e) => Some(e),
                    _ => None,
                })
                .ok_or_else(|| Diagnostic::new(segment.name.span, format!("`make_type` requires a `{name}` argument")))
        };
        let size = integer_literal(field("size")?)?;
        let align = integer_literal(field("align")?)?;
        let represents = field("represents")?;
        let ast::ExprKind::StructLit { ty, fields } = &represents.kind else {
            return Err(Diagnostic::new(represents.span, "`represents` must be a `repr::...` record"));
        };
        let ast::TypeKind::Path(repr_path) = &ty.kind else { return Err(Diagnostic::new(ty.span, "expected `repr::Integral` or `repr::Boolean`")) };
        let repr_name = repr_path.segments.last().unwrap().name.name.as_str();
        let lookup = |name: &str| fields.iter().find(|(f, _)| f.name == name).map(|(_, e)| e);
        let repr = match repr_name {
            "Integral" => {
                let signed = lookup("signed").ok_or_else(|| Diagnostic::new(represents.span, "`repr::Integral` needs `signed`"))?;
                let bits = lookup("bits").ok_or_else(|| Diagnostic::new(represents.span, "`repr::Integral` needs `bits`"))?;
                let signed = match &signed.kind {
                    ast::ExprKind::Bool(b) => *b,
                    _ => return Err(Diagnostic::new(signed.span, "`signed` must be `true` or `false`")),
                };
                Repr::Integral { signed, bits: integer_literal(bits)? }
            }
            "Boolean" => Repr::Boolean,
            other => return Err(Diagnostic::new(ty.span, format!("unknown representation `repr::{other}`"))),
        };
        Ok(Some(MachineType { size, align, repr }))
    }
}

fn integer_literal(expr: &ast::Expr) -> Result<u32> {
    match &expr.kind {
        ast::ExprKind::Integer(value) => value.to_u32().ok_or_else(|| Diagnostic::new(expr.span, "value out of range")),
        _ => Err(Diagnostic::new(expr.span, "expected an integer literal")),
    }
}

fn describe_arg(arg: &ast::GenericArg) -> &'static str {
    match arg.value {
        ast::GenericValue::Type(_) => "a type",
        ast::GenericValue::Ideal(_) => "an ideal place",
        ast::GenericValue::Expr(_) => "an expression",
    }
}

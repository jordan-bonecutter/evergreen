use crate::model::decls::*;
use crate::model::types::*;
use crate::syntax::ast::{BinaryOp, RefKind};

pub struct Types<'a> {
    pub program: &'a Program,
}

impl Types<'_> {
    pub fn tag_named(&self, name: &str) -> Option<TagId> {
        self.program.tags.iter().position(|t| t.name == name && t.module.0 as usize == self.program.namespaces.len() - 1).map(|k| TagId(k as u32))
    }

    pub fn has_tag(&self, ty: &Type, tag: &str) -> bool {
        let Some(id) = self.tag_named(tag) else { return false };
        match ty {
            Type::Named(decl, _) => self.program.type_decl(*decl).tags.contains(&id),
            _ => false,
        }
    }

    pub fn has_drop_impl(&self, ty: &Type) -> bool {
        self.drop_impl(ty).is_some()
    }

    pub fn drop_impl(&self, ty: &Type) -> Option<ImplId> {
        let Type::Named(id, _) = ty else { return None };
        let drop_trait = self.program.traits.iter().position(|t| t.name == "Drop").map(|k| TraitId(k as u32))?;
        self.program.impls_of(*id).find(|(_, imp)| imp.trait_ref.as_ref().is_some_and(|(t, _)| *t == drop_trait)).map(|(id, _)| id)
    }

    pub fn copiable(&self, ty: &Type) -> bool {
        match ty {
            Type::Machine(_) | Type::Integer | Type::Rational | Type::Null | Type::Unit | Type::Never => true,
            Type::Ref(RefKind::Mutable, _) => false,
            Type::Ref(_, _) => true,
            Type::Shared(..) => true,
            Type::Unique(..) | Type::ArrayHead { .. } => false,
            Type::Shape(_) => true,
            Type::Union(members) => members.iter().all(|m| self.copiable(m)),
            Type::Param(_) | Type::SelfType => false,
            Type::Fn { .. } => true,
            Type::Named(id, args) => {
                if self.has_tag(ty, "NonCopiable") || self.has_drop_impl(ty) {
                    return false;
                }
                if self.has_tag(ty, "Copiable") {
                    return true;
                }
                let decl = self.program.type_decl(*id);
                let bindings = self.bindings(decl, args);
                match &decl.body {
                    TypeBody::Alias(inner) => self.copiable(&inner.substitute_params(&bindings)),
                    TypeBody::Struct(body) => body.fields.iter().all(|f| self.copiable(&f.ty.substitute_params(&bindings))),
                    TypeBody::Pattern(variants) => variants.iter().all(|v| v.payload.as_ref().is_none_or(|p| self.copiable(&p.substitute_params(&bindings)))),
                    TypeBody::Machine(_) | TypeBody::Unresolved(_) => true,
                }
            }
        }
    }

    pub fn no_drop(&self, ty: &Type) -> bool {
        match ty {
            Type::Machine(_) | Type::Integer | Type::Rational | Type::Null | Type::Unit | Type::Never | Type::Shape(_) | Type::Fn { .. } => true,
            Type::Ref(_, _) => true,
            Type::Shared(..) | Type::Unique(..) | Type::ArrayHead { .. } => false,
            Type::Union(members) => members.iter().all(|m| self.no_drop(m)),
            Type::Param(_) | Type::SelfType => false,
            Type::Named(id, args) => {
                if self.has_drop_impl(ty) {
                    return false;
                }
                if self.has_tag(ty, "NoDrop") {
                    return true;
                }
                let decl = self.program.type_decl(*id);
                let bindings = self.bindings(decl, args);
                match &decl.body {
                    TypeBody::Alias(inner) => self.no_drop(&inner.substitute_params(&bindings)),
                    TypeBody::Struct(body) => body.fields.iter().all(|f| self.no_drop(&f.ty.substitute_params(&bindings))),
                    TypeBody::Pattern(variants) => variants.iter().all(|v| v.payload.as_ref().is_none_or(|p| self.no_drop(&p.substitute_params(&bindings)))),
                    TypeBody::Machine(_) | TypeBody::Unresolved(_) => true,
                }
            }
        }
    }

    pub fn sendable(&self, ty: &Type) -> bool {
        self.sendable_within(ty, &mut Vec::new())
    }

    fn sendable_within(&self, ty: &Type, visiting: &mut Vec<TypeId>) -> bool {
        match ty {
            Type::Machine(_) | Type::Integer | Type::Rational | Type::Null | Type::Unit | Type::Never | Type::Shape(_) | Type::Fn { .. } => true,
            Type::Ref(..) | Type::Shared(..) | Type::Param(_) | Type::SelfType => false,
            Type::Unique(inner, _) => self.sendable_within(inner, visiting),
            Type::ArrayHead { element, .. } => self.sendable_within(element, visiting),
            Type::Union(members) => members.iter().all(|m| self.sendable_within(m, visiting)),
            Type::Named(id, args) => {
                if visiting.contains(id) {
                    return true;
                }
                visiting.push(*id);
                let decl = self.program.type_decl(*id);
                let bindings = self.bindings(decl, args);
                let sendable = match &decl.body {
                    TypeBody::Alias(inner) => self.sendable_within(&inner.substitute_params(&bindings), visiting),
                    TypeBody::Struct(body) => body.fields.iter().all(|f| self.sendable_within(&f.ty.substitute_params(&bindings), visiting)),
                    TypeBody::Pattern(variants) => variants.iter().all(|v| v.payload.as_ref().is_none_or(|p| self.sendable_within(&p.substitute_params(&bindings), visiting))),
                    TypeBody::Machine(_) | TypeBody::Unresolved(_) => true,
                };
                visiting.pop();
                sendable
            }
        }
    }

    pub fn droppable(&self, ty: &Type) -> bool {
        match ty {
            Type::Union(members) => members.iter().all(|m| self.no_drop(m)),
            Type::Unique(inner, _) => self.droppable(inner),
            Type::Shared(..) => true,
            Type::ArrayHead { .. } => false,
            Type::Param(_) | Type::SelfType => true,
            Type::Named(id, args) => {
                if self.has_drop_impl(ty) || self.no_drop(ty) {
                    return true;
                }
                let decl = self.program.type_decl(*id);
                let bindings = self.bindings(decl, args);
                match &decl.body {
                    TypeBody::Alias(inner) => self.droppable(&inner.substitute_params(&bindings)),
                    TypeBody::Struct(body) => body.fields.iter().all(|f| self.droppable(&f.ty.substitute_params(&bindings))),
                    TypeBody::Pattern(variants) => variants.iter().all(|v| v.payload.as_ref().is_none_or(|p| self.droppable(&p.substitute_params(&bindings)))),
                    TypeBody::Machine(_) | TypeBody::Unresolved(_) => true,
                }
            }
            _ => true,
        }
    }

    pub fn bindings(&self, decl: &TypeDecl, args: &[GenericArg]) -> Vec<(ParamId, GenericArg)> {
        decl.generics.iter().map(|g| g.id).zip(args.iter().cloned()).collect()
    }

    pub fn struct_fields(&self, ty: &Type) -> Option<Vec<(String, Type, Vec<Fact>)>> {
        let Type::Named(id, args) = ty else { return None };
        let decl = self.program.type_decl(*id);
        let bindings = self.bindings(decl, args);
        let TypeBody::Struct(body) = &decl.body else {
            return self.underlying(ty).and_then(|inner| self.struct_fields(&inner));
        };
        Some(body.fields.iter().map(|f| (f.name.clone(), f.ty.substitute_params(&bindings), f.facts.clone())).collect())
    }

    pub fn underlying(&self, ty: &Type) -> Option<Type> {
        let Type::Named(id, args) = ty else { return None };
        let decl = self.program.type_decl(*id);
        let TypeBody::Alias(inner) = &decl.body else { return None };
        Some(inner.substitute_params(&self.bindings(decl, args)))
    }

    pub fn unwrapped(&self, ty: &Type) -> Vec<Type> {
        std::iter::successors(Some(ty.clone()), |ty| self.underlying(ty)).collect()
    }

    pub fn refined(&self, ty: &Type) -> bool {
        self.unwrapped(ty).iter().any(|level| matches!(level, Type::Named(id, _) if !self.program.type_decl(*id).facts.is_empty()))
    }

    pub fn shape(&self, ty: &Type) -> Type {
        let nowhere = Place { root: PlaceRoot::Result, projections: Vec::new() };
        match ty {
            Type::Shape(inner) => self.shape(inner),
            Type::Named(..) => self.underlying(ty).map_or_else(|| ty.erase_places(), |inner| self.shape(&inner)),
            Type::Ref(_, pointee) | Type::Unique(pointee, _) | Type::Shared(pointee, _) => Type::Unique(Box::new(self.shape(pointee)), nowhere),
            Type::ArrayHead { element, .. } => Type::ArrayHead { element: Box::new(self.shape(element)), length: nowhere },
            Type::Union(members) => {
                let mut shapes: Vec<Type> = Vec::new();
                for shape in members.iter().map(|member| self.shape(member)) {
                    if !shapes.contains(&shape) {
                        shapes.push(shape);
                    }
                }
                if shapes.iter().any(|shape| matches!(shape, Type::Unique(..))) {
                    shapes.retain(|shape| *shape != Type::Null);
                }
                if shapes.len() == 1 { shapes.remove(0) } else { Type::Union(shapes) }
            }
            other => other.clone(),
        }
    }

    pub fn same_shape(&self, a: &Type, b: &Type) -> bool {
        self.same(&self.shape(a), &self.shape(b))
    }

    pub fn variants(&self, ty: &Type) -> Option<Vec<(String, Option<Type>)>> {
        if let Type::Union(members) = ty {
            let mut patterns = members.iter().filter(|m| matches!(m, Type::Named(..)) && self.variants(m).is_some());
            let first = patterns.next()?;
            return patterns.next().is_none().then(|| self.variants(first)).flatten();
        }
        let Type::Named(id, args) = ty else { return None };
        let decl = self.program.type_decl(*id);
        let TypeBody::Pattern(variants) = &decl.body else { return None };
        let bindings = self.bindings(decl, args);
        Some(variants.iter().map(|v| (v.name.clone(), v.payload.as_ref().map(|p| p.substitute_params(&bindings)))).collect())
    }

    pub fn scalar_base(&self, ty: &Type) -> Type {
        match ty {
            Type::Named(..) => match self.underlying(ty) {
                Some(inner) => self.scalar_base(&inner),
                None => ty.clone(),
            },
            other => other.clone(),
        }
    }

    pub fn machine(&self, ty: &Type) -> Option<&MachineType> {
        self.program.machine(&self.scalar_base(ty))
    }

    pub fn op_for(&self, name: &str, operands: &[Type], result: Option<&Type>) -> Option<(FnId, Vec<(ParamId, GenericArg)>)> {
        self.program.ops.get(name)?.iter().copied().find_map(|id| {
            let decl = self.program.fn_decl(id);
            let mut bindings = Vec::new();
            let fits = decl.params.len() == operands.len()
                && decl.params.iter().zip(operands).all(|(param, operand)| operand.is_literal() || self.unify(&param.ty, &self.scalar_base(operand), &mut bindings))
                && result.is_none_or(|result| self.unify(&decl.ret, result, &mut bindings))
                && decl.generics.iter().all(|generic| {
                    let bound = bindings.iter().find(|(param, _)| *param == generic.id).map(|(_, argument)| argument);
                    let GenericKind::Type { bounds } = &generic.kind else { return false };
                    matches!(bound, Some(GenericArg::Type(Type::Machine(ty))) if bounds.iter().all(|bound| matches!(bound, Bound::Tag(tag) if self.program.type_decl(*ty).tags.contains(tag))))
                });
            fits.then_some((id, bindings))
        })
    }

    pub fn is_bool(&self, ty: &Type) -> bool {
        self.machine(ty).is_some_and(|m| m.repr == Repr::Boolean)
    }

    pub fn is_float(&self, ty: &Type) -> bool {
        self.machine(ty).is_some_and(|m| m.repr == Repr::Float)
    }

    pub fn holds_float(&self, ty: &Type) -> bool {
        match ty {
            _ if self.is_float(ty) => true,
            Type::Union(members) => members.iter().any(|member| self.holds_float(member)),
            Type::Shape(inner) => self.holds_float(inner),
            Type::Named(..) => {
                let fields = self.struct_fields(ty).into_iter().flatten().any(|(_, field, _)| self.holds_float(&field));
                let payloads = self.variants(ty).into_iter().flatten().any(|(_, payload)| payload.is_some_and(|payload| self.holds_float(&payload)));
                fields || payloads
            }
            _ => false,
        }
    }

    pub fn is_integral(&self, ty: &Type) -> bool {
        matches!(self.scalar_base(ty), Type::Integer) || self.machine(ty).is_some_and(|m| matches!(m.repr, Repr::Integral { .. }))
    }

    pub fn same(&self, a: &Type, b: &Type) -> bool {
        if let (Type::Union(x), Type::Union(y)) = (a, b) {
            return x.len() == y.len() && x.iter().all(|m| y.contains(m));
        }
        a == b || matches!((a, b), (Type::Never, _) | (_, Type::Never))
    }

    pub fn equivalent(&self, a: &Type, b: &Type) -> bool {
        self.same(a, b) || self.plain_alias(a).is_some_and(|inner| self.equivalent(&inner, b)) || self.plain_alias(b).is_some_and(|inner| self.equivalent(a, &inner))
    }

    fn plain_alias(&self, ty: &Type) -> Option<Type> {
        let Type::Named(id, _) = ty else { return None };
        self.program.type_decl(*id).facts.is_empty().then(|| self.underlying(ty)).flatten()
    }

    pub fn member_of(&self, member: &Type, union: &Type) -> bool {
        match union {
            Type::Union(members) => members.iter().any(|m| self.equivalent(m, member)),
            other => self.equivalent(other, member),
        }
    }

    pub fn unify(&self, pattern: &Type, actual: &Type, bindings: &mut Vec<(ParamId, GenericArg)>) -> bool {
        self.unify_infer(pattern, actual, bindings, &[])
    }

    pub fn placeholders_of(&self, ty: &Type) -> Vec<ParamId> {
        let Type::Named(id, args) = ty else { return Vec::new() };
        let own: Vec<ParamId> = self.program.type_decl(*id).generics.iter().map(|g| g.id).collect();
        args.iter()
            .filter_map(|arg| match arg {
                GenericArg::Type(Type::Param(p)) if own.contains(p) => Some(*p),
                _ => None,
            })
            .collect()
    }

    pub fn unify_infer(&self, pattern: &Type, actual: &Type, bindings: &mut Vec<(ParamId, GenericArg)>, placeholders: &[ParamId]) -> bool {
        let bound = |id: &ParamId, bindings: &Vec<(ParamId, GenericArg)>| bindings.iter().find(|(p, _)| p == id).map(|(_, a)| a.clone());
        match (pattern, actual) {
            (Type::Param(id), _) => match bound(id, bindings) {
                Some(GenericArg::Type(existing)) => existing == *actual || self.unify_infer(&existing, actual, bindings, placeholders),
                Some(GenericArg::Ideal(_)) => false,
                None => {
                    if !matches!(actual, Type::Param(other) if other == id) {
                        bindings.push((*id, GenericArg::Type(actual.clone())));
                    }
                    true
                }
            },
            (_, Type::Param(id)) if placeholders.contains(id) => match bound(id, bindings) {
                Some(GenericArg::Type(existing)) => existing == *pattern || self.unify_infer(pattern, &existing, bindings, placeholders),
                Some(GenericArg::Ideal(_)) => false,
                None => {
                    bindings.push((*id, GenericArg::Type(pattern.clone())));
                    true
                }
            },
            (Type::Named(a, args_a), Type::Named(b, args_b)) => {
                a == b
                    && args_a.len() == args_b.len()
                    && args_a.iter().zip(args_b).all(|(x, y)| match (x, y) {
                        (GenericArg::Type(x), GenericArg::Type(y)) => self.unify_infer(x, y, bindings, placeholders),
                        (x, y) => x == y,
                    })
            }
            (Type::Union(a), Type::Union(b)) => a.len() == b.len() && a.iter().zip(b).all(|(x, y)| self.unify_infer(x, y, bindings, placeholders)),
            (pattern, Type::Union(members)) => members.iter().any(|m| {
                let mut attempt = bindings.clone();
                let ok = self.unify_infer(pattern, m, &mut attempt, placeholders);
                if ok {
                    *bindings = attempt;
                }
                ok
            }),
            (Type::Shape(a), Type::Shape(b)) => self.unify_infer(a, b, bindings, placeholders),
            (Type::Ref(ka, a), Type::Ref(kb, b)) => (ka == kb || *ka == RefKind::Perfect) && self.unify_infer(a, b, bindings, placeholders),
            (Type::Unique(a, _), Type::Unique(b, _)) | (Type::Shared(a, _), Type::Shared(b, _)) => self.unify_infer(a, b, bindings, placeholders),
            (Type::ArrayHead { element: a, .. }, Type::ArrayHead { element: b, .. }) => self.unify_infer(a, b, bindings, placeholders),
            (Type::Fn { params: pa, ret: ra }, Type::Fn { params: pb, ret: rb }) => {
                pa.len() == pb.len() && pa.iter().zip(pb).all(|(x, y)| self.unify_infer(x, y, bindings, placeholders)) && self.unify_infer(ra, rb, bindings, placeholders)
            }
            (a, b) => self.same(a, b),
        }
    }
}

pub fn operator(op: BinaryOp) -> Option<(&'static str, &'static str)> {
    match op {
        BinaryOp::Add => Some(("add", "+")),
        BinaryOp::Sub => Some(("sub", "-")),
        BinaryOp::Mul => Some(("mul", "*")),
        BinaryOp::Div => Some(("div", "/")),
        BinaryOp::Rem => Some(("rem", "%")),
        BinaryOp::BitAnd => Some(("and", "&")),
        BinaryOp::BitOr => Some(("or", "|")),
        BinaryOp::BitXor => Some(("xor", "^")),
        BinaryOp::Shl => Some(("shl", "<<")),
        BinaryOp::Shr => Some(("shr", ">>")),
        BinaryOp::Eq => Some(("eq", "==")),
        BinaryOp::Ne => Some(("ne", "!=")),
        BinaryOp::Lt => Some(("lt", "<")),
        BinaryOp::Le => Some(("le", "<=")),
        BinaryOp::Gt => Some(("gt", ">")),
        BinaryOp::Ge => Some(("ge", ">=")),
        BinaryOp::And | BinaryOp::Or | BinaryOp::Iff | BinaryOp::Implies | BinaryOp::Concat => None,
    }
}

use crate::syntax::ast;
use crate::check::eval::Operand;
use crate::check::state::{Content, Lazy, Link, Plane, PlaneId, State};
use crate::check::{prove, Ctx, Local};
use crate::diagnostics::{Diagnostic, Result};
use crate::logic::term::{Prop, TermRef, constant, int, select, store};
use crate::model::types::*;
use crate::model::types::{Place, PlaceRoot};
use crate::source::Span;

impl Ctx<'_> {
    pub fn materialize(&mut self, name: &str, ty: &Type, parent: Option<(PlaneId, Link)>) -> PlaneId {
        let representative = self.representative(ty);
        let structured = matches!(representative, Type::Named(..)) && (self.types().struct_fields(&representative).is_some() || self.types().variants(&representative).is_some());
        if structured {
            let id = self.state.add_plane(name, ty.clone(), Content::Scalar(self.fresh(name)), parent);
            self.state.plane_mut(id).lazy = Some(Lazy::Fresh);
            return id;
        }
        let content = self.fresh_content(name, ty);
        let id = self.state.add_plane(name, ty.clone(), content, parent);
        self.populate(id, name, ty);
        id
    }

    pub fn expand(&mut self, id: PlaneId) -> Result<()> {
        let name = self.state.plane(id).name.clone();
        let ty = self.state.plane(id).declared.clone();
        let resolution = self.state.plane(id).resolution;
        let base = self.state.hyps.len();
        let Some(lazy) = self.state.plane_mut(id).lazy.take() else { return Ok(()) };
        let Content::Scalar(symbol) = self.state.plane(id).content.clone() else { unreachable!() };
        self.state.plane_mut(id).origin = Some(symbol.clone());
        match lazy {
            Lazy::Fresh => {
                self.state.plane_mut(id).content = Content::Struct(Vec::new());
                self.populate(id, &name, &ty);
                if let Some(owner) = resolution {
                    self.resolve_subtree(id, owner);
                }
                let value = self.state.value(id);
                self.state.assume(Prop::eq(symbol.clone(), value));
                self.assume_well_formed(id)?;
            }
            Lazy::Derived(term) => {
                self.derive_children(id, term, &ty);
                if let Some(owner) = resolution {
                    self.resolve_subtree(id, owner);
                }
                if self.state.plane(id).aliased {
                    self.assume_well_formed(id)?;
                }
            }
        }
        let planes: Vec<(PlaneId, Plane)> = self.state.subtree(id).into_iter().map(|p| (p, self.state.plane(p).clone())).collect();
        let counts: Vec<(PlaneId, TermRef)> = planes.iter().filter_map(|(p, _)| self.state.share_counts.get(p).map(|t| (*p, t.clone()))).collect();
        let hyps: Vec<Prop> = self.state.hyps[base..].to_vec();
        for snapshot in [self.old.as_mut(), self.entry.as_mut()].into_iter().flatten().chain(self.snapshots.iter_mut()) {
            share_expansion(snapshot, id, &symbol, &planes, &counts, &hyps);
        }
        Ok(())
    }

    pub fn adopt(&mut self, other: &State, id: PlaneId) -> Result<()> {
        let Content::Scalar(symbol) = self.state.plane(id).content.clone() else { return Ok(()) };
        if other.plane(id).origin.as_ref() != Some(&symbol) {
            return self.expand(id);
        }
        self.state.plane_mut(id).lazy = None;
        for plane in other.subtree(id) {
            self.state.planes.insert(plane, other.plane(plane).clone());
        }
        let value = self.state.value(id);
        self.state.assume(Prop::eq(symbol, value));
        self.assume_well_formed(id)
    }

    fn fresh_content(&mut self, name: &str, ty: &Type) -> Content {
        match self.representative(ty) {
            Type::Ref(..) | Type::Unique(..) | Type::Shared(..) => Content::Pointer { address: self.fresh(name), target: PlaneId(0) },
            Type::ArrayHead { .. } => Content::Array { values: self.fresh(name), types: self.fresh(&format!("typeof({name}[])")) },
            Type::Named(..) => Content::Struct(Vec::new()),
            _ => Content::Scalar(self.fresh(name)),
        }
    }

    pub fn representative(&self, ty: &Type) -> Type {
        match ty {
            Type::Union(members) => members
                .iter()
                .map(|m| self.representative(m))
                .find(|m| matches!(m, Type::Ref(..) | Type::Unique(..) | Type::Shared(..) | Type::ArrayHead { .. } | Type::Named(..)))
                .unwrap_or_else(|| members[0].clone()),
            Type::Shape(inner) => self.representative(inner),
            Type::Named(..) => match self.types().underlying(ty) {
                Some(inner) if !matches!(inner, Type::Named(..)) || self.types().underlying(&inner).is_some() => self.representative(&inner),
                Some(inner) => inner,
                None if self.types().struct_fields(ty).is_some() || self.types().variants(ty).is_some() => ty.clone(),
                None => Type::Unit,
            },
            other => other.clone(),
        }
    }

    pub fn populate(&mut self, id: PlaneId, name: &str, ty: &Type) {
        match self.representative(ty) {
            Type::Ref(_, inner) | Type::Unique(inner, _) | Type::Shared(inner, _) => {
                let target = self.materialize(&format!("*{name}"), &inner, Some((id, Link::Deref)));
                if let Content::Pointer { target: slot, .. } = &mut self.state.plane_mut(id).content {
                    *slot = target;
                }
            }
            Type::Named(..) => {
                let representative = self.representative(ty);
                if let Some(fields) = self.types().struct_fields(&representative) {
                    let children: Vec<(String, PlaneId)> = fields
                        .iter()
                        .map(|(field, field_ty, _)| {
                            let child = self.materialize(&format!("{name}.{field}"), field_ty, Some((id, Link::Field(field.clone()))));
                            self.attach_field_facts(child, &representative, field);
                            (field.clone(), child)
                        })
                        .collect();
                    self.state.plane_mut(id).content = Content::Struct(children);
                } else if let Some(variants) = self.types().variants(&representative) {
                    let tag = self.materialize(&format!("{name}.tag"), &Type::Integer, Some((id, Link::Field("tag".to_owned()))));
                    let mut children = vec![("tag".to_owned(), tag)];
                    for (variant, payload) in variants {
                        let payload = payload.unwrap_or(Type::Unit);
                        let union = Type::Union(vec![payload.clone(), payload.shape()]);
                        children.push((variant.clone(), self.materialize(&format!("{name}.{variant}"), &union, Some((id, Link::Field(variant.clone()))))));
                    }
                    self.state.plane_mut(id).content = Content::Struct(children);
                }
            }
            _ => {}
        }
    }

    pub fn assume_well_formed(&mut self, id: PlaneId) -> Result<()> {
        for plane in self.state.subtree(id) {
            if self.state.plane(plane).lazy.is_some() || matches!(self.state.plane(plane).content, Content::Moved) || self.dead(plane) {
                continue;
            }
            let ty = self.state.plane(plane).ty.clone();
            if let Some(machine) = self.types().machine(&ty).cloned() {
                let value = self.state.value(plane);
                if machine.repr == crate::model::types::Repr::Boolean {
                    self.state.assume(Prop::or([Prop::eq(value.clone(), std::sync::Arc::new(crate::logic::term::Term::True)), Prop::eq(value, std::sync::Arc::new(crate::logic::term::Term::False))]));
                } else if machine.repr != crate::model::types::Repr::Float {
                    self.state.assume(Prop::Le(int(machine.min()), value.clone()));
                    self.state.assume(Prop::Le(value, int(machine.max())));
                }
            }
            if let Type::Union(members) = &ty {
                let type_term = self.state.type_term(plane);
                let options: Vec<Prop> = members.iter().map(|m| Prop::eq(type_term.clone(), self.state.tag(m))).collect();
                self.state.assume(Prop::or(options));
            }
            if let (Content::Array { types, .. }, Some(Type::Union(members))) = (self.state.plane(plane).content.clone(), self.element_type(plane)) {
                let index = self.state.symbols.borrow_mut().fresh("i");
                let element = select(types, crate::logic::term::var(index));
                let options: Vec<Prop> = members.iter().map(|m| Prop::eq(element.clone(), self.state.tag(m))).collect();
                self.state.assume(Prop::forall(index, Prop::or(options)));
            }
            if let (Type::Shared(..), Some(target)) = (&ty, self.state.target(plane)) {
                let count = self.share_count(target);
                self.state.assume(Prop::Le(int(1), count));
            }
            if let (Some(variants), Some(tag)) = (self.types().variants(&ty), self.state.field(plane, "tag").map(|t| self.state.value(t))) {
                self.state.assume(Prop::Le(int(0), tag.clone()));
                self.state.assume(Prop::Lt(tag.clone(), int(variants.len() as i64)));
                for (k, (variant, payload)) in variants.iter().enumerate() {
                    let payload_plane = self.state.field(plane, variant).expect("variant payload");
                    let payload_type = self.state.type_term(payload_plane);
                    let present = self.state.tag(&payload.clone().unwrap_or(Type::Unit));
                    self.state.assume(Prop::eq(tag.clone(), int(k as i64)).iff(Prop::eq(payload_type, present)));
                }
            }
            for (_, prop) in self.invariants(plane)? {
                self.state.assume(prop);
            }
        }
        Ok(())
    }

    pub fn copy_plane(&mut self, source: PlaneId, name: &str, parent: Option<(PlaneId, Link)>, state_of_source: Option<&State>) -> PlaneId {
        let src = state_of_source.unwrap_or(&self.state).plane(source).clone();
        let content = match &src.content {
            Content::Struct(_) => Content::Struct(Vec::new()),
            other => other.clone(),
        };
        let id = self.state.add_plane(name, src.declared.clone(), content, parent);
        self.state.plane_mut(id).ty = src.ty.clone();
        self.state.plane_mut(id).type_term = src.type_term.clone();
        self.state.plane_mut(id).facts = src.facts.clone();
        self.state.plane_mut(id).lazy = src.lazy.clone();
        self.state.plane_mut(id).dead = src.dead;
        self.state.plane_mut(id).borrowed_from = src.borrowed_from.clone();
        self.state.plane_mut(id).aliased = src.aliased;
        if let Content::Struct(fields) = &src.content {
            let children: Vec<(String, PlaneId)> =
                fields.iter().map(|(field, child)| (field.clone(), self.copy_plane(*child, &format!("{name}.{field}"), Some((id, Link::Field(field.clone()))), state_of_source))).collect();
            self.state.plane_mut(id).content = Content::Struct(children);
        }
        id
    }

    pub fn hand_over(&mut self, from: PlaneId, to: PlaneId) {
        match (self.state.plane(from).content.clone(), self.state.plane(to).content.clone()) {
            (Content::Pointer { target, .. }, _) if self.state.attached(from, target) => self.state.plane_mut(target).parent = Some((to, Link::Deref)),
            (Content::Struct(given), Content::Struct(taken)) => given.iter().zip(&taken).for_each(|((_, old), (_, new))| self.hand_over(*old, *new)),
            _ => {}
        }
    }

    pub fn kill(&mut self, plane: PlaneId, allocations: bool) {
        let dying = if allocations { self.state.possessions(plane) } else { self.state.fields(plane) };
        if crate::check::tracing() {
            eprintln!("      kill {}#{}: {}", self.state.plane(plane).name, plane.0, dying.iter().map(|p| p.0.to_string()).collect::<Vec<_>>().join(" "));
        }
        for id in &dying {
            self.state.plane_mut(*id).dead = true;
        }
        let borrowers: Vec<PlaneId> = self.state.planes.iter().filter(|(_, p)| !p.dead && !p.borrowed_from.is_empty()).map(|(id, _)| *id).collect();
        for borrower in borrowers {
            let origins = self.state.plane(borrower).borrowed_from.clone();
            if origins.iter().any(|origin| dying.iter().any(|dead| self.overlaps(*origin, *dead))) {
                self.state.plane_mut(borrower).dead = true;
            }
        }
    }

    fn overlaps(&self, a: PlaneId, b: PlaneId) -> bool {
        a == b || self.state.owners(a).contains(&b) || self.state.owners(b).contains(&a)
    }

    pub fn dead(&self, plane: PlaneId) -> bool {
        self.state.plane(plane).dead || self.state.holders(plane).iter().any(|p| self.state.plane(*p).dead)
    }

    pub fn check_alive(&self, pointer: PlaneId, span: Span) -> Result<()> {
        let target = self.state.target(pointer);
        if crate::check::tracing() && (self.dead(pointer) || target.is_some_and(|t| self.dead(t))) {
            eprintln!("      dead deref {}#{} -> {:?} (holders {:?})", self.state.plane(pointer).name, pointer.0, target.map(|t| (t.0, self.state.plane(t).dead)), self.state.holders(pointer).iter().map(|h| (h.0, self.state.plane(*h).dead)).collect::<Vec<_>>());
        }
        if self.dead(pointer) || target.is_some_and(|t| self.dead(t)) {
            return Err(Diagnostic::new(span, format!("`{}` refers to storage that has been moved, dropped, reallocated or freed", self.state.plane(pointer).name)));
        }
        Ok(())
    }

    pub fn reseat(&mut self, pointer: PlaneId, carry: bool) -> Option<(PlaneId, PlaneId)> {
        let unique = self.state.plane(pointer).ty.members().iter().any(|m| matches!(m, Type::Unique(..)));
        let Content::Pointer { target, .. } = self.state.plane(pointer).content.clone() else { return None };
        if !unique {
            return None;
        }
        let name = self.state.plane(pointer).name.clone();
        let ty = self.state.plane(pointer).ty.clone();
        if carry {
            let fresh = self.copy_plane(target, &format!("*{name}"), Some((pointer, Link::Deref)), None);
            self.state.plane_mut(pointer).content = Content::Pointer { address: self.state.fresh(&name), target: fresh };
        } else {
            self.populate(pointer, &name, &ty);
        }
        let declared = self.state.plane(pointer).declared.clone();
        self.state.plane_mut(pointer).ty = declared;
        self.state.plane_mut(pointer).type_term = None;
        if crate::check::tracing() {
            eprintln!("      reseat {}#{}: #{} -> {:?}", name, pointer.0, target.0, self.state.target(pointer).map(|t| t.0));
        }
        self.kill(target, true);
        self.state.target(pointer).map(|fresh| (target, fresh))
    }

    pub fn refresh_element(&mut self, plane: PlaneId) {
        let mut current = plane;
        while let Some((parent, link)) = self.state.plane(current).parent.clone() {
            if let Link::Element(index) = link {
                if let Content::Array { values, types } = self.state.plane(parent).content.clone() {
                    let value = self.state.value(current);
                    let name = self.state.plane(current).name.clone();
                    let symbol = self.state.fresh(&name);
                    self.state.assume(Prop::eq(symbol.clone(), value));
                    self.state.plane_mut(parent).content = Content::Array { values: store(values, index, symbol), types };
                    for element in self.state.elements_of(parent) {
                        if element != current {
                            self.state.plane_mut(element).dead = true;
                        }
                    }
                }
            }
            current = parent;
        }
    }

    pub fn mark_moved(&mut self, plane: PlaneId, span: Span) -> Result<()> {
        self.frame_check(plane, span)?;
        self.kill(plane, false);
        let ty = self.state.plane(plane).ty.clone();
        self.state.plane_mut(plane).lazy = None;
        self.state.plane_mut(plane).content = Content::Moved;
        self.state.set_type(plane, ty.shape());
        Ok(())
    }

    pub fn deref_plane(&mut self, plane: PlaneId, span: Span) -> Result<PlaneId> {
        self.record_read(plane);
        let ty = if self.in_proposition { self.view().plane(plane).declared.clone() } else { self.view().plane(plane).ty.clone() };
        match &ty {
            Type::Union(members) => {
                let pointer = members.iter().find(|m| matches!(m, Type::Ref(..) | Type::Unique(..) | Type::Shared(..))).cloned();
                let Some(pointer) = pointer else {
                    return Err(Diagnostic::new(span, format!("`{}` of type `{}` cannot be dereferenced", self.view().plane(plane).name, self.program().type_name(&ty))));
                };
                if !self.in_proposition {
                    let type_term = self.state.type_term(plane);
                    let goal = Prop::eq(type_term, self.state.tag(&pointer));
                    self.prove(&goal, span, &format!("`{}` is a `{}` here", self.view().plane(plane).name, self.program().type_name(&pointer)))?;
                }
            }
            Type::Ref(..) | Type::Unique(..) | Type::Shared(..) => {}
            _ => return Err(Diagnostic::new(span, format!("`{}` of type `{}` cannot be dereferenced", self.view().plane(plane).name, self.program().type_name(&ty)))),
        }
        self.check_alive(plane, span)?;
        let target = self.view().target(plane).ok_or_else(|| Diagnostic::new(span, "pointer has no known target"))?;
        self.expand(target)?;
        Ok(target)
    }

    pub fn types_match(&self, a: &Type, b: &Type) -> bool {
        let fungible_tag = self.types().tag_named("Fungible");
        let fungible = |place: &Place| -> Option<Type> {
            let PlaceRoot::Plane(id) = place.root else { return None };
            let ty = self.state.planes.get(&PlaneId(id))?.declared.clone();
            fungible_tag.is_some_and(|tag| self.type_has_tag(&ty, tag)).then_some(ty)
        };
        let places_match = |x: &Place, y: &Place| x == y || matches!((fungible(x), fungible(y)), (Some(p), Some(q)) if p == q);
        match (a, b) {
            (Type::Unique(x, px), Type::Unique(y, py)) | (Type::Shared(x, px), Type::Shared(y, py)) => places_match(px, py) && self.types_match(x, y),
            (Type::ArrayHead { element: x, length: lx }, Type::ArrayHead { element: y, length: ly }) => places_match(lx, ly) && self.types_match(x, y),
            (Type::Named(x, ax), Type::Named(y, ay)) if x == y => {
                ax.len() == ay.len()
                    && ax.iter().zip(ay).all(|(p, q)| match (p, q) {
                        (GenericArg::Type(p), GenericArg::Type(q)) => self.types_match(p, q),
                        (GenericArg::Ideal(p), GenericArg::Ideal(q)) => places_match(p, q),
                        _ => false,
                    })
            }
            (Type::Union(x), Type::Union(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| self.types_match(p, q)),
            (Type::Shape(x), Type::Shape(y)) => self.types_match(x, y),
            (Type::Ref(kx, x), Type::Ref(ky, y)) => kx == ky && self.types_match(x, y),
            _ => self.types().equivalent(a, b),
        }
    }

    pub fn auto_deref(&mut self, plane: PlaneId, span: Span) -> Result<PlaneId> {
        let mut current = plane;
        loop {
            let ty = if self.in_proposition { self.view().plane(current).declared.clone() } else { self.view().plane(current).ty.clone() };
            let pointer_like = match &ty {
                Type::Ref(..) | Type::Unique(..) | Type::Shared(..) => true,
                Type::Union(members) => members.iter().any(|m| matches!(m, Type::Ref(..) | Type::Unique(..) | Type::Shared(..))),
                _ => false,
            };
            if !pointer_like {
                return Ok(current);
            }
            current = self.deref_plane(current, span)?;
        }
    }

    pub fn element_type(&self, array: PlaneId) -> Option<Type> {
        match self.representative(&self.view().plane(array).ty) {
            Type::ArrayHead { element, .. } => Some(*element),
            _ => None,
        }
    }

    pub fn element_plane(&mut self, array: PlaneId, index: TermRef, span: Span) -> Result<PlaneId> {
        let Content::Array { values, types } = self.view().plane(array).content.clone() else {
            return Err(Diagnostic::new(span, format!("`{}` is not an array", self.view().plane(array).name)));
        };
        let element = self.element_type(array).ok_or_else(|| Diagnostic::new(span, "indexed value has no element type"))?;
        let name = format!("{}[{}]", self.view().plane(array).name, crate::check::prove::render_term(self.program(), &self.state.symbols.borrow(), &index));
        let id = self.state.add_plane(&name, element.clone(), Content::Moved, Some((array, Link::Element(index.clone()))));
        self.derive(id, select(values, index.clone()), &element);
        let tag = match &element {
            Type::Union(_) => select(types, index),
            single => self.state.tag(single),
        };
        self.state.plane_mut(id).type_term = Some(tag);
        Ok(id)
    }

    pub fn fits_element(&self, element: PlaneId, ty: &Type, span: Span) -> Result<()> {
        let Some((array, Link::Element(_))) = self.state.plane(element).parent.clone() else { return Ok(()) };
        let Some(declared) = self.element_type(array) else { return Ok(()) };
        if declared.members().iter().any(|member| member.erase_places() == ty.erase_places()) {
            return Ok(());
        }
        let (name, holder) = (&self.state.plane(element).name, &self.state.plane(array).name);
        Err(Diagnostic::new(span, format!("`{name}` cannot hold a `{}`: every element of `{holder}` is a `{}`", self.program().type_name(ty), self.program().type_name(&declared))))
    }

    pub fn derive(&mut self, id: PlaneId, term: TermRef, ty: &Type) {
        let name = self.state.plane(id).name.clone();
        let representative = self.representative(ty);
        let content = match &representative {
            Type::Ref(..) | Type::Unique(..) | Type::Shared(..) => {
                self.state.plane_mut(id).content = Content::Pointer { address: term, target: PlaneId(0) };
                self.populate(id, &name, ty);
                return;
            }
            Type::Named(..) if self.types().struct_fields(&representative).is_some() || self.types().variants(&representative).is_some() => {
                self.state.plane_mut(id).lazy = Some(Lazy::Derived(term.clone()));
                Content::Scalar(term)
            }
            _ => Content::Scalar(term),
        };
        self.state.plane_mut(id).content = content;
    }

    fn derive_children(&mut self, id: PlaneId, term: TermRef, ty: &Type) {
        let name = self.state.plane(id).name.clone();
        let aliased = self.state.plane(id).aliased;
        let representative = self.representative(ty);
        let content = match &representative {
            Type::Named(..) if self.types().struct_fields(&representative).is_some() => {
                let fields = self.types().struct_fields(&representative).expect("struct");
                let children = fields
                    .iter()
                    .enumerate()
                    .map(|(k, (field, field_type, _))| {
                        let child = self.state.add_plane(&format!("{name}.{field}"), field_type.clone(), Content::Moved, Some((id, Link::Field(field.clone()))));
                        self.state.plane_mut(child).aliased = aliased;
                        self.derive(child, crate::logic::term::project(&term, k), field_type);
                        self.attach_field_facts(child, &representative, field);
                        (field.clone(), child)
                    })
                    .collect();
                Content::Struct(children)
            }
            Type::Named(..) if self.types().variants(&representative).is_some() => {
                let variants = self.types().variants(&representative).expect("pattern");
                let tag = self.state.add_plane(&format!("{name}.tag"), Type::Integer, Content::Scalar(crate::logic::term::project(&term, 0)), Some((id, Link::Field("tag".to_owned()))));
                let mut children = vec![("tag".to_owned(), tag)];
                for (k, (variant, payload)) in variants.iter().enumerate() {
                    let payload = payload.clone().unwrap_or(Type::Unit);
                    let union = Type::Union(vec![payload.clone(), payload.clone().shape()]);
                    let child = self.state.add_plane(&format!("{name}.{variant}"), union, Content::Moved, Some((id, Link::Field(variant.clone()))));
                    self.state.plane_mut(child).aliased = aliased;
                    self.derive(child, crate::logic::term::project(&term, k + 1), &payload);
                    self.state.plane_mut(child).type_term = None;
                    children.push((variant.clone(), child));
                }
                Content::Struct(children)
            }
            _ => Content::Scalar(term),
        };
        self.state.plane_mut(id).content = content;
    }

    pub fn merge(&mut self, condition: Prop, then: State, otherwise: State, base_hyps: usize, pre: &State) -> Result<()> {
        let mut merged = then.clone();
        let mut reseated: Vec<(PlaneId, PlaneId, PlaneId)> = Vec::new();
        let (then_equal, otherwise_equal) = (prove::Equalities::of(&then.hyps), prove::Equalities::of(&otherwise.hyps));
        merged.truncate_hyps(base_hyps);
        let then_only: Vec<Prop> = then.hyps[base_hyps..].to_vec();
        let otherwise_only: Vec<Prop> = otherwise.hyps[base_hyps.min(otherwise.hyps.len())..].to_vec();
        for prop in then_only {
            if prop.definitional() { merged.assume(prop) } else if prop != condition { merged.assume(condition.clone().implies(prop)) }
        }
        for prop in otherwise_only {
            if prop.definitional() { merged.assume(prop) } else if prop != condition.clone().not() { merged.assume(condition.clone().not().implies(prop)) }
        }
        for (id, plane_b) in &otherwise.planes {
            let Some(plane_a) = then.planes.get(id) else {
                merged.planes.insert(*id, plane_b.clone());
                continue;
            };
            let name = plane_a.name.clone();
            let moved = [plane_a, plane_b].into_iter().find(|plane| matches!(plane.content, Content::Moved));
            if let Some(moved) = moved.filter(|_| merged.storage(*id)) {
                let plane = merged.plane_mut(*id);
                plane.content = Content::Moved;
                plane.dead = true;
                plane.lazy = None;
                plane.ty = moved.ty.clone();
                plane.type_term = moved.type_term.clone();
                continue;
            }
            let content = match (&plane_a.content, &plane_b.content) {
                (Content::Scalar(a), Content::Scalar(b)) if a != b => {
                    let earlier = pre.planes.get(id).and_then(|plane| match &plane.content {
                        Content::Scalar(t) => Some(t.clone()),
                        _ => None,
                    });
                    let agreed = earlier.filter(|t| then_equal.same(a, t) && otherwise_equal.same(b, t));
                    match agreed {
                        Some(t) => Some(Content::Scalar(t)),
                        None => {
                            let v = merged.fresh(&name);
                            merged.assume(condition.clone().implies(Prop::eq(v.clone(), a.clone())));
                            merged.assume(condition.clone().not().implies(Prop::eq(v.clone(), b.clone())));
                            Some(Content::Scalar(v))
                        }
                    }
                }
                (Content::Pointer { address: a, target }, Content::Pointer { address: b, target: other }) if a != b || target != other => {
                    if target != other {
                        reseated.push((*id, *target, *other));
                    }
                    let v = if a == b { a.clone() } else {
                        let v = merged.fresh(&name);
                        merged.assume(condition.clone().implies(Prop::eq(v.clone(), a.clone())));
                        merged.assume(condition.clone().not().implies(Prop::eq(v.clone(), b.clone())));
                        v
                    };
                    Some(Content::Pointer { address: v, target: *target })
                }
                (Content::Array { values: va, types: ta }, Content::Array { values: vb, types: tb }) if va != vb || ta != tb => {
                    let values = merged.fresh(&name);
                    let types = merged.fresh(&format!("typeof({name}[])"));
                    merged.assume(condition.clone().implies(Prop::and([Prop::eq(values.clone(), va.clone()), Prop::eq(types.clone(), ta.clone())])));
                    merged.assume(condition.clone().not().implies(Prop::and([Prop::eq(values.clone(), vb.clone()), Prop::eq(types.clone(), tb.clone())])));
                    Some(Content::Array { values, types })
                }
                (Content::Moved, other) | (other, Content::Moved) if !matches!(other, Content::Moved) => Some(other.clone()),
                _ => None,
            };
            if let Some(content) = content {
                merged.plane_mut(*id).content = content;
            }
            if let (Content::Scalar(v), Some(Lazy::Derived(_))) = (&merged.plane(*id).content, &merged.plane(*id).lazy) {
                let v = v.clone();
                merged.plane_mut(*id).lazy = Some(Lazy::Derived(v));
            }
            if plane_a.dead != plane_b.dead && !matches!(plane_a.content, Content::Moved) && !matches!(plane_b.content, Content::Moved) {
                merged.plane_mut(*id).dead = true;
            }
            for origin in &plane_b.borrowed_from {
                if !plane_a.borrowed_from.contains(origin) {
                    merged.plane_mut(*id).borrowed_from.push(*origin);
                }
            }
            if plane_a.ty != plane_b.ty || plane_a.type_term != plane_b.type_term {
                let mut members = plane_a.ty.members();
                for member in plane_b.ty.members() {
                    if !members.contains(&member) {
                        members.push(member);
                    }
                }
                let ty = if members.len() == 1 { members.pop().unwrap() } else { Type::Union(members) };
                let tag_a = plane_a.type_term.clone().unwrap_or_else(|| merged.tag(&plane_a.ty));
                let tag_b = plane_b.type_term.clone().unwrap_or_else(|| merged.tag(&plane_b.ty));
                let term = merged.fresh(&format!("typeof({name})"));
                merged.assume(condition.clone().implies(Prop::eq(term.clone(), tag_a)));
                merged.assume(condition.clone().not().implies(Prop::eq(term.clone(), tag_b)));
                let plane = merged.plane_mut(*id);
                plane.ty = ty;
                plane.type_term = Some(term);
            }
        }
        self.state = merged;
        for (pointer, target, other) in reseated {
            for plane in then.subtree(target) {
                self.state.plane_mut(plane).dead = then.plane(plane).dead;
            }
            for plane in otherwise.subtree(other) {
                self.state.planes.insert(plane, otherwise.plane(plane).clone());
            }
            let name = self.state.plane(target).name.clone();
            let fresh = self.merge_planes(&condition, target, other, &name, Some((pointer, Link::Deref)))?;
            if let Content::Pointer { target: slot, .. } = &mut self.state.plane_mut(pointer).content {
                *slot = fresh;
            }
        }
        Ok(())
    }

    pub fn align_reference(&mut self, operand: &Operand, resolved: &Type, span: Span) -> Result<bool> {
        match (operand, resolved) {
            (Operand::Ref(_, view), Type::Ref(_, inner)) => self.align_array_view(*view, inner, span),
            (Operand::Place(pointer), Type::Ref(wanted, inner)) => {
                let Type::Ref(_, have_inner) = self.state.plane(*pointer).ty.clone() else { return Ok(false) };
                let Type::Ref(kind, have_resolved) = self.resolve_places(&self.state.plane(*pointer).ty.clone(), self.owner_of(*pointer)) else { return Ok(false) };
                let Some(view) = self.state.target(*pointer) else { return Ok(false) };
                let upgrade = *wanted == ast::RefKind::Mutable && kind == ast::RefKind::Perfect && self.state.plane(view).writable;
                let kind = if upgrade { ast::RefKind::Mutable } else { kind };
                let ty = if matches!(**inner, Type::ArrayHead { .. }) {
                    if !self.align_array_view(view, inner, span)? {
                        return Ok(false);
                    }
                    Type::Ref(kind, inner.clone())
                } else {
                    if !upgrade || !self.types_match(&have_resolved, inner) {
                        return Ok(false);
                    }
                    Type::Ref(kind, have_inner)
                };
                self.state.plane_mut(*pointer).declared = ty.clone();
                self.state.set_type(*pointer, ty);
                Ok(true)
            }
            (Operand::Place(pointer), Type::Unique(inner, allocator)) => {
                let Type::Unique(_, have_allocator) = self.resolve_places(&self.state.plane(*pointer).ty.clone(), self.owner_of(*pointer)) else { return Ok(false) };
                if !self.types_match(&Type::Unique(Box::new(Type::Unit), have_allocator), &Type::Unique(Box::new(Type::Unit), allocator.clone())) {
                    return Ok(false);
                }
                let Some(view) = self.state.target(*pointer) else { return Ok(false) };
                if !self.align_array_view(view, inner, span)? {
                    return Ok(false);
                }
                let ty = Type::Unique(inner.clone(), allocator.clone());
                self.state.plane_mut(*pointer).declared = ty.clone();
                self.state.set_type(*pointer, ty);
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    pub fn align_array_view(&mut self, view: PlaneId, expected: &Type, span: Span) -> Result<bool> {
        let Type::ArrayHead { element: want_element, length: want_length } = expected else { return Ok(false) };
        let Type::ArrayHead { element: have_element, length: have_length } = self.resolve_places(&self.state.plane(view).ty.clone(), self.owner_of(view)) else { return Ok(false) };
        if !self.same_length(&have_length, want_length, span)? {
            return Ok(false);
        }
        if !self.types().same(&have_element, want_element) {
            if !have_element.members().iter().any(|m| self.types().same(m, want_element)) {
                return Ok(false);
            }
            let Content::Array { types, .. } = self.state.plane(view).content.clone() else { return Ok(false) };
            let length = self.state.value(match &want_length.root {
                PlaceRoot::Plane(id) => PlaneId(*id),
                _ => return Ok(false),
            });
            let i = self.state.symbols.borrow_mut().fresh("i");
            let index = crate::logic::term::var(i);
            let in_range = Prop::and([Prop::Le(int(0), index.clone()), Prop::Lt(index.clone(), length)]);
            let typed = Prop::eq(select(types, index), self.state.tag(want_element));
            self.prove(&Prop::forall(i, in_range.implies(typed)), span, &format!("every element of the slice is a `{}`", self.program().type_name(want_element)))?;
        }
        self.state.plane_mut(view).declared = expected.clone();
        self.state.set_type(view, expected.clone());
        Ok(true)
    }

    pub fn same_length(&mut self, have: &Place, want: &Place, span: Span) -> Result<bool> {
        if have == want {
            return Ok(true);
        }
        let (PlaceRoot::Plane(have_root), PlaceRoot::Plane(want_root)) = (&have.root, &want.root) else { return Ok(false) };
        if !have.projections.is_empty() || !want.projections.is_empty() {
            return Ok(false);
        }
        let (have, want) = (self.state.value(PlaneId(*have_root)), self.state.value(PlaneId(*want_root)));
        self.prove(&Prop::eq(have, want), span, "the slice has the length its type requires").map(|()| true)
    }

    pub fn merge_planes(&mut self, condition: &Prop, a: PlaneId, b: PlaneId, name: &str, parent: Option<(PlaneId, Link)>) -> Result<PlaneId> {
        let outermost = self.merge_floor.is_none();
        if outermost {
            self.merge_floor = Some(self.state.symbols.borrow().next_plane);
        }
        let merged = self.merge_planes_inner(condition, a, b, name, parent);
        if outermost {
            self.merge_floor = None;
        }
        merged
    }

    fn created_while_merging(&self, plane: PlaneId) -> bool {
        self.merge_floor.is_some_and(|floor| plane.0 > floor)
    }

    fn merge_planes_inner(&mut self, condition: &Prop, a: PlaneId, b: PlaneId, name: &str, parent: Option<(PlaneId, Link)>) -> Result<PlaneId> {
        let lazy = match (self.state.plane(a).lazy.clone(), self.state.plane(b).lazy.clone()) {
            (Some(Lazy::Fresh), Some(Lazy::Fresh)) => {
                let (Content::Scalar(x), Content::Scalar(y)) = (self.state.plane(a).content.clone(), self.state.plane(b).content.clone()) else { unreachable!() };
                Some((Lazy::Fresh, self.choose(condition, &x, &y, name)))
            }
            (Some(Lazy::Derived(x)), Some(Lazy::Derived(y))) => {
                let chosen = self.choose(condition, &x, &y, name);
                Some((Lazy::Derived(chosen.clone()), chosen))
            }
            (Some(_), _) | (_, Some(_)) if self.created_while_merging(a) || self.created_while_merging(b) => {
                let chosen = self.choose(condition, &self.state.value(a), &self.state.value(b), name);
                Some((Lazy::Derived(chosen.clone()), chosen))
            }
            _ => {
                self.expand(a)?;
                self.expand(b)?;
                None
            }
        };
        let pa = self.state.plane(a).clone();
        let pb = self.state.plane(b).clone();
        let id = self.state.add_plane(name, pa.ty.clone(), Content::Moved, parent);
        if let Some((marker, term)) = lazy {
            self.state.plane_mut(id).lazy = Some(marker);
            self.state.plane_mut(id).content = Content::Scalar(term);
        }
        let content = match (&pa.content, &pb.content) {
            _ if self.state.plane(id).lazy.is_some() => self.state.plane(id).content.clone(),
            (Content::Struct(fa), Content::Struct(fb)) => Content::Struct(
                fa.iter()
                    .map(|(field, ca)| {
                        let cb = fb.iter().find(|(f, _)| f == field).map_or(*ca, |(_, c)| *c);
                        Ok((field.clone(), self.merge_planes_inner(condition, *ca, cb, &format!("{name}.{field}"), Some((id, Link::Field(field.clone()))))?))
                    })
                    .collect::<Result<_>>()?,
            ),
            (Content::Scalar(x), Content::Scalar(y)) => Content::Scalar(self.choose(condition, x, y, name)),
            (Content::Pointer { address: x, target }, Content::Pointer { address: y, target: other }) => {
                let target = if target == other { *target } else { self.merge_planes_inner(condition, *target, *other, &format!("*{name}"), Some((id, Link::Deref)))? };
                Content::Pointer { address: self.choose(condition, x, y, name), target }
            }
            (Content::Array { values: va, types: ta }, Content::Array { values: vb, types: tb }) => {
                Content::Array { values: self.choose(condition, va, vb, name), types: self.choose(condition, ta, tb, &format!("typeof({name}[])")) }
            }
            (x, _) => x.clone(),
        };
        let plane = self.state.plane_mut(id);
        plane.content = content;
        plane.declared = pa.declared.clone();
        plane.facts = pa.facts.clone();
        plane.type_term = pa.type_term.clone();
        plane.dead = pa.dead || pb.dead;
        plane.borrowed_from = pa.borrowed_from.iter().chain(pb.borrowed_from.iter().filter(|o| !pa.borrowed_from.contains(o))).copied().collect();
        if pa.ty != pb.ty || pa.type_term != pb.type_term {
            let mut members = pa.ty.members();
            for member in pb.ty.members() {
                if !members.contains(&member) {
                    members.push(member);
                }
            }
            let tag_a = pa.type_term.clone().unwrap_or_else(|| self.state.tag(&pa.ty));
            let tag_b = pb.type_term.clone().unwrap_or_else(|| self.state.tag(&pb.ty));
            let term = self.choose(condition, &tag_a, &tag_b, &format!("typeof({name})"));
            let plane = self.state.plane_mut(id);
            plane.ty = if members.len() == 1 { members.pop().unwrap() } else { Type::Union(members) };
            plane.type_term = Some(term);
        }
        Ok(id)
    }

    fn choose(&mut self, condition: &Prop, x: &TermRef, y: &TermRef, name: &str) -> TermRef {
        if x == y {
            return x.clone();
        }
        let v = self.state.fresh(name);
        self.state.assume(condition.clone().implies(Prop::eq(v.clone(), x.clone())));
        self.state.assume(condition.clone().not().implies(Prop::eq(v.clone(), y.clone())));
        v
    }

    pub fn resolve_places(&mut self, ty: &Type, self_plane: Option<PlaneId>) -> Type {
        let resolve = |ctx: &mut Self, place: &Place| -> Place {
            let root = match &place.root {
                PlaceRoot::SelfValue => self_plane,
                PlaceRoot::Param(name) => match ctx.lookup(name) {
                    Some(Local::Plane(plane)) => Some(plane),
                    _ => None,
                },
                PlaceRoot::Result => ctx.result,
                PlaceRoot::Plane(_) => None,
            };
            let Some(mut plane) = root else { return place.clone() };
            for projection in &place.projections {
                let next = match projection {
                    Projection::Field(name) => ctx.state.target(plane).and_then(|t| ctx.state.field(t, name)).or_else(|| ctx.state.field(plane, name)),
                    Projection::Deref => ctx.state.target(plane),
                };
                match next {
                    Some(next) => plane = next,
                    None => return place.clone(),
                }
            }
            Place { root: PlaceRoot::Plane(plane.0), projections: Vec::new() }
        };
        match ty {
            Type::Unique(inner, place) => Type::Unique(Box::new(self.resolve_places(inner, self_plane)), resolve(self, place)),
            Type::Shared(inner, place) => Type::Shared(Box::new(self.resolve_places(inner, self_plane)), resolve(self, place)),
            Type::ArrayHead { element, length } => Type::ArrayHead { element: Box::new(self.resolve_places(element, self_plane)), length: resolve(self, length) },
            Type::Named(id, args) => Type::Named(
                *id,
                args.iter()
                    .map(|arg| match arg {
                        GenericArg::Type(t) => GenericArg::Type(self.resolve_places(t, self_plane)),
                        GenericArg::Ideal(place) => GenericArg::Ideal(resolve(self, place)),
                    })
                    .collect(),
            ),
            Type::Union(members) => Type::Union(members.iter().map(|m| self.resolve_places(m, self_plane)).collect()),
            Type::Shape(inner) => Type::Shape(Box::new(self.resolve_places(inner, self_plane))),
            Type::Ref(kind, inner) => Type::Ref(*kind, Box::new(self.resolve_places(inner, self_plane))),
            other => other.clone(),
        }
    }

    pub fn overwrite(&mut self, destination: PlaneId, source: PlaneId) {
        let src = self.state.plane(source).clone();
        let name = self.state.plane(destination).name.clone();
        let content = match &src.content {
            Content::Struct(fields) => Content::Struct(
                fields.iter().map(|(field, child)| (field.clone(), self.copy_plane(*child, &format!("{name}.{field}"), Some((destination, Link::Field(field.clone()))), None))).collect(),
            ),
            other => other.clone(),
        };
        self.state.plane_mut(destination).lazy = src.lazy.clone();
        let plane = self.state.plane_mut(destination);
        plane.content = content;
        plane.ty = src.ty;
        plane.type_term = src.type_term;
        plane.facts = src.facts;
    }

    pub fn resolve_subtree(&mut self, plane: PlaneId, owner: Option<PlaneId>) {
        for member in self.state.subtree(plane) {
            let declared = self.resolve_places(&self.state.plane(member).declared.clone(), owner);
            let ty = self.resolve_places(&self.state.plane(member).ty.clone(), owner);
            self.state.plane_mut(member).declared = declared;
            self.state.plane_mut(member).ty = ty;
            self.state.plane_mut(member).resolution = Some(owner);
        }
    }

    pub fn align_lazy(&mut self, other: &State) -> Result<()> {
        let ids: Vec<PlaneId> = self
            .state
            .planes
            .iter()
            .filter(|(id, plane)| plane.lazy.is_some() && other.planes.get(*id).is_some_and(|o| o.lazy.is_none() && !matches!(o.content, Content::Moved)))
            .map(|(id, _)| *id)
            .collect();
        for id in ids {
            self.adopt(other, id)?;
        }
        Ok(())
    }

    pub fn uninitialized(&self) -> TermRef {
        constant("uninitialized")
    }
}

fn share_expansion(snapshot: &mut State, id: PlaneId, symbol: &TermRef, planes: &[(PlaneId, Plane)], counts: &[(PlaneId, TermRef)], hyps: &[Prop]) {
    let Some(plane) = snapshot.planes.get(&id) else { return };
    if plane.lazy.is_none() || !matches!(&plane.content, Content::Scalar(s) if s == symbol) {
        return;
    }
    for (plane, copy) in planes {
        let mut copy = copy.clone();
        if *plane == id {
            let own = snapshot.plane(id);
            copy.parent = own.parent.clone();
            copy.name = own.name.clone();
            copy.writable = own.writable;
            copy.dead = own.dead;
            copy.borrowed_from = own.borrowed_from.clone();
        }
        snapshot.planes.insert(*plane, copy);
    }
    for (plane, count) in counts {
        snapshot.share_counts.entry(*plane).or_insert_with(|| count.clone());
    }
    for hyp in hyps {
        snapshot.assume(hyp.clone());
    }
}

use crate::check::Ctx;
use crate::check::eval::Operand;
use crate::check::state::{Content, PlaneId};
use crate::diagnostics::{Diagnostic, Result};
use crate::logic::term::{Prop, TermRef, int, select, var};
use crate::model::types::*;
use crate::source::Span;

impl Ctx<'_> {
    pub fn cast(&mut self, operand: Operand, target: Type, span: Span) -> Result<Operand> {
        if let Operand::Place(plane) = &operand {
            self.known_shape(*plane, span)?;
            if let Some(reowned) = self.reowned(*plane, &target, span)? {
                return Ok(reowned);
            }
        }
        let (term, source) = self.read(operand.clone(), span)?;
        let scalar = self.types().machine(&target).is_some() && (source.is_literal() || self.types().machine(&source).is_some());
        if !scalar {
            return self.retyped(operand, target, span);
        }
        let base = self.types().scalar_base(&target);
        let converted = self.converted(term, &source, &base, span)?;
        if self.in_proposition || !self.types().refined(&target) {
            return Ok(Operand::Value(converted, target));
        }
        self.retyped(Operand::Value(converted, base), target, span)
    }

    fn reowned(&mut self, plane: PlaneId, target: &Type, span: Span) -> Result<Option<Operand>> {
        let allocation = self.state.target(plane);
        let owned = match (self.view().plane(plane).ty.clone(), target) {
            (Type::Unique(inner, allocator), Type::Shared(..)) => {
                self.state.share_counts.insert(allocation.expect("unique target"), int(1));
                Type::Shared(inner, allocator)
            }
            (Type::Shared(inner, allocator), Type::Unique(..)) => {
                let allocation = allocation.expect("shared target");
                let count = self.share_count(allocation);
                self.prove(&Prop::eq(count, int(1)), span, "the shared pointer is the only one")?;
                self.adjust_share_count(allocation, -1);
                Type::Unique(inner, allocator)
            }
            _ => return Ok(None),
        };
        let kind = if matches!(owned, Type::Shared(..)) { "shared" } else { "unique" };
        let moved = self.copy_plane(plane, &format!("{} as {kind}", self.view().plane(plane).name), None, None);
        self.state.plane_mut(moved).declared = owned.clone();
        self.state.set_type(moved, owned);
        self.mark_moved(plane, span)?;
        Ok(Some(Operand::Place(moved)))
    }

    fn converted(&mut self, term: TermRef, source: &Type, base: &Type, span: Span) -> Result<TermRef> {
        if source.is_literal() {
            return self.coerce(term, source, base, span);
        }
        if self.in_proposition || self.types().same(&self.types().scalar_base(source), base) {
            return Ok(term);
        }
        self.apply_op("cast", "as", vec![(term, source.clone())], Some(base.clone()), span).map(|(result, _)| result)
    }

    fn retyped(&mut self, operand: Operand, target: Type, span: Span) -> Result<Operand> {
        let source = self.operand_type(&operand);
        let wanted = self.resolve_places(&target, self.self_plane);
        if !self.types().same_shape(&source, &wanted) {
            return Err(Diagnostic::new(span, format!("cannot cast `{}` to `{}`: they do not have the same shape", self.program().type_name(&source), self.program().type_name(&target))));
        }
        if self.in_proposition {
            return Ok(operand);
        }
        if let (Operand::Ref(_, view), Type::Ref(_, pointee)) = (&operand, &wanted) {
            return self.reviewed(*view, pointee, span)?.then_some(operand).ok_or_else(|| self.uncastable(&source, &target, span));
        }
        let (held, name) = match &operand {
            Operand::Place(plane) => (self.state.plane(*plane).ty.clone(), self.state.plane(*plane).name.clone()),
            _ => (source, "value".to_owned()),
        };
        let plane = self.bind_value(&format!("{name} as {}", self.program().type_name(&target)), operand, &held, span)?;
        self.retype(plane, &wanted, span)?;
        Ok(Operand::Place(plane))
    }

    fn retype(&mut self, plane: PlaneId, wanted: &Type, span: Span) -> Result<()> {
        let held = self.resolve_places(&self.state.plane(plane).ty.clone(), self.owner_of(plane));
        let met = self.types_match(&held, wanted)
            || self.admitted(plane, &held, wanted, span)?
            || self.established(plane, &held, wanted, span)?
            || self.repointed(plane, &held, wanted, span)?
            || self.realigned(plane, &held, wanted, span)?;
        if met {
            self.state.plane_mut(plane).declared = wanted.clone();
            if !matches!(wanted, Type::Union(_)) {
                self.state.set_type(plane, wanted.clone());
            }
            return Ok(());
        }
        if !matches!(held, Type::Union(_)) {
            return Err(self.uncastable(&held, wanted, span));
        }
        let live = self.resolve_union(plane, span)?;
        self.state.set_type(plane, live);
        self.retype(plane, wanted, span)
    }

    fn admitted(&mut self, plane: PlaneId, held: &Type, wanted: &Type, span: Span) -> Result<bool> {
        let held = held.members();
        let kept: Vec<Type> = wanted.members().into_iter().filter(|member| held.iter().any(|had| self.types_match(had, member))).collect();
        if kept.is_empty() {
            return Ok(false);
        }
        if held.iter().all(|had| kept.iter().any(|member| self.types_match(had, member))) {
            return Ok(true);
        }
        let tag = self.state.type_term(plane);
        let fits = Prop::or(kept.iter().map(|member| Prop::eq(tag.clone(), self.state.tag(member))));
        let narrowed = if kept.len() == 1 { kept[0].clone() } else { Type::Union(kept) };
        let name = self.state.plane(plane).name.clone();
        self.prove(&fits, span, &format!("`{name}` holds a `{}` here", self.program().type_name(&narrowed)))?;
        self.state.assume(fits);
        match narrowed {
            Type::Union(_) => self.state.plane_mut(plane).ty = narrowed,
            single => self.state.set_type(plane, single),
        }
        Ok(true)
    }

    fn established(&mut self, plane: PlaneId, held: &Type, wanted: &Type, span: Span) -> Result<bool> {
        let (below, above) = (self.types().unwrapped(held), self.types().unwrapped(wanted));
        let Some(meeting) = above.iter().position(|level| below.iter().any(|base| self.types_match(base, level))) else { return Ok(false) };
        for level in above[..meeting].iter().rev() {
            self.state.plane_mut(plane).declared = level.clone();
            self.state.set_type(plane, level.clone());
            self.establish(plane, span, "cast")?;
        }
        Ok(true)
    }

    fn repointed(&mut self, plane: PlaneId, held: &Type, wanted: &Type, span: Span) -> Result<bool> {
        let bare = |allocator: &Place| Type::Unique(Box::new(Type::Unit), allocator.clone());
        let (pointee, borrowed) = match (held, wanted) {
            (Type::Unique(_, from), Type::Unique(pointee, to)) if self.types_match(&bare(from), &bare(to)) => (pointee, false),
            (Type::Ref(from, _), Type::Ref(to, pointee)) if from == to => (pointee, true),
            _ => return Ok(false),
        };
        let target = self.deref_plane(plane, span)?;
        if borrowed {
            return self.reviewed(target, pointee, span);
        }
        self.retype(target, pointee, span).map(|()| true)
    }

    fn reviewed(&mut self, view: PlaneId, pointee: &Type, span: Span) -> Result<bool> {
        let seen = self.resolve_places(&self.state.plane(view).ty.clone(), self.owner_of(view));
        if !self.narrows(&seen, pointee) {
            return Ok(false);
        }
        self.retype(view, pointee, span).map(|()| true)
    }

    fn uncastable(&self, from: &Type, to: &Type, span: Span) -> Diagnostic {
        Diagnostic::new(span, format!("cannot cast `{}` to `{}`", self.program().type_name(from), self.program().type_name(to)))
    }

    fn narrows(&self, held: &Type, wanted: &Type) -> bool {
        matches!((held, wanted), (Type::ArrayHead { element: have, .. }, Type::ArrayHead { element: want, .. }) if self.within(want, have))
    }

    fn within(&self, inner: &Type, outer: &Type) -> bool {
        inner.members().iter().all(|member| outer.members().iter().any(|allowed| self.types_match(member, allowed)))
    }

    fn realigned(&mut self, array: PlaneId, held: &Type, wanted: &Type, span: Span) -> Result<bool> {
        let (Type::ArrayHead { element: have, length: from }, Type::ArrayHead { element: want, length: to }) = (held, wanted) else { return Ok(false) };
        let (narrows, widens) = (self.within(want, have), self.within(have, want));
        if !(narrows || widens) || !self.same_length(from, to, span)? {
            return Ok(false);
        }
        let (Content::Array { types, .. }, Some(length)) = (self.state.plane(array).content.clone(), self.array_length(array)) else { return Ok(false) };
        let i = self.state.symbols.borrow_mut().fresh("i");
        let within = Prop::and([Prop::Le(int(0), var(i)), Prop::Lt(var(i), length)]);
        let every = |ctx: &Self, element: &Type| Prop::forall(i, within.clone().implies(Prop::or(element.members().iter().map(|member| Prop::eq(select(types.clone(), var(i)), ctx.state.tag(member))))));
        if !widens {
            self.prove(&every(self, want), span, &format!("every element is a `{}`", self.program().type_name(want)))?;
        }
        if !narrows {
            self.state.assume(every(self, have));
            for element in self.state.elements_of(array) {
                self.state.plane_mut(element).dead = true;
            }
        }
        Ok(true)
    }
}

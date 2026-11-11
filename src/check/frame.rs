use crate::check::eval::Operand;
use crate::check::state::{self, Content, Link, PlaneId};
use crate::check::Ctx;
use crate::diagnostics::{Diagnostic, Result};
use crate::logic::term::{Prop, TermRef, store, select, var, variables};
use crate::model::decls::{FnDecl, Owner};

use crate::model::types::{FnId, Type};
use crate::source::Span;
use crate::syntax::ast::{self, Block, Expr, ExprKind, Pattern, RefKind, StmtKind, UnaryOp};
use std::collections::HashSet;

const INLINING_DEPTH: usize = 1;
const INLINING_LIMIT: usize = 32;

#[derive(Clone)]
pub enum Written {
    Plane(PlaneId),
    Reseat(PlaneId),
    Element(PlaneId, TermRef),
    Range(PlaneId, TermRef, Option<TermRef>),
}

impl Written {
    pub fn plane(&self) -> PlaneId {
        match self {
            Written::Plane(plane) | Written::Reseat(plane) | Written::Element(plane, _) | Written::Range(plane, ..) => *plane,
        }
    }
}

impl<'a> Ctx<'a> {
    pub fn callee_writes(&mut self, decl: &FnDecl, writable: &[PlaneId]) -> Result<Vec<Written>> {
        if !decl.modifies.is_empty() {
            return self.declared_writes(&decl.modifies);
        }
        let returns_mutable = matches!(decl.ret, Type::Ref(RefKind::Mutable, _)) && !decl.ensures.iter().any(|clause| alias_clause(clause).is_some());
        match &decl.body {
            ast::FnBody::Block(body) | ast::FnBody::Lemma(body) if !returns_mutable => Ok(self.body_writes(body)),
            _ => Ok(writable.iter().map(|plane| Written::Plane(*plane)).collect()),
        }
    }

    pub fn declared_writes(&mut self, modifies: &[Expr]) -> Result<Vec<Written>> {
        let pre_state = std::mem::replace(&mut self.pre_state, true);
        let in_proposition = std::mem::replace(&mut self.in_proposition, true);
        let mut writes = Vec::new();
        let outcome = (|| {
            for place in modifies {
                writes.push(self.declared_write(place)?);
            }
            Ok(())
        })();
        self.in_proposition = in_proposition;
        self.pre_state = pre_state;
        outcome.map(|()| writes)
    }

    fn declared_write(&mut self, place: &Expr) -> Result<Written> {
        match &place.kind {
            ExprKind::Index(base, index) => {
                let array = self.declared_array(base)?;
                let (index, _) = self.eval_value(index)?;
                Ok(Written::Element(array, index))
            }
            ExprKind::Slice { base, low, high } => {
                let array = self.declared_array(base)?;
                let (low, _) = self.eval_value(low)?;
                let high = match high {
                    Some(high) => Some(self.eval_value(high)?.0),
                    None => None,
                };
                Ok(Written::Range(array, low, high))
            }
            ExprKind::Plane(inner) => match self.eval(inner)? {
                Operand::Place(plane) if self.state.plane(plane).ty.members().iter().any(|m| matches!(m, Type::Unique(..))) => Ok(Written::Reseat(plane)),
                _ => Err(Diagnostic::new(place.span, "`plane(..)` in `modifies` needs a unique pointer")),
            },
            _ => match self.eval(place)? {
                Operand::Place(plane) | Operand::Ref(_, plane) => Ok(Written::Plane(plane)),
                _ => Err(Diagnostic::new(place.span, "`modifies` needs a place")),
            },
        }
    }

    fn declared_array(&mut self, base: &Expr) -> Result<PlaneId> {
        let plane = match self.eval(base)? {
            Operand::Place(plane) | Operand::Ref(_, plane) => plane,
            _ => return Err(Diagnostic::new(base.span, "`modifies` needs a place")),
        };
        let plane = self.auto_deref(plane, base.span)?;
        if !matches!(self.state.plane(plane).content, Content::Array { .. }) {
            return Err(Diagnostic::new(base.span, format!("`{}` is not an array", self.state.plane(plane).name)));
        }
        Ok(plane)
    }

    pub fn body_writes(&mut self, body: &Block) -> Vec<Written> {
        let mut targets = Vec::new();
        let mut aliases = Vec::new();
        collect_block(body, &mut targets, &mut aliases);
        let targets = distinct(targets);
        let in_proposition = std::mem::replace(&mut self.in_proposition, true);
        let expected = self.expected.take();
        let mut writes: Vec<Written> = Vec::new();
        let mut written: HashSet<TermRef> = HashSet::new();
        let mut pending: Vec<PlaneId> = Vec::new();
        let mut noted: HashSet<PlaneId> = HashSet::new();
        for target in &targets {
            for write in self.written_places(target, 0) {
                let indices: Vec<TermRef> = match &write {
                    Written::Element(_, index) => vec![index.clone()],
                    Written::Range(_, low, high) => std::iter::once(low.clone()).chain(high.clone()).collect(),
                    _ => Vec::new(),
                };
                if !indices.is_empty() {
                    for plane in pending.drain(..) {
                        let mut terms = Vec::new();
                        for owned in self.state.owned(plane) {
                            state::plane_terms(self.state.plane(owned), &mut terms);
                        }
                        let mut vars = Vec::new();
                        terms.iter().for_each(|t| variables(t, &mut vars));
                        written.extend(vars);
                    }
                }
                let depends = indices.iter().any(|index| {
                    let mut vars = Vec::new();
                    variables(index, &mut vars);
                    vars.iter().any(|v| written.contains(v))
                });
                let write = if depends { Written::Plane(write.plane()) } else { write };
                if noted.insert(write.plane()) {
                    pending.push(write.plane());
                }
                if !matches!(&write, Written::Plane(plane) if writes.iter().any(|w| matches!(w, Written::Plane(p) if p == plane))) {
                    writes.push(write);
                }
            }
        }
        self.expected = expected;
        self.in_proposition = in_proposition;
        writes
    }

    fn written_places(&mut self, target: &Expr, depth: usize) -> Vec<Written> {
        match &target.kind {
            ExprKind::MethodCall { receiver, method, args, .. } if contains_call(receiver) => {
                let Some((plane, ty)) = self.typed(receiver) else { return Vec::new() };
                let Some((id, ..)) = self.method_through(&ty, &method.name) else { return Vec::new() };
                let mut writes = Vec::new();
                if matches!(self.program().fn_decl(id).receiver, ast::Receiver::Mutable) {
                    writes.push(Written::Plane(plane));
                }
                writes.extend(self.argument_writes(args));
                writes
            }
            ExprKind::MethodCall { receiver, method, args, .. } => {
                let Some(plane) = self.place_plane(receiver) else { return Vec::new() };
                let Some((receiver_plane, id)) = self.method_target(plane, &method.name, target.span) else { return Vec::new() };
                let decl = self.program().fn_decl(id);
                if !decl.modifies.is_empty() {
                    return self.composed_writes(decl, Some(receiver), args);
                }
                if let Some(writes) = self.inlined_writes(decl, Some(receiver), args, depth) {
                    return writes;
                }
                let mut writes = Vec::new();
                if matches!(decl.receiver, ast::Receiver::Value | ast::Receiver::Mutable) {
                    writes.push(Written::Plane(receiver_plane));
                }
                writes.extend(self.argument_writes(args));
                writes
            }
            ExprKind::Call { callee, args } => {
                if let ExprKind::Path(path) = &callee.kind {
                    if path.segments.len() == 1 && matches!(path.segments[0].name.name.as_str(), "drop" | "swap_types" | "forget") {
                        return args.iter().filter_map(|a| self.place_plane(a).map(Written::Plane)).collect();
                    }
                }
                let decl = match self.eval(callee) {
                    Ok(Operand::Fn(callee)) if callee.id.0 < u32::MAX - 1000 => self.program().fn_decl(callee.id),
                    _ => return self.argument_writes(args),
                };
                if !decl.modifies.is_empty() {
                    return self.composed_writes(decl, None, args);
                }
                if let Some(writes) = self.inlined_writes(decl, None, args, depth) {
                    return writes;
                }
                self.argument_writes(args)
            }
            ExprKind::Index(base, index) => {
                if contains_call(base) {
                    return self.typed(base).map(|(plane, _)| Written::Plane(plane)).into_iter().collect();
                }
                let Some(array) = self.place_plane(base) else { return Vec::new() };
                let Ok(array) = self.auto_deref(array, base.span) else { return Vec::new() };
                if !matches!(self.state.plane(array).content, Content::Array { .. }) {
                    return Vec::new();
                }
                if contains_call(index) {
                    return vec![Written::Plane(array)];
                }
                match self.eval_value(index) {
                    Ok((index, _)) => vec![Written::Element(array, index)],
                    Err(_) => vec![Written::Plane(array)],
                }
            }
            ExprKind::Cast(inner, target_type) => {
                let Some((plane, ty)) = self.typed(inner) else { return Vec::new() };
                let ast::TypeKind::Path(path) = &target_type.kind else { return Vec::new() };
                let variant = path.segments.len() == 1 && self.types().variants(&pointee(ty)).is_some_and(|variants| variants.iter().any(|(v, _)| *v == path.segments[0].name.name));
                if variant && (contains_call(inner) || self.owned(plane)) { vec![Written::Plane(plane)] } else { Vec::new() }
            }
            _ => {
                if contains_call(target) {
                    return self.typed(target).map(|(plane, _)| Written::Plane(plane)).into_iter().collect();
                }
                self.place_plane(target).map(Written::Plane).into_iter().collect()
            }
        }
    }

    fn argument_writes(&mut self, args: &[Expr]) -> Vec<Written> {
        let mut writes = Vec::new();
        for arg in args {
            match &arg.kind {
                ExprKind::Unary(UnaryOp::Ref(RefKind::Mutable), inner) => {
                    if !contains_call(inner) {
                        writes.extend(self.place_plane(inner).map(Written::Plane));
                    }
                }
                _ if is_place(arg) && !contains_call(arg) => match self.eval(arg) {
                    Ok(Operand::Place(pointer)) if self.state.plane(pointer).ty.members().iter().any(|m| matches!(m, Type::Ref(RefKind::Mutable, _))) => {
                        writes.extend(self.state.target(pointer).map(Written::Plane));
                    }
                    _ => {}
                },
                _ => {}
            }
        }
        writes
    }

    fn inlined_writes(&mut self, decl: &FnDecl, receiver: Option<&Expr>, args: &[Expr], depth: usize) -> Option<Vec<Written>> {
        let aliasing = decl.ensures.iter().any(|clause| alias_clause(clause).is_some());
        let body = match &decl.body {
            ast::FnBody::Block(body) | ast::FnBody::Lemma(body) if depth < INLINING_DEPTH && (aliasing || !matches!(decl.ret, Type::Ref(RefKind::Mutable, _))) => body,
            _ => return None,
        };
        let mut substitutions: Vec<(String, Expr)> = decl.params.iter().zip(args).map(|(param, arg)| (param.name.clone(), arg.clone())).collect();
        let mut targets = Vec::new();
        let mut aliases = Vec::new();
        collect_block(body, &mut targets, &mut aliases);
        let mut locals = Vec::new();
        declared_names(body, &mut locals);
        substitutions.extend(locals.into_iter().map(|name| (name, hidden())));
        let instantiated = distinct(targets.iter().map(|target| instantiate(target, &substitutions, receiver)).collect());
        if instantiated.len() > INLINING_LIMIT {
            return None;
        }
        let mut writes = Vec::new();
        for target in &instantiated {
            writes.extend(self.written_places(target, depth + 1));
        }
        Some(writes)
    }

    fn composed_writes(&mut self, decl: &FnDecl, receiver: Option<&Expr>, args: &[Expr]) -> Vec<Written> {
        let substitutions: Vec<(String, Expr)> = decl.params.iter().zip(args).map(|(param, arg)| (param.name.clone(), arg.clone())).collect();
        let instantiated: Vec<Expr> = decl.modifies.iter().map(|place| instantiate(place, &substitutions, receiver)).collect();
        self.declared_writes(&instantiated).unwrap_or_default()
    }

    fn typed(&mut self, expr: &Expr) -> Option<(PlaneId, Type)> {
        if !contains_call(expr) {
            let plane = self.place_plane(expr)?;
            return Some((plane, self.state.plane(plane).ty.clone()));
        }
        match &expr.kind {
            ExprKind::MethodCall { receiver, method, args, .. } => {
                let (plane, ty) = self.typed(receiver)?;
                let (id, bindings, self_type) = self.method_through(&ty, &method.name)?;
                let decl = self.program().fn_decl(id);
                let ret = decl.ret.substitute_self(&self_type).substitute_params(&bindings);
                let substitutions: Vec<(String, Expr)> = decl.params.iter().zip(args).map(|(param, arg)| (param.name.clone(), arg.clone())).collect();
                let aliased = decl.ensures.iter().filter_map(alias_clause).map(|place| instantiate(place, &substitutions, Some(receiver))).find(|place| !contains_call(place));
                match aliased.and_then(|place| self.place_plane(&place)) {
                    Some(target) => Some((target, self.state.plane(target).ty.clone())),
                    None => Some((plane, ret)),
                }
            }
            ExprKind::Field(base, name) => {
                let (plane, ty) = self.typed(base)?;
                let fields = self.types().struct_fields(&self.representative(&pointee(ty)))?;
                fields.into_iter().find(|(field, ..)| *field == name.name).map(|(_, field_ty, _)| (plane, field_ty))
            }
            ExprKind::Unary(UnaryOp::Deref, inner) => self.typed(inner).map(|(plane, ty)| (plane, pointee(ty))),
            ExprKind::Index(base, _) => {
                let (plane, ty) = self.typed(base)?;
                match self.representative(&pointee(ty)) {
                    Type::ArrayHead { element, .. } => Some((plane, *element)),
                    _ => None,
                }
            }
            ExprKind::Cast(inner, target) => {
                let (plane, ty) = self.typed(inner)?;
                let ast::TypeKind::Path(path) = &target.kind else { return None };
                let variants = self.types().variants(&pointee(ty))?;
                variants.into_iter().find(|(v, _)| path.segments.len() == 1 && *v == path.segments[0].name.name).and_then(|(_, payload)| payload).map(|payload| (plane, payload))
            }
            _ => None,
        }
    }

    fn method_through(&mut self, ty: &Type, name: &str) -> Option<(FnId, Vec<(crate::model::types::ParamId, crate::model::types::GenericArg)>, Type)> {
        let mut current = ty.clone();
        loop {
            if let Some(found) = self.lookup_method(&current, name) {
                return Some(found);
            }
            let next = pointee(current.clone());
            if next == current {
                return None;
            }
            current = next;
        }
    }

    fn place_plane(&mut self, expr: &Expr) -> Option<PlaneId> {
        if contains_call(expr) {
            return None;
        }
        match self.eval(expr).ok()? {
            Operand::Place(plane) | Operand::Ref(_, plane) => Some(plane),
            _ => None,
        }
    }

    fn method_target(&mut self, plane: PlaneId, name: &str, span: Span) -> Option<(PlaneId, FnId)> {
        let mut current = plane;
        loop {
            let ty = self.state.plane(current).ty.clone();
            if let Some((id, _, _)) = self.lookup_method(&ty, name) {
                return Some((current, id));
            }
            current = self.deref_plane(current, span).ok()?;
        }
    }

    pub fn apply_writes(&mut self, writes: &[Written]) -> Result<()> {
        if crate::check::tracing() && !writes.is_empty() {
            let names: Vec<String> = writes.iter().map(|w| self.state.planes.get(&w.plane()).map(|p| p.name.clone()).unwrap_or_default()).collect();
            eprintln!("      writes: {}", names.join(", "));
        }
        let mut roots = Vec::new();
        let mut captured: Vec<(PlaneId, TermRef, TermRef)> = Vec::new();
        for write in writes {
            if let Written::Element(array, _) | Written::Range(array, ..) = write {
                if let Content::Array { values, types } = self.state.planes.get(array).map(|p| p.content.clone()).unwrap_or(Content::Moved) {
                    captured.push((*array, values, types));
                }
            }
        }
        let mut reseated: Vec<(PlaneId, PlaneId)> = Vec::new();
        for write in writes {
            match write {
                Written::Plane(plane) if self.state.planes.contains_key(plane) => {
                    for pointer in self.state.owned(*plane) {
                        if let Some(pair) = self.reseat(pointer, false) {
                            reseated.push(pair);
                        }
                    }
                    self.state.havoc(*plane);
                    self.refresh_element(*plane);
                }
                Written::Reseat(pointer) if self.state.planes.contains_key(pointer) => {
                    if let Some(pair) = self.reseat(*pointer, true) {
                        reseated.push(pair);
                    }
                    self.refresh_element(*pointer);
                }
                _ => continue,
            }
            let plane = write.plane();
            for root in [self.state.ancestors(plane).last().copied().unwrap_or(plane), plane] {
                if !roots.contains(&root) {
                    roots.push(root);
                }
            }
        }
        for write in writes {
            let (array, index, range) = match write {
                Written::Plane(_) | Written::Reseat(_) => continue,
                Written::Element(array, index) => (*array, Some(index.clone()), None),
                Written::Range(array, low, high) => (*array, None, Some((low.clone(), high.clone()))),
            };
            let plane = reseated.iter().find(|(old, _)| *old == array).map_or(array, |(_, fresh)| *fresh);
            if !self.state.planes.contains_key(&plane) {
                continue;
            }
            let (values, types) = match captured.iter().find(|(a, ..)| *a == array) {
                Some((_, values, types)) => (values.clone(), types.clone()),
                None => continue,
            };
            for element in self.state.elements_of(plane) {
                self.state.plane_mut(element).dead = true;
            }
            let name = self.state.plane(plane).name.clone();
            match (index, range) {
                (Some(index), _) => {
                    let value = self.fresh(&name);
                    let tag = self.fresh(&format!("typeof({name}[])"));
                    self.state.plane_mut(plane).content = Content::Array { values: store(values, index.clone(), value), types: store(types, index, tag) };
                }
                (None, Some((low, high))) => {
                    let fresh_values = self.fresh(&name);
                    let fresh_types = self.fresh(&format!("typeof({name}[])"));
                    let i = self.state.symbols.borrow_mut().fresh("i");
                    let position = var(i);
                    let mut outside = vec![Prop::Lt(position.clone(), low)];
                    outside.extend(high.map(|high| Prop::Le(high, position.clone())));
                    let kept = Prop::and([Prop::eq(select(fresh_values.clone(), position.clone()), select(values, position.clone())), Prop::eq(select(fresh_types.clone(), position.clone()), select(types, position))]);
                    self.state.assume(Prop::forall(i, Prop::or(outside).implies(kept)));
                    self.state.plane_mut(plane).content = Content::Array { values: fresh_values, types: fresh_types };
                }
                (None, None) => unreachable!(),
            }
            let root = self.state.ancestors(plane).last().copied().unwrap_or(plane);
            if !roots.contains(&root) {
                roots.push(root);
            }
        }
        for root in roots {
            self.assume_well_formed(root)?;
        }
        Ok(())
    }

    pub fn frame_of(&mut self, decl: &FnDecl) -> Result<Option<Vec<Written>>> {
        let own = if decl.modifies.is_empty() { None } else { Some(self.declared_writes(&decl.modifies)?) };
        let spec = self.spec_of(decl).filter(|spec| !spec.modifies.is_empty());
        let inherited = match spec {
            Some(spec) => Some(self.spec_writes(spec, decl)?),
            None => None,
        };
        match (own, inherited) {
            (Some(own), Some(inherited)) => {
                self.frame = Some(inherited);
                for write in &own {
                    if !self.covered(write, decl.span)? {
                        return Err(Diagnostic::new(decl.span, format!("`{}` declares a `modifies` that its trait does not allow", decl.name)));
                    }
                }
                Ok(Some(own))
            }
            (Some(own), None) => Ok(Some(own)),
            (None, inherited) => Ok(inherited),
        }
    }

    fn spec_of(&self, decl: &FnDecl) -> Option<&'a FnDecl> {
        let Some(Owner::Impl(imp)) = decl.owner else { return None };
        let (trait_id, _) = self.program().impl_decl(imp).trait_ref.as_ref()?;
        let trait_decl = self.program().trait_decl(*trait_id);
        trait_decl.methods.iter().map(|m| self.program().fn_decl(*m)).find(|spec| spec.name == decl.name)
    }

    fn spec_writes(&mut self, spec: &FnDecl, decl: &FnDecl) -> Result<Vec<Written>> {
        self.push_scope();
        for (declared, implemented) in spec.params.iter().zip(&decl.params) {
            if let Some(local) = self.lookup(&implemented.name) {
                self.bind(&declared.name, local);
            }
        }
        let writes = self.declared_writes(&spec.modifies);
        self.scopes.pop();
        writes
    }

    pub fn frame_check(&mut self, plane: PlaneId, span: Span) -> Result<()> {
        if self.frame.is_some() && !self.covered(&Written::Plane(plane), span)? {
            return Err(Diagnostic::new(span, format!("`{}` is written here, but `modifies` does not declare it", self.state.plane(plane).name)));
        }
        Ok(())
    }

    pub fn covered(&mut self, write: &Written, span: Span) -> Result<bool> {
        let Some(frame) = self.frame.clone() else { return Ok(true) };
        let base = write.plane();
        let mut chain = vec![base];
        chain.extend(self.state.ancestors(base));
        if !chain.iter().any(|plane| self.frame_roots.contains(plane)) {
            return Ok(true);
        }
        if frame.iter().any(|declared| matches!(declared, Written::Plane(plane) if chain.contains(plane))) {
            return Ok(true);
        }
        if let Written::Reseat(pointer) = write {
            return Ok(frame.iter().any(|declared| matches!(declared, Written::Reseat(p) if p == pointer)));
        }
        if let Written::Plane(plane) = write {
            if frame.iter().any(|declared| matches!(declared, Written::Reseat(p) if p == plane)) {
                let type_term = self.state.type_term(*plane);
                self.prove(&Prop::eq(type_term, self.state.tag(&Type::Null)), span, "the pointer holds nothing before it is replaced")?;
                return Ok(true);
            }
        }
        let selection = match write {
            Written::Plane(plane) => self.element_of(*plane).map(|(array, index)| Written::Element(array, index)),
            other => Some(other.clone()),
        };
        let Some(selection) = selection else { return Ok(false) };
        let goals: Vec<Prop> = frame
            .iter()
            .filter_map(|declared| match (&selection, declared) {
                (Written::Element(array, index), Written::Element(declared_array, declared_index)) if array == declared_array => Some(Prop::eq(index.clone(), declared_index.clone())),
                (Written::Element(array, index), Written::Range(declared_array, low, high)) if array == declared_array => {
                    let mut inside = vec![Prop::Le(low.clone(), index.clone())];
                    inside.extend(high.clone().map(|high| Prop::Lt(index.clone(), high)));
                    Some(Prop::and(inside))
                }
                (Written::Range(array, low, high), Written::Range(declared_array, declared_low, declared_high)) if array == declared_array => {
                    let within = Prop::Le(declared_low.clone(), low.clone());
                    match (high, declared_high) {
                        (_, None) => Some(within),
                        (Some(high), Some(declared_high)) => Some(Prop::and([within, Prop::Le(high.clone(), declared_high.clone())])),
                        (None, Some(_)) => None,
                    }
                }
                _ => None,
            })
            .collect();
        if goals.is_empty() {
            return Ok(false);
        }
        self.prove(&Prop::or(goals), span, "the write stays within the declared `modifies`").map(|()| true)
    }

    fn element_of(&self, plane: PlaneId) -> Option<(PlaneId, TermRef)> {
        let mut current = plane;
        loop {
            match self.state.plane(current).parent.clone() {
                Some((array, Link::Element(index))) => return Some((array, index)),
                Some((parent, _)) => current = parent,
                None => return None,
            }
        }
    }
}

fn distinct(targets: Vec<Expr>) -> Vec<Expr> {
    let mut seen: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for target in targets {
        let key = key(&target);
        if !seen.contains(&key) {
            seen.push(key);
            out.push(target);
        }
    }
    out
}

fn key(expr: &Expr) -> String {
    match &expr.kind {
        ExprKind::Path(path) => path.segments.iter().map(|s| s.name.name.clone()).collect::<Vec<_>>().join("::"),
        ExprKind::SelfValue => "self".to_owned(),
        ExprKind::Integer(value) => value.to_string(),
        ExprKind::Field(inner, name) => format!("{}.{}", key(inner), name.name),
        ExprKind::Index(inner, index) => format!("{}[{}]", key(inner), key(index)),
        ExprKind::Slice { base, low, high } => format!("{}[{}..{}]", key(base), key(low), high.as_ref().map(|h| key(h)).unwrap_or_default()),
        ExprKind::Unary(op, inner) => format!("{op:?}({})", key(inner)),
        ExprKind::Binary(op, a, b) => format!("({} {op:?} {})", key(a), key(b)),
        ExprKind::Cast(inner, _) => format!("({} as)", key(inner)),
        ExprKind::Old(inner) => format!("old({})", key(inner)),
        ExprKind::Plane(inner) => format!("plane({})", key(inner)),
        ExprKind::Call { callee, args } => format!("{}({})", key(callee), args.iter().map(key).collect::<Vec<_>>().join(",")),
        ExprKind::MethodCall { receiver, method, args, .. } => format!("{}.{}({})", key(receiver), method.name, args.iter().map(key).collect::<Vec<_>>().join(",")),
        other => format!("{:?}@{}", std::mem::discriminant(other), expr.span.start),
    }
}

pub fn alias_clause(clause: &Expr) -> Option<&Expr> {
    let ExprKind::Binary(ast::BinaryOp::Eq, left, right) = &clause.kind else { return None };
    let (ExprKind::Plane(a), ExprKind::Plane(b)) = (&left.kind, &right.kind) else { return None };
    let is_result = |e: &Expr| matches!(&e.kind, ExprKind::Path(path) if path.segments.len() == 1 && path.segments[0].name.name == "result");
    if is_result(a) { Some(b) } else if is_result(b) { Some(a) } else { None }
}

impl Ctx<'_> {
    pub fn alias_result(&mut self, result: PlaneId, place: &Expr, ret: &Type, span: Span) -> Result<()> {
        let target = match self.eval_place(place)? {
            Operand::Place(plane) | Operand::Ref(_, plane) => plane,
            _ => return Err(Diagnostic::new(place.span, "`plane(..)` needs a place")),
        };
        let Content::Pointer { address, .. } = self.state.plane(result).content.clone() else {
            return Err(Diagnostic::new(span, "`plane(result)` needs a reference result"));
        };
        if let Type::Ref(_, inner) = ret {
            let held = self.state.plane(target).ty.clone();
            if !self.types().same(&held, inner) && self.types().member_of(inner, &held) {
                self.state.plane_mut(target).declared = (**inner).clone();
                self.state.set_type(target, (**inner).clone());
            }
        }
        let plane = self.state.plane_mut(result);
        plane.content = Content::Pointer { address, target };
        plane.borrowed_from.clear();
        self.state.plane_mut(target).aliased = true;
        self.expand(target)?;
        self.assume_well_formed(target)
    }

    fn eval_place(&mut self, place: &Expr) -> Result<Operand> {
        let in_proposition = std::mem::replace(&mut self.in_proposition, true);
        let outcome = self.eval(place);
        self.in_proposition = in_proposition;
        outcome
    }

    pub fn check_alias(&mut self, result: PlaneId, place: &Expr, span: Span) -> Result<()> {
        let declared = match self.eval_place(place)? {
            Operand::Place(plane) | Operand::Ref(_, plane) => plane,
            _ => return Err(Diagnostic::new(place.span, "`plane(..)` needs a place")),
        };
        let Some(actual) = self.state.target(result) else { return Err(Diagnostic::new(span, "`plane(result)` needs a reference result")) };
        let mut chain = vec![actual];
        chain.extend(self.state.ancestors(actual));
        if chain.contains(&declared) {
            return Ok(());
        }
        if let (Some((array, index)), Some((declared_array, declared_index))) = (self.element_of(actual), self.element_of(declared)) {
            if array == declared_array {
                return self.prove(&Prop::eq(index, declared_index), span, "the result refers to the element `ensures plane(result)` names");
            }
        }
        Err(Diagnostic::new(span, format!("the result refers to `{}`, not the place `ensures plane(result)` names", self.state.plane(actual).name)))
    }
}

fn contains_call(expr: &Expr) -> bool {
    let mut found = false;
    crate::check::panics::walk_expr(expr, &mut |e| found |= matches!(e.kind, ExprKind::Call { .. } | ExprKind::MethodCall { .. }));
    found
}

fn hidden() -> Expr {
    let name = ast::Ident { name: "\u{0}".to_owned(), span: Span::new(crate::source::FileId(0), 0, 0) };
    Expr { span: Span::new(crate::source::FileId(0), 0, 0), kind: ExprKind::Path(ast::Path { segments: vec![ast::PathSegment { name, generics: Vec::new() }], span: Span::new(crate::source::FileId(0), 0, 0) }) }
}

fn declared_names(block: &Block, out: &mut Vec<String>) {
    for stmt in &block.stmts {
        match &stmt.kind {
            StmtKind::Let { pattern: Pattern::Binding(name), init, .. } => {
                out.push(name.name.clone());
                declared_in_expr(init, out);
            }
            StmtKind::Let { pattern: Pattern::Destructure(names), init, .. } => {
                out.extend(names.iter().map(|n| n.name.clone()));
                declared_in_expr(init, out);
            }
            StmtKind::While { condition, body } => {
                declared_in_expr(condition, out);
                declared_names(body, out);
            }
            StmtKind::Expr { expr, .. } | StmtKind::Return(Some(expr)) | StmtKind::Assign { value: expr, .. } => declared_in_expr(expr, out),
            _ => {}
        }
    }
    if let Some(tail) = &block.tail {
        declared_in_expr(tail, out);
    }
}

fn declared_in_expr(expr: &Expr, out: &mut Vec<String>) {
    crate::check::panics::walk_expr(expr, &mut |e| match &e.kind {
        ExprKind::Block(block) | ExprKind::Update { body: block, .. } => declared_names(block, out),
        ExprKind::If { then, .. } => declared_names(then, out),
        ExprKind::Match { arms, .. } => out.extend(arms.iter().filter_map(|arm| arm.binding.as_ref()).map(|b| b.name.clone())),
        _ => {}
    });
}

fn pointee(ty: Type) -> Type {
    match ty {
        Type::Ref(_, inner) | Type::Unique(inner, _) | Type::Shared(inner, _) => pointee(*inner),
        Type::Union(members) => members.into_iter().find(|m| matches!(m, Type::Ref(..) | Type::Unique(..) | Type::Shared(..))).map(pointee).unwrap_or(Type::Unit),
        other => other,
    }
}

fn collect_block(block: &Block, out: &mut Vec<Expr>, aliases: &mut Vec<(String, Expr, bool)>) {
    for stmt in &block.stmts {
        match &stmt.kind {
            StmtKind::Assign { target, value } => {
                out.push(rebase(target, aliases));
                collect_expr(target, out, aliases);
                collect_expr(value, out, aliases);
            }
            StmtKind::Let { pattern, init, ideal: false, .. } => {
                collect_expr(init, out, aliases);
                match pattern {
                    Pattern::Binding(name) => {
                        aliases.retain(|(alias, ..)| alias != &name.name);
                        if is_place(init) || matches!(init.kind, ExprKind::MethodCall { .. } | ExprKind::Call { .. }) {
                            aliases.push((name.name.clone(), rebase(init, aliases), false));
                        }
                    }
                    Pattern::Destructure(_) if is_place(init) => out.push(rebase(init, aliases)),
                    Pattern::Destructure(_) => {}
                }
            }
            StmtKind::Let { init, .. } => collect_expr(init, out, aliases),
            StmtKind::While { condition, body } => {
                collect_expr(condition, out, aliases);
                let start = out.len();
                collect_block(body, out, aliases);
                let repeated: Vec<Expr> = out[start..].to_vec();
                out.extend(repeated);
            }
            StmtKind::Expr { expr, .. } | StmtKind::Return(Some(expr)) => collect_expr(expr, out, aliases),
            StmtKind::Return(None) | StmtKind::Break | StmtKind::Continue | StmtKind::Fact(_) | StmtKind::Prop { .. } => {}
        }
    }
    if let Some(tail) = &block.tail {
        collect_expr(tail, out, aliases);
    }
}

fn collect_expr(expr: &Expr, out: &mut Vec<Expr>, aliases: &mut Vec<(String, Expr, bool)>) {
    match &expr.kind {
        ExprKind::MethodCall { receiver, args, .. } => {
            out.push(rebase(expr, aliases));
            collect_expr(receiver, out, aliases);
            args.iter().for_each(|a| collect_expr(a, out, aliases));
        }
        ExprKind::Call { args, .. } => {
            out.push(rebase(expr, aliases));
            args.iter().for_each(|a| collect_expr(a, out, aliases));
        }
        ExprKind::Cast(inner, _) => {
            out.push(rebase(expr, aliases));
            collect_expr(inner, out, aliases);
        }
        ExprKind::Unary(UnaryOp::Ref(_), inner) => match &inner.kind {
            ExprKind::Cast(subject, _) => collect_expr(subject, out, aliases),
            _ => collect_expr(inner, out, aliases),
        },
        ExprKind::Block(block) | ExprKind::Update { body: block, .. } => collect_block(block, out, aliases),
        ExprKind::If { condition, then, otherwise } => {
            collect_expr(condition, out, aliases);
            collect_block(then, out, aliases);
            if let Some(otherwise) = otherwise {
                collect_expr(otherwise, out, aliases);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            if let Some(variant) = arms.iter().find(|arm| arm.binding.is_some()).and_then(|arm| arm.variant.as_ref()) {
                let target = ast::TypeExpr { span: variant.span, kind: ast::TypeKind::Path(ast::Path { segments: vec![ast::PathSegment { name: variant.clone(), generics: Vec::new() }], span: variant.span }) };
                out.push(Expr { span: expr.span, kind: ExprKind::Cast(Box::new(rebase(scrutinee, aliases)), target) });
            }
            collect_expr(scrutinee, out, aliases);
            arms.iter().for_each(|arm| collect_expr(&arm.body, out, aliases));
        }
        ExprKind::Binary(_, a, b) | ExprKind::Index(a, b) => {
            collect_expr(a, out, aliases);
            collect_expr(b, out, aliases);
        }
        ExprKind::Unary(_, inner) | ExprKind::Field(inner, _) => collect_expr(inner, out, aliases),
        ExprKind::StructLit { fields, .. } => fields.iter().for_each(|(_, e)| collect_expr(e, out, aliases)),
        _ => {}
    }
}

fn is_place(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Path(path) => path.segments.len() == 1,
        ExprKind::SelfValue => true,
        ExprKind::Field(inner, _) | ExprKind::Index(inner, _) | ExprKind::Unary(UnaryOp::Deref | UnaryOp::Ref(_), inner) | ExprKind::Cast(inner, _) => is_place(inner),
        _ => false,
    }
}

fn rebase(expr: &Expr, aliases: &[(String, Expr, bool)]) -> Expr {
    rebased(expr, aliases).0
}

fn rebased(expr: &Expr, aliases: &[(String, Expr, bool)]) -> (Expr, bool) {
    let through = |inner: &Expr, wrap: &dyn Fn(Expr) -> ExprKind| {
        let (inner, whole) = rebased(inner, aliases);
        if whole { (inner, true) } else { (Expr { span: expr.span, kind: wrap(inner) }, false) }
    };
    match &expr.kind {
        ExprKind::Path(path) if path.segments.len() == 1 => match aliases.iter().rev().find(|(alias, ..)| *alias == path.segments[0].name.name) {
            Some((_, target, whole)) => (target.clone(), *whole),
            None => (expr.clone(), false),
        },
        ExprKind::Field(inner, name) => through(inner, &|e| ExprKind::Field(Box::new(e), name.clone())),
        ExprKind::Index(inner, index) => through(inner, &|e| ExprKind::Index(Box::new(e), Box::new(rebase(index, aliases)))),
        ExprKind::Unary(op, inner) => through(inner, &|e| ExprKind::Unary(*op, Box::new(e))),
        ExprKind::Cast(inner, ty) => through(inner, &|e| ExprKind::Cast(Box::new(e), ty.clone())),
        ExprKind::MethodCall { receiver, method, generics, args } => {
            through(receiver, &|e| ExprKind::MethodCall { receiver: Box::new(e), method: method.clone(), generics: generics.clone(), args: args.iter().map(|a| rebase(a, aliases)).collect() })
        }
        ExprKind::Call { callee, args } => (Expr { span: expr.span, kind: ExprKind::Call { callee: callee.clone(), args: args.iter().map(|a| rebase(a, aliases)).collect() } }, false),
        _ => (expr.clone(), false),
    }
}

fn instantiate(expr: &Expr, substitutions: &[(String, Expr)], receiver: Option<&Expr>) -> Expr {
    let again = |e: &Expr| Box::new(instantiate(e, substitutions, receiver));
    let kind = match &expr.kind {
        ExprKind::Path(path) if path.segments.len() == 1 => match substitutions.iter().find(|(name, _)| *name == path.segments[0].name.name) {
            Some((_, replacement)) => return replacement.clone(),
            None => return expr.clone(),
        },
        ExprKind::SelfValue => match receiver {
            Some(receiver) => return receiver.clone(),
            None => return expr.clone(),
        },
        ExprKind::Field(inner, name) => ExprKind::Field(again(inner), name.clone()),
        ExprKind::Index(inner, index) => ExprKind::Index(again(inner), again(index)),
        ExprKind::Slice { base, low, high } => ExprKind::Slice { base: again(base), low: again(low), high: high.as_ref().map(|h| again(h)) },
        ExprKind::Unary(op, inner) => ExprKind::Unary(*op, again(inner)),
        ExprKind::Binary(op, a, b) => ExprKind::Binary(*op, again(a), again(b)),
        ExprKind::Cast(inner, ty) => ExprKind::Cast(again(inner), ty.clone()),
        ExprKind::Old(inner) => ExprKind::Old(again(inner)),
        ExprKind::Plane(inner) => ExprKind::Plane(again(inner)),
        ExprKind::Call { callee, args } => ExprKind::Call { callee: callee.clone(), args: args.iter().map(|a| instantiate(a, substitutions, receiver)).collect() },
        ExprKind::MethodCall { receiver: inner, method, generics, args } => {
            ExprKind::MethodCall { receiver: again(inner), method: method.clone(), generics: generics.clone(), args: args.iter().map(|a| instantiate(a, substitutions, receiver)).collect() }
        }
        _ => return expr.clone(),
    };
    Expr { span: expr.span, kind }
}

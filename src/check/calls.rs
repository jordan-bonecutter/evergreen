use crate::check::eval::{Callee, Operand};
use crate::check::state::{Content, Link, PlaneId};
use crate::check::{Ctx, Local};
use crate::diagnostics::{Diagnostic, Result};
use crate::logic::term::{int, store, Prop};
use crate::model::decls::*;
use crate::model::resolve::scope::GenericInScope;
use crate::model::types::*;
use crate::source::Span;
use crate::syntax::ast::{self, Expr, RefKind};

pub const BUILTIN_DROP: FnId = FnId(u32::MAX - Builtin::Drop as u32);
pub const BUILTIN_PANIC: FnId = FnId(u32::MAX - Builtin::Panic as u32);
pub const BUILTIN_FORGET: FnId = FnId(u32::MAX - Builtin::Forget as u32);
pub const BUILTIN_SWAP_TYPES: FnId = FnId(u32::MAX - Builtin::SwapTypes as u32);
pub const BUILTIN_SHARE_COUNT: FnId = FnId(u32::MAX - Builtin::ShareCount as u32);
pub const BUILTIN_SIZE_OF: FnId = FnId(u32::MAX - Builtin::SizeOf as u32);
pub const BUILTIN_INTEGER_FROM: FnId = FnId(u32::MAX - 100);
pub const BUILTIN_UNINIT: FnId = FnId(u32::MAX - 101);

impl Ctx<'_> {
    pub fn call_operand(&mut self, callee: Operand, args: &[Expr], span: Span) -> Result<Operand> {
        let expected = self.expected.take();
        match callee {
            Operand::Fn(callee) if callee.id.0 > u32::MAX - 1000 => self.builtin_call(callee, args, span),
            Operand::Fn(callee) if self.specifying() => Err(Diagnostic::new(span, format!("a proposition cannot call `{}`; functions are not evaluated inside propositions, so declare a `prop` instead", self.program().fn_decl(callee.id).name))),
            Operand::Fn(callee) => self.call(callee, args, expected, span),
            Operand::Variant(ty, variant) => self.construct_variant(ty, &variant, args, expected, span),
            Operand::Type(ty) => self.construct_alias(ty, args, span),
            Operand::Prop(id) if self.in_proposition || self.measure.is_some() => {
                let prop = self.expand_prop(id, args, span)?;
                Ok(self.materialize_prop(prop, span))
            }
            Operand::Prop(_) => Err(Diagnostic::new(span, "a proposition can only be used inside a proposition")),
            _ => Err(Diagnostic::new(span, "this expression is not callable")),
        }
    }

    pub fn method_call(&mut self, receiver: Operand, method: &ast::Ident, generics: &[ast::GenericArg], args: &[Expr], span: Span) -> Result<Operand> {
        let plane = match receiver {
            Operand::Type(ty) => {
                let segment = ast::PathSegment { name: method.clone(), generics: generics.to_vec() };
                let callee = self.associated(ty, &[segment], span)?;
                return self.call_operand(callee, args, span);
            }
            Operand::Place(plane) | Operand::Ref(_, plane) => plane,
            _ => return Err(Diagnostic::new(span, "method calls need a place receiver")),
        };
        let mut current = plane;
        loop {
            self.known_shape(current, span)?;
            let ty = self.state.plane(current).ty.clone();
            if let Some((id, bindings, self_type)) = self.lookup_method(&ty, &method.name) {
                let callee = Callee { id, bindings, receiver: Some(current), self_type: Some(self_type), explicit: generics.to_vec() };
                return self.call(callee, args, None, span);
            }
            let pointer_like = matches!(ty, Type::Ref(..) | Type::Unique(..) | Type::Shared(..)) || matches!(&ty, Type::Union(m) if m.iter().any(|m| matches!(m, Type::Ref(..) | Type::Unique(..) | Type::Shared(..))));
            if !pointer_like {
                return Err(Diagnostic::new(method.span, format!("no method `{}` on `{}`", method.name, self.program().type_name(&ty))));
            }
            current = self.deref_plane(current, span)?;
        }
    }

    pub fn lookup_method(&self, ty: &Type, name: &str) -> Option<(FnId, Vec<(ParamId, GenericArg)>, Type)> {
        match ty {
            Type::Named(id, _) | Type::Machine(id) => {
                for (_, imp) in self.program().impls_of(*id) {
                    let mut bindings = Vec::new();
                    if !self.types().unify(&imp.target, ty, &mut bindings) {
                        continue;
                    }
                    if let Some(method) = imp.methods.iter().copied().find(|m| self.program().fn_decl(*m).name == name) {
                        return Some((method, bindings, ty.clone()));
                    }
                }
                None
            }
            Type::Param(id) => self.param_bounds(*id).into_iter().find_map(|bound| match bound {
                Bound::Trait(trait_id, _) => {
                    self.program().trait_decl(trait_id).methods.iter().copied().find(|m| self.program().fn_decl(*m).name == name).map(|m| (m, Vec::new(), ty.clone()))
                }
                Bound::Tag(_) => None,
            }),
            _ => None,
        }
    }

    fn call(&mut self, callee: Callee, args: &[Expr], expected: Option<Type>, span: Span) -> Result<Operand> {
        let decl = self.program().fn_decl(callee.id);
        if decl.params.len() != args.len() {
            return Err(Diagnostic::new(span, format!("`{}` takes {} arguments, {} supplied", decl.name, decl.params.len(), args.len())));
        }
        if decl.receiver != ast::Receiver::None && callee.receiver.is_none() {
            return Err(Diagnostic::new(span, format!("`{}` is a method and needs a receiver", decl.name)));
        }
        let lemma = matches!(decl.body, ast::FnBody::Lemma(_));
        let operands: Vec<Operand> = match lemma {
            true => self.in_ghost(|ctx| args.iter().map(|a| ctx.eval(a)).collect::<Result<_>>())?,
            false => args.iter().map(|a| self.eval(a)).collect::<Result<_>>()?,
        };
        let mut origins: Vec<PlaneId> = Vec::new();
        if let Some(receiver) = callee.receiver {
            if decl.receiver == ast::Receiver::Value { origins.extend(self.pointees_within(receiver)) } else { origins.push(receiver) }
        }
        for operand in &operands {
            match operand {
                Operand::Ref(_, target) => origins.push(*target),
                Operand::Place(source) if matches!(self.state.plane(*source).ty, Type::Ref(..)) => origins.extend(self.state.target(*source)),
                Operand::Place(source) => origins.extend(self.pointees_within(*source)),
                _ => {}
            }
        }
        if let (Some(measure), true) = (self.measure.clone(), callee.id == self.function) {
            let (argument, _) = self.read(operands[0].clone(), span)?;
            self.prove(&Prop::and([Prop::Le(int(0), argument.clone()), Prop::Lt(argument, measure)]), span, "the induction measure decreases and stays nonnegative")?;
        }
        let mut bindings = callee.bindings.clone();
        let (outer_generics, owner_module) = match decl.owner {
            Some(Owner::Impl(imp)) => (self.program().impl_decl(imp).generics.clone(), self.program().impl_decl(imp).module),
            Some(Owner::Trait(t)) => (self.program().trait_decl(t).generics.clone(), self.program().trait_decl(t).module),
            None => (Vec::new(), decl.module),
        };
        let self_type = callee.self_type.clone();
        for (param, explicit) in decl.generics.iter().zip(callee.explicit.iter()) {
            if let ast::GenericValue::Type(ty) = &explicit.value {
                let ty = self.lower_type(ty)?;
                bindings.push((param.id, GenericArg::Type(ty)));
            }
        }
        let placeholders = self_type.as_ref().map(|t| self.types().placeholders_of(t)).unwrap_or_default();
        if let Some(expected) = expected {
            let ret = match &self_type {
                Some(self_type) => decl.ret.substitute_self(self_type),
                None => decl.ret.clone(),
            };
            self.types().unify_infer(&ret, &expected, &mut bindings, &placeholders);
        }
        for (param, operand) in decl.params.iter().zip(&operands) {
            let actual = self.operand_type(operand);
            let pattern = match &self_type {
                Some(self_type) => param.ty.substitute_self(self_type),
                None => param.ty.clone(),
            };
            self.types().unify_infer(&pattern, &actual, &mut bindings, &placeholders);
        }
        for param in &decl.generics {
            if !bindings.iter().any(|(p, _)| *p == param.id) {
                return Err(Diagnostic::new(span, format!("cannot infer generic parameter `{}` of `{}`", param.name, decl.name)));
            }
        }
        let default_integer = self.machine_named("usize");
        for (_, arg) in bindings.iter_mut() {
            if matches!(arg, GenericArg::Type(Type::Integer)) {
                *arg = GenericArg::Type(default_integer.clone());
            }
        }
        let self_type = self_type.map(|t| t.substitute_params(&bindings));
        if let Some(Type::Named(id, args)) = &self_type {
            let own: Vec<ParamId> = self.program().type_decl(*id).generics.iter().map(|g| g.id).collect();
            if args.iter().any(|a| matches!(a, GenericArg::Type(Type::Param(p)) if own.contains(p))) {
                return Err(Diagnostic::new(span, format!("cannot infer the generic arguments of `{}`", self.program().type_name(self_type.as_ref().unwrap()))));
            }
        }
        let substitute = |ty: &Type| -> Type {
            let ty = match &self_type {
                Some(self_type) => ty.substitute_self(self_type),
                None => ty.clone(),
            };
            ty.substitute_params(&bindings)
        };
        let mut callee_scope: Vec<(String, Local)> = Vec::new();
        let mut writable: Vec<PlaneId> = Vec::new();
        let mut consumed: Vec<PlaneId> = Vec::new();
        if let Some(receiver) = callee.receiver {
            match decl.receiver {
                ast::Receiver::Mutable | ast::Receiver::Value if !self.state.plane(receiver).writable => {
                    return Err(Diagnostic::new(span, format!("`{}` requires a writable receiver, but `{}` is not writable here", decl.name, self.state.plane(receiver).name)));
                }
                ast::Receiver::Mutable => writable.push(receiver),
                ast::Receiver::Value => consumed.push(receiver),
                _ => {}
            }
        }
        let mut narrowing: Vec<(PlaneId, Type, Type)> = Vec::new();
        for (param, operand) in decl.params.iter().zip(operands) {
            let expected = substitute(&param.ty);
            let plane = match (&expected, operand) {
                (Type::Ref(kind, inner), Operand::Ref(given, target)) => {
                    if *kind == RefKind::Mutable && given != RefKind::Mutable {
                        return Err(Diagnostic::new(span, format!("`{}` needs `&mut` for parameter `{}`", decl.name, param.name)));
                    }
                    if *kind == RefKind::Mutable && !self.state.plane(target).writable {
                        return Err(Diagnostic::new(span, format!("`{}` is not writable, so it cannot be passed as `&mut`", self.state.plane(target).name)));
                    }
                    let actual = self.resolve_places(&self.state.plane(target).ty.clone(), self.owner_of(target));
                    narrowing.push((target, actual, (**inner).clone()));
                    if *kind == RefKind::Mutable {
                        writable.push(target);
                    }
                    let address = self.fresh(&format!("&{}", self.state.plane(target).name));
                    self.state.add_plane(&param.name, expected.clone(), Content::Pointer { address, target }, None)
                }
                (Type::Ref(kind, inner), Operand::Place(source)) if matches!(self.state.plane(source).ty, Type::Ref(..)) => {
                    let target = self.state.target(source).expect("reference target");
                    let actual = self.resolve_places(&self.state.plane(target).ty.clone(), self.owner_of(target));
                    narrowing.push((target, actual, (**inner).clone()));
                    if *kind == RefKind::Mutable {
                        let given = match self.state.plane(source).ty {
                            Type::Ref(given, _) => given,
                            _ => RefKind::Const,
                        };
                        let upgradable = given == RefKind::Perfect && self.state.plane(target).writable;
                        if given != RefKind::Mutable && !upgradable {
                            return Err(Diagnostic::new(span, format!("`{}` needs `&mut` for parameter `{}`", decl.name, param.name)));
                        }
                        writable.push(target);
                    }
                    self.copy_plane(source, &param.name, None, None)
                }
                (Type::Ref(..), _) => return Err(Diagnostic::new(span, format!("parameter `{}` of `{}` needs a reference", param.name, decl.name))),
                (expected, operand) => {
                    let expected = expected.clone();
                    let resolved = self.resolve_places(&expected, callee.receiver);
                    self.bind_value_resolved(&param.name, operand, &expected, &resolved, span)?
                }
            };
            callee_scope.push((param.name.clone(), Local::Plane(plane)));
        }
        let generics: Vec<GenericInScope> = outer_generics.iter().chain(decl.generics.iter()).map(|g| GenericInScope { name: g.name.clone(), id: g.id, kind: g.kind.clone() }).collect();
        let saved = self.enter_callee(owner_module, generics, bindings.clone(), self_type.clone(), callee.receiver, callee_scope);
        let executing = std::mem::replace(&mut self.executing, false);
        let views: Vec<(PlaneId, Type, Type)> = narrowing.iter().map(|(target, ..)| (*target, self.state.plane(*target).declared.clone(), self.state.plane(*target).ty.clone())).collect();
        let requires = decl.requires.clone();
        let outcome = (|| -> Result<Operand> {
            for (target, actual, inner) in &narrowing {
                let resolved = self.resolve_places(inner, callee.receiver);
                self.narrow_resolved(*target, actual, &resolved, inner, span)?;
            }
            for clause in &requires {
                let prop = self.eval_prop(clause)?;
                self.prove(&prop, span, &format!("precondition of `{}`", decl.name)).map_err(|d| d.note_at(clause.span, "required here"))?;
            }
            let snapshot = self.state.clone();
            let writes = self.callee_writes(callee.id, &writable)?;
            self.note(&writes);
            for guarded in &writes {
                if !self.covered(&guarded.write, &guarded.when, span)? {
                    return Err(Diagnostic::new(span, format!("`{}` writes `{}`, which `modifies` does not declare", decl.name, self.state.plane(guarded.write.plane()).name)));
                }
            }
            self.apply_guarded(&writes)?;
            let ret = substitute(&decl.ret);
            let result = self.materialize(&format!("{}(..)", decl.name), &ret, None);
            self.resolve_subtree(result, callee.receiver);
            if mentions_ref(&ret) {
                self.state.plane_mut(result).borrowed_from = origins.clone();
            }
            self.assume_well_formed(result)?;
            self.result = Some(result);
            self.old = Some(snapshot);
            let callee_panics = if decl.ensures.is_empty() {
                if self.checker.may_panic[callee.id.0 as usize] { Prop::True } else { Prop::False }
            } else {
                self.panic_allowance(&decl.ensures, writable.iter().copied().chain([result]).collect())?
            };
            self.prove_panic_allowed(callee_panics, &decl.name, span)?;
            for place in decl.ensures.iter().filter_map(crate::check::frame::alias_clause) {
                self.alias_result(result, place, &ret, span)?;
            }
            for clause in &decl.ensures {
                let prop = self.eval_prop(clause)?;
                self.state.assume(prop);
            }
            self.old = None;
            self.result = None;
            Ok(match ret {
                Type::Never => Operand::Never,
                Type::Unit => Operand::Unit,
                _ => Operand::Place(result),
            })
        })();
        self.leave_callee(saved);
        self.executing = executing;
        for (plane, declared, ty) in views {
            if matches!(ty, Type::ArrayHead { .. }) && self.state.planes.contains_key(&plane) {
                self.state.plane_mut(plane).declared = declared;
                self.state.set_type(plane, ty);
            }
        }
        for plane in consumed {
            self.mark_moved(plane, span)?;
        }
        outcome
    }

    fn bind_value_resolved(&mut self, name: &str, operand: Operand, expected: &Type, resolved: &Type, span: Span) -> Result<PlaneId> {
        if self.align_reference(&operand, resolved, span)? {
            return self.bind_value(name, operand, resolved, span);
        }
        match &operand {
            Operand::Place(source) => {
                let source_type = self.state.plane(*source).ty.clone();
                let source_resolved = self.resolve_places(&source_type, self.owner_of(*source));
                if self.types_match(&source_resolved, resolved) || self.types().same(&source_type, expected) {
                    return self.bind_value(name, operand, &source_type, span);
                }
                if self.types().member_of(&source_resolved, resolved) {
                    return self.bind_value(name, operand, &source_type, span);
                }
                if source_resolved.members().iter().any(|m| self.types_match(m, resolved)) {
                    self.narrow(*source, resolved, span)?;
                    let owner = self.owner_of(*source);
                    let members = self.state.plane(*source).ty.members();
                    let mut narrowed = source_type.clone();
                    for member in members {
                        let member_resolved = self.resolve_places(&member, owner);
                        if self.types_match(&member_resolved, resolved) {
                            narrowed = member;
                            break;
                        }
                    }
                    self.state.set_type(*source, narrowed.clone());
                    return self.bind_value(name, operand, &narrowed, span);
                }
                let base = self.representative(&source_resolved);
                if base != source_resolved && self.types_match(&base, resolved) {
                    return self.bind_value(name, operand, &source_type, span);
                }
                if matches!(resolved, Type::Integer) && self.types().is_integral(&source_resolved) {
                    return self.bind_value(name, operand, &source_type, span);
                }
                Err(Diagnostic::new(span, format!("expected `{}`, found `{}`", self.program().type_name(resolved), self.program().type_name(&source_resolved))))
            }
            _ => self.bind_value(name, operand, expected, span),
        }
    }

    pub fn owner_of(&self, plane: PlaneId) -> Option<PlaneId> {
        match self.state.plane(plane).parent.clone() {
            Some((parent, Link::Field(_))) => Some(parent),
            Some((parent, Link::Deref)) => self.owner_of(parent),
            Some((parent, Link::Element(_))) => self.owner_of(parent),
            None => self.self_plane,
        }
    }

    pub fn operand_type(&mut self, operand: &Operand) -> Type {
        match operand {
            Operand::Place(plane) => self.resolve_places(&self.state.plane(*plane).ty.clone(), self.owner_of(*plane)),
            Operand::Value(_, ty) => ty.clone(),
            Operand::Ref(kind, plane) => Type::Ref(*kind, Box::new(self.state.plane(*plane).ty.clone())),
            Operand::Unit => Type::Unit,
            Operand::Never => Type::Never,
            _ => Type::Unit,
        }
    }

    pub fn enter_callee(
        &mut self,
        module: crate::program::loader::ModuleId,
        generics: Vec<GenericInScope>,
        bindings: Vec<(ParamId, GenericArg)>,
        self_type: Option<Type>,
        self_plane: Option<PlaneId>,
        scope: Vec<(String, Local)>,
    ) -> SavedContext {
        SavedContext {
            module: std::mem::replace(&mut self.module, module),
            generics: std::mem::replace(&mut self.generics, generics),
            bindings: std::mem::replace(&mut self.bindings, bindings),
            self_type: std::mem::replace(&mut self.self_type, self_type),
            self_plane: std::mem::replace(&mut self.self_plane, self_plane),
            scopes: std::mem::replace(&mut self.scopes, vec![scope]),
            result: self.result.take(),
            old: self.old.take(),
            ghost: std::mem::replace(&mut self.ghost, true),
        }
    }

    pub fn leave_callee(&mut self, saved: SavedContext) {
        self.module = saved.module;
        self.generics = saved.generics;
        self.bindings = saved.bindings;
        self.self_type = saved.self_type;
        self.self_plane = saved.self_plane;
        self.scopes = saved.scopes;
        self.result = saved.result;
        self.old = saved.old;
        self.ghost = saved.ghost;
    }
}

impl Ctx<'_> {
    fn pointees_within(&self, plane: PlaneId) -> Vec<PlaneId> {
        self.state.fields(plane).into_iter().filter_map(|p| self.state.target(p)).collect()
    }
}

fn mentions_ref(ty: &Type) -> bool {
    match ty {
        Type::Ref(..) => true,
        Type::Named(_, args) => args.iter().any(|a| matches!(a, GenericArg::Type(t) if mentions_ref(t))),
        Type::Union(members) => members.iter().any(mentions_ref),
        Type::Shape(inner) | Type::Unique(inner, _) | Type::Shared(inner, _) => mentions_ref(inner),
        Type::ArrayHead { element, .. } => mentions_ref(element),
        _ => false,
    }
}

pub struct SavedContext {
    module: crate::program::loader::ModuleId,
    generics: Vec<GenericInScope>,
    bindings: Vec<(ParamId, GenericArg)>,
    self_type: Option<Type>,
    self_plane: Option<PlaneId>,
    scopes: Vec<Vec<(String, Local)>>,
    result: Option<PlaneId>,
    old: Option<crate::check::state::State>,
    ghost: bool,
}

impl Ctx<'_> {
    fn prove_panic_allowed(&self, callee_panics: Prop, callee: &str, span: Span) -> Result<()> {
        if self.allowed_panic == Prop::True {
            return Ok(());
        }
        self.prove(&callee_panics.implies(self.allowed_panic.clone()), span, &format!("`{callee}` may panic here, but this function's `ensures` does not allow a panic"))
    }

    fn builtin_call(&mut self, callee: Callee, args: &[Expr], span: Span) -> Result<Operand> {
        match callee.id {
            BUILTIN_PANIC => {
                self.prove_panic_allowed(Prop::True, "panic", span)?;
                Ok(Operand::Never)
            }
            BUILTIN_DROP => {
                let [arg] = args else { return Err(Diagnostic::new(span, "`drop` takes one argument")) };
                let drops_may_panic = self.program().fns.iter().zip(&self.checker.may_panic).any(|(decl, may)| *may && decl.name == "drop");
                self.prove_panic_allowed(if drops_may_panic { Prop::True } else { Prop::False }, "drop", span)?;
                let Operand::Place(plane) = self.eval(arg)? else { return Err(Diagnostic::new(span, "`drop` needs a place")) };
                let ty = self.resolve_union(plane, span)?;
                self.state.set_type(plane, ty.clone());
                if !self.types().droppable(&ty) {
                    return Err(Diagnostic::new(span, format!("values of type `{}` cannot be dropped implicitly", self.program().type_name(&ty))));
                }
                self.consume(plane, span)?;
                self.kill(plane, true);
                if let Some((parent, Link::Element(_))) = self.state.plane(plane).parent.clone() {
                    self.after_write(parent, span)?;
                }
                Ok(Operand::Unit)
            }
            BUILTIN_FORGET => {
                let [arg] = args else { return Err(Diagnostic::new(span, "`forget` takes one argument")) };
                let Operand::Place(plane) = self.eval(arg)? else { return Err(Diagnostic::new(span, "`forget` needs a place")) };
                let Type::Shared(..) = self.state.plane(plane).ty else {
                    return Err(Diagnostic::new(span, "`forget` applies to shared pointers"));
                };
                self.release_shared(plane, span)?;
                Ok(Operand::Unit)
            }
            BUILTIN_SWAP_TYPES => {
                let [first, second] = args else { return Err(Diagnostic::new(span, "`swap_types` takes two arguments")) };
                let Operand::Place(a) = self.eval(first)? else { return Err(Diagnostic::new(span, "`swap_types` needs places")) };
                let Operand::Place(b) = self.eval(second)? else { return Err(Diagnostic::new(span, "`swap_types` needs places")) };
                self.swap_types(a, b, span)?;
                for (plane, arg) in [(a, first), (b, second)] {
                    if matches!(self.state.plane(plane).ty, Type::Shape(_)) {
                        self.program().swapped_dead.lock().expect("swapped set").insert(arg.span);
                    }
                }
                Ok(Operand::Unit)
            }
            BUILTIN_SHARE_COUNT => {
                let [arg] = args else { return Err(Diagnostic::new(span, "`share_count` takes one argument")) };
                let Operand::Place(plane) = self.eval(arg)? else { return Err(Diagnostic::new(span, "`share_count` needs a place")) };
                self.record_read(plane);
                let target = self.view().target(plane).unwrap_or(plane);
                Ok(Operand::Value(self.share_count(target), Type::Integer))
            }
            BUILTIN_SIZE_OF => {
                let [arg] = args else { return Err(Diagnostic::new(span, "`size_of` takes one argument")) };
                let Operand::Type(ty) = self.eval(arg)? else { return Err(Diagnostic::new(span, "`size_of` needs a type")) };
                let term = match self.types().machine(&ty) {
                    Some(machine) => int(machine.size as i64),
                    None => crate::logic::term::named("size_of", vec![self.state.tag(&ty)]),
                };
                Ok(Operand::Value(term, self.machine_named("usize")))
            }
            BUILTIN_INTEGER_FROM => {
                let [arg] = args else { return Err(Diagnostic::new(span, "`integer::from` takes one argument")) };
                let (term, ty) = self.eval_value(arg)?;
                if !self.types().is_integral(&ty) {
                    return Err(Diagnostic::new(span, "`integer::from` needs an integer"));
                }
                Ok(Operand::Value(term, Type::Integer))
            }
            BUILTIN_UNINIT => {
                let ty = callee.self_type.clone().unwrap_or(Type::Unit);
                Ok(Operand::Value(self.uninitialized(), ty))
            }
            _ => Err(Diagnostic::new(span, "unknown builtin")),
        }
    }

    fn swap_types(&mut self, a: PlaneId, b: PlaneId, span: Span) -> Result<()> {
        self.expand(a)?;
        self.expand(b)?;
        for plane in [a, b] {
            if !self.state.plane(plane).writable {
                return Err(Diagnostic::new(span, format!("`{}` is not writable", self.state.plane(plane).name)));
            }
        }
        let ta = self.resolve_union(a, span)?;
        let tb = self.resolve_union(b, span)?;
        let compatible = |x: &Type, y: &Type| match (x, y) {
            (Type::Shape(inner), other) | (other, Type::Shape(inner)) => &**inner == other,
            (x, y) => x == y,
        };
        if !compatible(&ta, &tb) {
            return Err(Diagnostic::new(span, format!("`{}` and `{}` do not share a representation", self.program().type_name(&ta), self.program().type_name(&tb))));
        }
        let (ca, cb) = (self.state.plane(a).content.clone(), self.state.plane(b).content.clone());
        let (va, vb) = (self.state.value(a), self.state.value(b));
        let (tta, ttb) = (self.state.tag(&ta), self.state.tag(&tb));
        self.write_raw(a, cb, vb, tb, ttb, span)?;
        self.write_raw(b, ca, va, ta, tta, span)?;
        Ok(())
    }

    fn write_raw(&mut self, plane: PlaneId, content: Content, term: crate::logic::term::TermRef, ty: Type, type_term: crate::logic::term::TermRef, span: Span) -> Result<()> {
        self.frame_check(plane, span)?;
        self.fits_element(plane, &ty, span)?;
        if let Some((parent, Link::Element(index))) = self.state.plane(plane).parent.clone() {
            if let Content::Array { values, types } = self.state.plane(parent).content.clone() {
                let values = store(values, index.clone(), term);
                let types = if self.state.plane(plane).type_term.as_ref() == Some(&type_term) { types } else { store(types, index.clone(), type_term.clone()) };
                self.state.plane_mut(parent).content = Content::Array { values: values.clone(), types };
                match content {
                    Content::Struct(_) => {
                        self.state.plane_mut(plane).ty = ty.clone();
                        self.derive(plane, crate::logic::term::select(values, index), &ty);
                    }
                    other => self.state.plane_mut(plane).content = other,
                }
            }
            self.state.plane_mut(plane).ty = ty;
            self.state.plane_mut(plane).type_term = Some(type_term);
            return self.after_write(parent, span);
        }
        if let Content::Struct(children) = &content {
            for (_, child) in children {
                let link = self.state.plane(*child).parent.clone().map(|(_, link)| link).unwrap_or(Link::Deref);
                self.state.plane_mut(*child).parent = Some((plane, link));
            }
        }
        self.state.plane_mut(plane).content = content;
        self.state.plane_mut(plane).lazy = None;
        self.state.plane_mut(plane).dead = false;
        self.state.plane_mut(plane).ty = ty.clone();
        self.state.plane_mut(plane).type_term = Some(type_term);
        self.refresh_element(plane);
        self.after_write(plane, span)
    }

    pub fn construct_variant(&mut self, ty: Type, variant: &str, args: &[Expr], expected: Option<Type>, span: Span) -> Result<Operand> {
        let placeholders = self.types().placeholders_of(&ty);
        let generic_variants = self.types().variants(&ty).ok_or_else(|| Diagnostic::new(span, "not a pattern type"))?;
        let (index, generic_payload) = generic_variants.iter().enumerate().find(|(_, (v, _))| v == variant).map(|(k, (_, p))| (k, p.clone())).ok_or_else(|| Diagnostic::new(span, format!("`{}` has no variant `{variant}`", self.program().type_name(&ty))))?;
        let mut bindings = Vec::new();
        if let Some(expected) = &expected {
            self.types().unify_infer(&ty, expected, &mut bindings, &placeholders);
        }
        let mut operand = match (args, &generic_payload) {
            ([arg], Some(payload_type)) => {
                let operand = self.eval_expecting(arg, bindings.iter().find(|(p, _)| matches!(payload_type, Type::Param(id) if id == p)).and_then(|(_, a)| match a {
                    GenericArg::Type(t) => Some(t.clone()),
                    GenericArg::Ideal(_) => None,
                }))?;
                let actual = self.operand_type(&operand);
                self.types().unify_infer(payload_type, &actual, &mut bindings, &placeholders);
                Some(operand)
            }
            ([], None) => None,
            _ => return Err(Diagnostic::new(span, format!("variant `{variant}` takes {} arguments", generic_payload.is_some() as usize))),
        };
        let ty = ty.substitute_params(&bindings);
        if let Type::Named(id, args) = &ty {
            let own: Vec<ParamId> = self.program().type_decl(*id).generics.iter().map(|g| g.id).collect();
            if args.iter().any(|a| matches!(a, GenericArg::Type(Type::Param(p)) if own.contains(p))) {
                return Err(Diagnostic::new(span, format!("cannot infer the generic arguments of `{}`", self.program().type_name(&ty))));
            }
        }
        let variants = self.types().variants(&ty).expect("pattern");
        let plane = self.state.add_plane(&format!("{}::{variant}", self.program().type_name(&ty)), ty.clone(), Content::Struct(Vec::new()), None);
        let tag = self.state.add_plane(&format!("{}.tag", self.state.plane(plane).name), Type::Integer, Content::Scalar(int(index as i64)), Some((plane, Link::Field("tag".to_owned()))));
        let mut children = vec![("tag".to_owned(), tag)];
        for (k, (name, payload_type)) in variants.iter().enumerate() {
            let payload_type = payload_type.clone().unwrap_or(Type::Unit);
            let union = Type::Union(vec![payload_type.clone(), payload_type.clone().shape()]);
            let child = if k == index {
                let operand = operand.take().unwrap_or(Operand::Unit);
                let child = self.bind_value(&format!("{}.{name}", self.state.plane(plane).name), operand, &payload_type, span)?;
                self.state.plane_mut(child).declared = union;
                child
            } else {
                let child = self.state.add_plane(&format!("{}.{name}", self.state.plane(plane).name), union, Content::Moved, Some((plane, Link::Field(name.clone()))));
                self.state.set_type(child, payload_type.shape());
                child
            };
            self.state.plane_mut(child).parent = Some((plane, Link::Field(name.clone())));
            children.push((name.clone(), child));
        }
        self.state.plane_mut(plane).content = Content::Struct(children);
        Ok(Operand::Place(plane))
    }

    fn construct_alias(&mut self, ty: Type, args: &[Expr], span: Span) -> Result<Operand> {
        let underlying = self.types().underlying(&ty).ok_or_else(|| Diagnostic::new(span, format!("`{}` cannot be constructed with a call", self.program().type_name(&ty))))?;
        let [arg] = args else { return Err(Diagnostic::new(span, "a type constructor takes exactly one argument")) };
        let operand = self.eval(arg)?;
        let plane = self.bind_value(&format!("{}(..)", self.program().type_name(&ty)), operand, &underlying, span)?;
        self.state.plane_mut(plane).declared = ty.clone();
        self.state.set_type(plane, ty);
        self.establish(plane, span, "constructor")?;
        Ok(Operand::Place(plane))
    }

    pub fn struct_literal(&mut self, ty: Type, fields: &[(ast::Ident, Expr)], expected: Option<Type>, span: Span) -> Result<Operand> {
        let pattern_fields = self.types().struct_fields(&ty).ok_or_else(|| Diagnostic::new(span, format!("`{}` is not a struct", self.program().type_name(&ty))))?;
        if let Some((name, _, _)) = pattern_fields.first() {
            self.reveal(&ty, name, span)?;
        }
        let mut operands = Vec::new();
        let mut bindings = Vec::new();
        let placeholders = self.types().placeholders_of(&ty);
        if let Some(expected) = &expected {
            self.types().unify_infer(&ty, expected, &mut bindings, &placeholders);
        }
        for (name, field_type, _) in &pattern_fields {
            let (_, init) = fields.iter().find(|(f, _)| f.name == *name).ok_or_else(|| Diagnostic::new(span, format!("missing field `{name}`")))?;
            let hint = field_type.clone().substitute_params(&bindings);
            let operand = self.eval_expecting(init, (!hint.mentions_params(&placeholders)).then_some(hint))?;
            let actual = self.operand_type(&operand);
            self.types().unify_infer(field_type, &actual, &mut bindings, &placeholders);
            operands.push((operand, init.span));
        }
        let ty = ty.substitute_params(&bindings);
        if let Type::Named(id, args) = &ty {
            let own: Vec<ParamId> = self.program().type_decl(*id).generics.iter().map(|g| g.id).collect();
            if args.iter().any(|a| matches!(a, GenericArg::Type(Type::Param(p)) if own.contains(p))) {
                return Err(Diagnostic::new(span, format!("cannot infer the generic arguments of `{}`", self.program().type_name(&ty))));
            }
        }
        let declared = self.types().struct_fields(&ty).expect("struct");
        let plane = self.state.add_plane(&format!("{} {{..}}", self.program().type_name(&ty)), ty.clone(), Content::Struct(Vec::new()), None);
        let mut children = Vec::new();
        for ((name, field_type, _), (operand, init_span)) in declared.iter().zip(operands) {
            let resolved = self.resolve_places(field_type, Some(plane));
            let child = self.bind_value_resolved(&format!("{}.{name}", self.state.plane(plane).name), operand, field_type, &resolved, init_span)?;
            self.state.plane_mut(child).declared = field_type.clone();
            self.state.plane_mut(child).parent = Some((plane, Link::Field(name.clone())));
            self.attach_field_facts(child, &ty, name);
            children.push((name.clone(), child));
            self.state.plane_mut(plane).content = Content::Struct(children.clone());
        }
        for (name, _) in fields {
            if !declared.iter().any(|(f, _, _)| *f == name.name) {
                return Err(Diagnostic::new(name.span, format!("`{}` has no field `{}`", self.program().type_name(&ty), name.name)));
            }
        }
        self.state.plane_mut(plane).content = Content::Struct(children);
        self.establish(plane, span, "constructor")?;
        Ok(Operand::Place(plane))
    }

}

use crate::check::eval::Operand;
use crate::check::state::{AttachedFact, Content, Link, PlaneId};
use crate::check::{Ctx, FactKey};
use crate::diagnostics::{Diagnostic, Result};
use crate::logic::term::Prop;
use crate::model::decls::*;
use crate::model::resolve::scope::GenericInScope;
use crate::model::types::*;
use crate::source::Span;
use crate::syntax::ast::{Expr, ExprKind};

impl Ctx<'_> {
    fn type_invariants(&mut self, plane: PlaneId, include_lifted: bool) -> Result<Vec<(FactKey, Prop)>> {
        let mut out = Vec::new();
        let ty = self.state.plane(plane).declared.clone();
        let Type::Named(id, args) = &ty else { return Ok(out) };
        let decl = self.program().type_decl(*id);
        let facts: Vec<Fact> = decl.facts.clone();
        let bindings = self.types().bindings(decl, args);
        let generics: Vec<GenericInScope> = decl.generics.iter().map(|g| GenericInScope { name: g.name.clone(), id: g.id, kind: g.kind.clone() }).collect();
        let module = decl.module;
        for (index, fact) in facts.iter().enumerate() {
            let key = FactKey::Type { plane, index };
            if !include_lifted && self.lifted.contains(&key) {
                continue;
            }
            let shallow = std::mem::replace(&mut self.shallow, true);
            let prop = self.in_type_context(plane, module, &generics, &bindings, &ty, |ctx| ctx.eval_prop(&fact.proposition));
            self.shallow = shallow;
            out.push((key, prop?));
        }
        Ok(out)
    }

    pub fn invariants(&mut self, plane: PlaneId) -> Result<Vec<(FactKey, Prop)>> {
        self.invariants_including(plane, false)
    }

    fn invariants_including(&mut self, plane: PlaneId, include_lifted: bool) -> Result<Vec<(FactKey, Prop)>> {
        if self.state.plane(plane).ty.is_shape() {
            return Ok(Vec::new());
        }
        let mut out = self.type_invariants(plane, include_lifted)?;
        let subject = match self.state.plane(plane).content {
            Content::Pointer { target, .. } => target,
            _ => plane,
        };
        let attached = self.state.plane(plane).facts.clone();
        for (index, attached) in attached.iter().enumerate() {
            let key = FactKey::Attached { plane, index };
            if !include_lifted && self.lifted.contains(&key) {
                continue;
            }
            let prop = self.in_type_context(subject, attached.module, &attached.generics, &attached.bindings, &attached.self_type, |ctx| ctx.eval_prop(&attached.fact.proposition))?;
            out.push((key, prop));
        }
        Ok(out)
    }

    pub fn attach_field_facts(&mut self, child: PlaneId, owner: &Type, field: &str) {
        let Type::Named(id, args) = owner else { return };
        let decl = self.program().type_decl(*id);
        let Some(fields) = self.types().struct_fields(owner) else { return };
        let Some((_, _, facts)) = fields.into_iter().find(|(f, _, _)| f == field) else { return };
        let bindings = self.types().bindings(decl, args);
        let generics: Vec<GenericInScope> = decl.generics.iter().map(|g| GenericInScope { name: g.name.clone(), id: g.id, kind: g.kind.clone() }).collect();
        let attached: Vec<AttachedFact> = facts.into_iter().map(|fact| AttachedFact { fact, module: decl.module, generics: generics.clone(), bindings: bindings.clone(), self_type: owner.clone() }).collect();
        self.state.plane_mut(child).facts = attached;
    }

    fn in_type_context<T>(
        &mut self,
        subject: PlaneId,
        module: crate::program::loader::ModuleId,
        generics: &[GenericInScope],
        bindings: &[(ParamId, GenericArg)],
        self_type: &Type,
        f: impl FnOnce(&mut Self) -> Result<T>,
    ) -> Result<T> {
        let saved = (
            std::mem::replace(&mut self.module, module),
            std::mem::replace(&mut self.generics, generics.to_vec()),
            std::mem::replace(&mut self.bindings, bindings.to_vec()),
            std::mem::replace(&mut self.self_type, Some(self_type.clone())),
            std::mem::replace(&mut self.self_plane, Some(subject)),
            std::mem::replace(&mut self.scopes, vec![Vec::new()]),
        );
        let result = self.in_ghost(f);
        self.module = saved.0;
        self.generics = saved.1;
        self.bindings = saved.2;
        self.self_type = saved.3;
        self.self_plane = saved.4;
        self.scopes = saved.5;
        result
    }

    pub fn after_write(&mut self, written: PlaneId, span: Span) -> Result<()> {
        let mut affected = vec![written];
        affected.extend(self.state.ancestors(written));
        let name = self.state.plane(written).name.clone();
        for plane in affected.clone() {
            let owner = self.state.plane(plane).parent.clone();
            if let Some((parent, Link::Deref)) = owner {
                if !affected.contains(&parent) {
                    affected.extend(self.state.ancestors(parent));
                    affected.push(parent);
                }
            }
        }
        for plane in affected.iter().copied() {
            for (key, prop) in self.invariants(plane)? {
                if self.lifted.contains(&key) {
                    continue;
                }
                self.prove(&prop, span, &format!("writing `{name}` keeps invariant `{}`", self.fact_name(&key)))?;
                self.state.assume(prop);
            }
        }
        let subtree = self.state.subtree(written);
        let maintained = self.maintained.clone();
        for fact in maintained {
            if !self.fact_applies(&fact) {
                continue;
            }
            let touches = fact.reads.iter().any(|r| subtree.contains(r) || affected.contains(r));
            let key = FactKey::Local(fact.name.clone().unwrap_or_default());
            if !touches || self.lifted.contains(&key) {
                continue;
            }
            let saved = std::mem::replace(&mut self.scopes, fact.scopes.clone());
            let prop = self.eval_prop(&fact.proposition);
            self.scopes = saved;
            let prop = prop?;
            self.prove(&prop, span, &format!("writing `{name}` keeps fact `{}`", fact.name.clone().unwrap_or_else(|| "<anonymous>".to_owned())))?;
            self.state.assume(prop);
        }
        Ok(())
    }

    pub fn fact_name(&self, key: &FactKey) -> String {
        match key {
            FactKey::Type { plane, index } => {
                let ty = &self.state.plane(*plane).declared;
                match ty {
                    Type::Named(id, _) => self.program().type_decl(*id).facts[*index].name.clone().unwrap_or_else(|| format!("invariant #{index}")),
                    _ => format!("invariant #{index}"),
                }
            }
            FactKey::Attached { plane, index } => {
                self.state.plane(*plane).facts.get(*index).and_then(|f| f.fact.name.clone()).unwrap_or_else(|| format!("attached invariant #{index}"))
            }
            FactKey::Local(name) => name.clone(),
        }
    }

    pub fn fact_key(&mut self, expr: &Expr) -> Result<FactKey> {
        match &expr.kind {
            ExprKind::Path(path) if path.segments.len() == 1 => {
                let name = &path.segments[0].name.name;
                if self.maintained.iter().any(|m| m.name.as_deref() == Some(name)) {
                    return Ok(FactKey::Local(name.clone()));
                }
                let plane = self.self_plane.ok_or_else(|| Diagnostic::new(expr.span, format!("no fact named `{name}` in scope")))?;
                self.type_fact_key(plane, name, expr.span)
            }
            ExprKind::Field(base, name) => {
                let base = self.eval(base)?;
                let Operand::Place(plane) = base else { return Err(Diagnostic::new(expr.span, "expected a place before the fact name")) };
                self.plane_fact_key(plane, &name.name, expr.span)
            }
            ExprKind::Associated(_, segments) | ExprKind::Path(ast::Path { segments, .. }) if segments.len() >= 1 => {
                let name = &segments.last().unwrap().name.name;
                let plane = self.self_plane.ok_or_else(|| Diagnostic::new(expr.span, "`Self::fact` needs a `self`"))?;
                self.type_fact_key(plane, name, expr.span)
            }
            _ => Err(Diagnostic::new(expr.span, "expected the name of a fact")),
        }
    }

    fn plane_fact_key(&mut self, plane: PlaneId, name: &str, span: Span) -> Result<FactKey> {
        if let Some(index) = self.state.plane(plane).facts.iter().position(|f| f.fact.name.as_deref() == Some(name)) {
            return Ok(FactKey::Attached { plane, index });
        }
        self.type_fact_key(plane, name, span)
    }

    fn type_fact_key(&mut self, plane: PlaneId, name: &str, span: Span) -> Result<FactKey> {
        let ty = self.state.plane(plane).declared.clone();
        let Type::Named(id, _) = &ty else {
            return Err(Diagnostic::new(span, format!("`{}` has no facts", self.program().type_name(&ty))));
        };
        let decl = self.program().type_decl(*id);
        match decl.facts.iter().position(|f| f.name.as_deref() == Some(name)) {
            Some(index) => Ok(FactKey::Type { plane, index }),
            None => Err(Diagnostic::new(span, format!("`{}` has no fact named `{name}`", decl.name))),
        }
    }

    pub fn fact_prop(&mut self, key: &FactKey, span: Span) -> Result<Prop> {
        match key {
            FactKey::Type { plane, .. } | FactKey::Attached { plane, .. } => {
                let facts = self.invariants_including(*plane, true)?;
                facts.into_iter().find(|(k, _)| k == key).map(|(_, p)| p).ok_or_else(|| Diagnostic::new(span, "fact no longer applies"))
            }
            FactKey::Local(name) => {
                let fact = self.maintained.iter().find(|m| m.name.as_deref() == Some(name)).cloned().ok_or_else(|| Diagnostic::new(span, format!("no fact named `{name}`")))?;
                let saved = std::mem::replace(&mut self.scopes, fact.scopes.clone());
                let prop = self.eval_prop(&fact.proposition);
                self.scopes = saved;
                prop
            }
        }
    }

    pub fn establish(&mut self, plane: PlaneId, span: Span, what: &str) -> Result<()> {
        for (key, prop) in self.invariants(plane)? {
            self.prove(&prop, span, &format!("{what} establishes invariant `{}`", self.fact_name(&key)))?;
            self.state.assume(prop);
        }
        Ok(())
    }
}

use crate::syntax::ast;

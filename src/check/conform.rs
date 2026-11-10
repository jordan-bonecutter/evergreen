use crate::check::{Ctx, Local};
use crate::diagnostics::{Diagnostic, Result};
use crate::logic::term::Prop;
use crate::model::decls::*;
use crate::model::resolve::scope::GenericInScope;
use crate::model::types::*;
use crate::syntax::ast;

impl Ctx<'_> {
    pub fn conforms(&mut self, method: FnId, required: FnId, trait_bindings: &[(ParamId, GenericArg)]) -> Result<()> {
        let decl = self.program().fn_decl(method);
        let spec = self.program().fn_decl(required);
        let bindings: Vec<(ParamId, GenericArg)> = trait_bindings.iter().cloned().chain(spec.generics.iter().zip(&decl.generics).map(|(s, i)| (s.id, GenericArg::Type(Type::Param(i.id))))).collect();
        self.same_signature(decl, spec, &bindings)?;
        self.bind_signature(decl)?;
        let scope: Vec<(String, Local)> = spec.params.iter().zip(&decl.params).map(|(s, i)| (s.name.clone(), self.lookup(&i.name).unwrap())).collect();
        self.in_spec(spec, &bindings, &scope, |ctx| {
            for clause in &spec.requires {
                let prop = ctx.eval_prop(clause)?;
                ctx.state.assume(prop);
            }
            Ok(())
        })?;
        for clause in &decl.requires {
            let prop = self.eval_prop(clause)?;
            self.prove(&prop, clause.span, &format!("the precondition of `{}` from the precondition `{}` declares for it", decl.name, self.program().trait_decl(spec.trait_id()).name))?;
        }
        let snapshot = self.state.clone();
        let written = self.written_roots(decl);
        for root in &written {
            self.state.havoc(*root);
            self.assume_well_formed(*root)?;
        }
        let result = self.materialize("result", &decl.ret, None);
        self.assume_well_formed(result)?;
        let mut post_roots = vec![result];
        post_roots.extend(written);
        self.old = Some(snapshot);
        self.result = Some(result);
        let implementation_panics = if decl.ensures.is_empty() {
            if self.checker.may_panic[method.0 as usize] { Prop::True } else { Prop::False }
        } else {
            self.panic_allowance(&decl.ensures, post_roots.clone())?
        };
        let specified_panics = self.in_spec(spec, &bindings, &scope, |ctx| if spec.ensures.is_empty() { Ok(Prop::False) } else { ctx.panic_allowance(&spec.ensures, post_roots.clone()) })?;
        self.prove(&implementation_panics.implies(specified_panics), decl.span, &format!("that `{}` panics only where its declaration in `{}` allows", decl.name, self.program().trait_decl(spec.trait_id()).name))?;
        for clause in &decl.ensures {
            let prop = self.eval_prop(clause)?;
            self.state.assume(prop);
        }
        self.in_spec(spec, &bindings, &scope, |ctx| {
            for clause in &spec.ensures {
                let prop = ctx.eval_prop(clause)?;
                ctx.prove(&prop, clause.span, &format!("the postcondition declared for `{}`", spec.name)).map_err(|d| d.note_at(decl.span, "implemented here"))?;
            }
            Ok(())
        })?;
        self.old = None;
        self.result = None;
        Ok(())
    }

    pub fn trait_facts(&mut self, trait_id: TraitId, trait_bindings: &[(ParamId, GenericArg)]) -> Result<()> {
        let trait_decl = self.program().trait_decl(trait_id);
        if trait_decl.facts.is_empty() {
            return Ok(());
        }
        let self_type = self.self_type.clone().expect("implementation target");
        let plane = self.materialize("self", &self_type, None);
        self.self_plane = Some(plane);
        self.assume_well_formed(plane)?;
        let generics: Vec<GenericInScope> = trait_decl.generics.iter().map(|g| GenericInScope { name: g.name.clone(), id: g.id, kind: g.kind.clone() }).collect();
        let saved = self.enter_callee(trait_decl.module, generics, trait_bindings.to_vec(), Some(self_type.clone()), Some(plane), Vec::new());
        let outcome = (|| {
            for fact in &trait_decl.facts {
                let prop = self.eval_prop(&fact.proposition)?;
                self.prove(&prop, fact.span, &format!("`{}` requires this of `{}`", trait_decl.name, self.program().type_name(&self_type)))?;
            }
            Ok(())
        })();
        self.leave_callee(saved);
        outcome
    }

    fn same_signature(&self, decl: &FnDecl, spec: &FnDecl, bindings: &[(ParamId, GenericArg)]) -> Result<()> {
        let target = self.self_type.clone().expect("implementation target");
        let declared = |ty: &Type| ty.substitute_self(&target).substitute_params(bindings);
        let implemented = |ty: &Type| ty.substitute_self(&target);
        let mismatch = |what: String| Diagnostic::new(decl.span, format!("{what}, but `{}` declares it differently", self.program().trait_decl(spec.trait_id()).name)).note_at(spec.span, "declared here");
        if decl.receiver != spec.receiver {
            return Err(mismatch(format!("`{}` is declared as `{}`", decl.name, receiver_name(decl.receiver))));
        }
        if decl.generics.len() != spec.generics.len() {
            return Err(mismatch(format!("`{}` has {} generic parameters", decl.name, decl.generics.len())));
        }
        if decl.params.len() != spec.params.len() {
            return Err(mismatch(format!("`{}` takes {} parameters", decl.name, decl.params.len())));
        }
        for (param, required) in decl.params.iter().zip(&spec.params) {
            if !self.types().same(&implemented(&param.ty), &declared(&required.ty)) {
                return Err(mismatch(format!("parameter `{}` of `{}` has type `{}`", param.name, decl.name, self.program().type_name(&param.ty))));
            }
        }
        if !self.types().same(&implemented(&decl.ret), &declared(&spec.ret)) {
            return Err(mismatch(format!("`{}` returns `{}`", decl.name, self.program().type_name(&decl.ret))));
        }
        Ok(())
    }

    fn in_spec<T>(&mut self, spec: &FnDecl, bindings: &[(ParamId, GenericArg)], scope: &[(String, Local)], f: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        let trait_decl = self.program().trait_decl(spec.trait_id());
        let generics: Vec<GenericInScope> = trait_decl.generics.iter().chain(spec.generics.iter()).map(|g| GenericInScope { name: g.name.clone(), id: g.id, kind: g.kind.clone() }).collect();
        let result = self.result;
        let old = self.old.clone();
        let saved = self.enter_callee(trait_decl.module, generics, bindings.to_vec(), self.self_type.clone(), self.self_plane, scope.to_vec());
        self.result = result;
        self.old = old;
        let outcome = f(self);
        self.leave_callee(saved);
        outcome
    }
}

impl FnDecl {
    fn trait_id(&self) -> TraitId {
        match self.owner {
            Some(Owner::Trait(id)) => id,
            _ => unreachable!("trait method"),
        }
    }
}

fn receiver_name(receiver: ast::Receiver) -> &'static str {
    match receiver {
        ast::Receiver::None => "fn",
        ast::Receiver::Value => "method",
        ast::Receiver::Perfect => "method&",
        ast::Receiver::Mutable => "mut method&",
        ast::Receiver::Const => "const method&",
    }
}

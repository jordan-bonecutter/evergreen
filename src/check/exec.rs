use crate::check::eval::Operand;
use crate::check::state::{Content, Link, PlaneId};
use crate::check::{Ctx, FactKey, Local, LoopContext, Maintained};
use crate::diagnostics::{Diagnostic, Result};
use crate::logic::term::{Prop, TermRef, store};
use crate::model::decls::FnDecl;
use crate::model::types::*;
use crate::source::Span;
use crate::syntax::ast::{self, Expr, ExprKind, Pattern, Stmt, StmtKind};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Flow {
    Next,
    Diverged,
}

impl Ctx<'_> {
    pub fn check_body(&mut self, id: FnId) -> Result<()> {
        let decl = self.program().fn_decl(id);
        let (body, lemma) = match &decl.body {
            ast::FnBody::Block(body) => (body, false),
            ast::FnBody::Lemma(body) => (body, true),
            _ => return Ok(()),
        };
        self.bind_signature(decl)?;
        if lemma {
            let first = decl.params.first().filter(|p| self.types().is_integral(&p.ty)).ok_or_else(|| Diagnostic::new(decl.span, "a lemma's first parameter is its induction measure and must be an integer"))?;
            let Some(Local::Plane(plane)) = self.lookup(&first.name) else { unreachable!() };
            self.measure = Some(self.state.value(plane));
        }
        for requires in &decl.requires {
            let prop = self.eval_prop(requires)?;
            self.state.assume(prop);
        }
        self.entry = Some(self.state.clone());
        if !decl.ensures.is_empty() {
            let result = self.materialize("result", &decl.ret, None);
            let mut post_roots = vec![result];
            post_roots.extend(self.written_roots(decl));
            self.old = Some(self.state.clone());
            self.result = Some(result);
            self.allowed_panic = self.panic_allowance(&decl.ensures, post_roots)?;
            self.old = None;
            self.result = None;
        }
        self.expected = Some(decl.ret.clone());
        let (value, flow) = self.block_with_flow(body)?;
        if flow == Flow::Next {
            self.finish(value, body.tail.as_ref().map_or(body.span, |t| t.span))?;
        }
        Ok(())
    }

    pub fn bind_signature(&mut self, decl: &FnDecl) -> Result<()> {
        if let Some(self_type) = self.self_type.clone() {
            if decl.receiver != ast::Receiver::None {
                let plane = self.materialize("self", &self_type, None);
                self.set_writable(plane, matches!(decl.receiver, ast::Receiver::Value | ast::Receiver::Mutable));
                self.self_plane = Some(plane);
            }
        }
        for param in &decl.params {
            let plane = self.materialize(&param.name, &param.ty, None);
            if let Type::Ref(kind, _) = &param.ty {
                let target = self.state.target(plane).expect("reference target");
                self.set_writable(target, *kind == ast::RefKind::Mutable);
            }
            self.bind(&param.name, Local::Plane(plane));
        }
        let roots: Vec<PlaneId> = self.state.planes.keys().copied().filter(|p| self.state.plane(*p).parent.is_none()).collect();
        for root in roots {
            self.assume_well_formed(root)?;
        }
        Ok(())
    }

    pub fn written_roots(&self, decl: &FnDecl) -> Vec<PlaneId> {
        let mut roots = Vec::new();
        if decl.receiver == ast::Receiver::Mutable {
            roots.extend(self.self_plane);
        }
        for param in &decl.params {
            if let (Type::Ref(ast::RefKind::Mutable, _), Some(Local::Plane(plane))) = (&param.ty, self.lookup(&param.name)) {
                roots.extend(self.state.target(plane));
            }
        }
        roots
    }

    fn restored(&self, span: Span) -> Result<()> {
        let decl = self.program().fn_decl(self.function);
        for root in self.written_roots(decl) {
            for plane in self.state.subtree(root) {
                let moved = matches!(self.state.plane(plane).content, Content::Moved);
                let may_be_shape = self.state.plane(plane).declared.members().iter().any(|m| m.is_shape());
                if moved && !may_be_shape {
                    return Err(Diagnostic::new(span, format!("`{}` was moved out and not restored before returning", self.state.plane(plane).name)));
                }
            }
        }
        Ok(())
    }

    fn finish(&mut self, value: Operand, span: Span) -> Result<()> {
        let ret = self.ret.clone();
        let result = self.bind_value("result", value, &ret, span)?;
        self.restored(span)?;
        self.result = Some(result);
        self.old = self.entry.clone();
        let ensures = self.ensures.clone();
        for clause in &ensures {
            let prop = self.eval_prop(clause)?;
            self.prove(&prop, clause.span, "postcondition")?;
        }
        self.old = None;
        self.result = None;
        Ok(())
    }

    pub fn block(&mut self, block: &ast::Block) -> Result<Operand> {
        let (value, flow) = self.block_with_flow(block)?;
        Ok(if flow == Flow::Diverged { Operand::Never } else { value })
    }

    pub fn block_with_flow(&mut self, block: &ast::Block) -> Result<(Operand, Flow)> {
        self.push_scope();
        let expected = self.expected.take();
        for stmt in &block.stmts {
            if self.stmt(stmt)? == Flow::Diverged {
                self.scopes.pop();
                return Ok((Operand::Never, Flow::Diverged));
            }
        }
        self.expected = expected;
        let value = match &block.tail {
            Some(tail) => self.eval(tail)?,
            None => Operand::Unit,
        };
        self.expected = None;
        let value = self.detach(value, block.span)?;
        self.pop_scope(block.span)?;
        let keep: Vec<PlaneId> = match &value {
            Operand::Place(plane) | Operand::Ref(_, plane) => vec![*plane],
            _ => Vec::new(),
        };
        self.collect(&keep);
        let flow = if matches!(value, Operand::Never) { Flow::Diverged } else { Flow::Next };
        Ok((value, flow))
    }

    fn detach(&mut self, value: Operand, span: Span) -> Result<Operand> {
        match value {
            Operand::Place(plane) if self.is_local_root(plane) => {
                let ty = self.state.plane(plane).ty.clone();
                if self.is_copiable(&ty) {
                    return Ok(Operand::Place(plane));
                }
                let moved = self.copy_plane(plane, "tail", None, None);
                let _ = span;
                self.mark_moved(plane);
                Ok(Operand::Place(moved))
            }
            other => Ok(other),
        }
    }

    pub fn set_writable(&mut self, plane: PlaneId, writable: bool) {
        for member in self.state.subtree(plane) {
            self.state.plane_mut(member).writable = writable;
        }
    }

    fn is_local_root(&self, plane: PlaneId) -> bool {
        self.scopes.last().is_some_and(|scope| scope.iter().any(|(_, local)| matches!(local, Local::Plane(p) if *p == plane)))
    }

    pub fn stmt(&mut self, stmt: &Stmt) -> Result<Flow> {
        let started = std::time::Instant::now();
        let flow = self.stmt_inner(stmt);
        if crate::check::tracing() && started.elapsed().as_millis() >= 100 {
            eprintln!("      [{:8.3}s] statement at byte {} took {:?} ({} planes, {} hyps)", crate::check::elapsed(), stmt.span.start, started.elapsed(), self.state.planes.len(), self.state.hyps.len());
        }
        flow
    }

    fn stmt_inner(&mut self, stmt: &Stmt) -> Result<Flow> {
        match &stmt.kind {
            StmtKind::Let { ideal, pattern, ty, init } => self.let_stmt(*ideal, pattern, ty.as_ref(), init, stmt.span),
            StmtKind::Fact(fact) => self.fact_stmt(fact, stmt.span),
            StmtKind::Prop { name, proposition } => {
                let prop = self.eval_prop(proposition)?;
                self.bind(&name.name, Local::Prop(prop));
                Ok(Flow::Next)
            }
            StmtKind::While { condition, body } => self.while_loop(condition, body, stmt.span),
            StmtKind::Return(value) => {
                let value = match value {
                    Some(value) => self.eval_expecting(value, Some(self.ret.clone()))?,
                    None => Operand::Unit,
                };
                self.finish(value, stmt.span)?;
                Ok(Flow::Diverged)
            }
            StmtKind::Break | StmtKind::Continue => {
                if self.loops.is_empty() {
                    return Err(Diagnostic::new(stmt.span, "`break` and `continue` only make sense inside a loop"));
                }
                self.check_maintained_all(stmt.span)?;
                let depth = self.loops.last().expect("loop").scope_depth;
                for index in (depth..self.scopes.len()).rev() {
                    let scope = self.scopes[index].clone();
                    for (name, local) in scope {
                        if let Local::Plane(plane) = local {
                            self.release(plane, &name, stmt.span)?;
                        }
                    }
                }
                if matches!(stmt.kind, StmtKind::Break) {
                    self.loops.last_mut().expect("loop").broke = true;
                }
                Ok(Flow::Diverged)
            }
            StmtKind::Assign { target, value } => {
                let target = self.eval(target)?;
                let expected = match &target {
                    Operand::Place(plane) => Some(self.state.plane(*plane).declared.clone()),
                    _ => None,
                };
                let value = self.eval_expecting(value, expected)?;
                self.assign(target, value, stmt.span)?;
                Ok(Flow::Next)
            }
            StmtKind::Expr { expr, .. } => {
                let value = self.eval(expr)?;
                match value {
                    Operand::Never => Ok(Flow::Diverged),
                    Operand::Place(plane) if self.state.plane(plane).parent.is_none() && !self.is_bound(plane) => {
                        self.release(plane, "temporary", expr.span)?;
                        Ok(Flow::Next)
                    }
                    _ => Ok(Flow::Next),
                }
            }
        }
    }

    fn is_bound(&self, plane: PlaneId) -> bool {
        Some(plane) == self.self_plane || self.scopes.iter().flatten().any(|(_, local)| matches!(local, Local::Plane(p) if *p == plane))
    }

    fn let_stmt(&mut self, ideal: bool, pattern: &Pattern, ty: Option<&ast::TypeExpr>, init: &Expr, span: Span) -> Result<Flow> {
        if ideal {
            let Pattern::Binding(name) = pattern else { return Err(Diagnostic::new(span, "ideal bindings take a single name")) };
            let operand = self.eval(init)?;
            if let Operand::Ref(kind, view) = operand {
                let ty = Type::Ref(kind, Box::new(self.state.plane(view).ty.clone()));
                let address = self.fresh(&format!("&{}", self.state.plane(view).name));
                let pointer = self.state.add_plane(&name.name, ty, Content::Pointer { address, target: view }, None);
                self.bind(&name.name, Local::Plane(pointer));
                return Ok(Flow::Next);
            }
            let (term, inferred) = self.read(operand, init.span)?;
            let ty = match ty {
                Some(ty) => self.lower_type(ty)?,
                None => inferred,
            };
            self.bind(&name.name, Local::Ideal(term, ty));
            return Ok(Flow::Next);
        }
        let declared = match (pattern, ty) {
            (Pattern::Binding(_), Some(ty)) => Some(self.lower_type(ty)?),
            _ => None,
        };
        let value = self.eval_expecting(init, declared.clone())?;
        match pattern {
            Pattern::Binding(name) => {
                let ty = match (&declared, &value) {
                    (Some(declared), _) => declared.clone(),
                    (None, Operand::Place(plane)) => self.state.plane(*plane).ty.clone(),
                    (None, Operand::Value(_, Type::Integer)) => self.machine_named("usize"),
                    (None, Operand::Value(_, ty)) => ty.clone(),
                    (None, Operand::Ref(kind, plane)) => Type::Ref(*kind, Box::new(self.state.plane(*plane).ty.clone())),
                    (None, Operand::Unit) => Type::Unit,
                    (None, Operand::Never) => Type::Never,
                    _ => return Err(Diagnostic::new(span, "this expression cannot be bound to a variable")),
                };
                let plane = self.bind_value(&name.name, value, &ty, span)?;
                if declared.is_some() {
                    self.state.plane_mut(plane).declared = ty;
                }
                self.bind(&name.name, Local::Plane(plane));
            }
            Pattern::Destructure(names) => {
                let Operand::Place(source) = value else { return Err(Diagnostic::new(span, "only places can be destructured")) };
                let source = self.auto_deref(source, span)?;
                self.expand(source)?;
                let Content::Struct(fields) = self.state.plane(source).content.clone() else {
                    return Err(Diagnostic::new(span, format!("`{}` is not a struct", self.state.plane(source).name)));
                };
                if names.len() != fields.len() {
                    return Err(Diagnostic::new(span, format!("destructuring must name every field: {}", fields.iter().map(|(f, _)| f.as_str()).collect::<Vec<_>>().join(", "))));
                }
                for name in names {
                    let child = fields.iter().find(|(f, _)| *f == name.name).map(|(_, c)| *c).ok_or_else(|| Diagnostic::new(name.span, format!("no field `{}`", name.name)))?;
                    self.resolve_subtree(child, Some(source));
                    self.state.plane_mut(child).parent = None;
                    self.state.plane_mut(child).writable = true;
                    self.state.rename(child, &name.name);
                    self.bind(&name.name, Local::Plane(child));
                }
                self.state.plane_mut(source).content = Content::Moved;
                let ty = self.state.plane(source).ty.clone();
                self.state.set_type(source, ty.shape());
            }
        }
        Ok(Flow::Next)
    }

    pub fn bind_value(&mut self, name: &str, value: Operand, ty: &Type, span: Span) -> Result<PlaneId> {
        match value {
            Operand::Place(source) => {
                let source_type = self.state.plane(source).ty.clone();
                if !self.types().same(&source_type, ty) && !self.types().member_of(&source_type, ty) {
                    self.narrow(source, ty, span)?;
                }
                if self.state.plane(source).parent.is_none() && !self.is_bound(source) {
                    self.state.rename(source, name);
                    self.state.plane_mut(source).writable = true;
                    return Ok(source);
                }
                let owner = self.owner_of(source);
                if self.is_copiable(&source_type) {
                    self.expand(source)?;
                }
                let copy = self.copy_plane(source, name, None, None);
                self.resolve_subtree(copy, owner);
                self.state.plane_mut(copy).writable = true;
                if !self.is_copiable(&source_type) {
                    self.consume(source, span)?;
                } else {
                    self.note_copy(source);
                }
                Ok(copy)
            }
            Operand::Value(term, value_type) => {
                self.check_assignable(&value_type, ty, span)?;
                let stored = if matches!(value_type, Type::Integer) { ty.clone() } else { value_type };
                let plane = match self.representative(ty) {
                    Type::Ref(..) | Type::Unique(..) | Type::Shared(..) => {
                        let plane = self.materialize(name, ty, None);
                        if let Content::Pointer { address, .. } = &mut self.state.plane_mut(plane).content {
                            *address = term;
                        }
                        plane
                    }
                    _ => self.state.add_plane(name, ty.clone(), Content::Scalar(term), None),
                };
                self.state.set_type(plane, stored);
                Ok(plane)
            }
            Operand::Ref(kind, target) => {
                let Type::Ref(expected_kind, inner) = ty else {
                    return Err(Diagnostic::new(span, format!("expected `{}`, found a reference", self.program().type_name(ty))));
                };
                if *expected_kind != kind && !(kind == ast::RefKind::Mutable) {
                    return Err(Diagnostic::new(span, "reference mutability mismatch"));
                }
                self.narrow(target, inner, span)?;
                let address = self.fresh(&format!("&{}", self.state.plane(target).name));
                let plane = self.state.add_plane(name, ty.clone(), Content::Pointer { address, target }, None);
                Ok(plane)
            }
            Operand::Unit => {
                if !matches!(ty, Type::Unit) {
                    return Err(Diagnostic::new(span, format!("expected `{}`, found `()`", self.program().type_name(ty))));
                }
                Ok(self.state.add_plane(name, Type::Unit, Content::Scalar(crate::logic::term::int(0)), None))
            }
            Operand::Never => Ok(self.state.add_plane(name, Type::Never, Content::Moved, None)),
            Operand::TypeTag(_) | Operand::Type(_) | Operand::Fn(_) | Operand::Prop(_) | Operand::Variant(..) => Err(Diagnostic::new(span, "this is not a runtime value")),
        }
    }

    pub fn assignable_resolved(&self, value: &Type, target: &Type) -> bool {
        self.types_match(value, target) || target.members().iter().any(|m| self.types_match(value, m))
    }

    pub fn check_assignable(&self, value: &Type, target: &Type, span: Span) -> Result<()> {
        let ok = self.types().same(value, target)
            || self.types().member_of(value, target)
            || (matches!(value, Type::Integer) && self.types().is_integral(target))
            || (matches!(value, Type::Null) && self.types().member_of(&Type::Null, target));
        if ok {
            return Ok(());
        }
        Err(Diagnostic::new(span, format!("expected `{}`, found `{}`", self.program().type_name(target), self.program().type_name(value))))
    }

    pub fn is_copiable(&self, ty: &Type) -> bool {
        self.types().copiable(ty) || matches!(ty, Type::Param(_)) && self.types().tag_named("Fungible").is_some_and(|tag| self.type_has_tag(ty, tag))
    }

    pub fn owned(&self, plane: PlaneId) -> bool {
        let mut current = plane;
        loop {
            match self.state.plane(current).parent.clone() {
                None => return true,
                Some((parent, Link::Deref)) => {
                    let through = self.state.plane(parent).ty.members().into_iter().any(|m| matches!(m, Type::Unique(..) | Type::Ref(ast::RefKind::Mutable, _)));
                    if !through {
                        return false;
                    }
                    current = parent;
                }
                Some((parent, _)) => current = parent,
            }
        }
    }

    pub fn consume(&mut self, plane: PlaneId, span: Span) -> Result<()> {
        if !self.owned(plane) {
            return Err(Diagnostic::new(span, format!("`{}` is behind a reference and cannot be moved out", self.state.plane(plane).name)));
        }
        if let Some((parent, Link::Element(index))) = self.state.plane(plane).parent.clone() {
            let ty = match self.state.plane(plane).ty.clone() {
                Type::Union(members) => members.into_iter().find(|m| !m.is_shape()).unwrap_or(Type::Unit),
                other => other,
            };
            if let Content::Array { values, types } = self.state.plane(parent).content.clone() {
                let shape = self.state.tag(&ty.shape());
                self.state.plane_mut(parent).content = Content::Array { values, types: store(types, index, shape) };
            }
        }
        self.mark_moved(plane);
        Ok(())
    }

    pub fn note_copy(&mut self, plane: PlaneId) {
        if let Type::Shared(..) = self.state.plane(plane).ty {
            if let Some(target) = self.state.target(plane) {
                self.adjust_share_count(target, 1);
            }
        }
    }

    pub fn adjust_share_count(&mut self, allocation: PlaneId, delta: i64) {
        let current = self.share_count(allocation);
        let next = self.fresh("share_count");
        self.state.assume(Prop::eq(next.clone(), crate::logic::term::add(current, crate::logic::term::int(delta))));
        self.state.share_counts.insert(allocation, next);
    }

    pub fn assign(&mut self, target: Operand, value: Operand, span: Span) -> Result<()> {
        let target = match target {
            Operand::Place(plane) => plane,
            _ => return Err(Diagnostic::new(span, "assignment needs a place on the left")),
        };
        if !self.state.plane(target).writable {
            return Err(Diagnostic::new(span, format!("`{}` is not writable here", self.state.plane(target).name)));
        }
        let declared = self.state.plane(target).declared.clone();
        let declared_resolved = self.resolve_places(&declared, self.owner_of(target));
        self.align_reference(&value, &declared_resolved, span)?;
        if let Operand::Place(source) = &value {
            self.expand(*source)?;
        }
        self.expand(target)?;
        let (value_type, content) = match &value {
            Operand::Place(source) => {
                let source = *source;
                let ty = self.state.plane(source).ty.clone();
                let content = self.state.plane(source).content.clone();
                (ty, content)
            }
            Operand::Value(term, ty) => (ty.clone(), Content::Scalar(term.clone())),
            Operand::Ref(kind, pointee) => {
                let ty = Type::Ref(*kind, Box::new(self.state.plane(*pointee).ty.clone()));
                (ty, Content::Pointer { address: self.fresh("&"), target: *pointee })
            }
            Operand::Unit => (Type::Unit, Content::Scalar(crate::logic::term::int(0))),
            _ => return Err(Diagnostic::new(span, "this is not a runtime value")),
        };
        let value_resolved = match &value {
            Operand::Place(source) => self.resolve_places(&value_type, self.owner_of(*source)),
            _ => value_type.clone(),
        };
        if !self.assignable_resolved(&value_resolved, &declared_resolved) {
            self.check_assignable(&value_type, &declared, span)?;
        }
        let stored_type = if matches!(value_type, Type::Integer) { declared.clone() } else { value_type };
        let content = match content {
            Content::Struct(_) => {
                let Operand::Place(source) = &value else { unreachable!() };
                let copy = self.copy_plane(*source, &self.state.plane(target).name.clone(), None, None);
                let Content::Struct(children) = self.state.plane(copy).content.clone() else { unreachable!() };
                for (_, child) in &children {
                    self.state.plane_mut(*child).parent = Some((target, self.state.plane(*child).parent.clone().map(|(_, link)| link).unwrap_or(Link::Deref)));
                }
                Content::Struct(children)
            }
            other => other,
        };
        if let Operand::Place(source) = &value {
            if self.is_copiable(&stored_type) {
                self.note_copy(*source);
            } else {
                self.consume(*source, span)?;
            }
        }
        let content = match (self.state.plane(target).content.clone(), content) {
            (Content::Pointer { target: existing, .. }, Content::Scalar(term)) => Content::Pointer { address: term, target: existing },
            (Content::Pointer { target: existing, .. }, Content::Pointer { address, target: incoming })
                if incoming != existing && matches!(self.representative(&declared), Type::Unique(..)) =>
            {
                self.overwrite(existing, incoming);
                Content::Pointer { address, target: existing }
            }
            (_, content) => content,
        };
        if let Some((parent, Link::Element(index))) = self.state.plane(target).parent.clone() {
            if let Content::Array { values, types } = self.state.plane(parent).content.clone() {
                let term = match &content {
                    Content::Scalar(term) | Content::Pointer { address: term, .. } => term.clone(),
                    _ => return Err(Diagnostic::new(span, "array elements must be scalar or pointer values")),
                };
                let tag = self.state.tag(&stored_type);
                self.state.plane_mut(parent).content = Content::Array { values: store(values, index.clone(), term.clone()), types: store(types, index.clone(), tag) };
                self.state.plane_mut(target).content = content;
                self.state.plane_mut(target).ty = stored_type;
                self.state.plane_mut(target).type_term = None;
                return self.after_write(parent, span);
            }
        }
        self.state.plane_mut(target).content = content;
        self.state.set_type(target, stored_type);
        self.after_write(target, span)
    }

    fn fact_stmt(&mut self, fact: &ast::FactStmt, span: Span) -> Result<Flow> {
        self.reads = Some(Vec::new());
        let prop = self.eval_prop(&fact.proposition);
        let reads = self.reads.take().unwrap_or_default();
        let prop = prop?;
        match &fact.proof {
            Some(proof) => self.run_proof(proof, &prop, span)?,
            None => self.prove(&prop, fact.proposition.span, "fact")?,
        }
        self.state.assume(prop);
        self.maintained.push(Maintained { name: fact.name.as_ref().map(|n| n.name.clone()), proposition: fact.proposition.clone(), reads, depth: self.scopes.len(), scopes: self.scopes.clone() });
        Ok(Flow::Next)
    }

    pub fn run_proof(&mut self, proof: &ast::Proof, goal: &Prop, span: Span) -> Result<()> {
        let base = self.state.hyps.len();
        for step in &proof.steps {
            if let ExprKind::Path(path) = &step.kind {
                if let [single] = path.segments.as_slice() {
                    match single.name.name.as_str() {
                        "trustme" => {
                            self.state.truncate_hyps(base);
                            return Ok(());
                        }
                        "omega" | "rfl" => {
                            let result = self.prove(goal, span, "fact");
                            self.state.truncate_hyps(base);
                            return result;
                        }
                        _ => {}
                    }
                }
            }
            let lemma = self.eval_prop(step)?;
            self.prove(&lemma, step.span, "proof step")?;
            self.state.assume(lemma);
        }
        let result = self.prove(goal, span, "fact");
        self.state.truncate_hyps(base);
        result
    }

    pub fn if_expr(&mut self, condition: &Expr, then: &ast::Block, otherwise: Option<&Expr>, span: Span) -> Result<Operand> {
        let expected = self.expected.take();
        let condition = self.eval_condition(condition)?;
        self.expected = expected.clone();
        let base_hyps = self.state.hyps.len();
        self.snapshots.push(self.state.clone());
        self.floors.push(base_hyps);
        let saved_maintained = self.maintained.clone();
        self.state.assume(condition.clone());
        let outcome = self.block_with_flow(then);
        let before = self.snapshots.pop().expect("branch snapshot");
        let pre = before.clone();
        let (then_value, then_flow) = outcome?;
        let then_read = if then_flow == Flow::Next { Some(self.read(then_value.clone(), span)?) } else { None };
        let then_state = std::mem::replace(&mut self.state, before);
        self.maintained = saved_maintained.clone();
        self.state.assume(condition.clone().not());
        self.expected = expected;
        let (else_value, else_flow) = match otherwise {
            Some(otherwise) => {
                let value = self.eval(otherwise)?;
                let flow = if matches!(value, Operand::Never) { Flow::Diverged } else { Flow::Next };
                (value, flow)
            }
            None => (Operand::Unit, Flow::Next),
        };
        let else_read = if else_flow == Flow::Next { Some(self.read(else_value.clone(), span)?) } else { None };
        let else_state = std::mem::replace(&mut self.state, then_state);
        self.maintained = saved_maintained;
        self.floors.pop();
        match (then_flow, else_flow) {
            (Flow::Diverged, Flow::Diverged) => {
                self.state = else_state;
                Ok(Operand::Never)
            }
            (Flow::Diverged, Flow::Next) => {
                self.state = else_state;
                Ok(else_value)
            }
            (Flow::Next, Flow::Diverged) => Ok(then_value),
            (Flow::Next, Flow::Next) => {
                self.align_lazy(&else_state)?;
                let then_state = std::mem::replace(&mut self.state, else_state);
                self.align_lazy(&then_state)?;
                let else_state = std::mem::replace(&mut self.state, then_state);
                let mut then_state = self.state.clone();
                let mut else_state = else_state;
                self.prune(&mut then_state, base_hyps, &planes_of(&then_value));
                self.prune(&mut else_state, base_hyps, &planes_of(&else_value));
                self.merge(condition.clone(), then_state, else_state, base_hyps, &pre);
                self.merge_values(condition, then_value, else_value, then_read.expect("then value"), else_read.expect("else value"), span)
            }
        }
    }

    fn aggregate_plane(&self, plane: PlaneId) -> bool {
        self.state.plane(plane).lazy.is_some() || !matches!(self.state.plane(plane).content, Content::Scalar(_))
    }

    fn merge_values(&mut self, condition: Prop, then_value: Operand, else_value: Operand, then_read: (TermRef, Type), else_read: (TermRef, Type), span: Span) -> Result<Operand> {
        match (&then_value, &else_value) {
            (Operand::Unit, Operand::Unit) => Ok(Operand::Unit),
            (Operand::Place(a), Operand::Place(b)) if a == b => Ok(then_value),
            (Operand::Place(a), Operand::Place(b)) if self.aggregate_plane(*a) && self.aggregate_plane(*b) => {
                let (_, ty_a) = then_read;
                let (_, ty_b) = else_read;
                if !self.types().same(&ty_a, &ty_b) {
                    return Err(Diagnostic::new(span, format!("branches have different types `{}` and `{}`", self.program().type_name(&ty_a), self.program().type_name(&ty_b))));
                }
                let merged = self.merge_planes(&condition, *a, *b, "branch", None)?;
                if self.state.plane(merged).ty != ty_a {
                    self.state.plane_mut(merged).declared = ty_a.clone();
                    self.state.set_type(merged, ty_a);
                }
                Ok(Operand::Place(merged))
            }
            _ => {
                let (ta, ty_a) = then_read;
                let (tb, ty_b) = else_read;
                let ty = if matches!(ty_a, Type::Integer) { ty_b.clone() } else { ty_a.clone() };
                if !self.types().same(&ty_a, &ty_b) && !matches!(ty_a, Type::Integer) && !matches!(ty_b, Type::Integer) {
                    return Err(Diagnostic::new(span, format!("branches have different types `{}` and `{}`", self.program().type_name(&ty_a), self.program().type_name(&ty_b))));
                }
                let value = self.fresh("branch");
                self.state.assume(condition.clone().implies(Prop::eq(value.clone(), ta)));
                self.state.assume(condition.not().implies(Prop::eq(value.clone(), tb)));
                Ok(Operand::Value(value, ty))
            }
        }
    }

    fn while_loop(&mut self, condition: &Expr, body: &ast::Block, span: Span) -> Result<Flow> {
        let modified = self.modified_planes(body)?;
        for plane in &modified {
            self.state.havoc(*plane);
        }
        for plane in &modified {
            let root = self.state.ancestors(*plane).last().copied().unwrap_or(*plane);
            self.assume_well_formed(root)?;
        }
        self.reassume_maintained()?;
        self.snapshots.push(self.state.clone());
        let saved_maintained = self.maintained.clone();
        let cond = self.eval_condition(condition)?;
        self.state.assume(cond.clone());
        self.loops.push(LoopContext { scope_depth: self.scopes.len(), broke: false });
        let outcome = self.block_with_flow(body);
        let before = self.snapshots.pop().expect("loop snapshot");
        let (_, flow) = outcome?;
        let broke = self.loops.pop().expect("loop").broke;
        if flow == Flow::Next {
            self.check_maintained_all(span)?;
        }
        self.state = before;
        self.maintained = saved_maintained;
        if !broke {
            let cond = self.eval_condition(condition)?;
            self.state.assume(cond.not());
        }
        Ok(Flow::Next)
    }

    pub fn fact_applies(&self, fact: &Maintained) -> bool {
        fact.reads.iter().all(|plane| self.state.planes.contains_key(plane) && !matches!(self.state.plane(*plane).content, Content::Moved))
    }

    fn reassume_maintained(&mut self) -> Result<()> {
        let maintained: Vec<Maintained> = self.maintained.iter().filter(|fact| self.fact_applies(fact)).cloned().collect();
        for fact in &maintained {
            let saved = std::mem::replace(&mut self.scopes, fact.scopes.clone());
            let prop = self.eval_prop(&fact.proposition);
            self.scopes = saved;
            self.state.assume(prop?);
        }
        Ok(())
    }

    fn check_maintained_all(&mut self, span: Span) -> Result<()> {
        let maintained = self.maintained.clone();
        for fact in &maintained {
            if self.lifted.contains(&FactKey::Local(fact.name.clone().unwrap_or_default())) || !self.fact_applies(fact) {
                continue;
            }
            let saved = std::mem::replace(&mut self.scopes, fact.scopes.clone());
            let prop = self.eval_prop(&fact.proposition);
            self.scopes = saved;
            let prop = prop?;
            self.prove(&prop, span, &format!("loop keeps fact `{}`", fact.name.clone().unwrap_or_else(|| "<anonymous>".to_owned())))?;
        }
        Ok(())
    }

    fn modified_planes(&mut self, body: &ast::Block) -> Result<Vec<PlaneId>> {
        let mut targets = Vec::new();
        collect_modified(body, &mut targets);
        let mut planes = Vec::new();
        for target in targets {
            let saved = self.state.clone();
            let root = self.modified_root(&target);
            self.state = saved;
            if let Some(root) = root.filter(|root| self.state.planes.contains_key(root) && self.state.plane(*root).writable) {
                if !planes.contains(&root) {
                    planes.push(root);
                }
            }
        }
        Ok(planes)
    }

    fn modified_root(&mut self, target: &Expr) -> Option<PlaneId> {
        let (place, method) = match &target.kind {
            ExprKind::MethodCall { receiver, method, .. } => (&**receiver, Some(&method.name)),
            _ => (target, None),
        };
        let mut calls = false;
        crate::check::panics::walk_expr(place, &mut |e| calls |= matches!(e.kind, ExprKind::Call { .. } | ExprKind::MethodCall { .. }));
        if calls {
            return None;
        }
        let plane = match self.eval(place).ok()? {
            Operand::Place(plane) | Operand::Ref(_, plane) => plane,
            _ => return None,
        };
        if let Some(name) = method {
            if !matches!(self.receiver_kind(plane, name, target.span)?, ast::Receiver::Value | ast::Receiver::Mutable) {
                return None;
            }
        }
        Some(match self.state.plane(plane).parent.clone() {
            Some((parent, Link::Element(_))) => parent,
            _ => plane,
        })
    }

    fn receiver_kind(&mut self, plane: PlaneId, name: &str, span: Span) -> Option<ast::Receiver> {
        let mut current = plane;
        loop {
            let ty = self.state.plane(current).ty.clone();
            if let Some((id, _, _)) = self.lookup_method(&ty, name) {
                return Some(self.program().fn_decl(id).receiver);
            }
            current = self.deref_plane(current, span).ok()?;
        }
    }

    pub fn update(&mut self, facts: &[Expr], with: &[Expr], body: &ast::Block, span: Span) -> Result<Operand> {
        let keys: Vec<FactKey> = facts.iter().map(|f| self.fact_key(f)).collect::<Result<_>>()?;
        self.snapshots.push(self.state.clone());
        let saved_lifted = self.lifted.clone();
        self.lifted.extend(keys.iter().cloned());
        let outcome = self.block_with_flow(body);
        let snapshot = self.snapshots.pop().expect("update snapshot");
        let (value, flow) = outcome?;
        self.lifted = saved_lifted;
        if flow == Flow::Diverged {
            return Ok(Operand::Never);
        }
        let saved_old = self.old.replace(snapshot);
        for clause in with {
            let prop = self.eval_prop(clause)?;
            self.prove(&prop, clause.span, "update result")?;
            self.state.assume(prop);
        }
        self.old = saved_old;
        for key in &keys {
            let carrier = match key {
                FactKey::Type { plane, .. } | FactKey::Attached { plane, .. } => Some(*plane),
                FactKey::Local(_) => None,
            };
            if carrier.is_some_and(|plane| matches!(self.state.plane(plane).content, Content::Moved)) {
                continue;
            }
            let prop = self.fact_prop(key, span)?;
            self.prove(&prop, span, &format!("update re-establishes `{}`", self.fact_name(key)))?;
            self.state.assume(prop);
        }
        Ok(value)
    }
}

fn planes_of(value: &Operand) -> Vec<PlaneId> {
    match value {
        Operand::Place(plane) | Operand::Ref(_, plane) => vec![*plane],
        _ => Vec::new(),
    }
}

fn collect_modified(block: &ast::Block, out: &mut Vec<Expr>) {
    for stmt in &block.stmts {
        match &stmt.kind {
            StmtKind::Assign { target, value } => {
                out.push(target.clone());
                collect_modified_expr(value, out);
            }
            StmtKind::Let { init, .. } => collect_modified_expr(init, out),
            StmtKind::While { body, .. } => collect_modified(body, out),
            StmtKind::Expr { expr, .. } => collect_modified_expr(expr, out),
            StmtKind::Return(Some(expr)) => collect_modified_expr(expr, out),
            StmtKind::Return(None) | StmtKind::Break | StmtKind::Continue | StmtKind::Fact(_) | StmtKind::Prop { .. } => {}
        }
    }
    if let Some(tail) = &block.tail {
        collect_modified_expr(tail, out);
    }
}

fn collect_modified_expr(expr: &Expr, out: &mut Vec<Expr>) {
    match &expr.kind {
        ExprKind::Unary(ast::UnaryOp::Ref(ast::RefKind::Mutable), inner) => out.push((**inner).clone()),
        ExprKind::MethodCall { receiver, args, .. } => {
            out.push(expr.clone());
            collect_modified_expr(receiver, out);
            args.iter().for_each(|a| collect_modified_expr(a, out));
        }
        ExprKind::Call { callee, args } => {
            if let ExprKind::Path(path) = &callee.kind {
                if path.segments.len() == 1 && matches!(path.segments[0].name.name.as_str(), "drop" | "swap_types" | "forget") {
                    args.iter().for_each(|a| out.push(a.clone()));
                }
            }
            args.iter().for_each(|a| collect_modified_expr(a, out));
        }
        ExprKind::Block(block) | ExprKind::Update { body: block, .. } => collect_modified(block, out),
        ExprKind::If { condition, then, otherwise } => {
            collect_modified_expr(condition, out);
            collect_modified(then, out);
            if let Some(otherwise) = otherwise {
                collect_modified_expr(otherwise, out);
            }
        }
        ExprKind::Binary(_, a, b) => {
            collect_modified_expr(a, out);
            collect_modified_expr(b, out);
        }
        ExprKind::Unary(_, inner) | ExprKind::Cast(inner, _) | ExprKind::Field(inner, _) => collect_modified_expr(inner, out),
        ExprKind::Index(a, b) => {
            collect_modified_expr(a, out);
            collect_modified_expr(b, out);
        }
        ExprKind::StructLit { fields, .. } => fields.iter().for_each(|(_, e)| collect_modified_expr(e, out)),
        _ => {}
    }
}

use crate::check::eval::Operand;
use crate::check::state::{self, Content, Link, PlaneId};
use crate::check::Ctx;
use crate::diagnostics::{Diagnostic, Result};
use crate::logic::term::{Prop, TermRef, store, select, var, variables};
use crate::model::decls::{FnDecl, Owner};
use crate::model::types::Type;
use crate::source::Span;
use crate::syntax::ast::{self, Block, Expr, ExprKind, Pattern, RefKind, StmtKind, UnaryOp};

#[derive(Clone)]
pub enum Written {
    Plane(PlaneId),
    Element(PlaneId, TermRef),
    Range(PlaneId, TermRef, TermRef),
}

impl Written {
    pub fn plane(&self) -> PlaneId {
        match self {
            Written::Plane(plane) | Written::Element(plane, _) | Written::Range(plane, ..) => *plane,
        }
    }
}

impl<'a> Ctx<'a> {
    pub fn callee_writes(&mut self, decl: &FnDecl, writable: &[PlaneId]) -> Result<Vec<Written>> {
        if !decl.modifies.is_empty() {
            return self.declared_writes(&decl.modifies);
        }
        let returns_mutable = matches!(decl.ret, Type::Ref(RefKind::Mutable, _));
        match &decl.body {
            ast::FnBody::Block(body) | ast::FnBody::Lemma(body) if !returns_mutable => Ok(self.body_writes(body)),
            _ => Ok(writable.iter().map(|plane| Written::Plane(*plane)).collect()),
        }
    }

    pub fn declared_writes(&mut self, modifies: &[Expr]) -> Result<Vec<Written>> {
        let saved_old = self.old.replace(self.state.clone());
        let in_proposition = std::mem::replace(&mut self.in_proposition, true);
        let mut writes = Vec::new();
        let outcome = (|| {
            for place in modifies {
                writes.push(self.declared_write(place)?);
            }
            Ok(())
        })();
        self.in_proposition = in_proposition;
        self.old = saved_old;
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
                let (high, _) = self.eval_value(high)?;
                Ok(Written::Range(array, low, high))
            }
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
        let in_proposition = std::mem::replace(&mut self.in_proposition, true);
        let expected = self.expected.take();
        let mut writes: Vec<Written> = Vec::new();
        for target in &targets {
            if let Some(write) = self.written_place(target) {
                if !matches!(&write, Written::Plane(plane) if writes.iter().any(|w| matches!(w, Written::Plane(p) if p == plane))) {
                    writes.push(write);
                }
            }
        }
        self.expected = expected;
        self.in_proposition = in_proposition;
        let mut written_vars = Vec::new();
        for write in &writes {
            let mut terms = Vec::new();
            for plane in self.state.subtree(write.plane()) {
                state::plane_terms(self.state.plane(plane), &mut terms);
            }
            terms.iter().for_each(|t| variables(t, &mut written_vars));
        }
        writes
            .into_iter()
            .map(|write| match write {
                Written::Element(array, index) => {
                    let mut vars = Vec::new();
                    variables(&index, &mut vars);
                    if vars.iter().any(|v| written_vars.contains(v)) { Written::Plane(array) } else { Written::Element(array, index) }
                }
                other => other,
            })
            .collect()
    }

    fn written_place(&mut self, target: &Expr) -> Option<Written> {
        match &target.kind {
            ExprKind::MethodCall { receiver, method, .. } => {
                if contains_call(receiver) {
                    return None;
                }
                let plane = self.place_plane(receiver)?;
                let (receiver, kind) = self.method_receiver(plane, &method.name, target.span)?;
                matches!(kind, ast::Receiver::Value | ast::Receiver::Mutable).then_some(Written::Plane(receiver))
            }
            ExprKind::Index(base, index) => {
                if contains_call(base) {
                    return None;
                }
                let array = self.place_plane(base)?;
                let array = self.auto_deref(array, base.span).ok()?;
                if !matches!(self.state.plane(array).content, Content::Array { .. }) {
                    return None;
                }
                if contains_call(index) {
                    return Some(Written::Plane(array));
                }
                match self.eval_value(index) {
                    Ok((index, _)) => Some(Written::Element(array, index)),
                    Err(_) => Some(Written::Plane(array)),
                }
            }
            ExprKind::Cast(inner, _) => {
                if contains_call(inner) {
                    return None;
                }
                let plane = self.place_plane(inner)?;
                self.owned(plane).then_some(Written::Plane(plane))
            }
            ExprKind::Unary(UnaryOp::Ref(RefKind::Mutable), pointee) if matches!(pointee.kind, ExprKind::Unary(UnaryOp::Deref, _)) => {
                let ExprKind::Unary(UnaryOp::Deref, pointer) = &pointee.kind else { unreachable!() };
                if contains_call(pointer) {
                    return None;
                }
                match self.eval(pointer).ok()? {
                    Operand::Ref(RefKind::Mutable, plane) => Some(Written::Plane(plane)),
                    Operand::Place(pointer) if self.state.plane(pointer).ty.members().iter().any(|m| matches!(m, Type::Ref(RefKind::Mutable, _))) => self.state.target(pointer).map(Written::Plane),
                    _ => None,
                }
            }
            _ => {
                if contains_call(target) {
                    return None;
                }
                Some(Written::Plane(self.place_plane(target)?))
            }
        }
    }

    fn place_plane(&mut self, expr: &Expr) -> Option<PlaneId> {
        match self.eval(expr).ok()? {
            Operand::Place(plane) | Operand::Ref(_, plane) => Some(plane),
            _ => None,
        }
    }

    fn method_receiver(&mut self, plane: PlaneId, name: &str, span: Span) -> Option<(PlaneId, ast::Receiver)> {
        let mut current = plane;
        loop {
            let ty = self.state.plane(current).ty.clone();
            if let Some((id, _, _)) = self.lookup_method(&ty, name) {
                return Some((current, self.program().fn_decl(id).receiver));
            }
            current = self.deref_plane(current, span).ok()?;
        }
    }

    pub fn apply_writes(&mut self, writes: &[Written]) -> Result<()> {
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
            let Written::Plane(plane) = write else { continue };
            if !self.state.planes.contains_key(plane) {
                continue;
            }
            for pointer in self.state.owned(*plane) {
                if let Some(pair) = self.reseat(pointer) {
                    reseated.push(pair);
                }
            }
            self.state.havoc(*plane);
            let root = self.state.ancestors(*plane).last().copied().unwrap_or(*plane);
            if !roots.contains(&root) {
                roots.push(root);
            }
        }
        for write in writes {
            let (array, index, range) = match write {
                Written::Plane(_) => continue,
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
            match (index, range) {
                (Some(index), _) => {
                    let name = self.state.plane(plane).name.clone();
                    let value = self.fresh(&name);
                    let tag = self.fresh(&format!("typeof({name}[])"));
                    self.state.plane_mut(plane).content = Content::Array { values: store(values, index.clone(), value), types: store(types, index, tag) };
                }
                (None, Some((low, high))) => {
                    let name = self.state.plane(plane).name.clone();
                    let fresh_values = self.fresh(&name);
                    let fresh_types = self.fresh(&format!("typeof({name}[])"));
                    let i = self.state.symbols.borrow_mut().fresh("i");
                    let position = var(i);
                    let outside = Prop::or([Prop::Lt(position.clone(), low), Prop::Le(high, position.clone())]);
                    let kept = Prop::and([Prop::eq(select(fresh_values.clone(), position.clone()), select(values, position.clone())), Prop::eq(select(fresh_types.clone(), position.clone()), select(types, position))]);
                    self.state.assume(Prop::forall(i, outside.implies(kept)));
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
        if self.frame.is_none() || !self.covered(&Written::Plane(plane), span)? {
            if self.frame.is_some() {
                return Err(Diagnostic::new(span, format!("`{}` is written here, but `modifies` does not declare it", self.state.plane(plane).name)));
            }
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
        let selection = match write {
            Written::Plane(plane) => self.element_of(*plane).map(|(array, index)| Written::Element(array, index)),
            other => Some(other.clone()),
        };
        let Some(selection) = selection else { return Ok(false) };
        for declared in &frame {
            let goal = match (&selection, declared) {
                (Written::Element(array, index), Written::Element(declared_array, declared_index)) if array == declared_array => Prop::eq(index.clone(), declared_index.clone()),
                (Written::Element(array, index), Written::Range(declared_array, low, high)) if array == declared_array => Prop::and([Prop::Le(low.clone(), index.clone()), Prop::Lt(index.clone(), high.clone())]),
                (Written::Range(array, low, high), Written::Range(declared_array, declared_low, declared_high)) if array == declared_array => {
                    Prop::and([Prop::Le(declared_low.clone(), low.clone()), Prop::Le(high.clone(), declared_high.clone())])
                }
                _ => continue,
            };
            self.prove(&goal, span, "the write stays within the declared `modifies`")?;
            return Ok(true);
        }
        Ok(false)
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

fn contains_call(expr: &Expr) -> bool {
    let mut found = false;
    crate::check::panics::walk_expr(expr, &mut |e| found |= matches!(e.kind, ExprKind::Call { .. } | ExprKind::MethodCall { .. }));
    found
}

fn collect_block(block: &Block, out: &mut Vec<Expr>, aliases: &mut Vec<(String, Expr)>) {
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
                        aliases.retain(|(alias, _)| alias != &name.name);
                        if is_place(init) {
                            aliases.push((name.name.clone(), rebase(init, aliases)));
                        }
                    }
                    Pattern::Destructure(_) => out.push(rebase(init, aliases)),
                }
            }
            StmtKind::Let { init, .. } => collect_expr(init, out, aliases),
            StmtKind::While { condition, body } => {
                collect_expr(condition, out, aliases);
                collect_block(body, out, aliases);
            }
            StmtKind::Expr { expr, .. } | StmtKind::Return(Some(expr)) => collect_expr(expr, out, aliases),
            StmtKind::Return(None) | StmtKind::Break | StmtKind::Continue | StmtKind::Fact(_) | StmtKind::Prop { .. } => {}
        }
    }
    if let Some(tail) = &block.tail {
        collect_expr(tail, out, aliases);
    }
}

fn collect_expr(expr: &Expr, out: &mut Vec<Expr>, aliases: &mut Vec<(String, Expr)>) {
    match &expr.kind {
        ExprKind::Unary(UnaryOp::Ref(kind), inner) => {
            if *kind == RefKind::Mutable {
                out.push(rebase(inner, aliases));
            }
            match &inner.kind {
                ExprKind::Cast(subject, _) => collect_expr(subject, out, aliases),
                _ => collect_expr(inner, out, aliases),
            }
        }
        ExprKind::MethodCall { receiver, args, .. } => {
            out.push(rebase(expr, aliases));
            collect_expr(receiver, out, aliases);
            args.iter().for_each(|a| collect_argument(a, out, aliases));
        }
        ExprKind::Call { callee, args } => {
            if let ExprKind::Path(path) = &callee.kind {
                if path.segments.len() == 1 && matches!(path.segments[0].name.name.as_str(), "drop" | "swap_types" | "forget") {
                    args.iter().for_each(|a| out.push(rebase(a, aliases)));
                }
            }
            args.iter().for_each(|a| collect_argument(a, out, aliases));
        }
        ExprKind::Cast(inner, _) => {
            out.push(rebase(expr, aliases));
            collect_expr(inner, out, aliases);
        }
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

fn collect_argument(arg: &Expr, out: &mut Vec<Expr>, aliases: &mut Vec<(String, Expr)>) {
    if is_place(arg) {
        let pointee = Expr { span: arg.span, kind: ExprKind::Unary(UnaryOp::Deref, Box::new(rebase(arg, aliases))) };
        out.push(Expr { span: arg.span, kind: ExprKind::Unary(UnaryOp::Ref(RefKind::Mutable), Box::new(pointee)) });
    }
    collect_expr(arg, out, aliases);
}

fn is_place(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Path(path) => path.segments.len() == 1,
        ExprKind::SelfValue => true,
        ExprKind::Field(inner, _) | ExprKind::Index(inner, _) | ExprKind::Unary(UnaryOp::Deref | UnaryOp::Ref(_), inner) | ExprKind::Cast(inner, _) => is_place(inner),
        _ => false,
    }
}

fn rebase(expr: &Expr, aliases: &[(String, Expr)]) -> Expr {
    let kind = match &expr.kind {
        ExprKind::Path(path) if path.segments.len() == 1 => match aliases.iter().rev().find(|(alias, _)| *alias == path.segments[0].name.name) {
            Some((_, target)) => return target.clone(),
            None => return expr.clone(),
        },
        ExprKind::Field(inner, name) => ExprKind::Field(Box::new(rebase(inner, aliases)), name.clone()),
        ExprKind::Index(inner, index) => ExprKind::Index(Box::new(rebase(inner, aliases)), index.clone()),
        ExprKind::Unary(op, inner) => ExprKind::Unary(*op, Box::new(rebase(inner, aliases))),
        ExprKind::Cast(inner, ty) => ExprKind::Cast(Box::new(rebase(inner, aliases)), ty.clone()),
        ExprKind::MethodCall { receiver, method, generics, args } => ExprKind::MethodCall { receiver: Box::new(rebase(receiver, aliases)), method: method.clone(), generics: generics.clone(), args: args.clone() },
        _ => return expr.clone(),
    };
    Expr { span: expr.span, kind }
}

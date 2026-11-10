
use crate::check::state::{Content, PlaneId, State};
use crate::check::{Ctx, Local};
use crate::check::floats::{rational_term, truth};
use crate::diagnostics::{Diagnostic, Result};
use crate::logic::term::{Func, Prop, Term, TermRef, app, int, named, select};
use crate::model::decls::*;
use crate::model::resolve::scope::{GenericInScope, Resolved};
use crate::model::types::*;
use crate::source::Span;
use crate::syntax::ast::{self, BinaryOp, Expr, ExprKind, RefKind, UnaryOp};

const UNFOLDING_DEPTH: usize = 2;

#[derive(Clone)]
pub enum Operand {
    Place(PlaneId),
    Value(TermRef, Type),
    Ref(RefKind, PlaneId),
    Type(Type),
    TypeTag(TermRef),
    Fn(Callee),
    Prop(PropId),
    Variant(Type, String),
    Unit,
    Never,
}

#[derive(Clone)]
pub struct Callee {
    pub id: FnId,
    pub bindings: Vec<(ParamId, GenericArg)>,
    pub receiver: Option<PlaneId>,
    pub self_type: Option<Type>,
    pub explicit: Vec<ast::GenericArg>,
}

impl Ctx<'_> {
    pub fn eval_expecting(&mut self, expr: &Expr, expected: Option<Type>) -> Result<Operand> {
        self.expected = expected;
        let result = self.eval(expr);
        self.expected = None;
        result
    }

    pub fn eval(&mut self, expr: &Expr) -> Result<Operand> {
        let operand = self.evaluated(expr)?;
        self.decide(expr, &operand);
        Ok(operand)
    }

    fn decide(&mut self, expr: &Expr, operand: &Operand) {
        let ty = match operand {
            _ if self.specifying() || self.ghost || self.in_old => None,
            Operand::Place(plane) => Some(self.state.plane(*plane).ty.clone()),
            Operand::Value(_, ty) => Some(ty.clone()),
            Operand::Ref(kind, plane) => Some(Type::Ref(*kind, Box::new(self.state.plane(*plane).ty.clone()))),
            Operand::Unit => Some(Type::Unit),
            Operand::Never => Some(Type::Never),
            _ => None,
        };
        if let Some(ty) = ty {
            self.program().decided.lock().expect("decided types").entry((expr.span, std::mem::discriminant(&expr.kind))).or_insert_with(|| ty.erase_places());
        }
    }

    fn evaluated(&mut self, expr: &Expr) -> Result<Operand> {
        let expected = self.expected.take();
        if let Some(result) = self.ideal_call(expr) {
            return result;
        }
        match &expr.kind {
            ExprKind::Call { callee, args } => {
                let callee = self.eval(callee)?;
                self.expected = expected;
                let result = self.call_operand(callee, args, expr.span);
                self.expected = None;
                return result;
            }
            ExprKind::Block(_) | ExprKind::If { .. } | ExprKind::Update { .. } | ExprKind::StructLit { .. } | ExprKind::Match { .. } | ExprKind::Path(_) | ExprKind::Associated(..) => self.expected = expected,
            _ => {}
        }
        match &expr.kind {
            ExprKind::Integer(value) => Ok(Operand::Value(int(value.clone()), Type::Integer)),
            ExprKind::Rational(value) => Ok(Operand::Value(rational_term(value), Type::Rational)),
            ExprKind::Char(_) | ExprKind::Interpolated(_) | ExprKind::List(_) => Err(Diagnostic::new(expr.span, "this only exists in ideal code")),
            ExprKind::Bool(value) => Ok(Operand::Value(std::sync::Arc::new(if *value { Term::True } else { Term::False }), self.bool_type())),
            ExprKind::Str(text) => Ok(Operand::Place(self.string_literal(text, expr.span)?)),
            ExprKind::Slice { .. } => Err(Diagnostic::new(expr.span, "a slice must be borrowed: write `&a[low..high]`")),
            ExprKind::Unit => Ok(Operand::Unit),
            ExprKind::SelfValue => self.self_plane.map(Operand::Place).ok_or_else(|| Diagnostic::new(expr.span, "`self` is not available here")),
            ExprKind::Path(path) => {
                let expected = self.expected.take();
                let operand = self.eval_path(path)?;
                self.bare_variant(operand, expected, expr.span)
            }
            ExprKind::Associated(ty, segments) => {
                let expected = self.expected.take();
                let ty = self.lower_type(ty)?;
                let operand = self.associated(ty, segments, expr.span)?;
                self.bare_variant(operand, expected, expr.span)
            }
            ExprKind::Field(base, name) => {
                let base = self.eval(base)?;
                self.field_of(base, &name.name, expr.span)
            }
            ExprKind::Index(base, index) => {
                let base = self.eval(base)?;
                let (index, index_type) = self.eval_value(index)?;
                if !self.types().is_integral(&index_type) {
                    return Err(Diagnostic::new(expr.span, "index must be an integer"));
                }
                let array = self.array_of(base, expr.span)?;
                if !self.in_proposition {
                    let length = self.array_length(array).ok_or_else(|| Diagnostic::new(expr.span, format!("the length of `{}` is not known", self.view().plane(array).name)))?;
                    self.prove(&Prop::and([Prop::Le(int(0), index.clone()), Prop::Lt(index.clone(), length)]), expr.span, "the index is within bounds")?;
                }
                Ok(Operand::Place(self.element_plane(array, index, expr.span)?))
            }
            ExprKind::Call { .. } => unreachable!(),
            ExprKind::MethodCall { receiver, method, generics, args } => {
                let receiver = self.eval(receiver)?;
                self.method_call(receiver, method, generics, args, expr.span)
            }
            ExprKind::Unary(op, operand) => self.unary(*op, operand, expr.span),
            ExprKind::Binary(op, left, right) => self.binary(*op, left, right, expr.span),
            ExprKind::Cast(inner, ty) => {
                let inner = self.eval(inner)?;
                if let Some(variant) = self.variant_name(&inner, ty) {
                    let Operand::Place(plane) = inner else { unreachable!() };
                    let payload = self.variant_payload(plane, &variant, expr.span)?;
                    if !self.in_old && !self.specifying() {
                        let subject = self.state.plane(plane).ty.clone();
                        if let Some(Some(payload_type)) = self.types().variants(&subject).and_then(|variants| variants.into_iter().find(|(v, _)| *v == variant).map(|(_, p)| p)) {
                            self.state.plane_mut(payload).declared = payload_type.clone();
                            self.state.set_type(payload, payload_type);
                            self.assume_well_formed(payload)?;
                        }
                        self.state.plane_mut(payload).parent = None;
                        self.state.plane_mut(payload).writable = true;
                        self.consume(plane, expr.span)?;
                    }
                    return Ok(Operand::Place(payload));
                }
                let ty = self.lower_type(ty)?;
                self.cast(inner, ty, expr.span)
            }
            ExprKind::Is(..) | ExprKind::Forall { .. } => {
                let prop = self.eval_condition(expr)?;
                Ok(self.materialize_prop(prop, expr.span))
            }
            ExprKind::TypeOf(inner) => {
                let operand = self.eval(inner)?;
                match operand {
                    Operand::Place(plane) => {
                        self.record_read(plane);
                        let term = if self.in_old { self.old_type_term(plane) } else { self.state.type_term(plane) };
                        Ok(Operand::TypeTag(term))
                    }
                    Operand::Value(_, ty) => Ok(Operand::TypeTag(self.state.tag(&ty))),
                    Operand::Unit => Ok(Operand::TypeTag(self.state.tag(&Type::Unit))),
                    _ => Err(Diagnostic::new(expr.span, "`typeof` needs a place or value")),
                }
            }
            ExprKind::Old(inner) => {
                if self.pre_state {
                    let span = expr.span;
                    return self.eval(inner).and_then(|operand| match operand {
                        Operand::Place(plane) => self.read(Operand::Place(plane), span).map(|(term, ty)| Operand::Value(term, ty)),
                        other => Ok(other),
                    });
                }
                if self.old.is_none() {
                    return Err(Diagnostic::new(expr.span, "`old` is only meaningful in postconditions and update blocks"));
                }
                let span = expr.span;
                self.in_old_state(|ctx| {
                    ctx.eval(inner).and_then(|operand| match operand {
                        Operand::Place(plane) => ctx.read(Operand::Place(plane), span).map(|(term, ty)| Operand::Value(term, ty)),
                        other => Ok(other),
                    })
                })
            }
            ExprKind::Plane(_) => Err(Diagnostic::new(expr.span, "`plane(...)` is not supported yet")),
            ExprKind::Type(ty) => Ok(Operand::Type(self.lower_type(ty)?)),
            ExprKind::StructLit { ty, fields } => {
                let ty = self.lower_type_inferring(ty)?;
                let expected = self.expected.take();
                self.struct_literal(ty, fields, expected, expr.span)
            }
            ExprKind::Block(block) => self.block(block),
            ExprKind::If { condition, then, otherwise } => self.if_expr(condition, then, otherwise.as_deref(), expr.span),
            ExprKind::Update { facts, with, body } => self.update(facts, with, body, expr.span),
            ExprKind::Match { scrutinee, arms } => {
                let expected = self.expected.take();
                let plane = match self.eval(scrutinee)? {
                    Operand::Place(plane) | Operand::Ref(_, plane) => plane,
                    _ => return Err(Diagnostic::new(scrutinee.span, "a runtime `match` needs a place; bind the value with `let` first")),
                };
                let plane = self.auto_deref(plane, scrutinee.span)?;
                let ty = self.view().plane(plane).ty.clone();
                let variants = self.types().variants(&ty).ok_or_else(|| Diagnostic::new(scrutinee.span, format!("`{}` is not a pattern type", self.program().type_name(&ty))))?;
                let names: Vec<String> = variants.into_iter().map(|(name, _)| name).collect();
                let desugared = crate::syntax::desugar::match_to_if(scrutinee, arms, &names, expr.span)?;
                self.eval_expecting(&desugared, expected)
            }
        }
    }

    fn variant_name(&self, operand: &Operand, ty: &ast::TypeExpr) -> Option<String> {
        let Operand::Place(plane) = operand else { return None };
        let ast::TypeKind::Path(path) = &ty.kind else { return None };
        let [segment] = path.segments.as_slice() else { return None };
        let variants = self.types().variants(&self.view().plane(*plane).ty)?;
        variants.iter().any(|(v, _)| *v == segment.name.name).then(|| segment.name.name.clone())
    }

    fn old_type_term(&mut self, plane: PlaneId) -> TermRef {
        let state = self.state_for(plane);
        match &state.plane(plane).type_term {
            Some(term) => term.clone(),
            None => state.tag(&state.plane(plane).ty),
        }
    }

    pub fn state_for(&self, _plane: PlaneId) -> &State {
        &self.state
    }

    pub fn in_old_state<T>(&mut self, f: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        let mut snapshot = self.old.take().expect("old snapshot");
        std::mem::swap(&mut self.state, &mut snapshot);
        self.old = Some(snapshot);
        let previous = (std::mem::replace(&mut self.in_old, true), std::mem::replace(&mut self.swapped, true));
        let base = self.state.hyps.len();
        let result = f(self);
        let added: Vec<Prop> = self.state.hyps[base..].to_vec();
        self.in_old = previous.0;
        self.swapped = previous.1;
        let mut current = self.old.take().expect("current state");
        std::mem::swap(&mut self.state, &mut current);
        self.old = Some(current);
        for hyp in added {
            self.state.assume(hyp);
        }
        result
    }

    fn bare_variant(&mut self, operand: Operand, expected: Option<Type>, span: Span) -> Result<Operand> {
        match operand {
            Operand::Variant(ty, variant) => {
                let payload = self.types().variants(&ty).and_then(|variants| variants.into_iter().find(|(v, _)| *v == variant).map(|(_, p)| p));
                match payload {
                    Some(None) => self.construct_variant(ty, &variant, &[], expected, span),
                    _ => Ok(Operand::Variant(ty, variant)),
                }
            }
            other => Ok(other),
        }
    }

    fn string_literal(&mut self, text: &str, span: Span) -> Result<PlaneId> {
        let ty = self.str_type(span)?;
        let plane = self.materialize("\"...\"", &ty, None);
        self.resolve_subtree(plane, Some(plane));
        self.expand(plane)?;
        let len = self.state.field(plane, "len").expect("str len");
        let value = self.state.value(len);
        self.state.assume(Prop::eq(value, int(text.len() as i64)));
        let data = self.state.field(plane, "data").expect("str data");
        let module = self.program().module_paths.iter().position(|p| p == &["std".to_owned(), "str".to_owned()]);
        if let Some(ItemRef::Prop(utf8)) = module.and_then(|k| self.program().namespaces[k].items.get("utf8").copied()) {
            let encoded = self.expand_prop_with(utf8, vec![Operand::Place(data), Operand::Place(len)], span)?;
            self.state.assume(encoded);
        }
        Ok(plane)
    }

    pub fn str_type(&self, span: Span) -> Result<Type> {
        match self.program().prelude.get("str") {
            Some(ItemRef::Type(id)) => Ok(Type::Named(*id, Vec::new())),
            _ => Err(Diagnostic::new(span, "string literals need `std::str`")),
        }
    }

    fn slice(&mut self, base: &Expr, low: &Expr, high: &Expr, kind: RefKind, span: Span) -> Result<Operand> {
        if kind == RefKind::Mutable {
            return Err(Diagnostic::new(span, "mutable slices are not supported yet"));
        }
        let base = self.eval(base)?;
        let mut array = match base {
            Operand::Place(plane) | Operand::Ref(_, plane) => plane,
            _ => return Err(Diagnostic::new(span, "only places can be sliced")),
        };
        let mut is_pointer = Prop::True;
        loop {
            let ty = self.view().plane(array).ty.clone();
            let pointer = match &ty {
                Type::Ref(..) | Type::Unique(..) | Type::Shared(..) => Some(ty.clone()),
                Type::Union(members) => members.iter().find(|m| matches!(m, Type::Ref(..) | Type::Unique(..) | Type::Shared(..))).cloned(),
                _ => None,
            };
            match pointer {
                Some(pointer) => {
                    if matches!(ty, Type::Union(_)) {
                        is_pointer = Prop::and([is_pointer, Prop::eq(self.state.type_term(array), self.state.tag(&pointer))]);
                    }
                    self.record_read(array);
                    self.check_alive(array, span)?;
                    array = self.view().target(array).ok_or_else(|| Diagnostic::new(span, "pointer has no known target"))?;
                }
                None => break,
            }
        }
        let (low, low_type) = self.eval_value(low)?;
        let (high, high_type) = self.eval_value(high)?;
        if !self.types().is_integral(&low_type) || !self.types().is_integral(&high_type) {
            return Err(Diagnostic::new(span, "slice bounds must be integers"));
        }
        let length = self.array_length(array).ok_or_else(|| Diagnostic::new(span, format!("`{}` cannot be sliced", self.view().plane(array).name)))?;
        let in_bounds = Prop::or([Prop::and([is_pointer, Prop::Le(high.clone(), length)]), Prop::eq(low.clone(), high.clone())]);
        self.prove(&Prop::and([Prop::Le(int(0), low.clone()), Prop::Le(low.clone(), high.clone()), in_bounds]), span, "slice bounds lie within the array")?;
        let element = self.element_type(array).expect("array element");
        let Content::Array { values, types } = self.view().plane(array).content.clone() else { return Err(Diagnostic::new(span, "only arrays can be sliced")) };
        let (values, types) = if *low == Term::Int(0.into()) {
            (values, types)
        } else {
            let shifted_values = self.fresh("slice");
            let shifted_types = self.fresh("typeof(slice[])");
            let i = self.state.symbols.borrow_mut().fresh("i");
            let index = crate::logic::term::var(i);
            let source = crate::logic::term::add(low.clone(), index.clone());
            self.state.assume(Prop::forall(i, Prop::and([
                Prop::eq(select(shifted_values.clone(), index.clone()), select(values, source.clone())),
                Prop::eq(select(shifted_types.clone(), index), select(types, source)),
            ])));
            (shifted_values, shifted_types)
        };
        let usize_type = self.machine_named("usize");
        let len = self.state.add_plane("slice.len", usize_type, Content::Scalar(crate::logic::term::sub(high, low)), None);
        let ty = Type::ArrayHead { element: Box::new(element), length: Place { root: PlaceRoot::Plane(len.0), projections: Vec::new() } };
        let view = self.state.add_plane("slice", ty, Content::Array { values, types }, None);
        self.state.plane_mut(view).writable = false;
        Ok(Operand::Ref(kind, view))
    }

    fn eval_path(&mut self, path: &ast::Path) -> Result<Operand> {
        if let [single] = path.segments.as_slice() {
            if let Some(local) = self.lookup(&single.name.name) {
                return Ok(match local {
                    Local::Plane(plane) => Operand::Place(plane),
                    Local::Ideal(term, ty) => Operand::Value(term, ty),
                    Local::Prop(prop) => self.materialize_prop(prop, path.span),
                });
            }
            if single.name.name == "result" {
                if let Some(result) = self.result {
                    return Ok(Operand::Place(result));
                }
            }
        }
        let mut scope = self.scope();
        scope.infer_missing = true;
        match scope.resolve_path(path)? {
            Resolved::Item(ItemRef::Fn(id)) => Ok(Operand::Fn(Callee { id, bindings: Vec::new(), receiver: None, self_type: None, explicit: path.segments.last().unwrap().generics.clone() })),
            Resolved::Item(ItemRef::Const(id)) => self.constant(id, path.span),
            Resolved::Item(ItemRef::Prop(id)) => Ok(Operand::Prop(id)),
            Resolved::Item(ItemRef::Type(id)) => {
                let ty = scope.named_type(id, path.segments.last().unwrap())?.substitute_params(&self.bindings);
                Ok(Operand::Type(ty))
            }
            Resolved::Item(ItemRef::Builtin(builtin)) => self.builtin_item(builtin, path.segments.last().unwrap(), path.span),
            Resolved::Item(other) => Err(Diagnostic::new(path.span, format!("{} cannot be used as a value", crate::model::resolve::scope::describe(other)))),
            Resolved::Param(id) => Ok(Operand::Type(Type::Param(id).substitute_params(&self.bindings))),
            Resolved::SelfType => Ok(Operand::Type(self.self_type.clone().ok_or_else(|| Diagnostic::new(path.span, "`Self` is not available here"))?)),
            Resolved::Associated(ty, rest) => {
                let ty = ty.substitute_params(&self.bindings);
                let rest = rest.to_vec();
                self.associated(ty, &rest, path.span)
            }
        }
    }

    fn builtin_item(&mut self, builtin: Builtin, segment: &ast::PathSegment, span: Span) -> Result<Operand> {
        match builtin {
            Builtin::Null | Builtin::Integer | Builtin::Never | Builtin::Unique | Builtin::Shared => {
                Ok(Operand::Type(self.scope().builtin_type(segment)?))
            }
            Builtin::Drop | Builtin::Panic | Builtin::Forget | Builtin::SwapTypes | Builtin::ShareCount | Builtin::SizeOf => {
                Ok(Operand::Fn(Callee { id: FnId(u32::MAX - builtin as u32), bindings: Vec::new(), receiver: None, self_type: None, explicit: segment.generics.clone() }))
            }
            other => Err(Diagnostic::new(span, format!("`{other:?}` cannot be used as a value"))),
        }
    }

    pub fn associated(&mut self, ty: Type, segments: &[ast::PathSegment], span: Span) -> Result<Operand> {
        let [segment] = segments else { return Err(Diagnostic::new(span, "nested associated paths are not supported")) };
        let name = segment.name.name.as_str();
        match (&ty, name) {
            (Type::Null, "null") => return Ok(Operand::Value(int(0), Type::Null)),
            (Type::Integer, "from") => return Ok(Operand::Fn(Callee { id: FnId(u32::MAX - 100), bindings: Vec::new(), receiver: None, self_type: Some(ty), explicit: Vec::new() })),
            (Type::Shape(_), "uninit") => return Ok(Operand::Fn(Callee { id: FnId(u32::MAX - 101), bindings: Vec::new(), receiver: None, self_type: Some(ty), explicit: Vec::new() })),
            _ => {}
        }
        if let Some(variants) = self.types().variants(&ty) {
            if variants.iter().any(|(v, _)| v == name) {
                return Ok(Operand::Variant(ty, name.to_owned()));
            }
        }
        if let Type::Named(id, _) | Type::Machine(id) = &ty {
            let placeholders = self.types().placeholders_of(&ty);
            for (_, imp) in self.program().impls_of(*id) {
                let mut bindings = Vec::new();
                if !self.types().unify_infer(&imp.target, &ty, &mut bindings, &placeholders) {
                    continue;
                }
                if let Some(method) = imp.methods.iter().copied().find(|m| self.program().fn_decl(*m).name == name) {
                    return Ok(Operand::Fn(Callee { id: method, bindings, receiver: None, self_type: Some(ty.clone()), explicit: segment.generics.clone() }));
                }
                if let Some(constant) = imp.consts.iter().copied().find(|c| self.program().const_decl(*c).name == name) {
                    return self.constant(constant, span);
                }
            }
        }
        if let Type::Param(id) = &ty {
            for bound in self.param_bounds(*id) {
                if let Bound::Trait(trait_id, _) = bound {
                    if let Some(method) = self.program().trait_decl(trait_id).methods.iter().copied().find(|m| self.program().fn_decl(*m).name == name) {
                        return Ok(Operand::Fn(Callee { id: method, bindings: Vec::new(), receiver: None, self_type: Some(ty.clone()), explicit: segment.generics.clone() }));
                    }
                }
            }
        }
        Err(Diagnostic::new(span, format!("`{}` has no associated item `{name}`", self.program().type_name(&ty))))
    }

    pub fn param_bounds(&self, id: ParamId) -> Vec<Bound> {
        self.generics.iter().find(|g| g.id == id).map_or(Vec::new(), |g| match &g.kind {
            GenericKind::Type { bounds } => bounds.clone(),
            _ => Vec::new(),
        })
    }

    fn constant(&mut self, id: ConstId, span: Span) -> Result<Operand> {
        let decl = self.program().const_decl(id);
        let (term, ty) = self.eval_value(&decl.value)?;
        let term = self.coerce(term, &ty, &decl.ty.clone(), span)?;
        Ok(Operand::Value(term, if ty.is_literal() { decl.ty.clone() } else { ty }))
    }

    pub fn reveal(&self, ty: &Type, field: &str, span: Span) -> Result<()> {
        let Type::Named(id, _) = ty else { return Ok(()) };
        let decl = self.program().type_decl(*id);
        if decl.opaque && decl.module != self.module && !self.specifying() && !self.ghost {
            return Err(Diagnostic::new(span, format!("`{field}` is hidden: `{}` is opaque outside `{}`", decl.name, self.program().module_path(decl.module))));
        }
        Ok(())
    }

    pub fn field_of(&mut self, base: Operand, name: &str, span: Span) -> Result<Operand> {
        let plane = match base {
            Operand::Place(plane) => plane,
            Operand::Ref(_, plane) => plane,
            Operand::Value(term, ty) => {
                self.reveal(&ty, name, span)?;
                let representative = self.representative(&ty);
                let fields = self.types().struct_fields(&representative).unwrap_or_default();
                return match fields.iter().position(|(field, _, _)| field == name) {
                    Some(k) => Ok(Operand::Value(crate::logic::term::project(&term, k), fields[k].1.clone())),
                    None => Err(Diagnostic::new(span, format!("`{}` has no field `{name}`", self.program().type_name(&ty)))),
                };
            }
            _ => return Err(Diagnostic::new(span, format!("no field `{name}` on this value"))),
        };
        let plane = self.auto_deref(plane, span)?;
        self.reveal(&self.state.plane(plane).ty.clone(), name, span)?;
        self.known_shape(plane, span)?;
        self.expand(plane)?;
        self.record_read(plane);
        match self.view().field(plane, name) {
            Some(field) => Ok(Operand::Place(field)),
            None => Err(Diagnostic::new(span, format!("`{}` of type `{}` has no field `{name}`", self.view().plane(plane).name, self.program().type_name(&self.view().plane(plane).ty)))),
        }
    }

    fn array_of(&mut self, base: Operand, span: Span) -> Result<PlaneId> {
        let plane = match base {
            Operand::Place(plane) | Operand::Ref(_, plane) => plane,
            _ => return Err(Diagnostic::new(span, "only places can be indexed")),
        };
        let plane = self.auto_deref(plane, span)?;
        if !matches!(self.view().plane(plane).content, Content::Array { .. }) {
            return Err(Diagnostic::new(span, format!("`{}` of type `{}` cannot be indexed", self.view().plane(plane).name, self.program().type_name(&self.view().plane(plane).ty))));
        }
        self.record_read(plane);
        Ok(plane)
    }

    pub fn eval_value(&mut self, expr: &Expr) -> Result<(TermRef, Type)> {
        let operand = self.eval(expr)?;
        self.read(operand, expr.span)
    }

    pub fn read(&mut self, operand: Operand, span: Span) -> Result<(TermRef, Type)> {
        match operand {
            Operand::Place(plane) => {
                self.record_read(plane);
                let mut state = self.state_for(plane);
                if let (Some(old), false) = (&self.old, self.swapped) {
                    if self.result.is_some() && state.plane(plane).parent.is_none() && old.planes.contains_key(&plane) {
                        state = old;
                    }
                }
                Ok((state.value(plane), state.plane(plane).ty.clone()))
            }
            Operand::Value(term, ty) => Ok((term, ty)),
            Operand::Ref(kind, plane) => {
                let ty = Type::Ref(kind, Box::new(self.view().plane(plane).ty.clone()));
                Ok((self.fresh(&format!("&{}", self.view().plane(plane).name)), ty))
            }
            Operand::Unit => Ok((int(0), Type::Unit)),
            Operand::Never => Ok((self.uninitialized(), Type::Never)),
            Operand::TypeTag(term) => Ok((term, Type::Unit)),
            Operand::Type(ty) => Err(Diagnostic::new(span, format!("`{}` is a type, not a value", self.program().type_name(&ty)))),
            Operand::Fn(_) | Operand::Variant(..) => Err(Diagnostic::new(span, "functions are not first-class values yet")),
            Operand::Prop(_) => Err(Diagnostic::new(span, "a proposition is not a value")),
        }
    }

    pub fn narrow(&mut self, plane: PlaneId, expected: &Type, span: Span) -> Result<()> {
        let ty = self.view().plane(plane).ty.clone();
        if self.types().same(&ty, expected) {
            return Ok(());
        }
        let owner = self.owner_of(plane);
        let actual = self.resolve_places(&ty, owner);
        let expected_resolved = self.resolve_places(expected, self.self_plane);
        self.narrow_resolved(plane, &actual, &expected_resolved, expected, span)
    }

    pub fn narrow_resolved(&mut self, plane: PlaneId, actual: &Type, expected_resolved: &Type, expected: &Type, span: Span) -> Result<()> {
        let ty = self.view().plane(plane).ty.clone();
        if self.types_match(actual, expected_resolved) {
            return Ok(());
        }
        if matches!(expected_resolved, Type::ArrayHead { .. }) && self.align_array_view(plane, expected_resolved, span)? {
            return Ok(());
        }
        let Some(member) = actual.members().into_iter().find(|m| self.types_match(m, expected_resolved)) else {
            let base = self.representative(actual);
            if base != *actual && self.types_match(&base, expected_resolved) {
                return Ok(());
            }
            return Err(Diagnostic::new(span, format!("expected `{}`, found `{}`", self.program().type_name(expected), self.program().type_name(&ty))));
        };
        if self.types().same(actual, &member) {
            return Ok(());
        }
        let type_term = self.state.type_term(plane);
        let goal = Prop::eq(type_term, self.state.tag(&member));
        let name = self.view().plane(plane).name.clone();
        self.prove(&goal, span, &format!("`{name}` holds a `{}` here", self.program().type_name(&member)))
    }

    pub fn resolve_union(&mut self, plane: PlaneId, span: Span) -> Result<Type> {
        let ty = self.view().plane(plane).ty.clone();
        let Type::Union(members) = &ty else { return Ok(ty) };
        let type_term = self.state.type_term(plane);
        for member in members {
            let goal = Prop::eq(type_term.clone(), self.state.tag(member));
            if crate::check::prove::query(&self.state, &goal) {
                return Ok(member.clone());
            }
        }
        Err(Diagnostic::new(span, format!("cannot determine which member of `{}` is live in `{}`", self.program().type_name(&ty), self.view().plane(plane).name)))
    }

    pub fn materialize_prop(&mut self, prop: Prop, _span: Span) -> Operand {
        match prop {
            Prop::True => Operand::Value(std::sync::Arc::new(Term::True), self.bool_type()),
            Prop::False => Operand::Value(std::sync::Arc::new(Term::False), self.bool_type()),
            Prop::Holds(term) => Operand::Value(term, self.bool_type()),
            other => {
                let value = self.fresh("condition");
                self.state.assume(Prop::Holds(value.clone()).iff(other));
                self.state.assume(Prop::or([Prop::eq(value.clone(), std::sync::Arc::new(Term::True)), Prop::eq(value.clone(), std::sync::Arc::new(Term::False))]));
                Operand::Value(value, self.bool_type())
            }
        }
    }

    pub fn eval_prop(&mut self, expr: &Expr) -> Result<Prop> {
        let previous = std::mem::replace(&mut self.in_proposition, true);
        let result = self.eval_prop_inner(expr);
        self.in_proposition = previous;
        result
    }

    pub fn specifying(&self) -> bool {
        self.in_proposition && !self.executing
    }

    pub fn in_ghost<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let saved = std::mem::replace(&mut self.ghost, true);
        let result = f(self);
        self.ghost = saved;
        result
    }

    pub fn eval_condition(&mut self, expr: &Expr) -> Result<Prop> {
        let previous = std::mem::replace(&mut self.executing, self.measure.is_none());
        let types: Vec<(PlaneId, Type, Type, Option<TermRef>)> = self.state.planes.iter().map(|(id, p)| (*id, p.ty.clone(), p.declared.clone(), p.type_term.clone())).collect();
        let result = self.eval_prop(expr);
        for (id, ty, declared, type_term) in types {
            let plane = self.state.plane_mut(id);
            plane.ty = ty;
            plane.declared = declared;
            plane.type_term = type_term;
        }
        self.executing = previous;
        result
    }

    fn short_circuit(&mut self, left: &Expr, right: &Expr, assumed: impl FnOnce(Prop) -> Prop) -> Result<(Prop, Prop)> {
        let a = self.eval_prop(left)?;
        if !self.executing {
            return Ok((a, self.eval_prop(right)?));
        }
        let index = self.state.hyps.len();
        self.state.assume(assumed(a.clone()));
        let b = self.eval_prop(right);
        self.state.retract_hyp(index);
        Ok((a, b?))
    }

    fn eval_prop_inner(&mut self, expr: &Expr) -> Result<Prop> {
        if let Some(result) = self.ideal_call(expr) {
            return match result? {
                Operand::Value(term, ty) if self.types().is_bool(&ty) => Ok(truth(term)),
                _ => Err(Diagnostic::new(expr.span, "expected a proposition, found a value")),
            };
        }
        match &expr.kind {
            ExprKind::Bool(true) => Ok(Prop::True),
            ExprKind::Bool(false) => Ok(Prop::False),
            ExprKind::Path(path) if path.segments.len() == 1 && path.segments[0].name.name == "panic" && self.lookup("panic").is_none() => {
                if self.result.is_none() {
                    return Err(Diagnostic::new(expr.span, "`panic` as an outcome is only meaningful in `ensures`"));
                }
                Ok(if self.panic_mode { Prop::True } else { Prop::False })
            }
            ExprKind::Match { scrutinee, arms } => self.match_prop(scrutinee, arms, expr.span),
            ExprKind::Call { callee, args } => match self.eval(callee)? {
                Operand::Prop(id) => self.expand_prop(id, args, expr.span),
                _ => self.value_prop(expr),
            },
            ExprKind::Binary(BinaryOp::Eq | BinaryOp::Ne | BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge, ..) | ExprKind::Is(..) if self.panic_mode => self.panic_mode_atom(expr),
            ExprKind::Path(path) if path.segments.len() == 1 && self.panic_mode && !matches!(self.lookup(&path.segments[0].name.name), Some(Local::Prop(_))) => self.panic_mode_atom(expr),
            ExprKind::Binary(BinaryOp::And, a, b) => {
                let (a, b) = self.short_circuit(a, b, |a| a)?;
                Ok(Prop::and([a, b]))
            }
            ExprKind::Binary(BinaryOp::Or, a, b) => {
                let (a, b) = self.short_circuit(a, b, |a| a.not())?;
                Ok(Prop::or([a, b]))
            }
            ExprKind::Binary(BinaryOp::Eq, ..) if crate::check::frame::alias_clause(expr).is_some() => Ok(Prop::True),
            ExprKind::Binary(BinaryOp::Implies, a, b) => Ok(self.eval_prop(a)?.implies(self.eval_prop(b)?)),
            ExprKind::Binary(BinaryOp::Iff, a, b) => Ok(self.eval_prop(a)?.iff(self.eval_prop(b)?)),
            ExprKind::Binary(op @ (BinaryOp::Eq | BinaryOp::Ne), a, b) => {
                let left = self.eval(a)?;
                let right = self.eval(b)?;
                let prop = self.equality(left, right, expr.span)?;
                Ok(if *op == BinaryOp::Eq { prop } else { prop.not() })
            }
            ExprKind::Binary(op @ (BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge), a, b) => {
                let (left, lt) = self.eval_value(a)?;
                let (right, rt) = self.eval_value(b)?;
                if let Some(Operand::Value(decided, _)) = self.exact(*op, &(left.clone(), lt.clone()), &(right.clone(), rt.clone()), expr.span)? {
                    return Ok(truth(decided));
                }
                if let Some((left, right, ty)) = self.float_operands((left.clone(), lt.clone()), (right.clone(), rt.clone()), expr.span)? {
                    let (name, symbol) = crate::check::types::operator(*op).expect("a comparison has an op");
                    let (holds, _) = self.apply_op(name, symbol, vec![(left, ty.clone()), (right, ty)], None, expr.span)?;
                    return Ok(truth(holds));
                }
                if !self.integral_member(&lt) || !self.integral_member(&rt) {
                    return Err(Diagnostic::new(expr.span, "comparison needs integer operands"));
                }
                Ok(match op {
                    BinaryOp::Lt => Prop::Lt(left, right),
                    BinaryOp::Le => Prop::Le(left, right),
                    BinaryOp::Gt => Prop::Lt(right, left),
                    _ => Prop::Le(right, left),
                })
            }
            ExprKind::Unary(UnaryOp::Not, inner) => Ok(self.eval_prop(inner)?.not()),
            ExprKind::Is(subject, path) => self.is_prop(subject, path, expr.span),
            ExprKind::Forall { binder, ty, condition, body } => {
                let ty = self.lower_type(ty)?;
                let var = self.state.symbols.borrow_mut().fresh(&binder.name);
                self.push_scope();
                self.bind(&binder.name, Local::Ideal(crate::logic::term::var(var), ty));
                self.binders += 1;
                let executing = std::mem::replace(&mut self.executing, false);
                let condition = condition.as_ref().map(|c| self.eval_prop(c)).transpose()?;
                let body = self.eval_prop(body);
                self.executing = executing;
                self.binders -= 1;
                let body = body?;
                self.scopes.pop();
                Ok(Prop::forall(var, match condition {
                    Some(condition) => condition.implies(body),
                    None => body,
                }))
            }
            ExprKind::If { condition, then, otherwise } => {
                let condition = self.eval_prop(condition)?;
                let then = self.block_prop(then)?;
                let otherwise = match otherwise {
                    Some(otherwise) => self.eval_prop(otherwise)?,
                    None => Prop::True,
                };
                Ok(Prop::and([condition.clone().implies(then), condition.not().implies(otherwise)]))
            }
            ExprKind::Block(block) => self.block_prop(block),
            ExprKind::Path(path) if path.segments.len() == 1 => match self.lookup(&path.segments[0].name.name) {
                Some(Local::Prop(prop)) => Ok(prop),
                _ => self.value_prop(expr),
            },
            _ => self.value_prop(expr),
        }
    }

    fn integral_member(&self, ty: &Type) -> bool {
        ty.members().iter().any(|m| self.types().is_integral(m))
    }

    fn block_prop(&mut self, block: &ast::Block) -> Result<Prop> {
        if !block.stmts.is_empty() {
            return Err(Diagnostic::new(block.span, "a proposition block may only contain an expression"));
        }
        match &block.tail {
            Some(tail) => self.eval_prop(tail),
            None => Ok(Prop::True),
        }
    }

    fn panic_mode_atom(&mut self, expr: &Expr) -> Result<Prop> {
        let saved = std::mem::replace(&mut self.touched_post, false);
        self.panic_mode = false;
        let prop = self.eval_prop_inner(expr);
        self.panic_mode = true;
        let touched = std::mem::replace(&mut self.touched_post, saved);
        Ok(if touched { Prop::False } else { prop? })
    }

    fn match_prop(&mut self, scrutinee: &Expr, arms: &[ast::MatchArm], span: Span) -> Result<Prop> {
        let (inner, old) = match &scrutinee.kind {
            ExprKind::Old(inner) => (&**inner, true),
            _ => (scrutinee, false),
        };
        if old && self.old.is_none() {
            return Err(Diagnostic::new(scrutinee.span, "`old` is only meaningful in postconditions and update blocks"));
        }
        let saved_touched = std::mem::replace(&mut self.touched_post, false);
        let subject = |ctx: &mut Self| -> Result<(Vec<(String, Option<Type>)>, Vec<Prop>, Vec<Option<(String, TermRef, Type)>>, Vec<bool>, bool)> {
            let plane = match ctx.eval(inner)? {
                Operand::Place(plane) | Operand::Ref(_, plane) => plane,
                _ => return Err(Diagnostic::new(inner.span, "`match` needs a place")),
            };
            let plane = ctx.auto_deref(plane, span)?;
            ctx.expand(plane)?;
            let ty = ctx.view().plane(plane).ty.clone();
            let variants = ctx.types().variants(&ty).ok_or_else(|| Diagnostic::new(inner.span, format!("`{}` is not a pattern type", ctx.program().type_name(&ty))))?;
            let tag = ctx.view().field(plane, "tag").expect("pattern tag");
            ctx.record_read(tag);
            let tag_value = ctx.view().value(tag);
            let mut conditions = Vec::new();
            let mut bindings = Vec::new();
            let mut covered = vec![false; variants.len()];
            let mut wildcard = false;
            for arm in arms {
                match &arm.variant {
                    None => {
                        wildcard = true;
                        conditions.push(Prop::True);
                        bindings.push(None);
                    }
                    Some(name) => {
                        let index = variants.iter().position(|(v, _)| *v == name.name).ok_or_else(|| Diagnostic::new(name.span, format!("`{}` has no variant `{}`", ctx.program().type_name(&ty), name.name)))?;
                        covered[index] = true;
                        conditions.push(Prop::eq(tag_value.clone(), int(index as i64)));
                        bindings.push(arm.binding.as_ref().map(|binding| {
                            let payload = ctx.view().field(plane, &name.name).expect("payload");
                            ctx.record_read(payload);
                            (binding.name.clone(), ctx.view().value(payload), variants[index].1.clone().unwrap_or(Type::Unit))
                        }));
                    }
                }
            }
            Ok((variants, conditions, bindings, covered, wildcard))
        };
        let (variants, conditions, bindings, covered, wildcard) = if old { self.in_old_state(subject)? } else { subject(self)? };
        let touched = std::mem::replace(&mut self.touched_post, saved_touched);
        if !wildcard && covered.iter().any(|c| !c) {
            let missing: Vec<&str> = variants.iter().zip(&covered).filter(|(_, c)| !**c).map(|((v, _), _)| v.as_str()).collect();
            return Err(Diagnostic::new(span, format!("`match` does not cover {}", missing.join(", "))));
        }
        if self.panic_mode && touched {
            return Ok(Prop::False);
        }
        let mut props = Vec::new();
        let mut seen: Vec<Prop> = Vec::new();
        for ((arm, condition), binding) in arms.iter().zip(conditions).zip(bindings) {
            self.push_scope();
            if let Some((name, term, ty)) = binding {
                self.bind(&name, Local::Ideal(term, ty));
            }
            let body = self.eval_prop(&arm.body)?;
            self.scopes.pop();
            let guard = Prop::and([condition.clone(), Prop::or(seen.clone()).not()]);
            props.push(guard.implies(body));
            seen.push(condition);
        }
        Ok(Prop::and(props))
    }

    pub fn expand_prop(&mut self, id: PropId, args: &[Expr], span: Span) -> Result<Prop> {
        let mut operands = Vec::new();
        for arg in args {
            operands.push(self.eval(arg)?);
        }
        self.expand_prop_with(id, operands, span)
    }

    pub fn expand_prop_with(&mut self, id: PropId, operands: Vec<Operand>, span: Span) -> Result<Prop> {
        let depth = if self.shallow { 1 } else { UNFOLDING_DEPTH };
        self.expand_prop_depth(id, operands, span, depth)
    }

    fn expand_prop_depth(&mut self, id: PropId, operands: Vec<Operand>, span: Span, depth: usize) -> Result<Prop> {
        let decl = self.program().prop_decl(id);
        if operands.len() != decl.params.len() {
            return Err(Diagnostic::new(span, format!("`{}` takes {} arguments, found {}", decl.name, decl.params.len(), operands.len())));
        }
        let mut bindings = Vec::new();
        let mut terms = Vec::new();
        for (name, operand) in decl.params.iter().zip(&operands) {
            terms.push(self.atom_argument(operand, span)?);
            let local = match operand {
                Operand::Place(plane) | Operand::Ref(_, plane) => Local::Plane(*plane),
                Operand::Value(term, ty) => Local::Ideal(term.clone(), ty.clone()),
                _ => return Err(Diagnostic::new(span, format!("`{name}` must be a place or a value"))),
            };
            bindings.push((name.clone(), local));
        }
        let atom = Prop::Holds(named(&format!("{}::{}", self.program().module_path(decl.module), decl.name), terms));
        if self.expanding.contains(&id) {
            self.recursed = true;
            self.nested.push(operands);
            return Ok(atom);
        }
        let scopes = std::mem::replace(&mut self.scopes, vec![bindings]);
        let module = std::mem::replace(&mut self.module, decl.module);
        let ghost = std::mem::replace(&mut self.ghost, true);
        let recursed = std::mem::replace(&mut self.recursed, false);
        let nested = std::mem::take(&mut self.nested);
        self.expanding.push(id);
        let executing = std::mem::replace(&mut self.executing, false);
        let body = self.eval_prop(&decl.body);
        self.executing = executing;
        self.expanding.pop();
        let recursive = std::mem::replace(&mut self.recursed, recursed);
        let inner = std::mem::replace(&mut self.nested, nested);
        self.module = module;
        self.ghost = ghost;
        self.scopes = scopes;
        let body = body?;
        if !recursive || self.binders > 0 {
            return Ok(body);
        }
        let Prop::Holds(term) = &atom else { unreachable!() };
        self.state.assume(Prop::definition(term.clone(), body));
        if depth > 1 {
            for operands in inner {
                self.expand_prop_depth(id, operands, span, depth - 1)?;
            }
        }
        Ok(atom)
    }

    fn atom_argument(&mut self, operand: &Operand, span: Span) -> Result<TermRef> {
        if let Operand::Place(plane) | Operand::Ref(_, plane) = operand {
            let target = self.auto_deref(*plane, span)?;
            if matches!(self.view().plane(target).content, Content::Array { .. }) {
                self.record_read(target);
                return Ok(self.view().value(target));
            }
        }
        Ok(self.read(operand.clone(), span)?.0)
    }

    fn value_prop(&mut self, expr: &Expr) -> Result<Prop> {
        let (term, ty) = self.eval_value(expr)?;
        if !self.types().is_bool(&ty) {
            return Err(Diagnostic::new(expr.span, format!("expected a proposition, found a value of type `{}`", self.program().type_name(&ty))));
        }
        Ok(Prop::Holds(term))
    }

    fn is_prop(&mut self, subject: &Expr, path: &ast::Path, span: Span) -> Result<Prop> {
        if let ExprKind::Old(inner) = &subject.kind {
            if self.old.is_none() {
                return Err(Diagnostic::new(subject.span, "`old` is only meaningful in postconditions and update blocks"));
            }
            return self.in_old_state(|ctx| ctx.is_prop(inner, path, span));
        }
        let operand = self.borrow_place(subject, span)?;
        if let Operand::Type(ty) = &operand {
            return match self.scope().resolve_path(path)? {
                Resolved::Item(ItemRef::Tag(tag)) => Ok(if self.type_has_tag(ty, tag) { Prop::True } else { Prop::False }),
                _ => Err(Diagnostic::new(path.span, "expected a tag")),
            };
        }
        let plane = match operand {
            Operand::Place(plane) | Operand::Ref(_, plane) => plane,
            _ => return Err(Diagnostic::new(span, "`is` needs a place on the left")),
        };
        if let Ok(Resolved::Item(ItemRef::Tag(tag))) = self.scope().resolve_path(path) {
            return self.place_has_tag(plane, tag, span);
        }
        let plane = self.auto_deref(plane, span)?;
        self.expand(plane)?;
        let ty = self.view().plane(plane).ty.clone();
        let variant = path.segments.last().unwrap().name.name.clone();
        let variants = self.types().variants(&ty).ok_or_else(|| Diagnostic::new(span, format!("`{}` is not a pattern type", self.program().type_name(&ty))))?;
        let index = variants.iter().position(|(v, _)| *v == variant).ok_or_else(|| Diagnostic::new(path.span, format!("no variant `{variant}`")))?;
        let tag = self.view().field(plane, "tag").expect("pattern tag");
        self.record_read(tag);
        Ok(Prop::eq(self.view().value(tag), int(index as i64)))
    }

    fn place_has_tag(&mut self, plane: PlaneId, tag: TagId, span: Span) -> Result<Prop> {
        self.record_read(plane);
        let declared = self.view().plane(plane).declared.clone();
        if let (Content::Array { types, .. }, Some(element)) = (self.view().plane(plane).content.clone(), self.element_type(plane)) {
            let index = self.state.symbols.borrow_mut().fresh("i");
            let i = crate::logic::term::var(index);
            let tag_of = crate::logic::term::select(types, i.clone());
            let options: Vec<Prop> = element.members().iter().filter(|m| self.type_has_tag(m, tag)).map(|m| Prop::eq(tag_of.clone(), self.state.tag(m))).collect();
            let length = self.array_length(plane).ok_or_else(|| Diagnostic::new(span, format!("the length of `{}` is not known", self.view().plane(plane).name)))?;
            let in_range = Prop::and([Prop::Le(int(0), i.clone()), Prop::Lt(i, length)]);
            return Ok(Prop::forall(index, in_range.implies(Prop::or(options))));
        }
        match &declared {
            Type::Union(members) => {
                let type_term = if self.in_old { self.old_type_term(plane) } else { self.state.type_term(plane) };
                let options: Vec<Prop> = members.iter().filter(|m| self.type_has_tag(m, tag)).map(|m| Prop::eq(type_term.clone(), self.state.tag(m))).collect();
                Ok(Prop::or(options))
            }
            other => Ok(if self.type_has_tag(other, tag) { Prop::True } else { Prop::False }),
        }
    }

    pub fn array_length(&mut self, array: PlaneId) -> Option<TermRef> {
        let owner = self.owner_of(array);
        let Type::ArrayHead { length, .. } = self.resolve_places(&self.view().plane(array).ty.clone(), owner) else { return None };
        let PlaceRoot::Plane(id) = length.root else { return None };
        let plane = PlaneId(id);
        self.record_read(plane);
        Some(self.state_for(plane).value(plane))
    }

    pub fn type_has_tag(&self, ty: &Type, tag: TagId) -> bool {
        match ty {
            Type::Named(id, _) | Type::Machine(id) => self.program().type_decl(*id).tags.contains(&tag) || self.builtin_tag_holds(ty, tag),
            Type::Param(id) => self.param_bounds(*id).iter().any(|b| match b {
                Bound::Tag(t) => *t == tag,
                Bound::Trait(t, _) => self.program().trait_decl(*t).tags.contains(&tag),
            }),
            _ => self.builtin_tag_holds(ty, tag),
        }
    }

    fn builtin_tag_holds(&self, ty: &Type, tag: TagId) -> bool {
        match self.program().tag_decl(tag).name.as_str() {
            "NoDrop" => self.types().no_drop(ty),
            "Copiable" => self.types().copiable(ty),
            "Sendable" => self.types().sendable(ty),
            _ => false,
        }
    }

    pub fn equality(&mut self, left: Operand, right: Operand, span: Span) -> Result<Prop> {
        match (&left, &right) {
            (Operand::TypeTag(tag), Operand::Type(ty)) | (Operand::Type(ty), Operand::TypeTag(tag)) => {
                let ty = ty.clone();
                Ok(Prop::eq(tag.clone(), self.state.tag(&ty)))
            }
            (Operand::TypeTag(a), Operand::TypeTag(b)) => Ok(Prop::eq(a.clone(), b.clone())),
            (Operand::Type(a), Operand::Type(b)) => Ok(if self.types().same(a, b) { Prop::True } else { Prop::False }),
            (Operand::Place(a), Operand::Place(b)) => {
                let (a, b) = (*a, *b);
                let (va, ta) = self.read(Operand::Place(a), span)?;
                let (vb, tb) = self.read(Operand::Place(b), span)?;
                if let Some(prop) = self.float_equality((va.clone(), ta.clone()), (vb.clone(), tb.clone()), span)? {
                    return Ok(prop);
                }
                self.check_comparable(&ta, &tb, span)?;
                if let (Type::Union(_), Type::Union(_), Some(tag_a), Some(tag_b)) = (&ta, &tb, self.state_for(a).plane(a).type_term.clone(), self.state_for(b).plane(b).type_term.clone()) {
                    return Ok(Prop::and([Prop::eq(va, vb), Prop::eq(tag_a, tag_b)]));
                }
                Ok(Prop::eq(va, vb))
            }
            _ => {
                let (va, ta) = self.read(left, span)?;
                let (vb, tb) = self.read(right, span)?;
                if let Some(prop) = self.float_equality((va.clone(), ta.clone()), (vb.clone(), tb.clone()), span)? {
                    return Ok(prop);
                }
                self.check_comparable(&ta, &tb, span)?;
                Ok(Prop::eq(va, vb))
            }
        }
    }

    fn check_comparable(&self, a: &Type, b: &Type, span: Span) -> Result<()> {
        let integral = self.types().is_integral(a) && self.types().is_integral(b);
        let literal = a.is_literal() || b.is_literal();
        if integral || literal || self.types().same(&a.clone().erase_places(), &b.clone().erase_places()) || matches!(a, Type::Null) || matches!(b, Type::Null) || self.types().member_of(a, b) || self.types().member_of(b, a) {
            return Ok(());
        }
        Err(Diagnostic::new(span, format!("cannot compare `{}` with `{}`", self.program().type_name(a), self.program().type_name(b))))
    }

    fn unary(&mut self, op: UnaryOp, operand: &Expr, span: Span) -> Result<Operand> {
        match op {
            UnaryOp::Deref => {
                let inner = self.eval(operand)?;
                match inner {
                    Operand::Place(plane) => Ok(Operand::Place(self.deref_plane(plane, span)?)),
                    Operand::Ref(_, plane) => Ok(Operand::Place(plane)),
                    _ => Err(Diagnostic::new(span, "only pointers can be dereferenced")),
                }
            }
            UnaryOp::Not => {
                let prop = self.eval_condition(operand)?;
                Ok(self.materialize_prop(prop.not(), span))
            }
            UnaryOp::Negate => {
                let (term, ty) = self.eval_value(operand)?;
                if let (Type::Rational, Some(negated)) = (&ty, self.negated(&term)) {
                    return Ok(Operand::Value(negated, ty));
                }
                if self.types().is_float(&ty) {
                    let (term, ty) = self.apply_op("neg", "-", vec![(term, ty)], None, span)?;
                    return Ok(Operand::Value(term, ty));
                }
                if !self.types().is_integral(&ty) {
                    return Err(Diagnostic::new(span, "negation needs a number"));
                }
                if self.in_proposition || matches!(ty, Type::Integer) {
                    return Ok(Operand::Value(app(Func::Neg, vec![term]), ty));
                }
                let (term, ty) = self.apply_op("neg", "-", vec![(term, ty)], None, span)?;
                Ok(Operand::Value(term, ty))
            }
            UnaryOp::Ref(kind) => {
                if let ExprKind::Slice { base, low, high } = &operand.kind {
                    let Some(high) = high else { return Err(Diagnostic::new(span, "a borrowed slice needs an upper bound")) };
                    return self.slice(base, low, high, kind, span);
                }
                if let ExprKind::Cast(inner, target) = &operand.kind {
                    let subject = self.eval(inner)?;
                    if let Some(variant) = self.variant_name(&subject, target) {
                        let Operand::Place(plane) = subject else { unreachable!() };
                        let plane = self.auto_deref(plane, span)?;
                        let payload = self.variant_payload(plane, &variant, span)?;
                        if kind == RefKind::Mutable && !self.view().plane(payload).writable {
                            return Err(Diagnostic::new(span, format!("`{}` is not writable here, so `&mut` cannot be taken", self.view().plane(payload).name)));
                        }
                        return Ok(Operand::Ref(kind, payload));
                    }
                }
                let inner = self.eval(operand)?;
                match inner {
                    Operand::Place(plane) => {
                        if kind == RefKind::Mutable && !self.view().plane(plane).writable {
                            return Err(Diagnostic::new(span, format!("`{}` is not writable here, so `&mut` cannot be taken", self.view().plane(plane).name)));
                        }
                        if self.dead(plane) {
                            return Err(Diagnostic::new(span, format!("`{}` cannot be borrowed: its storage has been moved, dropped, reallocated or freed", self.view().plane(plane).name)));
                        }
                        Ok(Operand::Ref(kind, plane))
                    }
                    Operand::Value(term, ty) => {
                        let ty = if matches!(ty, Type::Integer) { self.machine_named("usize") } else { ty };
                        let plane = self.bind_value("temporary", Operand::Value(term, ty.clone()), &ty, span)?;
                        Ok(Operand::Ref(kind, plane))
                    }
                    _ => Err(Diagnostic::new(span, "`&` needs a place")),
                }
            }
        }
    }

    fn binary(&mut self, op: BinaryOp, left: &Expr, right: &Expr, span: Span) -> Result<Operand> {
        match op {
            BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Rem | BinaryOp::BitAnd | BinaryOp::BitOr | BinaryOp::BitXor | BinaryOp::Shl | BinaryOp::Shr => {
                let (a, ta) = self.eval_value(left)?;
                let (b, tb) = self.eval_value(right)?;
                let (term, ty) = self.arithmetic(op, (a, ta), (b, tb), span)?;
                Ok(Operand::Value(term, ty))
            }
            _ => {
                let prop = self.eval_condition(&Expr { span, kind: ExprKind::Binary(op, Box::new(left.clone()), Box::new(right.clone())) })?;
                Ok(self.materialize_prop(prop, span))
            }
        }
    }

    pub fn arithmetic(&mut self, op: BinaryOp, (a, ta): (TermRef, Type), (b, tb): (TermRef, Type), span: Span) -> Result<(TermRef, Type)> {
        if let Some(Operand::Value(term, ty)) = self.exact(op, &(a.clone(), ta.clone()), &(b.clone(), tb.clone()), span)? {
            return Ok((term, ty));
        }
        if let Some((a, b, ty)) = self.float_operands((a.clone(), ta.clone()), (b.clone(), tb.clone()), span)? {
            let (name, symbol) = crate::check::types::operator(op).expect("an arithmetic operator has an op");
            return self.apply_op(name, symbol, vec![(a, ty.clone()), (b, ty)], None, span);
        }
        if !self.types().is_integral(&ta) || !self.types().is_integral(&tb) {
            return Err(Diagnostic::new(span, format!("arithmetic needs integers, found `{}` and `{}`", self.program().type_name(&ta), self.program().type_name(&tb))));
        }
        let result_type = match (matches!(ta, Type::Integer), matches!(tb, Type::Integer)) {
            (true, true) => Type::Integer,
            (true, false) => tb.clone(),
            (false, true) => ta.clone(),
            (false, false) if self.types().same(&self.types().scalar_base(&ta), &self.types().scalar_base(&tb)) => self.types().scalar_base(&ta),
            _ => return Err(Diagnostic::new(span, format!("mismatched operand types `{}` and `{}`", self.program().type_name(&ta), self.program().type_name(&tb)))),
        };
        let shift = match &*b {
            Term::Int(k) if *k >= 0.into() && *k < 64.into() => Some(int(num_bigint::BigInt::from(2).pow(k.try_into().unwrap_or(0)))),
            _ => None,
        };
        let (left, right) = (a.clone(), b.clone());
        let exact = match (op, shift) {
            (BinaryOp::Add, _) => app(Func::Add, vec![a, b.clone()]),
            (BinaryOp::Sub, _) => app(Func::Sub, vec![a, b.clone()]),
            (BinaryOp::Mul, _) => app(Func::Mul, vec![a, b.clone()]),
            (BinaryOp::Div, _) => app(Func::Div, vec![a, b.clone()]),
            (BinaryOp::Rem, _) => app(Func::Rem, vec![a, b.clone()]),
            (BinaryOp::Shl, Some(power)) => app(Func::Mul, vec![a, power]),
            (BinaryOp::Shr, Some(power)) => app(Func::Div, vec![a, power]),
            (BinaryOp::Shl, None) => crate::logic::term::named("shl", vec![a, b.clone()]),
            (BinaryOp::Shr, None) => crate::logic::term::named("shr", vec![a, b.clone()]),
            (BinaryOp::BitAnd, _) => crate::logic::term::named("bitand", vec![a, b.clone()]),
            (BinaryOp::BitOr, _) => crate::logic::term::named("bitor", vec![a, b.clone()]),
            (BinaryOp::BitXor, _) => crate::logic::term::named("bitxor", vec![a, b.clone()]),
            _ => unreachable!("arithmetic operator"),
        };
        if self.in_proposition || self.types().machine(&result_type).is_none() {
            return Ok((exact, result_type));
        }
        let (name, symbol) = crate::check::types::operator(op).expect("an arithmetic operator has an op");
        self.apply_op(name, symbol, vec![(left, result_type.clone()), (right, result_type)], None, span)
    }

    pub fn apply_op(&mut self, name: &str, symbol: &str, operands: Vec<(TermRef, Type)>, result: Option<Type>, span: Span) -> Result<(TermRef, Type)> {
        let types: Vec<Type> = operands.iter().map(|(_, ty)| ty.clone()).collect();
        let (id, bindings) = self.types().op_for(name, &types, result.as_ref()).ok_or_else(|| {
            let shown = types.iter().map(|ty| self.program().type_name(ty)).collect::<Vec<_>>().join(", ");
            Diagnostic::new(span, format!("the target has no `op {name}` for `{symbol}` on ({shown})"))
        })?;
        let decl = self.program().fn_decl(id);
        let scope: Vec<(String, Local)> = decl.params.iter().zip(operands).map(|(param, (term, _))| (param.name.clone(), Local::Ideal(term, param.ty.substitute_params(&bindings)))).collect();
        let ret = decl.ret.substitute_params(&bindings);
        let generics: Vec<GenericInScope> = decl.generics.iter().map(|g| GenericInScope { name: g.name.clone(), id: g.id, kind: g.kind.clone() }).collect();
        let saved = self.enter_callee(decl.module, generics, bindings, None, None, scope);
        let definition = match (decl.requires.is_empty(), decl.ensures.as_slice()) {
            (true, [Expr { kind: ExprKind::Binary(BinaryOp::Eq | BinaryOp::Iff, defined, meaning), .. }]) if is_result(defined) => Some(meaning),
            _ => None,
        };
        if let Some(meaning) = definition {
            let defined = self.eval_value(meaning);
            self.leave_callee(saved);
            return defined.map(|(term, _)| (term, ret));
        }
        let outcome = (|| -> Result<TermRef> {
            for clause in &decl.requires {
                let prop = self.eval_prop(clause)?;
                self.prove(&prop, span, &format!("precondition of `{symbol}`")).map_err(|d| d.note_at(clause.span, "required here"))?;
            }
            let result = self.materialize(&format!("{symbol} result"), &ret, None);
            self.assume_well_formed(result)?;
            self.result = Some(result);
            for clause in &decl.ensures {
                let prop = self.eval_prop(clause)?;
                self.state.assume(prop);
            }
            Ok(self.state.value(result))
        })();
        self.leave_callee(saved);
        outcome.map(|term| (term, ret))
    }

    pub fn known_shape(&mut self, plane: PlaneId, span: Span) -> Result<()> {
        let Type::Shape(inner) = self.view().plane(plane).ty.clone() else { return Ok(()) };
        if self.in_proposition {
            return Ok(());
        }
        let goal = Prop::eq(self.state.type_term(plane), self.state.tag(&inner));
        let name = self.view().plane(plane).name.clone();
        self.prove(&goal, span, &format!("`{name}` holds a `{}` here", self.program().type_name(&inner)))
    }

    pub fn cast(&mut self, operand: Operand, target: Type, span: Span) -> Result<Operand> {
        if let Operand::Place(plane) = &operand {
            let plane = *plane;
            self.known_shape(plane, span)?;
            let source = self.view().plane(plane).ty.clone();
            if let (Type::Shared(..), Type::Unique(inner, allocator)) = (&target, &source) {
                let allocation = self.state.target(plane).expect("unique target");
                self.state.share_counts.insert(allocation, int(1));
                let shared = Type::Shared(inner.clone(), allocator.clone());
                let moved = self.copy_plane(plane, &format!("{} as shared", self.view().plane(plane).name), None, None);
                self.state.plane_mut(moved).declared = shared.clone();
                self.state.set_type(moved, shared);
                self.mark_moved(plane, span)?;
                return Ok(Operand::Place(moved));
            }
            if let Type::Unique(..) = &target {
                if let Type::Shared(inner, allocator) = &source {
                    let allocation = self.state.target(plane).expect("shared target");
                    let count = self.share_count(allocation);
                    self.prove(&Prop::eq(count, int(1)), span, "the shared pointer is the only one")?;
                    self.adjust_share_count(allocation, -1);
                    let unique = Type::Unique(inner.clone(), allocator.clone());
                    let moved = self.copy_plane(plane, &format!("{} as unique", self.view().plane(plane).name), None, None);
                    self.state.plane_mut(moved).declared = unique.clone();
                    self.state.set_type(moved, unique);
                    self.mark_moved(plane, span)?;
                    return Ok(Operand::Place(moved));
                }
            }
        }
        let (term, source) = self.read(operand.clone(), span)?;
        if self.types().machine(&source).is_some() && self.types().machine(&target).is_some() {
            if self.in_proposition || self.types().same(&self.types().scalar_base(&source), &self.types().scalar_base(&target)) {
                return Ok(Operand::Value(term, target));
            }
            let (result, _) = self.apply_op("cast", "as", vec![(term, source)], Some(self.types().scalar_base(&target)), span)?;
            return Ok(Operand::Value(result, target));
        }
        if let Some(underlying) = self.types().underlying(&source) {
            if self.types().same(&underlying, &target) {
                return Ok(Operand::Value(term, target));
            }
        }
        if source.is_literal() && self.types().machine(&target).is_some() {
            let term = self.coerce(term, &source, &target, span)?;
            return Ok(Operand::Value(term, target));
        }
        Err(Diagnostic::new(span, format!("cannot cast `{}` to `{}`", self.program().type_name(&source), self.program().type_name(&target))))
    }

    pub fn borrow_place(&mut self, expr: &Expr, span: Span) -> Result<Operand> {
        if let ExprKind::Cast(inner, target) = &expr.kind {
            let subject = self.borrow_place(inner, span)?;
            if let Some(variant) = self.variant_name(&subject, target) {
                let Operand::Place(plane) = subject else { unreachable!() };
                let plane = self.auto_deref(plane, span)?;
                let payload = Operand::Place(self.variant_payload(plane, &variant, span)?);
                self.decide(expr, &payload);
                return Ok(payload);
            }
            let ty = self.lower_type(target)?;
            let converted = self.cast(subject, ty, span)?;
            self.decide(expr, &converted);
            return Ok(converted);
        }
        self.eval(expr)
    }

    pub fn variant_payload(&mut self, plane: PlaneId, variant: &str, span: Span) -> Result<PlaneId> {
        let ty = self.view().plane(plane).ty.clone();
        let variants = self.types().variants(&ty).ok_or_else(|| Diagnostic::new(span, format!("`{}` is not a pattern type", self.program().type_name(&ty))))?;
        let (index, payload) = variants.iter().enumerate().find(|(_, (v, _))| v == variant).map(|(k, (_, p))| (k, p.clone())).ok_or_else(|| Diagnostic::new(span, format!("no variant `{variant}`")))?;
        if let Type::Union(members) = &ty {
            if !self.specifying() && !self.in_old {
                let live = self.resolve_union(plane, span)?;
                let pattern = members.iter().find(|m| self.types().variants(m).is_some()).cloned().expect("pattern member");
                if live != pattern {
                    return Err(Diagnostic::new(span, format!("`{}` holds a `{}` here, not a `{}`", self.view().plane(plane).name, self.program().type_name(&live), self.program().type_name(&pattern))));
                }
                self.state.set_type(plane, pattern);
            }
        }
        self.expand(plane)?;
        let tag = self.view().field(plane, "tag").expect("tag");
        let payload_plane = self.view().field(plane, variant).expect("payload");
        if self.specifying() {
            return Ok(payload_plane);
        }
        let goal = Prop::eq(self.state_for(tag).value(tag), int(index as i64));
        self.prove(&goal, span, &format!("`{}` is `{variant}`", self.view().plane(plane).name))?;
        if !self.in_old {
            let payload = payload.unwrap_or(Type::Unit);
            self.state.set_type(payload_plane, payload);
        }
        Ok(payload_plane)
    }

    pub fn share_count(&mut self, allocation: PlaneId) -> TermRef {
        if let Some(term) = self.view().share_counts.get(&allocation) {
            return term.clone();
        }
        let term = self.fresh(&format!("share_count({})", self.view().plane(allocation).name));
        self.state.share_counts.insert(allocation, term.clone());
        for snapshot in [self.old.as_mut(), self.entry.as_mut()].into_iter().flatten().chain(self.snapshots.iter_mut()) {
            if snapshot.planes.contains_key(&allocation) && !snapshot.share_counts.contains_key(&allocation) {
                snapshot.share_counts.insert(allocation, term.clone());
            }
        }
        term
    }
}

fn is_result(expr: &Expr) -> bool {
    matches!(&expr.kind, ExprKind::Path(path) if path.segments.len() == 1 && path.segments[0].name.name == "result")
}

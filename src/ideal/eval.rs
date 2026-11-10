use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use crate::diagnostics::{Diagnostic, Result};
use crate::ideal::symbolic::Session;
use crate::ideal::value::Value;
use crate::ideal::world::{BUILTIN, TypeRef, World, functions, functions_of, path_ref, type_ref};
use crate::model::resolve::scope::Scope;
use crate::source::Span;
use crate::syntax::ast::*;

const DEPTH_LIMIT: usize = 20_000;

pub struct Evaluator<'w> {
    pub world: &'w World,
    pub(super) constants: RefCell<BTreeMap<String, Option<Value>>>,
    pub(super) memo: RefCell<HashMap<(usize, Vec<Value>), Value>>,
    pub(super) session: RefCell<Option<Session>>,
    depth: Cell<usize>,
}

pub struct Frame<'w> {
    pub locals: Vec<(String, Value)>,
    pub types: Vec<(String, String)>,
    pub owner: Option<&'w ImplDecl>,
}

impl<'w> Frame<'w> {
    pub fn empty(owner: Option<&'w ImplDecl>) -> Self {
        Self { locals: Vec::new(), types: Vec::new(), owner }
    }
}

pub enum Flow {
    Return(Value),
    Fail(Diagnostic),
}

impl From<Diagnostic> for Flow {
    fn from(diagnostic: Diagnostic) -> Self {
        Flow::Fail(diagnostic)
    }
}

pub type Step<T> = std::result::Result<T, Flow>;

pub(super) fn fail<T>(span: Span, message: impl Into<String>) -> Step<T> {
    Err(Flow::Fail(Diagnostic::new(span, message)))
}

pub(super) fn settle(step: Step<Value>) -> Result<Value> {
    match step {
        Ok(value) | Err(Flow::Return(value)) => Ok(value),
        Err(Flow::Fail(diagnostic)) => Err(diagnostic),
    }
}

impl<'w> Evaluator<'w> {
    pub fn new(world: &'w World) -> Self {
        Self { world, constants: RefCell::new(BTreeMap::new()), memo: RefCell::new(HashMap::new()), session: RefCell::new(None), depth: Cell::new(0) }
    }

    pub fn call(&self, function: &'w FnDecl, owner: Option<&'w ImplDecl>, arguments: Vec<Value>, span: Span) -> Result<Value> {
        self.call_with(function, owner, Vec::new(), arguments, span)
    }

    pub fn call_with(&self, function: &'w FnDecl, owner: Option<&'w ImplDecl>, explicit: Vec<String>, arguments: Vec<Value>, span: Span) -> Result<Value> {
        let name = &function.name.name;
        let FnBody::Block(body) = &function.body else {
            return Err(Diagnostic::new(span, format!("`{name}` has no body to run")));
        };
        if function.kind != FnKind::Ideal {
            return Err(Diagnostic::new(span, format!("`{name}` is not ideal, so it cannot run at compile time")));
        }
        if arguments.len() != function.params.len() {
            return Err(Diagnostic::new(span, format!("`{name}` takes {} arguments, {} supplied", function.params.len(), arguments.len())));
        }
        if self.depth.get() >= DEPTH_LIMIT {
            return Err(Diagnostic::new(span, format!("`{name}` recursed more than {DEPTH_LIMIT} deep")));
        }
        let generic = |ty: &TypeExpr| type_ref(ty).is_some_and(|ty| function.generics.params.iter().any(|parameter| parameter.name.name == ty.name));
        let mut types: Vec<(String, String)> = function.generics.params.iter().map(|parameter| parameter.name.name.clone()).zip(explicit).collect();
        for (parameter, argument) in function.params.iter().zip(&arguments) {
            if let (true, Some(wanted), Value::Actual { ty, .. }) = (generic(&parameter.ty), type_ref(&parameter.ty), argument) {
                if types.iter().all(|(known, _)| known != wanted.name) {
                    types.push((wanted.name.to_owned(), ty.clone()));
                }
            }
        }
        let locals = function
            .params
            .iter()
            .zip(arguments)
            .map(|(parameter, argument)| {
                if generic(&parameter.ty) {
                    return Ok((parameter.name.name.clone(), argument));
                }
                self.conform(argument, &parameter.ty, owner)
                    .map(|value| (parameter.name.name.clone(), value))
                    .map_err(|problem| Diagnostic::new(span, format!("argument `{}` of `{name}`: {problem}", parameter.name.name)))
            })
            .collect::<Result<Vec<_>>>()?;
        let promised = owner.and_then(|owner| self.world.contract(owner)).and_then(|contract| functions_of(&contract.members).find(|promised| promised.name.name == *name));
        let mut frame = Frame { locals, types, owner };
        function.requires.iter().try_for_each(|requirement| match self.holds(requirement, &mut frame)? {
            true => Ok(()),
            false => Err(Diagnostic::new(span, format!("the `where` of `{name}` does not hold here")).note_at(requirement.span, "this must be true")),
        })?;
        self.depth.set(self.depth.get() + 1);
        let outcome = settle(self.block(body, &mut frame));
        self.depth.set(self.depth.get() - 1);
        let result = match &function.ret {
            Some(ty) if generic(ty) => outcome?,
            Some(ty) => self
                .conform(outcome?, ty, owner)
                .map_err(|problem| Diagnostic::new(function.name.span, format!("result of `{name}`: {problem}")).note_at(span, "called here"))?,
            None => outcome.map(|_| Value::Unit)?,
        };
        frame.locals.truncate(function.params.len());
        frame.locals.push(("result".to_owned(), result.clone()));
        function.ensures.iter().chain(promised.into_iter().flat_map(|promised| &promised.ensures)).try_for_each(|promise| match self.holds(promise, &mut frame)? {
            true => Ok(()),
            false => Err(Diagnostic::new(promise.span, format!("`{name}` broke this `ensures`")).note_at(span, "in this call")),
        })?;
        Ok(result)
    }

    pub fn run(&self, body: &'w Block, locals: Vec<(String, Value)>, types: Vec<(String, String)>) -> Result<Value> {
        settle(self.block(body, &mut Frame { locals, types, owner: None }))
    }

    pub fn compute(&self, expr: &'w Expr, locals: Vec<(String, Value)>, types: Vec<(String, String)>) -> Result<Value> {
        settle(self.eval(expr, &mut Frame { locals, types, owner: None }))
    }

    pub fn evaluate(&self, expr: &'w Expr, owner: Option<&'w ImplDecl>) -> Result<Value> {
        settle(self.eval(expr, &mut Frame::empty(owner)))
    }

    pub fn run_with_self(&self, expr: &'w Expr, value: Value) -> Result<Value> {
        settle(self.eval(expr, &mut Frame { locals: vec![("self".to_owned(), value)], types: Vec::new(), owner: None }))
    }

    pub fn holds(&self, proposition: &'w Expr, frame: &mut Frame<'w>) -> Result<bool> {
        match self.truth(proposition, frame) {
            Ok(value) => Ok(value),
            Err(Flow::Fail(diagnostic)) => Err(diagnostic),
            Err(Flow::Return(_)) => Err(Diagnostic::new(proposition.span, "a proposition cannot `return`")),
        }
    }

    pub(super) fn truth(&self, expr: &'w Expr, frame: &mut Frame<'w>) -> Step<bool> {
        let value = self.eval(expr, frame)?;
        self.symbolic_truth(value, expr.span)
    }

    pub(super) fn block(&self, block: &'w Block, frame: &mut Frame<'w>) -> Step<Value> {
        let depth = frame.locals.len();
        let result = block
            .stmts
            .iter()
            .try_for_each(|statement| self.statement(statement, frame))
            .and_then(|()| block.tail.as_ref().map_or(Ok(Value::Unit), |tail| self.eval(tail, frame)));
        frame.locals.truncate(depth);
        result
    }

    fn statement(&self, statement: &'w Stmt, frame: &mut Frame<'w>) -> Step<()> {
        match &statement.kind {
            StmtKind::Let { pattern: Pattern::Binding(name), ty, init, .. } => {
                let value = self.eval(init, frame)?;
                let value = match ty {
                    Some(ty) => self.conform(value, ty, frame.owner).or_else(|problem| fail(name.span, problem))?,
                    None => value,
                };
                frame.locals.push((name.name.clone(), value));
                Ok(())
            }
            StmtKind::Return(value) => {
                let value = value.as_ref().map_or(Ok(Value::Unit), |value| self.eval(value, frame))?;
                Err(Flow::Return(value))
            }
            StmtKind::Fact(fact) => match self.truth(&fact.proposition, frame)? {
                true => Ok(()),
                false => fail(fact.proposition.span, "this fact is false"),
            },
            StmtKind::Expr { expr, .. } => self.eval(expr, frame).map(|_| ()),
            StmtKind::Assign { .. } => fail(statement.span, "ideal values cannot be changed; bind a new name with `let`"),
            StmtKind::While { .. } | StmtKind::Break | StmtKind::Continue => fail(statement.span, "ideal code cannot loop; use recursion"),
            StmtKind::Let { .. } | StmtKind::Prop { .. } => fail(statement.span, "this statement is not available in ideal code"),
        }
    }

    pub(super) fn eval(&self, expr: &'w Expr, frame: &mut Frame<'w>) -> Step<Value> {
        let span = expr.span;
        match &expr.kind {
            ExprKind::Integer(value) => Ok(Value::Integer(value.clone())),
            ExprKind::Rational(value) => Ok(Value::Rational(value.clone())),
            ExprKind::Char(value) => Ok(Value::Char(*value)),
            ExprKind::Str(value) => Ok(Value::text(value)),
            ExprKind::Bool(value) => Ok(Value::Boolean(*value)),
            ExprKind::Unit => Ok(Value::Unit),
            ExprKind::Interpolated(parts) => self.interpolate(parts, frame),
            ExprKind::List(items) => items.iter().map(|item| self.eval(item, frame)).collect::<Step<Vec<_>>>().map(Value::list),
            ExprKind::Path(path) => match path.segments.as_slice() {
                [name] => self.name(&name.name, frame),
                [ty, name] => self.member(&segment_ref(ty), &name.name, frame),
                _ => fail(span, "ideal code names things as `name` or `Type::name`"),
            },
            ExprKind::Associated(ty, segments) => match (type_ref(ty), segments.as_slice()) {
                (Some(ty), [name]) => self.member(&ty, &name.name, frame),
                _ => fail(span, "ideal code names things as `name` or `Type::name`"),
            },
            ExprKind::Call { callee, args } => self.apply(callee, args, frame, span),
            ExprKind::MethodCall { receiver, method, args, .. } => {
                let receiver = self.eval(receiver, frame)?;
                let arguments = args.iter().map(|argument| self.eval(argument, frame)).collect::<Step<Vec<_>>>()?;
                self.method(receiver, method, arguments)
            }
            ExprKind::Field(receiver, name) => {
                let receiver = self.eval(receiver, frame)?;
                receiver.field(&name.name).cloned().map_or_else(|| fail(name.span, format!("{} has no field `{}`", receiver.kind(), name.name)), Ok)
            }
            ExprKind::Index(receiver, index) => {
                let list = self.elements(receiver, frame)?;
                let position = self.eval(index, frame)?;
                position
                    .as_usize()
                    .and_then(|at| list.get(at).cloned())
                    .map_or_else(|| fail(index.span, format!("index {} is outside a list of {}", position.show(), list.len())), Ok)
            }
            ExprKind::Slice { base, low, high } => {
                let list = self.elements(base, frame)?;
                let from = self.position(low, frame)?;
                let to = high.as_ref().map_or(Ok(list.len()), |high| self.position(high, frame))?;
                match from <= to && to <= list.len() {
                    true => Ok(Value::list(list[from..to].to_vec())),
                    false => fail(span, format!("range {from}..{to} is outside a list of {}", list.len())),
                }
            }
            ExprKind::Unary(operator, operand) => {
                let operand = self.eval(operand, frame)?;
                self.unary(*operator, operand, span)
            }
            ExprKind::Binary(operator, left, right) => self.binary(*operator, left, right, frame, span),
            ExprKind::StructLit { ty, fields } => self.record(ty, fields, frame),
            ExprKind::If { condition, then, otherwise } => match (self.truth(condition, frame)?, otherwise) {
                (true, _) => self.block(then, frame),
                (false, Some(otherwise)) => self.eval(otherwise, frame),
                (false, None) => Ok(Value::Unit),
            },
            ExprKind::Match { scrutinee, arms } => self.match_(scrutinee, arms, frame),
            ExprKind::Is(value, variant) => {
                let wanted = &variant.segments.last().expect("a path has a segment").name.name;
                match self.eval(value, frame)? {
                    Value::Variant { name, .. } => Ok(Value::Boolean(name == *wanted)),
                    other => fail(value.span, format!("`is` needs a pattern value, found {}", other.show())),
                }
            }
            ExprKind::Cast(value, target) => {
                let wanted = type_ref(target).map(|target| target.name);
                match self.eval(value, frame)? {
                    Value::Variant { name, payload } if Some(name.as_str()) == wanted => Ok(payload.map_or(Value::Unit, |payload| (*payload).clone())),
                    other => fail(span, format!("this is {}, not `{}`", other.show(), wanted.unwrap_or("that"))),
                }
            }
            ExprKind::Forall { binder, ty, condition, body } => self.forall(binder, ty, condition.as_deref(), body, frame),
            ExprKind::Block(block) => self.block(block, frame),
            ExprKind::SelfValue => frame.locals.iter().rev().find(|(local, _)| local == "self").map_or_else(|| fail(span, "there is no `self` here"), |(_, value)| Ok(value.clone())),
            ExprKind::TypeOf(_) | ExprKind::Old(_) | ExprKind::Plane(_) | ExprKind::Type(_) | ExprKind::Update { .. } => {
                fail(span, "this only exists in runtime code")
            }
        }
    }

    fn elements(&self, receiver: &'w Expr, frame: &mut Frame<'w>) -> Step<Rc<Vec<Value>>> {
        match self.eval(receiver, frame)? {
            Value::List(values) => Ok(values),
            other => fail(receiver.span, format!("expected a list, found {}", other.show())),
        }
    }

    fn position(&self, expr: &'w Expr, frame: &mut Frame<'w>) -> Step<usize> {
        let value = self.eval(expr, frame)?;
        value.as_usize().map_or_else(|| fail(expr.span, format!("{} is not a list position", value.show())), Ok)
    }

    fn name(&self, name: &'w Ident, frame: &mut Frame<'w>) -> Step<Value> {
        if let Some((_, value)) = frame.locals.iter().rev().find(|(local, _)| *local == name.name) {
            return Ok(value.clone());
        }
        if self.world.constants.contains_key(&name.name) {
            return Ok(self.constant(&name.name, name.span)?);
        }
        match self.world.variants.get(&name.name) {
            Some((_, variant)) if variant.payload.is_none() => Ok(Value::Variant { name: name.name.clone(), payload: None }),
            _ => fail(name.span, format!("unknown name `{}`", name.name)),
        }
    }

    pub(super) fn resolve<'a>(&self, name: &'a str, frame: &'a Frame<'w>) -> &'a str {
        let own = frame.owner.and_then(|owner| owner.target.as_ref()).and_then(type_ref);
        match (name, own) {
            ("Self", Some(target)) => target.name,
            _ => frame.types.iter().find(|(parameter, _)| parameter == name).map_or(name, |(_, bound)| bound.as_str()),
        }
    }

    fn member(&self, ty: &TypeRef<'w>, name: &'w Ident, frame: &mut Frame<'w>) -> Step<Value> {
        let type_name = self.resolve(ty.name, frame).to_owned();
        if let Some(value) = self.written(&type_name, &name.name, name.span)? {
            return Ok(value);
        }
        match self.world.variants.get(&name.name) {
            Some((pattern, variant)) if *pattern == type_name && variant.payload.is_none() => Ok(Value::Variant { name: name.name.clone(), payload: None }),
            _ => fail(name.span, format!("`{type_name}` has no `{}` in ideal code", name.name)),
        }
    }

    fn apply(&self, callee: &'w Expr, args: &'w [Expr], frame: &mut Frame<'w>, span: Span) -> Step<Value> {
        let (ty, name) = match &callee.kind {
            ExprKind::Path(path) => match path.segments.as_slice() {
                [name] => (None, &name.name),
                [ty, name] => (Some(segment_ref(ty)), &name.name),
                _ => return fail(callee.span, "this is not an ideal function"),
            },
            ExprKind::Associated(ty, segments) => match (type_ref(ty), segments.as_slice()) {
                (Some(ty), [name]) => (Some(ty), &name.name),
                _ => return fail(callee.span, "this is not an ideal function"),
            },
            ExprKind::Type(TypeExpr { kind: TypeKind::Path(path), .. }) => match path.segments.as_slice() {
                [ty, name] => (Some(segment_ref(ty)), &name.name),
                _ => return fail(callee.span, "this is not an ideal function"),
            },
            _ => return fail(callee.span, "this is not an ideal function"),
        };
        if let (None, "size_of", [Expr { kind: ExprKind::Path(path), .. }]) = (&ty, name.name.as_str(), args) {
            let measured = path_ref(path).map(|ty| self.resolve(ty.name, frame).to_owned());
            return match measured {
                Some(measured) => Ok(Value::integer(self.layout(&measured, span)?.size)),
                None => fail(span, "`size_of` takes a type"),
            };
        }
        let arguments = args.iter().map(|argument| self.eval(argument, frame)).collect::<Step<Vec<_>>>()?;
        let explicit = match &callee.kind {
            ExprKind::Path(path) => path.segments.last().map_or(Vec::new(), |segment| segment_ref(segment).arguments),
            _ => Vec::new(),
        };
        let explicit: Vec<String> = explicit.into_iter().filter_map(type_ref).map(|ty| self.resolve(ty.name, frame).to_owned()).collect();
        match ty {
            None if !explicit.is_empty() => match self.world.functions.get(&name.name) {
                Some(function) => Ok(self.call_with(function, None, explicit, arguments, span)?),
                None => fail(name.span, format!("unknown ideal function `{}`", name.name)),
            },
            None => self.call_named(name, arguments, frame, span),
            Some(ty) => self.call_member(&ty, name, arguments, frame, span),
        }
    }

    fn call_named(&self, name: &'w Ident, arguments: Vec<Value>, frame: &mut Frame<'w>, span: Span) -> Step<Value> {
        let sibling = frame.owner.and_then(|owner| functions(owner).find(|function| function.name.name == name.name));
        if let Some(function) = sibling {
            return Ok(self.call(function, frame.owner, arguments, span)?);
        }
        if let Some(function) = self.world.functions.get(&name.name) {
            return Ok(self.call(function, None, arguments, span)?);
        }
        match self.world.variants.get(&name.name) {
            Some((_, variant)) if variant.payload.is_some() => construct(&name.name, arguments, span),
            _ => fail(name.span, format!("unknown ideal function `{}`", name.name)),
        }
    }

    fn call_member(&self, ty: &TypeRef<'w>, name: &'w Ident, arguments: Vec<Value>, frame: &mut Frame<'w>, span: Span) -> Step<Value> {
        let own = frame.owner.filter(|_| ty.name == "Self").and_then(|owner| functions(owner).find(|function| function.name.name == name.name));
        if let Some(function) = own {
            return Ok(self.call(function, frame.owner, arguments, span)?);
        }
        let type_name = self.resolve(ty.name, frame).to_owned();
        if name.name == "from" && BUILTIN.contains(&type_name.as_str()) {
            return self.convert(&type_name, ty.arguments.first().copied(), arguments, span);
        }
        if let Some((owner, function)) = self.world.associated(&type_name, &name.name) {
            return Ok(self.call(function, Some(owner), arguments, span)?);
        }
        if let ("from_bytes", true, [bytes]) = (name.name.as_str(), self.world.made.contains_key(&type_name), arguments.as_slice()) {
            let size = self.layout(&type_name, span)?.size as usize;
            return match bytes.as_bytes().filter(|bytes| bytes.len() == size) {
                Some(bytes) => Ok(Value::Actual { ty: type_name, bytes: Rc::new(bytes) }),
                None => fail(span, format!("`{type_name}` is made of exactly {size} bytes, found {}", bytes.show())),
            };
        }
        match self.world.variants.get(&name.name) {
            Some((pattern, variant)) if *pattern == type_name && variant.payload.is_some() => construct(&name.name, arguments, span),
            _ => fail(name.span, format!("`{type_name}` has no ideal function `{}`", name.name)),
        }
    }

    fn method(&self, receiver: Value, name: &Ident, arguments: Vec<Value>) -> Step<Value> {
        match (&receiver, name.name.as_str(), arguments.as_slice()) {
            (Value::List(values), "len", []) => Ok(Value::integer(values.len())),
            (Value::Rational(value), "floor", []) => Ok(Value::Integer(value.floor().to_integer())),
            (Value::Integer(_), "floor", []) => Ok(receiver),
            _ => fail(name.span, format!("{} has no method `{}` taking {} arguments", receiver.kind(), name.name, arguments.len())),
        }
    }

    fn record(&self, ty: &'w TypeExpr, fields: &'w [(Ident, Expr)], frame: &mut Frame<'w>) -> Step<Value> {
        let type_name = type_ref(ty).map(|ty| self.resolve(ty.name, frame).to_owned()).unwrap_or_default();
        let Some(TypeDecl { body: TypeExpr { kind: TypeKind::Struct { fields: declared, .. }, .. }, .. }) = self.world.types.get(&type_name) else {
            return fail(ty.span, format!("`{type_name}` is not an ideal struct"));
        };
        if let Some((extra, _)) = fields.iter().find(|(name, _)| declared.iter().all(|field| field.name.name != name.name)) {
            return fail(extra.span, format!("`{type_name}` has no field `{}`", extra.name));
        }
        let values = declared
            .iter()
            .map(|field| {
                let Some((name, value)) = fields.iter().find(|(name, _)| name.name == field.name.name) else {
                    return fail(ty.span, format!("missing field `{}`", field.name.name));
                };
                let value = self.eval(value, frame)?;
                let value = self.conform(value, &field.ty, frame.owner).or_else(|problem| fail(name.span, problem))?;
                Ok((field.name.name.clone(), value))
            })
            .collect::<Step<BTreeMap<_, _>>>()?;
        Ok(Value::Record { ty: type_name, fields: Rc::new(values) })
    }

    fn match_(&self, scrutinee: &'w Expr, arms: &'w [MatchArm], frame: &mut Frame<'w>) -> Step<Value> {
        let Value::Variant { name, payload } = self.eval(scrutinee, frame)? else {
            return fail(scrutinee.span, "`match` needs a pattern value");
        };
        let Some(arm) = arms.iter().find(|arm| arm.variant.as_ref().is_none_or(|variant| variant.name == name)) else {
            return fail(scrutinee.span, format!("no arm for `{name}`"));
        };
        let depth = frame.locals.len();
        if let (Some(binding), Some(payload)) = (&arm.binding, payload) {
            frame.locals.push((binding.name.clone(), (*payload).clone()));
        }
        let result = self.eval(&arm.body, frame);
        frame.locals.truncate(depth);
        result
    }

    fn forall(&self, binder: &'w Ident, ty: &'w TypeExpr, condition: Option<&'w Expr>, body: &'w Expr, frame: &mut Frame<'w>) -> Step<Value> {
        let candidates = match type_ref(ty).map(|ty| self.resolve(ty.name, frame).to_owned()).as_deref() {
            Some("Boolean") => vec![Value::Boolean(false), Value::Boolean(true)],
            Some("Byte") => (0..=255).map(Value::Byte).collect(),
            _ => return fail(ty.span, "this `forall` cannot be decided by running it; only `Boolean` and `Byte` can be tried exhaustively"),
        };
        for candidate in candidates {
            if !self.instance(binder, candidate, condition, body, frame)? {
                return Ok(Value::Boolean(false));
            }
        }
        Ok(Value::Boolean(true))
    }

    pub(super) fn instance(&self, binder: &'w Ident, value: Value, condition: Option<&'w Expr>, body: &'w Expr, frame: &mut Frame<'w>) -> Step<bool> {
        let depth = frame.locals.len();
        frame.locals.push((binder.name.clone(), value));
        let result = condition.map_or(Ok(true), |condition| self.truth(condition, frame)).and_then(|applies| match applies {
            true => self.truth(body, frame),
            false => Ok(true),
        });
        frame.locals.truncate(depth);
        result
    }

    fn interpolate(&self, parts: &'w [Part], frame: &mut Frame<'w>) -> Step<Value> {
        let mut text = String::new();
        for part in parts {
            match part {
                Part::Text(literal) => text.push_str(literal),
                Part::Code(expr) => {
                    let value = self.eval(expr, frame)?;
                    text.push_str(&self.display(&value, expr.span)?);
                }
            }
        }
        Ok(Value::text(&text))
    }

    fn display(&self, value: &Value, span: Span) -> Result<String> {
        match value {
            Value::Char(c) => Ok(c.to_string()),
            Value::Actual { ty, bytes } => self.ideal(ty, bytes, "Integer", span).map(|value| value.show()),
            Value::List(_) => Ok(value.as_text().unwrap_or_else(|| value.show())),
            other => Ok(other.show()),
        }
    }
}

fn segment_ref(segment: &PathSegment) -> TypeRef<'_> {
    let arguments = segment
        .generics
        .iter()
        .filter_map(|argument| match &argument.value {
            GenericValue::Type(ty) => Some(ty),
            _ => None,
        })
        .collect();
    TypeRef { name: &segment.name.name, arguments }
}

fn construct(variant: &str, mut arguments: Vec<Value>, span: Span) -> Step<Value> {
    match (arguments.pop(), arguments.is_empty()) {
        (Some(payload), true) => Ok(Value::Variant { name: variant.to_owned(), payload: Some(Rc::new(payload)) }),
        _ => fail(span, format!("`{variant}` holds exactly one value")),
    }
}

pub fn compile_time(world: &World, scope: &Scope, expr: &Expr) -> Option<Result<Value>> {
    let ExprKind::Call { callee, .. } = &expr.kind else { return None };
    let ExprKind::Path(path) = &callee.kind else { return None };
    let [segment] = path.segments.as_slice() else { return None };
    let ideal = world.functions.contains_key(&segment.name.name) && scope.resolve_path(path).is_err();
    ideal.then(|| Evaluator::new(world).evaluate(expr, None))
}

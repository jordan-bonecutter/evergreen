use crate::diagnostics::{Diagnostic, Result};
use crate::ideal::world::{TypeRef, World, facts, functions, functions_of, implemented, type_ref};
use crate::source::Span;
use crate::syntax::ast::*;

#[derive(Clone, Debug, PartialEq)]
pub enum Ty {
    Unknown,
    Never,
    Unit,
    Integer,
    Rational,
    Char,
    Byte,
    Boolean,
    List(Box<Ty>),
    Named(String, Vec<Ty>),
    Made(String),
    Param(String),
}

pub struct Signature {
    pub generics: Vec<(String, Vec<String>)>,
    pub params: Vec<Ty>,
    pub ret: Ty,
}

#[derive(Clone, Default)]
pub struct Scope<'w> {
    locals: Vec<(String, Ty)>,
    generics: Vec<(String, Vec<String>)>,
    bindings: Vec<(String, Ty)>,
    this: Option<Ty>,
    owner: Option<&'w ImplDecl>,
    returns: Option<Ty>,
}

pub struct Typing<'w> {
    pub world: &'w World,
}

impl Ty {
    pub fn list(element: Ty) -> Ty {
        Ty::List(Box::new(element))
    }

    pub fn bytes() -> Ty {
        Ty::list(Ty::Byte)
    }

    pub fn show(&self) -> String {
        match self {
            Ty::Unknown => "_".to_owned(),
            Ty::Never => "never".to_owned(),
            Ty::Unit => "()".to_owned(),
            Ty::Integer => "Integer".to_owned(),
            Ty::Rational => "Rational".to_owned(),
            Ty::Char => "Char".to_owned(),
            Ty::Byte => "Byte".to_owned(),
            Ty::Boolean => "Boolean".to_owned(),
            Ty::List(element) => format!("list<{}>", element.show()),
            Ty::Named(name, arguments) if arguments.is_empty() => name.clone(),
            Ty::Named(name, arguments) => format!("{name}<{}>", arguments.iter().map(Ty::show).collect::<Vec<_>>().join(", ")),
            Ty::Made(name) | Ty::Param(name) => name.clone(),
        }
    }

    fn whole(&self) -> bool {
        matches!(self, Ty::Integer | Ty::Unknown | Ty::Never)
    }

    fn numeric(&self) -> bool {
        self.whole() || *self == Ty::Rational
    }

    fn ordered(&self) -> bool {
        self.numeric() || matches!(self, Ty::Char | Ty::Byte)
    }

    fn open(&self, generics: &[(String, Vec<String>)]) -> bool {
        match self {
            Ty::Param(name) => generics.iter().any(|(generic, _)| generic == name),
            Ty::List(element) => element.open(generics),
            Ty::Named(_, arguments) => arguments.iter().any(|argument| argument.open(generics)),
            _ => false,
        }
    }

    fn substitute(&self, bound: &[(String, Ty)]) -> Ty {
        match self {
            Ty::Param(name) => bound.iter().find(|(parameter, _)| parameter == name).map_or_else(|| self.clone(), |(_, ty)| ty.clone()),
            Ty::List(element) => Ty::list(element.substitute(bound)),
            Ty::Named(name, arguments) => Ty::Named(name.clone(), arguments.iter().map(|argument| argument.substitute(bound)).collect()),
            other => other.clone(),
        }
    }
}

pub fn assignable(from: &Ty, to: &Ty) -> bool {
    match (from, to) {
        (Ty::Unknown | Ty::Never, _) | (_, Ty::Unknown) => true,
        (Ty::Integer, Ty::Rational) => true,
        (Ty::List(a), Ty::List(b)) => assignable(a, b),
        (Ty::Named(a, x), Ty::Named(b, y)) => a == b && x.len() == y.len() && x.iter().zip(y).all(|(x, y)| assignable(x, y)),
        (a, b) => a == b,
    }
}

fn join(a: &Ty, b: &Ty) -> Option<Ty> {
    match (a, b) {
        (Ty::Unknown | Ty::Never, other) | (other, Ty::Unknown | Ty::Never) => Some(other.clone()),
        (Ty::List(x), Ty::List(y)) => join(x, y).map(Ty::list),
        (Ty::Named(m, x), Ty::Named(n, y)) if m == n && x.len() == y.len() => x.iter().zip(y).map(|(x, y)| join(x, y)).collect::<Option<Vec<_>>>().map(|arguments| Ty::Named(m.clone(), arguments)),
        (Ty::Rational, other) | (other, Ty::Rational) if other.numeric() => Some(Ty::Rational),
        (a, b) if a == b => Some(a.clone()),
        _ => None,
    }
}

fn bind(pattern: &Ty, actual: &Ty, generics: &[(String, Vec<String>)], bound: &mut Vec<(String, Ty)>) {
    match (pattern, actual) {
        (Ty::Param(name), _) if generics.iter().any(|(generic, _)| generic == name) && bound.iter().all(|(known, _)| known != name) => bound.push((name.clone(), actual.clone())),
        (Ty::List(pattern), Ty::List(actual)) => bind(pattern, actual, generics, bound),
        (Ty::Named(m, patterns), Ty::Named(n, actuals)) if m == n => patterns.iter().zip(actuals).for_each(|(pattern, actual)| bind(pattern, actual, generics, bound)),
        _ => {}
    }
}

fn mismatch(span: Span, wanted: &Ty, found: &Ty) -> Diagnostic {
    Diagnostic::new(span, format!("expected `{}`, found `{}`", wanted.show(), found.show()))
}

fn generics_of(generics: &Generics) -> Vec<(String, Vec<String>)> {
    generics
        .params
        .iter()
        .map(|parameter| {
            let bounds = match &parameter.kind {
                GenericKind::Type { bounds } => bounds.iter().filter_map(|bound| bound.segments.last()).map(|segment| segment.name.name.clone()).collect(),
                _ => Vec::new(),
            };
            (parameter.name.name.clone(), bounds)
        })
        .collect()
}

impl<'w> Typing<'w> {
    pub fn check(world: &'w World) -> Result<()> {
        let typing = Typing { world };
        world.types.values().try_for_each(|decl| typing.declared(decl))?;
        world.constants.values().try_for_each(|constant| {
            let wanted = typing.resolve(&constant.ty, &Scope::default())?;
            typing.expect(&constant.value, &mut Scope::default(), &wanted)
        })?;
        world.functions.values().try_for_each(|function| typing.function(function, &Scope::default()))?;
        world.impls.iter().try_for_each(|decl| typing.implementation(decl))?;
        world.made.iter().try_for_each(|(name, made)| {
            let mut scope = Scope { locals: vec![("self".to_owned(), Ty::Made(name.clone()))], ..Scope::default() };
            made.constraints.iter().filter(|constraint| !matches!(constraint.proposition.kind, ExprKind::Is(..))).try_for_each(|constraint| typing.expect(&constraint.proposition, &mut scope, &Ty::Boolean))
        })
    }

    fn declared(&self, decl: &TypeDecl) -> Result<()> {
        let scope = Scope { generics: generics_of(&decl.generics), ..Scope::default() };
        match &decl.body.kind {
            TypeKind::Struct { fields, .. } => fields.iter().try_for_each(|field| self.resolve(&field.ty, &scope).map(|_| ())),
            TypeKind::Pattern { variants } => variants.iter().filter_map(|variant| variant.payload.as_ref()).try_for_each(|payload| self.resolve(payload, &scope).map(|_| ())),
            _ => self.resolve(&decl.body, &scope).map(|_| ()),
        }
    }

    fn implementation(&self, decl: &'w ImplDecl) -> Result<()> {
        let outer = Scope::default();
        let this = decl.target.as_ref().map(|target| self.resolve(target, &outer)).transpose()?;
        let contract = self.world.contract(decl);
        let arguments = implemented(decl).map_or(Vec::new(), |implemented| implemented.arguments);
        let bindings = match contract {
            Some(contract) => contract.generics.params.iter().zip(arguments).map(|(parameter, argument)| Ok((parameter.name.name.clone(), self.resolve(argument, &outer)?))).collect::<Result<Vec<_>>>()?,
            None => Vec::new(),
        };
        let scope = Scope { bindings, this, owner: Some(decl), ..Scope::default() };
        functions(decl).try_for_each(|function| self.function(function, &scope))?;
        facts(&decl.members).try_for_each(|fact| self.expect(&fact.proposition, &mut scope.clone(), &Ty::Boolean))?;
        let Some(contract) = contract else { return Ok(()) };
        facts(&contract.members).try_for_each(|fact| self.expect(&fact.proposition, &mut scope.clone(), &Ty::Boolean).map_err(|diagnostic| self.within(diagnostic, decl)))?;
        functions_of(&contract.members).try_for_each(|promised| {
            let Some(provided) = functions(decl).find(|function| function.name.name == promised.name.name) else { return Ok(()) };
            let (wanted, found) = (self.signature(promised, &scope)?, self.signature(provided, &scope)?);
            if wanted.params != found.params || wanted.ret != found.ret {
                let show = |signature: &Signature| format!("({}) -> {}", signature.params.iter().map(Ty::show).collect::<Vec<_>>().join(", "), signature.ret.show());
                return Err(Diagnostic::new(provided.name.span, format!("`{}` must be `{}` here, found `{}`", promised.name.name, show(&wanted), show(&found))));
            }
            let mut promised_scope = self.entered(promised, &scope)?;
            promised_scope.locals.push(("result".to_owned(), wanted.ret));
            promised.ensures.iter().try_for_each(|promise| self.expect(promise, &mut promised_scope, &Ty::Boolean).map_err(|diagnostic| self.within(diagnostic, decl)))
        })
    }

    fn within(&self, diagnostic: Diagnostic, decl: &ImplDecl) -> Diagnostic {
        match &decl.trait_path {
            Some(path) => diagnostic.note_at(path.span, "for this impl"),
            None => diagnostic,
        }
    }

    fn entered(&self, function: &FnDecl, outer: &Scope<'w>) -> Result<Scope<'w>> {
        let mut scope = Scope { generics: generics_of(&function.generics), locals: Vec::new(), returns: None, ..outer.clone() };
        for parameter in &function.params {
            let ty = self.resolve(&parameter.ty, &scope)?;
            scope.locals.push((parameter.name.name.clone(), ty));
        }
        scope.returns = Some(function.ret.as_ref().map_or(Ok(Ty::Unit), |ret| self.resolve(ret, &scope))?);
        Ok(scope)
    }

    pub fn signature(&self, function: &FnDecl, outer: &Scope<'w>) -> Result<Signature> {
        let scope = self.entered(function, outer)?;
        Ok(Signature { generics: scope.generics.clone(), params: scope.locals.iter().map(|(_, ty)| ty.clone()).collect(), ret: scope.returns.clone().unwrap_or(Ty::Unit) })
    }

    fn function(&self, function: &'w FnDecl, outer: &Scope<'w>) -> Result<()> {
        let FnBody::Block(body) = &function.body else { return Ok(()) };
        let mut scope = self.entered(function, outer)?;
        let returns = scope.returns.clone().unwrap_or(Ty::Unit);
        function.requires.iter().try_for_each(|requirement| self.expect(requirement, &mut scope, &Ty::Boolean))?;
        match function.ret {
            Some(_) => self.expect_block(body, &mut scope, &returns)?,
            None => self.block(body, &mut scope).map(|_| ())?,
        }
        scope.locals.push(("result".to_owned(), returns));
        function.ensures.iter().try_for_each(|promise| self.expect(promise, &mut scope, &Ty::Boolean))
    }

    pub fn resolve(&self, ty: &TypeExpr, scope: &Scope<'w>) -> Result<Ty> {
        let wanted = type_ref(ty).ok_or_else(|| Diagnostic::new(ty.span, "this type has no ideal values"))?;
        self.named(&wanted, ty.span, scope)
    }

    fn named(&self, wanted: &TypeRef, span: Span, scope: &Scope<'w>) -> Result<Ty> {
        let argument = |index: usize| wanted.arguments.get(index).map(|argument| self.resolve(argument, scope)).transpose();
        if let Some((_, bound)) = scope.bindings.iter().find(|(name, _)| name == wanted.name) {
            return Ok(bound.clone());
        }
        if scope.generics.iter().any(|(name, _)| name == wanted.name) {
            return Ok(Ty::Param(wanted.name.to_owned()));
        }
        match wanted.name {
            "Self" => scope.this.clone().ok_or_else(|| Diagnostic::new(span, "there is no `Self` here")),
            "Integer" => Ok(Ty::Integer),
            "Rational" => Ok(Ty::Rational),
            "Char" => Ok(Ty::Char),
            "Byte" => Ok(Ty::Byte),
            "Boolean" => Ok(Ty::Boolean),
            "list" => argument(0)?.map(Ty::list).ok_or_else(|| Diagnostic::new(span, "`list` needs an element type")),
            name if self.world.made.contains_key(name) => Ok(Ty::Made(name.to_owned())),
            name => match self.world.types.get(name) {
                None => Err(Diagnostic::new(span, format!("unknown ideal type `{name}`"))),
                Some(decl) if matches!(decl.body.kind, TypeKind::Struct { .. } | TypeKind::Pattern { .. }) => {
                    let arguments = (0..decl.generics.params.len()).map(|index| Ok(argument(index)?.unwrap_or(Ty::Unknown))).collect::<Result<Vec<_>>>()?;
                    Ok(Ty::Named(name.to_owned(), arguments))
                }
                Some(decl) => self.resolve(&decl.body, &Scope::default()),
            },
        }
    }

    pub fn expect(&self, expr: &'w Expr, scope: &mut Scope<'w>, wanted: &Ty) -> Result<()> {
        match (&expr.kind, wanted) {
            (ExprKind::Integer(value), Ty::Byte) => match u8::try_from(value) {
                Ok(_) => Ok(()),
                Err(_) => Err(Diagnostic::new(expr.span, format!("{value} does not fit in a `Byte`"))),
            },
            (ExprKind::List(items), Ty::List(element)) => items.iter().try_for_each(|item| self.expect(item, scope, element)),
            (ExprKind::Binary(BinaryOp::Concat, left, right), Ty::List(_)) => self.expect(left, scope, wanted).and_then(|()| self.expect(right, scope, wanted)),
            (ExprKind::If { condition, then, otherwise: Some(otherwise) }, _) => {
                self.expect(condition, scope, &Ty::Boolean)?;
                self.expect_block(then, scope, wanted)?;
                self.expect(otherwise, scope, wanted)
            }
            (ExprKind::Block(block), _) => self.expect_block(block, scope, wanted),
            (ExprKind::Match { scrutinee, arms }, _) => self.match_(scrutinee, arms, scope, Some(wanted)).map(|_| ()),
            (ExprKind::Call { callee, args }, Ty::Named(pattern, _)) => match self.constructor(callee, pattern, args) {
                Some((variant, held)) => {
                    let payload = self.variant(wanted, variant)?;
                    self.expect(held, scope, &payload.unwrap_or(Ty::Unit))
                }
                None => self.fits(expr, scope, wanted),
            },
            _ => self.fits(expr, scope, wanted),
        }
    }

    fn fits(&self, expr: &'w Expr, scope: &mut Scope<'w>, wanted: &Ty) -> Result<()> {
        let found = self.infer(expr, scope)?;
        if assignable(&found, wanted) { Ok(()) } else { Err(mismatch(expr.span, wanted, &found)) }
    }

    fn constructor(&self, callee: &'w Expr, pattern: &str, args: &'w [Expr]) -> Option<(&'w PathSegment, &'w Expr)> {
        let (ExprKind::Path(path), [held]) = (&callee.kind, args) else { return None };
        let (variant, owners) = path.segments.split_last()?;
        let owned = match owners {
            [] => true,
            [owner] => owner.name.name == pattern,
            _ => false,
        };
        let declared = self.world.variants.get(&variant.name.name).is_some_and(|(owner, declared)| owner == pattern && declared.payload.is_some());
        (owned && declared).then_some((variant, held))
    }

    fn within_block<T>(&self, block: &'w Block, scope: &mut Scope<'w>, tail: impl FnOnce(&Self, &mut Scope<'w>) -> Result<T>) -> Result<T> {
        let depth = scope.locals.len();
        let result = block.stmts.iter().try_for_each(|statement| self.statement(statement, scope)).and_then(|()| tail(self, scope));
        scope.locals.truncate(depth);
        result
    }

    fn ends(&self, block: &Block) -> Ty {
        match block.stmts.last().map(|last| &last.kind) {
            Some(StmtKind::Return(_)) => Ty::Never,
            _ => Ty::Unit,
        }
    }

    fn expect_block(&self, block: &'w Block, scope: &mut Scope<'w>, wanted: &Ty) -> Result<()> {
        let ended = self.ends(block);
        self.within_block(block, scope, |typing, scope| match &block.tail {
            Some(tail) => typing.expect(tail, scope, wanted),
            None if assignable(&ended, wanted) => Ok(()),
            None => Err(mismatch(block.span, wanted, &ended)),
        })
    }

    fn block(&self, block: &'w Block, scope: &mut Scope<'w>) -> Result<Ty> {
        let ended = self.ends(block);
        self.within_block(block, scope, |typing, scope| match &block.tail {
            Some(tail) => typing.infer(tail, scope),
            None => Ok(ended),
        })
    }

    fn statement(&self, statement: &'w Stmt, scope: &mut Scope<'w>) -> Result<()> {
        match &statement.kind {
            StmtKind::Let { pattern: Pattern::Binding(name), ty, init, .. } => {
                let bound = match ty {
                    Some(ty) => {
                        let wanted = self.resolve(ty, scope)?;
                        self.expect(init, scope, &wanted)?;
                        wanted
                    }
                    None => self.infer(init, scope)?,
                };
                scope.locals.push((name.name.clone(), bound));
                Ok(())
            }
            StmtKind::Return(value) => match (value, scope.returns.clone()) {
                (Some(value), Some(wanted)) => self.expect(value, scope, &wanted),
                (Some(value), None) => self.infer(value, scope).map(|_| ()),
                (None, Some(wanted)) if !assignable(&Ty::Unit, &wanted) => Err(mismatch(statement.span, &wanted, &Ty::Unit)),
                (None, _) => Ok(()),
            },
            StmtKind::Fact(fact) => self.expect(&fact.proposition, scope, &Ty::Boolean),
            StmtKind::Expr { expr, .. } => self.infer(expr, scope).map(|_| ()),
            StmtKind::Assign { .. } => Err(Diagnostic::new(statement.span, "ideal values cannot be changed; bind a new name with `let`")),
            StmtKind::While { .. } | StmtKind::Break | StmtKind::Continue => Err(Diagnostic::new(statement.span, "ideal code cannot loop; use recursion")),
            StmtKind::Let { .. } | StmtKind::Prop { .. } => Err(Diagnostic::new(statement.span, "this statement is not available in ideal code")),
        }
    }

    pub fn infer(&self, expr: &'w Expr, scope: &mut Scope<'w>) -> Result<Ty> {
        let span = expr.span;
        match &expr.kind {
            ExprKind::Integer(_) => Ok(Ty::Integer),
            ExprKind::Rational(_) => Ok(Ty::Rational),
            ExprKind::Char(_) => Ok(Ty::Char),
            ExprKind::Str(_) => Ok(Ty::list(Ty::Char)),
            ExprKind::Bool(_) => Ok(Ty::Boolean),
            ExprKind::Unit => Ok(Ty::Unit),
            ExprKind::Interpolated(parts) => {
                parts.iter().try_for_each(|part| match part {
                    Part::Code(code) => self.infer(code, scope).map(|_| ()),
                    Part::Text(_) => Ok(()),
                })?;
                Ok(Ty::list(Ty::Char))
            }
            ExprKind::List(items) => {
                let found = items.iter().map(|item| self.infer(item, scope)).collect::<Result<Vec<_>>>()?;
                let joined = found.iter().try_fold(Ty::Unknown, |element, found| join(&element, found));
                let fitting = joined.or_else(|| found.iter().find(|candidate| items.iter().all(|item| self.expect(item, scope, candidate).is_ok())).cloned());
                let element = fitting.or_else(|| found.first().cloned()).unwrap_or(Ty::Unknown);
                items.iter().try_for_each(|item| self.expect(item, scope, &element))?;
                Ok(Ty::list(element))
            }
            ExprKind::SelfValue => self.local("self", scope).ok_or_else(|| Diagnostic::new(span, "there is no `self` here")),
            ExprKind::Path(path) => match path.segments.as_slice() {
                [name] => self.name(&name.name, scope),
                [ty, name] => self.member(&self.named(&segment(ty), path.span, scope)?, &name.name),
                _ => Err(Diagnostic::new(span, "ideal code names things as `name` or `Type::name`")),
            },
            ExprKind::Associated(ty, segments) => match segments.as_slice() {
                [name] => self.member(&self.resolve(ty, scope)?, &name.name),
                _ => Err(Diagnostic::new(span, "ideal code names things as `name` or `Type::name`")),
            },
            ExprKind::Call { callee, args } => self.call(callee, args, scope, span),
            ExprKind::MethodCall { receiver, method, args, .. } => {
                let receiver = self.infer(receiver, scope)?;
                args.iter().try_for_each(|argument| self.infer(argument, scope).map(|_| ()))?;
                match (&receiver, method.name.as_str(), args.len()) {
                    (Ty::List(_) | Ty::Unknown, "len", 0) => Ok(Ty::Integer),
                    (receiver, "floor", 0) if receiver.numeric() => Ok(Ty::Integer),
                    _ => Err(Diagnostic::new(method.span, format!("`{}` has no method `{}` taking {} arguments", receiver.show(), method.name, args.len()))),
                }
            }
            ExprKind::Field(receiver, name) => match self.infer(receiver, scope)? {
                Ty::Named(owner, arguments) => self.field(&owner, &arguments, name),
                Ty::Unknown => Ok(Ty::Unknown),
                other => Err(Diagnostic::new(name.span, format!("`{}` has no field `{}`", other.show(), name.name))),
            },
            ExprKind::Index(receiver, index) => {
                let element = self.element(receiver, scope)?;
                self.position(index, scope)?;
                Ok(element)
            }
            ExprKind::Slice { base, low, high } => {
                let element = self.element(base, scope)?;
                self.position(low, scope)?;
                high.iter().try_for_each(|high| self.position(high, scope))?;
                Ok(Ty::list(element))
            }
            ExprKind::Unary(operator, operand) => {
                let found = self.infer(operand, scope)?;
                match operator {
                    UnaryOp::Not if assignable(&found, &Ty::Boolean) => Ok(Ty::Boolean),
                    UnaryOp::Negate if found.numeric() => Ok(if found == Ty::Rational { Ty::Rational } else { Ty::Integer }),
                    _ => Err(Diagnostic::new(span, format!("this operator does not apply to `{}`", found.show()))),
                }
            }
            ExprKind::Binary(operator, left, right) => self.binary(*operator, left, right, scope, span),
            ExprKind::StructLit { ty, fields } => self.record(ty, fields, scope),
            ExprKind::If { condition, then, otherwise } => {
                self.expect(condition, scope, &Ty::Boolean)?;
                let found = self.block(then, scope)?;
                match otherwise {
                    Some(otherwise) => {
                        let other = self.infer(otherwise, scope)?;
                        match join(&found, &other) {
                            Some(joined) => Ok(joined),
                            None if self.expect(otherwise, scope, &found).is_ok() => Ok(found),
                            None => self.expect_block(then, scope, &other).map(|()| other),
                        }
                    }
                    None => Ok(Ty::Unit),
                }
            }
            ExprKind::Match { scrutinee, arms } => self.match_(scrutinee, arms, scope, None),
            ExprKind::Is(value, variant) => {
                let found = self.infer(value, scope)?;
                self.variant(&found, variant.segments.last().expect("a path has a segment"))?;
                Ok(Ty::Boolean)
            }
            ExprKind::Cast(value, target) => {
                let found = self.infer(value, scope)?;
                let TypeKind::Path(path) = &target.kind else { return Err(Diagnostic::new(target.span, "`as` in ideal code names a variant")) };
                Ok(self.variant(&found, path.segments.last().expect("a path has a segment"))?.unwrap_or(Ty::Unit))
            }
            ExprKind::Forall { binder, ty, condition, body } => {
                let bound = self.resolve(ty, scope)?;
                scope.locals.push((binder.name.clone(), bound));
                let checked = condition.iter().try_for_each(|condition| self.expect(condition, scope, &Ty::Boolean)).and_then(|()| self.expect(body, scope, &Ty::Boolean));
                scope.locals.pop();
                checked.map(|()| Ty::Boolean)
            }
            ExprKind::Block(block) => self.block(block, scope),
            ExprKind::TypeOf(_) | ExprKind::Old(_) | ExprKind::Plane(_) | ExprKind::Type(_) | ExprKind::Update { .. } => Err(Diagnostic::new(span, "this only exists in runtime code")),
        }
    }

    fn local(&self, name: &str, scope: &Scope<'w>) -> Option<Ty> {
        scope.locals.iter().rev().find(|(local, _)| local == name).map(|(_, ty)| ty.clone())
    }

    fn name(&self, name: &Ident, scope: &Scope<'w>) -> Result<Ty> {
        if let Some(local) = self.local(&name.name, scope) {
            return Ok(local);
        }
        if let Some(constant) = self.world.constants.get(&name.name) {
            return self.resolve(&constant.ty, &Scope::default());
        }
        match self.world.variants.get(&name.name) {
            Some((pattern, variant)) if variant.payload.is_none() => Ok(self.pattern(pattern)),
            _ => Err(Diagnostic::new(name.span, format!("unknown name `{}`", name.name))),
        }
    }

    fn pattern(&self, name: &str) -> Ty {
        let parameters = self.world.types.get(name).map_or(0, |decl| decl.generics.params.len());
        Ty::Named(name.to_owned(), vec![Ty::Unknown; parameters])
    }

    fn member(&self, owner: &Ty, name: &'w Ident) -> Result<Ty> {
        match owner {
            Ty::Made(made) => match self.world.associated.get(&(made.clone(), name.name.clone())) {
                Some(constant) => self.infer(&constant.value, &mut Scope::default()),
                None => Err(Diagnostic::new(name.span, format!("`{made}` has no constant `{}`", name.name))),
            },
            Ty::Named(pattern, _) if self.world.variants.get(&name.name).is_some_and(|(owner, variant)| owner == pattern && variant.payload.is_none()) => Ok(owner.clone()),
            other => Err(Diagnostic::new(name.span, format!("`{}` has no `{}`", other.show(), name.name))),
        }
    }

    fn field(&self, owner: &str, arguments: &[Ty], name: &Ident) -> Result<Ty> {
        let missing = || Diagnostic::new(name.span, format!("`{owner}` has no field `{}`", name.name));
        let decl = self.world.types.get(owner).ok_or_else(missing)?;
        let TypeKind::Struct { fields, .. } = &decl.body.kind else { return Err(missing()) };
        let field = fields.iter().find(|field| field.name.name == name.name).ok_or_else(missing)?;
        let scope = Scope { generics: generics_of(&decl.generics), ..Scope::default() };
        let bound: Vec<(String, Ty)> = decl.generics.params.iter().map(|parameter| parameter.name.name.clone()).zip(arguments.iter().cloned()).collect();
        Ok(self.resolve(&field.ty, &scope)?.substitute(&bound))
    }

    fn variant(&self, owner: &Ty, name: &PathSegment) -> Result<Option<Ty>> {
        let Ty::Named(pattern, arguments) = owner else {
            return match owner {
                Ty::Unknown => Ok(Some(Ty::Unknown)),
                other => Err(Diagnostic::new(name.name.span, format!("`{}` is not a pattern", other.show()))),
            };
        };
        let missing = || Diagnostic::new(name.name.span, format!("`{pattern}` has no variant `{}`", name.name.name));
        let decl = self.world.types.get(pattern).ok_or_else(missing)?;
        let TypeKind::Pattern { variants } = &decl.body.kind else { return Err(missing()) };
        let variant = variants.iter().find(|variant| variant.name.name == name.name.name).ok_or_else(missing)?;
        let scope = Scope { generics: generics_of(&decl.generics), ..Scope::default() };
        let bound: Vec<(String, Ty)> = decl.generics.params.iter().map(|parameter| parameter.name.name.clone()).zip(arguments.iter().cloned()).collect();
        variant.payload.as_ref().map(|payload| Ok(self.resolve(payload, &scope)?.substitute(&bound))).transpose()
    }

    fn element(&self, receiver: &'w Expr, scope: &mut Scope<'w>) -> Result<Ty> {
        match self.infer(receiver, scope)? {
            Ty::List(element) => Ok(*element),
            Ty::Unknown => Ok(Ty::Unknown),
            other => Err(mismatch(receiver.span, &Ty::list(Ty::Unknown), &other)),
        }
    }

    fn position(&self, index: &'w Expr, scope: &mut Scope<'w>) -> Result<()> {
        let found = self.infer(index, scope)?;
        if found.whole() { Ok(()) } else { Err(mismatch(index.span, &Ty::Integer, &found)) }
    }

    fn binary(&self, operator: BinaryOp, left: &'w Expr, right: &'w Expr, scope: &mut Scope<'w>, span: Span) -> Result<Ty> {
        let (a, b) = match operator {
            BinaryOp::Eq | BinaryOp::Ne | BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge | BinaryOp::Concat => self.agreed(left, right, scope)?,
            _ => (self.infer(left, scope)?, self.infer(right, scope)?),
        };
        let wrong = || Diagnostic::new(span, format!("this operator does not apply to `{}` and `{}`", a.show(), b.show()));
        let rational = a == Ty::Rational || b == Ty::Rational;
        match operator {
            BinaryOp::And | BinaryOp::Or | BinaryOp::Implies | BinaryOp::Iff => (assignable(&a, &Ty::Boolean) && assignable(&b, &Ty::Boolean)).then_some(Ty::Boolean).ok_or_else(wrong),
            BinaryOp::Concat => match (&a, &b) {
                (Ty::List(_) | Ty::Unknown, Ty::List(_) | Ty::Unknown) => join(&a, &b).ok_or_else(wrong),
                _ => Err(wrong()),
            },
            BinaryOp::Eq | BinaryOp::Ne => join(&a, &b).map(|_| Ty::Boolean).ok_or_else(wrong),
            BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge if a.ordered() && join(&a, &b).is_some() => Ok(Ty::Boolean),
            BinaryOp::Div if a.numeric() && b.numeric() => Ok(Ty::Rational),
            BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul if a.numeric() && b.numeric() => Ok(if rational { Ty::Rational } else { Ty::Integer }),
            BinaryOp::Rem | BinaryOp::BitAnd | BinaryOp::BitOr | BinaryOp::BitXor | BinaryOp::Shl | BinaryOp::Shr if a.whole() && b.whole() => Ok(Ty::Integer),
            _ => Err(wrong()),
        }
    }

    fn agreed(&self, left: &'w Expr, right: &'w Expr, scope: &mut Scope<'w>) -> Result<(Ty, Ty)> {
        let (a, b) = (self.infer(left, scope)?, self.infer(right, scope)?);
        match join(&a, &b) {
            Some(_) => Ok((a, b)),
            None => self.expect(right, scope, &a).map(|()| (a.clone(), a.clone())).or_else(|error| self.expect(left, scope, &b).map(|()| (b.clone(), b.clone())).map_err(|_| error)),
        }
    }

    fn record(&self, ty: &'w TypeExpr, fields: &'w [(Ident, Expr)], scope: &mut Scope<'w>) -> Result<Ty> {
        let Ty::Named(owner, arguments) = self.resolve(ty, scope)? else {
            return Err(Diagnostic::new(ty.span, "this is not an ideal struct"));
        };
        let Some(TypeDecl { body: TypeExpr { kind: TypeKind::Struct { fields: declared, .. }, .. }, .. }) = self.world.types.get(&owner) else {
            return Err(Diagnostic::new(ty.span, format!("`{owner}` is not an ideal struct")));
        };
        if let Some(missing) = declared.iter().find(|field| fields.iter().all(|(name, _)| name.name != field.name.name)) {
            return Err(Diagnostic::new(ty.span, format!("missing field `{}`", missing.name.name)));
        }
        fields.iter().try_for_each(|(name, value)| {
            let wanted = self.field(&owner, &arguments, name)?;
            self.expect(value, scope, &wanted)
        })?;
        Ok(Ty::Named(owner, arguments))
    }

    fn match_(&self, scrutinee: &'w Expr, arms: &'w [MatchArm], scope: &mut Scope<'w>, wanted: Option<&Ty>) -> Result<Ty> {
        let subject = self.infer(scrutinee, scope)?;
        let Ty::Named(pattern, _) = &subject else {
            return Err(Diagnostic::new(scrutinee.span, format!("`match` needs a pattern value, found `{}`", subject.show())));
        };
        let variants: Vec<&str> = match self.world.types.get(pattern).map(|decl| &decl.body.kind) {
            Some(TypeKind::Pattern { variants }) => variants.iter().map(|variant| variant.name.name.as_str()).collect(),
            _ => return Err(Diagnostic::new(scrutinee.span, format!("`{pattern}` is not a pattern"))),
        };
        let covered = |name: &str| arms.iter().any(|arm| arm.variant.as_ref().is_none_or(|variant| variant.name == name));
        if let Some(missing) = variants.iter().find(|variant| !covered(variant)) {
            return Err(Diagnostic::new(scrutinee.span, format!("`match` does not cover `{missing}`")));
        }
        let mut result = Ty::Never;
        for arm in arms {
            let depth = scope.locals.len();
            if let Some(variant) = &arm.variant {
                let payload = self.variant(&subject, &PathSegment { name: variant.clone(), generics: Vec::new() })?;
                match (&arm.binding, payload) {
                    (Some(binding), Some(payload)) => scope.locals.push((binding.name.clone(), payload)),
                    (Some(binding), None) => return Err(Diagnostic::new(binding.span, format!("`{}` holds nothing to bind", variant.name))),
                    _ => {}
                }
            }
            let found = match wanted {
                Some(wanted) => self.expect(&arm.body, scope, wanted).map(|()| wanted.clone()),
                None => self.infer(&arm.body, scope),
            };
            scope.locals.truncate(depth);
            let found = found?;
            result = join(&result, &found).ok_or_else(|| mismatch(arm.body.span, &result, &found))?;
        }
        Ok(result)
    }

    fn call(&self, callee: &'w Expr, args: &'w [Expr], scope: &mut Scope<'w>, span: Span) -> Result<Ty> {
        let (owner, name, explicit) = match &callee.kind {
            ExprKind::Path(path) => match path.segments.as_slice() {
                [name] => (None, &name.name, segment(name).arguments),
                [ty, name] => (Some(self.named(&segment(ty), path.span, scope)?), &name.name, segment(name).arguments),
                _ => return Err(Diagnostic::new(callee.span, "this is not an ideal function")),
            },
            ExprKind::Associated(ty, segments) => match segments.as_slice() {
                [name] => (Some(self.resolve(ty, scope)?), &name.name, segment(name).arguments),
                _ => return Err(Diagnostic::new(callee.span, "this is not an ideal function")),
            },
            ExprKind::Type(TypeExpr { kind: TypeKind::Path(path), span }) => match path.segments.as_slice() {
                [ty, name] => (Some(self.named(&segment(ty), *span, scope)?), &name.name, segment(name).arguments),
                _ => return Err(Diagnostic::new(callee.span, "this is not an ideal function")),
            },
            _ => return Err(Diagnostic::new(callee.span, "this is not an ideal function")),
        };
        if let (None, "size_of", [Expr { kind: ExprKind::Path(path), span }]) = (&owner, name.name.as_str(), args) {
            let measured = path.segments.first().map(|first| self.named(&segment(first), *span, scope)).transpose()?;
            return match measured {
                Some(Ty::Made(_) | Ty::Param(_)) => Ok(Ty::Integer),
                _ => Err(Diagnostic::new(*span, "`size_of` takes a type made with `make_type`")),
            };
        }
        let explicit = explicit.into_iter().map(|ty| self.resolve(ty, scope)).collect::<Result<Vec<_>>>()?;
        match owner {
            None => self.call_named(name, explicit, args, scope, span),
            Some(owner) => self.call_member(&owner, name, explicit, args, scope, span),
        }
    }

    fn pass(&self, parameters: &[Ty], args: &'w [Expr], generics: &[(String, Vec<String>)], bound: &mut Vec<(String, Ty)>, scope: &mut Scope<'w>) -> Result<()> {
        parameters.iter().zip(args).try_for_each(|(parameter, argument)| {
            if parameter.substitute(bound).open(generics) {
                let found = self.infer(argument, scope)?;
                bind(parameter, &found, generics, bound);
            }
            self.expect(argument, scope, &parameter.substitute(bound))
        })
    }

    fn apply(&self, signature: Signature, explicit: Vec<Ty>, args: &'w [Expr], name: &Ident, scope: &mut Scope<'w>, span: Span) -> Result<Ty> {
        if signature.params.len() != args.len() {
            return Err(Diagnostic::new(span, format!("`{}` takes {} arguments, {} supplied", name.name, signature.params.len(), args.len())));
        }
        if explicit.len() > signature.generics.len() {
            return Err(Diagnostic::new(span, format!("`{}` takes {} type arguments, {} supplied", name.name, signature.generics.len(), explicit.len())));
        }
        let mut bound: Vec<(String, Ty)> = signature.generics.iter().map(|(generic, _)| generic.clone()).zip(explicit).collect();
        self.pass(&signature.params, args, &signature.generics, &mut bound, scope)?;
        signature.generics.iter().try_for_each(|(generic, bounds)| {
            let Some((_, ty)) = bound.iter().find(|(known, _)| known == generic) else { return Ok(()) };
            match bounds.iter().find(|required| !self.satisfies(ty, required, scope)) {
                Some(required) => Err(Diagnostic::new(span, format!("`{}` needs a type that is `{required}`, found `{}`", name.name, ty.show()))),
                None => Ok(()),
            }
        })?;
        let unbound: Vec<(String, Ty)> = signature.generics.iter().filter(|(generic, _)| bound.iter().all(|(known, _)| known != generic)).map(|(generic, _)| (generic.clone(), Ty::Unknown)).collect();
        Ok(signature.ret.substitute(&bound).substitute(&unbound))
    }

    fn satisfies(&self, ty: &Ty, required: &str, scope: &Scope<'w>) -> bool {
        match ty {
            Ty::Unknown => true,
            Ty::Param(name) => scope.generics.iter().any(|(generic, bounds)| generic == name && bounds.iter().any(|bound| bound == required)),
            Ty::Made(name) => self.world.impls_for(name).any(|decl| implemented(decl).is_some_and(|implemented| implemented.name == required)),
            _ => false,
        }
    }

    fn construct(&self, pattern: &str, variant: &Variant, args: &'w [Expr], scope: &mut Scope<'w>, span: Span) -> Result<Ty> {
        let decl = &self.world.types[pattern];
        let generics = generics_of(&decl.generics);
        let (Some(payload), [_]) = (&variant.payload, args) else {
            return Err(Diagnostic::new(span, format!("`{}` holds exactly one value", variant.name.name)));
        };
        let payload = self.resolve(payload, &Scope { generics: generics.clone(), ..Scope::default() })?;
        let mut bound = Vec::new();
        self.pass(&[payload], args, &generics, &mut bound, scope)?;
        let arguments = generics.iter().map(|(generic, _)| bound.iter().find(|(known, _)| known == generic).map_or(Ty::Unknown, |(_, ty)| ty.clone())).collect();
        Ok(Ty::Named(pattern.to_owned(), arguments))
    }

    fn call_named(&self, name: &'w Ident, explicit: Vec<Ty>, args: &'w [Expr], scope: &mut Scope<'w>, span: Span) -> Result<Ty> {
        let sibling = scope.owner.and_then(|owner| functions(owner).find(|function| function.name.name == name.name));
        if let Some(function) = sibling {
            return self.apply(self.signature(function, scope)?, explicit, args, name, scope, span);
        }
        if let Some(function) = self.world.functions.get(&name.name) {
            return self.apply(self.signature(function, &Scope::default())?, explicit, args, name, scope, span);
        }
        match self.world.variants.get(&name.name) {
            Some((pattern, variant)) if variant.payload.is_some() => self.construct(pattern, variant, args, scope, span),
            _ => Err(Diagnostic::new(name.span, format!("unknown ideal function `{}`", name.name))),
        }
    }

    fn call_member(&self, owner: &Ty, name: &'w Ident, explicit: Vec<Ty>, args: &'w [Expr], scope: &mut Scope<'w>, span: Span) -> Result<Ty> {
        let one = |scope: &mut Scope<'w>| match args {
            [argument] => Ok((self.infer(argument, scope)?, argument.span)),
            _ => Err(Diagnostic::new(span, format!("`{}` takes one value", name.name))),
        };
        let unknown = || Diagnostic::new(name.span, format!("`{}` has no ideal function `{}`", owner.show(), name.name));
        match (owner, name.name.as_str()) {
            (Ty::Integer | Ty::Rational | Ty::Byte | Ty::Char | Ty::Boolean | Ty::List(_), "from") => {
                let (argument, at) = one(scope)?;
                let made = matches!(argument, Ty::Made(_) | Ty::Param(_));
                let fits = match owner {
                    Ty::Integer => argument.numeric() || matches!(argument, Ty::Char | Ty::Byte) || made,
                    Ty::Rational => argument.numeric() || made,
                    Ty::Byte | Ty::Char => argument.whole(),
                    Ty::Boolean => assignable(&argument, &Ty::Boolean) || made,
                    _ => made && *owner == Ty::bytes() || assignable(&argument, owner),
                };
                if fits { Ok(owner.clone()) } else { Err(Diagnostic::new(at, format!("`{}` cannot be made from `{}`", owner.show(), argument.show()))) }
            }
            (Ty::Made(_) | Ty::Param(_), "from_bytes") => match args {
                [argument] => self.expect(argument, scope, &Ty::bytes()).map(|()| owner.clone()),
                _ => Err(Diagnostic::new(span, "`from_bytes` takes one value")),
            },
            (Ty::Made(made), _) => {
                let own = scope.owner.filter(|_| scope.this.as_ref() == Some(owner)).and_then(|decl| functions(decl).find(|function| function.name.name == name.name).map(|function| (decl, function)));
                let (decl, function) = own.or_else(|| self.world.associated(made, &name.name)).ok_or_else(unknown)?;
                let arguments_of = implemented(decl).map_or(Vec::new(), |implemented| implemented.arguments);
                let bindings = match self.world.contract(decl) {
                    Some(contract) => contract.generics.params.iter().zip(arguments_of).map(|(parameter, argument)| Ok((parameter.name.name.clone(), self.resolve(argument, &Scope::default())?))).collect::<Result<Vec<_>>>()?,
                    None => Vec::new(),
                };
                let outer = Scope { bindings, this: Some(owner.clone()), owner: Some(decl), ..Scope::default() };
                self.apply(self.signature(function, &outer)?, explicit, args, name, scope, span)
            }
            (Ty::Param(parameter), _) => {
                let bounds = scope.generics.iter().find(|(generic, _)| generic == parameter).map_or(&[][..], |(_, bounds)| bounds);
                let promised = bounds.iter().filter_map(|bound| self.world.traits.get(bound)).find_map(|contract| functions_of(&contract.members).find(|function| function.name.name == name.name).map(|function| (contract, function)));
                let (contract, function) = promised.ok_or_else(|| Diagnostic::new(name.span, format!("`{parameter}` is not known to have `{}`; give it a bound, as in `<{parameter}: BinaryFloat>`", name.name)))?;
                let bindings = contract.generics.params.iter().map(|generic| (generic.name.name.clone(), Ty::Unknown)).collect();
                let outer = Scope { bindings, this: Some(owner.clone()), ..Scope::default() };
                self.apply(self.signature(function, &outer)?, explicit, args, name, scope, span)
            }
            (Ty::Named(pattern, _), _) => match self.world.variants.get(&name.name) {
                Some((found, variant)) if found == pattern => self.construct(pattern, variant, args, scope, span),
                _ => Err(unknown()),
            },
            _ => Err(unknown()),
        }
    }
}

fn segment(segment: &PathSegment) -> TypeRef<'_> {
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

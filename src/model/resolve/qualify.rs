use std::collections::{BTreeMap, BTreeSet};

use crate::ideal::world::is_ideal_type;
use crate::program::loader::Module;
use crate::syntax::ast::*;

const BUILTINS: [&str; 6] = ["drop", "panic", "forget", "swap_types", "share_count", "size_of"];

struct Qualifier<'a> {
    prefix: String,
    owned: &'a BTreeSet<String>,
    imports: BTreeMap<String, String>,
    machine: Option<&'a BTreeSet<String>>,
    runtime: BTreeSet<String>,
    modules: &'a BTreeMap<String, BTreeSet<String>>,
    types: &'a BTreeSet<String>,
    locals: Vec<String>,
    ideal: bool,
}

fn joined(path: &[String]) -> String {
    path.join("::")
}

fn named(prefix: &str, name: &str) -> String {
    match prefix {
        "core" => name.to_owned(),
        _ => format!("{prefix}::{name}"),
    }
}

fn ideal_name<'a>(item: &'a Item, types: &BTreeSet<String>) -> Option<&'a Ident> {
    match &item.kind {
        ItemKind::Fn(decl) if decl.kind == FnKind::Ideal => Some(&decl.name),
        ItemKind::Const(decl) if is_ideal_type(&decl.ty, types) => Some(&decl.name),
        _ => None,
    }
}

fn runtime_name<'a>(item: &'a Item, types: &BTreeSet<String>) -> Option<&'a Ident> {
    match &item.kind {
        _ if ideal_name(item, types).is_some() => None,
        ItemKind::Use(path) => path.segments.last().map(|segment| &segment.name),
        ItemKind::Type(TypeDecl { name, .. }) | ItemKind::Tag(name) | ItemKind::Trait(TraitDecl { name, .. }) | ItemKind::Fn(FnDecl { name, .. }) | ItemKind::Const(ConstDecl { name, .. }) | ItemKind::Prop(PropDecl { name, .. }) => Some(name),
        ItemKind::Impl(_) => None,
    }
}

pub fn qualify(modules: &mut [Module], types: &BTreeSet<String>) {
    let owned: BTreeMap<String, BTreeSet<String>> = modules.iter().map(|module| (joined(&module.path), module.items.iter().filter_map(|item| ideal_name(item, types)).map(|name| name.name.clone()).collect())).collect();
    let ambient: BTreeSet<String> = modules
        .iter()
        .filter(|module| matches!(module.path.as_slice(), [root] if root == "core" || root == "machine"))
        .flat_map(|module| module.items.iter().filter_map(|item| runtime_name(item, types)))
        .map(|name| name.name.clone())
        .chain(BUILTINS.iter().map(|name| (*name).to_owned()))
        .collect();
    let empty = BTreeSet::new();
    for module in modules.iter_mut().filter(|module| module.path != ["core"]) {
        let prefix = joined(&module.path);
        let imported = |item: &Item| match &item.kind {
            ItemKind::Use(path) => path.segments.split_last().and_then(|(name, from)| {
                let from = from.iter().map(|segment| segment.name.name.as_str()).collect::<Vec<_>>().join("::");
                owned.get(&from).filter(|names| names.contains(&name.name.name)).map(|_| (name.name.name.clone(), named(&from, &name.name.name)))
            }),
            _ => None,
        };
        let imports: BTreeMap<String, String> = module.items.iter().filter_map(imported).collect();
        module.items.retain(|item| imported(item).is_none());
        let runtime = module.items.iter().filter_map(|item| runtime_name(item, types)).map(|name| name.name.clone()).chain(ambient.iter().cloned()).collect();
        let mut qualifier = Qualifier { prefix: prefix.clone(), owned: owned.get(&prefix).unwrap_or(&empty), imports, machine: owned.get("machine").filter(|_| prefix != "machine"), runtime, modules: &owned, types, locals: Vec::new(), ideal: false };
        module.items.iter_mut().for_each(|item| qualifier.item(item));
    }
}

impl Qualifier<'_> {
    fn canonical(&self, name: &str) -> Option<String> {
        let shadowed = self.locals.iter().any(|local| local == name) || (!self.ideal && self.runtime.contains(name));
        let found = || match (self.owned.contains(name), self.imports.get(name)) {
            (true, _) => Some(named(&self.prefix, name)),
            (false, Some(imported)) => Some(imported.clone()),
            (false, None) => self.machine.filter(|names| names.contains(name)).map(|_| named("machine", name)),
        };
        (!shadowed).then(found).flatten()
    }

    fn scoped(&mut self, names: impl IntoIterator<Item = String>, within: impl FnOnce(&mut Self)) {
        let depth = self.locals.len();
        self.locals.extend(names);
        within(self);
        self.locals.truncate(depth);
    }

    fn as_ideal(&mut self, ideal: bool, within: impl FnOnce(&mut Self)) {
        let outer = std::mem::replace(&mut self.ideal, ideal);
        within(self);
        self.ideal = outer;
    }

    fn item(&mut self, item: &mut Item) {
        match &mut item.kind {
            ItemKind::Use(_) | ItemKind::Tag(_) => {}
            ItemKind::Type(decl) => self.type_decl(decl),
            ItemKind::Trait(decl) => {
                let ideal = decl.ideal;
                self.generics(&mut decl.generics);
                self.as_ideal(ideal, |qualifier| {
                    decl.constraints.iter_mut().for_each(|fact| qualifier.expr(&mut fact.proposition));
                    decl.members.iter_mut().for_each(|member| qualifier.member(member));
                });
            }
            ItemKind::Impl(decl) => {
                let ideal = decl.ideal;
                self.generics(&mut decl.generics);
                decl.trait_path.iter_mut().for_each(|path| self.arguments(path));
                decl.target.iter_mut().for_each(|target| self.ty(target));
                self.as_ideal(ideal, |qualifier| decl.members.iter_mut().for_each(|member| qualifier.member(member)));
            }
            ItemKind::Fn(decl) => {
                if decl.kind == FnKind::Ideal {
                    decl.name.name = named(&self.prefix, &decl.name.name);
                }
                self.function(decl);
            }
            ItemKind::Const(decl) => {
                let ideal = is_ideal_type(&decl.ty, self.types);
                if ideal {
                    decl.name.name = named(&self.prefix, &decl.name.name);
                }
                self.as_ideal(ideal, |qualifier| qualifier.constant(decl));
            }
            ItemKind::Prop(decl) => {
                let params = decl.params.iter().map(|param| param.name.clone()).collect::<Vec<_>>();
                self.scoped(params, |qualifier| qualifier.expr(&mut decl.body));
            }
        }
    }

    fn member(&mut self, member: &mut Member) {
        match &mut member.kind {
            MemberKind::Fn(decl) => self.function(decl),
            MemberKind::Const(decl) => self.constant(decl),
            MemberKind::Type(decl) => self.type_decl(decl),
            MemberKind::Fact(fact) => self.scoped(["self".to_owned()], |qualifier| qualifier.expr(&mut fact.proposition)),
        }
    }

    fn constant(&mut self, decl: &mut ConstDecl) {
        self.ty(&mut decl.ty);
        self.expr(&mut decl.value);
    }

    fn type_decl(&mut self, decl: &mut TypeDecl) {
        self.generics(&mut decl.generics);
        self.ty(&mut decl.body);
        self.scoped(["self".to_owned()], |qualifier| decl.constraints.iter_mut().for_each(|fact| qualifier.expr(&mut fact.proposition)));
    }

    fn generics(&mut self, generics: &mut Generics) {
        for param in &mut generics.params {
            if let GenericKind::IdealValue(ty) = &mut param.kind {
                self.ty(ty);
            }
            param.default.iter_mut().for_each(|ty| self.ty(ty));
        }
    }

    fn function(&mut self, decl: &mut FnDecl) {
        let ideal = self.ideal || decl.kind == FnKind::Ideal;
        let locals = decl.generics.params.iter().map(|param| &param.name).chain(decl.params.iter().map(|param| &param.name)).map(|name| name.name.clone()).chain(["self".to_owned(), "result".to_owned()]).collect::<Vec<_>>();
        self.generics(&mut decl.generics);
        self.as_ideal(ideal, |qualifier| {
            qualifier.scoped(locals, |qualifier| {
                decl.params.iter_mut().for_each(|param| qualifier.ty(&mut param.ty));
                decl.ret.iter_mut().for_each(|ret| qualifier.ty(ret));
                decl.requires.iter_mut().chain(&mut decl.ensures).chain(decl.modifies.iter_mut().flat_map(|modified| std::iter::once(&mut modified.place).chain(&mut modified.when))).for_each(|clause| qualifier.expr(clause));
                match &mut decl.body {
                    FnBody::Block(block) | FnBody::Lemma(block) => qualifier.block(block),
                    FnBody::Extern(proof) => proof.steps.iter_mut().for_each(|step| qualifier.expr(step)),
                    FnBody::Op(registration) => qualifier.as_ideal(true, |qualifier| {
                        qualifier.path(&mut registration.emitter);
                        registration.operands.iter_mut().chain(&mut registration.result).chain(&mut registration.clobbers).for_each(|placed| qualifier.expr(placed));
                    }),
                    FnBody::Abstract => {}
                }
            })
        });
    }

    fn arguments(&mut self, path: &mut Path) {
        for argument in path.segments.iter_mut().flat_map(|segment| &mut segment.generics) {
            self.argument(argument);
        }
    }

    fn argument(&mut self, argument: &mut GenericArg) {
        match &mut argument.value {
            GenericValue::Type(ty) => self.ty(ty),
            GenericValue::Ideal(expr) | GenericValue::Expr(expr) => self.expr(expr),
        }
    }

    fn path(&mut self, path: &mut Path) {
        self.arguments(path);
        let renamed = match path.segments.as_slice() {
            [single] => self.canonical(&single.name.name),
            [from @ .., name] => {
                let from = from.iter().map(|segment| segment.name.name.as_str()).collect::<Vec<_>>().join("::");
                self.modules.get(&from).filter(|names| names.contains(&name.name.name)).map(|_| named(&from, &name.name.name))
            }
            [] => None,
        };
        if let Some(renamed) = renamed {
            path.segments.drain(..path.segments.len() - 1);
            path.segments[0].name.name = renamed;
        }
    }

    fn ty(&mut self, ty: &mut TypeExpr) {
        match &mut ty.kind {
            TypeKind::Path(path) => self.arguments(path),
            TypeKind::SelfType | TypeKind::Unit | TypeKind::Never => {}
            TypeKind::Struct { fields, inner_types } => {
                for field in fields {
                    self.ty(&mut field.ty);
                    self.scoped(["self".to_owned()], |qualifier| field.constraints.iter_mut().for_each(|fact| qualifier.expr(&mut fact.proposition)));
                }
                inner_types.iter_mut().for_each(|inner| self.type_decl(inner));
            }
            TypeKind::Pattern { variants } => variants.iter_mut().filter_map(|variant| variant.payload.as_mut()).for_each(|payload| self.ty(payload)),
            TypeKind::Union(members) => members.iter_mut().for_each(|member| self.ty(member)),
            TypeKind::Shape(inner) | TypeKind::Ref { inner, .. } | TypeKind::Pointer(inner) | TypeKind::Ideal(inner) => self.ty(inner),
            TypeKind::Array { element, length } => {
                self.ty(element);
                self.expr(length);
            }
            TypeKind::Fn { params, ret } => {
                params.iter_mut().for_each(|param| self.ty(param));
                ret.iter_mut().for_each(|ret| self.ty(ret));
            }
        }
    }

    fn block(&mut self, block: &mut Block) {
        let depth = self.locals.len();
        block.stmts.iter_mut().for_each(|stmt| self.stmt(stmt));
        block.tail.iter_mut().for_each(|tail| self.expr(tail));
        self.locals.truncate(depth);
    }

    fn stmt(&mut self, stmt: &mut Stmt) {
        match &mut stmt.kind {
            StmtKind::Let { pattern, ty, init, .. } => {
                ty.iter_mut().for_each(|ty| self.ty(ty));
                self.expr(init);
                match pattern {
                    Pattern::Binding(name) => self.locals.push(name.name.clone()),
                    Pattern::Destructure(names) => self.locals.extend(names.iter().map(|name| name.name.clone())),
                }
            }
            StmtKind::Fact(fact) => {
                self.expr(&mut fact.proposition);
                fact.proof.iter_mut().flat_map(|proof| &mut proof.steps).for_each(|step| self.expr(step));
            }
            StmtKind::Prop { name, proposition } => {
                self.expr(proposition);
                self.locals.push(name.name.clone());
            }
            StmtKind::While { condition, body } => {
                self.expr(condition);
                self.block(body);
            }
            StmtKind::Return(value) => value.iter_mut().for_each(|value| self.expr(value)),
            StmtKind::Break | StmtKind::Continue => {}
            StmtKind::Assign { target, value } => {
                self.expr(target);
                self.expr(value);
            }
            StmtKind::Expr { expr, .. } => self.expr(expr),
        }
    }

    fn expr(&mut self, expr: &mut Expr) {
        match &mut expr.kind {
            ExprKind::Integer(_) | ExprKind::Rational(_) | ExprKind::Bool(_) | ExprKind::Char(_) | ExprKind::Str(_) | ExprKind::Unit | ExprKind::SelfValue => {}
            ExprKind::Interpolated(parts) => parts.iter_mut().for_each(|part| match part {
                Part::Code(code) => self.expr(code),
                Part::Text(_) => {}
            }),
            ExprKind::List(items) => items.iter_mut().for_each(|item| self.expr(item)),
            ExprKind::Path(path) => self.path(path),
            ExprKind::Field(inner, _) | ExprKind::Unary(_, inner) | ExprKind::TypeOf(inner) | ExprKind::Old(inner) | ExprKind::Plane(inner) | ExprKind::Is(inner, _) => self.expr(inner),
            ExprKind::Index(first, second) | ExprKind::Binary(_, first, second) => {
                self.expr(first);
                self.expr(second);
            }
            ExprKind::Slice { base, low, high } => {
                self.expr(base);
                self.expr(low);
                high.iter_mut().for_each(|high| self.expr(high));
            }
            ExprKind::Call { callee, args } => {
                self.expr(callee);
                args.iter_mut().for_each(|argument| self.expr(argument));
            }
            ExprKind::MethodCall { receiver, generics, args, .. } => {
                self.expr(receiver);
                generics.iter_mut().for_each(|argument| self.argument(argument));
                args.iter_mut().for_each(|argument| self.expr(argument));
            }
            ExprKind::Cast(inner, ty) => {
                self.expr(inner);
                self.ty(ty);
            }
            ExprKind::Type(ty) => self.ty(ty),
            ExprKind::Associated(ty, segments) => {
                self.ty(ty);
                segments.iter_mut().flat_map(|segment| &mut segment.generics).for_each(|argument| self.argument(argument));
            }
            ExprKind::Forall { binder, ty, condition, body } => {
                self.ty(ty);
                self.scoped([binder.name.clone()], |qualifier| {
                    condition.iter_mut().for_each(|condition| qualifier.expr(condition));
                    qualifier.expr(body);
                });
            }
            ExprKind::StructLit { ty, fields } => {
                self.ty(ty);
                fields.iter_mut().for_each(|(_, value)| self.expr(value));
            }
            ExprKind::Block(block) => self.block(block),
            ExprKind::If { condition, then, otherwise } => {
                self.expr(condition);
                self.block(then);
                otherwise.iter_mut().for_each(|otherwise| self.expr(otherwise));
            }
            ExprKind::Update { facts, with, body } => {
                facts.iter_mut().chain(with).for_each(|fact| self.expr(fact));
                self.block(body);
            }
            ExprKind::Match { scrutinee, arms } => {
                self.expr(scrutinee);
                for arm in arms {
                    self.scoped(arm.binding.iter().map(|binding| binding.name.clone()), |qualifier| qualifier.expr(&mut arm.body));
                }
            }
        }
    }
}

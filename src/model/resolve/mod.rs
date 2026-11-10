mod lower;
mod made;
mod qualify;
pub mod scope;

use std::collections::{BTreeSet, HashMap};

use scope::{GenericInScope, Resolved, Scope};

use crate::diagnostics::{Diagnostic, Result};
use crate::ideal::world::{Made, World, ideal_type_names, is_ideal_type, made_arguments};
use crate::model::decls::*;
use crate::model::types::*;
use crate::program::loader::{Module, ModuleId};
use crate::source::Span;
use crate::syntax::ast;

struct PendingType {
    id: TypeId,
    module: ModuleId,
    decl: ast::TypeDecl,
}

struct PendingFn {
    id: FnId,
    module: ModuleId,
    owner: Option<Owner>,
    decl: ast::FnDecl,
    public: bool,
    span: Span,
}

struct PendingTrait {
    id: TraitId,
    module: ModuleId,
    decl: ast::TraitDecl,
}

struct PendingImpl {
    id: ImplId,
    module: ModuleId,
    decl: ast::ImplDecl,
}

struct PendingConst {
    id: ConstId,
    module: ModuleId,
    owner: Option<ImplId>,
    decl: ast::ConstDecl,
}

#[derive(Default)]
struct Pending {
    types: Vec<PendingType>,
    fns: Vec<PendingFn>,
    traits: Vec<PendingTrait>,
    impls: Vec<PendingImpl>,
    consts: Vec<PendingConst>,
    uses: Vec<(ModuleId, ast::Path)>,
}

fn shown(ty: &ast::TypeExpr) -> String {
    match &ty.kind {
        ast::TypeKind::Path(path) => path
            .segments
            .iter()
            .map(|segment| {
                let arguments: Vec<String> = segment.generics.iter().map(|argument| match &argument.value {
                    ast::GenericValue::Type(ty) => shown(ty),
                    _ => "..".to_owned(),
                }).collect();
                if arguments.is_empty() { segment.name.name.clone() } else { format!("{}<{}>", segment.name.name, arguments.join(", ")) }
            })
            .collect::<Vec<_>>()
            .join("::"),
        ast::TypeKind::SelfType => "Self".to_owned(),
        ast::TypeKind::Unit => "()".to_owned(),
        ast::TypeKind::Never => "never".to_owned(),
        ast::TypeKind::Ref { inner, .. } => format!("&{}", shown(inner)),
        _ => "..".to_owned(),
    }
}

fn signature(decl: &ast::FnDecl) -> String {
    let generics: Vec<String> = decl
        .generics
        .params
        .iter()
        .map(|param| match &param.kind {
            ast::GenericKind::Type { bounds } => format!("{}: {}", param.name.name, bounds.iter().filter_map(|bound| bound.segments.last()).map(|segment| segment.name.name.as_str()).collect::<Vec<_>>().join(" + ")),
            _ => param.name.name.clone(),
        })
        .collect();
    let params: Vec<String> = decl.params.iter().map(|param| format!("{}: {}", param.name.name, shown(&param.ty))).collect();
    format!("{}<{}>({}) -> {}", decl.name.name, generics.join(", "), params.join(", "), decl.ret.as_ref().map_or_else(|| "()".to_owned(), shown))
}

fn take_contracts(modules: &mut [Module]) -> Vec<ast::FnDecl> {
    let Some(core) = modules.iter_mut().find(|module| module.path == ["core"]) else { return Vec::new() };
    let promised = |item: &ast::Item| matches!(&item.kind, ast::ItemKind::Fn(decl) if decl.kind == ast::FnKind::Actual && matches!(decl.body, ast::FnBody::Abstract));
    let (contracts, kept): (Vec<ast::Item>, Vec<ast::Item>) = std::mem::take(&mut core.items).into_iter().partition(promised);
    core.items = kept;
    contracts
        .into_iter()
        .filter_map(|item| match item.kind {
            ast::ItemKind::Fn(decl) => Some(decl),
            _ => None,
        })
        .collect()
}

fn promise(contracts: &[ast::FnDecl], mut item: ast::Item) -> Result<ast::Item> {
    let ast::ItemKind::Fn(decl) = &mut item.kind else { return Ok(item) };
    let named: Vec<&ast::FnDecl> = contracts.iter().filter(|contract| contract.name.name == decl.name.name).collect();
    if !matches!(decl.body, ast::FnBody::Op(_)) || named.is_empty() {
        return Ok(item);
    }
    let Some(contract) = named.iter().find(|contract| signature(contract) == signature(decl)) else {
        let known: Vec<String> = named.iter().map(|contract| format!("`{}`", signature(contract))).collect();
        return Err(Diagnostic::new(decl.name.span, format!("core promises `{}` as {}; this registration matches none of them", decl.name.name, known.join(" or "))));
    };
    if decl.requires.is_empty() && decl.ensures.is_empty() {
        decl.requires = contract.requires.clone();
        decl.ensures = contract.ensures.clone();
    }
    Ok(item)
}

pub fn resolve(mut modules: Vec<Module>) -> Result<Program> {
    let contracts = take_contracts(&mut modules);
    let mut program = Program::default();
    let mut pending = Pending::default();
    let builtin = ModuleId(modules.len() as u32);
    program.namespaces = (0..=modules.len()).map(|_| Namespace::default()).collect();
    program.module_paths = modules.iter().map(|m| m.path.clone()).chain([vec!["builtin".to_owned()]]).collect();
    install_builtins(&mut program, builtin);
    let ideal = ideal_type_names(modules.iter().flat_map(|module| &module.items).filter_map(|item| match &item.kind {
        ast::ItemKind::Type(decl) => Some(decl),
        _ => None,
    }));
    qualify::qualify(&mut modules, &ideal);
    for (k, module) in modules.into_iter().enumerate() {
        let id = ModuleId(k as u32);
        register_module(&mut program, id, &module.path);
        let core = module.path == ["core"];
        for item in module.items {
            if let Some(item) = collect_ideal(&mut program.world, &ideal, core, item)? {
                collect_item(&mut program, &mut pending, id, promise(&contracts, item)?)?;
            }
        }
    }
    for root in ["core", "machine"] {
        if let Some(module) = program.roots.get(root).copied() {
            let items: Vec<(String, ItemRef)> = program.namespaces[module.0 as usize].items.iter().map(|(k, v)| (k.clone(), *v)).collect();
            program.prelude.extend(items);
        }
    }
    made::validate(&program.world)?;
    program.pointer = made::pointer_size(&program.world)?;
    if let Some(k) = program.module_paths.iter().position(|p| p == &["std".to_owned(), "str".to_owned()]) {
        if let Some(item) = program.namespaces[k].items.get("str").copied() {
            program.prelude.insert("str".to_owned(), item);
        }
    }
    for (module, path) in std::mem::take(&mut pending.uses) {
        let scope = Scope::new(&program, module);
        let resolved = match scope.resolve_path(&path)? {
            Resolved::Item(item) => item,
            _ => return Err(Diagnostic::new(path.span, "`use` must name an item")),
        };
        let name = path.segments.last().unwrap().name.name.clone();
        program.namespaces[module.0 as usize].imports.insert(name, resolved);
    }
    lower_type_generics(&mut program, &pending)?;
    lower_trait_headers(&mut program, &pending)?;
    lower_impl_headers(&mut program, &pending)?;
    lower_type_bodies(&mut program, &pending)?;
    lower_fns(&mut program, &pending)?;
    lower_consts(&mut program, &pending)?;
    made::registrations(&program)?;
    Ok(program)
}

fn register_module(program: &mut Program, id: ModuleId, path: &[String]) {
    match path {
        [] => {}
        [root] => {
            program.roots.insert(root.clone(), id);
        }
        [parent @ .., name] => {
            let parent_id = program.module_paths.iter().position(|p| p == parent).map(|k| ModuleId(k as u32));
            if let Some(parent_id) = parent_id {
                program.namespaces[parent_id.0 as usize].items.insert(name.clone(), ItemRef::Module(id));
            }
        }
    }
}

fn install_builtins(program: &mut Program, builtin: ModuleId) {
    for name in ["NonCopiable", "Copiable", "NoDrop", "Fungible", "Sendable"] {
        let id = TagId(program.tags.len() as u32);
        program.tags.push(TagDecl { name: name.to_owned(), module: builtin });
        program.prelude.insert(name.to_owned(), ItemRef::Tag(id));
    }
    let drop_method = FnId(program.fns.len() as u32);
    let drop_trait = TraitId(program.traits.len() as u32);
    program.fns.push(FnDecl {
        kind: ast::FnKind::Actual,
        op: None,
        name: "drop".to_owned(),
        module: builtin,
        owner: Some(Owner::Trait(drop_trait)),
        generics: Vec::new(),
        receiver: ast::Receiver::Value,
        params: Vec::new(),
        ret: Type::Unit,
        requires: Vec::new(),
        ensures: Vec::new(),
        modifies: Vec::new(),
        body: ast::FnBody::Abstract,
        public: true,
        span: Span::new(crate::source::FileId(0), 0, 0),
    });
    program.traits.push(TraitDecl {
        name: "Drop".to_owned(),
        module: builtin,
        generics: Vec::new(),
        methods: vec![drop_method],
        tags: Vec::new(),
        facts: Vec::new(),
        span: Span::new(crate::source::FileId(0), 0, 0),
    });
    program.prelude.insert("Drop".to_owned(), ItemRef::Trait(drop_trait));
    let builtins = [
        ("Null", Builtin::Null),
        ("Integer", Builtin::Integer),
        ("never", Builtin::Never),
        ("shape", Builtin::Shape),
        ("unique", Builtin::Unique),
        ("shared", Builtin::Shared),
        ("make_type", Builtin::MakeType),
        ("drop", Builtin::Drop),
        ("panic", Builtin::Panic),
        ("forget", Builtin::Forget),
        ("swap_types", Builtin::SwapTypes),
        ("share_count", Builtin::ShareCount),
        ("size_of", Builtin::SizeOf),
        ("builtin", Builtin::BuiltinModule),
    ];
    for (name, builtin) in builtins {
        program.prelude.insert(name.to_owned(), ItemRef::Builtin(builtin));
    }
}

fn collect_ideal(world: &mut World, ideal: &BTreeSet<String>, core: bool, item: ast::Item) -> Result<Option<ast::Item>> {
    let span = item.span;
    let visibility = item.visibility;
    let keep = |kind| Ok(Some(ast::Item { visibility, span, kind }));
    match item.kind {
        ast::ItemKind::Type(decl) if crate::ideal::world::BUILTIN.contains(&decl.name.name.as_str()) => {
            Err(Diagnostic::new(decl.name.span, format!("`{}` is a built-in ideal type", decl.name.name)))
        }
        ast::ItemKind::Type(decl) => match made_arguments(&decl.body) {
            Some(made) => {
                if world.made.insert(decl.name.name.clone(), Made { constraints: decl.constraints.clone(), ..made? }).is_some() {
                    return Err(Diagnostic::new(decl.name.span, format!("`{}` is made twice", decl.name.name)));
                }
                keep(ast::ItemKind::Type(decl))
            }
            None if core || ideal.contains(&decl.name.name) => world.add_type(decl).map(|()| None),
            None => keep(ast::ItemKind::Type(decl)),
        },
        ast::ItemKind::Fn(decl) if decl.kind == ast::FnKind::Ideal => world.add_function(decl).map(|()| None),
        ast::ItemKind::Trait(decl) if decl.ideal => world.add_trait(decl).map(|()| None),
        ast::ItemKind::Impl(decl) if decl.ideal => {
            world.impls.push(decl);
            Ok(None)
        }
        ast::ItemKind::Impl(decl) => {
            world.add_associated(&decl);
            keep(ast::ItemKind::Impl(decl))
        }
        ast::ItemKind::Const(decl) if is_ideal_type(&decl.ty, ideal) => world.add_constant(decl).map(|()| None),
        kind => keep(kind),
    }
}

fn collect_item(program: &mut Program, pending: &mut Pending, module: ModuleId, item: ast::Item) -> Result<()> {
    let public = item.visibility == ast::Visibility::Public;
    let span = item.span;
    match item.kind {
        ast::ItemKind::Use(path) => pending.uses.push((module, path)),
        ast::ItemKind::Type(decl) => {
            let id = TypeId(program.types.len() as u32);
            define(program, module, &decl.name, ItemRef::Type(id))?;
            program.types.push(TypeDecl {
                name: decl.name.name.clone(),
                module,
                generics: Vec::new(),
                body: TypeBody::Unresolved(decl.body.clone()),
                facts: Vec::new(),
                tags: Vec::new(),
                opaque: decl.opaque,
                public,
                span,
            });
            pending.types.push(PendingType { id, module, decl });
        }
        ast::ItemKind::Tag(name) => {
            let id = TagId(program.tags.len() as u32);
            define(program, module, &name, ItemRef::Tag(id))?;
            program.tags.push(TagDecl { name: name.name, module });
        }
        ast::ItemKind::Trait(decl) => {
            let id = TraitId(program.traits.len() as u32);
            define(program, module, &decl.name, ItemRef::Trait(id))?;
            program.traits.push(TraitDecl { name: decl.name.name.clone(), module, generics: Vec::new(), methods: Vec::new(), tags: Vec::new(), facts: Vec::new(), span });
            pending.traits.push(PendingTrait { id, module, decl });
        }
        ast::ItemKind::Impl(decl) => {
            let id = ImplId(program.impls.len() as u32);
            program.impls.push(ImplDecl { module, generics: Vec::new(), trait_ref: None, target: Type::Unit, methods: Vec::new(), consts: Vec::new(), facts: Vec::new(), span });
            pending.impls.push(PendingImpl { id, module, decl });
        }
        ast::ItemKind::Fn(decl) => {
            let id = FnId(program.fns.len() as u32);
            let overloads = program.ops.entry(decl.name.name.clone()).or_default();
            let registered = matches!(decl.body, ast::FnBody::Op(_));
            let overloaded = registered && !overloads.is_empty();
            if registered {
                overloads.push(id);
            }
            if !overloaded {
                define(program, module, &decl.name, ItemRef::Fn(id))?;
            }
            program.fns.push(placeholder_fn(&decl.name.name, module, None, public, span));
            pending.fns.push(PendingFn { id, module, owner: None, decl, public, span });
        }
        ast::ItemKind::Const(decl) => {
            let id = ConstId(program.consts.len() as u32);
            define(program, module, &decl.name, ItemRef::Const(id))?;
            program.consts.push(ConstDecl { name: decl.name.name.clone(), module, owner: None, ty: Type::Unit, value: decl.value.clone(), span });
            pending.consts.push(PendingConst { id, module, owner: None, decl });
        }
        ast::ItemKind::Prop(decl) => {
            let id = PropId(program.props.len() as u32);
            define(program, module, &decl.name, ItemRef::Prop(id))?;
            program.props.push(PropDecl { name: decl.name.name.clone(), module, params: decl.params.iter().map(|p| p.name.clone()).collect(), body: decl.body, span });
        }
    }
    Ok(())
}

fn placeholder_fn(name: &str, module: ModuleId, owner: Option<Owner>, public: bool, span: Span) -> FnDecl {
    FnDecl {
        kind: ast::FnKind::Actual,
        op: None,
        name: name.to_owned(),
        module,
        owner,
        generics: Vec::new(),
        receiver: ast::Receiver::None,
        params: Vec::new(),
        ret: Type::Unit,
        requires: Vec::new(),
        ensures: Vec::new(),
        modifies: Vec::new(),
        body: ast::FnBody::Abstract,
        public,
        span,
    }
}

fn define(program: &mut Program, module: ModuleId, name: &ast::Ident, item: ItemRef) -> Result<()> {
    let namespace = &mut program.namespaces[module.0 as usize];
    if namespace.items.insert(name.name.clone(), item).is_some() {
        return Err(Diagnostic::new(name.span, format!("`{}` is defined twice in this module", name.name)));
    }
    Ok(())
}

fn in_scope(generics: &[GenericParam]) -> Vec<GenericInScope> {
    generics.iter().map(|g| GenericInScope { name: g.name.clone(), id: g.id, kind: g.kind.clone() }).collect()
}

fn lower_generics(program: &mut Program, module: ModuleId, outer: &[GenericParam], self_type: Option<Type>, generics: &ast::Generics) -> Result<Vec<GenericParam>> {
    let ids: Vec<ParamId> = generics.params.iter().map(|_| program.fresh_param()).collect();
    let mut lowered: Vec<GenericParam> = Vec::new();
    for (param, id) in generics.params.iter().zip(ids) {
        let placeholder = |kind| GenericInScope { name: param.name.name.clone(), id, kind };
        let scope = Scope::new(program, module)
            .with_generics(in_scope(outer))
            .with_generics(in_scope(&lowered))
            .with_generics([placeholder(GenericKind::Type { bounds: Vec::new() })])
            .with_self(self_type.clone());
        let kind = match &param.kind {
            ast::GenericKind::Type { bounds } => GenericKind::Type { bounds: bounds.iter().map(|b| lower_bound(&scope, b)).collect::<Result<_>>()? },
            ast::GenericKind::IdealValue(ty) => GenericKind::IdealValue(scope.lower_type(ty)?),
            ast::GenericKind::IdealType => GenericKind::IdealType,
        };
        let default = param.default.as_ref().map(|d| scope.lower_type(d)).transpose()?;
        lowered.push(GenericParam { id, name: param.name.name.clone(), kind, default });
    }
    Ok(lowered)
}

fn lower_bound(scope: &Scope, path: &ast::Path) -> Result<Bound> {
    let segment = path.segments.last().unwrap();
    match scope.resolve_path(path)? {
        Resolved::Item(ItemRef::Trait(id)) => {
            let generics = scope.program.trait_decl(id).generics.clone();
            Ok(Bound::Trait(id, scope.lower_generic_args(&generics, &segment.generics, path.span, &scope.program.trait_decl(id).name)?))
        }
        Resolved::Item(ItemRef::Tag(id)) => Ok(Bound::Tag(id)),
        _ => Err(Diagnostic::new(path.span, "a bound must be a trait or a tag")),
    }
}

fn split_constraints(scope: &Scope, constraints: &[ast::FactDecl]) -> Result<(Vec<TagId>, Vec<Fact>)> {
    let mut tags = Vec::new();
    let mut facts = Vec::new();
    for constraint in constraints {
        match &constraint.proposition.kind {
            ast::ExprKind::Is(subject, tag) if is_self_path(subject) => match scope.resolve_path(tag)? {
                Resolved::Item(ItemRef::Tag(id)) => tags.push(id),
                _ => return Err(Diagnostic::new(tag.span, "expected a tag")),
            },
            _ => facts.push(Fact { name: constraint.name.as_ref().map(|n| n.name.clone()), proposition: constraint.proposition.clone(), span: constraint.span }),
        }
    }
    Ok((tags, facts))
}

fn is_self_path(expr: &ast::Expr) -> bool {
    matches!(&expr.kind, ast::ExprKind::Path(path) if path.segments.len() == 1 && path.segments[0].name.name == "Self")
}

fn lower_type_generics(program: &mut Program, pending: &Pending) -> Result<()> {
    let made = made::machine_types(&program.world)?;
    for item in &pending.types {
        if let Some(machine) = made.get(&item.decl.name.name).filter(|_| made_arguments(&item.decl.body).is_some()).cloned() {
            if !item.decl.generics.params.is_empty() {
                return Err(Diagnostic::new(item.decl.name.span, "machine types cannot be generic"));
            }
            program.types[item.id.0 as usize].body = TypeBody::Machine(machine);
            continue;
        }
        let generics = lower_generics(program, item.module, &[], None, &item.decl.generics)?;
        program.types[item.id.0 as usize].generics = generics;
    }
    Ok(())
}

fn self_type_of(program: &Program, id: TypeId) -> Type {
    let decl = program.type_decl(id);
    match decl.body {
        TypeBody::Machine(_) => Type::Machine(id),
        _ => Type::Named(id, decl.generics.iter().map(|g| GenericArg::Type(Type::Param(g.id))).collect()),
    }
}

fn lower_type_bodies(program: &mut Program, pending: &Pending) -> Result<()> {
    for item in &pending.types {
        if matches!(program.type_decl(item.id).body, TypeBody::Machine(_)) {
            let (tags, _) = split_constraints(&Scope::new(program, item.module), &item.decl.constraints)?;
            program.types[item.id.0 as usize].tags = tags;
            continue;
        }
        let self_type = self_type_of(program, item.id);
        let generics = program.type_decl(item.id).generics.clone();
        let (body, tags, facts) = {
            let mut scope = Scope::new(program, item.module).with_generics(in_scope(&generics)).with_self(Some(self_type));
            let body = lower_type_body(&mut scope, &item.decl.body)?;
            let (tags, facts) = split_constraints(&scope, &item.decl.constraints)?;
            (body, tags, facts)
        };
        let decl = &mut program.types[item.id.0 as usize];
        decl.body = body;
        decl.tags = tags;
        decl.facts = facts;
    }
    Ok(())
}

fn lower_type_body(scope: &mut Scope, body: &ast::TypeExpr) -> Result<TypeBody> {
    match &body.kind {
        ast::TypeKind::Struct { fields, inner_types } => {
            for inner in inner_types {
                if !inner.generics.params.is_empty() || !inner.constraints.is_empty() {
                    return Err(Diagnostic::new(inner.name.span, "inner types are plain aliases: no generics or constraints"));
                }
                let ty = scope.lower_type(&inner.body)?;
                scope.inner_types.push((inner.name.name.clone(), ty));
            }
            let fields = fields
                .iter()
                .map(|field| {
                    let ty = scope.lower_type(&field.ty)?;
                    let (tags, facts) = split_constraints(scope, &field.constraints)?;
                    if !tags.is_empty() {
                        return Err(Diagnostic::new(field.name.span, "tags belong on type declarations, not fields"));
                    }
                    Ok(Field { name: field.name.name.clone(), ty, facts })
                })
                .collect::<Result<_>>()?;
            Ok(TypeBody::Struct(Struct { fields, inner_types: scope.inner_types.clone() }))
        }
        ast::TypeKind::Pattern { variants } => Ok(TypeBody::Pattern(
            variants
                .iter()
                .map(|v| Ok(Variant { name: v.name.name.clone(), payload: v.payload.as_ref().map(|p| scope.lower_type(p)).transpose()? }))
                .collect::<Result<_>>()?,
        )),
        _ => Ok(TypeBody::Alias(scope.lower_type(body)?)),
    }
}

fn lower_trait_headers(program: &mut Program, pending: &Pending) -> Result<()> {
    for item in &pending.traits {
        let generics = lower_generics(program, item.module, &[], Some(Type::SelfType), &item.decl.generics)?;
        let (tags, facts) = split_constraints(&Scope::new(program, item.module).with_generics(in_scope(&generics)).with_self(Some(Type::SelfType)), &item.decl.constraints)?;
        let decl = &mut program.traits[item.id.0 as usize];
        decl.generics = generics;
        decl.tags = tags;
        decl.facts = facts;
    }
    Ok(())
}

fn lower_impl_headers(program: &mut Program, pending: &Pending) -> Result<()> {
    for item in &pending.impls {
        let generics = lower_generics(program, item.module, &[], None, &item.decl.generics)?;
        let (target, trait_ref, facts) = {
            let scope = Scope::new(program, item.module).with_generics(in_scope(&generics));
            let Some(target) = &item.decl.target else {
                return Err(Diagnostic::new(item.decl.trait_path.as_ref().map_or(Span::new(crate::source::FileId(0), 0, 0), |path| path.span), "only an `ideal impl` can leave out `for`"));
            };
            let target = scope.lower_type(target)?;
            let trait_ref = item
                .decl
                .trait_path
                .as_ref()
                .map(|path| match lower_bound(&scope, path)? {
                    Bound::Trait(id, args) => Ok((id, args)),
                    Bound::Tag(_) => Err(Diagnostic::new(path.span, "expected a trait")),
                })
                .transpose()?;
            let facts = item
                .decl
                .members
                .iter()
                .filter_map(|m| match &m.kind {
                    ast::MemberKind::Fact(fact) => Some(Fact { name: fact.name.as_ref().map(|n| n.name.clone()), proposition: fact.proposition.clone(), span: fact.span }),
                    _ => None,
                })
                .collect();
            (target, trait_ref, facts)
        };
        let decl = &mut program.impls[item.id.0 as usize];
        decl.generics = generics;
        decl.target = target;
        decl.trait_ref = trait_ref;
        decl.facts = facts;
    }
    Ok(())
}

fn lower_fns(program: &mut Program, pending: &Pending) -> Result<()> {
    let mut owned: Vec<PendingFn> = Vec::new();
    let mut owned_consts: Vec<PendingConst> = Vec::new();
    for item in &pending.traits {
        for member in &item.decl.members {
            match &member.kind {
                ast::MemberKind::Fn(decl) => {
                    let id = FnId(program.fns.len() as u32);
                    program.fns.push(placeholder_fn(&decl.name.name, item.module, Some(Owner::Trait(item.id)), true, member.span));
                    program.traits[item.id.0 as usize].methods.push(id);
                    owned.push(PendingFn { id, module: item.module, owner: Some(Owner::Trait(item.id)), decl: clone_fn(decl), public: true, span: member.span });
                }
                _ => return Err(Diagnostic::new(member.span, "traits currently support only methods")),
            }
        }
    }
    for item in &pending.impls {
        for member in &item.decl.members {
            match &member.kind {
                ast::MemberKind::Fn(decl) => {
                    let id = FnId(program.fns.len() as u32);
                    let public = member.visibility == ast::Visibility::Public;
                    program.fns.push(placeholder_fn(&decl.name.name, item.module, Some(Owner::Impl(item.id)), public, member.span));
                    program.impls[item.id.0 as usize].methods.push(id);
                    owned.push(PendingFn { id, module: item.module, owner: Some(Owner::Impl(item.id)), decl: clone_fn(decl), public, span: member.span });
                }
                ast::MemberKind::Const(decl) => {
                    let id = ConstId(program.consts.len() as u32);
                    program.consts.push(ConstDecl { name: decl.name.name.clone(), module: item.module, owner: Some(item.id), ty: Type::Unit, value: decl.value.clone(), span: member.span });
                    program.impls[item.id.0 as usize].consts.push(id);
                    owned_consts.push(PendingConst { id, module: item.module, owner: Some(item.id), decl: ast::ConstDecl { name: decl.name.clone(), ty: decl.ty.clone(), value: decl.value.clone() } });
                }
                ast::MemberKind::Fact(_) => {}
                ast::MemberKind::Type(decl) => return Err(Diagnostic::new(decl.name.span, "associated types in impls are not supported yet")),
            }
        }
    }
    for item in pending.fns.iter().chain(owned.iter()) {
        lower_fn(program, item)?;
    }
    for item in &owned_consts {
        lower_const(program, item)?;
    }
    Ok(())
}

fn clone_fn(decl: &ast::FnDecl) -> ast::FnDecl {
    decl.clone()
}

fn owner_context(program: &Program, owner: Option<Owner>) -> (Vec<GenericParam>, Option<Type>) {
    match owner {
        Some(Owner::Impl(id)) => {
            let imp = program.impl_decl(id);
            (imp.generics.clone(), Some(imp.target.clone()))
        }
        Some(Owner::Trait(id)) => (program.trait_decl(id).generics.clone(), Some(Type::SelfType)),
        None => (Vec::new(), None),
    }
}

fn lower_fn(program: &mut Program, item: &PendingFn) -> Result<()> {
    let (outer, self_type) = owner_context(program, item.owner);
    if item.owner.is_none() && item.decl.receiver != ast::Receiver::None {
        return Err(Diagnostic::new(item.decl.name.span, "methods must be declared inside `impl` or `trait` blocks"));
    }
    let generics = lower_generics(program, item.module, &outer, self_type.clone(), &item.decl.generics)?;
    let (params, ret) = {
        let scope = Scope::new(program, item.module).with_generics(in_scope(&outer)).with_generics(in_scope(&generics)).with_self(self_type);
        let params = item
            .decl
            .params
            .iter()
            .map(|p| Ok(Param { name: p.name.name.clone(), ty: scope.lower_type(&p.ty)?, span: p.name.span }))
            .collect::<Result<Vec<_>>>()?;
        let ret = item.decl.ret.as_ref().map_or(Ok(Type::Unit), |r| scope.lower_type(r))?;
        (params, ret)
    };
    let decl = &mut program.fns[item.id.0 as usize];
    decl.generics = generics;
    decl.kind = item.decl.kind;
    decl.receiver = item.decl.receiver;
    decl.params = params;
    decl.ret = ret;
    decl.requires = item.decl.requires.clone();
    decl.ensures = item.decl.ensures.clone();
    decl.modifies = item.decl.modifies.clone();
    decl.body = match &item.decl.body {
        ast::FnBody::Op(registration) => {
            decl.op = Some(registration.clone());
            ast::FnBody::Extern(ast::Proof { steps: Vec::new(), span: registration.span })
        }
        body => body.clone(),
    };
    decl.public = item.public;
    decl.span = item.span;
    Ok(())
}

fn lower_consts(program: &mut Program, pending: &Pending) -> Result<()> {
    for item in &pending.consts {
        lower_const(program, item)?;
    }
    Ok(())
}

fn lower_const(program: &mut Program, item: &PendingConst) -> Result<()> {
    let (outer, self_type) = owner_context(program, item.owner.map(Owner::Impl));
    let ty = Scope::new(program, item.module).with_generics(in_scope(&outer)).with_self(self_type).lower_type(&item.decl.ty)?;
    program.consts[item.id.0 as usize].ty = ty;
    Ok(())
}

pub fn module_items(program: &Program, module: ModuleId) -> impl Iterator<Item = (&String, &ItemRef)> {
    program.namespaces[module.0 as usize].items.iter()
}

pub fn lookup_module(program: &Program, path: &[String]) -> Option<ModuleId> {
    program.module_paths.iter().position(|p| p == path).map(|k| ModuleId(k as u32))
}

pub type Imports = HashMap<String, ItemRef>;

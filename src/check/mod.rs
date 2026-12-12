mod calls;
pub mod cache;
mod cast;
mod conform;
mod eval;
mod exec;
mod facts;
pub mod floats;
mod frame;
mod panics;
mod planes;
mod prove;
mod reach;
mod state;
pub mod types;
mod writes;

use std::cell::RefCell;
use std::fmt::Debug;
use std::rc::Rc;

use crate::diagnostics::{Diagnostic, Result};
use crate::logic::term::{Prop, TermRef};
use crate::model::decls::*;
use crate::model::resolve::scope::{GenericInScope, Scope};
use crate::model::types::*;
use crate::program::loader::ModuleId;
use crate::source::Span;
use crate::syntax::ast;
use state::{PlaneId, State, Symbols};
use types::Types;

pub struct Checker<'a> {
    pub program: &'a Program,
    pub types: Types<'a>,
    pub symbols: Rc<RefCell<Symbols>>,
    pub may_panic: Vec<bool>,
    pub obligations: std::cell::Cell<usize>,
    pub cache: RefCell<cache::Cache>,
    pub provers: usize,
    pub idle: &'a std::sync::atomic::AtomicUsize,
    pub pending: RefCell<Vec<Obligation>>,
    pub writes: writes::Writes<'a>,
    pub failures: &'a std::sync::Mutex<Vec<((u8, u32), Diagnostic)>>,
}

pub struct Obligation {
    order: usize,
    hyps: Vec<Prop>,
    goal: Prop,
    span: Span,
    what: String,
    key: u64,
}

pub struct Report {
    pub diagnostics: Vec<Diagnostic>,
    pub obligations: usize,
}

#[derive(Clone, Copy)]
enum Unit {
    Type(TypeId),
    Fn(FnId),
    Impl(ImplId),
}

impl Unit {
    fn rank(self) -> (u8, u32) {
        match self {
            Unit::Type(id) => (0, id.0),
            Unit::Fn(id) => (1, id.0),
            Unit::Impl(id) => (2, id.0),
        }
    }
}

struct DebugUnit<'a> {
    unit: Unit,
    p: &'a Program,
}

impl<'a> Debug for DebugUnit<'a> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.unit {
            Unit::Type(t) => {
                let typ = self.p.type_decl(t);
                write!(f, "type {}", &typ.name)
            },
            Unit::Fn(fid) => {
                let func = self.p.fn_decl(fid);
                write!(f, "fn {}", &func.name)
            },
            Unit::Impl(i) => {
                let i = self.p.impl_decl(i);
                if let Some((trait_ref, _)) = i.trait_ref {
                    let tr = self.p.trait_decl(trait_ref);
                    write!(f, "impl {} for {:?}", &tr.name, self.p.type_name(&i.target))
                } else {
                    write!(f, "impl {:?}", self.p.type_name(&i.target))
                }
            },
        }
    }
}

const WORKER_STACK: usize = 256 << 20;

pub fn check_program(program: &Program) -> Report {
    let may_panic = panics::may_panic(program);
    let units: Vec<Unit> = (0..program.types.len())
        .map(|k| Unit::Type(TypeId(k as u32)))
        .chain((0..program.fns.len()).filter(|k| matches!(program.fns[*k].body, ast::FnBody::Block(_) | ast::FnBody::Lemma(_))).map(|k| Unit::Fn(FnId(k as u32))))
        .chain((0..program.impls.len()).map(|k| Unit::Impl(ImplId(k as u32))))
        .collect();
    let mut order: Vec<usize> = (0..units.len()).collect();
    order.sort_by_key(|k| match units[*k] {
        Unit::Fn(id) => std::cmp::Reverse(program.fn_decl(id).span.end - program.fn_decl(id).span.start),
        _ => std::cmp::Reverse(0),
    });
    let next = std::sync::atomic::AtomicUsize::new(0);
    let provers = worker_count();
    let workers = provers.min(units.len()).max(1);
    let failures = std::sync::Mutex::new(Vec::new());
    let obligations = std::sync::atomic::AtomicUsize::new(0);
    let idle = std::sync::atomic::AtomicUsize::new(0);
    let slots: Vec<writes::Slot> = program.fns.iter().map(|_| writes::Slot::default()).collect();
    let publishing = std::sync::Mutex::new(());
    let work = || {
        let checker = Checker { program, types: Types { program }, symbols: Rc::new(RefCell::new(Symbols::default())), may_panic: may_panic.clone(), obligations: std::cell::Cell::new(0), cache: RefCell::new(cache::Cache::open()), provers, idle: &idle, pending: RefCell::new(Vec::new()), writes: writes::Writes::new(&slots, &publishing), failures: &failures };
        loop {
            let Some(k) = order.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)).copied() else { break };
            let u: Unit = units[k];
            eprintln!("{:?} checking {:?}", std::time::Instant::now(), DebugUnit{unit: u, p: program});
            let res = checker.check_unit(u);
            eprintln!("{:?} finished checking {:?}", std::time::Instant::now(), DebugUnit{unit: u, p: program});
            if let Err(diagnostic) = res {
                failures.lock().expect("failures").push((u.rank(), diagnostic));
            }
        }
        obligations.fetch_add(checker.obligations.get(), std::sync::atomic::Ordering::Relaxed);
        idle.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    };
    eprintln!("{:?} start checking", std::time::Instant::now());
    std::thread::scope(|scope| {
        for _ in 0..workers {
            std::thread::Builder::new().stack_size(WORKER_STACK).spawn_scoped(scope, work).expect("worker thread");
        }
    });
    eprintln!("{:?} finished checking", std::time::Instant::now());
    let mut failures = failures.into_inner().expect("failures");
    failures.sort_by_key(|(rank, _)| *rank);
    let mut diagnostics: Vec<Diagnostic> = failures.into_iter().map(|(_, d)| d).collect();
    let mut seen = std::collections::HashSet::new();
    diagnostics.retain(|d| seen.insert((d.span, d.message.clone())));
    Report { diagnostics, obligations: obligations.into_inner() }
}

fn worker_count() -> usize {
    if std::env::var_os("EVG_OBLIGATIONS").is_some() {
        return 1;
    }
    match std::env::var("EVG_THREADS").ok().and_then(|n| n.parse().ok()) {
        Some(n) if n >= 1 => n,
        _ => std::thread::available_parallelism().map_or(1, |n| n.get()),
    }
}

impl Checker<'_> {
    pub fn defers(&self) -> bool {
        self.provers > 1 && !tracing() && std::env::var_os("EVG_OBLIGATIONS").is_none() && std::env::var_os("EVG_DUMP").is_none()
    }

    fn check_unit(&self, unit: Unit) -> Result<()> {
        match unit {
            Unit::Type(id) => self.settled(self.check_type_decl(id, self.program.type_decl(id))),
            Unit::Fn(id) => Ok(self.examine(id)).map(|_| ()),
            Unit::Impl(id) => self.settled(self.walk_impl(id)),
        }
    }

    fn settled(&self, walked: Result<()>) -> Result<()> {
        let order = 2 * self.obligations.get() + 1;
        let pending = std::mem::take(&mut *self.pending.borrow_mut());
        match (walked, self.settle(pending)) {
            (Err(walk), Some((first, _))) if order < first => Err(walk),
            (_, Some((_, failed))) => Err(failed),
            (walked, None) => walked,
        }
    }

    fn settle(&self, pending: Vec<Obligation>) -> Option<(usize, Diagnostic)> {
        if pending.is_empty() {
            return None;
        }
        let (next, limit) = (std::sync::atomic::AtomicUsize::new(0), std::sync::atomic::AtomicUsize::new(0));
        let verdicts = std::sync::Mutex::new(Vec::new());
        let prove = || loop {
            let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if k >= limit.load(std::sync::atomic::Ordering::Relaxed) {
                break;
            }
            let (result, _) = prove::entailed_counted(&pending[k].hyps, &pending[k].goal);
            verdicts.lock().expect("verdicts").push((k, result));
        };
        for start in (0..pending.len()).step_by(SETTLE_GRAIN) {
            next.store(start, std::sync::atomic::Ordering::Relaxed);
            limit.store((start + SETTLE_GRAIN).min(pending.len()), std::sync::atomic::Ordering::Relaxed);
            let threads = (1 + self.idle.load(std::sync::atomic::Ordering::Relaxed)).min(self.provers).min(SETTLE_GRAIN);
            if threads <= 1 {
                prove();
            } else {
                std::thread::scope(|scope| {
                    for _ in 0..threads {
                        std::thread::Builder::new().stack_size(WORKER_STACK).spawn_scoped(scope, &prove).expect("prover thread");
                    }
                });
            }
        }
        let mut cache = self.cache.borrow_mut();
        let symbols = self.symbols.borrow();
        let mut first: Option<(usize, Diagnostic)> = None;
        for (k, result) in verdicts.into_inner().expect("verdicts") {
            let obligation = &pending[k];
            match result {
                Ok(()) => cache.record(obligation.key),
                Err(outcome) if first.as_ref().is_none_or(|(order, _)| obligation.order < *order) => {
                    first = Some((obligation.order, prove::failure(self.program, &symbols, obligation.span, &obligation.what, &obligation.goal, outcome)));
                }
                Err(_) => {}
            }
        }
        first
    }

    fn walk_impl(&self, id: ImplId) -> Result<()> {
        let started = tracing().then(std::time::Instant::now);
        let checked = self.check_impl(id);
        let taken = started.map_or(std::time::Duration::ZERO, |s| s.elapsed());
        if taken.as_millis() >= 10 {
            eprintln!("  took {:?} for impl {}", taken, self.program.type_name(&self.program.impl_decl(id).target));
        }
        checked
    }

    fn walk_fn(&self, id: FnId) -> (Result<()>, Vec<reach::Reach>) {
        let decl = self.program.fn_decl(id);
        if tracing() {
            eprintln!("checking {}::{}", self.program.module_path(decl.module), decl.name);
        }
        let started = tracing().then(std::time::Instant::now);
        let mut ctx = self.ctx(id);
        let checked = ctx.check_body(id);
        if tracing() {
            if let Err(diagnostic) = &checked {
                eprintln!("  failed: {}", diagnostic.message);
            }
            eprintln!("  took {:?} for {}", started.map_or(std::time::Duration::ZERO, |s| s.elapsed()), decl.name);
        }
        (checked, ctx.written())
    }
}

const SETTLE_GRAIN: usize = 16;
const PRUNE_GRAIN: usize = 400;
const COLLECTION_GRAIN: usize = 2000;

pub fn tracing() -> bool {
    std::env::var_os("EVG_TRACE").is_some()
}

pub fn elapsed() -> f64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_secs_f64()
}

#[derive(Clone)]
pub enum Local {
    Plane(PlaneId),
    Ideal(TermRef, Type),
    Prop(Prop),
}

#[derive(Clone, PartialEq, Eq)]
pub enum FactKey {
    Type { plane: PlaneId, index: usize },
    Attached { plane: PlaneId, index: usize },
    Local(String),
}

#[derive(Clone)]
pub struct LoopContext {
    pub scope_depth: usize,
    pub broke: bool,
}

#[derive(Clone)]
pub struct Maintained {
    pub name: Option<String>,
    pub proposition: ast::Expr,
    pub reads: Vec<PlaneId>,
    pub depth: usize,
    pub scopes: Vec<Vec<(String, Local)>>,
}

pub struct Ctx<'a> {
    pub checker: &'a Checker<'a>,
    pub module: ModuleId,
    pub generics: Vec<GenericInScope>,
    pub bindings: Vec<(ParamId, GenericArg)>,
    pub self_type: Option<Type>,
    pub state: State,
    pub scopes: Vec<Vec<(String, Local)>>,
    pub self_plane: Option<PlaneId>,
    pub result: Option<PlaneId>,
    pub old: Option<State>,
    pub in_old: bool,
    pub swapped: bool,
    pub in_proposition: bool,
    pub executing: bool,
    pub ghost: bool,
    pub lifted: Vec<FactKey>,
    pub maintained: Vec<Maintained>,
    pub reads: Option<Vec<PlaneId>>,
    pub ret: Type,
    pub ensures: Vec<ast::Expr>,
    pub allowed_panic: Prop,
    pub loops: Vec<LoopContext>,
    pub function: FnId,
    pub panic_mode: bool,
    pub tracking_post: bool,
    pub post_roots: Vec<PlaneId>,
    pub touched_post: bool,
    pub expected: Option<Type>,
    pub entry: Option<State>,
    pub snapshots: Vec<State>,
    pub expanding: Vec<PropId>,
    pub nested: Vec<Vec<eval::Operand>>,
    pub recursed: bool,
    pub measure: Option<TermRef>,
    pub binders: usize,
    pub shallow: bool,
    pub collected: usize,
    pub pruned: usize,
    pub floors: Vec<usize>,
    pub frame: Option<Vec<frame::Guarded>>,
    pub frame_roots: Vec<PlaneId>,
    pub reach_roots: Vec<(PlaneId, reach::Root)>,
    pub reached: Vec<reach::Reach>,
    pub pre_state: bool,
    pub merge_floor: Option<u32>,
}

impl<'a> Checker<'a> {
    fn check_type_decl(&self, _id: TypeId, decl: &TypeDecl) -> Result<()> {
        if let Some(fungible) = self.types.tag_named("Fungible") {
            if decl.tags.contains(&fungible) && !self.single_valued(decl) {
                return Err(Diagnostic::new(decl.span, format!("`{}` is tagged Fungible but has more than one value", decl.name)));
            }
        }
        Ok(())
    }

    fn single_valued(&self, decl: &TypeDecl) -> bool {
        match &decl.body {
            TypeBody::Struct(body) => body.fields.iter().all(|f| match &f.ty {
                Type::Unit => true,
                Type::Named(id, _) => self.single_valued(self.program.type_decl(*id)),
                _ => false,
            }),
            TypeBody::Alias(Type::Unit) => true,
            _ => false,
        }
    }

    fn check_impl(&self, id: ImplId) -> Result<()> {
        let imp = self.program.impl_decl(id);
        let Some((trait_id, trait_args)) = &imp.trait_ref else { return Ok(()) };
        let trait_decl = self.program.trait_decl(*trait_id);
        let trait_bindings: Vec<(ParamId, GenericArg)> = trait_decl.generics.iter().zip(trait_args).map(|(g, a)| (g.id, a.clone())).collect();
        let named = |id: FnId| &self.program.fn_decl(id).name;
        for &method in &imp.methods {
            if !trait_decl.methods.iter().any(|m| named(*m) == named(method)) {
                return Err(Diagnostic::new(self.program.fn_decl(method).span, format!("`{}` is not a method of `{}`", named(method), trait_decl.name)));
            }
        }
        for &required in &trait_decl.methods {
            let spec = self.program.fn_decl(required);
            match imp.methods.iter().copied().find(|m| named(*m) == &spec.name) {
                Some(method) => self.ctx(method).conforms(method, required, &trait_bindings)?,
                None if matches!(spec.body, ast::FnBody::Abstract) => return Err(Diagnostic::new(imp.span, format!("`{}` is missing from this implementation of `{}`", spec.name, trait_decl.name))),
                None => {}
            }
        }
        if let Some(&method) = imp.methods.first() {
            self.ctx(method).trait_facts(*trait_id, &trait_bindings)?;
        }
        Ok(())
    }

    fn ctx(&self, id: FnId) -> Ctx<'_> {
        let decl = self.program.fn_decl(id);
        let (outer, self_type) = match decl.owner {
            Some(Owner::Impl(imp)) => {
                let imp = self.program.impl_decl(imp);
                (imp.generics.clone(), Some(imp.target.clone()))
            }
            Some(Owner::Trait(_)) | None => (Vec::new(), None),
        };
        let generics: Vec<GenericInScope> = outer
            .iter()
            .chain(decl.generics.iter())
            .map(|g| GenericInScope { name: g.name.clone(), id: g.id, kind: g.kind.clone() })
            .collect();
        Ctx {
            checker: self,
            module: decl.module,
            generics,
            bindings: Vec::new(),
            self_type,
            state: State::new(self.symbols.clone()),
            scopes: vec![Vec::new()],
            self_plane: None,
            result: None,
            old: None,
            in_old: false,
            swapped: false,
            in_proposition: false,
            executing: false,
            ghost: false,
            lifted: Vec::new(),
            maintained: Vec::new(),
            reads: None,
            ret: decl.ret.clone(),
            ensures: decl.ensures.clone(),
            allowed_panic: Prop::True,
            loops: Vec::new(),
            function: id,
            panic_mode: false,
            tracking_post: false,
            post_roots: Vec::new(),
            touched_post: false,
            expected: None,
            entry: None,
            snapshots: Vec::new(),
            expanding: Vec::new(),
            nested: Vec::new(),
            recursed: false,
            measure: None,
            binders: 0,
            shallow: false,
            collected: 0,
            pruned: 0,
            floors: Vec::new(),
            frame: None,
            frame_roots: Vec::new(),
            reach_roots: Vec::new(),
            reached: Vec::new(),
            pre_state: false,
            merge_floor: None,
        }
    }
}

impl<'a> Ctx<'a> {
    pub fn program(&self) -> &'a Program {
        self.checker.program
    }

    pub fn types(&self) -> &Types<'a> {
        &self.checker.types
    }

    pub fn scope(&self) -> Scope<'a> {
        Scope { program: self.checker.program, module: self.module, generics: self.generics.clone(), self_type: self.self_type.clone(), inner_types: Vec::new(), infer_missing: false }
    }

    pub fn lower_type(&self, ty: &ast::TypeExpr) -> Result<Type> {
        Ok(self.scope().lower_type(ty)?.substitute_params(&self.bindings))
    }

    pub fn lower_type_inferring(&self, ty: &ast::TypeExpr) -> Result<Type> {
        let mut scope = self.scope();
        scope.infer_missing = true;
        Ok(scope.lower_type(ty)?.substitute_params(&self.bindings))
    }

    pub fn view(&self) -> &State {
        &self.state
    }

    pub fn lookup(&self, name: &str) -> Option<Local> {
        self.scopes.iter().rev().flat_map(|scope| scope.iter().rev()).find(|(n, _)| n == name).map(|(_, local)| local.clone())
    }

    pub fn bind(&mut self, name: &str, local: Local) {
        self.scopes.last_mut().expect("scope").push((name.to_owned(), local));
    }

    pub fn push_scope(&mut self) {
        self.scopes.push(Vec::new());
    }

    pub fn pop_scope(&mut self, span: Span) -> Result<()> {
        let scope = self.scopes.pop().expect("scope");
        let depth = self.scopes.len();
        self.maintained.retain(|m| m.depth <= depth);
        for (name, local) in scope {
            if let Local::Plane(plane) = local {
                self.release(plane, &name, span)?;
                self.kill(plane, true);
            }
        }
        Ok(())
    }

    pub fn collect(&mut self, keep: &[PlaneId]) {
        if self.state.hyps.len() >= 2 * self.pruned + PRUNE_GRAIN {
            let from = self.floors.last().copied().unwrap_or(0);
            let roots = self.hyp_roots(&self.state, keep);
            self.state.retain_hyps(from, &roots);
            self.pruned = self.state.hyps.len();
        }
        if self.state.planes.len() < 2 * self.collected + COLLECTION_GRAIN {
            return;
        }
        let live = self.live_planes(&self.state, keep);
        let before = self.state.planes.len();
        self.state.planes.retain(|id, _| live.contains(id));
        self.state.share_counts.retain(|id, _| live.contains(id));
        self.collected = self.state.planes.len();
        if tracing() {
            eprintln!("      [{:8.3}s] collected {} of {} planes ({} hyps)", elapsed(), before - self.collected, before, self.state.hyps.len());
        }
    }

    pub fn prune(&self, state: &mut State, from: usize, keep: &[PlaneId]) {
        let roots = self.hyp_roots(state, keep);
        state.retain_hyps(from, &roots);
    }

    fn hyp_roots(&self, state: &State, keep: &[PlaneId]) -> Vec<TermRef> {
        let mut roots = Vec::new();
        for plane in self.live_planes(state, keep) {
            state::plane_terms(state.plane(plane), &mut roots);
            roots.extend(state.share_counts.get(&plane).cloned());
        }
        let scopes = self.scopes.iter().chain(self.maintained.iter().flat_map(|m| m.scopes.iter()));
        for (_, local) in scopes.flatten() {
            match local {
                Local::Ideal(term, _) => roots.push(term.clone()),
                Local::Prop(prop) => roots.extend(prop.terms()),
                Local::Plane(_) => {}
            }
        }
        for other in self.old.iter().chain(self.entry.iter()).chain(self.snapshots.iter()) {
            for plane in other.planes.values() {
                state::plane_terms(plane, &mut roots);
            }
        }
        roots
    }

    fn live_planes(&self, state: &State, keep: &[PlaneId]) -> std::collections::HashSet<PlaneId> {
        let mut stack: Vec<PlaneId> = keep.to_vec();
        let locals = |scopes: &Vec<Vec<(String, Local)>>| scopes.iter().flatten().filter_map(|(_, local)| match local {
            Local::Plane(plane) => Some(*plane),
            _ => None,
        }).collect::<Vec<_>>();
        stack.extend(locals(&self.scopes));
        stack.extend(self.self_plane);
        stack.extend(self.result);
        stack.extend(self.post_roots.iter().copied());
        for maintained in &self.maintained {
            stack.extend(maintained.reads.iter().copied());
            stack.extend(locals(&maintained.scopes));
        }
        for key in &self.lifted {
            if let FactKey::Type { plane, .. } | FactKey::Attached { plane, .. } = key {
                stack.push(*plane);
            }
        }
        let mut live = std::collections::HashSet::new();
        while let Some(plane) = stack.pop() {
            if !state.planes.contains_key(&plane) || !live.insert(plane) {
                continue;
            }
            let current = state.plane(plane);
            match &current.content {
                state::Content::Struct(fields) => stack.extend(fields.iter().map(|(_, child)| *child)),
                state::Content::Pointer { target, .. } => stack.push(*target),
                _ => {}
            }
            if let Some((parent, _)) = &current.parent {
                stack.push(*parent);
            }
            let mut types = vec![&current.ty, &current.declared];
            for attached in &current.facts {
                types.push(&attached.self_type);
                types.extend(attached.bindings.iter().filter_map(|(_, arg)| match arg {
                    GenericArg::Type(ty) => Some(ty),
                    GenericArg::Ideal(_) => None,
                }));
            }
            for ty in types {
                stack.extend(ty.plane_roots().into_iter().map(PlaneId));
            }
        }
        live
    }

    pub fn release(&mut self, plane: PlaneId, name: &str, span: Span) -> Result<()> {
        if matches!(self.state.plane(plane).content, state::Content::Moved) {
            return Ok(());
        }
        let ty = match self.state.plane(plane).ty.clone() {
            Type::Union(_) => {
                let member = self.resolve_union(plane, span)?;
                if !self.types().no_drop(&member) {
                    return Err(Diagnostic::new(span, format!("`{name}` holds a `{}` that must be dropped explicitly before it goes out of scope", self.program().type_name(&member))));
                }
                return Ok(());
            }
            other => other,
        };
        if let Type::Shared(..) = &ty {
            return self.release_shared(plane, span);
        }
        if self.types().droppable(&ty) {
            return Ok(());
        }
        self.expand(plane)?;
        if let (state::Content::Struct(children), false) = (self.state.plane(plane).content.clone(), self.types().has_drop_impl(&ty)) {
            for (field, child) in children {
                self.release(child, &format!("{name}.{field}"), span)?;
            }
            return Ok(());
        }
        Err(Diagnostic::new(span, format!("`{name}` of type `{}` must be consumed before it goes out of scope", self.program().type_name(&ty))))
    }

    pub fn release_shared(&mut self, plane: PlaneId, span: Span) -> Result<()> {
        let target = self.state.target(plane).expect("shared target");
        self.adjust_share_count(target, -1);
        let name = self.state.plane(plane).name.clone();
        for (key, prop) in self.invariants(plane)? {
            if matches!(key, FactKey::Attached { .. }) {
                self.prove(&prop, span, &format!("releasing `{name}` leaves invariant `{}` for the remaining holders", self.fact_name(&key)))?;
            }
        }
        self.mark_moved(plane, span)
    }

    pub fn record_read(&mut self, plane: PlaneId) {
        if let Some(reads) = &mut self.reads {
            reads.push(plane);
        }
        if self.tracking_post && !self.in_old && (self.post_roots.contains(&plane) || self.state.ancestors(plane).iter().any(|a| self.post_roots.contains(a))) {
            self.touched_post = true;
        }
    }

    pub fn panic_allowance(&mut self, ensures: &[ast::Expr], post_roots: Vec<PlaneId>) -> Result<Prop> {
        if ensures.is_empty() {
            return Ok(Prop::True);
        }
        if !ensures.iter().any(panics::mentions_panic) {
            return Ok(Prop::False);
        }
        self.panic_mode = true;
        self.tracking_post = true;
        self.post_roots = post_roots;
        let outcome = ensures.iter().map(|clause| self.eval_prop(clause)).collect::<Result<Vec<_>>>();
        self.panic_mode = false;
        self.tracking_post = false;
        self.post_roots.clear();
        Ok(Prop::and(outcome?))
    }

    pub fn prove(&self, goal: &Prop, span: Span, what: &str) -> Result<()> {
        self.checker.obligations.set(self.checker.obligations.get() + 1);
        let started = tracing().then(std::time::Instant::now);
        if let Some(needle) = std::env::var_os("EVG_DUMP") {
            let symbols = self.state.symbols.borrow();
            let rendered = prove::render_prop(self.program(), &symbols, goal);
            let matched = rendered.contains(needle.to_string_lossy().as_ref());
            crate::logic::TRACE.store(matched, std::sync::atomic::Ordering::Relaxed);
            if matched {
                eprintln!("==== goal: {rendered}");
                for hyp in &self.state.hyps {
                    eprintln!("  hyp: {}", prove::render_prop(self.program(), &symbols, hyp));
                }
            }
        }
        if tracing() {
            let symbols = self.state.symbols.borrow();
            eprintln!("      [{:8.3}s] proving {what}: {}", elapsed(), prove::render_prop(self.program(), &symbols, goal));
        }
        let key = {
            let symbols = self.state.symbols.borrow();
            let hypotheses: Vec<String> = self.state.hyps.iter().map(|h| prove::render_prop(self.program(), &symbols, h)).collect();
            cache::key(&hypotheses, &prove::render_prop(self.program(), &symbols, goal))
        };
        if self.checker.cache.borrow().contains(key) {
            return Ok(());
        }
        if self.checker.defers() {
            let order = 2 * self.checker.obligations.get();
            self.checker.pending.borrow_mut().push(Obligation { order, hyps: self.state.hyps.clone(), goal: goal.clone(), span, what: what.to_owned(), key });
            return Ok(());
        }
        let (result, checks) = prove::entailed_counted(&self.state.hyps, goal);
        if result.is_ok() {
            self.checker.cache.borrow_mut().record(key);
        }
        if let Some(path) = std::env::var_os("EVG_OBLIGATIONS") {
            let mut text = String::new();
            for hyp in &self.state.hyps {
                text.push_str("hyp ");
                crate::logic::term::sexp_prop(hyp, &mut text);
                text.push('\n');
            }
            text.push_str("goal ");
            crate::logic::term::sexp_prop(goal, &mut text);
            text.push_str(&format!("\nresult {}\n", if result.is_ok() { "proved" } else { "open" }));
            use std::io::Write;
            if let Ok(mut file) = std::fs::OpenOptions::new().append(true).create(true).open(path) {
                let _ = file.write_all(text.as_bytes());
            }
        }
        if tracing() {
            let symbols = self.state.symbols.borrow();
            eprintln!("    [{:>6.0?} {checks:>5} checks] {} hyps | {what}: {}", started.map_or(std::time::Duration::ZERO, |s| s.elapsed()), self.state.hyps.len(), prove::render_prop(self.program(), &symbols, goal));
        }
        result.map_err(|outcome| prove::failure(self.program(), &self.state.symbols.borrow(), span, what, goal, outcome))
    }

    pub fn fresh(&self, name: &str) -> TermRef {
        self.state.fresh(name)
    }

    pub fn bool_type(&self) -> Type {
        match self.program().prelude.get("bool") {
            Some(ItemRef::Type(id)) => Type::Machine(*id),
            _ => Type::Unit,
        }
    }

    pub fn machine_named(&self, name: &str) -> Type {
        match self.program().prelude.get(name) {
            Some(ItemRef::Type(id)) => Type::Machine(*id),
            _ => Type::Integer,
        }
    }
}

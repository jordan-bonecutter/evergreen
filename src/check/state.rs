use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use indexmap::IndexMap;

use crate::check::reach::Given;
use crate::logic::term::{Prop, TermRef, Var, constant, named, var, variables};
use crate::model::decls::Fact;
use crate::model::resolve::scope::GenericInScope;
use crate::model::types::{GenericArg, ParamId, Type};
use crate::program::loader::ModuleId;

#[derive(Clone)]
pub struct AttachedFact {
    pub fact: Fact,
    pub module: ModuleId,
    pub generics: Vec<GenericInScope>,
    pub bindings: Vec<(ParamId, GenericArg)>,
    pub self_type: Type,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PlaneId(pub u32);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Link {
    Field(String),
    Deref,
    Element(TermRef),
}

#[derive(Debug, Clone)]
pub enum Content {
    Scalar(TermRef),
    Struct(Vec<(String, PlaneId)>),
    Array { values: TermRef, types: TermRef },
    Pointer { address: TermRef, target: PlaneId },
    Moved,
}

#[derive(Clone)]
pub enum Lazy {
    Fresh,
    Derived(TermRef),
}

#[derive(Clone)]
pub struct Plane {
    pub declared: Type,
    pub ty: Type,
    pub type_term: Option<TermRef>,
    pub content: Content,
    pub parent: Option<(PlaneId, Link)>,
    pub name: String,
    pub writable: bool,
    pub lazy: Option<Lazy>,
    pub resolution: Option<Option<PlaneId>>,
    pub origin: Option<TermRef>,
    pub facts: Vec<AttachedFact>,
    pub dead: bool,
    pub borrowed_from: Vec<PlaneId>,
    pub aliased: bool,
}

#[derive(Default)]
pub struct Symbols {
    pub names: Vec<String>,
    uses: HashMap<String, u32>,
    pub tags: Vec<Type>,
    pub next_plane: u32,
}

impl Symbols {
    pub fn fresh(&mut self, name: &str) -> Var {
        self.names.push(name.to_owned());
        *self.uses.entry(name.to_owned()).or_default() += 1;
        Var(self.names.len() as u32 - 1)
    }

    pub fn ambiguous(&self, name: &str) -> bool {
        self.uses.get(name).is_some_and(|n| *n > 1)
    }

    pub fn tag(&mut self, ty: &Type) -> TermRef {
        let ty = &ty.erase_places();
        let index = match self.tags.iter().position(|t| t == ty) {
            Some(index) => index,
            None => {
                self.tags.push(ty.clone());
                self.tags.len() - 1
            }
        };
        named("type", vec![crate::logic::term::int(index as i64)])
    }
}

#[derive(Clone)]
pub struct State {
    pub planes: IndexMap<PlaneId, Plane>,
    pub hyps: Vec<Prop>,
    pub path: Vec<Given>,
    seen: HashSet<u64>,
    pub share_counts: IndexMap<PlaneId, TermRef>,
    pub symbols: Rc<RefCell<Symbols>>,
}

fn digest(prop: &Prop) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    prop.hash(&mut hasher);
    hasher.finish()
}

pub fn plane_terms(plane: &Plane, out: &mut Vec<TermRef>) {
    match &plane.content {
        Content::Scalar(term) | Content::Pointer { address: term, .. } => out.push(term.clone()),
        Content::Array { values, types } => out.extend([values.clone(), types.clone()]),
        Content::Struct(_) | Content::Moved => {}
    }
    out.extend(plane.type_term.iter().cloned());
    out.extend(plane.origin.iter().cloned());
    if let Some(Lazy::Derived(term)) = &plane.lazy {
        out.push(term.clone());
    }
    if let Some((_, Link::Element(index))) = &plane.parent {
        out.push(index.clone());
    }
}

impl State {
    pub fn new(symbols: Rc<RefCell<Symbols>>) -> Self {
        State { planes: IndexMap::new(), hyps: Vec::new(), path: Vec::new(), seen: HashSet::new(), share_counts: IndexMap::new(), symbols }
    }

    pub fn retract_hyp(&mut self, index: usize) {
        if index < self.hyps.len() {
            let prop = self.hyps.remove(index);
            self.seen.remove(&digest(&prop));
        }
    }

    pub fn retain_hyps(&mut self, from: usize, roots: &[TermRef]) {
        let keys: Vec<Vec<TermRef>> = self.hyps.iter().map(|hyp| {
            let mut vars = Vec::new();
            hyp.terms().iter().for_each(|t| variables(t, &mut vars));
            vars
        }).collect();
        let mut by_var: HashMap<TermRef, Vec<usize>> = HashMap::new();
        for (k, vars) in keys.iter().enumerate() {
            vars.iter().for_each(|v| by_var.entry(v.clone()).or_default().push(k));
        }
        let mut kept: Vec<bool> = keys.iter().enumerate().map(|(k, vars)| k < from || vars.is_empty()).collect();
        let mut stack: Vec<TermRef> = Vec::new();
        roots.iter().for_each(|t| variables(t, &mut stack));
        keys[..from.min(keys.len())].iter().for_each(|vars| stack.extend(vars.iter().cloned()));
        let mut reached = HashSet::new();
        while let Some(var) = stack.pop() {
            if !reached.insert(var.clone()) {
                continue;
            }
            for &k in by_var.get(&var).map_or(&[][..], Vec::as_slice) {
                if !kept[k] {
                    kept[k] = true;
                    stack.extend(keys[k].iter().cloned());
                }
            }
        }
        let mut index = 0;
        self.hyps.retain(|_| {
            index += 1;
            kept[index - 1]
        });
        self.seen = self.hyps.iter().map(digest).collect();
    }

    pub fn truncate_hyps(&mut self, len: usize) {
        self.hyps.truncate(len);
        self.seen = self.hyps.iter().map(digest).collect();
    }

    pub fn fresh(&self, name: &str) -> TermRef {
        var(self.symbols.borrow_mut().fresh(name))
    }

    pub fn tag(&self, ty: &Type) -> TermRef {
        self.symbols.borrow_mut().tag(ty)
    }

    pub fn plane(&self, id: PlaneId) -> &Plane {
        &self.planes[&id]
    }

    pub fn plane_mut(&mut self, id: PlaneId) -> &mut Plane {
        self.planes.get_mut(&id).expect("plane exists")
    }

    pub fn assume(&mut self, prop: Prop) {
        if prop != Prop::True && self.seen.insert(digest(&prop)) {
            self.hyps.push(prop);
        }
    }

    pub fn add_plane(&mut self, name: &str, ty: Type, content: Content, parent: Option<(PlaneId, Link)>) -> PlaneId {
        let id = {
            let mut symbols = self.symbols.borrow_mut();
            symbols.next_plane += 1;
            PlaneId(symbols.next_plane)
        };
        let writable = parent.as_ref().is_none_or(|(p, _)| self.plane(*p).writable);
        self.planes.insert(id, Plane { declared: ty.clone(), ty, type_term: None, content, parent, name: name.to_owned(), writable, lazy: None, resolution: None, origin: None, facts: Vec::new(), dead: false, borrowed_from: Vec::new(), aliased: false });
        id
    }

    pub fn type_term(&mut self, id: PlaneId) -> TermRef {
        if let Some(term) = &self.plane(id).type_term {
            return term.clone();
        }
        let ty = self.plane(id).ty.clone();
        let term = match ty {
            Type::Union(_) => self.fresh(&format!("typeof({})", self.plane(id).name)),
            other => self.tag(&other),
        };
        self.plane_mut(id).type_term = Some(term.clone());
        term
    }

    pub fn set_type(&mut self, id: PlaneId, ty: Type) {
        let term = match &ty {
            Type::Union(_) => None,
            other => Some(self.tag(other)),
        };
        let plane = self.plane_mut(id);
        plane.ty = ty;
        plane.type_term = term;
    }

    pub fn value(&self, id: PlaneId) -> TermRef {
        match &self.plane(id).content {
            Content::Scalar(term) => term.clone(),
            Content::Pointer { address, .. } => address.clone(),
            Content::Array { values, .. } => values.clone(),
            Content::Struct(fields) => named("record", fields.iter().map(|(_, child)| self.value(*child)).collect()),
            Content::Moved => constant("uninitialized"),
        }
    }

    pub fn field(&self, id: PlaneId, name: &str) -> Option<PlaneId> {
        match &self.plane(id).content {
            Content::Struct(fields) => fields.iter().find(|(f, _)| f == name).map(|(_, child)| *child),
            _ => None,
        }
    }

    pub fn target(&self, id: PlaneId) -> Option<PlaneId> {
        match &self.plane(id).content {
            Content::Pointer { target, .. } => Some(*target),
            _ => None,
        }
    }

    pub fn ancestors(&self, id: PlaneId) -> Vec<PlaneId> {
        let mut out = Vec::new();
        let mut current = self.plane(id).parent.as_ref().map(|(parent, _)| *parent);
        while let Some(parent) = current {
            out.push(parent);
            current = self.plane(parent).parent.as_ref().map(|(p, _)| *p);
        }
        out
    }

    pub fn subtree(&self, id: PlaneId) -> Vec<PlaneId> {
        let mut out = vec![id];
        let mut cursor = 0;
        while cursor < out.len() {
            let current = out[cursor];
            match &self.plane(current).content {
                Content::Struct(fields) => out.extend(fields.iter().map(|(_, child)| *child)),
                Content::Pointer { target, .. } => out.push(*target),
                _ => {}
            }
            cursor += 1;
        }
        out
    }

    pub fn owned(&self, id: PlaneId) -> Vec<PlaneId> {
        let mut out = vec![id];
        let mut cursor = 0;
        while cursor < out.len() {
            let current = out[cursor];
            let shared = matches!(&self.plane(current).ty, Type::Ref(kind, _) if *kind != crate::syntax::ast::RefKind::Mutable);
            match &self.plane(current).content {
                Content::Struct(fields) => out.extend(fields.iter().map(|(_, child)| *child)),
                Content::Pointer { target, .. } if !shared => out.push(*target),
                _ => {}
            }
            cursor += 1;
        }
        out
    }

    pub fn attached(&self, parent: PlaneId, child: PlaneId) -> bool {
        self.planes.get(&child).is_some_and(|plane| matches!(&plane.parent, Some((p, _)) if *p == parent))
    }

    pub fn storage(&self, plane: PlaneId) -> bool {
        match &self.plane(plane).parent {
            None => true,
            Some((parent, Link::Field(_))) => self.storage(*parent),
            Some(_) => false,
        }
    }

    pub fn fields(&self, id: PlaneId) -> Vec<PlaneId> {
        let mut out = vec![id];
        let mut cursor = 0;
        while cursor < out.len() {
            let current = out[cursor];
            if let Content::Struct(fields) = &self.plane(current).content {
                out.extend(fields.iter().map(|(_, child)| *child).filter(|child| self.attached(current, *child)));
            }
            cursor += 1;
        }
        out
    }

    pub fn possessions(&self, id: PlaneId) -> Vec<PlaneId> {
        let mut out = vec![id];
        let mut cursor = 0;
        while cursor < out.len() {
            let current = out[cursor];
            let unique = self.plane(current).ty.members().iter().any(|m| matches!(m, Type::Unique(..)));
            match &self.plane(current).content {
                Content::Struct(fields) => out.extend(fields.iter().map(|(_, child)| *child).filter(|child| self.attached(current, *child))),
                Content::Pointer { target, .. } if unique && self.attached(current, *target) => out.push(*target),
                _ => {}
            }
            cursor += 1;
        }
        out
    }

    pub fn owners(&self, id: PlaneId) -> Vec<PlaneId> {
        let mut out = Vec::new();
        let mut current = id;
        while let Some((parent, link)) = self.plane(current).parent.clone() {
            if matches!(link, Link::Deref) && !self.plane(parent).ty.members().iter().any(|m| matches!(m, Type::Unique(..))) {
                break;
            }
            out.push(parent);
            current = parent;
        }
        out
    }

    pub fn holders(&self, id: PlaneId) -> Vec<PlaneId> {
        let mut out = Vec::new();
        let mut current = self.plane(id).parent.as_ref().map(|(parent, _)| *parent);
        let mut link_is_deref = matches!(self.plane(id).parent, Some((_, Link::Deref)));
        while let (Some(parent), false) = (current, link_is_deref) {
            out.push(parent);
            link_is_deref = matches!(self.plane(parent).parent, Some((_, Link::Deref)));
            current = self.plane(parent).parent.as_ref().map(|(p, _)| *p);
        }
        out
    }

    pub fn elements_of(&self, array: PlaneId) -> Vec<PlaneId> {
        self.planes.iter().filter(|(_, plane)| matches!(&plane.parent, Some((parent, Link::Element(_))) if *parent == array)).map(|(id, _)| *id).collect()
    }

    pub fn havoc(&mut self, id: PlaneId) {
        for plane in self.owned(id) {
            let name = self.plane(plane).name.clone();
            let fresh = match &self.plane(plane).content {
                Content::Scalar(_) => Some(Content::Scalar(self.fresh(&name))),
                Content::Array { .. } => Some(Content::Array { values: self.fresh(&name), types: self.fresh(&format!("typeof({name}[])")) }),
                Content::Pointer { target, .. } => Some(Content::Pointer { address: self.fresh(&name), target: *target }),
                Content::Struct(_) | Content::Moved => None,
            };
            if let Some(content) = fresh {
                if let (Content::Scalar(term), Some(Lazy::Derived(_))) = (&content, &self.plane(plane).lazy) {
                    self.plane_mut(plane).lazy = Some(Lazy::Derived(term.clone()));
                }
                self.plane_mut(plane).content = content;
            }
            let declared = self.plane(plane).declared.clone();
            if matches!(declared, Type::Union(_)) || self.plane(plane).ty != declared {
                self.plane_mut(plane).ty = declared;
                self.plane_mut(plane).type_term = None;
            }
        }
    }

    pub fn rename(&mut self, id: PlaneId, name: &str) {
        let old = self.plane(id).name.clone();
        for plane in self.subtree(id) {
            let current = self.plane(plane).name.clone();
            if let Some(rest) = current.strip_prefix(old.as_str()) {
                self.plane_mut(plane).name = format!("{name}{rest}");
            }
        }
    }
}

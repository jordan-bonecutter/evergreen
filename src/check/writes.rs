use crate::check::reach::Reach;
use crate::check::{Checker, Unit, tracing};
use crate::model::types::{FnId, Type};
use crate::syntax::ast::{FnBody, Receiver, RefKind};
use std::cell::RefCell;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

#[derive(Default)]
pub struct Slot {
    writes: OnceLock<Option<Vec<Reach>>>,
    claimed: AtomicBool,
}

pub struct Writes<'a> {
    slots: &'a [Slot],
    publishing: &'a Mutex<()>,
    walk: RefCell<Walk>,
}

#[derive(Default)]
struct Walk {
    stack: Vec<FnId>,
    recursive: HashSet<FnId>,
    held: Vec<FnId>,
    root: Option<usize>,
}

enum Left {
    Plain,
    Held,
    Root(Vec<FnId>),
}

impl<'a> Writes<'a> {
    pub fn new(slots: &'a [Slot], publishing: &'a Mutex<()>) -> Self {
        Writes { slots, publishing, walk: RefCell::default() }
    }
}

impl Walk {
    fn revisits(&mut self, id: FnId) -> bool {
        let entered = self.stack.iter().position(|walked| *walked == id).or(self.root.filter(|_| self.held.contains(&id)));
        let Some(entered) = entered else { return false };
        self.root = Some(self.root.map_or(entered, |root| root.min(entered)));
        self.recursive.extend(self.stack[entered..].iter().copied());
        true
    }

    fn leave(&mut self, id: FnId) -> Left {
        self.stack.pop();
        if !self.recursive.contains(&id) {
            return Left::Plain;
        }
        self.held.push(id);
        if self.root != Some(self.stack.len()) {
            return Left::Held;
        }
        self.root = None;
        Left::Root(std::mem::take(&mut self.held))
    }
}

impl Checker<'_> {
    pub fn writes_of(&self, id: FnId) -> Option<Vec<Reach>> {
        let decl = self.program.fn_decl(id);
        let borrows = decl.receiver == Receiver::Mutable || decl.params.iter().any(|param| matches!(param.ty, Type::Ref(RefKind::Mutable, _)));
        match &decl.body {
            FnBody::Block(_) | FnBody::Lemma(_) if borrows => self.examine(id),
            FnBody::Block(_) | FnBody::Lemma(_) => Some(Vec::new()),
            _ => None,
        }
    }

    pub fn examine(&self, id: FnId) -> Option<Vec<Reach>> {
        let slot = &self.writes.slots[id.0 as usize];
        let settles = !self.defers() || self.writes.walk.borrow().stack.is_empty();
        if let Some(known) = slot.writes.get().filter(|_| !settles || slot.claimed.load(Ordering::Relaxed)) {
            return known.clone();
        }
        if self.writes.walk.borrow_mut().revisits(id) {
            return None;
        }
        self.writes.walk.borrow_mut().stack.push(id);
        let outer = std::mem::take(&mut *self.pending.borrow_mut());
        let (walked, reached) = self.walk_fn(id);
        let complete = walked.is_ok();
        let failed = (settles && !slot.claimed.swap(true, Ordering::Relaxed)).then(|| self.settled(walked).err()).flatten();
        *self.pending.borrow_mut() = outer;
        self.failures.lock().expect("failures").extend(failed.map(|diagnostic| (Unit::Fn(id).rank(), diagnostic)));
        let left = self.writes.walk.borrow_mut().leave(id);
        let _publishing = self.writes.publishing.lock().expect("publishing");
        let inferred = match left {
            Left::Plain => slot.writes.get_or_init(|| complete.then_some(reached)).clone(),
            Left::Held => None,
            Left::Root(cycle) => {
                cycle.iter().for_each(|member| {
                    self.writes.slots[member.0 as usize].writes.get_or_init(|| None);
                });
                None
            }
        };
        if tracing() {
            let places = inferred.as_ref().map_or("everything it borrows mutably".to_owned(), |reaches| reaches.iter().map(|reach| reach.to_string()).collect::<Vec<_>>().join(", "));
            eprintln!("  {} modifies {}", self.program.fn_decl(id).name, if places.is_empty() { "nothing" } else { &places });
        }
        inferred
    }
}

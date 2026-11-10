use std::collections::HashMap;

use num_bigint::BigInt;

use crate::logic::term::{Func, Term, TermRef, named};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId(pub u32);

struct Node {
    term: TermRef,
    func: Option<Func>,
    args: Vec<NodeId>,
    parent: NodeId,
    uses: Vec<NodeId>,
}

#[derive(Default)]
pub struct Congruence {
    ids: HashMap<TermRef, NodeId>,
    nodes: Vec<Node>,
    signatures: HashMap<(Func, Vec<NodeId>), NodeId>,
    pending: Vec<(NodeId, NodeId)>,
}

impl Congruence {
    pub fn intern(&mut self, term: &TermRef) -> NodeId {
        if let Some(&id) = self.ids.get(term) {
            return id;
        }
        let (func, args) = match &**term {
            Term::App(func, args) => (Some(func.clone()), args.iter().map(|arg| self.intern(arg)).collect()),
            _ => (None, Vec::new()),
        };
        let id = NodeId(self.nodes.len() as u32);
        self.nodes.push(Node { term: term.clone(), func: func.clone(), args: args.clone(), parent: id, uses: Vec::new() });
        self.ids.insert(term.clone(), id);
        for arg in &args {
            let rep = self.find(*arg);
            self.nodes[rep.0 as usize].uses.push(id);
        }
        if let Some(func) = func {
            let is_record = matches!(&func, Func::Named(name) if &**name == "record");
            let signature = (func, args.iter().map(|arg| self.find(*arg)).collect());
            if let Some(&existing) = self.signatures.get(&signature) {
                self.pending.push((id, existing));
            } else {
                self.signatures.insert(signature, id);
            }
            self.propagate();
            if is_record {
                for (k, arg) in args.iter().enumerate() {
                    let projection = self.intern(&named(&format!("field{k}"), vec![term.clone()]));
                    self.pending.push((projection, *arg));
                }
                self.propagate();
            }
        }
        id
    }

    pub fn lookup(&self, term: &TermRef) -> Option<NodeId> {
        self.ids.get(term).copied()
    }

    pub fn find(&self, id: NodeId) -> NodeId {
        let mut current = id;
        while self.nodes[current.0 as usize].parent != current {
            current = self.nodes[current.0 as usize].parent;
        }
        current
    }

    pub fn same(&self, a: NodeId, b: NodeId) -> bool {
        self.find(a) == self.find(b)
    }

    pub fn merge(&mut self, a: NodeId, b: NodeId) {
        self.pending.push((a, b));
        self.propagate();
    }

    fn propagate(&mut self) {
        while let Some((a, b)) = self.pending.pop() {
            let (ra, rb) = (self.find(a), self.find(b));
            if ra == rb {
                continue;
            }
            let (small, large) = if self.nodes[ra.0 as usize].uses.len() < self.nodes[rb.0 as usize].uses.len() { (ra, rb) } else { (rb, ra) };
            self.nodes[small.0 as usize].parent = large;
            let uses = std::mem::take(&mut self.nodes[small.0 as usize].uses);
            for user in uses {
                let Some(func) = self.nodes[user.0 as usize].func.clone() else { continue };
                let signature = (func, self.nodes[user.0 as usize].args.iter().map(|arg| self.find(*arg)).collect::<Vec<_>>());
                match self.signatures.get(&signature) {
                    Some(&existing) if !self.same(existing, user) => self.pending.push((existing, user)),
                    Some(_) => {}
                    None => {
                        self.signatures.insert(signature, user);
                    }
                }
                self.nodes[large.0 as usize].uses.push(user);
            }
        }
    }

    pub fn term(&self, id: NodeId) -> &TermRef {
        &self.nodes[id.0 as usize].term
    }

    pub fn ids(&self) -> impl Iterator<Item = NodeId> {
        (0..self.nodes.len() as u32).map(NodeId)
    }

    pub fn constant_of(&self, id: NodeId) -> Option<&BigInt> {
        let rep = self.find(id);
        self.ids().filter(|other| self.find(*other) == rep).find_map(|other| match &**self.term(other) {
            Term::Int(n) => Some(n),
            _ => None,
        })
    }

    pub fn conflicting(&self, a: NodeId, b: NodeId) -> bool {
        let constant = |id: NodeId| self.members(id).map(|m| &**self.term(m)).find(|t| is_constant(t));
        matches!((constant(a), constant(b)), (Some(x), Some(y)) if x != y)
    }

    pub fn conflicting_constants(&self) -> bool {
        let mut seen: HashMap<NodeId, &Term> = HashMap::new();
        for id in self.ids() {
            let term = &**self.term(id);
            if !is_constant(term) {
                continue;
            }
            match seen.insert(self.find(id), term) {
                Some(previous) if previous != term => return true,
                _ => {}
            }
        }
        false
    }

    pub fn members(&self, id: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        let rep = self.find(id);
        self.ids().filter(move |other| self.find(*other) == rep)
    }

    pub fn args(&self, id: NodeId) -> &[NodeId] {
        &self.nodes[id.0 as usize].args
    }

    pub fn func(&self, id: NodeId) -> Option<&Func> {
        self.nodes[id.0 as usize].func.as_ref()
    }
}

fn is_constant(term: &Term) -> bool {
    match term {
        Term::Int(_) | Term::True | Term::False => true,
        Term::App(Func::Named(name), args) => &**name == "type" && args.iter().all(|a| matches!(&**a, Term::Int(_))),
        _ => false,
    }
}

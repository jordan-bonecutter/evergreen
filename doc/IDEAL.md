# Ideal generics over values

Status: stage 1 is built. The compiler checks ideal value parameters on
types, the naming rules and the growth of a store; `tests/tied_ids.evg`
is a program that verifies, and `tests/reject/tied_*.evg` are the attacks
it refuses. `std::arena` and `std::id` hold `Arena` and `Id`
(`tests/arena.evg`); the plan below describes moving the compiler's
own tables. The five
questions at the end are answered as the note recommends. "What is
built" says how the compiler does it and what it does not do yet.

A type may take an *ideal generic*: a parameter that names a value, is
erased, and makes two types with different values different types. An
arena id is the first use: `Id<Node, Store: self.nodes>` is an index into
that arena and no other, so `arena[id]` has no test and no proof at the
site.

## What is built

A key type is written by the program, not by the compiler:

```
type Pool<T> = struct {
    items: Vec<T>;
};

type Key<T, Store: ideal Pool<T>> = struct {
    at: usize;
} where {
    fact inside = self.at < Store.items.len;
};
```

`Store` is a value of the bound's type inside the key's facts, and only
there. `Key<u8, Store: a>` and `Key<u8, Store: b>` are different types.

- **Naming.** An argument is a path: a local or parameter, then fields.
  In a field's type `self` is the struct that holds the field; in a
  signature it is a parameter name, or `result`, or `result.0` for a
  member of a returned tuple. A read `tree.leaves` gives the field's
  type with `self` replaced by `tree`; a call replaces the callee's
  parameter names by the paths of the arguments, and a by-value argument
  that is not a path by a name nothing else has; `let x = f()` replaces
  `result` by `x`.
- **A name is one value.** Declaring a name again, leaving its scope,
  assigning the whole local, or lending it `&mut` to a generic function
  that does not know it holds a store makes every type that named it a
  different type from then on. Inside a loop, replacing a local declared
  outside the loop that a type names is refused.
- **The fact is proven where a key is made or written,** against the
  store its type names, and assumed where a key is read from a place
  whose path is known. A key whose store is not a value the function can
  reach cannot be made.
- **A store only grows.** A type some key is bound by is a store. Before
  a write to one of its fields or a `&mut` of it handed to a call, the
  compiler keeps the old value in ghost code, and after it proves the
  key's facts for an arbitrary key given they held against the old
  value. `push` passes; `pop`, `truncate` and a fresh `Vec` do not. A
  store, or a value that holds one, is replaced only as a whole local:
  assigning one through a field, a tuple member, an item or a reference
  is refused.
- **How the facts reach the prover.** A key and the store it names are
  copied in ghost code into a tuple, and the key's facts are lowered once
  for that tuple's type as its invariant, with `self` the first member
  and the parameter's name the second; a read assumes it and a write
  proves it. For growth the tuple is an arbitrary key, the old store and
  the new one: the facts against the old are given, against the new
  proven. Lowering a fact where the key is read made every function
  that reads a field part of the cycle of calls that lowers expressions.
- **What is refused because the rule above cannot see it:** a reference
  to a store's fields returned out of a method, a field holding a
  reference that leads to a store being set after the struct is built, a
  store inside a value handed `&mut` to generic code unless it is a
  whole local, a function whose signature names its own parameters used
  as a value, and a cast between two key types.

Not built yet: `actual(Store)`; a struct that holds a store and keys
into it is built from a local store (`let nodes = Pool::new(); Tree {
nodes: nodes, leaves: Vec<Key<u8, Store: nodes>>::new() }`), not from a
store written in the literal; the name written before `:` in an argument
is not compared with the parameter's name.

A program with no ideal value parameter pays for the checks that ask
whether there is one. Measured against take5 at `38c86fa5`: compiling
take5's compiler source costs 5,901.8M instructions against 5,900.3M
(+0.03%), a hello world 69.965M against 69.851M (+0.16%), the twelve
days 1,799.8M against 1,797.4M (+0.13%). The hello difference is spread
over the phases (parse +0.007M, lowering and checks +0.073M, verify
+0.003M, emit +0.031M) and the output is the same byte for byte.

The compiler's own source costs more to compile because there is more
of it: 6,240M against take5's 5,900M (+340M) for 1,128 added lines; at
1,172 lines it was +350M (lowering and checks +170M, verify +154M, emit
+25M), about 0.3M a line where
the compiler averages 0.2M. With the body of every new `Lowering` method
emptied it is still +140M, which is the hooks in existing routines, the
evaluator and the parser. Three rearrangements that keep the code and
move it (the sixteen new `Lowering` fields in one struct, the store's
type found by the evaluator when the key type is made, `is_store` as a
plain table read) each cost 2M to 8M more, and sixteen unused fields on
`Lowering` cost 20M: the cost follows the amount of code in `Lowering`
and the evaluator, not which routine calls which.

## Source

README3, "Ideal Generics":

> `type ObjectStoreKey<T, Store: ideal ObjectStore<T>> usize where Store.inner.populated(self);`
> `fn put(t: T) -> ObjectStoreKey<T, Store: self>`
> `impl<Store: ideal ObjectStore> ObjectStoreKey { fn lookup(store: actual(ObjectStore)) -> V`
>
> We have declared the ideal generic on the `ObjectStore` value, so it
> doesn't care if the object moves. … `actual` means the value must be the
> same one that created the ideal generic. It follows moves.

README3, `Vec`: "a pointer with a different n is a different type", and
"ideal references can only be used if they are actualized by the exact
instance they reference". README3, planes: `swap_type(a, b)` is safe when
"neither a nor b have any active dependent ideal references out to them".

take5 already has the small case: `array_head(T, n: ideal self.len)` and
`fn sum(data: &array_head(u8, n: ideal len), len: usize)`. An ideal
argument is a path to a field of the same struct or to a parameter. This
note keeps that and lets the path name a whole value.

## std

```evg
type Arena<T> = struct {
    items: Vec<T>;
};

type Id<T, Store: ideal Arena<T>> = struct {
    at: usize;
} where {
    fact inside = self.at < Store.items.len;
}

impl<T> Arena<T> {
    mut method& push(value: T) -> Id<T, Store: self> {
        self.items.push(value);
        Id { at: self.items.len - 1 }
    }

    method& index(id: Id<T, Store: self>) -> &T {
        self.items.index(id.at)
    }
}
```

No `trustme`, no type known to the compiler by name, every field open.
`Id { at: 5 }` is an ordinary struct literal with an ordinary obligation,
`5 < Store.items.len`. `index` is verified once: the fact on its parameter
gives `id.at < self.items.len`, which is `Vec::index`'s `where`.

In use:

```evg
type Tree = struct {
    nodes: Arena<Node>;
    leaves: Vec(Id<Node, Store: self.nodes>);
};

fn deepest(nodes: &Arena<Node>, from: Id<Node, Store: nodes>) -> Id<Node, Store: nodes>

let made = tree.nodes.push(node);      // Id<Node, Store: tree.nodes>
tree.leaves.push(made);
```

## What a `Store` argument is

A path: a local, a parameter (the value, or what a reference parameter
points at), `self`, or a field path from one of those. Two `Id` types are
the same when their paths name the same *instance*. The checker gives each
instance a token while it lowers a function. A token comes from:

- a parameter, or the target of a reference parameter;
- a call result or a struct literal held in a local (a fresh token);
- a live borrow: `let routine = &mut program.routines[r];` gives
  `routine.insts` a token for as long as the borrow lives;
- `self.field`, inside a type: resolved by substituting the holder when the
  field is read (`tree.leaves[0]` is an `Id<Node, Store: tree.nodes>`).

Matching tokens is a table lookup in lowering. The prover is not asked.

**Moves.** `let tree = Tree { nodes: arena, leaves: ids };` checks `ids`
against `Store: self.nodes` with `self.nodes` standing for `arena`, and
from then on the token is reached as `tree.nodes`. Returning the arena
moves the token to the result; the signature says which result an id
belongs to (`-> (Arena<Node>, Id<Node, Store: result.0>)`). An id returned
without its arena has no type to be written as.

**Reassignment.** `arena = Arena<Node>::new();` gives the plane the new
value's token. Ids of the old one still type-check as values and index
nothing. Nothing has to be invalidated.

**Loops and joins.** A plane has one token at a loop head; a body that
leaves another there is refused (an arena made on each turn). After an
`if`, a plane whose arms disagree gets a fresh token.

**Calls.** A callee that declares `&mut Arena<T>` is itself checked: it
cannot put another instance behind its parameter, so the caller's token
stands. A callee that sees the store only as a type parameter (`swap<U>`,
`replace<U>`, `Vec<U>::pop`) is checked once and knows nothing, so after
such a call the planes it could write get fresh tokens. A field that a
sibling's type names as its `Store` is replaced only by building the whole
struct.

**Containers.** `Vec(Id<Node, Store: self.nodes>)` is `Vec` of one runtime
type; `Store` is erased. `Vec`'s methods are checked once with `T`
abstract and their results are read back through the same substitution.

## Why an id stays good: the fact claims the store

`Id`'s fact reads `Store.items.len`, a plane outside the id. It is given at
every read of an id, however long ago the id was stored, so it must
survive every write to what it reads. That is the rule take5 already has
for a fact that reads through `shared`: the fact *claims* the planes it
reads, and each write to a claimed plane is an obligation.

The obligation, at a write to `X.items.len` for an `X: Arena<T>`: for an
arbitrary `k`, `k < old len` gives `k < new len`. It is derived from the
fact; nobody writes `old(self.items.len) <= self.items.len`. It falls on
the innermost function whose types show the claimed path: `Vec::push`
cannot see `Arena.items`, so `Arena::push` proves it from `Vec::push`'s
`ensures`. `arena.items.pop()` anywhere is refused by that proof, and
`arena.items.push(x)` anywhere is accepted. A call that hides the store
behind a type parameter and ensures nothing about it is refused the same
way.

Soundness, in one paragraph: an `Id<T, Store: p>` value is made only where
`at < p.items.len` was proven for the instance with `p`'s token. Tokens
are never shared by two instances (fresh at creation, renewed wherever an
instance could have been replaced unseen). Every write to that instance's
length keeps every earlier `at` below it. So at any later read through the
same token the fact holds. What is proven: the literal's obligation, each
write's obligation, `index`. What is checked without the prover: tokens.
What is argued here: that the token rules above cover every way an
instance changes.

## The three cases the prototype could not say

Two arenas of one item type:

```evg
fn graft(from: &Arena<Node>, to: &mut Arena<Node>, at: Id<Node, Store: from>) -> Id<Node, Store: to>
```

An arena of arenas, with ids that live in the items:

```evg
type Routine = struct {
    slots: Arena<Slot>;
    insts: Arena<Inst<Slots: self.slots>>;
};

let routine = &program.routines[r];
let slot = routine.insts[i].to;        // Id<Slot, Store: routine.slots>
let size = routine.slots[slot].size;
```

`r` is still `try_index`, or an `Id` into an `Arena<Routine>`. Ids of
`routine.insts` exist while `routine` is borrowed; the borrow checker
already keeps `program.routines` unwritten for that long.

A table beside an arena needs no new type. The holder states the fact and
proves it where it pushes both:

```evg
type Areas = struct {
    all: Arena<Area<Home: self.all>>;
    blurs: Vec(Id<Area, Store: self.all>);
} where {
    fact beside = self.blurs.len == self.all.items.len;
}

method& blur(area: Id<Area, Store: self.all>) -> Id<Area, Store: self.all> {
    self.blurs[area.at]
}
```

## Cost

- Check-once: `Arena` and `Id` code is verified once. `Store` is erased
  before code is made, so there is one `Id<Node>` at run time.
- An index site: a token comparison in lowering, no prover goal.
- A program with no ideal generic: no tokens are made, no fact claims a
  plane. Measured under "What is built".
- The prototype (branch `arena-ids`, not merged) measured the prize for one
  arena: 122 sites, self-compile 6,706M to 6,412M instructions.

## Migration cost

Every signature and field that carries an id names its store. A checker
that keeps "the current routine" in a field (`Borrows.current`) and ids of
it in other fields has no path to write: it takes the routine as a
parameter, or becomes `Borrows<Now: ideal Routine>`. That is most of the
work in `borrows.evg`, `verifier.evg` and the backends.

## Migration plan

Counted on take5 at `fa8f9328`: 2,061 `try_index` in `compiler/`. Line
estimates are guesses scaled from the prototype, which changed 314 lines to
move `Areas.all` without naming a store.

| Arena | Sites | Files | Gains an ideal parameter | Lines |
|---|---|---|---|---|
| `Areas.all` | 156 | 5 | `Area<Home>`, and `Loan`, `Lent`, `Tie`, `Passed`, `Holder`, `Freed` | 450 |
| `types.all` | 190 | 15 | `TypeInfo<Home>`, `Field`, and every record that keeps a type: `Operand`, `Storage`, `Sized`, `Signature`, `Cell`, `Variable`, so `Routine` and `Program` too | 900 |
| `tree.nodes`, `.declarations` | 134 | 6 | `Node<Home>`, `Declaration`, the payload views (`Binary`, `Named`, `Binding`, `Block`, `For`, `Each`) | 500 |
| `routine.slots` | 60 | 17 | `Inst<Slots>`, `Place`, `Sized`, `Storage` | 400 |
| `routines`, `routine.insts` | 227 | 25 | none: see below | |

- **`Areas.all`.** `Borrows` holds `areas` and every table of area ids, so
  each is `Store: self.areas.all` and no signature outside `borrows.evg`,
  `areas.evg`, `terms.evg` and five lines of `verifier.evg` changes.
  `blurs`, `rooted`, `owners` and the caches keyed by `area * 4` are the
  table case: a fact on the holder.
- **`types.all`.** 143 parameters are `ty: usize`. `Types` is reached as
  `lowering.evaluator.types`, behind a reference field, so a `Store` path
  must be allowed through a reference. Passes written as
  `fn reuse(evaluator: &Evaluator, program: &mut Program)` become
  `program: &mut Program<Types: evaluator.types.all>`. `ty == 0` is "no
  type" in many places and becomes an `Option` or stays a root as in
  `Areas`.
- **The syntax tree.** It only grows while parsing and is read-only after.
  `NONE` and `Tree::EMPTY` are sentinels with the same choice.
- **`routine.slots`.** Grows only. An `Inst` names slots of its own
  routine, so `insts: Vec(Inst<Slots: self.slots>)`. `Borrows`, `Check`
  and `Verifier` keep `current: usize` and index `program.routines` with
  it 39 times; they take `routine: &Routine` as a parameter of the methods
  that run inside one routine, or become `Borrows<Now: ideal Routine>`.
  Their per-routine tables (`wholes`, `held`, `into`) are tables beside
  `slots`.
- **`routines` and `routine.insts` are not arenas.** Fifteen passes take
  `insts`, build another and put it back, three truncate it, and `inline`
  truncates `routines`. An `Id`'s fact cannot claim a length that shrinks.
  Most of these 227 sites index with a loop counter or the routine number
  the function was given; they want a proven `routines[index]` from a
  `where index < program.routines.len` and a borrow held across the loop,
  which take5 can already say. That is a separate, smaller job and needs
  no ideal generic.

Order: `Areas.all` (smallest, measured), the tree, `slots`, `types.all`
(widest). 540 sites in all; the prototype's 122 sites bought 4.4%.

## Decisions for Jordan

1. **Naming the instance.** README3 writes `Store: self` in a return type
   and `actual(ObjectStore)` on a parameter of the key's own `impl`. take5's
   ideal arguments are paths (`n: ideal len`). Proposal: a path everywhere
   (`Id<Node, Store: nodes>`, `Store: self.nodes`, `Store: result.0`), and
   `actual(Store)` only inside `impl<Store: ideal Arena<T>> Id<T, Store>`,
   taking the parameter's name, not its type as README3 has it, since two
   ideal parameters may share a type.
2. **An item that names the arena it lives in** (`Area.parent`). Proposal:
   the item takes the ideal parameter, `type Area<Home: ideal Arena<Area<Home>>>`,
   and the holder ties the knot with `all: Arena<Area<Home: self.all>>`.
   It is README3's form applied to itself, and the typer must accept the
   cycle. The other candidate is a word for "the store this value is in",
   which README3 does not have.
3. **Claimed for every instance, or only while a dependent lives.** With
   the claim on the type, an `Arena` never shrinks even with no ids out,
   as `Counted.count` is claimed behind every `shared`. README3's `Twice`
   (`x = x + 1; // not allowed!`) over a bare `usize` needs live-dependent
   tracking, which this note does not design. Proposal: struct stores
   now, `Twice` later.
4. **Generic code that replaces a value** (`swap`, `replace`, `Vec::pop`
   on a `Vec(Routine)`). README3 allows `swap_type` only with no active
   dependent. Proposal: allow the call and give the planes fresh tokens,
   so earlier ids of them stop matching; no liveness analysis.
5. **No two-state fact is written.** The growth obligation is derived from
   `Id`'s fact. If you want it stated, the candidates are
   `fact grows = old(self.items.len) <= self.items.len;` on `Arena` (the
   `ensures` spelling) or `modifies` with a relation; the first is closer
   to what exists.

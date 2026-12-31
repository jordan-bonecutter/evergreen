# Ideal generics over values

A type may take an *ideal generic*: a parameter that names a value, is
erased, and makes two types with different values different types. A key
is the first use: `Id<Node, In: self.nodes>` is an index into that arena
and no other.

## The rule

```evg
type Arena<T> = struct {
    items: Vec<T>;
};

type Id<T, In: ideal Arena<T>> = struct {
    at: usize;
};

mut method& push(value: T) -> Id<T, In: self> ensures self.items.len == old(self.items.len) + 1 ensures result.at == old(self.items.len)
mut method& try_pop() -> Option<T>
method& index(id: Id<T, In: self>) -> &T where id.at < self.items.len
method& try_index(id: Id<T, In: self>) -> Option<&T>
```

The ideal argument says *which* collection. That the key is in range is
an ordinary fact, `id.at < nodes.items.len`, the same one `v[i]` needs:

```evg
let k = nodes.push(node);     // k: Id<Node, In: nodes>, and k.at < nodes.items.len
nodes[k]                      // proven, no test
nodes.push(other);            // the length grew: still proven
nodes.try_pop();                  // the length shrank: no longer known
nodes[k]                      // refused: cannot prove `id.at < self.items.len`
nodes.try_index(k)            // an Option, tested at run time
if k.at < nodes.items.len { nodes[k] }
other[k]                      // refused: expected `Id<Node, In: other>`
```

Nothing is grow-only and no type is special to the compiler: a fact
cannot read an ideal parameter, `Id { at: 5 }` is an ordinary literal,
and `Arena`'s fields are open. A key proven in range after a `pop` and a
`push` reads whatever item is there now.

What keeps the fact is what keeps `i < v.len`: a call whose `ensures`
says the length did not shrink, a loop with `fact kept = k.at <
nodes.items.len;` before it, an `if`.

## Naming

- An argument is a path: a local or parameter, then fields. In a field's
  type `self` is the struct that holds the field; in a signature it is a
  parameter name, or `result`, or `result.0`. A read `tree.leaves` gives
  the field's type with `self` replaced by `tree`; a call replaces the
  callee's parameter names by the paths of the arguments; `let x = f()`
  replaces `result` by `x`.
- A path means what it meant where it is written, and travels with the
  type. `Vec<Id<T, In: self.pool.all>>` in a method of `Keys` names that
  method's `self` even as the `T` of `Vec`'s own members, whose `self` is
  the vector: only the declaring function's call or body renames it.
- A name is one value. Declaring a name again, leaving its scope,
  assigning the whole local (`nodes = Arena::new()`), moving it to
  another local, or lending the local `&mut` to a function that sees it
  only as a type parameter (`swap`, `replace`) makes every type that
  named it a different type from then on. Inside a loop, replacing a
  local declared outside the loop that a type names is refused.
- A write through a field, an item or a reference puts other contents in
  the same collection. Its keys keep their type, and what was known of
  its length ends there as after any write.

## Keys that are stored

A key beside its collection in a struct: the struct states the fact. It
is proven again after each statement that writes either field, with no
text at the write: a `push` keeps it, a bare `pop` is refused, a `pop`
under `if self.nodes.items.len > self.root.at + 1` is accepted.

```evg
type Tree = struct {
    nodes: Arena<Node<Home: self.nodes>>;
    root: Id<Node<Home: self.nodes>, In: self.nodes>;
} where {
    fact rooted = self.root.at < self.nodes.items.len;
};

method& top() -> usize { self.nodes[self.root].weight }
```

Keys in a `Vec`, or in the collection's own items (`Node.parent`): read
with `try_index`. The fact wanted is on the holder,

```evg
fact inside = forall(i: Integer) where 0 <= i && i < self.leaves.len { (self.leaves.data[i] as Id<Node, In: self.nodes>).at < self.nodes.items.len };
```

and the prover cannot hold it yet: a `forall` over a `Vec`'s items reads
only numbers, and ends at any call, also a `push` to the other
collection. When item facts survive a call (branch `values-move`) this
fact is kept by every `push` for nothing, because the length only grew,
and proven again where something pops.

`tests/tied_stored.evg`, `tests/tied_ids.evg`, `tests/arena.evg` verify;
`tests/reject/tied_*.evg` and `arena_*.evg` are the attacks.

## What the prover sees

The type checker keeps two keys of different values apart. The prover
reasons about the erased program: `Id<T, In: self.nodes>` as a field,
`Id<T, In: tree.nodes>` where a caller reads it and `Id<T, In: pool>` in a
callee's contract are one type to it, with one fact and one tag
(`Evaluator::erased`). It must be so: when each spelling was a type of its
own, `update tree.root.fact { … read(&tree) … }` was accepted, because the
struct being updated and the field `read` would reach had different types,
and `ensures typeof(result) != Key<In: self>` was provable of a `Key`.
Nothing is lost, because nothing can read an ideal parameter:

- a fact, a `where` or an `ensures` that reads one is refused (a
  refinement's `where` is read only where a value takes the type, below),
  and so is
  comparing or indexing one at compile time, or comparing two types that
  differ only in one;
- a union written with two members that differ only in one is refused. A
  `pattern` may carry both, as `Result<Id<A, In: a>, Id<B, In: b>>` does;
  there the tag of a member is its erased type and how many such members
  stand before it, so a payload of one is never read as the other
  (`Evaluator::rank`), and that union is never widened or reordered.

`tests/tied_erased.evg`, and `tests/reject/tied_update_*.evg`,
`tied_tag_*`, `tied_union_*`, `tied_result_*`.

## A refinement over a named value

A refinement's `where` may read an ideal parameter. It stays erased:
the `where` is not a fact of the type, which the prover would share
across every value named. It is proven where a value takes the type,
with the path the type names put in for the parameter, and known there
as any fact is, until the path is written:

```evg
type Square<Other: ideal u64> = u64 where self == Other * Other;

fn square(n: u64, v: u64) -> Square<Other: n> where v == n * n { Square<Other: n>(v) }
fn root(n: u64, of: Square<Other: n>) -> u64 ensures result * result == of.into_u64() { n }

let s = square(k, 144);       // s: Square<Other: k>, and s.into_u64() == k * k
root(k, s)                    // proven: the caller shows the `where`, `root` assumes it
Square<Other: k>(145)         // refused: cannot prove the `where` of `Square<Other: k>`
bump(&mut k); root(k, s)      // refused: `k` was written by the call to `bump`
k = 13; root(k, s)            // refused: the two name different values
```

- `Square<Other: k>(v)` and a literal prove it; a parameter of the type
  is a `where` of its function and a result an `ensures`, so a caller
  proves what the callee assumes and the reverse.
- A path through a reference reads what it points at.
- A by-value `Copy` parameter that the result's `where` reads passes the
  argument's path into the result, so `square(k, 144)` is a
  `Square<Other: k>`. Any other by-value parameter still makes the
  result name a value nobody can name, as above.
- The value read is the one the path holds where the type is taken: a
  later write to it ends the fact and changes nothing about the value.
- Reading the parameter outside the `where`, a struct `fact` that reads
  it, and a `where` behind a reference, in a `Vec` or a field, give
  nothing: the first two are refused, the rest prove and know nothing.

`tests/ideal_refinement.evg`, and the attacks `tests/reject/ideal_refinement_lent.evg` and the other `ideal_refinement_*` rejects.

## Not built

`actual(In)`; the name before `:` in an argument is not compared with
the parameter's name, and the value named is not checked against the
bound's type or to exist (such a key type is one no function accepts); a
function whose signature names its own parameters cannot be used as a
value; no cast between two key types.

## The compiler's own use

The borrow checker's areas are an `Arena`, and every area id it holds is
an `Id<Area<Home: self.all>, In: self.all>`. Its ids live in vectors and in the areas
themselves, so it reads them with `try_index`: 155 run-time tests, where
take5 has 159 on plain numbers. What it gains is that an area id is not
a loan number or a slot.

## Cost

Instructions executed, counted with `perf_event_open`, take5 at
`9e9024f6`.

- Compiling the compiler with itself: 5,664M on take5, 6,055M here
  (+6.9%). That is how much longer every build of the compiler takes.
- Of that, 5,664M to 5,747M (+1.5%) is the 585 lines the feature adds to
  the compiler, and 5,747M to 6,055M (+5.4%) is compiling the borrow
  checker written with keys: each read of a field whose type names a
  value makes that type again with the holder's path in it.
- The same source through both compilers, take5's compiler source:
  5,664M and 5,691M (+0.5%). That is what a program that uses no key
  pays. With the borrow checker left as take5 has it, 5,642M: so the
  borrow checker with keys runs 49M slower (0.9% of a build).
- Hello world: 68.2M and 68.4M. Days 8, 9 and 10: 179.3M and 179.2M,
  213.2M and 211.1M, 168.2M and 167.9M.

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

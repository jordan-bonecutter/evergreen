# Allocators

A collection takes its allocator as a type parameter, last and defaulted:
`Vec<T>` is `Vec<T, Global>`.

## What README3 says

```evg
opaque type Vec<A, T> = struct {
    alloc: A;
    cap: usize;
    len: usize;
    data: Null | unique(array_head(type: T | shape(T), n: ideal self.cap), allocator: ideal self.alloc);
}

impl<A=Global, T> Vec<A, T> {
    fn new() -> Self { Self{ alloc: Global::new(), cap: 0, len: 0, data: Null::of<T>() } }

    method& resize() where self.len == self.cap modifies self.alloc, ... {
        if self.cap == 0 {
            self.data = self.alloc.make_array::<ideal T>(&self.cap, Self::CAP_INIT);
        } else {
            // allocator has some smartness to it.
            // it handles ideal references. ideal references can only be
            // used if they are actualized by the exact instance they refernce
            // which is why we need to pass it in here.
            self.alloc.try_resize(&self.data, &self.cap, self.cap * Self::CAP_GROW).or_panic();
        }
    }
}

impl<T> Drop for Vec<T> { method drop() { ...; alloc.free(data); } }

type Rc<A, T> = struct { alloc: A; payload: shared(*T, allocator: ideal self.alloc); }
```

and under "Standard library": "`std::alloc` holds the `Allocator` trait and
`Global`, a size-class allocator over the raw primitives in `std::mem` and
the per-target system layer `std::sys`", "the allocator's `try_resize`
promises only that elements keep their value ... and that the head is
longer".

Jordan's ruling since: the defaulted parameter goes last, `Vec<T, A = Global>`.

## The trait

`std/alloc.evg`:

```evg
trait Allocator {
    mut method& allocate(bytes: usize) -> owned(array_head(u8 | (), n: ideal bytes));
    mut method& regrow(old: owned(array_head(u8 | (), n: ideal held)), held: usize, wanted: usize) -> owned(array_head(u8 | (), n: ideal wanted)) where held <= wanted;
    mut method& release(memory: owned(array_head(u8 | (), n: ideal bytes)), bytes: usize);
}

type Global = struct {
};
```

- `allocate` gives `bytes` uninitialised bytes, aligned to 16. The type says
  how many, so the caller knows the length without an `ensures`.
- `regrow` gives `wanted` bytes whose first `held` are the old block's. The
  caller proves `held <= wanted`, and that `old` is `held` bytes: the length
  is in its type, so a wrong one is a compile error.
- `release` takes a block back. The caller proves its size the same way.

It works in bytes, so the trait has no generic method. `resize(T, A)` and
`free(T, A)` in `std/alloc.evg` are the typed layer `Vec` calls: they were
`by {trustme}` before and still are, now reaching memory through `A`.

**Failure is a panic.** `allocate` and `regrow` never return without the
memory; `Global` prints `out of memory` and exits, as it did. README3 has
`try_resize(...).or_panic()`, a `Result` the collection unwraps. A `Result`
here would put a test after every allocation in every `Vec<T>` to reach the
same exit, and `Global` could not keep its machine code. A collection that
wants to survive exhaustion needs `try_` methods on the whole chain
(`try_push`, `try_reserve`); when those are wanted, `try_allocate` joins the
trait with this `allocate` as its default.

**`Global` is zero-sized**, so `Vec<T>` is three words and `Global {}` costs
nothing to make or pass. `std::alloc::allocate`, `release`, `make` and
`unmake` are still there.

## Holding the allocator

By value, in a field: `alloc: A`, last, so the other fields keep their
offsets. `Vec<T, A>::new_in(alloc)` and `with_capacity_in(capacity, alloc)`
take it. `new`, `with_capacity` and `filled` make a `Global {}`, so they
exist only for `Vec<T>`; they are `const` members, checked for the type that
uses them, which is what README3's `impl<A=Global, T>` with `alloc:
Global::new()` in `new` amounts to. `take` and `copy` need a second
allocator and so an `A` that is `Copy`; they are `const` members too.

An allocator with state is held one of two ways:

- **in the collection**: `Vec<u64, Tally>` is five words when `Tally` is two
  (`tests/allocator.evg`), and `items.alloc.blocks` reads its state;
- **as a handle**: a `Copy` struct that holds a `&const` to the state, as
  `BumpRef` does. Many collections share one arena this way. `Vec<T, &Bump>`
  itself cannot be written: an `impl` names a type, not a reference to one.

## Bump

`std/bump.evg`, `std/bump_ref.evg`:

```evg
let arena = Bump::new();
let lines = Vec<Vec<u8, BumpRef>, BumpRef>::new_in(arena.allocator());
```

`allocate` moves a cursor through a chunk and takes a larger chunk from
`Global` when one is full. `regrow` extends the newest block where it lies.
`release` does nothing. Dropping the `Bump` gives every chunk back.

The `Bump` holds one word, the address of its cursor, limit and chunk list.
They are not fields: they change behind a `&const Bump`, and a field would
let a proof assume they do not.

The borrow checker refuses a collection that is given back by the function
that owns its arena, stored through an argument, or grown after the arena is
moved (`tests/reject/bump_vec_returned`, `bump_vec_kept`,
`bump_vec_outlives_arena`).

On `examples/allocators` (2,000,000 short vectors, 20,000 alive at a time):
996M instructions, 375M cycles and 86 ms in `Global`; 867M, 310M and 71 ms
with one `Bump` per 20,000.

## Cost

Against `take5` at f8d2a10, in millions of instructions:

| | before | after |
|---|---:|---:|
| the compiler compiling itself | 6,800 | 6,822 |
| this compiler on the old compiler's source | 6,800 | 6,760 |
| compile day 01 / 05 / 08 / 09 / 12 | 148.2 / 212.3 / 238.8 / 263.6 / 279.7 | 149.4 / 213.7 / 241.1 / 265.7 / 282.4 |
| run day 01 / 05 / 08 / 09 / 12 | 1.5 / 1.8 / 140.8 / 69.3 / 3.7 | 1.5 / 1.8 / 140.8 / 68.3 / 3.7 |

A day's executable is about 1% smaller, not the same bytes: `release` is
`#[no_inline]`, because the three thin methods of `Global` hid its callers
from the inliner's count and it was copied into every `resize`. Compiling a
day costs 0.7% to 1.0% more: 0.3% is default arguments in the evaluator and
the rest is the longer `std/vec.evg` and `VecIter<T, A>`.

`Vec<T>` is still verified once. A generic that calls a bound's member used
to be verified again for every type, which would have been every `push`.
Now a call that hands the member only its receiver does not count
(`doc/ARCHITECTURE.md`), and that also spares generics over `Call` whose
arguments hold no references.

## What take5 lacks

**1. A pointer does not know its allocator.** README3 writes
`unique(..., allocator: ideal self.alloc)`: the pointer's type names the
allocator instance it came from, so only that instance can free it and it
cannot be used once that instance is gone. take5 has ideal references to a
parameter (`n: ideal bytes`) and to a field of `self` as an array length, and
no allocator on a pointer type. `owned(array_head(u8 | ()))` is the same type
whoever made it. So two things are not checked:

- *origin.* `release` cannot ask that the block came from `self`. `Vec` keeps
  them together only by never separating `data` from `alloc`; its fields are
  open, so other code can. `Global` has one instance and `BumpRef::release`
  does nothing, so neither can be hurt by a block of the right size from
  elsewhere, but a pool with a free list per instance could.
- *lifetime.* A block from an arena is an `owned` pointer, not a borrow of
  the arena. These compile today and read freed memory:

  ```evg
  let arena = Bump::new();
  let items = Vec<u8, BumpRef>::new_in(arena.allocator());
  items.push(1);
  consume(arena);
  print("{items[0]}\n");
  ```

  ```evg
  let names = Vec<String, BumpRef>::new_in(arena.allocator());
  names.push("{1}");
  consume(arena);
  ```

  The first reads through `data` without touching `alloc`; the second drops
  its `String`s out of memory the arena has given back. The checker asks that
  a reference be alive only where a callee follows it.

Both are behind the `by {trustme}` of `Bump::take` and `Bump::stretch`, whose
real `where`, "this block dies before the arena and goes back to it", cannot
be written.

**2. A `drop` cannot use the references its value holds.** So an allocator
whose `release` must reach its state through a reference cannot back a
collection at all (`tests/reject/allocator_drop_uses_reference`). `BumpRef`
passes only because its `release` is empty.

**3. No `impl` for a reference type**, hence `BumpRef`.

**4. A `where` cannot say `A == Global`**, hence the `const` constructors,
which are verified for each type instead of once.

## Questions

1. **The allocator on the pointer type.** Recommended: build README3's
   `allocator: ideal self.alloc` for `owned` (take5 now parses an ideal
   generic argument that names a field, `Id<Node, Store: self.nodes>`, and
   does not check it yet; this is the same tie), with two rules: a value whose
   pointer names `self.alloc` is used and dropped only while what `alloc`
   lends is alive, and `release` takes only a pointer that names its
   receiver. That closes both holes above and lifts 2 for such types. Until
   then `Bump` is sound only when the arena outlives what it holds, which the
   checker enforces for returns, stores and growth, and not for reads and
   drops after the arena is moved.

   A smaller rule that closes most of it: a value with a `drop` that holds
   references is dropped while they are alive, as Rust has it. It refuses the
   two programs above at the closing brace, and still lets a read slip in
   before a `forget`.

   The alternative with no compiler work is a counted arena (`shared`, as
   `Rc`): nothing outlives it, and nothing is refused at compile time.

2. **`Vec<T, &Bump>`.** Recommended: let `&const X` and `&mut X` satisfy a
   bound that `X` implements, calling through the reference, and drop
   `BumpRef`.

3. **Failure.** Panic, as above, with `try_allocate` when a `try_push` is
   wanted. Say if README3's `Result` should be the only form.

4. **`impl<T, A = Global>`.** The default is written on the type, and an
   `impl` that repeats it is refused, because the `impl` holds members for
   every `A`. Say if an `impl` with a default should instead mean "members
   for `A = Global` only", which would replace the `const` constructors.

## Not migrated

`String` (the compiler makes it for string literals and every `format`
takes `&mut String`; a `String<A = Global>` would go by its bare name, which
the seed would have to learn too), `HashMap(K, V)`
and `Rc(T)` (still `ideal fn` templates, which cannot default a parameter;
`HashMap` also needs `A: Copy` for its three vectors and `Rc` the allocator
on `shared`), `Grid`, `BufReader`, `BufWriter`, `std::iter`'s collectors,
`std::search::partition_point` and so `Vec::binary_search`, which take a
`Vec(T)`. `sort` uses a `Global` scratch vector whatever the allocator.

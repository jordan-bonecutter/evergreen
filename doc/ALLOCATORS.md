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
exist only for `Vec<T>`: `Vec<u8, Tally>::new()` is refused at that line
(`tests/reject/allocator_new_is_global`). They are `const` members, which is
what README3's `impl<A=Global, T>` with `alloc: Global::new()` in `new`
amounts to; `new` and `with_capacity` are the generic functions `empty<T>`
and `reserved<T>`, verified once. `take` and `copy` need a second allocator
and so an `A` that is `Copy`; they are `const` members too.

An allocator with state is held one of two ways:

- **in the collection**: `Vec<u64, Tally>` is five words when `Tally` is two
  (`tests/allocator.evg`), and `items.alloc.blocks` reads its state;
- **as a handle**: a `Copy` struct that holds a `&const` to the state, so
  many collections share it. No such allocator is in `std` yet (see "Not
  built: arenas"). `Vec<T, &Arena>` itself cannot be written: an `impl`
  names a type, not a reference to one.

## Cost

Against `take5` at 6990c1e, in millions of instructions:

| | before | after |
|---|---:|---:|
| the compiler compiling itself | 6,921.5 | 6,927.0 |
| compile day 01 / 05 / 08 / 09 / 12 | 148.2 / 212.4 / 238.9 / 263.7 / 279.8 | 149.6 / 214.3 / 240.9 / 265.5 / 282.0 |
| run day 01 / 05 / 08 / 09 / 12 | 1.5 / 1.8 / 140.8 / 69.3 / 3.7 | 1.5 / 1.8 / 140.8 / 68.3 / 3.7 |

A program with no default pays nothing measurable for them: this compiler
built against take5's `std` compiles take5's days in 148.3 / 212.5 / 239.0 /
263.8 / 280.0 and take5's compiler in 6,923.1.

The 0.7% to 0.9% a day costs is `Vec<T, A>` itself, by phase for day 12:

| | before | after |
|---|---:|---:|
| lowering and the borrow check | 59.3 | 60.9 |
| verifying | 107.6 | 108.7 |
| everything after | 112.9 | 112.4 |

- Lowering grows with the number of `Vec` types: each has one more
  parameter and field, and reaches memory through `Global`'s methods.
- Verifying grows by ten routines, once per program: the three members of
  `impl Allocator for Global` and the proof that each keeps the trait's
  contract, `empty`, `reserved`, and the two `_in` constructors.
- The back end does less: a day's executable is about 1% smaller, not the
  same bytes. `release` is `#[no_inline]`, because the thin methods of
  `Global` hid its callers from the inliner's count and it was copied into
  every `resize`. The compiler is itself 0.7% faster for it.

`Vec<T>` is still verified once: `self.alloc.allocate(bytes)` is a sealed
call to a bound's member (`doc/ARCHITECTURE.md`).

## What take5 lacks

**1. A pointer does not know its allocator.** README3 writes
`unique(..., allocator: ideal self.alloc)`: the pointer's type names the
allocator instance it came from, so only that instance can free it and it
cannot be used once that instance is gone. take5 has no allocator on a
pointer type: `owned(array_head(u8 | ()))` is the same type whoever made it.
So `release` cannot ask that the block came from `self`. `Vec` keeps them
together only by never separating `data` from `alloc`; its fields are open,
so other code can. `Global` has one instance, so it cannot be hurt by a
block of the right size from elsewhere; a pool with a free list per instance
could.

**2. A `drop` cannot use the references its value holds.** So an allocator
whose `release` must reach its state through a reference cannot back a
collection (`tests/reject/allocator_drop_uses_reference`).

**3. No `impl` for a reference type**, so a shared allocator needs a handle
struct.

**4. An `impl` cannot hold members for `A = Global` only**, hence the `const`
constructors and the `ideal fn` in `std/vec.evg` that refuses them for
another allocator.

## Not built: arenas

A bump arena was written and is not here: branch `allocator` has `std/bump.evg`
(`Bump`, and `BumpRef`, a `Copy` handle holding `&const Bump` whose `release`
does nothing) with a benchmark of 2,000,000 short vectors, 20,000 alive at a
time: 996M instructions and 86 ms in `Global`, 867M and 71 ms with one
`Bump` per 20,000.

It is unsound. A block from an arena is an `owned` pointer, not a borrow of
the arena, and the checker asks that a reference be alive only where a
callee follows it. Returning the vector, storing it through an argument and
growing it after the arena moved are refused; these compile and read freed
memory:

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
its `String`s out of memory the arena has given back. The `where` that
`Bump::allocate` would need, "this block dies before the arena", cannot be
written, so a `trustme` there covers nothing.

## Questions

1. **The allocator on the pointer type.** Recommended: build README3's
   `allocator: ideal self.alloc` for `owned` (take5 parses an ideal generic
   argument that names a field, `Id<Node, Store: self.nodes>`, and does not
   check it yet; this is the same tie), with two rules: a value whose pointer
   names `self.alloc` is used and dropped only while what `alloc` lends is
   alive, and `release` takes only a pointer that names its receiver. That
   makes an arena sound and lifts 2 for such types.

   A smaller rule: a value with a `drop` that holds references is dropped
   while they are alive, as Rust has it. It refuses the two programs above at
   the closing brace, and still lets a read slip in before a `forget`.

   With no compiler work: a counted arena (`shared`, as `Rc`). Nothing
   outlives it, and nothing is refused at compile time.

2. **`Vec<T, &Arena>`.** Recommended: let `&const X` and `&mut X` satisfy a
   bound that `X` implements, calling through the reference.

3. **Failure.** Panic, as above, with `try_allocate` when a `try_push` is
   wanted. Say if README3's `Result` should be the only form.

4. **`impl<T, A = Global>`.** The default is written on the type, and an
   `impl` that repeats it is refused, because the `impl` holds members for
   every `A`. README3 writes `impl<A=Global, T> Vec<A, T>` around `new`. Say
   if an `impl` with a default should mean "members for `A = Global` only",
   which would replace the `const` constructors.

5. **A bare name.** `Label<T = u8>` is written `Label<>` or `Label<u8>`;
   `Label` alone is not a type. Branch `allocator` has the rule that a
   generic whose parameters all have defaults goes by its bare name. No
   README shows that spelling, so it waits.

## Not migrated

`String` (the compiler makes it for string literals and every `format`
takes `&mut String`; a `String<A = Global>` would be written `String<>`
wherever it is named), `HashMap(K, V)`
and `Rc(T)` (still `ideal fn` templates, which cannot default a parameter;
`HashMap` also needs `A: Copy` for its three vectors and `Rc` the allocator
on `shared`), `Grid`, `BufReader`, `BufWriter`, `std::iter`'s collectors,
`sort_by_key`, whose radix sort swaps the vector with its scratch. `sort`
works in any allocator with a `Global` scratch vector: a scratch `Vec<T, A>`
needs a second `A`, so `A: Copy`, and scratch memory taken straight from
`items.alloc` needs a new `trustme` to call its bytes `T | ()`.

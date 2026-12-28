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

`std/alloc/alloc.evg`:

```evg
trait Allocator {
    mut method& try_allocate(bytes: usize) -> Result<Block, OutOfMemory> ensures result is Ok => (result as Ok).bytes == bytes;
    mut method& try_resize(old: Block, wanted: usize) -> Result<Block, NotResized> where old.bytes <= wanted ensures result is Ok => (result as Ok).bytes == wanted;
    mut method& free(old: Block);
}

type Global = struct {
};
```

A `Block` (`std/alloc/blocks.evg`) is a pointer and the number of bytes behind it,
and the type ties them: `data: owned(array_head(u8 | shape(u8), n: ideal
self.bytes))`. It has no `drop`, so a block that is not passed on is refused
(`tests/reject/allocator_block_dropped`).

- `try_allocate` gives a block of `bytes` uninitialised bytes, aligned to
  16, or `OutOfMemory`, which holds nothing.
- `try_resize` takes the old block and gives one of `wanted` bytes whose
  first `old.bytes` are the old block's, or `NotResized`, which holds the
  old block, so a failure loses nothing. The block goes in and out by value:
  a `&mut Block` would be an argument the call is not sealed for, and `Vec`
  would be verified for each type again.
- `free` takes a block back.

It works in bytes, so the trait has no generic method. `try_resize(T, A)`,
`resize(T, A)` and `free<T, A>` in `std/alloc/alloc.evg` are the typed layer
`Vec` calls. `free` and `Box` are proven casts of owned memory
(`doc/LOGIC.md`, "Owned memory"); `try_resize` is `by {trustme}` and gives
`OutOfMemory` back with the old storage restored, and `resize` is the checked
edge that calls it and ends in `out of memory`.

Every allocating constructor is such a pair: the plain one (`Box::new`,
`Vec::with_capacity`, `Vec::filled`, `HashMap::new`, ...) ends in `out of
memory`, and its `try_` sibling returns a `Result<_, OutOfMemory>` and never
reaches `out_of_memory`, so one implementation exists and the panic is at the
edge. A size past a `usize` is the same `OutOfMemory`.

## What is trusted

`Global`'s two methods are ordinary checked code. `std/heap/` holds what they
work on: a `Class` (which list, and how many 16-byte units its blocks have,
with the fact that the units are 1 doubled `index` times), a `Slab` (an owned
run of whole units), a `Shelf` (one list: `Null` or an owned run whose first
word is the next `Shelf`, of the same units) and `Fresh` (the numbers of the
never-used memory, cut from its end). Five functions are `by {trustme}`, one
claim each; the two that touch `storage` live in `std/heap/storage.evg`, and
`carve`, `take` and `put` are checked code on top of them:

- `swapped_shelf(class, shelf)`: word `SHELVES + class.index` of `storage` is
  that class's `Shelf`; it stores `shelf` (whose units its `where` says are the
  class's) and hands back the one that was there, of the same units. Values in,
  values out, so no caller holds a reference into `storage` and nothing can
  come back in. On x86_64-linux each thread has its own `storage` (read through
  `FS`), so no lock is needed; `std::thread::both` moves a finished thread's
  lists into its own.
- `carved(size)`: the first `SHELVES` words of `storage` (as many as `Fresh`
  has) are the `Fresh`, and they start zero; the bytes from `start` to
  `start + room` came from `reserve` and nobody owns them, so the `size` that
  `Fresh::cut` takes off their end are an owned run. `refill` and `cut` are
  checked; what `Fresh::chunk` writes (`reserve`'s answer) is part of this
  claim. It cannot hand out the `Fresh` itself: its fields are numbers anyone
  may write.
- `handed`, `returned`: a block handed out for `bytes` is as long as the
  smallest class that holds `bytes`. `handed` lets the caller see `bytes` of
  it and `returned` takes the whole back.
- `asked`: a block's `bytes` are no more than `LARGEST`, as no memory is.

A file cannot keep a function to itself, so any program may call these; each
is sound for every argument its types allow. That is why nothing cuts an
owner at a chosen place: `returned` is true only while every owned run is a
whole class. A `split(run, k)` in one program, freed in halves, had `Global`
hand out memory that was still owned.

- `try_resize(T, A)`: the first `capacity` items are what they were after
  `Allocator::try_resize` moved their bytes. The casts either side are the
  proven ones, and they leave every item `()`; nothing in the logic says that
  bytes moved by an allocator are still the `T`s they were, and the trait's
  contract does not say `try_resize` keeps them.

Nothing is trusted about spare room. `Vec`'s fact says the items below `len`
hold a `T` and, where a `T` needs a drop, that the rest hold none. `clear` and
`truncate` of items that need no drop set the length; items that need one are
popped, and each pop leaves a `shape(T)`. `push` stores into item `len`, and a store through a reference
proves the place holds nothing that needs a drop (`doc/BASICS.md`), which the
fact gives.

`Global::try_resize` is checked: it allocates, moves `old.bytes` bytes with
`machine::memory::move_bytes`, whose parameters name that length for both
blocks, and frees the old block.

**Failure is a `Result`**, as README3 has it. `Vec` does not survive it:
`resize(T, A)` tests the result and ends in `out_of_memory()`, the same
message and exit status for every allocator (`examples/out_of_memory`).
`Result::or_panic()` is there for other callers. `try_push` and
`try_reserve` are not built.

**`Global` is zero-sized**, so `Vec<T>` is three words and `Global {}` costs
nothing to make or pass. There is no other way to get memory: the trait's
three methods are the whole interface, and `Box` holds one value.

**Chunks grow.** `Fresh` asks `reserve` for a chunk when the one it cuts
from is too short, and counts in `reserved` what it has had, up to `CHUNK`
(64MB; the fact `counted`). A heap's first chunk is `FIRST` (64KB), its
second `STEP` (2MB), and each after that is as large as all it has reserved
so far, in whole `STEP`s, until it is `CHUNK`; a request larger than the next
chunk gets one of its own size. On x86_64-pc and wasm reserving takes real
memory, so a thread that allocates a little costs 64KB rather than 64MB. On
Linux the jump to 2MB keeps the later chunks the size of a huge page: a heap
that grew 64KB at a time would fault every 4KB instead. `tests/heap_growth`
shows the sizes.

### What would remove the last claim

`handed` and `returned` are trusted because an owner's type says how many
bytes are used and not how many it owns: 20 bytes come in a block of 32, and
no type of `Vec` or `Box` mentions the other 12. A proposition `room(p)`
beside `share_count(p)`, the bytes behind an owner, would say it: a cast of
owned memory proves that the new type fits in the room and keeps the room, a
moved pointer keeps it, and `Block`, `Vec`, `Box` and `Leaked` each state
`room(self.data)` in a fact. With it an owner could also be cut in two, and
joined again. It was tried (about 50 lines of compiler, small cases proven)
and not built: it is new syntax for one file's bookkeeping. Threads with a
heap each, or arenas, may bring it back.

## Box

`Box<T, A>` (`std/mem/box.evg`) owns one `T` in a block of `size_of(T)` bytes
from its `alloc: A`. `Box<T>::new(value)` and `Box<T, A>::new_in(value,
alloc)` make one, `get()` lends the `T` in its three forms, and `unbox()`
gives the `T` back and frees the block. Its `drop` drops the `T`, then frees
the block. Its field is `data: owned(T) | ()` with `fact full = typeof(self.data)
== owned(T)`: `unbox` moves the member out with `as`, so the `drop` it
wrote does not run again, and `alloc` drops on its own. No `trustme`.
`Box<T>::leak()` gives up the `owned(T)` and `Box<T>::adopt(kept)` takes
one back, as `Vec`'s do; `Rc` and Android's activity instance use them.

## Holding the allocator

By value, in a field: `alloc: A`, last, so the other fields keep their
offsets. `Vec<T, A>::new_in(alloc)` and `with_capacity_in(capacity, alloc)`
take it. `new`, `with_capacity`, `filled`, `take`, `clone` and `sort_by_key`
make a `Global {}`, so they are in `impl<T> Vec<T>`, which is `impl<T>
Vec<T, Global>`, and exist only for `Vec<T>`: `Vec<u8, Tally>::new()` is
refused at that line (`tests/reject/allocator_new_is_global`). README3
writes `impl<A=Global, T>` around `new`; a default in an `impl` header is
refused, it goes on the type.

An allocator with state is held one of two ways:

- **in the collection**: `Vec<u64, Tally>` is five words when `Tally` is two
  (`tests/allocator.evg`), and `items.alloc.blocks` reads its state;
- **as a handle**: a `Copy` struct that holds a `&const` to the state, so
  many collections share it. No such allocator is in `std` yet (see "Not
  built: arenas"). `Vec<T, &Arena>` itself cannot be written: an `impl`
  names a type, not a reference to one.

## Cost

`Vec<T, A>` against the `Vec<T>` before it (take5 at 6990c1e, millions of
instructions): the compiler compiling itself 6,921.5 to 6,927.0, and
compiling day 01 / 05 / 08 / 09 / 12 of `aoc/2025` 0.7% to 0.9% more. A
program with no default pays nothing measurable for them. What a day pays
is, for day 12, 1.6 more in lowering and the borrow check (each `Vec` type
has one more parameter and field, and reaches memory through `Global`'s
methods), 1.1 more in verifying (`impl Allocator for Global` and the proof
that it keeps the trait's contract, once per program) and 0.5 less after:
`Global::free` is `#[no_inline]`, because the thin methods of `Global` hid its
callers from the inliner's count and it was copied into every `resize`.

`impl<T> Vec<T>` against the `const` members and `ideal fn` it replaced
(take5 at 032732a):

| | before | after |
|---|---:|---:|
| compile day 01 / 04 / 05 / 08 / 09 / 12 | 141.6 / 148.4 / 203.1 / 229.9 / 262.9 / 269.0 | 142.2 / 148.3 / 203.0 / 229.9 / 262.5 / 268.8 |
| the compiler compiling itself | 6,796.9 | 6,852.3 |

The days run the same instructions. Day 01 pays for the second abstract
instance of `Vec`; the others gain more from `Grid` and `Vec`'s constructors
being verified once. The compiler's own 0.8% is its new source.

The bare name and `String<A = Global>` after it, against the line above:

| | `impl<T> Vec<T>` | bare names | `String<A>` |
|---|---:|---:|---:|
| compile day 01 / 05 / 08 / 09 / 12 | 142.2 / 203.0 / 229.9 / 262.5 / 268.8 | 142.3 / 203.2 / 230.0 / 262.7 / 269.0 | 146.7 / 207.2 / 234.1 / 267.2 / 273.0 |
| the compiler compiling itself | 6,852.3 | 6,866.6 | 6,870.9 |

The days run the same instructions throughout. A generic `String` costs
every program 4.2 to 4.7: it is lowered and verified in an abstract
instance, in the instance of `impl String`, and lowered again as
`String<Global>`, with a `Vec<u8, A>` under each (for day 01, 1.3 more
before lowering, 1.1 in lowering and 1.8 in verifying).

The `try_` trait and `String<A>` together, with the rule that a library
generic's member is checked abstractly only once it is called
(`doc/ARCHITECTURE.md`), against take5 at 24e419b8:

| | before | after |
|---|---:|---:|
| compile day 01 / 02 / 03 / 04 | 139.4 / 194.0 / 130.6 / 144.6 | 123.5 / 195.0 / 114.6 / 133.4 |
| compile day 05 / 06 / 07 / 08 | 200.5 / 153.4 / 136.9 / 225.7 | 190.3 / 142.5 / 125.0 / 215.9 |
| compile day 09 / 10 / 11 / 12 | 257.1 / 216.8 / 169.5 / 264.4 | 261.2 / 207.9 / 159.8 / 255.8 |
| the compiler compiling itself | 7,002.6 | 7,066.0 |

Of the compiler's 63.4, 9.1 is it running slower (its own allocations come
back as a `Result`) and the rest is its larger source, `--library` included.

The rule alone takes day 01 to 119.7 and day 12 to 248.7. On top of it, for
day 01 / day 12:

- the `try_` trait costs 2.8 / 4.1: 1.8 / 2.4 in lowering and the borrow
  check (`Result<Block, _>` at two types, `Block`, and a test after each
  allocation), 0.2 in verifying, 0.8 / 1.5 after (larger routines to pass
  over and emit);
- `String<A>` costs 1.5 / 1.3, nearly all before verifying: the instances
  of `String` and of `Vec<u8, A>` under it.

Day 10 runs 0.6% more instructions (82.3 to 82.8): a `Result<Block, _>` is
three words and comes back through memory.

`Vec<T>` is verified once: `self.alloc.try_allocate(bytes)` is a sealed call
to a bound's member (`doc/ARCHITECTURE.md`).

## What take5 lacks

**1. A pointer does not know its allocator.** README3 writes
`unique(..., allocator: ideal self.alloc)`: the pointer's type names the
allocator instance it came from, so only that instance can free it and it
cannot be used once that instance is gone. take5 has no allocator on a
pointer type: `owned(array_head(u8 | shape(u8)))` is the same type whoever made it.
So `free` cannot ask that the block came from `self`. `Vec` keeps them
together only by never separating `data` from `alloc`; its fields are open,
so other code can. `Global` has one instance, so it cannot be hurt by a
block of the right size from elsewhere; a pool with a free list per instance
could.

**2. A `drop` cannot use the references its value holds.** So an allocator
whose `free` must reach its state through a reference cannot back a
collection (`tests/reject/allocator_drop_uses_reference`).

**3. No `impl` for a reference type**, so a shared allocator needs a handle
struct.

**4. An `impl` cannot ask more of a parameter than the type does**, so
`take` and `clone`, which need a second allocator, cannot be given to every
`A: Copy`; they are with `new`, for `Global` only.

## Not built: arenas

A bump arena was written on a branch and not merged: `Bump`, and `BumpRef`, a
`Copy` handle holding `&const Bump` whose `release` does nothing, with a
benchmark of 2,000,000 short vectors, 20,000 alive at a time: 996M
instructions and 86 ms in `Global`, 867M and 71 ms with one `Bump` per 20,000.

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

## Leaking

`Vec<T>::leak()` consumes the vector and returns a `Leaked<T>`
(`std/mem/leaked.evg`): its capacity, length and `owned` items, with the
vector's facts and no `drop`. It is proven: `part()` moves the pointer out
of `data` and writes `()`, zero and zero in one `update` of the three facts,
and the emptied vector's `drop` frees nothing. `Vec<T>::adopt(kept)` is the
struct literal back. A `String`'s owner is `text.bytes.leak()`, and
`Leaked<u8>::as_str()` lends it.

**It depends on the allocator** by where it is written: `leak`, `part` and
`adopt` are in `impl<T> Vec<T>`, so they exist for `Global` only, whose
memory is never given back to the system. `Vec<u8, Scoped>::leak()` is
refused (`tests/reject/leak_is_global`), and so is adopting into another
allocator (`leak_adopted_elsewhere`). Nothing ties an owner to an allocator
that ends: that is "What take5 lacks", 1.

Refused, each with a test in `tests/reject/`: a `str` used after its owner
was adopted (`leak_used_after_adopt`), returned past it
(`leak_outlives_owner`) or kept beside it in a struct (`leak_owner_moved`);
adopting or parting twice (`leak_adopted_twice`, `leak_parted_twice`); an
owner that claims more written items or more room than it has
(`leak_longer_than_written`, `leak_length_written`, `leak_room_forged`).

**A `Leaked` cannot be let go.** It holds an `owned`, so a function that
ends while holding one is refused (`leak_never_released`). It is adopted
again, or held by a function that never returns. The one way to discard it
is `std::mem::forget`, which works only because a store through a reference
to a union drops nothing (board Q54).

**Kept for good: `StaticStr`.** `Global::keep(leaked: Leaked<u8>) ->
StaticStr` is the one `by {trustme}` of leaking: it consumes the owner and
states that the global allocator never frees those bytes. A scoped allocator
has no `keep`. `String::leak()` is `Global::keep(self.bytes.leak())`, proven,
and exists for `String<Global>` only (`static_str_is_global`). A
`StaticStr` (`std/str/static_str.evg`) is a `str`'s two fields with no owner and
no lifetime: it is `Copy`, `as_str()` lends a `str` that borrows nothing, and
it compares, hashes and prints as a `str` does. The compiler's made-up names
use `.leak().as_str()`, because their tables hold literals, slices of the
source and leaked names in one `str` field.

Its fields are open, and a forged one is harmless: a struct literal borrows
what its fields borrow, so `StaticStr { data: text.as_str().data, ... }` is
held to `text` like the `str` it came from. Returning it, storing it through
an argument or using it after `text` moves is refused
(`static_str_forged_returned`, `static_str_forged_stored`,
`static_str_owner_moved`), and so is a longer length
(`static_str_length_forged`). A literal's fields borrow nothing, so a
literal is one. What makes a `StaticStr` outlive everything is that nothing
the checker tracks is behind it, which is also true of a literal `str`.

What `keep` cannot check is that the `Leaked` came from `Global`: an owner
built from another allocator's `Block` is accepted, as `Vec<u8>::adopt` and
a `Vec` written as a struct literal accept it ("What take5 lacks", 1).

`examples/html/docs` needed no leak: its two `main`s hold the `String`s.

## Questions

1. **The allocator on the pointer type.** Recommended: build README3's
   `allocator: ideal self.alloc` for `owned` (take5 parses an ideal generic
   argument that names a field, `Id<Node, Store: self.nodes>`, and does not
   check it yet; this is the same tie), with two rules: a value whose pointer
   names `self.alloc` is used and dropped only while what `alloc` lends is
   alive, and `free` takes only a pointer that names its receiver. That
   makes an arena sound and lifts 2 for such types.

   A smaller rule: a value with a `drop` that holds references is dropped
   while they are alive, as Rust has it. It refuses the two programs above at
   the closing brace, and still lets a read slip in before a `forget`.

   With no compiler work: a counted arena (`shared`, as `Rc`). Nothing
   outlives it, and nothing is refused at compile time.

2. **`Vec<T, &Arena>`.** Recommended: let `&const X` and `&mut X` satisfy a
   bound that `X` implements, calling through the reference.

3. **Failure.** Ruled: README3's `Result`, above.

4. **A bare name.** Ruled: a generic whose parameters all have defaults is
   a type by its bare name (`doc/BASICS.md`).

5. **A trait for some instances.** Ruled and built: `impl<T> Drop for
   Vec<T>`, as README3 writes it, gives `Drop` to the `Global` instances
   only (`doc/BASICS.md`). `Vec` does not use it yet.

6. **A reference that outlives its owner's place** (board Q45). Ruled:
   the caller keeps an owner (`Leaked<T>`), or the bytes are kept for good
   as a `StaticStr` by `Global::keep`, above.

## Not migrated

`Grid<T, A>`, `BufReader<R, A>`, `String<A>` and `BufWriter<W, A>` take an
allocator as `Vec` does; `String` is `String<Global>` by its bare name. Not:

- `HashMap(K, V)`. It is an `ideal fn` because it calls `key.hash()` and
  `==` on a `K` no bound describes; a generic cannot. It also holds three
  vectors, so it needs `A: Copy`, which only an `impl` that asks more than
  the type could say.
- `Rc(T)`. `shared` has no allocator and `Box::leak` and `Box::adopt` are `Global`'s;
  this is question 1.
- `std::iter`'s collectors, and `sort_by_key`, whose radix sort swaps the
  vector with its scratch. `sort` works in any allocator with a `Global`
  scratch vector: a scratch `Vec<T, A>` needs a second `A`, so `A: Copy`,
  and scratch memory taken straight from `items.alloc` needs a new `trustme`
  to call its bytes `T | shape(T)`.
- `take` and `clone` on a `Vec` that is not in `Global`.

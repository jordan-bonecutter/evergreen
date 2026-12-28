<p align="center"><img src="logo.svg" width="160" alt="Evergreen"></p>

# Evergreen

Evergreen is a systems programming language, aimed to finally be a successor to
C and C++. Why have we failed so many times? Let's look at Rust for an example:

## Why Rust Will Never Take Over

Rust is an incredible language, don't get me wrong. But it will never replace
C/++. It is too inflexible. It makes too many assumptions about what good looks
like.

For example, consider references and mutable references. Mutable references are
*always* unique references. This allows the compiler to perform certain 
optimizations, sure. But it prevents the programmer from doing certain things
that should be totally allowed, a la:

```rs
fn vec_stuff(v: &mut Vec<Thing>) {
    let v1 = &mut v[1];
    let v2 = &mut v[2];
    v1.do_thing_with(v2);
}
```

This code is not allowed! There are a couple reasons for it:
- v1 and v2 are of the lifetime of their parent vec. Only 1 mutable reference
  is allowed per lifetime in Rust.
- The real reason is that we want to protect against:

```rs
fn vec_stuff2(v: &mut Vec<Thing>) {
    let v1 = &mut v[1];
    let v2 = &mut v[2];
    v.push(Thing::new());
    v1.do_thing_with(v2);
}
```

This, of course, shouldn't be allowed (at least under some circumstances)
because the push may invalidate v1 and v2. So how do we fix this?

## Evergreen

Today both of those compile the way they should. This is Evergreen:

```evg
fn vec_stuff(v: &mut Vec<Thing>) where v.len >= 3 {
	let v1 = &mut v[1];
	let v2 = &mut v[2];
	v1.add(v2);
}
```

compiles, and putting `v.push(Thing { n: 4 });` between the borrows and the call
does not:

```
main.evg:16:8: `v1` refers to `v`, whose storage has been moved, dropped, reallocated or freed
```

A reference is tied to the storage it points into, not to a lifetime: two
`&mut` into one vector are fine until something may move that storage, and then
the stale one is dead.

The one rule still holds: you may never misinterpret the type of a variable.
Everything else is the compiler proving that.

- **Types carry facts.** A struct states what is true of its fields
  (`where { fact ... }`), a refinement states what is true of its value
  (`type NonZero = usize where self != 0;`), and every function has a `where`
  its callers prove and an `ensures` it proves. The prover checks all of it
  while compiling, and none of it is in the executable.
- **Updates are transitions.** An invariant may break for a moment inside
  `update fact by { ... }`, and at its end the compiler proves the fact again
  from the fact as it held before: the step is what is proven, not the world.
  This is the answer to the question this README used to end on (how do you set
  a payload and its tag when the invariant breaks in between?), and it is how
  `Vec`, `Rc` and `Mutex` are written.
- **Proof stays small.** If more than about a fifth of a program is proof, the
  types are wrong: put the invariant in a small type with a fact instead of
  repeating it.
- **Nothing is taken on faith silently.** Everything is proven, checked at run
  time, or a greppable `by {trustme}` function with a `where` its callers
  prove.

Read `doc/BASICS.md` for the language, `doc/LOGIC.md` for the prover, and
`jordans_super_awesome_code_guide_of_awesomeness.md` for how code here is
written. The website (`web/`, [evergreenlang.net](https://evergreenlang.net))
runs the compiler itself in your browser: a playground, a course, and a
showcase whose every program is live.

## What it looks like

**Indexing with no bounds check.** `Vec` states its storage as facts:

```evg
type Vec<T, A: Allocator = Global> = struct {
	capacity: usize;
	len: usize;
	data: Null | owned(array_head(T | shape(T), n: ideal self.capacity));
	alloc: A;
} where {
	fact length_fits = self.len <= self.capacity;
	fact empty_is_null = self.capacity == 0 <=> typeof(self.data) == Null;
	fact initialized_up_to_length = forall(i: Integer) where 0 <= i && i < self.capacity {
		(i < self.len => typeof(self.data[i]) == T)
			&& (needs_drop(T) && self.len <= i => typeof(self.data[i]) != T)
	};
};
```

so `v[i]` compiles only where `i < v.len` is proven (a loop's range, a `where`,
a `fact`), and is then a plain load. The fields are open: writing `items.len`
directly is allowed, and raising it before the new slot holds a `T` is refused
naming `initialized_up_to_length`. Inside an `update` the same writes compile:

```evg
fn push_within(items: &mut Vec<u64>, value: u64)
	where items.len < items.capacity
	ensures items.len == old(items.len) + 1
{
	update items.initialized_up_to_length by {
		items.len += 1;
		items.data[items.len - 1] = value;
	}
}
```

**`Rc` with no `trustme`.** `std/mem/rc.evg` is ordinary Evergreen. Its one fact,
`count_is_accurate`, ties the stored count to `share_count(self.payload)`, the
handles the compiler sees, and `clone` and `drop` each prove their own step:

```evg
method& clone() -> Self ensures result.payload == self.payload {
	update self.count_is_accurate by {
		if self.payload.count == usize::MAX {
			panic("an Rc cannot be shared more than {usize::MAX} times");
		}
		self.payload.count += 1;
		Self { payload: self.payload }
	}
}
```

`std/sync/mutex.evg` has none either: the lock word is 0 exactly when no thread
holds a consistent view of the data, `lock` and `unlock` are `atomic update`s of
that fact, and reaching the data without the lock does not compile. What it
trusts is the machine's compare-and-swap, store and load, each `by {trustme}`
with the guarantee it states.

**Types are data.** At compile time traits, types and functions are values.
Dynamic traits are library code in `std/ideal/`, not a compiler feature:

```evg
ideal fn vtable(t: type, T: type) -> type {
	let ret = StructBuilder::new();
	let slots: list(fn) = [];
	for m in Method::of(t) {
		ret = ret.add_field(m.name, m.replace(t, T));
		if implements(T, t) {
			slots = slots ++ [member_of(T, m.name)];
		}
	}
	ret.build() impl {
		fn new() -> Self {
			from_functions(Self, slots)
		}
	}
}
```

It reflects the trait's methods, maps each to a field, builds a struct type and
attaches an `impl`, and what it makes is checked like code you wrote. One
`trustme` remains, `forgotten` in `std/ideal/dynamic.evg`, and its doc comment
names the proof that will retire it.

**Linear types.** A type that implements `Close` has no implicit end. Letting
one go out of scope is an error, so the `Result` of closing a file or a socket
is always handled:

```
main.evg:19:22: `socket` is of type `Socket`, which implements `Close`, so it has no implicit end: call `close()` and handle its `Result` before its scope ends, or move it on
```

**Perfect references.** `&T` in a signature is as writable in the result as the
arguments the caller gave, so one `fn longest(a: &String, b: &String) -> &String`
serves readers and writers, and std has no `get`/`get_mut` twins.

**Values that cannot exist.** `examples/esoteric/` is types whose `where` is
mathematics. A literal is judged by the compiler, a value made by a proven
function needs no check, and only a number that arrives at run time gets an
`Option`:

```evg
let twelve = Multiple(3) { value: 12 };
let fifteen = Multiple(3)::times(5);
let read = Multiple(3)::of(n);
```

`Multiple(3) { value: 7 }` does not compile. `Square::of` finds a root by
Newton's method and proves the square through an erased lemma that costs
nothing at run time. `BusyBeaver(steps)` is a type whose `where` is the
definition of a busy beaver number, so naming it runs every Turing machine of
one and two states; `BusyBeaver(5)` is refused with "`is_busy_beaver(5)` is
false".

## Building

The compiler is written in Evergreen. A small Rust seed (`seed/`) compiles it
once; after that it compiles itself:

```sh
cargo build --release --manifest-path seed/Cargo.toml
./seed/target/release/seed compiler/main.evg -o build/stage1
./build/stage1 compiler/bundler -o build/bundler
./build/bundler . build/library.bundle
./build/stage1 compiler/main.evg --bundle build/library.bundle -o build/stage2
./build/stage2 program.evg -o program
```

`tools/install.sh` does the same and installs `evg` and `evergreen-lsp` into
`~/.local/bin` with the standard library carried inside. `./verify.sh` builds
the stages and runs every test, the Advent of Code solutions, the wasm32 tests
and the examples. Targets are x86_64 (Linux, Windows), aarch64 (Android, iOS) and
wasm32 (WASI and the web); the compiler builds itself for wasm32 too, which is
how the website runs it.

# The Basics

Evergreen knows no integers, no booleans and no strings. A machine defines
them in Evergreen code, and the compiler runs that code at compile time.

## Ideal and actual

Ideal code runs in the compiler. Actual code runs in the program.

To facilitate metaprogramming the compiler presents a compile time
environment using ideal types and ideal functions. For instance, the
`Integer` type is an ideal type which never overflows and represents an
exact "ideal" integer: `1 << 400` and `100!` are Integers, and only taking a
machine type asks a value to fit (a result past 2^24 bits is a compile
error, a guard on the compiler's memory, not a limit of the language).
Other ideal types include `Boolean`, `Byte`, `list(T)`, structs, patterns,
types and functions. A string literal is a `list(Byte)`. A list has `list.len`,
`list[i]`, `a ++ b` and `list[from..to]`, the items from `from` up to `to`,
which shares them with the list it is a part of. Ideal values are
immutable and are never borrowed.

An `ideal fn` takes ideal arguments and returns an ideal value, which may be a
type or a function. Calls are memoized, so `Pair(u64)` is the same type
everywhere:

```evg
ideal fn Pair(T: type) -> type {
    struct { first: T; second: T; }
}

ideal fn larger(T: type) -> fn(T, T) -> T {
    fn(a: T, b: T) -> T ensures result >= a && result >= b {
        if a < b { b } else { a }
    }
}
```

The type of a function says what it takes and gives, and a bare `fn` is
refused: `fn(T, T) -> T` for one that runs in the program, `ideal fn(Integer)
-> Integer` for one that runs in the compiler. A function handed to an `ideal
fn`, or given by one, is checked against it: `` `change` of `twice` takes a
`fn(u64) -> u64`, found `half`, a `fn(u64) -> u32` ``. Ideal code that takes a
function of any signature says so with a type parameter told from it, `ideal fn
call<F>(self: Self, callee: F)`, where `F` is the function's own type
(`doc/LAMBDAS.md`). `with_parameter(F, A)`, `with_result(F, R)` and
`parameters_of(F)` make one `fn` type from another and read what it takes
(`tests/fn_types.evg`).

A parameter declared `name` takes an identifier written without quotes, to
name something new: with `ideal fn Single(field: name, T: type) -> type`,
`Single(port, u16)` hands `field` the text `port`. The word written is always
the name itself, never what a local of that name holds, and anything but one
identifier is refused. Inside, it is a `list(Byte)`, which the builders below
take as a field's, variant's or local's name; a name worked out by ideal code
goes to a parameter declared `list(Byte)`. `list((name, type))` takes
`[(width, u32), (height, u32)]`.

An `ideal fn`'s `where` is evaluated at each application, and one that is
false is an error there: `ideal fn Small(T: type) -> type where size_of(T) <= 8`.

A `where`, a fact or a `requires` may call an `ideal fn` on actual values.
Each argument's type says which ideal value it stands for through
`std::ops::lift::Lift` (in the prelude): `type Ideal` and `ideal fn lift(self:
Self) -> Ideal`, whose `ensures` is the correspondence a proposition learns.
A refined type lifts through its base.

| Actual type | `Ideal` | `lift`'s `ensures` |
|---|---|---|
| `u8` ... `u64`, `usize` | `Integer` | `MIN <= result && result <= MAX && result == self` |
| `i8` ... `i64`, `isize` | `Integer` | the same, the sign belonging to the value |
| `bool` | `Boolean` | `result == self` |
| a refined type | its base's | its base's, with its `where` |

The integer and `bool` impls sit beside each machine's operations and say
`by {trustme}`. A float lifts once Q39 decides its exact value, a `&T` never
does (dereference it in the proposition), and a union does not. With every
argument known at compile time the call runs, so `type BusyBeaver = u64
where is_busy_beaver(self);` takes `1` and refuses `2` with "`is_busy_beaver(2)`
is false". Of a value known only where the program runs, the call proves only
what a fact or a `requires` states. A type with no `impl Lift` is refused,
naming the impl to write.

An actual expression that mentions no local variable is evaluated by the
compiler. `if` on such a condition compiles only the branch taken, which is
how a template asks about its type: `if implements(T, Clone) { ... }`,
`if needs_drop(T) { ... }`. `implements(T, Trait)` takes the trait itself, not
its name, and agrees with a bound `T: Trait`; `has_member(T, "name")` asks for
a member that is not a trait's. `shares(T)` asks whether a `T` holds a `shared`
pointer anywhere, behind references and owners too, `copyable(T)` whether
a `T` is `Copy`, and `pointer_free(T)` whether a `T` holds no pointer at all
(`!pointer_free(T) || p` leaves `p` unread when it does, and so does `!pointer_free(T) || a || p`).

Ideal code reads files. `read_file("model.onnx")` is the bytes of a file, a
`list(Byte)`, and `read_dir("weights")` the names in a directory, a
`list(list(Byte))` in byte order, both read while the program is compiled:
`const TABLE: str = read_file("table.txt");` puts a file's text in the binary,
and an `ideal fn` may take a file apart and build types, constants and
functions from what it holds, as `std::ml` does with a model. The path is
text known at compile time, its parts joined by `/`, looked up from the
directory of the source file that makes the call, and it only goes down from
there: an absolute path, a `..` part and a symbolic link that leads outside
that directory are each refused, so a program takes in nothing outside its own
tree and builds the same wherever the tree is. A file of the library the
compiler carries has no directory and may not call them. A program that runs
reads with `std::fs::read_file` and `std::fs::list_directory`; a file that
imports `std::fs::read_file` means that one by the name. What is built from a
file is proven as what was read: the proofs the compiler remembers are keyed
by the program after ideal code has run, so a changed file is a changed
program (`tests/read_files.evg`, and a reject for each refusal).

## Generics and traits

A generic is the same template, written with its parameters in `<>`:

```evg
type Pair<T> = struct { first: T; second: T; };

impl<T> Pair<T> {
    method swapped() -> Pair<T> { Pair<T> { first: self.second, second: self.first } }
    method with<U>(other: U) -> Pair<U> { Pair<U> { first: other, second: other } }
}

fn first<T>(pair: Pair<T>) -> T { pair.first }
```

`Pair<usize>`, `first<usize>(pair)` and `pair.with<u8>(1)` apply them; type
arguments are always written. An `impl<T> Pair<T>` repeats the type's own
parameter names. Prefer a generic; an `ideal fn` is for a template that
computes, such as one that picks a different layout for a type.

A parameter of a type or a trait may have a default, and those that do come
last. `Buffer<u8>` is `Buffer<u8, Global>`, and errors print the short form.
A default may name the parameters before it. When every parameter has a
default the bare name is the type: with `type Label<T = u8>`, `Label` is
`Label<u8>` in `&Label`, `Label::new()`, `Vec<Label>` and `impl Join for
Once`, and `impl Label` holds the members of `Label<u8>` alone.

```evg
type Buffer<T, A: Allocator = Global> = struct { ... };
```

An `impl<T, A>` repeats the names, and its members are for every `A`. An
`impl` that names a type in a parameter's place holds members for those
instances only: `impl<T> Buffer<T, Global>`, which the default lets one
write `impl<T> Buffer<T>`, gives `Buffer<u8>::new()` and not
`Buffer<u8, Arena>::new()`; `impl Buffer<u8>` holds what only bytes have. A
default in an `impl` header is refused.

Such an `impl` may give those instances a trait: with `impl<T> Drop for
Buffer<T>`, `Buffer<u8>` implements `Drop` and `Buffer<u8, Arena>` does not,
so passing the second where a `Drop` is asked for is an error there. Inside
a generic, `Buffer<T, A>` implements the trait only when an `impl` covers
every `A` the generic allows. Two impls of one trait may not cover the same
instance: `impl<T> Small for Pair<T, u8>` and `impl<U> Small for Pair<u16,
U>` are refused at the second, which names `Pair<u16, u8>`. `!Copy` is for
every instance or none.

An `impl` header may end in `where`, and its members are then for the
instances where the condition holds. The condition asks `needs_drop`,
`implements`, `writable` or `lends_mut`, or says which type an associated type is (`where I::Item ==
usize`):

```evg
impl<T> Drop for Slot<T> where needs_drop(T) {
    method drop() { ... }
}
```

`Slot<u64>` has no `drop` and is `Copy`; `Slot<String>` has one, and
another impl of `Drop` for `Slot` is refused. `where writable(Self)` is for
a struct that holds a `&T`; see Perfect references.

A bound in an `impl`'s `<>` is `where implements(T, Bound)`: `impl<A: Future,
B: Future> Future for Either<A, B>` makes `Either<Sleep, Accept>` a `Future`
and not `Either<Sleep, u8>`. The members are checked once, knowing `A` and `B`
by their bounds. A use the `impl` does not cover is refused there, naming the
bound: `` its `impl Future` needs `B: Future`, and here `B` is `u8` ``. A type
has one `impl` of a trait whatever the bounds, so a second is refused.

A trait is a set of members a type may implement:

```evg
trait Shape {
    method& sides() -> usize ensures result >= 3;
    method& doubled() -> usize { self.sides() + self.sides() }
}

impl Shape for Square {
    method& sides() -> usize ensures result == 4 { 4 }
}
```

An `impl Trait for Type` sits after the type in the type's file, like any
`impl`, or after the trait in the trait's file, so a trait can be given to a
type declared elsewhere (`impl Describe for usize`, `impl<T: Shape> Describe
for Vec<T>`); its header repeats the type's parameter names, as in the
type's file. `implements` sees it everywhere, but its members are called
with `x.member()` only where the trait is in sight: in its file, or in one
that `use`s the trait or its module. A type has one `impl` of a trait across
both files. The struct an `ideal fn` returns claims a trait with `impl Trait { ... }` after
its own `impl`, as `Duration(N)` claims `Format`: each instance, `Duration(1_000)`,
implements it and is checked where it is made. Each
member must have the declared signature, and is proven against the trait's
contract: the trait's `where` must be enough for it and its `ensures` must
give the trait's. A member the trait gives a body is inherited, and an
`impl` may write its own. The body is checked once, knowing `Self` only as a
type that implements the trait. It may take type parameters of its own,
`method& scaled<F: Call<usize, usize>>(by: F) -> usize { by(self.sides()) }`;
such a member must have its body in the trait, and no `impl` rewrites it. Its
`where Self::Item == T` names an associated type of whatever implements the
trait by one of its own parameters. A parameter bound `<T: Shape + Other>` is checked wherever the generic is applied.
A `where` bounds a type named through a parameter the same way: with `where
Self::Item: Copy` or `where I::Item: Shape + Other` the body knows the bound
and each application is refused where the type lacks it. `where T: Copy` is
`<T: Copy>`. A bound is a `where` of its own (`where I::Item: Copy where by !=
0`), and only a generic, which is checked where it is applied, may state one.

An associated type may be bounded the way a parameter is, `type Work: Task;`.
Each `impl` must give a type that implements the bound, and through a
parameter the type is known by it: with `D: Driver`, `driver.work().run()`
calls `Task`'s member and `D::Work::Out` names `Task`'s associated type.

A trait may declare a `prop`, a proposition each `impl` defines for its own
type, as it gives an associated type:

```evg
trait Layout {
    prop holds(length, width);
    fn is_held(length: usize, width: usize) -> bool ensures result => holds(length, width);
    fn at(length: usize, width: usize) -> usize where holds(length, width);
    fn try_at(length: usize, width: usize) -> Option<usize> {
        if Self::is_held(length, width) { Option::Some(Self::at(length, width)) } else { Option::None() }
    }
}

impl Layout for Plain {
    prop holds(length, width) = width <= length;
    ...
}
```

The trait's contracts name it bare, generic code through the parameter
(`where L::holds(length, 3)`). Through a parameter it is opaque: known only
where it was stated, of equal arguments, and never by what it means. For a
known type it is that `impl`'s, and proven for real. Its arguments there are
whole numbers and truths, and an `impl` sees each number as an `Integer`,
whatever its type. It has no default: a proposition that is the same for
every type is a `prop` of the file (`tests/trait_prop.evg`).

A `prop` is never run, so code that must check one at run time calls a
**checked twin**: a function whose `true` implies the `prop`, as `is_held`
above, `ensures result => holds(...)`. It is what lets a `try_` member be
written once, in the trait. The twin is written by hand because a `prop`'s
arithmetic is exact and the machine's is not: running the `prop`'s own body
would be wrong exactly at the overflow a bounds check exists to catch, so it
is refused (`tests/reject/checked_twin_unchecked`) and the twin uses
`checked_mul`. The law is `=>` and not `<=>`, because a checked body may
honestly answer `false` where the exact `prop` holds (no rows of a width too
large to multiply, `tests/reject/checked_twin_both_ways`), and one way is all
a `try_` needs.

Two traits may declare a member of the same name, and a type may implement
both: each trait's members are in that trait's part of the type. A name only
one of them has is used bare, as before: `x.next()`, `X::Item`. A name two of
them have is written through the trait, `X::Holder::Item`,
`X::Tagged::label(&x)`, and the bare name is an error that lists the traits.
Where the type came in through a bound, the bound says which: with `H:
Holder`, `H::Item` and `holder.label()` are `Holder`'s whatever else the
type implements; with `T: Holder + Tagged`, `T::Holder::label(value)`. A
member written in an `impl` without a trait may not share a name with a
trait's member, and one `impl Trait for X` gives each name once.

A generic body is checked once, knowing `T` only by its bounds: it may call
the bounds' members and `drop`, and cannot read its fields or compare it with
another type. `size_of(T)`, `align_of(T)`, `needs_drop(T)`, `copyable(T)` and
`has_member(T, ...)` and `implements(T, ...)` are unknown there, so both arms of an `if` on one are
checked; only the arm a type takes is compiled for it. So is an ideal function
that says it asks a yes or no of one type, `ideal fn wide(T: type) -> Boolean`:
`if wide(T) { ... }` in a generic is answered by each type it is used with. A `T` moves;
`<T: Copy>` lets the body copy it.

A `where` can say what the body needs to know about them, and each
application proves it for its type:

```evg
fn width<T>() -> usize where size_of(T) == 8 ensures result == 8 { size_of(T) }
```

`where align_of(T) <= 8` and `where !needs_drop(T)` work the same way.
`type_id(T)` is a number no other type has in the program, for code that
stores a value as a word and must check the type it reads it back as.
`width<u8>()` is refused, and so is a generic that calls `width<T>()` without
the same `where`.

What is proven for the body holds for every type, so the proofs are not
repeated for `Vec<usize>`, `Vec<Token>` and the rest. They are repeated for a
type that holds a `shared` pointer or is itself a union, and for a body that
calls a bound's member, because those proofs do depend on the type. Borrows
are checked for each type's copy of the body, against the member that type
gives, so what a member reads or keeps of a reference it is handed counts.

On a function, a struct or an `impl`, `where A::Item == B::Item` tells the
body that the two are one type, and each application is refused where they are
not. It may be joined with anything else the `where` says by `&&`, in any
order: `where by != 0 && A::Item == usize`. Under `||`, `=>`, `<=>` or `!` it
is an error.
Inside the body two types that are one this way compare equal in ideal code,
so it may apply an `ideal fn` whose `where` compares them, as
`FirstOf([A, B])` does; any other comparison of its parameters is refused.

A member that only works for some types, such as `sum` or `sort`, goes in an
`impl` that says which, by a bound or a `where`:

```evg
impl<T: Eq, A> Vec<T, A> {
    method& contains(value: &T) -> bool { ... }
}
```

It is checked once, knowing `T` by its bound, and a generic that knows as much
of its own `T` can call it. An instance outside the `impl` is refused where the
member is used, saying what it lacks: `` `Vec<Opaque>` has no method `contains`:
its `impl` needs `T: Eq`, and here `T` is `Opaque`, which does not implement
`Eq` ``. The operators ask the same way: `<` on a `T: Ord` is `Ord`'s `lt`, `==`
on a `T: Eq` is `Eq`'s `eq`. Where a trait lends a parameter, a `Copy` type's
member may take it by value, as `eq(other: Self)`. A constant that holds a
written function, `const sum = fn(..) { .. };`, is refused.

A function is a value that implements `Call<A, R>`, where `A` is its
argument, or the tuple of them when it has none or several: `fn(a: A, b: B)
-> R` is a `Call<(A, B), R>`. `f(x)` is `f.call(x)` and `f(a, b)` is
`f.call((a, b))`. An anonymous `fn` may use the locals of the function around
it: one that is never named again after the `fn` is moved into the closure,
which then owns it and may outlive the block; one it only reads and can copy
is copied; any other is borrowed, for writing when the body writes it. A
body that moves a local out (`fn(address: SocketAddrV4) -> Listener { listener }`)
makes a closure that is called once: it implements `CallOnce<A, R>`, whose
`call` takes the closure itself, and not `Call`. Everything that is a `Call`
is a `CallOnce` too. Type arguments that the arguments tell, of a function or a method, may
be left out. See `doc/LAMBDAS.md`.

A function that writes `-> infer` returns what its body gives, which is how
one returns a closure or anything built from one: `fn adder(by: usize) ->
infer { fn(value: usize) -> infer { value + by } }`. `-> impl Shape` returns
what the body gives too, and callers may use only what `Shape` declares. `returnof(tick)` is the type
`tick` returns, written wherever a type is (`type Work = returnof(tick);`,
`returnof(kept<u8>)` for a generic). See `doc/RESULTS.md`.

```evg
fn twice<F: Call<usize, usize>>(f: F, start: usize) -> usize { f(f(start)) }

twice(double, 1)
twice(Adder { by: 3 }, 1)
twice(fn(value: usize) -> usize { value + 1 }, 1)
twice(fn(value: usize) -> usize { value * by }, 1)
each(fn(value: usize) { seen.push(value); total += value; }, 5);
```

`Copy` is automatic: every type whose parts neither own nor write (`&mut`) is
`Copy`. A type opts out with `impl !Copy for Ticket { }`, and then moves.
`Clone` (`method& clone() -> Self`) is how a generic asks for another: every
`Copy` type is `Clone`, its `clone` a copy of its bytes with no call, and
another type is with `impl Clone for X`. A `clone` may promise more than the
trait asks, as `Rc::clone` promises `result.payload == self.payload`.

`Option` and `Result` have no `unwrap`, `is_some` or `is_none`: the variant is
tested with `x is Some`, the value taken with `x as Some` (`x as Ok`) where the
variant is proven, and `x.or_panic()` takes it and aborts otherwise.

### Derived traits

`derive(...)` before `struct` or `pattern` in a type definition asks the
compiler to write those traits' members, field by field (variant by variant
for a pattern). It is not a macro, and the list is fixed: `Clone`, `Eq`,
`Hash`, `Serialize`, `Deserialize`.

```evg
type Range = derive(Clone, Eq, Hash, Serialize, Deserialize) struct {
    low: u8;
    high: u8;
} where {
    fact ordered = self.low <= self.high;
};

type Shape = derive(Clone, Eq, Serialize) pattern { Circle(u32), Span(Range), Empty };
```

| Trait | Member | Written as |
|---|---|---|
| `std::ops::clone::Clone` | `method& clone() -> Self` | a `Copy` field copied as it is, any other by its `clone` |
| `std::ops::eq::Eq` | `method& eq(other: &Self) -> bool`, so `==` | every field's `==`; a pattern compares the variant, then the payload |
| `std::ops::hash::Hash` | `method& hash() -> u64`, what a `HashMap` key needs | the fields' hashes folded FNV-style; a `bool` hashes as 0 or 1; a pattern folds in its variant's index |
| `std::serde::serialize::Serialize` | `method& serialize_into<S: Serializer>(to: &mut S)`; `serialize() -> Data` comes with it | a struct walked field by field under each name; a pattern a variant of its name holding the payload (`unit` for none) |
| `std::serde::deserialize::Deserialize` | `fn deserialize_from<D: Deserializer>(from: &mut D) -> Result<Self, DataError>`; `deserialize(from: &Data)` comes with it | each field read as its name comes, in any order, a name the type lacks passed over; then a missing field refused, each fact checked, and the ordinary literal |

A field whose type cannot do it is an error that names it: `` `derive(Eq)`:
the field `secret` is a `Opaque`, which has no `eq` ``. Numbers, `bool`,
`str` and `String` serialize as themselves; a number decodes only when it
fits its field (`try_into_*`).

A decoded value never breaks its type's facts. `deserialize` checks each
fact on the decoded fields (with `=>` read as `!a || b`) and returns
`DataError::Broken` naming the type and the fact
(`` the decoded `Range` breaks its fact `ordered` ``). The value is then made
by the struct literal, whose facts the prover proves from those checks:
nothing is trusted. A fact the program cannot check, one with `forall`,
`typeof` or `old`, or one that reads an ideal field or `self` whole, refuses
`derive(Deserialize)` and names the fact, and so does an ideal field. A
pattern refuses a variant it does not have (`DataError::Unknown`).

Ideal fields: `clone` gives the copy the same value (it is a proposition's
expression), and `eq`, `hash` and `serialize` leave them out, since nothing
stores them. `clone()` promises nothing about the value it makes, so a fact
that reads a field that is not `Copy` refuses `derive(Clone)`; write that
`Clone` by hand with the `ensures` the fact needs.

On a generic type each trait is claimed for the instances whose type parameters
have it too, leaving out a parameter with a default: `Pair<T>` with
`derive(Eq)` has `impl<T: Eq> Eq for Pair<T>`, so `Pair<String>` is an `Eq` and
the `==` on a `Pair<Opaque>` is refused, saying that `Opaque` is not one.

## Types

| Type | Meaning |
|------|---------|
| `Integer` | an ideal whole number from `-(2^127 - 1)` to `2^127 - 1`; past that is a compile error |
| `Boolean` | an ideal truth value |
| `Byte` | an ideal byte; a string literal is a `list(Byte)` |
| `list(T)` | an ideal, immutable sequence of `T` |
| `make_type(size: n, alignment: a)` | `n` opaque bytes; its `impl` gives them meaning |
| `struct { fields }` | fields in order |
| `(A, B)` | a tuple: a struct with the fields `0` and `1` and no name |
| `A \| B` | raw union: storage for either, no tag; at least one byte, so what is known about each union has its own place. The members are a set: `A \| B \| A` is `A \| B` and `T \| T` is `T` |
| `&T`, `&mut T`, `&const T` | borrows; see Perfect references |
| `mut S`, `const S` | a struct that holds a `&T`, as built from `&mut` or from `&const`; see Perfect references |
| `&volatile T` | a read-only view another thread may change; see Volatile views |
| `Volatile(T)` | a whole `T` that one thread at a time sees consistent; `consistent(x)`, `inconsistent(x)`; see `doc/LOGIC.md`, A transition |
| `owned(T)` | a pointer that owns what it points at |
| `owned(const T)` | owns it, reads it, never writes it; see Owned const storage |
| `shared(T)` | one of several pointers that own it together |
| `shared(volatile T)` | one of several pointers, on any threads, that own it together; see Shared across threads |
| `array_head(T, n: ideal E)` | the first of `E` `T`s; only useful behind a pointer |
| `array(T, n)` | `n` `T`s in place; a type, and the locals of one function, are smaller than 2 GiB |
| `shape(T)` | storage with `T`'s size and alignment and no promise about its bytes; see below |
| `()`, `never` | nothing; no value at all |

`f32` and `f64` are IEEE floats, defined by the machine like the integers. A
literal with a fraction, `1.5`, is the ideal `Decimal` (at most 18 digits),
rounded to nearest when it takes its type; a whole literal also fits a float.
Floats have `+ - * /`, comparisons, `sqrt`, `abs`, `neg`, `min`, `max`.

A number changes type with a member named for the type it becomes:

| On | Members | Gives |
|---|---|---|
| integers | `into_u8()` … `into_usize()`, `into_i8()` … `into_isize()` | the same number; the caller proves it fits the type (`where T::MIN <= self && self <= T::MAX`), so widening always passes and `n.into_u8()` needs `n <= 255` known |
| integers | `try_into_u8()` … `try_into_isize()` | `Result<T, OutOfRange>`: `Ok` with the same number when it fits, else `Err` holding the number and the type it missed (`"{e}"` is `300 does not fit u8`); for a number meant to fit that cannot be proven to |
| integers | `into_u8_trunc()` … `into_isize_trunc()` | the low bits of a narrower type, on purpose: a hash, a byte of a word |
| integers | `into_u64_bits()`, `into_i64_bits()` … (the same width, the other sign) | the same bits as the other sign: `n` when it fits, else `n + 2^64` (to unsigned) or `n - 2^64` (to signed) |
| integers | `into_f32()`, `into_f64()` | the nearest float |
| `bool` | `into_u8()` … `into_isize()` | 1 or 0 |
| floats | `into_f32()`, `into_f64()` | the nearest float of the other width |
| floats | `into_u8_trunc()` … `into_isize_trunc()` | the whole part, when it fits the type and `i64`; otherwise what the machine gives: on x86_64 the low bits of `i64::MIN`, on aarch64 and wasm32 those of the nearest `i64` (0 for NaN) |
| floats, `u32`, `u64` | `x.into_u64_bits()`, `n.into_f64_bits()`, and `into_u32_bits`, `into_f32_bits` | the same bits as the other type of the same width |
| integers, floats | `T::read_le(&bytes[a..a + 8])`, `T::read_be(…)` | a `T` from exactly its bytes, least significant first or most; the run is `&const array_head(u8, n: ideal size_of(T))`. `read_le` is one load on every machine we have (all are little-endian); `read_be` turns the bytes one by one |
| integers, floats | `x.write_le(&mut bytes[a..a + 8])`, `x.write_be(…)` | the bytes of `x` into exactly as many: plain bytes or spare room (`&mut array_head(u8 \| shape(u8))`), which all hold a `u8` after |
| vectors | `V::read_le(&bytes[a..a + 16])`, `v.write_le(…)`; `V::read_lanes(I)(&items[a..a + k])`, `V::write_lanes(I)(v, &mut items[a..a + k])` | a vector from or into bytes, each lane least significant first, or from or into a run of its lanes held as `I`, an integer of the lane's width (`u16x8::read_lanes(i16)`) |

Floats have text too, `f32` and `f64` alike:

| | |
|---|---|
| `"{x}"`, `x.format(&mut text)` | the shortest decimal that reads back as exactly `x`: `0.1`, `1234.5`, `1` (no `.0`), `-0`, `inf`, `-inf`, `NaN`. From `1e21` up and below `0.000001` it has an exponent, `1.5e300`, `1e-7`, so it is at most 25 characters |
| `x.fixed(2)` | a `String` with that many decimals, `3.14`, rounded from the exact value; a tie goes away from zero. `0.125.fixed(2)` is `0.13`, and `1.005.fixed(2)` is `1.00`, because the `f64` is a little below 1.005 |
| `f64::parse(text)`, `f32::parse(text)` | `Option<f64>`: a sign, digits with at most one point, an exponent (`1e-3`), or `inf`, `NaN`. The nearest float, a tie to the even one, whatever the number of digits; `1e400` is `inf`. Anything else is `None`, spaces and the empty text too |

`as` between numbers is refused and names the members; `7 as u8` still says
a literal's type. The verifier knows `%` by a positive number is below it and
`&` is at most either side, so `(n % 10).into_u8()` and `(n & 0xFF).into_u8()`
pass; it knows nothing of `>>` and `|`, so a byte taken with a shift is
`_trunc`. `usize` and `isize` are types of their own on every machine, as
wide as an address: never a `u64` or `u32`, so a mix is refused and
`n.into_usize()` crosses, proven for free on x86_64 and aarch64 and needing
`n` to fit on wasm32. Generic code calls
`I::exact(T)(n)` for the proven conversion and `I::cast(T)(n)` for the low
bits or a float.

A tuple is written as in Rust. Two tuples with the same member types are the
same type, so a tuple has no `impl`, no facts and no `==`; everything else is
a struct's: it is `Copy` when its members are, they drop in order, and
`&mut pair.0` and `&mut pair.1` are apart. `(a)` is `a` and `()` is the unit;
`(a,)` has one member.

```evg
fn divide(value: usize, by: usize) -> (usize, usize) where by != 0 {
    (value / by, value % by)
}

let (quotient, remainder) = divide(17, 5);
let pair: (usize, String) = (quotient, "five");
let rows = Vec<(usize, String)>::new();
print("{pair.0} {pair.1}\n");
```

`let (a, b) = pair;` moves `pair` and names its members; the names are not
nested and there are as many as members. A type parameter is told through a
tuple, as in `fn first<A, B>(both: (A, B)) -> A`. A member written there is a `&const T`
or a `&mut T`, never a `&T`; a type parameter given a `&T`, as an `Item` is, may be one. Tuples are values at runtime only:
ideal code has tuple types, not tuples.

`let x: usize;` declares a variable without a value. It is used, lent or read in
a `fact` only where every path has assigned it (`` `x` is used before it holds a
value ``), and the first assignment gives all of it, not one field.

`shape(T)` is what a place is before it holds a `T` and after its `T` has
left: the same bytes, nothing known of them. It has no facts, no members and
no drop, `shape(shape(T))` and `shape(T | shape(T))` are `shape(T)` (so
`Vec<u8 | shape(u8)>` keeps its items in `u8 | shape(u8)`), and it is not `()`, which is
nothing at all and has no size. Nothing reads a `shape(T)` as a `T` (`` a
`shape(u64)` promises nothing about its bytes, so it is not read as a `u64` ``).
`shape(T)::uninit()` is one, and storing it stores nothing. A `T` that needs no drop becomes one freely, `x as shape(T)`; one
that needs a drop does not (`` a `Loud` needs its drop before its place is a
`shape(Loud)` ``).

Storage that may hold a `T` is `T | shape(T)`, the size of a `T`. `T | ()`
is still a union: a `T` or nothing. A pointer that may be absent is
`Null | owned(T)`, with `std::mem::null::Null`, `type Null = usize where self ==
0;`: `Null(0)` stores the zero word, and a pointer is never zero, so
`x is Null` is one compare of the word with zero and the verifier learns
`result <=> typeof(x) == Null`. That is Rust's niche, as a rule any union
of one pointer (`owned`, `shared` or `&`) and one pointer-sized refinement
whose `where` makes it zero gets; `is` on any other union is refused, and so
is `() | owned(T)`, since `()` holds no bytes. Every place that makes a
pointer from a number, `forge` and the allocator, promises it is not zero.
A tagged value is a struct of a union and a
tag, and a pattern writes it for you (`std::option::Option` is `pattern {
Some(T), None }`). A struct literal may leave out a field that may be a
`shape`, `Slot { full: false }`, and it is one; a field of any other type is
always given. A pattern in use:

```evg
type Shape = pattern { Circle(usize), Square(usize), Empty };

fn area(figure: Shape) -> usize {
    match figure {
        Circle(radius) => 3 * radius * radius,
        Square(side) => side * side,
        Empty => 0,
    }
}
```

`Shape::Circle(3)` and `Shape::Empty()` make one, `figure is Circle` tests it,
A variant is always made through its type (`Shape::Circle(3)`, `Self::Circle(3)`), so it may
share its name with its payload: `Press(Press)`.
`figure as Circle` takes the payload once the variant is proven, and
`match &mut figure` binds references. A `match` covers every variant or ends
in `_`. A variant of constants is a constant, alone, in a struct or an array:
`const NOWHERE = Shape::Empty();`, and the filler of `[Shape::Empty(); 8]`. `is`, `as` and `match` work on one in ideal
code too, `array(u8, sides(NOWHERE))`. A payload made at runtime (a `Vec`, a
`Box`) is refused, and so is a variant whose `make` is written by hand. Another
type may implement the same variants with
`impl Shape for Other`. See `doc/PATTERNS.md`.

A variant may declare the struct it holds in place of naming a type:
`pattern { Refused { object: u32; code: u32; }, Io(IoError), Closed }`. Such a
variant is made from its fields in order, `Fault::Refused(4, 9)`, and an arm
binds the struct, `Refused(r) => r.code`; a refusal shows its type as
`` `Refused { .. }` ``. Its fields are the constructor's parameters, so none is
`ideal`, and `derive` asks for a named struct instead (`Refused(S)`). An `Error`
built in ideal code makes the same constructors (`tests/inline_variant.evg`).

A value takes the type its place names: a `return`, a field, a parameter or
`let x: T`. Where the place gives `Option<u64>`, `Option::None()` and
`Option::Some(3)` are its members, `Vec::new()` likewise, and a generic
function's or method's parameters may be told by its result, `let o:
Option<u8> = none();`. Nothing looks ahead to later uses: `let a = Option::None();` is
refused (`` `Option::None` takes its type from where it goes, and nothing there
says it ``), and so is the receiver of a method chain.

`[a, b, c]` is an `array(T, 3)`, `T` from the place or else from `a`. It stays
an array; `Vec::from_array([a, b])` makes a `Vec` of one. A generic may take
an array of any length, `fn total<N: Integer>(items: array(u64, N))`, and `N`
is told by the argument. Such a function is verified for each length used,
not once.

`a[i]` on an `array(T, n)` or a `Vec` is a proof obligation: `i < n`. A loop
bound or an `if` that panics is enough. An index that cannot be known
beforehand is asked for: `v.try_index(i)` is an `Option<&T>`. Its reference
is not linked to the item, so facts about the run do not survive a write
through it; a proven index keeps them (`tests/proven_index_overwrite.evg`).

```evg
for i in 0..v.len { v[i] += 1; }
let node = *nodes.try_index(id).or_panic();
```

`a / b` and `a % b` on integers are obligations the same way: `b != 0`, and
on a signed type not `MIN / -1`, the two cases where the machine traps. A
literal divisor costs nothing. A divisor known only at run time asks instead:
`a.checked_div(b)` and `a.checked_rem(b)` are an `Option`. Floats divide
freely. On an unsigned type `a.checked_mul(b)` is an `Option` holding exactly
`a * b`, empty when the product does not fit.

A loop forgets what is known about the memory its body can write: what a
pointer it stores through, or a reference it hands to a call that writes it,
can reach. So `v.len` survives a loop that writes `v`'s items or pushes to
another `Vec`, and not one that calls `v.try_pop()`.

A `while true` that no `break` leaves never falls through, so it can end a
function: nothing is owed after it, neither a value nor the `ensures`, which
each `return` inside proves (`tests/endless_loop.evg`). A statement or value
written after it is refused, since it is never reached.

A pointer to an `array_head` is indexed the same way once its type gives the
length. `E` names a field of the same struct or a parameter of the same
function:

```evg
data: &array_head(u8, n: ideal self.len);
len: usize;

fn sum(data: &array_head(u8, n: ideal len), len: usize) -> usize
```

Building the struct, writing either field and calling the function are
obligations to keep the length true. Behind a union, as in
`Null | owned(array_head(T, n: ideal self.capacity))`, `a.data[i]` also has to
prove the pointer is there. A parameter, a result and a field always say
`n`. `as &array_head(T)` takes its length from what is cast; with nothing to
take it from it is written only inside `by {trustme}`, where alone it is
indexed.

`&a[low..high]` points at an `array_head` of `high - low` items. The
obligation is `low <= high` and `high` no more than the length:

```evg
method& slice(from: usize, to: usize) -> Self where from <= to && to <= self.len ensures result.len == to - from {
    Self { data: &self.data[from..to], len: to - from }
}
```

Bounds known only at run time ask instead: `text.try_slice(from, to)` and
`text.try_after(from)` are an `Option<str>`.

`x as T` is the only way to change a type; nothing narrows or widens
implicitly, except that a `T` fits where `T | shape(T)` is wanted and a reference
where one that may write less is. `as` calls `S::cast(T)` when the source type has one.

A refinement is a type with a proposition over its value:

```evg
type Unlocked = u8 where self != 0;
type Utf8 = str where utf8(self.data, self.len);
```

It is its base's bytes and no more: the same size, alignment, `Copy` and
drop, and no code. It is a type of its own, with none of the base's
operators, methods or traits (`impl Unlocked { }` gives it its own).
`Unlocked(n)` makes one from its base and proves the `where`; a `String` given
to `Name(text)` moves in. A literal where an `Unlocked` is wanted is the base's
literal, proven the same way: `let state: Unlocked = 1;`. Nothing else makes
one: no `as`, no cast of a reference, of bytes or of owned memory. A generic
refinement, `type Few<T> = Vec<T> where self.len != 0;`, has a `where` that says
`self`; one that does not is a bound on its parameters. Its `where` may read an
ideal parameter, `type Square<Other: ideal u64> = u64 where self == Other * Other;`,
proven where a `Square<Other: k>` is made or passed, with `k` put in, and known
until `k` is written (`doc/IDEAL.md`).

A `type` that names a type already there, with no `where`, is a new type too:
after `type UserId = usize;` a `usize` is not a `UserId`, nor the reverse. It is
a refinement whose `where` says nothing, so `UserId(n)` makes one with nothing
to prove and `id.into_usize()`, `id.base()` or `id as usize` read the base;
`type Names<T> = Vec<T>;` is the same. A right side that builds the type it
names is that type: `struct`, `pattern`, a union, `make_type`, or a call of an
`ideal fn ... -> type`, so `type u64 = Unsigned(8);` is the one type
`Unsigned(8)` makes, and `type usize = UnsignedSize(8);` another. An `impl`'s `type Item = u8;` names its
associated type; it makes nothing.

Reading one changes nothing. Over a number, `state.into_u8()` gives the base and
`state.into_usize()` any other number the `where` proves it fits. Over any base,
`name.base()` is a `&const` to the base. Both work through a reference, for an
item of a `Vec` and in a proposition, and the `where` is known of what is read.
A method of your own with that name is used instead.

`x as u8` changes `x` itself: from there on it is a `u8`. Assigning a value of
the type it was declared with makes it that again:

```evg
let x: Unlocked = 3;
(x as u8) += 1;
x -= 4;
x = 5;
x = Unlocked(x);
```

Only a local or a by-value parameter is changed so, and every reference to it
is dead afterwards. A field, an item or what a reference points at keeps its
type and takes a new value: `lock.state = Unlocked(lock.state.into_u8() + 1)`.
Where the base is not a number, take the value out with `std::mem::replace`,
change it and put it back. The type belongs to the path: where an `if`, a `&&`
or a `break` leaves two types the variable is not used until it is assigned, and
a loop's body ends with the type it began with. A type with a `drop` of its own
is not changed, since the `drop` relies on it.

A constant may hold one, alone or inside a struct or array, and its `where` is
worked out when the program is compiled. A proposition reads one, `ensures
result.into_u8() == value` or `result as u8 == value`, and neither makes nor
changes one.

A constant may hold a `str` too: `const DAYS: array(str, 2) = ["mon",
"tue"];`. It is built whole at each use, so a loop over a long table of them
reads it through a `let` made before the loop.

`as` changes a value you own: a local, a by-value parameter, a field or item
of one, a temporary, the memory behind an `owned` or `shared` pointer, a copy
read through a reference (`*item as T`), or a value moved out through a
`&mut`. A reference is not cast, since what it points at is someone else's:

```
a reference is not cast: `as` changes a value you own, and a `&mut Even` only points at one. ...
```

Three forms still take a reference, and each leaves what is pointed at the
type it was: one that may write less (`&mut T as &const T`); a reference put
in or taken out of a union (`item as (&T | shape(&T))`); and a type said where the
place is borrowed, `&place as &T`, the member a fact proves. A
reference already held in a local, a parameter or a field is never cast. A
place proven to hold one member of its union borrows as that member wherever
the type is asked for, with no cast: `&self.payload` returned as a `&T`
(below). With nothing asking, as in a `let` without a type, `&place as &T`
says it.
(`&value as Circle` on a pattern is not a cast but the variant's `get`.)

Narrowing a union you own takes it, as a move does: a reference that pointed
at it is dead afterwards, and using one is an error (`` `seen` refers to
`slot`, ...; `slot` was cast at ..., and `as` takes a value no reference
points at ``). Borrow again after the cast.

A union cast to one of its members is a proof obligation, and so is one
cast to a smaller union (`x as (u8 | u64)` from `u8 | u64 | ()` proves it
holds one of those). The struct that holds the union says which member is
there:

```evg
} where {
    fact Some = self.tag == 0 => typeof(self.payload) == T;
    fact unheld = self.tag != 0 => typeof(self.payload) == shape(T);
}
```

A generic states it with `=>`, tag to member, so it still holds when two
members are the same type, as in `Option<()>` or `Result<T, T>`.

An accessor asks its caller for the proof, so it costs nothing at run time:

```evg
fn of(node: &Node) -> Self where node.kind == CALL {
    node.payload as Self
}
```

The caller tests the tag on the same value it passes: `let found = nodes[i];
if found.kind == CALL { Call::of(&found) }`. Where the tag is not tested
nearby, check it at run time instead and return the proof:
`method& expect(node: usize, kind: usize) -> Node ensures result.kind == kind`
panics on the wrong kind.

An array of unions has one tag per item, and a `forall` says which items
hold what. This is `Vec`:

```evg
data: Null | owned(array_head(T | shape(T), n: ideal self.capacity));
...
fact initialized_up_to_length = forall(i: Integer) where 0 <= i && i < self.capacity {
    (i < self.len => typeof(self.data[i]) == T)
        && (needs_drop(T) && self.len <= i => typeof(self.data[i]) != T)
};
```

Items below `len` hold a `T`. Nothing is said of the rest, since nothing reads
them, unless a `T` needs a drop: then none is left there, which is what lets
`push` store into one. So `self.len = len` is all of `truncate` where items need
no drop, and items that need one are popped. A reference to an item past the new
length still reads it until `push` stores there, which ends it.
`run[low..high] = shape(T)::uninit()` makes every item of a run a `shape(T)` and
stores nothing; it proves no item holds a `T` that needs a drop.

`self.data[at] as T` and `&self.data[at]` returned as a `&T` are then
obligations the `forall` meets at `i == at`. `&mut place` given as a `&mut T`
is checked the same way and needs a place that may be written. Writing an item or `self.len` breaks
the fact, so both go in one `update`:

```evg
update self.initialized_up_to_length with {
    typeof(self.data[old(self.len)]) == T;
    self.len == old(self.len) + 1;
} by {
    self.data[self.len] = value;
    self.len += 1;
}
```

A `forall` is used only where its body names an item: at the index of a
read, a write or a cast.

A `forall` with no such range (over a `Rational`, a `Boolean`, or an
`Integer` without both bounds) and an `exists` speak of a whole domain. The
solver keeps each as one truth and never instantiates it on its own: a
lemma, an erased function that may take `Integer`, `Rational` and
`S: Call<Integer, Rational>` parameters, does. A `forall` it knows is taken
at its own parameters, an `exists` it proves is tried at them, and the
variable of a `forall` in its `ensures` or an `exists` in its `where` is in
scope in its body. `std::math::ideal::limit` proves `lim 1/n = 0` this way
(LOGIC.md, section 7).

A union that may own memory moves. Read out of a local, the local is gone.
Read out through a `&mut`, the place is a `shape(T)` afterwards, so the read goes
in the `update` that restores the fact. Through a `&` it is an error. This is
`Vec::pop`:

```evg
update self.initialized_up_to_length with {
    self.len == old(self.len) - 1;
} by {
    self.len -= 1;
    Option<T>::Some(self.data[self.len] as T)
}
```

A union of plain members is copied and keeps its tag. `place = shape(T)::uninit()`
changes the tag; it makes no code, and it ends every reference to the item.

A union cannot go out of scope while one of its members needs a drop: at
its scope's end, an overwrite, a `return` or as a temporary it is an error
(`` `held` is still `Loud | u64` when its scope ends ``). Say the member
with `as`, which moves it out (`as shape(T)` too), or move the union on. A struct
holding one does this in its `drop`, on every path, as `Option` and
`Result` do where their content needs a drop. A type needs no drop when it has no `drop` and holds nothing
that needs one (numbers, `bool`, `()`, references, `!Copy` types without a
`drop`, and structs, tuples, arrays and unions of those); a union of such
members is dropped as nothing. A destructor is written only as `Drop`'s
member, in `impl Drop for T` (or `impl Drop { ... }` after the struct an
`ideal fn` returns); a `drop` in any other `impl` is refused, and the
compiler finds a destructor through the trait, never by the name. A `drop` you write always runs, whatever the
fields are, and its type is not `Copy`. It has no `where`,
because it also runs where nobody can prove it: say it as a `fact` of the type.
The `drop` a pattern generates only
says the payload, so a pattern whose payloads need no drop needs none. An
unknown `T` needs one unless it is `Copy` or the generic says `where
!needs_drop(T)`, which each use proves. A store through a reference to a union
drops nothing, so it must prove the place holds no member that needs a drop
(`cannot prove this place holds nothing that needs a drop, and a store
through a reference drops nothing`): move the old value out first, as
`Vec::pop` does, or know the place is a `shape(T)`, as `Vec::push` does. So a
`T` that needs a drop never becomes a `shape(T)` without it, and one that
needs none does with `place = shape(T)::uninit()`. For an
unknown `T` the proof is asked only if `needs_drop(T)`. A store into the
function's own locals is not asked for it (board Q54), and
`std::mem::forget` is that and no more: it widens the value to `T | shape(T)`,
stores `shape(T)::uninit()` through a reference to it and says `as shape(T)`.

A type may instead have to be closed: implementing `Close` (`type Fault;
method close() -> Result<(), Self::Fault>;`, `close` taking `self`) means
its values have no implicit end. Its going out of scope, being replaced or
being discarded is an error (`` `file` is of type `File`, which implements
`Close`, so it has no implicit end: call `close()` and handle its `Result`
before its scope ends, or move it on ``); moving, returning and storing it
move the obligation along. A type implements `Close` or `Drop`, not both. A
struct that writes neither and has a field that must be closed must be closed
itself, and its `close` is derived as drop glue is: each field in the order
declared, closed or dropped as its own type ends, the first `Err` the result,
and the `Fault` its closing fields share (two different ones are an error:
write the `impl Close` and choose). So `Pair<File>` closes with no `impl`. A
struct with a `drop` of its own and such a field must write `impl Close`
instead. Inside
the type's own `impl`, a `self` taken by value comes apart field by field, as
in a `drop`. A panic exits the process without unwinding, so nothing is closed
then. `implements(T, Trait)` asks whether a type implements a trait (the
trait itself, not its name), and an `impl` may hold for those instances: its
members then know `T` by that trait. Generic code gives both paths that way:
`Vec<T>`, `Box<T>`, `Option<T>` and `Result<T, E>` implement `Drop` where
`!implements(T, Close)` and `Close` where `implements(T, Close)` (a `Vec`
closes its items last first and returns the first `Err`; an `Err` payload of
a `Result` is dropped), and two impls of one trait whose `where`s are a
condition and its `!` cover no instance in common. A generic that lets a `T`
end has only a drop path, so applying it to a type that must be closed is
refused there. `Option::none()` lets go of an `Option` proven `None`.
`std::ops::close::abandon(value)` closes a value and loses its `Fault`, for an
error path that already carries the primary error and nowhere else. An
`impl Trait` hiding a type that must be closed must be closed too, so it says
`impl Trait + Close`.
The async gap: the async combinators have only drop paths and there is no
`AsyncClose` yet, so the epoll layer's sockets (`std::epoll::descriptor::
Descriptor`, held by `Stream`, `Listener` and `Datagram`) and `Epoll` itself
still close when dropped.

A `&mut` slice lent to a call forgets the items inside it and no others. The
callee's `ensures` says what they hold afterwards:

```evg
fn initialize(to: &mut array_head(u8 | shape(u8), n: ideal count), from: &array_head(u8, n: ideal count), count: usize)
    ensures forall(i: Integer) where 0 <= i && i < count { typeof(to[i]) == u8 }
```

`String::push_str` copies into `self.bytes.data[len..len + text.len]` and
adds `text.len` to `len` in one `update`. A slice whose items all hold `T`
borrows as an array of `T`: `str { data: &self.bytes.data[0..len], len: len }`.

`std::sort` is a merge sort over two such arrays. It moves items between
them and has no `trustme`: its loop facts say which items of `items` and of
`spare` still hold a `T`. A quotient is known when the dividend is
at least 0 and the divisor above 0, so `len / 2 <= len`. An unsigned `&` is
at most either operand, so `word & mask <= mask`. A `bool` cast to an
integer is 1 when it holds and 0 when it does not.

Bytes become a wider number by a member, never a cast: `u64::read_le(&bytes[a..a + 8])`
reads, `word.write_le(&mut bytes[a..a + 8])` writes (the conversions table). A
`&mut array_head(T)` may be lent where a `&mut array_head(T | shape(T))` is asked
when the callee's `ensures` gives back a `T` in every item, as `write_le`'s does;
see Wide views in `doc/LOGIC.md`.

Any other cast, such as `&T` to `&mut T`, compiles only inside a
`by {trustme}` function.

`address(p)` reads where the reference `p` points, as a `usize`, anywhere. It
is a read, not a cast: it costs nothing, changes nothing, and gives no way
back. The way back is `forge(&T, n)`, the reference of type `&T` (or `&mut T`,
`owned(T)`, …) to the address `n`; only a `by {trustme}` function may call it,
and `n as &T` is refused everywhere and names it, so every reference made from
a number greps as `forge`. `n` is never zero, which the trusted caller promises:
a pointer is never the zero word, and `x is Null` relies on it.
What a proposition knows of it is in `doc/LOGIC.md`, "Equality".

`c_pointer(f)` is the address, as a `usize`, of a C entry for the function
`f`, for a C API that wants a function pointer; `export("name", f)` also makes
it the shared object's symbol `name`. `f` captures nothing, and takes and
gives numbers, `bool`s or references; taking anything C could forge, or
having a `where`, needs a `by {trustme}` function. It needs a platform C can
call into (a shared object, iOS). `export_data("name", fill)` makes the symbol
`name` a datum instead: the `T` that `fill: fn(&mut T)` takes, zeroed and then
filled by `fill` when the object is loaded. See `doc/ARCHITECTURE.md`, "A shared
object". For Evergreen's own calls, `f as fn(A, B) -> R` is a function
pointer, called as `p(a, b)`; see `doc/LAMBDAS.md`, "Function pointers".

A value behind a `&mut` is moved out only when the next thing done writes the
same place back: `let old = *slot; *slot = value;`, or a field, `let old =
self.name; self.name = name;`. Nothing may come between but moves of locals:
no call, so no panic and no drop, no branch, no other read or write. The
value that was there is not dropped; it is `old` now. `std::mem::replace` is
these two lines.

## Shared pointers

`owned(T) as shared(T)` makes the first `shared` pointer. Reading one from
behind a pointer makes another, and one dies where its variable does.
`share_count(p)` is how many point where the `shared` pointer `p` does. It
exists only in facts, so the target keeps a real count and the struct that
holds the pointer states the fact:

```evg
struct {
    payload: shared(Counted(T));
} where {
    fact count_is_accurate = self.payload.count == share_count(self.payload);
}
```

A fact may read through one `shared` field, and then nothing else of the
struct. It claims what it reads behind every `shared(Counted(T))` in the
program. The cast that makes one, a copy, a death and a write through one
each prove the fact for that target or sit in an `update` of it, with or
without an `Rc` in view. So `Counted` is a plain struct with open fields,
and `bare.count = 1` is rejected. One struct claims a given `shared` type.

A fact may also read along a chain of the struct's own fields that passes
through `shared` pointers, and then it reads the struct's other fields too:
`std::font`'s `Part` states `self.start + self.len <= self.file.payload.data.bytes.len`.
The bytes it reads behind a `shared` are frozen for the whole program: a write
to them through any `shared`, and a `&volatile` of them, is refused (see
`doc/LOGIC.md`, "Facts that read through a chain").

Only a number or a boolean is written through a `shared`. A `shared` may
die only while another remains. The last one is cast back:
`shared(T) as owned(T)` is the obligation `share_count == 1`. This is
`Rc::drop`:

```evg
if self.payload.count > 1 {
    update self.count_is_accurate by {
        self.payload.count -= 1;
        let gone = self.payload;
    }
} else {
    let last = Box<Counted(T)>::adopt(self.payload as owned(Counted(T)));
}
```

Two `shared` pointers may have one target, so a write through one forgets
the numbers behind the others, and a call that is handed one forgets them
all. A `&T` or `&const T` may point into a shared target, so what it points
at is forgotten too, when a `T` can be stored in the target of a `shared` the
call can reach: as the target, or as a field or an item of it at any depth.
Beside an `Rc<Image>`, `items.len` of an `items: &Vec<Node>` is kept, because
no `Image` holds a `Vec<Node>`. A generic's unknown `T` could be anything, on
either side, and is forgotten. What is reached through an `owned` pointer or a `&mut`
is not shared and is kept: after `self.stage.frame()`, where `stage` holds an
`Rc`, `self.drawing is Some` still holds. The claimed fact is given again at
the next use of the pointer.

### Shared across threads

`shared(volatile T)` is to `shared(T)` what `owned(const T)` is to `owned(T)`:
the same pointer with less allowed through it, so more may hold it. Its
holders may be on other threads, so nothing is assigned through it, the count
its claiming fact reads is read and written only by an atomic operation (a
plain read of it is refused, and a `&volatile` of any other byte behind it),
and that fact is never assumed at a plain use. A copy, a death and the cast
to `owned` sit in an `atomic update` of the claiming fact whose `by` makes
exactly one atomic operation: the compiler forgets the count and the shares,
assumes the fact at that instant, and proves it after, as `std::sync::arc`'s
drop does:

```evg
atomic update self.count_is_accurate by {
    if fetch_sub(&volatile self.payload.count, 1) > 1 {
        let gone = self.payload;
    } else {
        let last = Box<Counted(T)>::adopt(self.payload as owned(Counted(T)));
    }
}
```

`owned(T) as shared(volatile T)` makes the first one, and `shared(T) as
shared(volatile T)` is the obligation `share_count == 1`, since another
holder could still write the count without atomics. `shares(T)`, and so
`std::thread::both`, lets one through when its value holds no plain `shared`
and reaches no `&mut` (`lends_mut`).

A field behind it whose type holds a `Volatile`, as a `Mutex` does, is the one
exception to read-only: it is lent only whole and only as a `&volatile`, never
read and never lent as a `&const`, so no holder trusts bytes another writes,
and the type's own transitions say who may use what is inside. `Arc::view`
lends it: `Mutex<usize>::with(shared.view(), f)` for an `Arc<Mutex<usize>>`,
whose `get` is refused, as `view` is for a value that holds none.

Why a plane and not something the compiler infers from how the pointer is
used: a function's type is all its callers read, never its body, so what must
hold across a call is written in a type. A pointer that may cross threads has
to say so at birth, where `Arc::new` makes it, and at the bound of `both`, and
the plane is the one place both read.

## Borrows

A reference dies with the storage it refers to. Storage dies when its value
is moved or dropped, when its local leaves scope, when a union is given
another member, and when a call may free or reallocate it. Using a dead
reference is an error:

```evg
let first = &values[0];
values.push(2);
print("{*first}\n");
```

```
`first` refers to `values`, whose storage has been moved, dropped, reallocated or freed
```

A reference to a local may not be returned, nor stored through an argument.

The references passed to one call, and those reachable through them, may
not reach the same storage when one of them can write to it:

```evg
text.push_str(text.as_str());
```

```
two references passed to this call reach `text`, and one of them can write to it
```

Separate fields may be passed together, as in `both(&mut pair.a, &mut pair.b)`,
and any number of `&` may share. So a function may take every `&mut` it is
given to be apart from everything else it can reach.

Two items of one array may be passed together when their indexes are proven
different. Rust needs `split_at_mut` or `unsafe` for this:

```evg
fn bubble(values: &mut Vec<usize>) {
    for i in 1..values.len {
        if values[i - 1] > values[i] {
            exchange(&mut values[i - 1], &mut values[i]);
        }
    }
}
```

Take both references after the last loop head between them and the call: a
loop forgets where an older reference points.

### Perfect references

`&mut T` may write, `&const T` never may, and `&T` is perfect: read-only
inside the function that takes it, and as writable in its result as the
caller's arguments were. So one accessor serves readers and writers:

```evg
method& index(at: usize) -> &T
fn longest(a: &String, b: &String) -> &String
```

```evg
*values.index(0) = 5;
longest(&mut x, &mut y).push_str("!");
let n = longest(&x, &y).len();
```

A call that returns `&T` gives `&mut T` when every `&T` parameter was given
a `&mut`, a `&T` when the least of them was a `&T`, and a `&const T` when one
was a `&const`. A method's receiver counts as `&mut` when it is writable
there. A parameter the result never points into is declared `&const`, as
the key of `HashMap::index(key: &const K) -> &V` is.

`&place` is a `&const T`, or a `&T` when the place is behind one of the
function's own `&T` parameters. A `&T` is the type of a parameter, a result,
a local or a struct's field. A result may hold one
inside another type, and it is upgraded the same way:
`Vec::try_index(at: usize) -> Option<&T>`. An argument whose type holds a
`&T` anywhere, as an `Option<&T>` does, counts as a `&T` argument. What is
reached through a `&const` or a `shared` pointer is `&const` however it is
returned, which is why `Rc::get` returns `&const T`.

### Volatile views

Inconsistent reads are allowed; inconsistent writes are not.
`&volatile T` is a view of bytes another thread may change: `&volatile x`
takes one, and a `&mut` is given where one is asked. `&volatile place` needs
a place this function may write (a local, what an `owned` or a `&mut`
reaches), a place already behind a `&volatile`, or a number behind a
`shared`; from behind a `&const`, a `&T` or an `owned(const T)` it is
refused, since an atomic operation writes through it. It is read-only and
assumes nothing: each read is a fresh number, no fact of the struct it reads
is assumed, and a call given one forgets what was known of
what it points at. Only a number of a word or less is read through it (a
struct, a vector or a pointer is refused), and only an atomic operation
writes through it. It is never given where a `&const T` or `&T` is asked,
nor taken into a struct with facts outside an `atomic update`, a transition (see `doc/LOGIC.md`).

`platform::atomic` has the atomic operations on every platform, a part
each one's `parents` names. On x86_64 (`platforms/parts/atomic_x86_64`)
each is one trusted machine instruction; on aarch64
(`platforms/parts/atomic_aarch64`) an `ldaxr`/`stlxr` pair tried until it
holds, or an `ldar` or `stlr`; on WebAssembly
(`platforms/parts/atomic_one_thread`), whose one thread nothing interrupts,
a plain step. Each one's `ensures` is
`atomic(...)`: everything
inside holds at one instant of the call, `old(e)` just before it and `e`
just after.

```evg
fn compare_and_swap(x: &volatile usize, old_value: usize, new_value: usize) -> usize
fn atomic_store(x: &volatile usize, value: usize)
fn atomic_load(x: &volatile usize) -> usize
fn fetch_add(x: &volatile usize, value: usize) -> usize
fn fetch_sub(x: &volatile usize, value: usize) -> usize
```

`fetch_add` and `fetch_sub` give the old value and promise the new one only
where it does not wrap.

There is one ordering, the strongest: each operation is sequentially
consistent, so the writes a thread made before one are readable by any thread
whose later operation on the same word sees its effect. That promise, not the
instant alone, is what lets a `Mutex`'s next holder read what the last one
wrote. Each operation's `///` states it, and a port to another machine
(aarch64 has none yet) owes it: `ldaxr`/`stlxr`, not plain exclusives.

### Owned const storage

`owned(const T)` owns storage that checked code may only read, such as pages
mapped without write permission. Reads and `&` borrows are free, and a
borrow of it is a `&const`. Assigning through it, a `&mut`, a `&volatile`
and a cast back to `owned(T)`, `shared(T)` or a writable reference are
refused as they are through a `&const`. Only a `by {trustme}` function makes a
writable plane from a const one. An `owned(T)` is given where an
`owned(const T)` is asked, since it may write less. `const` governs the bytes,
not the end of the plane: the owner still ends it, by a drop, an unmap or
handing the pointer on by value. `T` has no destructor, because a destructor
writes its storage. The storage must come from an authority whose teardown
writes nothing, mmap today (`unmap` takes an `owned(const array_head(u8))`).
The heap's free writes into freed blocks, so heap-backed const storage is
not offered.

```
this is behind an `owned(const …)`: its owner frees it but never writes it, so it cannot be assigned; reads are free
```

### A struct that holds a `&T`

```evg
type VecIter<T, A: Allocator = Global> = struct {
    items: &Vec<T, A>;
    at: usize;
};

impl<T, A> Iterator for VecIter<T, A> {
    type Item = &T;

    mut method& next() -> Option<&T> {
        if self.at >= self.items.len {
            return Option<&T>::None();
        }
        let at = self.at;
        self.at += 1;
        Option<&T>::Some(&self.items[at])
    }
}
```

Such a struct is one type in three forms, as a reference is. Built from a
`&mut` it holds a `&mut`, built from a `&const` a `&const`, and the bare
name, `VecIter<T>`, is the perfect form: what a parameter, a result, a local
or another struct's field says. Its members are checked once, on the perfect
form, where the field is read-only, and no machine code is repeated. What
they return is as writable as the struct they are called on: `next` gives a
`&mut T` from one and a `&const T` from the other, and `Item` is that type.

```evg
for item in &mut values { *item += 1; }
for item in &values { total += *item; }
let total = values.iter().map(fn(item: &const usize) -> usize { *item }).sum();
```

- The form is told where the struct is made: a literal takes the least of
  the references given to its `&T` fields, and a call's result the least of
  its `&T` arguments, as a `&T` result does. `-> infer` is upgraded too.
- A receiver that is borrowed for you lends such a struct a `&const`:
  `values.iter()` reads. Write the borrow for the other:
  `(&mut values).iter()`, `for item in &mut values`.
- The forms have names, the words a reference has: `mut VecIter<usize>` is
  the one built from `&mut`, `const VecIter<usize>` the one that never
  writes, and the bare name the perfect one. A parameter, a result, a local
  or a field may say one. The word speaks of what the references inside
  reach, not of the struct: a `const Slice<u8>` may itself be reassigned.
- A form fits where one that writes less is wanted. The `mut` form is not
  `Copy`.
- A `&T` field is given when its struct is built. Assigning it, or the whole
  struct, behind a pointer is refused: it could be given one that writes
  less. A fact does not read through it.
- A function that takes `VecIter<usize>` or `&mut VecIter<usize>` takes the
  perfect form and cannot write through it. One that must write says so,
  `fn fill(into: mut Slice<u8>)`, or takes a generic, `<I: Iterator>`, which
  is given the form itself.
- A function with no `&T` to take a form from says which it gives:
  `fn arguments() -> const Slice<Ended>`.
- Members for the `&mut` form alone go in an `impl` that says so. There
  `Self` is that form, and the field is a `&mut`:

```evg
impl<T> Cursor<T> where writable(Self) {
    mut method& put(value: T) { self.items.push(value); }
}
```

```
`const Cursor<usize>` has no method `put`: it is a member only where the `&T` this holds is a `&mut`, and here it is not
```

A `&T` result into a struct with facts is checked like a `&mut`: the facts
must hold whatever the caller writes there, and such a reference is returned
at once or kept as a `&const`.

A value may refer to itself: `x.a = Option<&const u64>::Some(&x.n);`, or an
item of `y` may borrow `y`'s own items. Such a value is immovable while that
borrow lives. Nothing marks it: it is told per value, from its borrows, so a
`Vec<Foo>` moves freely until the store that makes it refer to itself.

One rule says what may be done with it: an operation may be given the value
only if its signature does not claim the storage the value borrows. Taking it
by value claims everything, so `let w = y`, `take(y)`, `return y` and a
generic `fn f<T>(v: T)` called with it are refused. A `&` claims nothing. A
`&mut` claims what the callee's `modifies` names behind it, stated or
inferred: one that writes only `self.count` may be given a `Doc` whose
`items` refer to themselves; `push`, which may reallocate the items, may not.

```
something `y` holds borrows `y`'s own storage, so `y` cannot move, and `grow` claims that storage: it may write `*v`; it may still be lent as `&`, or as `&mut` to a callee whose `modifies` leaves that storage alone
```

The borrow ends when what holds it is overwritten (`x.a = None`) or the
whole value is replaced (`y = Vec::new()`), and the value moves again. A run
of items is one place for every index, so overwriting `y[0].a` does not end
a borrow held in `y`'s items; replacing `y` does. When the borrowed storage
itself is moved or freed by a call not given the holder, the borrow is dead
and, like any dead borrow, may not be read or handed on.

A copy of a `Copy` one is a new value whose reference still points at the
original, and sees its writes. Self-reference that must last lives in a
pool, `std::collections::arena::Arena`, with proven keys.

A `&` is read-only all the way down. A `&mut` behind a `&` can be read
through, but not written through or copied out.

Inside one function two references may still reach the same storage, as
`&mut values[0]` taken twice does. Facts stay honest: a write through a
pointer forgets what was known behind every pointer that may reach the same
storage, and a call forgets what the arguments its callee writes through
may reach. Behind a `&mut` argument that is only the fields the callee
writes: `values.try_pop()` keeps what is known about `values.capacity`. Fields
that share a pointer-size word are forgotten together, and an array the
callee indexes counts as written. What a written field holds afterwards is
the callee's to promise, with `old` for its value on entry:

```evg
mut method& push(value: T) ensures self.len == old(self.len) + 1
```

A write to `items[i]` keeps what is known about `items[j]` only when
`i != j` is proven.

A function that returns a reference may promise where it points, and a write
through the result then forgets only that place:

```evg
method& index(at: usize) -> &T ensures plane(result) == plane(self.data[at])
```

Each function is checked once and leaves a summary: what it may free
behind its arguments, which fields of its arguments it may write, and
which references it may leave where, as in
`keeper.kept = item` or a result that points into an argument. A call
applies the callee's summary and never reads its body. Nothing is declared;
there are no lifetimes to write.

A `by {trustme}` body is summarised but never rejected.

## Machines

`machines/x86_64/` defines `u8` to `u64`, `usize`, `i8` to `i64`, `isize` and
`bool`. An operation is a member whose body is machine code:

```evg
method add(other: Self) -> Self = register_op(arithmetic(ADD));
method div(other: Self) -> Self where other != 0
    = register_op(divide, operands: [RAX, ()], result: RAX, clobbers: [RDX]);
```

An operation's `where` is proven at every use, as a call's is; it is how the
machine says when the operation traps. An operation's `ensures` is what the
verifier knows of its result; nothing proves it, so the declaration says
`by {trustme}`:

```
method add(other: Self) -> Self
    ensures (MIN <= self + other && self + other <= MAX) => result == self + other by {trustme}
    = register_op(arithmetic(ADD), fold: fold::sum);
```

`register_op` takes the bytes, or an ideal function from the chosen registers
to the bytes. `()` means any register. Each operand arrives zero-extended to
64 bits, and an operation leaves a `()` operand's register as it found it.
The result may be given the first operand's register, so `x = x + y` is one
`add`. The bytes of the result above its size are ignored.

An operation of two operands may add `branch:`, an ideal function from their
registers and a distance to the bytes that jump that far when the result
would be zero. `if a < b` is then a compare and a jump.

It may also add `immediate:`, an ideal function from the result's register,
the first operand's register and the second operand's value to the bytes,
used when the second operand is a literal. `x + 7` is then one `add`. The
value is the literal's bytes read unsigned; returning no bytes means the
machine has no such form for that value, and the literal is loaded as usual.
`branch_immediate:` is both at once: from the first operand's register, the
second's value and a distance. `if a < 7` is then a compare and a jump.

```evg
method lt(other: Self) -> bool
    = register_op(comparison(BELOW, 8), branch: unless(BELOW, 8), immediate: comparison_constant(BELOW, 8),
        branch_immediate: unless_constant(BELOW, 8));
```

It may add `fold:`, an ideal function from the operands' values to the
result's, which the compiler runs when every operand is known at compile
time: `fold: fold::sum` on `add`. An operand of up to 8 bytes is an Integer
(its bytes read unsigned), a wider one its list of bytes; the result is an
Integer, cut to the result's size, or its bytes, or no bytes to decline.
`core::fold` and `core::sized_fold` have the integer ones and `core::float_fold` the float ones. A fold must compute what the instruction
does, so each needs a row in `tests/folds.evg`; `verify.sh` refuses one
without. Vector constants such as `u16x8::splat(128)` are then loaded from
read-only data, so there is no need to keep them in a struct.

Operators are members by name: `add sub mul div rem and or xor shl shr eq ne
lt le gt ge neg not`. `a + b` is `a.add(b)` on any type that has `add`.
`!=`, `>`, `<=` and `>=` fall back to `eq` and `lt`. `a[i]` is `*a.index(i)`.
`&&` and `||` are built in. `x op= y` is `x = x op y` for `+ - * / % & | ^ << >>`.

A shift count is taken modulo 32 for an integer of up to 4 bytes and modulo
64 for one of 8, on every machine: a `u32` or a `u8` 1 shifted left by 33 is 2, as
wasm32 does it and x86_64's 32-bit shifts do.

An unsigned integer also has `trailing_zeros()` and `leading_zeros()`; 0
gives the type's width. They are `bsf` and `bsr` on x86_64 (with a
conditional move for 0), `tzcnt` and `lzcnt` on `x86_64/v3`, and `ctz` and
`clz` on wasm32. `log2()`, where the value is not 0, is the place of its
highest set bit. `f32` and `f64` have `PI` and `TAU`, each its type's nearest
value, `x.exp()`, `e^x` (worked in binary64), and `f64::power_of_two(n)`,
`2^n` for an `i64` `n`.

A `u32` or `u64` has `rotate_left(n)` and `rotate_right(n)`, the count taken
modulo the width: `rol`/`ror` on x86_64, `ror`/`extr` on aarch64 (left is
right by `-n`), `rotl`/`rotr` on wasm32.
`a.mul_high(b)` on a `u64` is the high 64 bits of the product: one `mul` or
`umulh`, and on wasm32 four multiplies of 32-bit halves.

A literal takes the type its context expects. The type turns it into bytes
with `ideal fn from_literal(value: Integer) -> list(Byte)`, and a string
literal goes through
`fn from_string(data: &array_head(u8, n: ideal len), len: usize)`. A
number with no expected type is an error; write `let n: u64 = 0;`.

`platforms/parts/linux_x86_64/` holds the system calls, the entry point and the
executable header of x86_64 Linux, written the same way. The compiler knows nothing of
either directory beyond the names it looks up in `machine::machine` and
`platform::platform`, and one rule: an operation is declared only under
`machines/` or `platforms/`, and a platform's operation is *raw*, callable
only from a `by {trustme}` function, unless it is itself declared
`by {trustme}` (`doc/LOGIC.md`, "`trustme`"):

```evg
fn close(fd: isize) -> isize
    by {trustme}
    = register_op(system_call(3), operands: [RDI], result: RAX, clobbers: [RCX, R11]);
```

Likewise a run of numbers is viewed as one wider value (`&bytes[a..a + 8] as
&const u64`) only under `machines/` and `core/`, where the `read_le` family is
made; anywhere else it is refused and names the member.
 A PC with no operating system under it is the OS repository's
platform: that repository carries the platform's directory as an overlay root
over this checkout, which is how a root outside the library adds a platform.

A program that calls `platform::library::Library` (`open(path)`, `symbol(name)`,
both an `Option`; `dlopen` and `dlsym`) is linked for glibc's `ld.so` instead:
the same executable at the same address with `PT_INTERP`, `DT_NEEDED libc.so.6`
and weak `dlopen` and `dlsym`, so it starts only where glibc's loader is; every
other program stays static, byte for byte. C is called from the main thread
only, never calls back, and its calls swap `FS` between glibc's thread and
Evergreen's runtime (`wrfsbase`, or `arch_prctl` without FSGSBASE or with
`EVG_FS_SYSCALL` set). See `doc/ARCHITECTURE.md`, "An executable that loads
libraries".

Platforms share files through `parents`, never copies or symbolic links. A
plain file `parents` in a platform or machine directory names other
directories under `platforms/` (or `machines/`), one per line, looked up right
after it and before the directory above it; each brings its own `parents`
but not the directories above it, and the first file of a name wins.
`platforms/x86_64-linux/parents` names `parts/linux_x86_64`, `parts/threads_x86_64`,
`parts/software_gpu`, `parts/files` and the GL parts `parts/gles`, `parts/renderbuffer`
and `parts/egl_handles`; `parts/threads_x86_64` names `parts/atomic_x86_64`;
`android/x86_64` names `parts/android`, `parts/linux_x86_64` and
`parts/atomic_x86_64`, so both Android ABIs are their kernel's system calls with
Android's libraries and neither has the desktop's threads or System V shared memory.
`tests/library/shadowed` lists every file a chain hides; a hidden file the same
as the one hiding it is an error.
The trusted contracts of the numbers are written once per machine, and the same
check fails when x86_64's, aarch64's and wasm32's differ at any member. `platforms/parts/`
and `machines/parts/` hold only what several targets share and are not targets
themselves. A parent comes from the first root holding its directory.

## Vectors

`u8x16`, `u16x8`, `u32x4` and `u64x2` are 16 bytes read as 16, 8, 4 or 2
unsigned lanes, the lowest first. The machine defines them, like the integers.

| | |
|---|---|
| `u8x16::splat(value)` | every lane holds `value` |
| `u8x16::halves(low, high)` | the bytes of two `u64`s |
| `v.low_half()`, `v.high_half()` | the two `u64`s again |
| `+ - & \| ^` | lane by lane; `+` and `-` wrap |

`machine::lanes` holds what leads from one of them to another:

| | |
|---|---|
| `byte_sums(u8x16) -> u64x2` | the sum of each eight bytes |
| `byte_distances(u8x16, u8x16) -> u64x2` | the sum of each eight bytes' absolute differences (`psadbw`) |
| `widen_low(u8x16) -> u16x8`, `widen_high` | the low or the high eight bytes, one to a lane |
| `pair_products(u16x8, u16x8) -> u32x4` | lanes multiplied as signed numbers, each two products added |
| `matching(u8x16, u8x16) -> u16` | bit `i` is set where the bytes `i` are equal |
| `multiply_high`, `multiply_low` (`u16x8`) | the high or low 16 bits of each signed product |
| `multiply_high_unsigned` (`u16x8`) | the high 16 bits of each unsigned product |
| `narrow_pairs(u32x4, u32x4) -> u16x8`, `narrow_words(u16x8, u16x8) -> u8x16`, `narrow_words_unsigned` | signed lanes saturated to half the width, the first argument's lanes first |
| `interleave_low_bytes`, `_words`, `_pairs`, `_halves`, and `interleave_high_…` | the low (or high) lanes of two vectors, alternating |
| `shift_right_signed_words(v, count)`, `_pairs`, `shift_left_…`, `shift_right_…` | each lane shifted; a literal count is one instruction |
| `pairs_of_words`, `words_of_pairs`, `halves_of_pairs`, `pairs_of_halves`, `words_of_bytes`, `bytes_of_words` | the same 16 bytes as other lanes |

On x86_64 each is a few SSE2 instructions, which every x86_64 has, and the
type is `make_type(size: 16, alignment: 8, float: true)`: a `float:` type of
any size lives in one of the machine's `float_registers`, here an `xmm`. A
vector has a register while it is a local of its own; a field of a struct
stays in memory, and so does a vector that is alive across a call.

wasm32 and arm32 define the same names without vector instructions: there a
vector is a struct of two `u64`s and each operation is integer arithmetic
(`machines/parts/word_lanes/vector.evg`, `lanes.evg`). A program that uses
vectors runs on all of them, and `tests/vectors.evg` prints the same on each.

`--machine x86_64/v3` is the x86_64 with AVX2 (the psABI's x86-64-v3). The
same programs run on it with every float and vector instruction VEX-encoded,
and `count_ones` is one `popcnt`. It adds, and `machine::has` says so:

| | |
|---|---|
| `machine::has::BYTE_SHUFFLE` | `machine::shuffle::shuffle_bytes(bytes: u8x16, by: u8x16) -> u8x16`: byte `i` is `bytes[by[i] & 15]`, or 0 when `by[i] >= 128` |
| `machine::has::WIDE_LANES` | `machine::wide`: `u8x32`, `u16x16`, `u32x8`, `u64x4`, two 16-byte vectors side by side. `splat`, `halves(low: u8x16, high: u8x16)`, `low_half()`, `high_half()` and `+ - & \| ^`. `machine::wide_lanes` has every name of `machine::lanes` and `shuffle_bytes` with `wide_` in front, each working on the two halves separately; `wide_matching` gives a `u32` |

`--machine x86_64/v3/aes` is that machine on a processor that also has AES and
PCLMULQDQ. `machine::has::AES_ROUNDS` says there is `machine::cipher::aes_round(state: u8x16,
key: u8x16)` and `aes_last_round`, one round of AES each, and `machine::has::CARRYLESS` that
there is `carryless_low(a: u64x2, b: u64x2) -> u64x2`, the product of the two low halves as
polynomials over two elements, with `carryless_high`, `carryless_low_high` and
`carryless_high_low` for the other halves. `std::crypto::aes_gcm` asks both, so the same
program encrypts about twelve times as fast there, and `tests/crypto_gcm.evg` prints the same
on every machine.

Both constants are false on `x86_64` and `wasm32`, where those modules do not
exist, so ask first: `if WIDE_LANES { … } else { … }` compiles one arm. Import
the names one by one (`use machine::wide::u8x32;`); a `*` import of a module
the machine lacks is an error. A program built for `x86_64/v3` checks the
processor when it starts and says what it needs. `tests/wide_lanes.evg` prints
the same on all three.

`f32x4` is 16 bytes read as four `f32` lanes, on every machine: `splat(value)`,
`+ - * /`, `min`, `max`, `read_lanes(f32)` and `write_lanes(f32)` from and into a
run of four `f32`, `read_le` and `write_le` from and into 16 bytes, and
`sum.mul_add(a, b)`, `sum + a * b` lane by lane. Where
`machine::has::FUSED_MULTIPLY_ADD` (aarch64's `fmla`, `x86_64/v3`'s
`vfmadd231ps`) the product is not rounded before the sum; on `x86_64` it is a
`mulps` and an `addps` and on wasm32 four scalar steps, so the last bit may
differ between machines. `lanes.sum()` is the four lanes added up, as
`(l0 + l2) + (l1 + l3)` on every machine. `x86_64/v3` adds
`machine::wide::f32x8`, eight lanes with the same members but `sum`, and
`low_half()` and `high_half()`, each an `f32x4`. `min` and `max` of a NaN are the machine's, as the
scalars' are. An operation may take three float operands, so the backend keeps
three float registers spare for operands (`Homes::FLOAT_SPARE`).
`tests/float_vectors.evg` prints the same on all four machines and
`tests/v3/wide_float_vectors.evg` covers `f32x8`.

Bytes become a vector through a cast of a slice of exactly 16 of them, as
`std::mem::block_at` does:

```evg
fn block_at(bytes: str, at: usize) -> u8x16 where at <= bytes.len && bytes.len - at >= 16 {
    *(&bytes.data[at..at + 16] as &const u8x16)
}
```

## Operations a machine computes in software

A machine has no instruction for some operations its types must still have:
a 64-bit sum on a machine whose registers hold 32 bits, say. Such an
operation names the function that computes it:

```evg
method add(other: Self) -> Self
    ensures (MIN <= self + other && self + other <= MAX) => result == self + other
    by {trustme}
    = soft_op(fn(self: Self, other: Self) -> Self {
        let a = self.halves();
        let b = other.halves();
        made(a.low + b.low, sum_high(a.low, b.low, a.high, b.high))
    }, fold: fold::sum);
```

`soft_op` takes the function, then `fold:` and `corners:` as `register_op`
does. To the program it is an operation like any other: a proposition may
use it, its `fold:` computes it at compile time, and the verifier reads its
`ensures` and never its body. Once the program is checked, each use
becomes a call of the function, which is inlined or not as any call is. The
function takes and gives the operation's own types. `machines/arm32/` builds
`u64` and `i64` this way, from operations on their two `u32` halves.

## Stack machines

A machine that defines `registers` is a register machine. Any other is a
stack machine, such as `machines/wasm32/`, where an operation is
`method add(other: Self) -> Self = stack_op(arithmetic(ADD, bytes), fold: fold::sum);`.
The operands are pushed in order, the bytes run, and the result, if there
is one, is left on the stack. Every value lives in a frame in memory; the
machine says how to reach it with `frame`, `load`, `store`, `offset` and
`element`, and how to `enter`, `leave`, `call` and `branch`. Build with
`--machine wasm32 --platform wasm32-wasi` and run with
`node platforms/wasm32-wasi/run.mjs [--dir directory] program.wasm arguments`.
Files open inside that directory. `usize` is 4 bytes there.

## Modules

A directory is a module, as a Go package is: the items of its `.evg` files
share one namespace, so a file uses its neighbours' items without a `use`, and
two files declaring one name are refused. A program is a directory whose
`main.evg` holds `fn main`; its other files are the root package. A `main.evg`
whose parent directory holds one too is rooted at the outermost directory of
that unbroken chain, as Go's `cmd/x/main.go` is. Any other file holding `fn main` stays out of its
directory's module and is a program of that one file, taking in nothing of its
directory. `use` lines belong to their own file. `use std::time::Date;` names an
item of a directory's module; while the tree moves over, a file is also still a
module, so `use std::time::date::Date;` names the same item. A file hides a
same-named item of its directory (`std::http::fetch` is the file `fetch.evg`),
so `std/str/text.evg` holds `str` and `std/utf8/view.evg` holds `utf8`. A
directory's module offers its items, not its files' `use`s.
`use std::image::Image as Bitmap;` binds the item as `Bitmap` in this
file and not as `Image`; `Bitmap` is `Image`, the same type, and a module
renames the same way (`use std::image as pictures;`). Paths that start
alike are written once, with what follows each in braces:
`use std::{collections::map::HashMap, ops::{eq::Eq, hash::Hash}};` is the
three `use` lines it stands for, and a path in braces may end in `*` or in
`as` and a name. A file whose paths share no start puts them all in one
pair of braces, `use {lexer::Lexer, tree::Tree};`. Paths start at
`core`, `std`, `machine`, `platform` or `main`, or else at the program's root
directory, where they name its subdirectories. `main` names the root package
from anywhere below it (`use main::lowering::Lowering;` in `compiler/lsp/`);
the root package's own files write the path without it, a lone file has no root
package, and a directory named `main` beside the root package is refused;
under `machine` and `platform` a narrower directory's file replaces the broader
one of the same name before the module forms, and the directories a `parents`
file names join the module too (see "Machines"). Everything in
`core/prelude.evg` is visible everywhere; a name declared in the file comes
first, then the directory's module, then the prelude.

`evergreen DIRECTORY` compiles `DIRECTORY/main.evg`. `evergreen mod init` starts
a program in the current directory: it writes a `main.evg` whose `main` returns
`Result<(), String>` and an empty `evg.mod`, each only when it is missing,
and refuses when one is already there. `evergreen build DIRECTORY` is the
same as `evergreen DIRECTORY`; any other word that is not a file or
directory is an unknown command.

Other people's modules come from git, as in Go. `evergreen get URL[@VERSION]`,
run beside `evg.mod`, fetches the tree at that tag or commit (the remote's
`HEAD` commit when none is given) into `$EVG_CACHE/mod/PLACE@VERSION` (else
`$XDG_CACHE_HOME/evg`, else `~/.cache/evg`), PLACE being the url without its
scheme. It writes the line `NAME URL VERSION` to `evg.mod`, where NAME is the
url's last part without `.git`, replacing any line with that NAME or url, and
`URL VERSION sha256:HEX` to `evg.sum`: HEX hashes the lines `HASH  PATH`, one per
file outside `.git`, sorted by path, each HASH the sha256 of its file. A later
fetch or cached copy of a version whose tree hashes differently is refused. A
program names the module by NAME, `use shapes::Square;`, never by its url. To
rename a module, edit NAME in `evg.mod`: the tree and the `evg.sum` line stay,
being keyed by the url, and a later `get` of that url keeps the new NAME. A name
is looked for in `core`, `std`, `machine`, `platform` and the program's own
directory before `evg.mod`, so `get` refuses a NAME a folder or file beside
`main.evg` already takes. Like `std`, a fetched module is checked only where the
program reaches it. Versions are exact, and the requirements in a fetched
module's own `evg.mod` are not followed yet.

Items are `type Name = ...;`, `const NAME = ...;`, `fn`, `ideal fn` and
`impl Name { ... }`. In running code `const PIECES: u8 = 200;` is a `u8`, as is
a field or an item of a constant whose type says so: `PIECES.into_u32()` is
written to get another type, and `let n: u32 = PIECES + 1;` is refused. The
compiler works out arithmetic on constants, and each step must fit: `PIECES +
100` is refused, as 300 does not fit `u8`. `const PIECES = 200;` is an `Integer`
and takes the type wanted where it is used. In a proposition, an array length or
an `ideal fn` both are exact, so `array(u8, PIECES + 100)` has 300 items. On
Integers `/` rounds toward zero, `%` takes the dividend's sign, `>>` rounds
down, and `& | ^` act on two's complement.

`const GAP: f32 = 28.0;` is an `f32` everywhere, also in a proposition and an
`ideal fn`. `const THIRD: f32 = 1.0 / 3.0;` may use `+ - * /`, a unary minus and
comparisons, and has the bits the machine's own operations give at run time: each
step is rounded to the declared type, and a division by zero gives an infinity or
a NaN, which a constant may hold (on wasm32, which leaves it open, the sign of a
new NaN may differ). `GAP * 2.0` and `GAP * 2` are `f32`s; a constant of another
type is refused. `const GAP = 28.0;` takes the type wanted where it is used, and
arithmetic on it needs a declared type.

A struct holds its fields, then its facts in a `where`.
Its members go in an `impl`: a separate item for a named type, or straight
after the type inside an ideal fn. A field written `ideal count: Integer;`
is read only by propositions, takes no memory and makes no code (see
`doc/LOGIC.md`).

`#[no_inline]` before a `fn` or a method keeps it a call. The only other
attribute is `#[cfg(...)]` (see "Conditional compilation").

```evg
type Counter = struct {
    count: usize;
};

impl Counter {
    fn new() -> Self { Self { count: 0 } }
    method& get() -> usize { self.count }
    mut method& bump() { self.count += 1; }
    method finish() -> usize { self.count }
}

ideal fn Pair(T: type) -> type {
    struct {
        first: T;
        second: T;
    } impl {
        method& larger() -> T { if self.first < self.second { self.second } else { self.first } }
    }
}
```

`Self` is the type. `method` takes `self`, `method&` takes `&self` and
`mut method&` takes `&mut self`. A `const` member holding a function is a
method too, so a type can share templates:

```evg
method& format<S: Sink>(to: &mut S) { .. }
```

### Installing

`tools/install.sh` builds the compiler and the language server and copies them
to `~/.local/bin/evg` and `~/.local/bin/evergreen-lsp` (`EVG_BIN` names another
directory). Each carries `core`, `std`, `machines` and `platforms` inside
itself, so those two files are the whole install.

The compiler takes its library from, in order: each `--root DIR`, each
directory of the colon-separated `EVG_ROOT` variable, the checkout of the path it was run by (`build/stage2`), the current
directory when it is a checkout, the checkout its binary really lives in (after
symbolic links), and last the library it carries, whose files print as
`<evg>/std/...`. It stops at the first that holds a library
(`core/prelude.evg`); the directories before it are overlays. A project kept
outside the checkout supplies only its own modules, say a `std/` directory
of its own and a platform of its own, with `--root ~/os` (or `EVG_ROOT=~/os`) and takes
everything else from the library below it.

The roots join under `core/`, `std/`, `machines/` and `platforms/`: each name
there, a file `name.evg` or a directory `name/`, comes from the first root that
has it, and a directory comes whole: when two roots both hold a directory, the
first root's is taken entire, and a file only the second root's copy had is not
seen. A name present in two roots is not an error: the first
hides the rest. A machine or platform comes whole from the first root holding
its top directory (`machines/x86_64/` for `--machine x86_64/v3`). A compiler
that finds no library and carries none says to pass `--root` or set `EVG_ROOT`;
a `--root` or `EVG_ROOT` entry that is not a directory is refused. The language server looks first for a checkout above the file it is
given, then in the same order (overlays included), and writes the library it carries out to
`~/.cache/evg/library-ID/` (or under `EVG_CACHE`) so go to definition opens
real files. `verify.sh` builds `compiler/bundler/`, which packs the library
into `build/library.bundle`, and `--bundle FILE` appends it to the compiler
being built.
## Conditional compilation

`#[cfg(...)]` before an item keeps the item only when the target being
compiled meets the condition, as in Rust:

```evg
#[cfg(platform = "wasm32-web")]
use platform::fetch::request;

#[cfg(any(platform = "x86_64-linux", platform = "android"))]
fn home() -> str { ... }
```

- A condition is `platform = "..."`, `machine = "..."`, or `any(...)`,
  `all(...)` or `not(...)` of conditions; `not` takes one, `any()` never
  holds and `all()` always does. Several `#[cfg]`s on one item must all
  hold, and they come before `#[no_inline]`.
- The keys are the two halves of the target, `--machine` and `--platform`.
  A value names a directory under `machines/` or `platforms/` and holds for
  that target and every narrower one inside it: `machine = "x86_64"` holds
  for `x86_64/v3` and `x86_64/shared`, `platform = "android"` for
  `android/aarch64/shared/native_activity`, and an overlay root's own
  platform for the targets inside it. A value naming no directory is refused. Linux is not one
  platform (`x86_64-linux` and `android` both run it): write `any(...)`.
- It marks a `fn`, `type`, `const`, `trait`, `prop`, `use`, an `impl` block
  or a member of an `impl` or `trait`; on a statement, a field or a
  pattern's variant it is refused.
- An item whose condition fails is dropped as soon as its file is parsed,
  before any name is resolved. It must parse, but the names in it need not
  exist on this target, two variants may share a name, and a caller outside
  the condition gets the usual ``there is no `x` in scope``.
- The target is fixed by `--machine` and `--platform` before any file is
  read, so a condition never waits on an import: a dropped
  `use platform::x;` is never resolved and never refuses the target. The
  language server, which guesses a program's target from the `platform::`
  modules that resolve, skips `#[cfg]` items while it guesses (they do not
  vote), then checks that one target: dropped items get no diagnostics,
  hover or definitions. They are not dimmed.

`std/download/fetch.evg` is wasm32-web's alone, under `#[cfg(platform = "wasm32-web")]`,
so the library check reads it on every target.

## Statements

```evg
let total: u64 = 0;
for i in 0..numbers.len() {
    if numbers[i] % 2 == 0 {
        continue;
    }
    total += numbers[i];
}
for line in input.lines() {
    print("{line}\n");
}
while total > 9 {
    total /= 10;
}
```

Every `let` can be assigned again. `if` is an expression, and a block's last
expression is its value. `for x in e` calls `e.next()` until the `Option` it
returns is empty; when `e` has no `next` it asks `e.iter()` for what has, so
`for item in &mut values` gives each `&mut` item. Method calls and field accesses borrow or dereference the
receiver as needed.

`value?` returns early: on a `Result` it is the `Ok` payload, or the function
returns `Err` with the error; on an `Option` it is the `Some` payload, or the
function returns `None`. It is postfix and binds like a call
(`read(path)?.parse()?`), and is exactly `let v = value; if v is Err { return
R::Err(v as Err); } v as Ok` with `R` the function's result type, so drops,
borrows and proofs are a written `return`'s. The function must return the same
kind, and a `Result` with the same error type: nothing converts on its own, so
map first (`.map_error(f)?`, `.ok_or(error)?`, `.to_option()?`). Refused in a
proposition, outside a function, in a `{}` hole (it would return from the
builder) and in an `-> infer` function before a `return` has given the type.

`"{a} and {b.len()}"` is written out, before any type is known, as calls of
plain functions of `std::fmt::string_builder`:
`said(hole(said(hole(Blank {}, &a), " and "), &b.len()), "")`. Each hole is
evaluated where the literal stands and borrowed; nothing is written until the
value is asked to `write` itself, so it lives no longer than what its holes
borrow. Its type has no name: a function takes one as `M: StringBuilder` or
`M: Into<String>` and returns one with `-> infer`.

A hole's type implements `Format`
(`impl Format for T { method& format<S: Sink>(to: &mut S) { ... } }`,
`std::ops::format`, in the prelude); one that does not is an error that shows
the `impl` to write. A generic writes a `T` when its bound says `T: Format`.
Numbers, `bool`, `str` and `String` implement it. A hole writes a value and
not a reference to one: for `x: &T` write `{*x}`. Write `\{` for a brace.

A literal is written four ways, and each is the `list(Byte)`, and so the `str`,
that its text is:

| Written | Inside it |
|---|---|
| `"text"` | `\n`, `\t`, `\r`, `\0`, `\\`, `\"`, `\'`, `\{`, `\}` are escapes and `{x}` is a hole |
| `"""text"""` | the same escapes and holes; a `"` or `""` is text, and it ends at the first `"""` |
| `` `text` `` | nothing is special: `\`, `{`, `"` and a line end are the bytes they are; it ends at the first backtick |
| ```` ```text``` ```` | nothing is special, and a backtick or two is text; it ends at the first three |

Any of them may run over lines. One rule lays out the two with three
delimiters: when the line ends right after the opening delimiter, the text
starts on the next line, the closing delimiter stands on a line of its own,
and the tabs and spaces before it there, the margin, come off the front of
every line. The line end before the closing delimiter is not text either, so
a text that ends in one has an empty line last.

```
fn usage(name: str) {
	print("""
		usage: {name} [--check] file
			--check  "prove" it too

		""");
}
```

prints `usage: ` and the name, ` [--check] file\n\t--check  "prove" it too\n`.
A line that holds only spaces and tabs is an empty line whatever its length;
any other line must start with the margin, byte for byte, and one that does
not is an error that says so. The margin is taken off before escapes are read
and is never taken from inside a hole, a line end is the file's own (`\n`, or
`\r\n` where the file has it), and `evergreen fmt` leaves every byte between
the delimiters alone, so moving the code does not change the text. When text
follows the opening delimiter on its line, nothing is laid out: the literal is
what stands between the delimiters (`"""say "hi" now"""`,
```` ```a `tick` here``` ````).

A `"""` inside `"""` is written with an escape (`\"""`), and so is a `"` that
would touch the closing delimiter. Raw text has no escape: what holds a
backtick goes between three, and what would end in one is laid out over
lines. A hole holds code, literals of any kind included
(`"{count(`}`)}"`), and a brace inside such a literal does not close
the hole. Tests: `tests/text_blocks`, `tests/raw_strings`,
`tests/text_block_crlf`.

A literal with holes is never a `String` by itself. `.into()` makes one where
a `String` is wanted (`let line: String = "{n} left".into();`), and
`String::from("{n} left")` where nothing else says so, as before a method
(`String::from("{n} left").as_str()`). A literal whose holes are all worked
out as the program is compiled (`"{LIMIT} bytes"`) is a `str`, as one without
holes is.

`print` and `eprint` take any `M: StringBuilder` (`write<S: Sink>(to: &mut S)`):
a `str`, a `String`, or a literal with holes. Each piece goes
straight to the output, so `print` allocates nothing. `panic` and
`expect` take any `M: Into<String>`, the same three:
`o.expect("no user {id}")` formats nothing and allocates nothing unless `o`
is empty.

## Errors

A program that does not compile shows the first error of each function whose
proofs fail, one after another, so every function that needs a change shows
at once. An error outside a function's proofs, such as a type error, stops the
compile: when one comes after other errors it is followed by `further checks
were not run after this error`.

## main

`fn main()` exits with 0. `fn main() -> Result<(), String>` may fail: an
`err` is written to stderr with a newline and the program exits with 1 (on
wasm32-web the page's `run` rejects). The compiler then enters through
`std::process::finish::finish(main)`; `fn main() -> infer` is the type its body
gives, as if written. A `main` returning anything else is refused:
`` `fn main` does not implement `Call<(), Result<(), String>>` ``. There a
`counted(text)?` on a `Result<usize, String>` ends the program with its error.

```evg
fn main() -> Result<(), String> {
    TcpListener::bind(SocketAddrV4::loopback(0))
        .map(exchanged)
        .map_error(fn(error: IoError) -> String { "bind: {error}" })
}
```

## Doc comments

Evergreen has no comments. A declaration may carry doc lines: `///` lines
directly above a type, `fn`, `const`, `trait`, `prop` or a member of
an `impl` or `trait`, with no blank line between them and it.

```evg
/// The byte length of a frame header.
const HEADER_BYTES = 12;
```

`//`, a `///` after code, inside a body, above a `use`, an `impl` or a field,
or followed by a blank line is refused: "a `///` doc comment sits on its own
lines directly before a declaration". The language server's hover and the
documentation site show the text; its first sentence is the declaration's
line in a module's index.

## Formatting

`evergreen fmt FILE...` rewrites the files in place; `evergreen fmt --check
FILE...` names the files it would change and exits 1 if there are any;
`evergreen fmt` alone reads stdin and writes stdout. The language server
answers `textDocument/formatting` the same way. It lays out the compiler's
own parse and never changes the tree, and formatting twice gives what
formatting once did.

- One tab per level; a line holds 100 columns, a tab counting 4.
- What fits stays on one line. A method chain that does not fit breaks
  before every `.call` (a head of one short word keeps its first call); an
  argument, parameter or list that does not fit puts each item on its own
  line, with a trailing comma when there are two or more; an operator chain
  breaks before each operator.
- A block holding a statement always breaks; a block holding only a value
  (`if c { a } else { b }`, a closure's `{ x + 1 }`, a `forall` body) stays
  on one line when it fits. A closure argument, or a lone struct literal
  argument, keeps `fn(...) {` / `Name {` on the call's line.
- `where`, `ensures`, `by {trustme}` and an operation's `= ...` go one per
  line when they do not fit, with the body's `{` on its own line. Clauses,
  struct fields and facts, `impl` members and patterns the author already
  broke stay broken.
- A `match` puts one arm per line, `,` after an arm that is not a block.
  Lists of plain numbers fill each line and keep the author's line breaks.
- At most one blank line is kept where the author left one; none is added.
  Doc comments are kept verbatim, one per line, above their declaration.
  Each `#[...]` attribute goes on its own line above its item.

## The library

`bash examples/docs/check.sh build/stage2` writes this library's documentation to `build/docs/`: a page per module with every name in a signature linked to its declaration, trait implementers, source pages and a search box.

Only `std::option` and `std::result` sit at the library's root; every other file lives in the module its charter names: `std::ops` the operation traits (`Clone`, `Copy`, `Drop`, `Eq`, `Ord`, `Sum`, `Hash`, `Format`, `Into`, `Close`, `Lift`), `std::functional` calling (`Call`, `CallOnce`, `bind`), `std::collections` (`Vec`, `HashMap`, `Arena`), `std::str` text (`String`, `Split`), `std::fmt` the `StringBuilder` a literal with holes becomes, `std::iter` (`Iterator`, `Range`), `std::io` (`Read`, `Write`, `IoError`, buffers, `Bits`), `std::mem` (`Box`, `Rc`, `Slice`, `Null`, `zeroed`), `std::alloc` (`Allocator`, `Block`, `OutOfMemory`), `std::hash` (`crc32`, FNV), `std::math`, `std::uuid`, `std::process` (`finish`, which ends a `main` that returns a `Result`) and `std::download` (`fetch`).

| Module | Holds |
|--------|-------|
| `std::str` | `str`: borrowed bytes. `len`, `slice` and `after` (proven bounds), `try_slice`, `try_after`, `find`, `find_str`, `cut`, `trim`, `split`, `split_str`, `lines`, `starts_with`, `==`, `<`, `hash`; `until(text, stops)`, `same_ignoring_case`, `is_digit`, `is_space`, `hex_value` |
| `std::str::string` | `String`, which is `String<Global>`: owned, growable. `push`, `push_str`, `as_str`, `leak` (a `str` never freed); `String<A>::new_in(alloc)` in another allocator |
| `std::str::string_like` | `StringLike`: `get() -> str`, the text read in place, implemented by `str` and `String`. `print` and `eprint` take one |
| `std::ops::format` | `Format`: `method& format<S: Sink>(to: &mut S)`, the one way a value is written into text, to any `Sink` (`push`, `push_str`): a `String`, or the output `print` writes to; `"{x}"` sends it to each hole (see Statements). In the prelude |
| `std::ops::ord`, `sum` | `Ord`: `method& lt(other: &Self) -> bool`, which `<`, `>`, `<=` and `>=` ask; a `Vec` of them has `sort`, `sort_descending` and `binary_search`. `Sum`: `fn zero() -> Self` and `method add(other: Self) -> Self`; a `Vec` of them (`Copy` too) and an iterator over them have `sum`. Numbers are both, and with `bool`, `str` and `String` are `Eq`; a `Vec<T: Eq>` is `Eq` and has `contains` and `dedup` (`tests/bounded_members.evg`) |
| `std::ops::into`, `std::fmt::string_builder` | `Into<T>`: `into() -> T`, the value used up into a `T`. `Into<String>` is implemented by `str`, `String` and what a literal with holes is (see Statements), which also implements `StringBuilder`: `write<S: Sink>(to: &mut S)`, each piece written in order. `panic`, `Option::expect`, `Result::expect` and `Command` take one. A type with two `Into` impls is called through a bound, not as `x.into()` |
| `std::option` | `Option<T>`, a pattern of `Some(T)` and `None` (`held is Some`, `held as Some`, `match`): `held as Some` where `held is Some` is proven, `or_panic()` (aborts on `None`), `expect`, `or`, `map(f)`, `and_then(f)`, `or_else(f)`, `or_with(f)`, `is_some_and(f)` (whether it holds a value `f` accepts) (each `f` a `CallOnce`), `ok_or(error)` (a `Result`), `take`, `none()` (lets go of an `Option` proven `None`), and `get()` where `self is Some`: a `&T` to the payload, writable when the `Option` is (`get().push(x)`, `*o.get() += 1`) |
| `std::collections::vec` | `Vec<T>`, which is `Vec<T, Global>`; `Vec<T, A>` for another `Allocator`, made with `new_in(alloc)` or `with_capacity_in(capacity, alloc)`. `new` allocates nothing; `with_capacity`, `filled` and `from_array` have `try_` siblings returning `Result<_, OutOfMemory>`. `filled`, `from_array([a, b])`, `push`, `pop`, `v[i]` (needs `i < v.len` proven; `try_index` checks at run time), `last`, `remove(at)` (needs `at < v.len`; `try_remove` gives `None` past the end), `insert(at, value)` (needs `at <= v.len`; `try_insert` gives `value` back as `Err`), `swap(a, b)` (needs `a < v.len && b < v.len`), `sort`, `sort_descending`, `sort_by(less)`, `sort_by_key(key)` (stable radix sort on a `u64` key, for `Copy` items), `binary_search`, `rposition(f)` and `rfind(f)` (the last item `f` accepts, scanning from the end), `sum`, `iter` (a `VecIter` as writable as the borrow written: `for item in &mut values`), `clone`, `dedup`, `==`, `hash`. `Vec<T>::leak()` gives up the vector for a `Leaked<T>`, the owner of its items with no `drop`, and `Vec<T>::adopt(kept)` takes one back; `part()` does the same and leaves the vector empty. `Leaked<u8>::as_str()` lends the bytes. See `doc/ALLOCATORS.md`, "Leaking" |
| `std::collections::arena`, `std::collections::id` | `Arena<T>` and `Id<T, In: arena>`, an index whose type says which arena it belongs to (`In` is a path to the arena: a local, a parameter, `self.field`), so an id of one arena is not accepted by another. `push(value)` returns the id and `ensures` it is in range; `arena[id]` needs `id.at < arena.items.len` proven, as `v[i]` does, and `try_index(id)` tests it; `pop` is allowed and ends what was known. `id(at)`, `len`, `is_empty`, `iter`. A struct that keeps an arena and an id states `fact kept = self.root.at < self.nodes.items.len;`; an id kept in a `Vec` or in an item is read with `try_index`. See `doc/IDEAL.md` |
| `std::search` | `partition_point(T, Key, before)`: a binary search of a `Vec<T>` for the first item that is not `before` a key; `partition_point_in(T, A, Key, before)` for a `Vec<T, A>` |
| `std::utf8` | `prop utf8(bytes, len)`, RFC 3629 at each position below `len`: a continuation byte has its lead within the three bytes before it, only continuation bytes between (`led`); a lead byte is 194 to 244 with its continuation bytes after it, inside `len`, the second in the range its lead allows (`two`, `three`, `four`). `valid(text: str) -> bool ensures result => utf8(text.data, text.len)`, proven; a function that needs it says `where utf8(text.data, text.len)`. A cut where a scalar starts, a pushed scalar and two joined runs are proven from the fact alone (`tests/utf8_push.evg`, `tests/utf8_append.evg`) |
| `std::utf8` (`Utf8View`) | `Utf8View`: a borrowed run with the fact `utf8(self.data, self.len)`, held until its bytes are written (`doc/LOGIC.md`). `validate(text: str) -> Result<Utf8View, str>` checks at run time; `starts(at)`: whether a scalar starts there; `before(to)` and `after(from)` need a proven boundary, `try_before` and `try_after` check it; `as_str` |
| `std::iter` | templates built once from types and a named function: `max_of(I, U, f)` (the largest key, where `max_by` gives the item), and `collect_with`, `sum_with`, `count_with`, whose function takes a context first. Folding, counting and collecting are `Iterator`'s own members |
| `std::functional::call`, `std::functional::call_once`, `std::functional::bound` | `Call<A, R>`; `CallOnce<A, R>`, for what calls its function at most once; and `bind(f, context)`: `f` with its first argument kept |
| `std::iter::range` | `low..high` in an expression is `Range { low: low, high: high }`, the `Iterator` of the `usize` from `low` up to `high` (none when `low >= high`); `range(low, high)` is the same value. So a count is a chain, `(0..rows).map(width).sum()`, and a range is stored, passed and looped over: `let r = 0..n; for i in r {}`. `..` binds looser than every operator (`0..v.len() + 1`), takes two bounds (`a..b..c` and `a..` are refused) and needs parentheses before a method. `for i in low..high` stays the counted loop, and `x[low..high]` a slice |
| `std::iter::iterator` | `Iterator`: `type Item;` and `next() -> Option<Item>`, implemented by `Split`, `SplitStr` and `VecIter<T>`. Its methods chain. Lazy, and iterators themselves: `map(f)`, `filter(f)`, `zip(other)`, `enumerate()` (`std::iter::mapped::Mapped`, `filtered::Filtered`, `zipped::Zipped`, `enumerated::Enumerated`, whose item is `(usize, Item)`). Running it: `find(f)`, `position(f)`, `any(f)`, `all(f)`, `fold(start, f)`, `max_by(key)`, `min_by(key)`, `for_each(f)`, `count()`, `sum()`, `collect()` (a `Vec<Item>`) |
| `std::iter::iterator` (items) | `max_by` and `min_by` give the item, not the key: the last with the largest `u64` key, the first with the smallest, `None` when empty; `find` and `position` give the first (`self.chores.iter().filter(ready).max_by(priority)` is an `Option<&Chore>`, writable when `self` is). Each takes any `Call` of the item: over `values.iter()` a `&const usize`, over `(&mut values).iter()` a `&mut usize`, which a function of a `&const usize` takes too: `values.iter().filter(fn(item: &const usize) -> bool { *item > 3 }).map(fn(item: &const usize) -> usize { *item * 2 }).sum()` |
| `std::iter::iterator` (copies) | `filter`, `find`, `max_by` and `min_by` use the item after asking, so it is `Copy` (`where Self::Item: Copy`): references from `iter()` and numbers, not `&mut` items, which `for_each` writes. `position`, `any` and `all` take the item itself |
| `std::iter::pairs` | `Pairs::below(n)`: every `Pair` of indices `first < second < n` |
| `std::serde` | The data model `Serialize` writes and `Deserialize` reads (see Derived traits). `data::Data` is a pattern of `Unit`, `Bool`, `Unsigned(u64)`, `Signed(i64)`, `Float(f64)`, `Text(String)`, `Bytes(Vec<u8>)`, `Sequence`, `Map` (of `entry::Entry`), `Struct` (of `field::Field`), `Variant` (a `tagged::Tagged`): `Data::record().field(name, value)`, `Data::tagged(name, value)`, `get(name)`, `tag()`, `as_u64`, `as_i64`, `as_f64`, `as_bool`, `as_str`. `data_error::DataError`: `Missing(field)`, `Wrong((field, wanted))`, `Unknown((type, tag))`, `Broken((type, fact))`, `Malformed(why)` for input that is not its format at all |
| `std::serde` (streaming) | Reach for this to write a response or a file, or to read a request: nothing is built in between. `value.serialize_into(&mut to)` walks a value into any `serializer::Serializer`, which writes each piece as it is told of it (`unit`, `bool`, `unsigned`, `signed`, `float`, `text`, `bytes`; `begin_sequence` … `end_sequence`; `begin_struct`, `field(name)` before each value, `end_struct`; `begin_variant(name)`, one value, `end_variant`; `begin_map`, `begin_entry` key value `end_entry`, `end_map`). `T::deserialize_from(&mut from)` reads a value out of any `deserializer::Deserializer` as it goes through its input (`unsigned()`, `text()`, …; `begin_sequence()` then a value after each `item()?` that is `true`; `begin_struct()` then, after each `key()?` that is `true`, `name()` and the value or `skip()`; `variant()`, `name()`, the value, `end_variant()`; `any()` for the next value whole as `Data`). A format is an `impl` of each trait: `std::json::writer::Writer` and `std::json::parser::Parser` |
| `std::serde` (whole values) | Reach for this to keep a value as a tree, look into it or change it before it is written: `value.serialize()` is the `Data`, and `T::deserialize(&data)` reads one. They are the same walk and the same read as the streaming ones, into `data_builder::DataBuilder` and out of `data_reader::DataReader`, so a type is written once (`serialize_into`, `deserialize_from`, by hand or derived) and has both. `Data` is itself `Serialize` and `Deserialize`, so data built by hand goes wherever a value does |
| `std::grid`, `std::cell` | `Grid<T>`, or `Grid<T, A>` in another allocator: `filled` (`try_filled`), `grid[cell]` with the cell proven inside (`column < columns`, `row < rows`), `try_index(cell)` an `Option`. `Cell`: `column`, `row`, `left`, `right`, `above`, `below`, each step proven not to leave a `usize` |
| `std::collections::map` | `HashMap<K, V>`: `new` (`try_new`), `insert`, `get`, `contains`, `map[&key]`; `get_or_insert(key, value)` probes once, returning the value already there or none after inserting. `K` implements `Hash` and `Eq` |
| `std::map` | `HashMap<K, V>`: `new` (`try_new`), `insert`, `get`, `contains`, `map[&key]`; `get_or_insert(key, value)` probes once, returning the value already there or none after inserting. `K` implements `Hash` and `Eq` |
| `std::mem::box` | `Box<T>`, which is `Box<T, Global>`: one `T` on the heap. `new(value)`, `new_in(value, alloc)`, `try_new`/`try_new_in` (a `Result<_, OutOfMemory>`), `get()` (the `T`, as writable as the `Box`), `unbox()` (the `T`, and the memory freed), `leak()` (the `owned(T)`) and `adopt(kept)`. Dropping it drops the `T` and frees the memory. See `doc/ALLOCATORS.md`, "Box" |
| `std::mem::rc` | `Rc<T>`: `new` (`try_new`), `clone` (a count; `Rc<T>` is `Clone` where `!lends_mut(T)`, so it may be a message; cloning an `Rc` of a `&mut`, or of a struct holding one, is refused, since both handles would reach the one `&mut`), `get`, `same(&other)` (both are copies of one), `address()`. The value is dropped with the last copy |
| `std::alloc` | `Allocator`: `try_allocate(bytes)`, `try_resize(old, wanted)`, `free(old)`, over a `Block` that holds its size; the first two return a `Result`. Every allocating constructor is a pair: the plain one ends in `out of memory`, its `try_` sibling (`Box::try_new`, `Vec::try_with_capacity`, `Vec::try_filled`, `HashMap::try_new`, `Image::try_new`, ...) returns a `Result<_, OutOfMemory>` instead, also for a size past a `usize`; growing (`push`, `reserve`, `insert`) still ends in `out of memory`. `Global`, the default, has no bytes; the trait is the only way to get and return memory. See `doc/ALLOCATORS.md` |
| `std::io` | `print` and `eprint` take any `S: StringLike` (a literal, `str`, `String`) and allocate nothing to write it; `panic` |
| `std::fs`, `std::env` | Each fallible call is a `Result<_, IoError>` (`std::io::io_error`: `"{error}"` prints the system's code, `not_found()`, `timed_out()`, `would_block()`): `read_file(path)` and `read_all(descriptor)` (a `String`), `write_file(path, bytes)`, `append_file(path, bytes)` (creates the file, writes at its end), `write_executable(path, bytes)`, `rename(from, to)` (replaces `to`), `remove(path)` (a file, not a directory), each `()`; `open_path(path, how)`: the descriptor, `how` an `open_flags::OpenFlags` (`Read`, `ReadWrite`, `Directory`, `Create(mode)` empties or makes, `Append(mode)`), `mode::Mode` the permission bits (`Mode::FILE` `rw-r--r--`, `Mode::EXECUTABLE`); `path::Path { text }` has these as methods (`open` gives a `file::File`, `Write`, `read_to_end`, `close()` its `Result<(), IoError>`; `read`, `write`, `append`, `is_file`, `is_directory`, `list`); `file_size(path)`: a `u64` from `stat`, following a link (a directory gives `stat`'s size for it, not what it holds); `list_directory(path)`: a `Vec<String>` of the names in it, without `.` and `..`, in no order. Where absence is normal, `.to_option()` or `.or(fallback)` says so. `make_directory_path(path)` (`mkdir -p`) is a `bool`, true when `path` is a directory afterwards; `is_file`, `is_directory`; `arguments()` an `Arguments` whose `argument(i)` needs `i < len` proven, `try_argument(i)` an `Option`. On wasm32-wasi and iOS `rename`, `remove`, `list_directory` and `file_size` fail, and on wasm32-wasi `make_directory_path` `std::env::command_line::CommandLine::of(arguments())` reads the words a program was run with piece by piece into the program's own options: `flag("--check")`, `value("-o")` (a `Result<Option<str>, String>`, `Err` when the option is last), `values("--root")`, `value_if(name, fits)` for a value that may be left out, `word()` and `first()` for a verb, and `rest()`, the words nothing read, an `Err` naming an option among them; `program` is how the program was named. |
| `std::mem::slice` | `Slice<T>`: a borrowed run and its length, `data` and `len`, held by a `&T`, so `mut Slice<T>` writes its items and `const Slice<T>` never does; `slice[i]`, `try_index`, `slice(from, to)` |
| `std::zlib` | `compress(bytes) -> String`, `decompress(stream) -> Option<String>`: zlib streams (RFC 1950/1951) |
| `std::mem::zeroed` | `zeroed(count) -> Vec<u8>`: `count` zero bytes, written 16 at a time |
| `std::hash::crc32` | `crc32(bytes) -> u32`: the CRC-32 of zlib and PNG |
| `std::io::bits` | `Bits::over(bytes)`: a reader of bits, most significant first, that the audio and video decoders share: `read(n)`, `peek(n)`, `skip(n)`, `flag`, `signed`, `unary`, `align`, `consumed`; past the end it reads zeros and `is_overrun()` says so |
| `std::image` | `Image<F>`: `width`, `height` and `bytes` row by row, laid out as the `Layout` `F` says: `Grey`, `GreyAlpha`, `Rgb` or `Rgba` of 8 bits a channel, or `Grey16`, `GreyAlpha16`, `Rgb16` or `Rgba16` of 16, each channel two bytes with the less significant first (each layout in a file of its name, `std::image::rgb16::Rgb16`), and `Rgba` when the type is written `Image`. The image holds as a fact that its bytes are as many as the layout has for its size (`Layout::length(width, height)`), so `image.bytes` is read freely and written through `set(x, y, pixel)`, `paint(x, y, colour)`, `store(y, row, channels, deep)` and `fill(byte)`. `Image<Rgb>::new(w, h)` (`None` past a `usize`), `try_new` (a `Result<_, OutOfMemory>`), `from_bytes(w, h, bytes)`, `row(y)`, `pixel(x, y)`, `pixels()`, `view()`. A `Pixel` layout stores and reads a `Colour` (8 bit `red`, `green`, `blue`, `alpha`; `put`, `get`, `paint`) and a `Colour16` (`put16`, `get16`, `paint16`), so code generic in `F: Pixel` fills any of them: a layout of 8 bits keeps the nearest 8 bit colour of a 16 bit one, and a deep one widens an 8 bit colour (`F::is_deep()`). `AnyImage` is a pattern of the eight, for the layout a file holds: `width()`, `height()`, `channels()`, `is_deep()`, `pixels()`, `into<F>()`. `Sampled` is any picture that gives `width()`, `height()`, `colour(x, y)` and `colour16(x, y)`: an `Image<F>`, a `View<F>` (part of an image, read and not owned; `crop(left, top, width, height)`), and `Oriented<S>` (a picture shown as an `Orientation` says: mirrored, turned); `rendered<S, F>(&picture)` copies one into an image |
| `std::png` | `decode<F>(file) -> Result<Image<F>, Error>` in the layout asked for, `decode_any(file) -> Result<AnyImage, Error>` in the file's own, `encode(&image) -> Option<String>`, `encode_any`. `Png` is its `Decoder` and `Encoder`. Reads every PNG: 1 to 16 bits, palettes, transparency, interlacing; a 16-bit file decodes whole into a deep layout (`decode_any` gives one) and keeps its high bytes in a layout of 8 bits; an image of a deep layout is written as a 16-bit PNG. Metadata: `pHYs`, `eXIf`, `iCCP`, an XMP `iTXt`, `sRGB` and `cICP` |
| `std::jpeg` | `decode<F>(file) -> Result<Image<F>, Error>` and `decode_any(file)` (grey or RGB), turned as the file's Exif orientation says; `Jpeg` is its `Decoder` (metadata: JFIF density, Exif, XMP, ICC) and its `Encoder` with `Settings { quality, halved, coding }`; a 12-bit file still gives 8 bits. Reads baseline, extended and progressive Huffman JPEG, grey, YCbCr (chroma subsampled by whole factors), RGB, and CMYK or YCCK (YCCK untested: no tool here writes one) converted to RGB as djpeg does, restarts, one or many scans, 8 or 12 bits a sample. A 12-bit file is decoded at 12 bits (32-bit inverse DCT, 16-bit planes) and each sample is shifted down to 8 bits at the end, matching djpeg's 12-bit output shifted right by 4; 12-bit CMYK, arithmetic and lossless files are refused. Chroma is upsampled smoothly and the pixels match libjpeg-turbo's `djpeg -dct int` byte for byte; `decode_replicated<F>(file)` repeats chroma samples instead and matches `djpeg -dct int -nosmooth`. A progressive file whose scans leave coefficients unknown has its blocks smoothed from their neighbours' DC values, as djpeg does |
| `std::jpeg::encoder` | `encode(&image, quality, halved, coding) -> Result<String, Error>`: baseline JPEG, 4:2:0 (`halved`) or 4:4:4, `Coding::STANDARD` or `OPTIMISED` Huffman tables, or `PROGRESSIVE` (libjpeg's default scan script, optimised tables); the same bytes as libjpeg-turbo's `cjpeg -quality q -sample 2x2/1x1 [-optimize | -progressive]`. An empty image, one over 65535 a side, or a quality outside 1 to 100 is an `Error`. File bytes go in as a `str` and come out as a `String`, as in `std::png` |
| `std::heic` | HEIC (HEIF, ISO/IEC 23008-12, holding HEVC pictures), no `trustme`. `decode<F>(file) -> Result<Image<F>, Error>` gives the primary image in the layout asked for and `decode_any(file)` in the file's own; `Heic` is its `Decoder`; `claims(file)` tells a HEIF file by its brands. `Heic::open(file)` reads the boxes without decoding: `width` and `height` as shown, `has_alpha()`, `icc()` (the profile's bytes, not applied), `exif()` (from its TIFF header), `xmp()`. A coded image, a `grid` of tiles cut to its size, and an identity derivation are read; an alpha plane gives `Rgba` (or `GreyAlpha`) and is not decoded for a layout without alpha; `clap`, `irot` and `imir` are done in the order the file lists them; thumbnails and other items are left alone. Monochrome pictures give `Grey`. Colour follows the `colr` `nclx` box, else the picture's own signal, else BT.601 in the whole range; matrices 1, 4, 5, 6, 7 and 9 and both ranges are converted, in whole numbers with 22 bits of fraction, so a channel is the exact value rounded except at near ties. Chroma is taken as sited on even luma columns and midway between luma rows and weighed 3 to 1 down and 1 to 1 across. Pictures deeper than 8 bits are converted at their depth, to 16 bits (21 bits of fraction) for a deep layout, which `decode_any` gives for them, and rounded to 8 for a layout of 8 bits. Refused with an `Error` that says why: AVIF, overlays, encrypted or external items, unknown essential properties, premultiplied alpha, other matrices, a turned input of a grid, and whatever the HEVC decoder refuses. Any bytes give an image or an `Error`, never a panic. See `examples/heic`, whose `mux.py` wraps HEVC pictures in a HEIF file |
| `std::video::h265` | HEVC (ITU-T H.265) intra pictures from the specification, no `trustme`. `decoder::Decoder::new()`, `unit(nal)` for each NAL unit in order, then `finish() -> Result<Shown, Error>`: the first picture of the stream. Main, Main 10 and Main 12 intra tools in 4:2:0 and 4:0:0, 8 to 12 bits: every coding tree size, the 35 intra predictions, transforms of 4 to 32 with the 4x4 sine transform, transform skip, scaling lists, sign hiding, quantizer deltas, lossless units, PCM, deblocking, sample adaptive offsets, many slices, dependent segments and wavefront rows. Sample for sample with ffmpeg on x265's streams, and on pictures of raw samples in slices and dependent segments that `examples/h265/raw.py` writes, since no encoder here does. P and B slices, 4:2:2, 4:4:4, tiles, and the range and later extensions are each an `Error` that names them. Where lossless blocks meet sample adaptive offsets the samples are x265's own reconstruction, which ffmpeg's differ from in chroma. See `examples/h265` |
| `std::video` | MPEG-1 video (ISO/IEC 11172-2), no `trustme`. `decoder::Decoder::new(stream)`: `next()` gives each frame in display order as a `Result<Frame, Error>` (I, P and B pictures); a damaged stream is an `Error`, never a panic; pictures are at most 4095 by 2800; `period()` is the time between frames. `encoder::Encoder::new(width, height, settings)`, `push(&frame)`, `finish()`: an elementary stream (`.m1v`) of I and P pictures with motion search; `settings::Settings::constant(quantiser)` or `targeting(bit_rate)`. See `examples/video`, `examples/video_player` |
| `std::video::frame` | `Frame<D = Eight>`: `luma`, `cb`, `cr` planes padded to whole macroblocks, their `chroma` format (`chroma_format_idc`: 0 grey, chroma kept mid-grey; 1 4:2:0; 2 4:2:2; 3 4:4:4), the visible `width` by `height` from `left`, `top` (`luma_row(y)`, `cb_row`, `cr_row`), `to_yuv()` (16-bit little-endian samples for a `Frame<Deep>`, which `narrowed()` rounds to a `Frame`) |
| `std::video::plane` | `Plane<D>`: samples of `D::Sample` (`u8` for `eight::Eight`, `u16` for `deep::Deep`) and their `depth` in bits. A `depth::Depth` says how a sample becomes an `i32` and back, so code generic over `D` is compiled once for each |
| `std::video::colour`, `system` | `colour::to_image(&frame)` and `from_image(&image)` convert to and from an RGB `Image` (BT.601); `to_rgba` gives a `std::ui` `Picture`. `system::elementary(bytes)`: the video of an MPEG-1 system stream (`.mpg`: packs and packets, the first video stream kept, audio skipped), or a bare elementary stream as is; any bytes give the video or an `Error`. `system::packed(video)` wraps an elementary stream |
| `std::audio` | Audio, no `trustme`. `Frames<T>`: `channels` (`Channels`, 1 to 8, WAVE order), `rate` (`Rate`, 1 Hz to 768 kHz), `count` and interleaved `samples`, with the fact `samples.len == count * channels.count`; `interleaved(samples, channels, rate)`, `at`, `sample`, `put`. `Frames<f32>`: `silent` (`try_silent`), `mixed(channels)` (normalised downmix, upmix by role), `resampled(rate)` (linear), `to_i16()` (rounded, clipped). `Frames<i16>`: `to_f32`, `little_endian`. `Pcm`: integer `Frames<i32>` and their `bits`. `Audio`: a pattern of `Integer(Pcm)` and `Float(Frames<f32>)` |
| `std::audio` (decoders) | Each returns a `Result` whose `Error` names the fault, never panicking on hostile bytes: a pattern of faults any format has (`Truncated`, `Header`, `Data`, ...) and `Aac(AacError)` and `Alac(AlacError)`, which name the syntax a stream breaks. `wav::decode_wav`: 8/16/24/32-bit integer and 32-bit float, `WAVE_FORMAT_EXTENSIBLE`; a data length past the end is cut to the whole frames there. `flac::decode_flac`: a `Pcm` at the stream's depth, 4 to 32 bits; fixed and LPC prediction, Rice codes, every channel decorrelation; each frame's CRC-8 and CRC-16 and the stream's MD5 checked |
| `std::audio::fourier`, `stft` | `Fourier::new(points)`: a complex transform of a power of two (2 to 1024) times an odd number of points, so 320 is one; `forward` and `inverse` in place, nothing allocated after `new`; `None` for a size it has no transform of. `Stft::vorbis(size)`: sound a hop (half a frame) at a time into windowed spectra and back, `analyse(&samples)` leaving bins 0 to `hop` in `real` and `imaginary` and `synthesise(&mut samples)` turning them back; spectra left alone give the sound one hop late (`tests/stft.evg`) |
| `std::audio::mp3` | `decode_mp3`: Layer III of MPEG-1, 2 and 2.5, an `Mp3` of `Frames<f32>` and how many `damaged` frames became silence. The bit reservoir, every block type, mid-side and intensity stereo; ID3v2 skipped; a LAME or Xing tag's delay and padding trimmed as ffmpeg trims them. Within 1 of ffmpeg's 16-bit samples |
| `std::audio::aac` | `decode_aac`: AAC-LC in ADTS, mono or stereo: every window sequence and shape, TNS, pulses, mid-side, intensity, and noise substitution with ffmpeg's generator; no SBR or PS, so HE-AAC plays its core at half rate. Within 1 of ffmpeg. `Aac::new(rate, channels)` (a `Result<Aac, AacError>`), then `block(raw, out)` decodes raw blocks as MP4 holds them |
| `std::audio::mp4`, `alac` | `mp4::decode_mp4`: the first sound track of an MP4 or M4A, AAC-LC through `Aac` or ALAC; sample tables placed against the file, one edit list's delay and length applied as ffmpeg applies them. `alac::Alac::new(cookie).packet(data, out)`: Apple Lossless from its published format, adaptive Golomb codes and prediction, stereo unmixing, shifted low bits, uncompressed frames, 1 to 8 channels in WAVE order; bit for bit with ffmpeg |
| `std::audio::pulse` | x86_64-linux only. The PulseAudio native protocol over `$XDG_RUNTIME_DIR/pulse/native` (PipeWire serves it too), no client library. `client::Client::builder(name)` with `.socket(path)` and `.cookie(key)` overriding the default socket and `~/.config/pulse/cookie`, then `.open()` (blocking `Client`) or `.opening()` (a future of an `AsyncClient`). `playback::Playback::open(client, name, channels, rate, muted)`: `write(&frames)` (16-bit), `drain()`, `latency()` (microseconds); `async_playback::AsyncPlayback::open(...)` is the same as futures, each handing the playback back with its result. Both are thin over `session::Session`, the protocol over byte slices with no socket. Failures are `pulse_error::PulseError`, a pattern: `NoServer`, `Connect((path, IoError))`, `Send`, `Receive`, `Stalled`, `Closed`, `Closing(IoError)` (closing the connection failed), `TooLarge`, `Damaged`, `Unreadable(Command)`, `Refused((Command, code))` (printing the server's meaning), `Mismatched`. `std::audio::tagstruct` holds its packet and tag readers. `examples/audio` decodes each format, plays a tone (`tone`) or a file (`play FILE`), compares with ffmpeg, and runs both clients against a stand-in server (`standin`) |
| `std::download` | wasm32-web only. `download::Download::start(url)` (a `UrlStr`) streams a body in the browser (`fetch`, cross-origin under CORS); `progress()` is a `progress::Progress` (`loaded`, `total` from Content-Length, `end`: `end::End::Complete`, `Refused(status)` or `Unreachable`; `fraction()`); `after(seen)` is an `arrival::Arrival`, a `Future` ready once more bytes arrive or the download ends; `bytes()` the body so far; dropping it cancels |
| `std::video::mp4` | MP4 (ISO/IEC 14496-12) demuxing, no `trustme`. `movie::Movie::parse(file)`: a `Result<Movie, Error>` whose `video` is the first H.264 track (`width`, `height`, `timescale`, `config`: the `avcC` profile, level, NAL length size and parameter sets) with its `samples` in decode order (`data`, `decode` and `present` times, `key`), from `stts`, `ctts`, `stsc`, `stsz`, `stco` or `co64` and `stss`; `others` counts the tracks skipped, such as audio. 64-bit box sizes are read; a box whose size lies is the end of its list, and a sample outside the file is an `Error`. `nals::Nals::over(sample.data, config.length_size)` gives each NAL unit |
| `std::video::h264` | H.264 (ISO/IEC 14496-10) from the specification, no `trustme`. `std::video::mp4::decoder::Decoder::new(file)`, then `next()` gives each picture in display order as a `Result<Shown, Error>`. `shown::Shown` is a pattern of `Eight(Frame)` and `Deep(Frame<Deep>)`, since the stream decides its depth (`to_yuv()`; `to_image()` rounds deep samples to 8 bits). Parameter sets come from the `avcC` box or the samples. `elementary::Elementary::new(stream)` decodes an Annex B byte stream (start codes) the same way; `Elementary::starts(file)` tells one. See `examples/h264` |
| `std::video::h264` (coverage) | Baseline, Main, High, High 10, High 4:2:2 and High 4:4:4 Predictive; progressive, or interlaced as field pictures (each field decoded alone and woven into its frame, frames and fields mixed freely); 8 to 14 bits in 4:0:0, 4:2:0, 4:2:2 or 4:4:4, lossless transform bypass included; up to 16384 a side and 139264 macroblocks (level 6.2's largest frame), cropped on any edge. CAVLC and CABAC, I, P and B slices, every partition, spatial and temporal direct, explicit and implicit weights, multiple references with list reordering and marking, the 8x8 transform, scaling matrices, PCM and deblocking: byte for byte with ffmpeg, frames out in picture order |
| `std::video::h264` (streams) | Pictures are found by the specification's first-slice rules, so parameter sets may change between them; SEI and delimiters are skipped, redundant slices ignored, `frame_num` gaps filled, memory operation 5 honoured. MBAFF, separate colour planes, SP and SI slices, slice groups and data partitioning are an `Error` (`UNSUPPORTED`), as is a damaged stream, never a panic. `Decoder::part(file, first, end)` decodes samples `first` to `end` alone (reading the parameter sets before `first`); `boundaries(parts)` picks sample indices that start with an IDR picture, so groups decode on threads and join in order (`examples/h264`, with a thread count) |
| `std::image::decoder` | `Decoder`: a picture format that is read. `type Fault: Format`, `claims(file)`, `open(file)`, `described()` (`width` and `height` as stored, `channels`, `deep`, `orientation`), `metadata()`, and `band<F: Pixel>(&mut image)`, which decodes the next rows into an image of the caller's layout and gives how many rows are done. `decode<D, F>(file)`, `decode_any<D>(file)` (a deep layout for a file of more than 8 bits) and `decode_eight<D>(file)` (the file's channels at 8 bits) are written once over `band` and turn the picture as its orientation says. A damaged file is the decoder's fault value (`"{error}"` says what is wrong), never a panic. PNG inflates, JPEG decodes and HEIC decodes its coded picture whole in the first band; the bands after it lay rows out |
| `std::image::encoder` | `Encoder`: `type Options`, `type Fault`, `encode<F: Pixel>(&image, &options) -> Result<String, Fault>` |
| `std::image::metadata` | `Metadata`, the same for every format and owning its text: `orientation`, `space` (H.273 primaries and transfer), `density` (pixels a metre), `taken`, `make`, `model`, `place` (degrees), and the bytes of `icc`, `exif` and `xmp`. `std::image::exif::Exif` reads an Exif block |
| `std::image::codecs` | `Codec`, a format as a value (`name`, `claims`, `decode`, `metadata`, faults as words; `Codec::of<D>(name)` makes one of any `Decoder`), and `Codecs`, a set a program adds to: `of(file)`, `decode(file) -> Result<AnyImage, String>`, `metadata(file)`. `std::codecs::standard()` is the set of PNG, JPEG and HEIC |
| `std::result` | `Result<T, E>`, in the prelude, a pattern of `Ok(T)` and `Err(E)` (`outcome is Ok`, `match`): `outcome as Ok` where `outcome is Ok` is proven, `get()` (a `&T` to the payload, writable when the `Result` is) where it is, `outcome as Err` where it is not, `expect(message)`, `or_panic()`, `or`, `map(f)`, `map_error(f)`, `and_then(f)`, `or_else(f)`, `or_with(f)`, `to_option()`; each `f` is a `CallOnce` and the member is the `if` it stands for, with no call left. The payloads may own memory and differ in size With an `E` that is a `Format`, `context(what)` is a `Result<T, String>` whose error is `what`, a colon and the error: `read_file(path).context("cannot read {path}")?`. |
| `std::ideal::struct_builder` | `StructBuilder`: a struct written in ideal code from names and types that are data. `new()`, `add_field(name, ty)` (a new builder; a name twice is refused there), `build()` the type. `ret.build() impl { .. } impl Trait { .. }` gives it members, which close over the ideal fn's locals; each such `impl` makes its own type, named by the call around it. An `impl` after any other call is refused (`tests/struct_builder.evg`) |
| `std::ideal::pattern_builder` | `PatternBuilder`: a pattern written in ideal code. `new()`, `add_variant(name, payload)` (`payload` is `[]` or `[T]`; a name twice is refused there), `add_variant_by_fields(name, S)` (holds a struct `S`, made by a constructor taking `S`'s fields in order), `build()` the type, the same tree `pattern { .. }` declares, so it costs what a declared one does. Members go after `build()` as for `StructBuilder` (`tests/pattern_builder.evg`) |
| `std::buf_reader`, `std::buf_writer` | `BufReader<R>`, or `BufReader<R, A>`: `fill`, `buffered`, `consume`, `read_byte`, `read_until`. `BufWriter<W>`, or `BufWriter<W, A>`: `write`, `flush` |
| `std::ideal::error` | `Error([("Closed", "the peer closed", []), ("Short", "{got} of {wanted} bytes", [usize, u64])])`: a pattern with a variant per `(name, template, types)`. A variant with holes holds an `ErrorVariant` of its template and is made from the holes' values in order (`X::Short(3, 8)`, matched as `Short(s) => s.got`); one without holds nothing. Its `Format` matches on the variant and writes its template. A count of types that does not match its holes, or a hole type with no `Format`, is refused naming the variant (`tests/error_variants.evg`) |
| `std::ideal::error_variant` | `ErrorVariant("{name} is not {wanted}", [String, str])`: a struct of a field per hole, typed in the order the holes first appear, and a `Format` that writes the template with each field in its place, built with `FnBuilder`. A parameter declared `template`, or a `template` inside a list or tuple it declares, takes a literal's text and hole names as they are written. A hole that is not a name, a hole type with no `Format`, and a count of types that does not match are refused (`std::json::shape_error::ShapeError` is one) |
| `std::ideal::fn_builder`, `value`, `step`, `arm` | `FnBuilder<fn(A, B) -> R>`: a function written in ideal code, its type growing with it. `FnBuilder::new()` is a `FnBuilder<fn()>`; `with_argument(A)` gives the builder of the same function taking an `A` more, `returning(R)` the one giving an `R`, before or after the body's formers: `call(f, arguments)`, `forward(f)` (every parameter, in order), `construct(S, fields, arguments)` (the struct it gives, each argument judged against its field's type, a `fn(..)` field taking a function as `as` would; the settings record of `tests/construct.evg`), `match_on(i, arms)` (a `match` on parameter `i`, each `Arm::of(variant, steps)` running its own formers, proven to cover every variant as a written `match` is), `match_value(value, arms)` (the same on any value, a local included), `let_bind(name, value)` (`let name = value;`, read later as `Value::local(name)`; an arm's locals are its own), `value(value)` (the value as a statement, and what the body gives when it is last); an `Arm::returning(variant, steps)` ends the function with its last former's value, as a written arm ending in `return` does, and a variant constructor (`Kind::Count`) is a callee like any function (`tests/fn_builder_formers.evg`). Reading a local no former binds, lending a field `&mut` to a call that is passed it again, and a returning arm whose last call gives another type than the function are refused; a fold is an ideal `for` adding a former per item. A `Value` stands wherever a value does, what a `let_bind` binds or a call is given: a parameter, a field of one read (`field`) or lent (`lent`, `lent_mut`), a local (`local`), an arm's payload or a field of it (`payload`), text, a number, a truth, a function, the code of a block (`block`), or what a call gives (`call(f, values)`, `method_call(receiver, name, values)`), which nest. An ideal fn also writes code out as `codeblock { .. }`, where a name that holds code stands for it and `then(x)` is that code with its input being `x`; a builder takes such code wherever it takes a block (`tests/codeblock_written.evg`). `build()` gives the function, of the type the builder names, checked as a written one is; `fn f(..) -> R = builder.build();` (and a member's `= ...`) makes it the body (`tests/fn_builder.evg`) |
| `std::ideal::method` | `Method`: a trait's member as ideal code sees it, `name` and `signature`, a `fn` type taking the receiver first with the trait where its implementer goes (`fn(&Shape, u64) -> u64`). `Method::of(t)` lists them, a generic member refused there; `m.replace(t, T)` is the signature for `T`, refused when it does not mention `t`. A trait is passed to a parameter declared `t: trait`; a `type` parameter refuses one, and the reverse. Beneath: the builtins `trait_methods(t)`, `method_signature(t, name)`, `replaced(ty, from, with)` and `member_of(T, name)`, the function value of `T`'s member (`tests/trait_methods.evg`) |
| `std::ideal::method` | `Method`: a trait's member as ideal code sees it, `name` and `signature`, a `fn` type taking the receiver first with the trait where its implementer goes (`fn(&Shape, u64) -> u64`). `Method::of(t)` lists them, a generic member refused there; `m.replace(t, T)` is the signature for `T`, refused when it does not mention `t`. Beneath: the builtins `trait_methods(t)`, `method_signature(t, name)`, `replaced(ty, from, with)`, `member_of(T, name)` (the function value of `T`'s member), and, where the program runs, `from_functions(S, functions)`, an `S` whose fields hold the functions' addresses as `as` makes them. `std::ideal::vtable` is built from them (`tests/trait_methods.evg`) |
| `std::ideal::vtable`, `dynamic` | Dynamic traits as ideal library code, with no `trustme`. `vtable(t, T)`: a struct with a `fn` field per member of `t`, typed by `Method::replace`, whose `new()` is a built constructor, `FnBuilder::new([], Self).construct(Self, names, members)`. `dynamic(t)`: `ideal T: t` (the proof-only type it holds), `t: &T` and `vtable: vtable(t, T)`; `dynamic(Shape)::new(&circle)`; call `d.vtable.area(d.t)`. Every `dynamic(Shape)` is the same two words, so a `Vec<dynamic(Shape)>` holds circles and squares and each calls through its own table; `a.vtable.area(b.t)` is refused, since `a.t` is a `&a.T` and `b.t` a `&b.T` (`tests/dynamic.evg`, `tests/reject/dynamic_*.evg`) |
| `std::ideal::vtable`, `dynamic`, `forgotten`, `witness` | Dynamic traits as ideal library code. `vtable(t, T)`: a struct with a `fn` field per member of `t`, typed by `Method::replace`, and `new()` filling it with `T`'s members. `dynamic(t, T)`: `t` (a `&T`) and `vtable`, `new(&value)`; call `d.vtable.area(d.t)`. `d.forgotten()` is a `Forgotten(t)`: the same two words, both typed by `Witness<Of: self>`, so a `Vec<Forgotten(Shape)>` holds circles and squares and each calls through its own table, `a.vtable.area(b.t)` is refused (two witnesses), and no literal makes one. `forgotten` is the one `trustme` (`tests/dynamic.evg`, `tests/reject/dynamic_*.evg`) |
| `std::io::buf_reader`, `std::io::buf_writer` | `BufReader<R>`, or `BufReader<R, A>`: `fill`, `buffered`, `consume`, `read_byte`, `read_until`. `BufWriter<W>`, or `BufWriter<W, A>`: `write`, `flush` |
| `std::io::read`, `std::io::write` | traits: `Read::read(into, room)` fills bytes that are already there, `Write::write(bytes)`, `write_all` |
| `std::read`, `std::write` | traits: `Read::read(into, room)` fills bytes that are already there, `Write::write(bytes)`, `write_all` |
| `std::net` | Linux and Android. `ipv4::Ipv4`, `socket_addr_v4::SocketAddrV4` (`parse`: a `Result<_, address_error::AddressError>`, refusing an IPv6 address by name, since std::net speaks IPv4 only), `tcp_listener::TcpListener` (`bind`, `accept`, `local_addr`), `tcp_stream::TcpStream` (`connect`, `connect_timeout(address, Nanoseconds)`, `set_read_timeout(Option<Nanoseconds>)`, `set_write_timeout`, `Read`, `Write`, `stop_writing`): a read or write past its timeout, or a connect that does not finish in time, is an `Err` whose `timed_out()` is true, and `None` waits forever. A socket must be closed: `close()` gives its `Result<(), IoError>`. `dns::resolve(host)`: an `Option<Ipv4>`, an IPv4 literal or `localhost` as is, else an A record from `/etc/resolv.conf`'s first IPv4 server; in an Android shared object (an APK) bionic's `getaddrinfo`, a weak import, so the system's resolver and its private DNS; a static Android executable resolves no names. `address::Address` is what a family of addresses implements, and `SocketAddrV4` does |
| `std::net` (Unix sockets) | Linux and Android. `unix_addr::UnixAddr`: `path(text)` (at most 107 bytes, not empty, no zero byte), `abstract_name(bytes)` (a name the kernel keeps and no file holds, gone with its last socket; at most 107 bytes, and the address sent is cut to the name, since its length is part of it), each a `Result<_, unix_addr_error::UnixAddrError>`, and `unnamed()`; `as_path()`, `as_abstract_name()`, `is_unnamed()`, `==`, and it prints as the path, `@name` or `(unnamed)`. `unix_listener::UnixListener` (`bind`, `accept`, `local_addr`): a path stays in the file system when the listener closes, and binding to one that is there is an `Err`, so `std::fs::remove` it. `unix_stream::UnixStream` (`connect`, `pair()`, `peer`, `local_addr`, `peer_credentials()`: a `credentials::Credentials` of `process`, `user`, `group`; `set_read_timeout`, `set_write_timeout`, `stop_writing`, `Read`, `Write`) and `unix_datagram::UnixDatagram` (`bind`, `unbound()`, `pair()`, `connect`, `send_to`, `receive_from`: a `Received<UnixAddr>`, `send`, `receive`, `set_read_timeout`), each as its TCP or UDP twin. A write to a closed peer is an `Err`, never a signal. There is no `connect_timeout`: a connect waits only while the listener's backlog is full. `socket::Socket` is the descriptor under all of these, for any family that implements `address::Address` (`SocketAddrV4`, `UnixAddr`): `Socket::connected(address)`, `stream<A>()`, `bind`, `listen`, `accept<A>()`, `send_to`, `receive_from<A>`. `local::receive_with_descriptors(&socket, ..)`, `send_with_descriptors` pass descriptors beside the bytes |
| `std::net::udp_socket` | `UdpSocket::bind(address)`, `local_addr`, `send_to(bytes, to)` (one datagram), `receive_from(into, room)`: a `received::Received` of `length` bytes kept, `whole` the size the kernel reports, `from`; a datagram longer than `room` is cut, `truncated()` true. `connect(peer)` fixes the peer for `send` and `receive`; `set_read_timeout` as `TcpStream`. A datagram past 65507 bytes is an `Err` |
| `std::mem::shared_memory` | Linux only. `SharedMemory::new(len)`: `len` zero bytes (an error for 0) in a sealed memfd mapped for writing, `bytes` (an `owned(array_head(u8))` of `len`) and `descriptor` to pass to another process; `close()` unmaps it and closes the memfd. A process given the descriptor writes the same bytes, so a fact proven from a read holds only while the two agree, by their protocol, that the other is not writing. `Mapping::readable(descriptor, len)`: `len` bytes of a descriptor another process handed over, mapped read-only and shared (an error for 0, past `isize::MAX`, or a refused `mmap`; the descriptor may be closed afterwards), `bytes` an `owned(const array_head(u8))` of `len`, `bytes()` a `str` of them; another process may write them at any moment, so only `len` is stable and a fact proven from one read holds for that read alone; unmapped when dropped |
| `std::process` | Linux and Android. `Command::new(program).arg(a).arg(b)` (`program` is a path; nothing searches `PATH`), `spawn()`: a `Result<Child, IoError>`, `Err` for a program that cannot run (missing, not executable) or a zero byte in a program or argument. `Child`: `stdout` and `stderr` are `Pipe`s, nonblocking `descriptor`s watched with `std::async::epoll` or an Android looper; `Read::read` gives `Ok(0)` at the end and, while empty, an `Err` whose `would_block()` is true. Read both while the child runs, then `wait()`: a pipe holds 64 KiB and a child that fills one blocks, so `wait()` first may never return `args(slice)` adds each word of a `Slice<str>`; `output()` runs the program to its end and gives an `Output`: its `exit`, and all it wrote as `out` and `err`. |
| `std::process` (`Child`) | `kill()` sends `SIGKILL` (nothing once reaped); `wait()` is a `Result<Exit, IoError>`, `try_wait()` an `Option<Exit>` that never blocks. `Exit`: a pattern of `Code(i32)` and `Signal(i32)`, printing `code 3` or `signal 9`. A `Child` must be closed: `close()` closes both pipes and reaps it if it has exited; it never kills or waits, so a child that may still run must be `wait()`ed or it stays a zombie once it ends. If something else reaps it (`SIGCHLD` ignored, another `wait`), `try_wait()` stays `None` and `wait()` gives the error. `EINTR` is retried |
| `std::process` (`fork`) | Linux and Android executables. `fork()` is a `Result<Fork, IoError>`, matched as `Child(snapshot)` in a copy of the process and `Parent(copy)` in the one that asked. The copy holds everything the parent held at that moment, unchanged by what the parent does next, shares its pages until one writes them, dies alone when it panics, and can be killed. `copy` is a `Forked`: `wait()` consumes it, reaps it and gives its `Exit` (`succeeded()`), `kill()` stops it, `close()` lets it go on alone; `snapshot` is a `Snapshot`, which only `exit(code)` or `close()` ends, so a copy that would run on past the `match` is refused. The answer comes back through `PipeEnds::new()`, made before the fork: `reading()` keeps the `Pipe` and closes the other end, `writing()` keeps the `PipeWriter` (a `Write`), whose `into_stdout()` and `into_stderr()` put it in the place of a standard stream, `both()` gives the two ends to one process; `without_waiting()` makes a `Pipe` ready for a reactor, and `std::epoll::pipe::Pipe::new(pipe)` and `std::epoll::pipe_writer::PipeWriter::new(writer)` are the ends as the reactor's own, for `fill` and `send_all` (`tests/fork/fork.evg`, `tests/net/halves.evg`) |
| `std::process` (`fork` and threads) | Only the thread that forks is in the copy. Inside `std::thread::both` the copy must not leave `both` (it would wait for the missing thread forever) or take a lock that thread may hold; nothing checks this, so fork before or after `both`. Each thread has its own allocator lists, so the copy may allocate. A shared object has no `fork`, so a call is refused when it is compiled: C and Java own its threads and libc's locks; use `Command` |
| `std::process` (raw operations) | `platform::system`'s `fork`, `pipe2`, `dup2`, `wait4`, `kill` and `execve` are for `platforms/` and `std/process` alone: reaching one from any other file is refused, naming what `std::process` has in its place. A child let go of is taken up again as `Forked { id: id }` |
| `std::process` (executables) | Stdin is `/dev/null`; the child starts with every signal unblocked. Every descriptor is close-on-exec and above 2, so a parent with 0, 1 or 2 closed hands the right ends over and nothing else leaks. An executable has no libc and forks: between `fork` and `execve` the child makes only async-signal-safe system calls on what the parent built (argv, the terminated path, envp), never allocating or locking, since other threads may hold the allocator's lists. It clears its signal mask, `dup2`s onto 0, 1 and 2 and `execve`s; a failure writes the one-byte error to a close-on-exec pipe the parent reads, then `_exit(127)`. Its environment is the one the kernel gave the program |
| `std::process` (shared objects) | A shared object (an APK's library, `--platform android/aarch64/shared`, `x86_64-linux/shared`) reads its variables (`TZ` included) from libc's `environ`, the process's live environment, since it has no startup stack of its own, and calls libc's `posix_spawn` with it, so an APK's child sees `PATH`, `ANDROID_ROOT`, `ANDROID_DATA` and `BOOTCLASSPATH`. The file actions `dup2` the three ends; the attributes give an empty signal mask and every catchable signal its default action. The `posix_spawn` functions are weak imports, in bionic from Android 9 (API 28): before it `spawn()` is `ENOSYS` and other APKs load unaffected. bionic does not report a failed `execve`, so the program is first checked with `faccessat(X_OK)`: one that passes and still cannot run exits with 127 |
| `std::wayland` | Linux only. The Wayland wire protocol over the socket, no libwayland: `connection::Connection` (`open()` from `WAYLAND_DISPLAY`, `new_id`, `send`, `pass` with a descriptor, `flush`, `fill`, `next`, `close()` closing the socket and descriptors received and not taken), `inbox::Inbox` (a byte stream into `Message`s, a lying size refused), `reader::Reader` (`uint`, `int`, `fixed`, `string`, `array`, each an `Option`), and one type per interface used (`Display`, `Registry`, `Compositor`, `Surface`, `Shm`, `ShmPool`, `Buffer`, `WmBase`, `XdgSurface`, `Toplevel`, `Seat`, `Pointer`, `Keyboard`, `Touch`, `Output`, `CursorShapes`, `Decorations`, `DataDeviceManager`, `DataDevice`, `DataSource`, and `LinuxDmabuf` and `BufferParams` of `zwp_linux_dmabuf_v1`): requests are methods, `X::event(message)` decodes, `None` when malformed. Errors are `WaylandError`. `keymap::Keymap::parse(text)`: the evdev keys of `c`, `q` and `Escape` in an xkb keymap, the US ones where it says nothing |
| `std::json` | `parser::parse(text)`: a `Result<Value, JsonError>` (its `kind`, a `JsonFault` pattern, and the byte `at`; RFC 8259, UTF-8 checked, nesting at most 64 deep, `parse_within(text, depth)` for another limit); never panics. `value::Value` is a pattern of `Null`, `Bool`, `Number` (its text, so `as_u64`, `as_i64` and `as_f64` read it exactly), `Text`, `List`, `Object`: `get(name)`, `at(i)`, `read_text(name)`, `read_u64`, `read_i64`, `read_f64`, `read_bool` (a `ShapeError` naming the member), and `Value::object().with(name, value)` to build; `"{value}"` writes it. Traits `FromJson` and `ToJson`. `serde::encode(&value)` writes any `Serialize` value, a `std::serde` `Data` included, as JSON text (a struct is an object, a variant `{"Name": payload}`, a sequence, bytes or a map of `[key, value]` pairs an array, `Unit` and a float that is not finite `null`), walking it straight into the text; `serde::write(&value, &mut sink)` does so into any `Sink`. `serde::read<T>(text)` reads a `Deserialize` type straight out of the text, a `Result<T, DataError>`; `serde::decode(text)` reads the text whole as `Data`, for `T::deserialize(&data)` or to look into. One reader and one writer are beneath all four |
| `std::url` | `url_str::UrlStr`: a valid URL string, absolute or relative to the page, no space or control byte and every `%` escape whole, from `UrlStr::parse(text)` (a `Result<_, UrlError>`); `url::Url::parse`, `url.join(reference)` (RFC 3986 §5.2: a relative reference resolved against `url`, dot segments removed; a reference with no `//` host, `g:h`, is the error a URL with no host is), `query::Query` (`parse`, `get`), `escape::escape`, `unescape` |
| `std::http::session` | no I/O, both ends of HTTP/1: `Session::server(limits)` or `client(limits)`, the pulse recipe. `received(bytes)`, `peer_closed()`, then `next()`: `Ok(Again(Want::Send))` until `unsent()` is written (`sent(count)`), `Again(Receive)` for more bytes, `Done(Some(event))` or `Done(None)` once no message more comes. `event::Event`: `Began((Method, str, Version))` (a request's method, target, version; a response's answered method, `200 OK`, version), `Header((name, value))`, `Chunk(str)`, after a chunked body `Trailer((name, value))`, `Ended`. `send(event)` writes the other way, framing chunks by the headers sent (chunked over 1.1 when none; a `HEAD` answer, 204 or 304 drops them). It reads chunked bodies and Content-Length, decides keep-alive (`keeps_alive()`), and holds the last bytes received and one line (`held()`), never a body. A malformed message is an `http_wire_error::HttpWireError` pattern |
| `std::http` | no I/O: `Request`, `Response`, `Headers`, `Limits`; `RequestCollector`/`ResponseCollector` fold a session's events into one (`add(event)` gives it at `Ended`; trailers are dropped); `RequestParser` and `ResponseParser` are a session and a collector over bytes (`feed(bytes)` returns how many it used, `needs_more`, `end`, `finish`); `request.send(&mut session)`, `response.send(&mut session)`. Over any `Read + Write`: `exchange::send`, `serve_connection` with a `Handler`, `serve_events` with an `event_handler::EventHandler` (`take(event)` as each comes, `reply(&mut session)` sends the response a piece at a time, `true` while more is to come), for bodies too large to gather. Over TCP: `server::serve(listener, handler, limits)`, `client::get(url)`, `post(url, kind, body)`, `ask(method, url, &headers, body)` (the headers go after `Host` and `Connection: close`, and a `Host` or `Connection` among them replaces that one) |
| `std::sync` | `mutex::Mutex<T>`, x86_64-linux only, holds a `Volatile(T)` in its `seat`: `new(value)`, then through a `&volatile Mutex<T>`: `lock(m)` looks a while and then sleeps until this thread's view is consistent, `try_lock(m)`, `get(m)` gives the `&mut T` while it is, `unlock(m)`, `with(m, f)` runs `f` on the `&mut T` between the two; by value, `into_inner()` gives the `T` back and a drop drops it, locked or not. A function may return with it locked: nobody can lock it again. `arc::Arc<T>` holds a `shared(volatile Counted(T))`: `new(value)`, `get()` the `&const T`, `clone()` (where `!lends_mut(T)`) and a drop each one atomic step on the count, the drop that takes it to zero frees on whichever thread that is, `count()` the handles at one instant, `view()` the `&volatile T` of a `T` that holds a `Volatile`, as `Arc<Mutex<T>>` does. `Arc`, `seat::Seat` and `spin::Spin<T>` are on every platform, as the atomic operations are. `Spin<T>` is a `Seat` looked at until it is free, for what is held a moment and never across a wait: `new(value)`, `with(spin, f)` runs `f` on the `&mut T`, `try_take(spin)`, `into_inner()`; `Arc<Spin<T>>` is how the tasks of one thread share what they change. Proven, no `trustme` above the atomic operations |
| `std::http::session` | no I/O, both ends of HTTP/1: `Session::server(limits)` or `client(limits)` gives `(Session, Ready)`, the pulse recipe; sync `exchange` and the async server drive the same events. `received(bytes)`, `peer_closed()`, then `next()`: `Ok(Again(Want::Send))` until `unsent()` is written (`sent(count)`), `Again(Receive)` for more bytes, `Done(Some(event))` or `Done(None)` once no message more comes. `event::Event`: `Began((Method, str, Version))` (a request's method, target, version; a response's answered method, `200 OK`, version), `Header((name, value))`, `Chunk(str)`, after a chunked body `Trailer((name, value))`, `Ended`. Sending is a chain of sections, each method taking `self` and `&mut session` and giving the next: `ready.respond(s, "200 OK", version)` or `ready.request(s, method, target, version)` → `Heading` (`add(s, name, value)`, `end(s)`) → `.body(s)` → `Body` (`chunk(s, bytes)`, `end(s)`) → `.trail(s)` → `Trailing` (`add`, `end(s)`), each `end` giving the `Ready` back; a header after `.body()` does not compile. The body is framed by the headers written (chunked over 1.1 when none; a `HEAD` answer, 204 or 304 drops it). `Heading`, `Body`, `Trailing` implement `Close`: dropping one is refused, and `close()` abandons the message (`Err(Abandoned)`) with its turn, so nothing more is sent and the driver closes the connection; a refused write loses the turn too. It reads chunked bodies and Content-Length, decides keep-alive (`keeps_alive()`), and holds the last bytes received and one line (`held()`), never a body. A malformed message is an `http_wire_error::HttpWireError` pattern |
| `std::http` | no I/O: `Request`, `Response`, `Headers`, `Limits`; `RequestCollector`/`ResponseCollector` fold a session's events into one (`add(event)` gives it at `Ended`; trailers are dropped); `RequestParser` and `ResponseParser` are a session and a collector over bytes (`feed(bytes)` returns how many it used, `needs_more`, `end`, `finish`); `request.send(&mut session, ready)`, `response.send(&mut session, ready)` give the `Ready` back. Over any `Read + Write`: `exchange::send`, `serve_connection` with a `Handler`, `serve_events` with an `event_handler::EventHandler` (`take(event)` as each comes, `reply(&mut session, Option<Ready>)` sends the response a piece at a time holding its section, giving the `Ready` back when done or idle, `None` while more is to come), for bodies too large to gather. Over TCP: `server::serve(listener, handler, limits)`, `client::get(url)`, `post(url, kind, body)`, `ask(method, url, &headers, body)` (the headers go after `Host` and `Connection: close`, and a `Host` or `Connection` among them replaces that one) |
| `std::region` | x86_64 only. `log::Log` is an append-only byte log many threads share through a `&volatile Log`: `new()`, `append(log, data)` adds `data` unless another writer is at work or it does not fit, `read(log)` gives the published bytes as a `str`, `view(log, have)` at most `have` of them, `observed(log)` how many. Proven, no `trustme` |
| `std::thread` | x86_64-linux only. `both(task, here)` runs `task` on a new thread and `here` on this one, waits for both and gives `(task's result, here's result)`; nothing can outlive the call. Neither may hold a plain `shared` pointer anywhere, nor a `shared(volatile T)` whose value reaches a `&mut` (`shares(T)` asks; the refusal names the field), and the borrow check refuses a writer one of them shares with the other. Each thread allocates from its own lists |
| `std::async` | waiting without threads; see Async. `future::Future`, `map`, `then`, `join`, `select` (keeps the loser), `first` (drops it), `timeout`, `repeat` with `step::Step`, `either::Either` with `choose`, `sleep`, `executor::Executor`, `spawning::Spawning` (an executor whose tasks give `spawn::Spawn`: `Child(future)` spawns a sibling, `Done(value)` ends the task), `block_on`, `virtual_time::VirtualTime`, the `reactor::Reactor` trait, `work::Work` (several kinds of future as one type), `waker::Waker` |
| `std::async::channel` | `Channel<T>::open()` (where `!lends_mut(T)`) gives `(Sender<T>, Receiver<T>)` for the tasks of one thread: `send(value)` never waits, keeps any number of values and gives the value back as the `Err` when the receiver is gone; `is_closed()`; `clone()` another sender. The `Receiver` is a `Future` of an `Option<T>` that goes on, ready again for each value and `None` once when every sender is gone; `next()` is the one-shot form giving `(receiver, value)`; `try_receive()` takes what is there. A send wakes the receiving task through its `Waker`, with no descriptor and no system call. Not for two threads: another thread wakes a task by writing to a `std::epoll::pipe::Pipe` |
| `std::sync::channel` | x86_64-linux only. `Channel<T>::bounded(room)` gives `(Sender<T>, Receiver<T>)`, for a `T` that reaches no `&mut`; the ends cross threads when `T` holds no plain `shared`. `sender.send(value)` sleeps while it is full and gives the value back, `Err(value)`, once the receiver is gone; `try_send` gives `Unsent::Full(value)` or `Closed(value)`; `clone()` is another sender. `receiver.recv()` sleeps while it is empty and gives `None` once every sender is gone and all was received; `try_recv` gives `Vacant::Empty` or `Closed`. Dropping an end hangs up. On a reactor: `receiver.incoming()` is an `Incoming<T>`, a future of the next `Option<T>` that stays in its `Race` slot turn after turn, and gives `None` once at the end; `sender.outgoing()` has `send(value)`, a future of `(Outgoing<T>, Result<(), T>)` |
| `std::async::threaded` | x86_64-linux only. `Threaded<F, R>::run(threads, reactor, fn(tasks: &mut Threaded<F, R>) -> T { .. })`: an `Executor` (`spawn`, `next`, `len`) whose tasks are polled on `threads` other threads, so a task may compute between its waits; this thread keeps the reactor. `pool::Pool<F, T>::run(threads, fn(pool: &const Pool<F, T>) -> U { .. })`: `pool.heavy(compute)` is a future of `Some` of what `compute`, a `CallOnce<(), T>`, gives on one of them, to race beside what a loop waits for; dropping it gives the computation up. A task, a computation and its value cross threads, so none may hold a plain `shared` or reach a `&mut`, and `body` may hold no plain `shared` |
| `std::thread::crew` | x86_64-linux only. `crew(count, work, body)` runs `body` here while `count` threads each run a clone of `work`, and waits for them all |
| `std::epoll` | Linux and Android: the `Reactor` on epoll, and the futures it waits for. `Epoll`, `Driven` (it implements `Close`: `close()` closes its timer and returns the `IoError`), `listener::Listener`, `stream::Stream` (`Stream::connect(address)` without waiting: a refusal shows at the first write), `accept`, `fill`, `write_all`, `send_all`. `stream.split()` gives a `read_half::ReadHalf` and a `write_half::WriteHalf` for two tasks, over the one socket and one watch of it: each task is woken only for its own direction, dropping the `WriteHalf` ends the writing, and the socket closes when both are dropped. `pipe::Pipe::new(pipe)` and `pipe_writer::PipeWriter::new(writer)` put the ends of a pipe, or any descriptor that is read or written and is no socket (`std::process::pipe::Pipe { descriptor }`), on the reactor. `child::Child::new(child)` takes over a child a `Command` spawned, for a task to hold: `stdout` and `stderr` are such `Pipe`s, `wait()` gives its `Exit`, and dropping it kills the program if it still runs and reaps it (`tests/net/child.evg`). `fill` takes a `BufReader` over anything that is `Read` and `waits::Waits` (a `Stream`, a `ReadHalf`, a `Pipe`), `send_all(sink, bytes)` anything that is `sends::Sends` (a `Stream`, a `WriteHalf`, a `PipeWriter`). Each is for any `std::net::address::Address` and IPv4 when none is said: `Listener<UnixAddr>::bind(address)`, `Stream<UnixAddr>::connect(address)` (with `peer_credentials()`) and the same `accept`, `fill` and `write_all` serve a Unix socket. A Unix connect is made or refused in the call, and a listener whose backlog is full is an `Err` whose `would_block()` is true. A `Stream` never waits in `Read::read` or `Write::write`: with nothing to read or no room to write it gives an `Err` whose `would_block()` is true, the peer's end is `Ok(0)`, and a write after the peer closed is another `Err`, never a signal |
| `std::epoll::datagram` | `Datagram::bind(address)`: a UDP socket on the reactor, or with `Datagram<UnixAddr>` a Unix one, `local_addr`. `receive_from::receive_from(datagram, buffer)` receives one datagram into `buffer`'s length and gives back `(datagram, buffer, Result<Received, IoError>)`; `send_to::send_to(datagram, bytes, to)` gives `(datagram, Result<usize, IoError>)`. Each waits on the socket while the kernel would block |
| `std::http::async_server`, `std::http::threaded::workers` | x86_64-linux only. A server is a `Service`: `mut method& call(request: &Asked) -> Answer`, `Answer` a `Future` of the `Response`, so a service answers at once with `ready(response)` or waits on anything its worker's reactor runs (`sleep(..).map(..)`, a fetch), and `OneOf<L, R>` is either of two such futures. `Asked` is the request lent from the connection's bytes: `method`, `target`, `path()`, `query()`, `parameter(name)`, `header(name)`, `headers()`, `body`, and `to_request()` to keep it. `serve_here(listener, service, serving)` serves on this thread; `serve_async(address, workers, service, serving)` starts `workers` threads (`std::thread::available::available_threads()` counts the processors the process may use), each with its own reactor, its own listener on the shared port and a clone of the service, so a service's state is one thread's and needs no lock. `Serving` is the `limits` and the `idle` time after which a connection is closed; `handled(handler)` makes a `Service` of a `Handler`. Requests on one connection are answered in order; pipelined requests, `Content-Length` and chunked bodies, `HEAD`, `Connection: close` and a `Date` header refreshed once a second are the server's work, not the service's `Serving::usual().over(threaded::tls::Tls { identity: identity })`, with an `Arc<Identity>` the workers share, serves the same service over TLS 1.3 through the same `serve_here` and `serve_async`: a connection reads and writes through a `transport::transport::Transport`, the socket itself or `threaded::secured::Secured`, and `welcome::Welcome` is what makes one of each accepted socket |
| `std::http::fetch` | x86_64-linux and Android. `fetch(link, headers, roots)`: a `Future` of a `Result<Response, TransferError>` for one `GET` of an `http://` or `https://` link; connecting, the handshake, sending and reading never block, so it runs as an `Outside::work()` or on any `Executor`. `headers` go with it (a `Range` asks for a piece), `roots` is an `Rc<Roots>` kept across fetches, `.timeout(span)` bounds it. `request(method, link, headers, body, roots)` is the same for any method, `body` sent with its `Content-Length`; `fetch` is its bodiless `GET`. A method, header name or value that could inject a line is refused as `ask` refuses it; `CONNECT` is `TransferError::Tunnel`; a `HEAD` reads no body |
| `std::http::fetch` (limits) | `.limits(Limits { head, body })` caps the response, `Limits::usual()` (1 MiB head, 64 MiB body) by default: a declared length over the cap fails before the body is read, otherwise reading stops at the first byte past it, an `HttpWireError` `HeadTooLarge` or `BodyTooLarge`. A host that is not an address or `localhost` is looked up by the blocking `std::net::dns::resolve`; one with no address is `TransferError::NoAddress`. A poll that has read 16 buffers wakes itself and yields. `TransferError` is a pattern of `Url`, `Unsupported`, `Io`, `Http`, `Tls`, `NoAddress` and `Tunnel`, each holding its own error; a TLS failure is `Tls` printing as its `TlsError`, except a system error, which is `Io` |
| `std::web` | Routing as in axum, over `std::http`. `Router<S>::new().route("/users/:id", get(handler1(show)).delete(handler1(remove))).nest("/api", api).fallback(handler0(missing)).layer(Logging::new()).with_state(state)` gives a `Service`, a `Handler`; `serve::serve(address, service)` runs it on `async_server`. A template segment is literal, `:name` or a last `*name`; segment by segment a literal beats `:name`, which beats `*name`; a path matching with the wrong method is a 405 with `Allow`. The router is a chain of generic structs, dispatched statically |
| `std::web` (handlers) | A handler is a plain function of `&mut S` and up to three extractors, wrapped by `handler0` … `handler3` (one name cannot tell arity): `Path<T>` (`u32`, `u64`, `i64`, `String`), `Params`, `Query<T: FromQuery>`, `JsonBody<T: FromJson>`, `Body`, `HeaderMap`; a failing one answers 400, 415 or 422. It returns any `IntoResponse` (`std::http::into_response`): `Response`, `text(...)`, `html(...)`, `json(value)` (`Json<T: ToJson>`), `Status::NOT_FOUND`, `Status::CREATED.with(body)`, and the `Result` of two of them. A `Layer` has `before(request)`, which may answer, and `after(carry, request, &mut response)`; `Logging` and `Timing` (`Server-Timing`) ship |
| `std::random` | `fill_random(bytes, count)`: random bytes from the system (`getrandom`, `random_get`); false when it has none |
| `std::uuid::uuid` | `Uuid`: 16 bytes. `parse` (an `Option`; the 8-4-4-4-12 text only), `"{id}"`, `text` (an `array(u8, 36)`), `version`, `variant`, `v4()`, `v7(unix_milliseconds)`, both an `Option`, and `v4_from(random)`, `v7_from(unix_milliseconds, random)`, `unix_milliseconds`, `==`, `<`, `hash` |
| `std::regex` | `Regex::compile(pattern)`: RE2 syntax on bytes, matched in time linear in the text (Pike VM, leftmost-first). Gives a `Result<Regex, Error>` (`kind`, a `Fault` pattern, and the byte `at`; `"{error}"` names both). `is_match`, `find` (a `Span`, `span.of(text)`), `captures` (`get(group)`, an `Option<Span>`), `matches` (`for` every match). Literals, `.`, `[a-z]`, `[^…]`, `[[:alpha:]]`, `\d \w \s` and capitals, `\xHH`, `^ $ \A \z \b \B`, `\|`, `( )`, `(?: )`, `* + ? {n} {n,} {n,m}` and lazy `?`. At most 15 groups and 2048 instructions. No Unicode classes, flags or named groups; `.` and classes match one byte, `\xHH` is a byte |
| `std::ui` | `app::App<M>`: `update(message, event, environment)` and `view() -> Node<M>`. `M: Clone` (every `Copy` type is): the runtime clones a message it tells again and moves one it tells last; big data goes in an `Rc`. `node::Node<M>`, `event::Event`. Every platform's `run` takes `start`, given an `environment::Environment`, which `update` is lent too: `faces` (the platform font and the app's own, `faces.add(loaded)`) and `read(name)` (a file shipped beside the program, a `Result` whose `read_error::ReadError` is `Refused` above it, `Unavailable` where the platform says no why, or `Io(IoError)`). See `doc/UI.md` |
| `std::ui::native` | `Layout`, `DisplayList`, `Batch`, `Glyphs`, `software::render`, the GLES2 shaders. `stage::Stage`: an app and its frame, rebuilt only when changed; `copied()` and `unselect()` for the text a `.selectable(colour)` node's selection holds; `repaint(width, height, scale)`, the device-pixel area a software backend draws again, with `software::wipe` |
| `std::ui` (platforms) | wasm32-web: `std::download::fetch::fetch(url)`, `url` a `UrlStr`; `web::run::run(start)`, `start` given the `Environment` and a `tasks::Tasks<W>` (each future the app spawns on it runs on the page's `web::browser::Browser` reactor and its value reaches `update`; `Tasks<Pending<M>>` for none); the font is `font.ttf` beside the program. Android activity: `gles::renderer::Renderer`, `android::run::run(start)`, `start` given the `Environment`, the `Tasks<W>` and the activity's `android::java::Java` (`vm`, `env`, `activity`); see `doc/UI.md`, Tasks. iOS: `ios::run::run(start)`. X11 on x86_64-linux: `x11::run::run(title, start)`, a `Result<(), X11Error>`; Wayland on Linux: `wayland::run::run(title, start)`, a `Result<(), WaylandError>`, drawn on the CPU, and `wayland::accelerated::run::run(title, start)`, drawn with GLES into dmabufs (GBM and EGL on a render node) and on the CPU when the machine or compositor cannot, saying why once on standard error; importing it links the program for glibc's loader (`platform::loader`). `wayland::reel::Reel`: a video's frames (`show(Frame)`, `placed(width, height, fit)`, `scene()`) for any `wayland::painter::Painter`. `Frame` is `Uyvy` or `Rgbx` (red, green, blue, an ignored byte); the web, Android and iOS `run` returns nothing, as the platform calls back after `main` ends. Elsewhere the font is the platform's; the desktops find it through fontconfig's sans-serif preference over the XDG font folders (`desktop_font`) |
| `std::x11` | The X11 core protocol over the local socket, no libX11 or libxcb, every answer decoded totally; each call that can fail gives a `Result` whose error is `x11_error::X11Error`. `connection::Connection::open()` (`DISPLAY`, and `XAUTHORITY`'s `MIT-MAGIC-COOKIE-1` or no auth): `setup` (`screen`, its chosen 24- or 32-bit TrueColor `visual`), `send(request)`, `ask(request)` (a `Reply`; events read meanwhile are kept), `event()` (an `event::Event`, `None` when none waits), `id()`, `close()`; `std::ui::x11::run` reports a failed close as `Closing(IoError)`. `request::Request::new(opcode, data).card8(…).card16(…).card32(…).text(…)` |
| `std::x11` (windows) | `window::Window::open(connection, title, width, height)`, `put(…)` (PutImage in pieces under the request limit); `shm::Shm::open(connection, opcode, bytes)` and `put` (MIT-SHM); `segment::Segment::new(len)`, the System V twin of `std::mem::shared_memory::SharedMemory` (same `Result`, `bytes`, `len`) that MIT-SHM attaches by `id`. `clipboard::Clipboard::open(connection, window)`, `own(selection, text, time)`, `answer(request, longest)` (the `SelectionNotify` and property every `SelectionRequest` gets), `forget(selection)` |
| `std::html` | wasm32-web only. `app::App<M>` (`update(message, event)`, `view() -> Element<M>`), `app::run(app)`, `element::Element<M>`: tags, attributes, text and handlers diffed onto the page's DOM, looked after by the page's CSS; `event::Event`, `fetch::fetch(path)`. See `doc/HTML.md` |
| `std::font` | `font::Font::parse(file) -> Result<Font, font_error::FontError>` (the error names the table that refused and why), which owns the `String`: TrueType (`cmap` 4 and 12, `glyf`, `hmtx`, `kern`), checked; `glyph(character)`, `advance`, `kerning`, `outline`. `pen::Pen`: the glyphs of a line, left to right. `rasterizer::Rasterizer::render(font, glyph, size)`: anti-aliased coverage |
| `std::time` | see Time |
| `std::ml` | Models run in Evergreen, on the CPU, with nothing read or allocated when they run. `onnx::model::Model(read_file("model.onnx"))` is a type made while the program is compiled: ideal code reads the ONNX file with `std::protobuf`, works out every shape, and builds a struct with a `Tensor` for each input and output of the graph, named as the graph names them (what is no letter, digit or `_` becomes `_`), and one for each value in between; `new()` makes one with its constants ready, `model.run()` computes the outputs from the inputs, and `onnx::graph::metadata(file, key)` is a string the file carries, and `numbers::numbers(text)` reads a list of decimal numbers with commas between, as metadata holds a starting state, into the bytes of the nearest `f32`s for a `Weights::over`. `tensor::Tensor(count)` holds `count` `f32`s in `values`, and `count` is part of the type, so a kernel made for a shape takes only tensors of it and proves every index. The weights are the file's own little-endian bytes in read-only data (`weights::Weights`), read in place by the dense kernels (`dense::OutputRows`, `InputRows`), which keep eight sums in vector registers and use `f32x4::mul_add`. Operators: Add, Sub, Mul, Div (broadcast), Pow (a whole power or a half), Relu, Sigmoid, Tanh, Sqrt, Log, Reshape, Flatten, Squeeze, Unsqueeze (no code: the same tensor under another shape), Transpose, Slice (forward steps), Split, Gather (one place), Concat, ReduceSum (neighbouring axes), MatMul by a constant matrix or a stack of them, Gemm (`transB`), GRU (`linear_before_reset`, one sequence, constant start, `activations` of `Sigmoid`, `Tanh` and `Relu`), LayerNormalization (last axis) and Conv (one picture, any groups, strides, dilations and padding). An operator or a form that is not built is a compile error that says which. A model must give every side of its inputs as a number. `math::tanh` is Lambert's continued fraction taken fourteen levels down, which an ideal function folds into a quotient of two polynomials while the program is compiled; `sigmoid` is `(1 + tanh(x / 2)) / 2`, and `ln` the series of its odd powers; each is within a few units in the last place of one. `tests/ml_kernels.evg`, `tests/ml_model.evg`; `examples/digits` is a window to write a digit in, read by a model its `train.py` trains on digits it draws itself |
| `std::protobuf` | A protobuf reader for ideal code: `Message::read(bytes)` takes apart bytes `read_file` gave while the program is compiled, and gives its `fields` in order. A `Field` is a `number`, its `wire` form and a `value` (varint, fixed 32 or 64, unsigned) or `bytes` (length-delimited). By field number: `has`, `number` and `signed` with a default, `bytes`, `message`, `messages`, `texts`, `every`, `signed_run` (packed or one to a field); on a `Field`, `signed`, `zigzag`, `packed`. Bytes that are no message are a compile error that says where (`tests/protobuf.evg`) |
| `std::objc` | Objective-C from an iOS program (`--platform ios/aarch64`). `Class::named("UIScreen\0")`, `Selector::named("bounds\0")`; `class.send(selector, &arguments)` and `id.send(…)` give a `Result<Returned, Refused>`: each message is checked against the method's type encoding first, refused when the receiver lacks the method, the arguments differ or the result cannot be carried. `Arguments::none()` then `.int`, `.long`, `.word`, `.boolean`, `.double`, `.float`, `.point`, `.rect`, `.object(&id)`, `.class`, `.selector`, `.text("…\0")`, `.nil()`. `Returned`: `object()` (an `Option<Id>`), `long()`, `unsigned()`, `boolean()`, `double()`, `float()`, `point()`, `rect()` |
| `std::objc` (objects) | `Id` owns one reference: dropping releases, `clone()` retains, and results are retained or adopted by the ARC method families (`alloc`, `new`, `copy`; `init` consumes its receiver). `Definition::new(superclass, "Name\0")`, `.method(selector, f, "types\0")`, `.class_method`, `.protocol`, `.register()` make a class whose methods are functions of the receiver, the selector and the method's own arguments (numbers, `bool`s or references), each a C entry (`c_pointer`). `Pool` is an autorelease pool; `text::string("…\0")` an `NSString`. See `doc/IOS.md` |
| `std::jni` | Java from an Android activity, with no Java source. `vm::Vm::of(activity)`, `vm.with(fn(env: &const Env) { … })` (the thread attached for the call). `Env`: `find_class`, `text(str)`, `bytes(str)`, `objects(class, count)`, `activity(activity)`, `frame(capacity, f)`. `utf16::encode` and `decode` convert leniently. See `examples/android_jni` |
| `std::jni::local` | `Local<K>`, a local reference (`K` is `Any`, `Class`, `Text`, `Bytes`, `Ints` or `Objects`), deleted when dropped, never outliving its `Env`: `class`, `is`, `narrow<N>()` (checked), `global()`, `call(method, arguments)`, `get(field)`, `set(field, object)` (the object checked against the field's type). `Local<Class>`: `instance_method`, `static_method`, `constructor`, `field`, `call_static`, `construct`, `get_static`, `register(name, signature, f)`, `f` a native method's C entry. `Local<Text>::to_string`, `Local<Bytes>::copy`, `Local<Ints>::native_bytes`; `Local<Objects>`: `len`, `item`, `put`. `Global<K>` may be kept; `local(env)` |
| `std::jni` (calls) | `Arguments::none().int(1).object(&text)` is checked against the signature at each call; every call gives a `Result<_, Thrown>` holding the exception's text; a `Returned` is read with `int()`, `long()`, `boolean()`, `float()`, `double()`, `object()`. A native method is a function of the thread (`Thread`) and the object (`Reference<Any>`) Java passes, then its own arguments: `arrival::Arrival::of(thread)` gives its `Env`, `object(&r)` turns a `Reference<Any>` into a `Local`, `give(local)` hands one back |
| `std::jni::callbacks` | Java calls in through `Callbacks`: `load(env, loader, run, invoke)` loads `CALLBACK`, a class `dex::dex` wrote at compile time, and makes the functions `run` and `invoke` its native methods; `callback(env, id)` is a `Runnable`, `implement(env, interface, id)` any interface, `id(callback)` the id it was made with |
| `std::jni::loader` | `dex_loader(env, file, parent)` and `class_from(env, loader, name)` load another class `dex` wrote |
| `std::jni::dex` | A `Shape` may hold `fields` and `codes`: methods with bytecode bodies (`words`; `called(k)` names its `calls`, `read(k)` the shape's `fields`), for work on a thread Evergreen may not run on, such as a `Binder`'s `onTransact`. A `Coded` named `<init>` or `<clinit>` is a constructor; a shape with its own `<init>` and no `natives` gets no `(J)V` constructor or `id` field, so the framework can make it, as it makes a `NotificationListenerService` from an APK's `classes.dex` |
| `std::str::terminated` | `terminated(text)`: whether a `str` ends in a zero byte, proven, for what C reads up to one |
| `std::crypto` | Primitives for a TLS 1.3 client, from the RFCs, no `trustme`. Bounds and totality are proven; constant time is by construction and review, not proof: no branch and no load index depends on secret data. Signing and secret scalars use ladders and masks; ECDSA verification works on public data and may branch. `hex::encode`, `decode` |
| `std::crypto` (hashes) | `hash::Hash` (`new`, `update`, `finish`, `digest`, `block_size`), implemented by `sha256::Sha256`, `sha384::Sha384`, `sha512::Sha512` (FIPS 180-4), each giving a `digest::Digest` of up to 64 bytes (`as_str`; prints as hex). `hmac::Hmac<H>` (RFC 2104: `new(key)`, `update`, `finish`, `mac`); `hkdf::extract<H>`, `expand<H>` (RFC 5869); `key_schedule::expand_label<H>`, `derive_secret<H>` (RFC 8446 7.1) |
| `std::crypto` (ciphers) | RFC 8439: `chacha20::ChaCha20` (`new(key, nonce)`, `keystream(counter)`, `apply(counter, bytes)`, four blocks at once in `u32x4` lanes), `poly1305::Poly1305` (`new(key)`, `update`, `finish`, `mac`), `chacha20_poly1305::ChaCha20Poly1305` (`new(key)`; `seal(nonce, extra, plain)` gives the text and its tag, `open` an `Option`). `aes_gcm::AesGcm` (`new(key)` of 16 or 32 bytes, `seal`, `open`; NIST SP 800-38D) over `aes::Aes`, bitsliced four blocks to eight `u64` planes with the Boyar-Peralta S-box circuit, and `ghash::Ghash`, whose carry-less products are integer multiplications of bits four apart: no table is indexed by secret data |
| `std::crypto` (curves) | `x25519::x25519(scalar, point)`, `x25519_public_key(secret)` (RFC 7748) over `field25519::Field25519`, five 51-bit limbs whose products are `wide::Wide` pairs of `u64` (`mul_high` where the machine has it). `ed25519::ed25519_public_key`, `sign`, `verify_ed25519` (RFC 8032) over `edwards25519::Edwards25519` and `scalar25519::Scalar25519`. `ecdsa_p256::verify_p256(public, digest, r, s)` (FIPS 186-4; the key uncompressed, `r` and `s` raw, not DER) over `p256_point::P256Point` and `montgomery::Montgomery`, 256-bit residues in 32-bit limbs |
| `std::math::big` | Unsigned integers as 32-bit limbs, least significant first, one limb per `u64`, worked on through `&array_head(u64, n: ideal count)` views, so a stack array and a `Vec` take the same code. Not constant time. `limbs`: `read_big_endian(to, count, bytes)`, `written_big_endian(limbs, count, length)`, `is_zero`, `less`, `equal`, `add_in` and `sub_in` (a shorter run into a longer, giving the carry or borrow), `multiply_into`, `shift_left_in` and `shift_right_in` (under 32 bits); `limbs_of`, `to_big_endian`, `all_zero` for `LIMBS` (128); `LIMB_MASK`. `residue`: the same in Montgomery form below an odd modulus (`montgomery_into`, `modular_add_in`, `modular_sub_in`, `reduce_in`, `double_in`) |
| `std::math::big::montgomery` | `Montgomery(N)`: an odd modulus of at most `N` limbs on the stack, values `array(u64, N)`. `new(bytes)` (an `Option`; leading zero bytes skipped), `number(bytes)`, `into`, `out`, `one`, `mul`, `add`, `sub`, `inverse_of` (Fermat, so the modulus must be prime), `below(&value)`, `lowered`, `power(&base, exponent)` on ordinary values with a `u64` exponent (`x^0` is 1). `modulus::Modulus` is `Montgomery(128)` (4096 bits, RSA); P-384 uses `Montgomery(12)` |
| `std::math::big::natural` | `Natural`: any size, in a `Vec`. `zero`, `from_u64`, `from_big_endian`, `to_big_endian(length)`, `bytes()` (fewest), `bits`, `is_zero`, `eq`, `lt`, `plus`, `minus` (an `Option`, `None` below zero), `times`, `shifted_left(bits)`, `shifted_right(bits)`, `clone` |
| `std::crypto` (verification) | Public keys and signatures only, so these branch freely and are not constant time. `rsa::RsaPublicKey::new(modulus, exponent)` (1024 to 4096 bits, exponent at most 8 bytes), `verify_pkcs1<H>` and `verify_pss<H>` (salt the digest's length) over `std::math::big`'s `Modulus`. `ecdsa_p384::verify(public, digest, r, s)` over `p384_point::P384Point` on a `Montgomery(12)` |
| `std::crypto::ml_dsa` | FIPS 204 ML-DSA, verification only, pure (not HashML-DSA) with the empty context, so it accepts what OpenSSL's `pkeyutl -sign` and BouncyCastle's `MLDSASigner` make. `MlDsa87PublicKey::parse(bytes)` (2592 bytes, else `None`), `key.verify(message, signature)` (4627 bytes); `MlDsa65PublicKey` (1952 and 3309) and `MlDsa44PublicKey` (1312 and 2420) are the same code over another `MlDsaLevel`. The hint is decoded strictly (indices increasing within a row, counts within ω, unused slots zero), so a signature has one encoding. Hashes with `shake::Shake` (FIPS 202: `shake128()`, `shake256()`, `update`, then `finish()` gives a `Squeezed` stream with `byte()` and `bytes(count)`) |
| `std::x509` | `certificate::Certificate::parse(der)`: a `Result<Certificate, X509Error>` (a pattern of empty variants, `alert()` its TLS alert), total on any bytes (DER nesting at most 32 deep): validity, subject and issuer, `alt_names` (DNS names), `common_name`, `key` (`PublicKey`: RSA, P-256, P-384, Ed25519 or `Unsupported`), basic constraints, key usage, extended key usage. Not checked: name constraints (refused when critical), policies, revocation (CRL, OCSP) |
| `std::x509::chain` | `verify_chain(presented, roots, host, now)` builds a path of at most 8 to a root, checking time, CA flag, key usage, path length, server purpose and each signature. A host name matches a DNS name, or the CN when there is no subjectAltName, by RFC 6125 with one whole left-most `*` label. An IPv4 or IPv6 literal host, a trailing dot dropped, matches an iPAddress name byte for byte (`addresses`, keeping those of 4 or 16 bytes), or the CN read as an address when there is no subjectAltName (RFC 6125 §6.4.4), never a DNS name; any other host holding `:`, `[` or `%` matches nothing. `fetch`'s URLs and `std::net::dns::resolve` are IPv4 only, so an IPv6 host arrives only through `Client::over` |
| `std::x509::roots` | `Roots` (`new`, `add`, `from_pem`, `add_pem`). `system_roots::system_roots()` reads the first bundle found under `/etc`, else the first of Android's system stores holding a certificate, `/apex/com.android.conscrypt/cacerts` (Android 14 on) and `/system/etc/security/cacerts`, a PEM file per certificate; certificates a user added are not read |
| `std::tls` | A TLS 1.3 client and server (RFC 8446): TLS_AES_128_GCM_SHA256 and TLS_CHACHA20_POLY1305_SHA256 with X25519; HelloRetryRequest with a cookie, KeyUpdate, an empty Certificate for a CertificateRequest. No TLS 1.2, resumption or 0-RTT; the client sends no certificate and no ALPN. `connect::connect(host, port)` (x86_64-linux) resolves the name with `std::net::dns::resolve`, checks the chain against the system roots and gives a `client::Client<TcpStream>`; `connect_with(host, port, &roots)`; `Client<S>::over(stream, host, &roots)` on any `Read + Write`. An IP literal host is checked against the chain but sent with no server_name (RFC 6066 §3) |
| `std::tls::client` | A `Client` is `Read` and `Write` (so `std::http::exchange::send` works over it); `notify_close()` sends close_notify, after which nothing is written, and `close()` closes the stream under it (a `Client` over a stream that must be closed must be closed); `suite()` names the cipher suite. A failure is a `TlsError` (`session.failure`); a read gives 0 at close_notify, and a connection ending without it is `ClosedEarly` during the handshake and `Truncated` after. `TlsError` is a pattern: `Io(IoError)`, `Alerted(u8)` and `Certificate(X509Error)` hold their cause, the rest nothing. Records are length-checked before anything is allocated, and a bad peer gets an alert, never a panic. Keys are not wiped after use; constant time is `std::crypto`'s |
| `std::tls::server` | `Server<S>::begin(stream)` on any `Read + Write`, then `advance(&identity)` takes the handshake as far as the stream allows (an `Io` error, as a stream that would block gives, leaves it whole to advance again) until `ready()`; from then it is `Read` and `Write`. `identity::Identity::from_pem(certificates, key)` reads the chain and an RSA key (`PRIVATE KEY` or `RSA PRIVATE KEY`; 2048 to 4096 bits), and `speaking("http/1.1")` adds a protocol it answers ALPN with, in the order it prefers them. It signs with RSA-PSS and SHA-256, offers TLS_AES_128_GCM_SHA256 before TLS_CHACHA20_POLY1305_SHA256, asks a client that lists X25519 without a share for one (HelloRetryRequest), and refuses a client without TLS 1.3 (alert 70), without a shared suite, group or RSA-PSS (40), or whose ALPN names none of its protocols (120). No client certificates. `session::Session<S>` is what `Client` and `Server` share once the handshake is done: records, KeyUpdate, close_notify |
| `std::crypto::rsa_key` | `RsaPrivateKey::from_pkcs8(der)` and `from_pkcs1(der)` (two primes of one length, 2048 to 4096 bits); `sign_pss<H>(message, salt)` signs with the Chinese remainder theorem and gives the signature only once it verifies under the public key, so a fault in one half leaks nothing. The exponentiation reads its table whole for every window and the reductions take the same steps whatever the numbers (`Montgomery::power_of`, `residue`), so time tells nothing of the key; the key is not wiped after use |
| `std::tls::client` (engine) | Sans-io: `Client<S>::start(stream, host)` queues the ClientHello and `advance(&roots)` takes the handshake as far as the stream allows, so a stream erroring mid-way (a non-blocking socket's would-block) leaves it whole to advance again. An I/O error from `read`, `write` or `flush()` is the stream's and does not fail the `Client`. Sealed records wait in an outbox until written: at most one record of data, one KeyUpdate answering any number of requests, one close_notify however often `notify_close()` is called. A KeyUpdate the server asks for goes out before the next record of data |
| `std::tls::client` (limits) | More than 32 records in a row without data, or a third change_cipher_spec, ends the connection, so a peer cannot keep a poll busy. Two are allowed on purpose: RFC 8446 §5 has a client drop them before the server's Finished, and while a compliant server sends one (Appendix D.4), some send one after a HelloRetryRequest and again after the ServerHello |
| `core::integer` | `power(T)`, `digit_counter(T)`: `const pow = power(u64);` |

### Time

Each kind of time is its own type, one module each under `std::time`, so
mixing them is a type error and none holds a field it does not use.

| Type | Holds | Notes |
|------|-------|-------|
| `Nanoseconds` … `Days` | `count: i64` | `Duration(nanoseconds per unit)`. `+ - * /` and comparisons within one unit; `into_nanos()`, `into_micros()`, `into_millis()`, `into_seconds()`, `into_minutes()`, `into_hours()`, `into_days()` multiply or divide by a constant the compiler works out (towards zero); there is no `as` between units. Prints as `90s` |
| `Instant` | monotonic nanoseconds | `now`, `elapsed`, `later - earlier` is `Nanoseconds` |
| `Timestamp` | UTC seconds since 1970 and a nanosecond | `now`, `from_unix`, `utc`, `at(offset)`, `+ Nanoseconds`, `try_add`, `-`; prints and parses RFC 3339 |
| `Date` | a day number | `new(year, month, day)`, `civil`, `weekday`, `epoch_day`, `add_days`, `-` is `Days` |
| `TimeOfDay` | hour, minute, second, nanosecond | `new`, `second_of_day` |
| `DateTime` | a `Date` and a `TimeOfDay`, no zone | |
| `Offset` | seconds east of UTC, at most 25:59:59 either way | `new(minutes)`, `from_seconds`, `utc`, `seconds`, `rounded` (to the nearest minute, half away from zero, clamped to ±25:59); `parse` reads `Z`, `±hh:mm` and `±hh:mm:ss`; prints its seconds when it has some |
| `OffsetDateTime` | a `DateTime` and its `Offset` | `timestamp`; prints and parses RFC 3339, printing the offset rounded to the minute, and `Z` when that is zero |
| `Zoned` | a `Timestamp`, its `TimeZone`, and the `DateTime` and `Offset` they give | `now`, `new(at, zone)`, `DateTime::to_zoned(zone, choose)`, `from_local(local, offset, zone)`, `with_zone`, `checked_add`; `timestamp`, `zone`, `offset`, `datetime`, `date`, `time`, `year` … `second`, `weekday`; prints and parses RFC 9557 |
| `tz::time_zone::TimeZone` | an `Rc` of a zone, cheap to `clone` | `utc`, `fixed(offset)`, `tzif(name, bytes)`, `posix(spec)`, `get(name)`, `system`; `to_offset(at)`, `info(at)` (a `ZoneInfo`: offset, `dst`, abbreviation), `to_ambiguous(local)` (`Unique`, `Gap` or `Fold`), `name`, `is_fallback` |

Facts keep every value valid: a `Date` is any day of the years 0000 to 9999,
so its only fact is `number <= 3652424`, and `civil()` is proven to give a
year of four digits, a `Month` of 1 to 12 and a day of 1 to 31. A `Timestamp`
lies between 0000-01-02T01:59:59Z and 9999-12-30T22:00:00Z, 25:59:59 inside the
calendar's ends as Jiff's is, so it has a civil date at every offset. Whatever
takes outside input returns an `Option` or a `Result`. The package has no
`trustme`.

`std::time::tz` keeps instants and zones apart, as Jiff does. `TimeZone::tzif`
reads TZif versions 1 to 4 (RFC 8536) from untrusted bytes: a version 2 or
later file is read from its 64-bit block, its 32-bit header only checked for
its magic, version and length, and its POSIX footer gives the times past the
last transition. A file with leap second records (the `right/` zones) is
refused, since nothing here counts leap seconds. `posix` reads a TZ string with
the RFC's extensions (`<+0330>-3:30`, `Jn`, `n`, `Mm.w.d/time` with hours from
-167 to 167). Both refuse what does not add up with a `ZoneError` and never
panic. An offset keeps its seconds, so New York's LMT is exactly -4:56:02 and
Monrovia's -0:44:30 is not rounded. `to_ambiguous`
tests every offset in effect within 26 hours of the local time: two that fit
are a `Fold`, one is `Unique`, none is a `Gap`.

`database::Database` looks a name up, after checking it is a relative ASCII
path of at most 255 bytes with no `.` or `..` part. `Database::system()` uses
the system's own zones where it has them, as Jiff does: `$TZDIR`,
`/usr/share/zoneinfo` and `/etc/zoneinfo` on Linux and iOS, Android's packed
`tzdata` file (read at the first lookup that needs it), and the bundled copy
only on the web and WASI. A file that does not parse is passed over for the
next place. `Database::bundled()` asks for the bundled copy anywhere. A
database keeps each zone it finds, so a second `get` of a name shares the
first one's `Rc`; `TimeZone::get` uses a new `Database` each call.
`bundled.evg` holds every IANA zone packed as Android packs them, written by
`tools/tzdata.py` from the host's zoneinfo, with the release and zic's fat or
slim form in `TZDATA_VERSION` and `TZDATA_FORM`. The compiler decodes it
(about half a second) only for a program that reaches it, which adds about
455 KB.

`TimeZone::system()` never fails: `TZ` (a path, a `:name`, a name or a POSIX
string), then `/etc/localtime`, the `persist.sys.timezone` property in an
Android shared object, or the browser's zone through the bundled copy and
otherwise its offset at each instant. When none of these gives a zone it is
UTC with no name and `is_fallback()` true. Each platform's `zone.evg` gives
`local_zone`, `system_database`, `packed_file`, `directory_zone` and
`browser_offset`, so a target compiles only its own reader; the zoneinfo and
Android readers they share are in `std/time/tz/files.evg`.

A `Zoned` is an instant in a zone, as Jiff's is: it keeps the civil
`DateTime` and `Offset` of its `Timestamp` in its `TimeZone`, worked out once
when it is made, so its accessors only read. `DateTime::to_zoned(zone, choose)`
picks an offset for a local time with a `Disambiguation`, Jiff's four:
`Compatible` moves a time in a gap forward by the gap's length and takes the
earlier of a fold, `Earlier` and `Later` take that one of either, and `Reject`
gives `ZonedError::Gap` or `Fold`. `with_zone` is the same instant elsewhere,
and `from_local(local, offset, zone)` is the instant of `local` at `offset`
shown in `zone`, whatever offset the zone has there. `checked_add` adds a `Nanoseconds` to the instant, so a day of 24 hours across
a change of offset lands on a different wall clock time
(2024-03-09T12:00-05:00 plus 24 hours in New York is 2024-03-10T13:00-04:00);
calendar arithmetic that keeps the wall clock is not here yet.

A `Zoned` prints as RFC 9557, `2024-03-10T03:30:00-04:00[America/New_York]`,
the offset rounded to the minute. A zone with no name (a fixed offset, a POSIX
rule, the browser's offsets or the fallback) is written as its exact offset at
that instant, `+05:30[+05:30]` or `+05:30[+05:30:15]`, so the instant comes
back whole. `parse` looks the name up in a new `Database::system()` each call,
so text parsed often should go through `parse_with` and a database kept
between calls; `UTC` is always found. The text needs exactly one zone
annotation, which may be critical (`[!America/New_York]`); later `[key=value]`
annotations are skipped unless they are critical, and anything else in
brackets (a second zone, `[]`, `[!]`, brackets inside brackets, an `=` in the
zone) is `ZonedError::Syntax`. Inside brackets an offset is `±hh:mm`, or
`±hh:mm:ss` as this library prints an offset with seconds. The zone wins and
the offset must agree with it, as Jiff's default does: an offset that is not
one the zone has at that local time (including any offset in a gap) is
`ZonedError::Conflict`. An offset written without seconds also agrees with a
zone's offset that rounds to it (Temporal's minute matching); one written with
seconds must be exact. `Z` and `-00:00` mean the local offset is unknown
(RFC 9557): the instant is exact and the zone only shows it.

A layout is read by the compiler. `formatter` and `parser` return a function
that knows the width of its text and where each digit sits:

```evg
const american = formatter(Date, "%m/%d/%Y");
const compact = parser(DateTime, "%Y%m%d %H%M");
```

`%Y %m %d %H %M %S` and `%f` (nanoseconds) are fixed-width numbers and `%%`
is a percent sign. An unknown directive, `%H` on a `Date`, or a parser that
leaves part of its type unread is a compile error.

### Async

There is no `async` in the language. A wait is a value:

```evg
trait Future {
    type Out;

    mut method& poll(context: &mut Context) -> Option<Out>;
}
```

`poll` returns nothing while it waits, having told the `Context` what will
end the wait: `wake_at(time)`, or `wake_on(source, &mut watcher)` for a
`Source` (a descriptor, or a download in the browser); `watcher`, an
`Option<Task>`, remembers which task the source is already watched for, since a
watch lasts. Or it keeps `context.waker()`, a `Waker` whose `wake()` has the
task polled again: what another task of the same thread does, as a channel's
send, wakes it so, with no descriptor. A future is polled again only when one
of those happens.

Futures are built from others, as plain generic structs with no allocation
and no dynamic dispatch. The first five are `Future`'s own methods, so they
chain (`sleep(span).map(f).timeout(limit)`). A function passed to one is any `Call`:

| | |
|---|---|
| `a.map(f)` | `f` of `a`'s value |
| `a.then(f)` | `a`, then the future `f` makes from its value |
| `a.join(b)` | both, as a tuple |
| `a.select(b)` | whichever is first, beside the other still unfinished: `Either<(A::Out, B), (A, B::Out)>`; `block_on` or poll the loser to keep waiting on it |
| `a.first(b)` | the same race over one output type, giving only the winner's value; the other is dropped |
| `select([(a, (value) { .. }), (input.next(), (line) { .. })])` | the first of several futures to be ready, with the code beside it run on its value, as one future. Each case is a future and a block that names the value; the `select` takes the futures over, every case gives what the first gives, and nothing runs until it is polled, so `block_on(select(..), &mut reactor)` waits for it and `.then(..)` follows it. A block holds what it uses as an anonymous function does, and gives a value instead of leaving with `return`, `?` or `break` |
| `SelectOf([A, B, C])`, `FirstOf([A, B, C])` | the types `a.select(b).select(c)` and `a.first(b).first(c)` make, named from a list of any length; their `where` asks each to be a `Future` and, for `FirstOf`, one output type |
| `a.timeout(span)` | `a`'s value, or none after `span` |
| `AnyOf<F>` | any number of futures of one type (`push`, `take`, `len`): the first ready leaves the set and gives its value, the others staying in it to add to and race again; an empty set is never ready |
| `Race([("input", Reading), ("jobs", AnyOf<Job>)])` | futures of any types raced in place, each a field named by its slot: the first ready finishes it as the variant named for it with a capital, `Input(value)`, every slot staying in the race to go on; `match drive(&mut race, &mut reactor) { Input(read) => .., Jobs(done) => .. }` is one flat match (`tests/race.evg`) |
| `repeat(start, body)` | the loop with a wait in it: `body(state)` is a future of a `Step`, `Step::Again(state)` or `Step::Done(value)`; a poll takes at most 32 turns and then yields, `.turns(n)` sets another `turns::Turns` (never 0) |
| `Either<A, B>::Left(a)`, `Right(b)` | either of two types of future in one type, a pattern of `Left` and `Right` that is a `Future` when both are; gives an `Either<A::Out, B::Out>` |
| `choose(right, state, left, other)` | the `Either` of `left(state)` or, when `right`, of `other(state)` |
| `Work([("tick", Tick), ("wire", Wire)])` | futures of several types as one type, for an executor's tasks: a pattern with a variant per kind named for it with a capital, `Job::Wire(wire)`, that is a `Future` of the one type every kind gives; a poll is one `match` and a direct call |
| `sleep(span)` | the `Instant` it woke |

A future owns what it works on and gives it back: `fill(reader)` gives
`(reader, count)` and `write_all(reader, bytes)` gives `(reader, failed)`,
for a `BufReader<Stream>`; `accept(listener)` gives `(listener, stream)`.
`std::http::fetch::fetch(link, headers, roots)` gives a `Response` over HTTP or HTTPS.
A future written by hand is a struct with a `poll`; inside it, `poll_fill`,
`Stream::send` and `Listener::accept` are the same waits without the moves.

`Executor<F, R>` runs any number of tasks of one type `F` over a reactor
`R`: `Epoll`, or `VirtualTime` in a test. `spawn(future)` adds one and gives
its `Task`, `cancel(task)` takes one out unfinished and gives the future back
to drop or keep, and
`next()` runs them all until one finishes and returns its value, so the
program is a loop that owns whatever the tasks share:

```evg
let event = executor.next();
while event is Some {
    ...
    executor.spawn(...);
    event = executor.next();
}
```

A task that spawns siblings runs on `Spawning<F, R, T>` instead: its `poll`
gives `Spawn::Child(future)` to spawn one beside it and be polled again, or
`Spawn::Done(value)`, which `next()` returns.

`block_on(future, &mut reactor)` runs one, and `drive(&mut future, &mut reactor)` runs one in place, leaving it with its caller, as a `Race` raced again each turn is; both hand the reactor every watch asked for, the last poll's too, so what is raced again stays watched. `examples/async_http/echo/` is
the same loop written with `repeat` and by hand.

Work that would hold the thread goes to others. `Threaded` runs a whole program
of tasks on workers, each one thread's at a time: it is sent to a worker by
value, and comes back done or with what will wake it. A loop that must stay on
its thread, as one that draws, races a `Pool`'s `heavy(compute)` instead. What
runs on its own and reports as it goes, a camera or a decoder, is a thread
holding a `Sender`, and an `Incoming` is its slot in the loop's `Race`.

Integers have `parse`, `format`, `hash`, `min`, `max`, `count_ones`, and
signed ones `abs`. `text[i]` on a `str` panics past the end.

A library that needs a system call the platform lacks imports it from a
platform file other platforms do not have: `std::net` uses
`platform::sockets`, so a wasm32-wasi program that names it does not compile.
An item that exists only on some targets carries a `#[cfg(...)]` instead.

`grep trustme std` is short: the allocator (`std::alloc`: `Global::try_allocate`, `Global::free`, `try_resize`;
`free` and `std::mem::box` are proven casts of owned memory; `mem::block_at`, a 16-byte load, and the 16-byte stores of
`mem::initialize` and `zeroed` are proven wide views), `mem::fill` (one `rep stos`
of a value of 1 byte, or of 2, 4 or 8 where `machine::has::WORD_FILL`; its `where` is
that size and room for the items, and `*value` refuses a type that is not `Copy`; so
`Vec::filled` of such a type is one instruction),
`Global::keep` (a `Leaked<u8>` kept for good as a `str`: `doc/ALLOCATORS.md`, "Leaking"), and the system views on Linux: `net::local::receive_message` (`recvmsg` with one
buffer and room for passed descriptors), `net::local::send_message` (`sendmsg` of
one buffer and those descriptors), `SharedMemory::new` (a sealed
memfd mapped as `len` zero bytes) and `Mapping::readable` (a descriptor mapped read-only as `len` bytes), and `std::jni`, whose 49 are the JNI calls themselves. The rest of `std` is checked. What the system promises is stated in `platforms/`, not in
`std`, except for JNI: `doc/LOGIC.md`, "What is trusted".

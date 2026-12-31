# Patterns

A pattern is a set of variants, each with at most one payload. It is not a
kind of storage: a pattern is a facade that an ordinary type implements by
meeting a contract, and the prover sees only that type's fields and facts.

## Source

README3, "Patterns": `type Option<T> pattern { Some(T), None }`; "`value is
Ok` tests a variant and `value as Ok` extracts the payload once the variant
is proven; `match` is sugar over those two"; "you can choose how to
implement them", with per variant `fact active`, `make`, `is`, `get`, and
"you need to prove one and only one variant is active at a time". README:
"by default we use a Rust-enum implementation", a struct of a union and a
tag whose fact says which member the union holds.

Where those fragments are spelled differently from the rest of the
language today, today's spelling is used: `type Name = …;`, `fact name =
…;`, `ensures` for what a function promises, `impl Facade for Type`.

## Declaring one

```evg
type Shape = pattern {
    Circle(usize),
    Square(usize),
    Empty,
};

type Option<T> = pattern { Some(T), None };
```

`Shape` is a type, the default representation, and is all most programs
need. A variant is made by the member of its name:
`Shape::Circle(3)`, `Shape::Empty()`, `Option<usize>::Some(1)`.

## Using one

```evg
fn area(figure: Shape) -> usize {
    match figure {
        Circle(radius) => 3 * radius * radius,
        Square(side) => side * side,
        Empty => 0,
    }
}
```

| | |
|---|---|
| `value is Circle` | a `bool`: the variant's test. In a proposition it is the variant's `active` |
| `value as Circle` | the payload, moved out of `value`. The obligation is `value is Circle` |
| `&value as Circle`, `&mut value as Circle` | a reference to the payload in place, as writable as the one given |
| `match place { … }` | one arm per variant, or `_` last for the rest. An arm is `Name => expression` or `Name(payload) => expression`; one that ends in a block needs no comma |

`match` is an expression. It binds a payload by moving it out of the place;
`match &place` and `match &mut place` bind references instead. A payload
that is `Copy` is copied, so the place stays whole.

## In a proposition

README3, "Outcomes and panics": `ensures match old(self) { Ok(x) => result
== x, … }`, "`match` in a proposition takes a pattern value, binds payloads,
and must be exhaustive".

```evg
fn some(value: T) -> Self ensures result is Some && (result as Some) == value

method or_panic() -> T
    ensures match old(self) {
        Ok(value) => result == value,
        Err(_) => false,
    }
```

- `value is V` is the variant's `active`.
- `value as V` is the payload: the body of the variant's `take`, read as a
  proposition about `value`. For the default representation that is
  `value.payload as P`, so it means something only where `value is V`, by
  the rule for `as` on a union (`doc/LOGIC.md`, "Equality"): reading the
  payload of another variant proves nothing. A `take` that is not one
  expression a proposition can hold is refused at the read.
- `match` is each arm under its test: `(value is A => a) && (value is A ||
  ((value is B => b) && …))`, with the payload names bound to `value as A`.
  The arms are propositions. It must name every variant or end in `_`;
  this is checked by name, with nothing to prove.

The default representation promises what a hand-written one would: a
variant's `make` `ensures (result as V) == payload`, its `take` `ensures
result == (old(self) as V)` and its `get` `ensures plane(result) ==
plane(self.payload)`.

## What `match` is

The parser rewrites it, so nothing after the parser knows the word:

```evg
if figure is Circle {
    let radius = figure as Circle;
    3 * radius * radius
} else if figure is Square {
    let side = figure as Square;
    side * side
} else {
    <prove: figure is Empty>
    0
}
```

The last arm is the `else`. That it is the only variant left is an
obligation, proven from the tests that failed and the type's facts, so a
`match` that leaves a variant out is refused by the prover:
``this `match` does not cover every variant``. With `_` there is nothing to
prove. A scrutinee that is not a place (a call, say) is first bound to a
hidden local. An arm that is a statement (`return`, an assignment) is
written as a block.

A `match` that is a function's last expression would be a value joined
over every arm, and a goal through a joined value needs a case split per
arm. So a function with an `ensures` returns from each arm of its last
`if` instead, and the promise is proven once per arm from that arm's
value. This holds for any `if`, not only one a `match` wrote. A `match`
bound with `let` is still a join: two arms prove, eight do not, and the
answer is the one given for `if` today, a helper function.

## The default representation

`pattern { Circle(usize), Square(usize), Empty }` is written out by the
parser as the struct a person would write, the one `std::option` is today:

```evg
struct {
    payload: usize | usize | shape(usize | usize);
    tag: u8;
} where {
    fact tagged = self.tag < 3;
    fact Circle = self.tag == 0 => typeof(self.payload) == usize;
    fact Square = self.tag == 1 => typeof(self.payload) == usize;
    fact unheld = (self.tag != 0 && self.tag != 1) => typeof(self.payload) == shape(usize | usize);
}
```

The slot of a variant with no payload is room for a payload, empty:
`shape(P)` of the payloads' union, never `()`. A pattern whose variants all
carry a payload has no such member (`Result` is `T | E`), and one with no
payload at all has `payload: ()`.

with, per variant, the members of the contract below (`active` is
`self.tag == 0`, `take` is `self.payload as usize`, …) and a `drop` that
drops the payload the tag names.

A pattern of two variants is laid out the same way. Its second variant is
the one that is not the first, so its test is `tag != 0` and it needs no
`tagged` fact: `Option<T>` is `payload: T | shape(T); tag: u8;` with
`tag == 0 => typeof(payload) == T` and `tag != 0 => typeof(payload) ==
shape(T)`. A test of a byte against 0 is a test of the byte itself, so it
costs what a test of a `bool` does.

On the default representation `value is V` in code is the tag test
itself, not a call: the parser wrote both from one expression. The fields are open: `figure.tag` and
`figure.payload` are ordinary fields, and a write to either is checked
against the facts like any other. The type is `Copy` when its payloads
are: the `drop` the parser wrote does not by itself make the type an owner,
where one written by hand does.

## The contract

Any type may implement a pattern, in its own file, like a trait:

```evg
type Slot = struct {
    raw: u32;
};

impl Option<Id> for Slot {
    method& variant() -> Option<Id>::variant {
        if self.raw != 0 {
            return Option<Id>::variant(Option<Id>::variant::Some);
        }
        Option<Id>::variant(Option<Id>::variant::None)
    }

    impl Some {
        fact active = self.raw != 0;
        fn make(id: Id) -> Self { Self { raw: id.number } }
        method take() -> Id { Id { number: self.raw } }
    }

    impl None {
        fact active = self.raw == 0;
        fn make() -> Self { Self { raw: 0 } }
    }
}
```

| Member | Signature | The compiler adds |
|---|---|---|
| `fact active = p;` | a proposition about `self` | |
| `make` | `fn make(payload: P) -> Self` | `ensures result is V` |
| `take` | `method take() -> P` | `where self is V` |
| `get` | `method& get() -> &P` | `where self is V` |
| `variant` | `method& variant() -> Pattern::variant`, once, beside the variants | `ensures result == Pattern::variant::V <=> self is V` for each variant |

`active`, `make` and `variant` are required. A pattern declares the type
`variant` among its members: a `usize` that is one of the constants it holds,
one named for each variant and numbered from 0 as they are declared
(`Option<T>::variant::Some` is 0, `Option<T>::variant::None` is 1).
`variant()` says which one a value is, so `value is V` is that number
compared with `V`'s, and a `match` can read it once and jump; the default
representation's is its tag. A type that implements two patterns writes
one in each `impl`. A pattern's own members cannot be named `variant`. `take` is what `as` and a `match`
by value call, `get` what they call through a reference; a representation
gives the ones it can (`Slot` holds no `Id` to lend, so it has no `get`),
and a use of one it lacks is an error at the use. The added clauses are
proven against each body like any contract, and are all a caller knows.

Once per `impl`, the compiler proves that exactly one variant is active for
any value of the type, from the type's facts alone: some variant is, and no
two are. The proof is the body of a member the parser adds,
`single_variant_active`. The variants and their payload types must be the
ones the pattern declares.

`Slot` now has `Slot::Some(id)`, `slot is Some`, `slot as Some` and
`match slot { … }`. The default representation is the same contract
written by the parser, and proves nothing more.

## Moves, borrows and drop

- `value as V` and a by-value arm call `take`, which takes `self`: the
  whole value is consumed and the payload is what is left of it. An arm
  that binds nothing leaves the value alone, to be dropped as usual.
- Through a reference `get` lends the payload. It returns `&P`, so one
  `get` serves readers and writers (Perfect references).
- The default representation's `drop` tests the tag and drops that
  payload. A custom representation writes its own `drop` if it owns.

## What the verifier sees

Calls to `variant`, `take` and `get` with their `where` and `ensures`, struct
facts, and `if`. There is no pattern in the lowered program, no new
instruction and no new term in the prover. A variant's `active` is a
`prop` of one argument, unfolded where `is` appears in a proposition.

One rule of the verifier was widened for `get`. A function that returns a
`&T` into a struct with facts proves them for whatever the caller writes
there. When the reference is to one member of a union (`&self.payload`
returned as a `&P`), the caller can only write a `P`, so the union still holds a `P`
afterwards. A `&mut P` handed to a call was already treated this way.

## In the compiler

| File | What |
|---|---|
| `parser` | `pattern { … }` to a `STRUCT` node and its members; `match` to `if`, `is`, `as` and one obligation; `impl Variant { … }` inside an `impl`; the added clauses |
| `declaration` | a variant's `make` lists its `active`, `take` and `get`, and the `variant` that numbers it with its constant there |
| `lowering` | `is` (`variant()` compared with the variant's constant, or `active` unfolded in a proposition), `as Variant` (`take` or `get`), `impl Pattern for Type` checked in `conform` |
| `verifier` | two messages, and the rule above |

| `variants` | a constant of a pattern: the default `make` of constants, and `is` and `as` computed from the members above |

To the rest of the compiler a pattern is a struct by the time it runs.
The seed reads `pattern { … }`, `is`, `as Variant` and `match` in code, and
skips propositions as it always has, so the compiler and `std` may use
them.

## Cost

| Pass | A program with no pattern | A pattern |
|---|---|---|
| Parse | a word compared per expression (`is`, `match`, `pattern`) | the default representation is about 40 nodes per variant |
| Evaluate | nothing | the type is a struct |
| Lower | one member lookup for `as Name` on a place whose type is known | `match` is an `if` chain |
| Verify | nothing | per `match`, one obligation; a generic pattern's members are verified once |
| Emit | nothing | a compare and a jump per arm |

Compiling the compiler as it was before patterns takes 6800.2M instructions
with the old compiler and 6803.0M with this one. An eight-variant pattern
adds 9.7M to a 114M compile of an empty program, and a `match` over it
7.1M; the same message type written by hand with an `if` chain adds 8.0M
for both.

With `Option` and `Result` as patterns the compiler compiles itself in
6,467.6M instructions against 6,460.9M before (+0.1%), `examples/hello.evg`
in 69.9M against 70.0M, and AoC days 8, 9 and 10 run in the same 134.8M,
38.2M and 78.1M. Of the 1,016 programs `verify.sh` builds, 983 are the
same bytes as before; the rest use `pattern` themselves or `&place as
Some` where they borrowed the field.

## Converted

| | Before | After |
|---|---|---|
| `examples/html/{shuffle,stopwatch,todo}/message.evg` | 54 lines | 11 |
| the three `update`s that read them | 47 | 53, each a `match` that covers every message |
| `std/async/step.evg`, `either.evg` | 68 | 2 |
| `OneOf`, since folded into `impl Future for Either` | 40 | 20 |

| `std/option.evg` | 117 | 93: `type Option<T> = pattern { Some(T), None };` and its methods |
| `std/result.evg` | 104 | 83: `type Result<T, E> = pattern { Ok(T), Err(E) };` |
| every `.present`, `.ok` and `.value as T` on one, about 520 lines | | `is Some`, `is Ok`, `(result as Some)` |

`Option<T>::Some(x)` and `Result<T, E>::Err(e)` are the variants' `make`.
The layout is what it was: `size_of(Option<u64>)`
is 16, and no payload has a niche.

The members of `Option` and `Result` read their own open field
(`self.payload as T`) where a user writes `held as Some`. A member that
called `take` would no longer be a leaf, and the inliner splices only
leaves into callers that are already large: +0.8% on compiling the
compiler.

## Not built, and questions

1. **Representation chosen by the payload.** README3 writes `impl<T>
   Option<T> for T where T is PointerLike with OptionPointerLike<T>`: the
   type `Option<&u8>` would itself become the niche representation. Here
   `Option<T>` always names the default representation and another type
   implements the facade (`impl Option<Id> for Slot`). Choosing by payload
   means `Option<T>`'s layout is unknown inside a generic checked once.
2. **`get` and `take`.** README3 gives one `get`. Moving a payload out and
   lending it are different operations on a custom representation, so
   there are two; the names are today's (`Option::take`, `Vec::index`).
3. **`Shape::Empty()`** has the parentheses of the `make` it is.
4. **One payload.** `Rect(usize, usize)` is `Rect((usize, usize))` and
   `Rect(sides) => …` today.
5. **The payload promises of a custom representation.** The three
   `ensures` above are written for the default representation only. A
   custom one states its own; the compiler could add them to every `impl`
   whose `take` is one expression. `panic` as an arm (README3's `Err(_) =>
   panic`) waits for `panic` in propositions.
6. **A pattern as a bound** (`<O: Option<T>>`): the contract would need
   `active` as an abstract proposition of a trait.
7. Nested patterns in an arm (`Some(Circle(r))`) and guards.

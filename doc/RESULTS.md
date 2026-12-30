# Results that cannot be written

A closure's type has no name, and a combinator's type holds its closure's
type, so `fill(reader).then(fn ...)` has a type nobody can write. Two
features let a function return one anyway: a result type the body gives,
and associated types in traits.

## `-> infer`

```evg
fn adder(by: usize) -> infer {
    fn(value: usize) -> infer { value + by }
}

fn turn(reader: Reader) -> infer {
    fill(reader).then(fn(filled: (Reader, Result<usize, IoError>)) -> infer {
        ...
        write_all(reader, bytes).map(fn(written: (Reader, Option<IoError>)) -> infer { ... })
    })
}
```

A function, method or anonymous `fn` that writes `-> infer` returns what
its body gives. `infer` is a word only there, straight after `->`; anywhere
else it is a name like any other. With no `->` a function returns `()`, and
a body that gives a value is refused: ``expected `()`, found `usize`: this
function writes no result type; write `-> infer` or the type``. An anonymous
`fn` follows the same rule; none in the tree relied on anything else.

Jordan's ruling, 2026-12-23: "I'd like a keyword. Like infer perhaps". The
word is read in one place in each parser (`Parser::function`,
`inferred_type` in `grammar.js`), and the seed does not read it at all,
since `compiler/` and `core/` do not use it.

### Rules

- **One type.** The first `return value;` or the last expression gives the
  type; every other must give the same one. Each `fn` written is a type of
  its own, so two different closures cannot be returned from one function.
- **`()` at once.** A body with no last expression, or whose last expression
  is an `if` without `else`, returns `()` and nothing is worked out. A body that only panics returns `never`.
- **What callers know: the type, all of it**, as if it had been written:
  its size, whether it is `Copy`, its `Drop`, its fields and members, the
  traits it implements. For a closure that is its `call` and its captures.
  It is decided once, when the function is lowered, and kept in the
  function's signature. A call reads the signature and never the body, as it
  reads the inferred `modifies`.
- **Generics.** A generic is still checked once. Its result is worked out
  for the abstract parameters there, and again for each type it is applied
  to, since each is lowered anyway. `fn twice<F: Call<usize, usize>>(f: F,
  start: usize) -> infer { f(f(start)) }`.
- **Naming it.** A caller that must write it, for an `Executor<F, ...>` or
  a field, writes `returnof(f)` (below) or takes it as a type parameter:

  ```evg
  fn serve<E: Future, F: Copy + Call<(Stream, bool), E>>(listener: Listener, reactor: SystemReactor, echo: F) {
      let executor = Executor<Job<E>, SystemReactor>::new(reactor);
  ```

  `serve(listener, reactor, echo)` tells `E` from `echo`'s result.
- **Recursion.** A function may call itself after a `return` above the call
  has given the type. Otherwise, and for two functions that call each
  other, the call is refused: `write its type`.
- **Traits.** A trait member with no body has its type written. An `impl`
  member may write `-> infer`; what its body gives must be the trait's type.
- **References.** A `&T` given back is upgraded at the call like a written
  one. Inside another type it stays read-only.
- **Drop and borrows** are the type's. A closure that owns its captures is
  returned and dropped once by whoever holds it. One that borrows a local is
  refused: `this returns a reference to `total`, which does not outlive the
  call; `total` is used again at ..., so the closure borrows it`.
- **Literals.** A bare number as the result has no type to take: write
  `-> u64` or `3 as u64`.

### Cost

| Pass | |
|---|---|
| Parser | one look for `infer` after `->` |
| Seed | nothing |
| Tree-sitter, LSP | `inferred_type`, highlighted as a built-in type; `infer` among the completed keywords |
| Evaluator | for a function with `-> infer`, one walk down the tail of its body to see whether it can give a value |
| Lowering | a function whose result is not known yet is lowered where it is first called, not when its turn comes. The caller's half-built routine (its `Draft`) is set aside and taken up again. The work is the same, in another order |
| Check, verifier, backend | nothing: they see a signature |

Self-compile, instructions: 6917M before the feature, 6938M with it (+0.3%,
all of it the compiler's own new lines). Moving from "no `->`" to `-> infer`:
6795M before, 6805M after (+0.1%).

## `-> impl Trait`

```evg
fn turn(reader: Reader) -> impl Future {
    fill(reader).then(fn(filled: (Reader, Result<usize, IoError>)) -> infer { ... })
}

fn adder(by: usize) -> impl Copy + Call<usize, usize> {
    fn(value: usize) -> usize { value + by }
}
```

Jordan's ruling, 2026-12-23: "having impl returns sounds good". The body
gives the type, as with `-> infer`, and it must implement every trait
written, or the function is refused: `` `sided` returns `impl Shape`, and
its body gives a `usize`, which does not implement it ``. What a caller
gets is a type of its own, `impl Shape of square`, that shows only those
traits.

A caller may use:

- the members the traits declare, and the associated types they give;
- the value as an argument where a parameter is bounded by one of the
  traits; nothing else is implemented, so `F: Flat` refuses it even when
  the type inside implements `Flat`.

A caller may not read a field, call any other member, or use it as the
type inside: ``expected `Square`, found `impl Shape of square` ``.

What a caller knows that the traits do not say:

| | |
|---|---|
| Size and alignment | known, since the value is held where it is put. `size_of` answers; nothing else can be said of the bytes |
| `Copy` | only when written: `impl Copy + Call<usize, usize>`. Otherwise it moves, even when the type inside could be copied |
| Drop | always dropped once, as the type inside is |
| Identity | one type per function: two calls of `square` give the same type and go in one `Vec`; `square` and `other` give two types even with the same body. A generic gives one per set of type arguments, named with them (`impl Copy of kept<u8>`) |

- **Generics.** Checked once with the parameters unknown, like any other
  result; the traits are read in the function's scope, so `fn kept<T, F:
  Call<T, T>>(f: F) -> impl Call<T, T>` is fine.
- **Traits.** A trait member may not return `impl Trait` or `infer`: `a
  trait member writes its result type; a type each `impl` picks is
  `type Out;``.
- **How.** When the function is lowered, the type its body gives is copied
  under a new name and the copy is what the signature holds
  (`Evaluator::seal`). The copy has the same bytes, so nothing changes in
  code generation; member lookup, field access and trait checks ask
  `unsealed` first. A receiver is passed to the method of the type inside.
- **Contracts.** A member called on the value is the trait's, relayed to
  the type inside, so a caller is told the trait's `ensures`, not the
  method's own. Every type in the member's signature built from `Self`
  (`Self`, `Option<Self>`, `&Self`) is built from the opaque type. A
  reference inside cannot be dereferenced.

Cost: a program without it pays three compares (6804.3M to 6806.6M on the
old compiler source); self-compile goes from 6805M to 6850M (+0.7%) for the
compiler's own new lines.

## `returnof(f)`

```evg
fn tick() -> impl Future {
    sleep(PERIOD).map(fn(woke: Instant) -> Shown { Shown::Ticked() })
}

impl Outside for Running {
    type Work = returnof(tick);

    mut method& work() -> Option<returnof(tick)> { ... Option<returnof(tick)>::Some(tick()) }
}

type Model = struct { step: returnof(adder); held: returnof(kept<u8>); };
```

Jordan's ruling (Q80, spelling Q87): `returnof(f)` is the type `f` returns,
written wherever a type is: a field, an associated type, a parameter, a
result, `Vec<returnof(f)>`, `size_of(returnof(f))`. A generic is named with
its type arguments, `returnof(kept<u8>)`. Nothing is declared beside `f`.

- With `-> infer` the type is the concrete one the body gives, as callers of
  `f` see it; with `-> impl Future` it is the opaque `impl Future of f`.
  Another function's result is another type: `` expected `impl Call<usize,
  usize> of adder`, found `impl Call<usize, usize> of doubler` ``.
- A result that names itself through `returnof`, directly or through
  another function, is refused: `` the result of `ping` names itself through
  `returnof`, so it has no type ``. A generic named bare is refused:
  `` `returnof` names a function, and a generic one with its type
  arguments ``.
- Several of them make one type with a pattern that holds each:
  `type Task = derive(Future) pattern { Meet(returnof(meeting)), Echo(returnof(echoing)) };`
  is what an `Executor` runs (`doc/BASICS.md`, "Async"; `tests/derive_future.evg`).
- For now `returnof` is for a program's own functions; in `std`, `core`,
  `machines` or `platforms` it is refused.
- Not built: `returnof(kept<T>)` with the caller's own type parameter `T`
  when `kept` returns `infer` (refused: write `-> impl ...` on `kept`); with
  `-> impl` it works.
- **How.** `returnof` is a builtin. A result already worked out is given
  back. Otherwise the body must be lowered first, and the evaluator, which
  works types out lazily, cannot ask lowering for that. So when one of the
  program's own files is read (`Evaluator::named_results`), each
  `returnof(f)` whose argument resolves at the top of the file puts `f` on
  a list, with an edge from the function it is written in; the own files
  reachable by `use` from the entry file are read at the start
  (`Evaluator::preload`), and lowering compiles the listed functions, each
  after the ones its own text names, before the next function it lowers
  (`Lowering::await_definers`). An `-> impl` function's result named before
  that is a placeholder known by its traits until `Evaluator::seal` writes
  the body's type into it. Everything else stays lazy.

Cost (instructions, same source, empty proof cache): hello 90.0M to 90.3M,
AoC day 8 211.3M to 211.8M, self-compile 9042.5M to 9064.4M (+0.24%).
Reading every module reachable by `use`, std included, cost day 8 +5% and
was not kept.

## Associated types

README3, "Traits":

```evg
trait Add<Rhs = Self> {
    type Out;

    method add(other: Rhs) -> Out;
}
```

`type Out;` in a trait is a type each implementer gives with the member it
already could write, `type Out = X;` in its `impl`. Inside the trait it is
`Out`; elsewhere it is a member of the type, as any other: `I::Item`.

```evg
trait Iterator {
    type Item;

    mut method& next() -> Option<Item>;
}

impl Iterator for Split {
    type Item = str;
    ...
}

fn fold<I: Iterator, A, F: Call<(A, I::Item), A>>(items: I, start: A, f: F) -> A
```

- An `impl` that leaves it out is refused at the `impl`.
- Where `I` is a parameter, `I::Item` is a type nothing is known of but
  its name: `A::Item` and `B::Item` are two types, and neither is `usize`.
- Check-once holds. A generic is checked once with `I::Item` unknown, and
  an instance is checked again only when what it gives for `Item` is a
  union or shared, the rule its type arguments already follow.

`std::iter::iterator::Iterator` and `std::async::future::Future` use it.

Cost: the parser reads `type Name;` in a trait only; the evaluator looks
the name up in the implementer when it is asked for.

## Bounds on associated types

```evg
trait Driver {
    type Work: Task;

    mut method& work() -> Work;
}

fn drive<D: Driver>(driver: D) -> D::Work::Out {
    driver.work().run()
}

fn numbered<D: Driver>(driver: D) -> usize where D::Work::Out == usize
```

Jordan's ruling (Q80): yes. The bound is spelled as a parameter's, `type
Next: Driver + Copy;`.

- **Where `Self` is known**, the type the `impl` gives must implement every
  bound, refused at the `impl` and at each use where it stands for a
  bounded parameter: `` `Counter` implements `Driver`, whose `type Work`
  must implement `Task`, and `usize` does not ``.
- **Where it is a parameter**, `D::Work` is made as `D` is, an abstract type
  that claims the bounds, so its members, its own associated types
  (`D::Work::Out`, as deep as the bounds go) and `where` equations through
  it work as they do on `D`. A type bounded by its own trait (`type Next:
  Step;`) is fine: each step is made when it is named.
- **How.** The parser keeps the bounds in the associated type's
  annotation. `Evaluator::associated` gives the abstract type the bounds,
  resolved in the trait and bound under hidden names in the parameter's
  scope (`bounded`); `Evaluator::bounds_met` checks a known type.
  `Parser::equates` takes a `where` whose left side is rooted at a
  parameter however long the path.

`std::ui::android::outside::Outside<W>` lost its parameter: it gives `type
Work: Future;`, and `run`, `Session` and the rest say `where A::Work::Out
== M`.

Cost: self-compile 8810.9M to 8824.8M (+0.16%, the compiler's own new
lines; the old source +0.015%).

## `where A::Out == B::Out`

```evg
type First<A: Future, B: Future> = struct {
    left: Option<A>;
    right: Option<B>;
} where A::Out == B::Out;

method first<B: Future>(right: B) -> First<Self, B> where B::Out == Self::Out

fn repeat<S, F: Call<S, B>, B: Future, T>(start: S, body: F) -> Repeat<S, F, B, T> where B::Out == Step<S, T>

fn race<B: Future, F: Copy + Call<usize, B>>(built: F) where B::Out == u64
```

Jordan's ruling, 2026-12-23: a `where` that says two types are the same,
as `typeof(x) == T` does in a fact. The left side is an associated type of
a type parameter; the right is any type: another associated type, a
parameter, or a type written out.

- **Where.** On a generic function, among its other `where`s, and on a
  generic type, after its definition and before the `;`. An `impl` takes
  none: it repeats its type's parameters, and the type's `where` holds in
  it.
- **At each use** the two types are worked out and compared, and a use that
  breaks it is refused at its own line: `` this does not meet the `where`
  of `Chain`: the first is `usize` and the second `str` ``. A generic that
  uses `Chain<A, B>` without stating the same `where` is refused the same
  way, with `A::Item` and `B::Item` named.
- **Inside** the generic the two are one type: `First::poll` returns
  either side's value as an `Option<A::Out>`. It is still checked
  once.
- **Telling a parameter.** `repeat(0, body)` tells `T` from `B::Out ==
  Step<S, T>` once `B` is known, as it told it from `B: Future<Step<S, T>>`.
- **How.** The parser moves such a `where` from the function to its
  template (`Parser::equates`). `Evaluator::abstract` gives the left side's
  associated type the right side's before the body is checked
  (`equate`), and `Evaluator::call` compares the two at each use (`met`).

`Future` lost its parameter with it: `Then<A, T, F, B, U>` is `Then<A, F,
B>`, `Join<A, T, B, U>` is `Join<A, B>`, `OneOf<A, T, B, U>` is `OneOf<A,
B>`, `Timeout<A, T>` is `Timeout<A>`, `Executor<F, T, R>` is `Executor<F,
R>`, and `block_on` returns `A::Out`.

Cost: nothing for a program without one. Self-compile 6850M to 6910M
(+0.9%), the compiler's own new lines; the new compiler builds the old
compiler source in 6807M, against 6795M before `-> infer`.

# Results that cannot be written

A closure's type has no name, and a combinator's type holds its closure's
type, so `then(fill(reader), fn ...)` has a type nobody can write. Two
features let a function return one anyway: a result type the body gives,
and associated types in traits.

## `-> infer`

```evg
fn adder(by: usize) -> infer {
    fn(value: usize) -> infer { value + by }
}

fn turn(reader: Reader) -> infer {
    then(fill(reader), fn(filled: (Reader, Result<usize, IoError>)) -> infer {
        ...
        map(write_all(reader, bytes), fn(written: (Reader, Option(IoError))) -> infer { ... })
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
- **Naming it.** The type still has no name. A caller that must write it,
  for an `Executor<F, ...>` or a field, takes it as a type parameter:

  ```evg
  fn serve<E: Future<T>, T, F: Copy + Call<(Stream, bool), E>>(listener: Listener, reactor: Epoll, echo: F) {
      let executor = Executor<Job<E, T>, Either<Accepted, T>, Epoll>::new(reactor);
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
| Lowering | a function whose result is not known yet is lowered where it is first called, not when its turn comes. The caller's half-built routine is set aside (`paused.evg`) and taken up again. The work is the same, in another order |
| Check, verifier, backend | nothing: they see a signature |

Self-compile, instructions: 6917M before the feature, 6938M with it (+0.3%,
all of it the compiler's own new lines). Moving from "no `->`" to `-> infer`:
6795M before, 6805M after (+0.1%).

## `-> impl Trait`

```evg
fn turn(reader: Reader) -> impl Future<Step<Reader, bool>> {
    then(fill(reader), fn(filled: (Reader, Result<usize, IoError>)) -> infer { ... })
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
| Identity | one type per function: two calls of `square` give the same type and go in one `Vec`; `square` and `other` give two types even with the same body. A generic gives one per set of type arguments |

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
- **Still open.** A method's own `ensures` is what a caller is told, not
  the trait's, when the trait's is weaker. A trait member that returns
  `Self` gives the type inside.

Cost: a program without it pays three compares (6804.3M to 6806.6M on the
old compiler source); self-compile goes from 6805M to 6850M (+0.7%) for the
compiler's own new lines.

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

    mut method& next() -> Option(Item);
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

`std::iterator::Iterator` uses it. `Future<T>` does not: `Select<A:
Future<T>, T, B: Future<T>>` and `Repeat<.., B: Future<Step<S, T>>, T>`
say what the output is, and a bound on an associated type has no spelling
in the READMEs. The candidates:

1. `B: Future<Out = T>`: Rust's.
2. Keep the parameter where it is bounded: `Future<T>` as now, `type Out;`
   for traits nobody bounds.
3. A `where` on the generic: `where A::Out == B::Out`. `where` takes a
   proposition today, never one about types.

Cost: the parser reads `type Name;` in a trait only; the evaluator looks
the name up in the implementer when it is asked for. Self-compile 6938M to
7001M (+0.9%), all of it the compiler's new lines: the new compiler builds
the old source in 6920M. `tests/regex.evg` 483.4M to 482.3M.

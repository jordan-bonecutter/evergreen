# Results that cannot be written

A closure's type has no name, and a combinator's type holds its closure's
type, so `then(fill(reader), fn ...)` has a type nobody can write. Two
features let a function return one anyway: a result type the body gives,
and associated types in traits.

## A function that writes no result type

```evg
fn adder(by: usize) {
    fn(value: usize) { value + by }
}

fn turn(reader: Reader) {
    then(fill(reader), fn(filled: (Reader, Result<usize, IoError>)) {
        ...
        map(write_all(reader, bytes), fn(written: (Reader, Option(IoError))) { ... })
    })
}
```

A function, method or anonymous `fn` with no `->` returns what its body
gives. There is no new syntax.

### Source

README3 writes it twice:

> `method& get() where self.ok {`
> `    &self.data`
> `}`

> `fn get_perfect(k: usize) where self.inner.populated(k) {`
> `    self.inner.get_perfect(k)`
> `}`

Before this such a body was an error, ``expected `()`, found ...``, so no
program changes meaning.

### Rules

- **One type.** The first `return value;` or the last expression gives the
  type; every other must give the same one. Each `fn` written is a type of
  its own, so two different closures cannot be returned from one function.
- **`()` at once.** A body with no last expression, or whose last expression
  is an `if` without `else`, returns `()` as before and nothing is worked
  out. A body that only panics returns `never`.
- **What callers know: the type, all of it**, as if it had been written:
  its size, whether it is `Copy`, its `Drop`, its fields and members, the
  traits it implements. For a closure that is its `call` and its captures.
  It is decided once, when the function is lowered, and kept in the
  function's signature. A call reads the signature and never the body, as it
  reads the inferred `modifies`.
- **Generics.** A generic is still checked once. Its result is worked out
  for the abstract parameters there, and again for each type it is applied
  to, since each is lowered anyway. `fn twice<F: Call<usize, usize>>(f: F,
  start: usize) { f(f(start)) }`.
- **Naming it.** The type still has no name. A caller that must write it,
  for an `Executor<F, ...>` or a field, takes it as a type parameter:

  ```evg
  fn serve<E: Future<T>, T, F: Copy + Call<(Stream, bool), E>>(listener: Listener, reactor: Epoll, echo: F) {
      let executor = Executor<Job<E, T>, Either<Accepted, T>, Epoll>::new(reactor);
  ```

  `serve(listener, reactor, echo)` tells `E` from `echo`'s result.
- **Recursion.** A function may call itself after a `return` above the call
  has given the type. Otherwise, and for two functions that call each
  other, the call is refused: ``write `-> T` ``.
- **Traits.** A trait member with no body and no `->` returns `()`. An
  `impl` member may leave the type out; what its body gives must be the
  trait's type.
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
| Parser, seed, tree-sitter, LSP | nothing changes |
| Evaluator | for a function with no `->`, one walk down the tail of its body to see whether it can give a value |
| Lowering | a function whose result is not known yet is lowered where it is first called, not when its turn comes. The caller's half-built routine is set aside (`paused.evg`) and taken up again. The work is the same, in another order |
| Check, verifier, backend | nothing: they see a signature |

Self-compile, instructions: 6917M before, 6938M after (+0.3%, all of it the
compiler's own new lines: the new compiler builds the old source in 6920M).
`tests/regex.evg`: 484.3M before, 483.4M after. The seed needs no change
because `compiler/` does not use the feature.

### Not built: a bound on the result

Rust's `-> impl Future<T>` says two things: the body picks the type, and
callers may use only `Future<T>` of it. The first is above. The second has
no spelling in the READMEs, so it is not built. The candidates:

1. `fn turn(reader: Reader) -> Future<Step<Reader, bool>>`: a trait where
   a type stands. No new token; a trait has only ever been a bound.
2. `-> impl Future<Step<Reader, bool>>`: Rust's. `impl` is a keyword here,
   never inside a type.
3. Nothing: the type is the body's and callers know it, as now.

With 1 or 2 the function would be checked to return an implementer, and a
caller would be checked against the trait's members and contract alone and
could not copy the value or read its fields. `signed` in `lowering.evg` is
where the hidden type would be given out.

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

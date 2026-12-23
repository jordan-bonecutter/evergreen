# Lambdas

What is built, what a lambda will be, and what is still to decide. Nothing
here adds syntax.

## What is built

`std::call` holds the trait, and `core/prelude.evg` makes it visible:

```evg
trait Call<A, R> {
    mut method& call(argument: A) -> R;
}
```

`Call2<A, B, R>` is the same with two arguments. There are no tuples and no
variadic traits, so each arity is its own trait today (see Open).

Three kinds of value implement it:

- **A struct with an `impl Call<A, R> for It`.** This is a closure written
  by hand: the fields are the captures.
- **A named function.** `double` used as a value has its own type, shown as
  `fn double`: no bytes, `Copy`, and it implements every trait whose only
  bodiless member is a `call` with the function's parameters and result. A
  `&T` parameter takes the trait's `&const T` or `&mut T`.
- **An anonymous function**, `fn(value: usize) -> usize { value + 1 }`, which
  is a function like any other and may use nothing from the function around
  it. `bind(f, context)` from `std::bound` gives it, or any function, a
  first argument to keep.

`f(x)` on a local whose type has `call` is `f.call(x)`, as `a + b` is
`a.add(b)`.

A generic function is called without its type arguments when they can be
told from the arguments: each parameter's annotation is matched against the
argument's type (`T`, `&T`, `Name<T>`, `Name(T)`), then each bound against
what the type claims, so `F: Call<T, U>` tells `U` from `F`. A bare number
waits until the rest is known.

```evg
fn fold<I: Iterator<T>, T, A, F: Call2<A, T, A>>(items: I, start: A, f: F) -> A

fold(text.lines(), 0, lengths)
fold(text.lines(), 0, Longest { least: 4 })
```

The body of `fold` is checked once, against `Call2`. Each use is its own
copy with a direct call to `lengths` or to `Longest::call`, which the
inliner then treats like any call: `twice(Scale { by: &by }, 1) +
twice(double, 1)` compiles to four multiplications and an add in `main`,
with no call and no closure in memory.

## A lambda is a struct

A lambda expression will stand for exactly what is written by hand today: an
anonymous struct holding its captures, and an `impl` of `call` for it.
Everything below already holds for the hand-written form and is tested
(`tests/calls.evg`, `tests/call_contracts.evg`, `tests/reject/call_*.evg`).

**Captures.** A field is the capture: `by: usize` holds a copy or the moved
value, `from: &const Vec(usize)` reads, `seen: &mut usize` writes. `call` is
a `mut method&`, so a closure may change its own fields and write through
its `&mut` captures; one that only reads just does not.

**Borrows.** A closure that holds references is a struct with reference
fields, which the checker already follows. It may not be returned past a
local it refers to, nor called after the storage it refers to is freed, and
two closures that reach one place may not be passed to one call when either
can write to it. Inside one function two of them may exist, as two `&mut`
may.

**Copy and Drop.** As for any struct: a closure whose captures neither own
nor write is `Copy`, and one that owns a `Vec` drops it.

**Contracts.** `call` takes `where` and `ensures` like any method. A caller
that knows the closure's type sees them: after `tally(2)` with `ensures
*self.seen == value`, `total == 2` is a fact. A generic caller sees only the
trait's contract, so a bound that needs a promise names a trait that makes
it, and anything with a fitting `call` implements it:

```evg
trait Shrink {
    mut method& call(value: usize) -> usize ensures result <= value;
}

fn shrunk<F: Shrink>(f: F, start: usize) -> usize ensures result <= start {
    f(f(start))
}
```

`Call` itself promises nothing and asks nothing, so a function with a
`where` is not a `Call`.

**Writes.** A closure's `call` has its inferred write set like any method,
and its writes through a `&mut` capture are writes to what the caller lent:
after `each(Tally { seen: &mut total }, 5)` nothing is known about `total`.
The other way round, a generic body knows nothing after it calls an `F`
about anything an `F` could reach, which includes other fields of a struct
that holds the `F`.

**Recursion.** A named function calls itself; a struct's `call` may call
`self.call`. An anonymous function has no name to call.

**Cost.** One copy of the code per closure type, direct calls, inlined by the
usual rule. A closure is as large
as its captures and lives where it is put; nothing allocates.

## Open

1. **The lambda expression.** The grammar has one anonymous function,
   `fn(x: T) -> U { ... }`, and no word about captures. Three ways on:
   - *Captures told from the body.* The same expression may name locals of
     the function around it. One it only reads and can copy is copied, one
     it moves is moved, any other is borrowed as weakly as the body allows.
     Parser: nothing. Lowering: find the free names, lower the body once to
     learn how each is used, make the struct and its `call`, build it where
     the expression stands. Checker and verifier: nothing,
     the result is an ordinary struct. There is no way to ask for a move of
     something the body only reads.
   - *Captures passed as arguments.* No expression at all: `std::bound`
     binds a first argument, `bind(fn(by: usize, value: usize) -> usize {
     value * by }, by)`, as the helpers in `std::iter` take a context
     first. Built and tested. It binds one `Copy` value, so a `&mut` or an
     owned capture is still a struct written by hand.
   - *Bars*, `|value| value * by`, as the code guide's Rust example writes
     them. Parser: a new expression. Lowering: the first way, and also the
     parameter and result types told from the bound the lambda is passed
     to, which nothing does today.
2. **More than one argument.** `Call2` is a stopgap. The choices are tuples
   (`Call<(A, B), R>`), a trait that takes any number of parameters, or a
   bound written as the function type, `F: fn(A, B) -> R`.
3. **`fn(A, B) -> R`**, the function pointer, is not built. It needs an
   address-of-routine and an indirect call in both backends, a table in the
   wasm module, and a rule for what an unknown callee writes.
4. **`type Out;`** in a trait. Without it a combinator carries its result
   type as a parameter: `Map<A, T, U, F>` where `Map<A, F>` would do.
5. **Bounds on an `impl`** are ignored; they go on the type.
6. **A generic method** still needs its type arguments: `x.m<A>(y)`.
7. A trait with an `ensures` on `call`, given a function that has none of
   its own, is refused where the generic is used, because each use is still
   verified against the function's own contract.

## State machines without `async`

`tests/state_machines.evg` is a `Future` with `map`, `then`, `join`,
`select`, `each` and `block_on`, written as generic structs over `Call`,
with no `trustme`:

```evg
trait Future<T> {
    mut method& poll() -> Option(T);
}

block_on(each(0, 3, fn(step: usize) -> Sleep { sleep(step) }, Note { log: &mut log }), &mut polls)
```

`each` is the `for` loop with a wait in it: it makes one wait per step, and
when the wait is over calls the second closure with the step and the result.

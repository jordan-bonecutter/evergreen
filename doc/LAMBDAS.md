# Lambdas

## Call

`std::call` holds the trait, and `core/prelude.evg` makes it visible:

```evg
trait Call<A, R> {
    mut method& call(argument: A) -> R;
}
```

`A` is the argument. A function of none or several is a `Call` of the tuple
of them: `fn() -> R` is a `Call<(), R>` and `fn(a: A, b: B) -> R` is a
`Call<(A, B), R>`.

Three kinds of value implement it:

- **A named function.** `double` used as a value has its own type, shown as
  `fn double`: no bytes, `Copy`, and it implements every trait whose only
  bodiless member is a `call` that takes the function's parameters and gives
  its result. A `&T` parameter takes the trait's `&const T` or `&mut T`.
- **An anonymous function**, `fn(value: usize) -> usize { value + 1 }`. One
  that uses no local of the function around it is a function like any other.
  One that does is a closure, below.
- **A struct with an `impl Call<A, R> for It`**: a closure written by hand,
  whose fields are its captures.

`f(x)` on a local whose type has `call` is `f.call(x)`. With several
arguments, or none, the call and the `call` it reaches are brought together:
`f(a, b)` makes the tuple when `call` takes one, and `f.call(pair)` takes the
tuple apart when `f` is a function of two. No tuple is made when a function
or a closure of two is given two arguments.

A generic function is called without its type arguments when they can be
told from the arguments: each parameter's annotation is matched against the
argument's type, then each bound against what the type claims, so
`F: Call<(A, T), A>` tells `A` from `F`. A bare number waits until the rest
is known.

```evg
fn fold<I: Iterator<T>, T, A, F: Call<(A, T), A>>(items: I, start: A, f: F) -> A

fold(text.lines(), 0, lengths)
fold(fresh.iter(), 0, fn(total: u64, range: &Range) -> u64 { total + range.size() })
```

The body of `fold` is checked once, against `Call`. Each use is its own copy
with a direct call, which the inliner treats like any call: `both(fn(x:
usize, y: usize) -> usize { x * by + y }, by + 3, by + 4)`, where `both`
calls its `F` twice, compiles to two multiplications and three additions
where it stands, with no call, no closure and no tuple in memory.

## Closures

An anonymous `fn` that names a local of the function around it, `self`
included, stands for a struct that holds its captures and has the `fn` as its
`call`. How each local is held is told from the body:

| the body | the closure holds |
|---|---|
| only reads it, and it is `Copy` | a copy, made where the `fn` stands |
| only reads it, and it is not `Copy` | a `&const` to it |
| assigns it, borrows it `&mut`, or calls a `mut method&` on it | a `&mut` to it |

```evg
let by: usize = 3;
let total: usize = 0;
let seen = Vec(usize)::new();
each(fn(value: usize) { seen.push(value * by); total += value; }, 4);
```

Here `by` is copied and `seen` and `total` are borrowed for writing, so after
the call `total` is 6 and `seen` holds four items.

A closure is called through `mut method& call`, so it may be called again,
and its body cannot move a local out of it: `consume(values)` in the body is
refused where it stands. A closure never takes ownership of a local (see
Open).

What is a capture and what is not: a name is captured when it is a runtime
local of the function the `fn` is written in. A parameter of an `ideal fn` is
not one, so an anonymous `fn` in an `ideal fn` that uses the ideal function's
parameters is a template as before, and a closure cannot be given to an
`ideal fn`, which runs before there are any locals.

How the body's writes are found: by reading it, not by checking it. A name
is written when it stands at the root of what is assigned, borrowed `&mut`,
or sent a `mut method&`, also through a `let` in the body
(`let cell = cells.try_index(i); *cell.unwrap() = 0;`) and through a `&T`
handed to a function. When the type of a receiver cannot be told this way
the capture is taken for writing. The choice only decides the field's type:
the closure is then checked as the struct it is, so a wrong guess is a
compile error at the write (`this is behind a `&`, so it cannot be
assigned`), never a hole.

Everything else is a struct's:

- **Borrows.** A closure that holds references may not outlive a local it
  refers to, nor be called after that local's storage is freed, and two
  closures that reach one place may not be passed to one call when either
  can write to it. Inside one function two of them may exist, as two `&mut`
  may.
- **Copy and Drop.** A closure whose captures neither own nor write is
  `Copy`.
- **Contracts.** The `fn` takes `where` and `ensures`, and they may name its
  captures. A generic caller sees only the trait's contract, so a bound that
  needs a promise names a trait that makes it:

  ```evg
  trait Shrink {
      mut method& call(value: usize) -> usize ensures result <= value;
  }

  shrunk(fn(value: usize) -> usize ensures result <= value { if value > floor { value - 1 } else { value } }, 5)
  ```

- **Writes.** After `each(fn(value: usize) { total += value; }, 5)` nothing
  is known about `total`.
- **Its type has no name.** A closure can be a local, an argument and a field
  of a generic struct, but a function cannot say it returns one.
- **Cost.** One copy of the code per closure, direct calls, inlined by the
  usual rule. A closure is as large as its captures and lives where it is
  put; nothing allocates.

## Open

1. **A closure that owns.** There is no way to move a local into a closure,
   so one that must outlive the function's locals, such as a future stored
   in a struct, is still a struct written by hand, or holds only `Copy`
   captures. A local the body moves cannot be the rule, because the body
   cannot move out of a closure that may be called again.
2. **`fn(A, B) -> R`**, the function pointer, is not built. It needs an
   address-of-routine and an indirect call in both backends, a table in the
   wasm module, and a rule for what an unknown callee writes.
3. **`type Out;`** in a trait. Without it a combinator carries its result
   type as a parameter: `Map<A, T, U, F>` where `Map<A, F>` would do.
4. **Bounds on an `impl`** are refused; they go on the type.
5. **A generic method** still needs its type arguments: `x.m<A>(y)`.
6. A trait with an `ensures` on `call`, given a named function that has none
   of its own, is refused: where the generic is used when the call hands
   over or returns something that lends, because that use is still verified
   against the function's own contract, and otherwise at the function,
   which is proven against the trait's contract.

## State machines without `async`

`tests/state_machines.evg` is a `Future` with `map`, `then`, `join`,
`select`, `each` and `block_on`, written as generic structs over `Call`,
with no `trustme`:

```evg
trait Future<T> {
    mut method& poll() -> Option(T);
}

block_on(each(0, 3, fn(step: usize) -> Sleep { sleep(step) }, fn(step: usize, woken: usize) { log.push(step); }), &mut polls)
```

`each` is the `for` loop with a wait in it: it makes one wait per step, and
when the wait is over calls the second closure with the step and the result.

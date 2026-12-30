# Lambdas

## Call

`std::functional::call` holds the trait, and `core/prelude.evg` makes it visible:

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

A generic function or method is called without its type arguments when they
can be told from the arguments: each parameter's annotation is matched
against the argument's type, then each bound against what the type claims,
again and again until nothing new is learned, so `F: Call<(A, T), A>` tells
`A` from `F`. A bare number waits until the rest is known. A method's own
type's parameters are known from the receiver, and its arguments are made
into a tuple or taken apart as for any method: `bound.and_then(announced)`,
`some.map(fn(value: usize) -> usize { value * by })`.

What is refused: a parameter no argument or bound mentions (`` `U` cannot be
told from the arguments; write `made<...>(...)` ``); a number that is all
there is to tell a parameter by (`this number needs a type`), since what the
result is assigned to tells nothing; and two arguments that disagree, where
the first one decides and the second is the error (`` expected `u8`, found
`bool` ``).

```evg
fn fold<I: Iterator, A, F: Call<(A, I::Item), A>>(items: I, start: A, f: F) -> A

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

| the local | the closure holds |
|---|---|
| is never named again in the function after the `fn` | the local itself: it is moved in (a `Copy` one is copied) and the closure owns it |
| is moved out by the body | the local itself, named again or not; the closure is called once |
| is named again, is `Copy`, and the body only reads it | a copy, made where the `fn` stands |
| is named again and the body only reads it | a `&const` to it |
| is named again and the body assigns it, borrows it `&mut`, or calls a `mut method&` on it | a `&mut` to it |

Nothing is written to choose. "Named again" is read from the text, not from
what runs:

- **Any later mention counts**, on one branch or on all, in a `let` that
  shadows it, or in code that cannot run: every identifier with that name
  between the `fn` and the end of the function. A mention before the `fn`
  does not.
- **A loop.** A local made before a loop that the `fn` stands in is named
  again by the next turn, so it is borrowed. A local made inside the
  innermost loop around the `fn` follows the first rule, and is moved once
  per turn.
- **A field.** A capture is always the whole local: `pair.0` or `self.name`
  in the body captures `pair` or `self`, and it is moved whole or borrowed
  whole.
- **`self`** is a local like any other. In a `method` it is a value and is
  moved when it is not named again; in a `method&` it is a reference.
- **A reference** (`&T`, `&mut T`, `&const T` local or parameter) is never
  moved: it is copied or reborrowed, and the closure lives no longer than
  what it points at.
- **A capture of a closure**, used by a `fn` inside that closure's body, is
  borrowed from the outer closure, which may be called again.

A closure that holds only what it owns is an ordinary value: it may be
returned inside a generic struct, stored in a field or spawned on an
executor after the block it was made in is over. What it owns is dropped
when it is, once.

```evg
fn counter(names: Vec<String>) -> infer {
    let seen: usize = 0;
    keep(fn(value: usize) -> usize { seen += value; seen + names.len })
}
```

Inside the body an owned capture is a field of the closure: it is read,
written and lent as a local is.

When a borrow is what refuses a program, the message says why the closure
borrowed:

```
a.evg:16:24: this reference refers to `names`, whose storage has been moved, dropped, reallocated or freed; `names` is used again at a.evg:13:17, so the closure borrows it
a.evg:13:23: ... ; `names` was made before the loop the closure at a.evg:9:21 is in, so the closure borrows it
```

```evg
let by: usize = 3;
let total: usize = 0;
let seen = Vec<usize>::new();
each(fn(value: usize) { seen.push(value * by); total += value; }, 4);
```

When `seen` and `total` are read afterwards, `by` is copied and they are
borrowed for writing, so after the call `total` is 6 and `seen` holds four
items.

A closure whose body moves nothing out is called through `mut method& call`,
so it may be called again. One whose body moves a local out is called once:
see below.

## Called once

```evg
trait CallOnce<A, R> {
    method call(argument: A) -> R;
}
```

`std::functional::call_once` holds it and the prelude makes it visible. Its `call` takes
the callee itself, so a generic function that asks for `F: CallOnce<A, R>`
can call its `f` at most once: a second `f(x)` is `` `f` is used after it was
moved ``, and one in a loop is `` `f` is moved here, but the loop needs it
again ``. `Option`'s and `Result`'s `map`, `map_error`, `and_then`, `or_else`
and `or_with` ask for it, as does `std::async::either::choose`. An iterator's
`map`, `filter` and `fold` call again and ask for `Call`.

A body that uses an owning local by value (returns it, hands it to a
function, calls a called-once closure) moves it out, and that decides three
things:

- the closure holds the local itself, named again or not: a later use of the
  local is `` `listener` is used after it was moved ``, and a `fn` in a loop
  that moves out a local made before the loop is refused as any move there;
- its `call` takes the closure by value, so it is a `CallOnce` and not a
  `Call`: given to a `Call` bound it is `` `fn` does not implement
  `Call<usize, usize>`; its body moves a local out of the closure, so it is
  called once ``;
- as a local it is consumed by `f(x)`, and it cannot be called from behind a
  reference.

What it holds is dropped once on every path: a capture the body moved out
belongs to whoever took it, the others are dropped when the body ends, and a
closure that is never called drops them all when it is dropped. Moving one
field of a capture out (`pair.first`) moves the capture in whole and drops
the rest.

```evg
fn announced(listener: Listener) -> Result<Listener, String> {
    listener.local_addr()
        .map(fn(address: SocketAddrV4) -> Listener { print("listening on {address}\n"); listener })
        .map_error(fn(error: IoError) -> String { "cannot tell the port: {error}" })
}
```

What can be called again can be called once. A named function and a closure
that moves nothing out implement every trait whose only bodiless member is a
by-value `call` that fits, and so does a struct with an `impl Call<A, R> for
It`, or with an `impl` of any trait whose only bodiless member is a `call`
through a reference with the same argument and result. A struct that can
only be called once writes `impl CallOnce<A, R> for It { method call(...) }`.

What is a capture and what is not: a name is captured when it is a runtime
local of the function the `fn` is written in. A parameter of an `ideal fn` is
not one, so an anonymous `fn` in an `ideal fn` that uses the ideal function's
parameters is a template as before, and a closure cannot be given to an
`ideal fn`, which runs before there are any locals.

How the body's writes are found: by reading it, not by checking it. A name
is written when it stands at the root of what is assigned, borrowed `&mut`,
or sent a `mut method&`, also through a `let` in the body
(`let cell = cells.try_index(i); *(cell as Some) = 0;`) and through a `&T`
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
  of a generic struct. A function returns one with `-> infer`:
  `fn adder(by: usize) -> infer { fn(value: usize) -> infer { value + by } }`. See
  `doc/RESULTS.md`.
- **Cost.** One copy of the code per closure, direct calls, inlined by the
  usual rule. A closure is as large as its captures and lives where it is
  put; nothing allocates.

## Function pointers

`fn(&T, u8) -> R` is a type: one word holding the address of a routine.
`f as fn(&T, u8) -> R` makes one from a function that captures nothing, a
generic one's instance or a member (`Circle::area as fn(&Circle) -> u64`,
`T::area as fn(&T) -> u64` in a generic). The parameters and result must be
the function's own; a closure is refused, naming what it captures, and so is
a function with a `where`, which a call through the pointer cannot prove.
`as` is the only way in for a value the program holds. In ideal code the same
type says which functions an `ideal fn` takes or gives, there with any `where`
and `ensures`, since the function itself is known (`doc/BASICS.md`).

`p(x)` on a local and `s.p(x)` on a field call the routine it holds, with
the convention of a direct call. What the callee is is not known, so the
caller assumes what a generic body assumes of a bound's member: every
argument that can be written is written, whole, and every reference it is
given is read through. A call that could leave a borrow the caller cannot
see is refused for now: one whose result holds a reference, and one that
could keep a reference behind a `&mut`. On wasm32 the pointer is a
slot of a table of the routines, and the call is `call_indirect`
(`tests/fn_pointer.evg`; refusals `tests/reject/fn_pointer_*.evg`).

## Open

1. **The type of a closure has no name.** A function returns one with
   `-> infer`, and an `Executor<F, ...>` is given one as `F` inside
   a generic function that takes the type as a parameter
   (`examples/async_http/echo/`). `-> impl Call<usize, usize>` returns one that shows only
   its trait; see `doc/RESULTS.md`.
2. **A `fn(A, B) -> R` carries no contract.** `as` refuses a function with
   a `where`, and an `ensures` is not known through the pointer. The call
   already goes through a bodiless function whose contract a caller proves
   and assumes, so a pointer type with `where` and `ensures` needs only the
   clauses parsed, kept with the type, and checked at the `as`.
3. **`type Out;`** in a trait is built; `Iterator` and `Future` use it, and
   `where A::Out == B::Out` says two of them are the same. See
   `doc/RESULTS.md`.
4. **Bounds on an `impl`** are refused; they go on the type.
5. A trait with an `ensures` on `call`, given a named function that has none
   of its own, is refused: where the generic is used when the call hands
   over or returns something that lends, because that use is still verified
   against the function's own contract, and otherwise at the function,
   which is proven against the trait's contract (`` `same` states no
   `ensures`, so it cannot give the one at ... ``).

## State machines without `async`

`tests/state_machines.evg` is a `Future` with `map`, `then`, `join`,
`select`, `each` and `block_on`, written as generic structs over `Call`,
with no `trustme`:

```evg
trait Future<T> {
    mut method& poll() -> Option<T>;
}

block_on(each(0, 3, fn(step: usize) -> Sleep { sleep(step) }, fn(step: usize, woken: usize) { log.push(step); }), &mut polls)
```

`each` is the `for` loop with a wait in it: it makes one wait per step, and
when the wait is over calls the second closure with the step and the result.

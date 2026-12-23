# Logic

Evergreen is a Systems programming language which integrates with a formal
logic solver.

## Facts

Evergreen allows the programmer to introduce scoped facts about their code
which the compiler must prove in order to continue compilation. For instance,
take the source code for the `Rc` type:

```evg
ideal fn Counted(T: type) -> type {
    struct {
        data: T;
        count: usize;
    }
}
```

```evg
use std::alloc::make;
use std::alloc::unmake;
use std::counted::Counted;

ideal fn Rc(T: type) -> type {
    struct {
        payload: shared(Counted(T));
    } where {
        fact count_is_accurate = self.payload.count == share_count(self.payload);
    } impl {
        fn new(value: T) -> Self {
            let fresh = make(Counted(T))(Counted(T) { data: value, count: 1 });
            fresh.count = 1;
            Self { payload: fresh as shared(Counted(T)) }
        }

        method& copy() -> Self {
            update self.count_is_accurate with {} by {
                if self.payload.count == usize::MAX {
                    panic("an Rc cannot be shared more than {usize::MAX} times");
                }
                self.payload.count += 1;
                Self { payload: self.payload }
            }
        }

        method& get() -> &const T {
            &self.payload.data
        }

        method drop() {
            if self.payload.count > 1 {
                update self.count_is_accurate with {} by {
                    self.payload.count -= 1;
                    let gone = self.payload;
                }
            } else {
                unmake(Counted(T))(self.payload as owned(Counted(T)));
            }
        }
    }
}
```

Here we get a very good idea of how evergreen understands facts. Facts can be
attached to data, as we see with the `update` clause calling out
`count_is_accurate` on a specific `Rc`. `Counted` states nothing and its
fields are open: the fact on `Rc` claims the `count` behind every
`shared(Counted(T))`, so a write through any of them answers to it.

## Proof

### The words

- `prop`: a statement that is either true or false. Nothing is claimed yet.
- `fact`: a `prop` the compiler has proven. Later proofs may use it.
- obligation: a `prop` the compiler must prove before it will continue.
- hypothesis: something already known at this point in the code.

You rarely ask for a proof yourself. Obligations show up on their own:

| You wrote | The compiler must prove |
|---|---|
| `fact name = p;` | `p`, right here |
| a call to `f` | `f`'s `where` |
| a `return` | the function's `ensures` |
| a value of `type T = ... where p` | `p` for that value |
| `a + b` on `usize` | the `where` of the machine's `add`, if it has one |
| `let x: u8 = 300` | nothing: the target's `try_from` runs and says no |
| `x + y` on `f64` | nothing: the result is defined, even when it is infinity or NaN |
| `data[i]` | `i` is in bounds and the plane is alive |
| a `while` loop | the facts stated before it still hold after the body |
| `update f with {...} by {...}` | `f` holds again after the `by` block |

And hypotheses pile up the same way: the `where` of the function you are in,
the `ensures` of every call you made, the condition of the `if` you are
inside, the `where` of every type you hold, and every earlier `fact`.

### What a proof is

Every proof has the same shape:

> given these hypotheses, show this goal.

The solver proves it backwards. It assumes the goal is **false**, adds that to
the hypotheses, and looks for a contradiction. If every way the world could be
leads to a contradiction, the goal cannot be false, so it is true. If the
solver finds a world with no contradiction, that world is a counterexample and
you get an error.

```evg
fn f(x: usize) where x < 10 {
    fact small = x < 20;
}
```

Hypothesis: `x < 10`. Goal: `x < 20`. Assume the goal is false: `x >= 20`.
Now `x < 10` and `x >= 20` are both assumed, and no number does that.
Contradiction, so `small` is a fact.

### Proving a basic fact

Write it. If it follows from what is known, that is all:

```evg
fact small = x < 20;
```

There are no `by { steps }` yet; `by {trustme}` is the only `by`. A fact the
solver cannot reach in one go is stated as several `fact`s in order, or
moved into a helper function with an `ensures`.

When a proof fails, the fix is one of:

1. the fact is false: fix the code;
2. a hypothesis is missing: add a `where`, an `ensures` on a callee, or a
   loop fact;
3. the gap is too big: state a smaller `fact` first.

## The kinds of proving

The solver uses all of these together on every obligation. They are listed
apart because each one can do different things, and knowing which one you
need tells you why a proof is stuck.

### 1. Cases

Handles `&&`, `||`, `!`, `=>`, `<=>`, `if`, `match`.

`a || b` as a hypothesis means two possible worlds. The solver tries each one
and needs a contradiction in both. `a && b` is just two hypotheses. `a => b`
is `!a || b`.

Cost: each `||` can double the work. Ten of them stacked is a thousand
worlds. This is the usual reason a proof is slow, and the reason to keep
branchy code in small functions.

### 2. Equality

If `a == b` then anything computed from `a` equals the same thing computed
from `b`: `f(a) == f(b)`, `a.len == b.len`, `data[a] == data[b]`. The solver
keeps groups of things known to be equal and merges groups as it learns more.
A contradiction is two things in one group that are known to differ.

This is what lets a fact about `self.len` survive when you copy it into
`let n = self.len`.

### 3. Integer arithmetic

The solver handles statements built from integers, `+`, `-`, `<`, `<=`,
`==`, and multiplication **by a constant**. There is no `by {omega}` to
write: it is always on, and bounded, so on a large enough problem it gives
up rather than search. Two opposite bounds (`a <= b` and `b <= a`) make
`a == b`, which is how `at == text.len` is known after a loop.

How: each hypothesis is a line cutting the number space in half. Omega checks
whether any integer point is left on the right side of all the lines. None
left is a contradiction. It knows integers have gaps, so `2 * x == 1` is
false for it, and `x < y` is the same as `x + 1 <= y`.

What it cannot do:

- `x * y` with two unknowns. It treats the product as one opaque number.
- `&`, `|`, `^`. Opaque, except that the result is in range. Shifts by a
  constant are fine: they are multiplication or division by a constant.

Machine numbers are not integers. What `x + 1` means on a `usize` is whatever
the machine's `add` promises:

```evg
ensures (T::MIN <= a + b && a + b <= T::MAX) => result == a + b
```

So you get the sum only once the solver knows it fits. If it might not fit,
`result` is just some `usize`, and any fact that needed the sum fails. Inside
a proposition all arithmetic is exact integer math.

### 4. `forall`

```evg
fact zeroed = forall(i: Integer) where 0 <= i && i < n { data[i] == 0 };
```

**Using** a `forall`: it is a fact factory. Pick an `i`, get a fact. The
solver picks every `i` that shows up as an index in the goal or the
hypotheses, so `data[k]` anywhere makes it try `i = k`. If the `i` you need
never appears in the code, the solver will not think of it. Mention it in a
step.

**Proving** a `forall`: the solver invents a brand new `i` it knows nothing
about except the `where`, and proves the body for it. True for an unknown `i`
is true for all `i`.

There is no decision procedure here. `forall` is the main way a true fact
goes unproven.

`data[i]` in a proposition is one value for one `i` when `data` is a run
behind a pointer (`array_head`, so a `str`'s bytes). `data[k] = x` changes
the value at `k` and no other, so a `forall` over the rest still holds. A
call or a write through another pointer that can reach the run leaves
nothing known of any element.

### 5. Named propositions

```evg
prop between(low, x, high) = low <= x && x <= high;
prop zeros(a, n) = n == 0 || (a[n - 1] == 0 && zeros(a, n - 1));
```

`prop name(params) = proposition;` is an item of a file. Its parameters
have no types, it sees only them and the file's constants, and it is called
only from a `where`, `ensures`, `fact` or `forall`. A call is replaced by
the body with the arguments in place, so a `prop` costs the solver nothing.

A `prop` may mention itself. Then each call is an atom: an unknown truth
that depends on the arguments, and for a run on the run's values. Where the
call is written the solver also learns its body once, with the calls inside
left as atoms. So from `zeros(a, n)` it sees `a[n - 1] == 0` and
`zeros(a, n - 1)` and no further; a loop that takes one step per turn needs
no more.

A `prop` that mentions itself reads a run only below the length that
follows it in the parameters: `a[n - 1]`, never `a[n]` or `a[i]`, and it
hands itself the same run with a smaller length, `n - 1`. The compiler
checks this, and it is what a call depends on: the values of `a` below `n`
and nothing else. So:

- `a[k] = x` keeps `zeros(a, n)` for every `n <= k`. Appending past a
  proven prefix keeps the prefix proven.
- Two runs with the same values below `n` satisfy the same calls at `n`.
  Where a call is written the solver tries to prove `forall i` in `0..n`
  that the run agrees with each other run it holds values for, so a copy
  into a new buffer carries `zeros` across.
- A write below `n`, a call or a write through another pointer that can
  reach the run forgets the atom.

Why this is sound: a `prop` that mentions itself means the least truth
that satisfies its body, which exists because it mentions itself only
where that can make it truer. Build that truth in rounds from "never". In
each round the body at `(a, n)` reads `a` below `n` and asks about smaller
lengths, so by induction on the rounds two runs that agree below `n` get
the same answer at `n`. An index below zero reads nothing real and is taken
to be the same for every run.

It may mention itself only where that can only make it truer: not under
`!`, before `=>`, beside `<=>` or `==`, in a `forall` guard, or in an
argument. That is what makes the definition mean something: `prop liar(n) =
!liar(n);` is refused. An argument cannot hold a `forall`.

### 6. Induction

The solver never does induction on its own. You do it, in one of four
places. They are all the same argument:

> it is true at the start, and every step keeps it true, so it is always true.

**Type invariants.** A `fact` in a type's `where` is proven when the value is
built and re-proven after every method that writes to it. Everyone else gets
it as a hypothesis for free. The steps are the method calls.

A `&mut` into a struct with facts lives for one statement, because the facts
are proven when the statement ends. It cannot be bound, stored, returned
inside another value, looped over, or kept by a callee in another argument.
A function may return one only if the facts hold whatever is later written
through it.

**Loop facts.** A `fact` stated before a `while` is proven on entry and
re-proven at the end of the body. Inside the body and after the loop it is a
hypothesis. The steps are the iterations. After the loop you know the loop
facts plus the negated condition, and nothing else about what the body
changed. A `continue` in a `while` proves the facts where it stands, on its
own path; the end of the body proves them after its `if`s have joined, where
less is known, so a loop that steps by a width it chose says `continue` in
each arm. The body of `for i in from..to` starts knowing `i < to`, and
`from <= i` unless it writes `i` or takes its address.

**`update`.** An invariant has to break for a moment: in `Rc::clone` the
count is bumped before the new share exists. `update` marks that window.

```evg
update self.count_is_accurate with {
    self.payload.count == old(self.payload.count) + 1;
    share_count(self.payload) == old(share_count(self.payload)) + 1;
} by {
    ...
}
```

Read it as: "`count_is_accurate` held before. Inside `by` it is off. After
`by`, the `with` lines are true, and from the old fact plus those lines the
fact holds again." The compiler proves the `with` lines from the code, then
proves the fact from them. This is one induction step written out by hand.

Inside `by` nobody may assume the fact. The struct cannot be copied, and a
call cannot take an argument through which the callee could reach it, under
any name. A read through another name for it learns nothing.

**`lemma`.** Induction over a number with no loop to carry it.

```evg
lemma twice(n: usize, total: usize) where total == 2 * n ensures total >= n {
    if n == 0 {
        return;
    }
    twice(n - 1, total - 2);
}
```

A `lemma` is written as a function that returns nothing, and it is never
run: a call proves the `where`, learns the `ensures`, and leaves no code,
not even for its arguments. Its body is the proof, checked like any body.
The first parameter is the measure. A call to itself must pass a first
argument that is not negative and is smaller than its own, so the calls end
and the callee's `ensures` is the induction hypothesis. Because it is never
run it has no loops and no assignments, takes nothing it could write
through, and calls only lemmas; two lemmas cannot call each other. Each of
these would let `ensures false` be proven by code that never returns.

A proof by cases returns in every case, one `if` each, which keeps every
goal small. `std::utf8::joined` (two valid runs copied end to end are
valid) and `std::utf8::cut` (a valid run cut before a byte that starts a
character is valid) are written this way.

Not there yet: `Integer` parameters, and an `if` on a proposition. The
parameters are machine numbers and the `if`s are ordinary conditions.

### 7. `trustme`

```evg
fact held = typeof(*slot) == T by {trustme};
fn replace(slot: &mut T, value: T) -> T by {trustme} { ... }
```

`trustme` proves anything, including false things. A trusted fact is
believed from then on. A trusted function's body is not checked, its contract
is believed by every caller, and only there may a cast forge a pointer. A
struct's own facts cannot be trusted.

It exists because some truths live outside the language: what a syscall
does, what the CPU does, what the bytes at an address are.

Every guarantee Evergreen makes is "true, if every `trustme` is true". A
wrong `trustme` is the only way to get a segfault besides stack overflow. So:
keep them few, keep them at the bottom of the stack, and `grep trustme` is
the audit.

## Floats

The solver knows exactly what a float computation does, and it knows that is
not what the same computation does with real numbers.

```evg
let tenth: f64 = 0.1;
let fifth: f64 = 0.2;
let half: f64 = 0.5;
let quarter: f64 = 0.25;

fact exact = half + quarter == 0.75;
fact lossy = tenth + fifth != 0.3;
fact nearby = tenth + fifth == 0.30000000000000004;
fact subset = represents(half, 0.5) && !represents(tenth, 0.1);
fact decimals = 0.1 + 0.2 == 0.3;
```

All five are proven. The last one has no floats in it: written numbers are
exact `Rational`s, and they stay exact until one is stored in a float type.
`represents(x, q)` says "the float `x` is exactly the number `q`".

### How

`core/floats.evg` is IEEE 754 written in ideal Evergreen: decode the bits to
a `Rational` (or infinity, or NaN), do the arithmetic exactly, round to the
nearest float, ties to even. `core/ops.evg` defines the float ops by it:

```evg
pub fn add<T: Float>(a: T, b: T) -> T
    ensures result == float_sum(a, b);
```

An `ideal fn` is a function in the logic too:

- applied to **known** values, the compiler runs it. `tenth + fifth` becomes
  the one float it must be;
- applied to **unknown** values, it stays `float_sum(a, b)`. The solver knows
  nothing about it except that the same inputs give the same output.

So for unknown floats nothing about real arithmetic leaks in:

```evg
fn total(a: f64, b: f64, c: f64) -> f64
    ensures result == a + b + c
{
    a + b + c
}
```

This is proven. Change the `ensures` to `a + c + b` and it is rejected:
`float_sum(float_sum(a, b), c)` and `float_sum(float_sum(a, c), b)` are
different terms and nothing says they are equal. With known values the solver
can show they really differ:

```evg
let huge: f64 = 1e16;
let one: f64 = 1.0;
fact order_matters = (huge + one) - huge != (huge - huge) + one;
```

### What `==` means on floats

- In a `fact`, `where` or `ensures`: the same value. `0.0` and `-0.0` are
  different; a value equals itself.
- In code that runs (`if x == y`): the machine's comparison. NaN is not equal
  to itself and `0.0 == -0.0`. So after `if x == x { return; }` the solver
  does not assume the rest is unreachable.
- `==` on a struct that holds floats is rejected in code that runs. Compare
  the fields.

`<`, `<=`, `>`, `>=` mean the machine's comparison everywhere.

### What is not known

- Nothing ties unknown floats to numbers. `a + b >= a` for positive floats is
  true and not provable; there is no rounding theory in the solver, only
  exact computation on known values.
- `x as isize` on a float is the truncated value when it is finite and fits.
  Otherwise the result is just some `isize`: machines disagree there.

## Ideal code is proven by running it

Ideal code is type checked when it is loaded, like any other code. Its facts
are a different matter: `ideal fn`s run inside the compiler, so their facts
are proven by execution:

- `where` and `ensures` on an `ideal fn` are checked on every call. A broken
  one is a compile error at the call that broke it.
- A `fact` with `forall(x: Boolean)` or `forall(x: Byte)` is run on every
  value.
- A `fact` with `forall(x: Integer)` is run once on an *unknown* `x`.
- A `fact` with `forall(bytes: list<Byte>) where bytes.len() == n` is run
  once on `n` unknown bytes.

A fact written in an `ideal trait` is proven for every impl of it. That is
how the literal laws in `core/core.evg` work:

```evg
fact lossless = forall(x: L) {
    let made = Self::try_from(x);
    made is Ok => Self::into(made as Ok) == x
};

fact bounded = forall(bytes: list<Byte>) where bytes.len() == size_of(Self) {
    Self::MIN <= Self::into(bytes) && Self::into(bytes) <= Self::MAX
};
```

`lossless` says no literal changes on the way in and out. `bounded` says the
type's `MIN` and `MAX` are honest, which is where the solver's
`0 <= n <= usize::MAX` for every `n: usize` comes from.

The compiler runs these bodies with `x` as a symbol instead of a number.

- Arithmetic on a symbol builds a formula instead of a value.
- `x % 256` and `x >> 8` become two new symbols `r` and `q` with
  `x == 256 * q + r` and `0 <= r < 256` as hypotheses.
- An `if` on something unknown splits the run in two, one per answer, each
  with its answer as a hypothesis. A side the solver can rule out is skipped.
- Every `where` and `ensures` met on the way must be proven, not just true.
- At the end of each run the solver (arithmetic, mostly) must prove the result
  from that run's hypotheses.

Lists keep a known length the whole time, so recursion over the 8 bytes of a
`usize` just runs. Recursion that depends on the unknown itself does not
terminate symbolically; the compiler stops at its depth limit and says so.

## What is trusted

A proven program is correct if these are:

- every `trustme`,
- the machine and platform directories: the contracts on their ops and the
  bytes they emit. A contract has to say what the machine really does. The
  compiler also uses it to work out `op(known, known)` ahead of time, and the
  tests build every example both ways (`EVG_NO_FOLD=1` turns that off) and
  compare, so a contract that disagrees with its machine shows up there,
- the compiler and its solver.

Nothing else. No test is needed for a property that has a fact.

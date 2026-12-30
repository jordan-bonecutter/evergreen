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
use std::mem::box::Box;
use std::mem::counted::Counted;

type Rc<T> = struct {
    payload: shared(Counted(T));
} where {
    fact count_is_accurate = self.payload.count == share_count(self.payload);
};

impl<T> Rc<T> {
    fn new(value: T) -> Self {
        let fresh = Box<Counted(T)>::new(Counted(T) { data: value, count: 1 }).leak();
        fresh.count = 1;
        Self { payload: fresh as shared(Counted(T)) }
    }

    method& get() -> &const T {
        &self.payload.data
    }
}

impl<T> Drop for Rc<T> {
    method drop() {
        if self.payload.count > 1 {
            update self.count_is_accurate by {
                self.payload.count -= 1;
                let gone = self.payload;
            }
        } else {
            let last = Box<Counted(T)>::adopt(self.payload as owned(Counted(T)));
        }
    }
}

impl<T> Clone for Rc<T> where !lends_mut(T) {
    method& clone() -> Self ensures result.payload == self.payload {
        update self.count_is_accurate by {
            if self.payload.count == usize::MAX {
                panic("an Rc cannot be shared more than {usize::MAX} times");
            }
            self.payload.count += 1;
            Self { payload: self.payload }
        }
    }
}
```

Here we get a very good idea of how evergreen understands facts. Facts can be
attached to data, as we see with the `update` clause calling out
`count_is_accurate` on a specific `Rc`. `Counted` states nothing and its
fields are open: the fact on `Rc` claims the `count` behind every
`shared(Counted(T))`, so a write through any of them answers to it.
`Clone` holds only where `!lends_mut(T)`: the clone copies `self.payload` from behind
`&self`, and were a `T` to hold a `&mut`, the two handles would both reach it.

A refinement, `type Unlocked = u8 where self != 0;`, is checked as a struct
of one unnamed field whose only fact is the `where`, with `self` standing
for the field. `Unlocked(value)` builds it and proves the fact, and
`state.into_u8()` reads the field and assumes it. `state as u8` moves a
variable's value to a second place of the base type, which has no fact, and the
first is dead until an `Unlocked` is assigned.

A constant is not proven, it is computed: the compiler works out each fact of
a struct or refinement in a constant, however deeply it sits, and a false one
is an error at the constant. A fact the compiler cannot compute (a `forall`,
a `prop`, a call that runs at runtime) keeps its type out of constants, and
so does a `from_literal` on a struct with facts, whose bytes nothing checks.
A constant that holds a `str`, or another type with a `from_string`, is built
where it is used, since its text has no address before that, so its facts are
also proven there, like those of a struct literal: `self.name.len > 0` is
computed at the constant and proven at the use, and a fact about the bytes of
the text, which the prover does not read, is refused at the use. The numbers
in any other struct constant are known where it is used: `ONE.v == 1`, and
which variant a pattern holds.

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
| a machine operation, such as `a / b` | its `where`: for integer `/` and `%`, `b != 0`, and on a signed type not `MIN / -1` |
| `x / 2` or `x % 2` in a proposition | that `x` is not negative: the divisor is a positive constant, and the two mean what they mean when they run |
| `x / d` or `x % d` with a variable `d` | nothing: the two are opaque, and where `d > 0` and `x >= 0` are known the solver learns only `0 <= x % d < d` and `x == x / d * d + x % d`; with both literal they are computed |
| `let x: u8 = 300` | nothing: the type's `from_literal` runs at compile time and refuses it |
| `x + y` on `f64` | nothing: the result is defined, even when it is infinity or NaN, and unknown to the solver |
| `data[i]` | `i` is in bounds and the plane is alive |
| `*slot = x` where `*slot` is a union | the place holds no member that needs a drop (not asked of the function's own locals) |
| `run[low..high] = shape(T)::uninit()` | the bounds, and no item of the run holds a member that needs a drop |
| a `while` loop | the facts stated before it still hold after the body |
| `update f by {...}`, `update f with {...} by {...}` | `f` holds again after the `by` block |

A quotient by a constant is known exactly when its argument is, or is known
equal to, a sum whose terms are multiples of the divisor but at most one: with
`seen % 2 == 0`, `(seen + 1) % 2 == 1` and `(seen + 1) / 2 == seen / 2`; always
`(k + k) % 2 == 0` and `(2 * k + 1) / 2 == k`. The one left over is split on
its remainder, so these facts cost nothing where no proposition divides.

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

The error says why, in one clause after what failed: the write, call, loop or
`if` after which what the goal reads stopped being known (`` `pair.high` was
written by the call to `raise` at f.evg:13:7 ``, with a `note:` line at the
write itself when it sits in another function), that the goal is false here
with the values that make it so, or values the counterexample may take
(`` nothing known rules out `people` == 0 ``).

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

Handles `&&`, `||`, `!`, `=>`, `<=>` and `if`.

`a || b` as a hypothesis means two possible worlds. The solver tries each one
and needs a contradiction in both. `a && b` is just two hypotheses. `a => b`
is `!a || b`.

A known `a || b || c` is split one way at a time: the goal under `a`, then
under `!a && b`, then under what is left. A goal that is a conjunction with
a `p || q` in it gets `q` from `!p`.

Cost: each `||` can double the work. Ten of them stacked is a thousand
worlds. This is the usual reason a proof is slow, and the reason to keep
branchy code in small functions.

### 2. Equality

`a == b` in a proposition is "the same value", for values of any one type:
numbers, booleans, pointers, structs and tuples (field by field), unions and a
generic `T`. A tuple may be written out on the right: `result == (a, b)`. It never calls `eq`, so two `String`s that hold the same text in
different places are not `==` here. This is how `Option::Some(value)`
promises `(result as Some) == value` and `or_panic` promises it back.

If `a == b` then anything computed from `a` equals the same thing computed
from `b`: `f(a) == f(b)`, `a.len == b.len`, `data[a] == data[b]`. The solver
keeps groups of things known to be equal and merges groups as it learns more.
A known `p || q` about `a` proves the same `p || q` about an equal `b`.
A contradiction is two things in one group that are known to differ.

This is what lets a fact about `self.len` survive when you copy it into
`let n = self.len`.

`address(p)` is an unknown `usize` of the pointer `p`, and nothing more: two
reads of one reference are equal, so are the addresses of one place reached
twice while nothing moved it (`address(&x) == address(&x)`, an `ensures
address(result) == address(item)` of a function that returns `item`). It is
never known to differ from another address, to be above 0 or to be aligned:
a wide view may point anywhere in a run. After a call that may move a run,
as `push` may, an item's address is a new unknown
(`tests/address.evg`, `tests/reject/address_moved.evg`).

Moving a value keeps what it is. An `owned` pointer copied to a new place is
the same pointer, so what it points at has the same address; a union is the
union of the parts it holds; and `replace` promises `*slot == value` and
`result == old(*slot)`. So after
`replace(Option<Frame>)(&mut slot, Option<Frame>::Some(frame))`,
`address(&*((slot as Some).memory))` is the `address(&*frame.memory)` read
before (`tests/address_moves.evg`).

`typeof(x) == U` with `U` a union says `x` holds one of `U`'s members, and
is true outright when every member of `x`'s own type is one, as `T` is in a
`Vec<T>`'s storage when `T` is `u8 | shape(u8)`.

`x as T` in a proposition is the `T` inside `x`, and it means something
only where `x` holds a `T`. A comparison that reads through one is proven
only together with `typeof(x) == T`, and under a `!` or before a `=>` it is
a premise only where `typeof(x) == T` is one too. So `result is Some =>
(result as Some) < n` is proven from the `Option`'s own fact, and
`items.data[5] as u8 == items.data[5] as u8` past the length is refused:
what is not a `T` is never read as an unspecified one. Beside a `<=>`, or
in an argument that is a truth, the member is proven outright. A slice
`&run[low..high]` in a proposition is read the same way, with its bounds
as what must hold, and `&run[0..n] as &const array_head(T)` says every
item below `n` is a `T`. A `prop` that mentions itself cannot use `as`;
cast the argument where it is called. What a callee proved is taken as it
was proved: a caller pays nothing for the casts in an `ensures`. In an
`ensures`, `old(x as T)` needs `x` to hold a `T` on entry, which the
function proves from the facts of the struct `x` is read from.

`a[n]` and `a[0]` are the same value once `n == 0` follows from what is
known, also when only arithmetic says so. An index that is a sum follows
what is known of its parts: with `j == 0`, `a[k + j]` is `a[k]`; with
`i == at + 2`, `a[i - 1]` is `a[at + 1]`.

`data[i]` on a run that may be absent (`Null | owned(array_head(T))`) is
still an unspecified value in a proposition, like an index past the end.

### 3. Integer arithmetic

The solver handles statements built from integers, `+`, `-`, `*`, `<`, `<=`
and `==`. There is no `by {omega}` to
write: it is always on, and bounded, so on a large enough problem it gives
up rather than search. Two opposite bounds (`a <= b` and `b <= a`) make
`a == b`, which is how `at == text.len` is known after a loop.

A bound `k + 3 <= n` that the known `k + 1 <= n` does not give is tried one
step at a time: `k + 1 == n` makes `data[k]` and `data[n - 1]` the same
value, and if what is known of them differs, `k + 2 <= n`; then the same
for `k + 2 == n`. At most three steps (`GAP` in `compiler/prover.evg`).

How: each hypothesis is a line cutting the number space in half. Omega checks
whether any integer point is left on the right side of all the lines. None
left is a contradiction. It knows integers have gaps, so `2 * x == 1` is
false for it, and `x < y` is the same as `x + 1 <= y`.

Products are multiplied out: `(a + b) * (a + b)` is the same term as
`a * a + 2 * a * b + b * b`, each product of unknowns (a monomial) one more
unknown to the linear part. A product whose result would hold a monomial of
more than four factors, or that multiplies more than 64 pairs of terms
(`DEGREE`, `SPREAD` in `compiler/terms.evg`), stays one opaque number, as
every product was before. A square `p * p` is known `>= 0`, two factors
`>= 0` give a product `>= 0`, and for rationals a factor `== 0` gives a
product `== 0`. Nothing else multiplies a fact: from `q == 0` to `a * q ==
0` is that last rule, which is what a proof by "multiply both sides" needs
to be written as (`tests/sphere_lemmas.evg`).

What it cannot do:

- `&`, `|`, `^`. Opaque, except that the result is in range. Shifts by a
  constant are fine: they are multiplication or division by a constant.

Machine numbers are not integers. What `x + 1` means on a `usize` is whatever
the machine's `add` promises:

```evg
ensures (T::MIN <= a + b && a + b <= T::MAX) => result == a + b
```

So you get the sum only once the solver knows it fits. If it might not fit,
`result` is just some `usize`, and any fact that needed the sum fails. Inside
a proposition all arithmetic is exact integer math. The solver's numbers are
exact rationals: below 2^62 a machine word, past it a fraction of two big
integers (`compiler/numbers.evg`); a step whose numbers pass 4096 bits is left
out, so it proves less, never something false. When a proof fails and
would succeed were such a sum known to fit, the error names it: ``the operation at
…:4:10 may not fit in `usize`, and then nothing is known of its result``. So
`if x + 2 > len { return false; }` does not give `ensures result => x + 2 <=
len`, and `0..len - w + 1` gives no bound when `w` may be 0: test `x > len
- 2` after `len >= 2`, or loop `while i + w <= len`.

### 4. `forall`

```evg
fact zeroed = forall(i: Integer) where 0 <= i && i < n { data[i] == 0 };
```

**Using** a `forall`: it is a fact factory. Pick an `i`, get a fact. The
solver picks every `i` that shows up as an index in the goal or the
hypotheses, so `data[k]` anywhere makes it try `i = k`. An index inside the body of a named proposition counts when that
proposition is the goal. If the `i` you need never appears in the code, the
solver will not think of it. Mention it in a step.

**Proving** a `forall`: the solver invents a brand new `i` it knows nothing
about except the `where`, and proves the body for it. True for an unknown `i`
is true for all `i`.

There is no decision procedure here. `forall` is the main way a true fact
goes unproven.

**A range that grows.** A `forall` over `0..n` is known and one over
`0..n + c` is wanted: the arbitrary `i` is split where the known range
ends. Below the end the known fact is taken at `i` itself, and each part
of the wanted body is read off from it and from what the stores say: no
search runs, so the old items cost one pass over the body. It fails when a
store lands inside the old range, when the body reads an item a store
changed, or when the body needs more of the bound than the old one gave
(`tests/reject/forall_carry_*.evg`). Past the end, when `c` is at most four,
`i` is each new index in turn (`i == n`, `i == n + 1`, ...), so the goal is
about named items. The cost does not depend on `n`, and nothing is written
for it:

```evg
fn two_more(to: &mut array_head(u8, n: ideal room), room: usize, at: usize)
    where at + 2 <= room
    where forall(i: Integer) where 0 <= i && i < at { to[i] < 10 }
    ensures forall(i: Integer) where 0 <= i && i < at + 2 { to[i] < 10 }
{
    to[at] = 1;
    to[at + 1] = 2;
}
```

A loop fact over `0..done` kept across `done += 1`, a struct fact kept by
an `update` that writes past `self.len` and adds to it, and a run that
gains a copy of another (the split is then at the seam, with nothing to
enumerate) are the same proof. After several stores to one run, an item
none of them wrote is known equal to what it was before the first, and an
item one of them wrote keeps its value across the later ones
(`tests/forall_grows.evg`).

A quantified fact that reads `a[i]` is used at `i == k` for an `a[k]` in
the goal, and not also at `k - 1` because its body reads `a[i + 1]`.

`a[j]` and `a[k]` are one item when the known bounds force `j == k`, as
`to + half == low + high` and `low == half` force `to == high`, and a
`forall` whose bounds leave one index (`0 <= i && i < v.len` with
`v.len == 1`) is that item. The split takes its ends only from facts that
read the goal's run or a run stored from it, and past an end the first
indices are taken one at a time until a known range covers the rest, so
`1..to`, the item at `to` and `to + 1..len` make `1..len`
(`tests/point_foralls.evg`). A store to an item of a `T | shape(T)` run
keeps the value, since its tag takes no bytes, and an item read at an index
known apart from a store's reads what was there before it.

`data[i]` in a proposition is one value for one `i` when `data` is a run
behind a pointer (`array_head`, so a `str`'s bytes, or an `array(T, n)` a
pointer points at, `tests/array_frame.evg`). `data[k] = x` changes
the value at `k` and no other, so a `forall` over the rest still holds. A
call or a write through another pointer that can reach the run leaves
nothing known of any element.

A `Vec`'s items are followed the same way inside one function.
`v[i]` in a proposition is the item at `i`, and it means something only below
`v.len`. It is short for `v.data[i] as u8`: what the `plane(...)` in the
`ensures` of a type's `index` names, so it works for any type that has one:

```evg
fact first = v[0] == 7;
v[1] = 3;
fact still = v[0] == 7;
```

A call keeps the items it did not write ("Values move", below) and what its
`ensures` says. Every `ensures` is proven where it is written, also in a
generic function no proposition reads from (`tests/vec_items.evg`):

```evg
fn set<T>(v: &mut Vec<T>, value: T)
    where v.len > 2
    ensures v.len == old(v.len)
    ensures forall(i: Integer) where 0 <= i && i < 2 { v.data[i] as T == old(v.data[i] as T) }
{
    v[2] = value;
}
```

- `push` and `reserve` keep every item; `pop`, `swap`, `insert`, `truncate`
  and the others that write an item below the length end what is known of
  all of them. A pushed item is known equal to the value pushed, and a
  `forall` about the items before the push is still known about them, so a
  `forall` over all the items holds again once the pushed one meets it
  (`tests/push_foralls.evg`), also over a length known to be a constant, such
  as a push onto an empty `Vec`.
- An `update` starts from the struct's facts: inside it the facts as they
  stood when it began are known, though no longer about what it writes.
- A struct item is followed field by field: a write to one field leaves its
  siblings and the other items as they were, and an item of an array of
  structs holds its type's facts (`self.tag == 0 => typeof(self.payload) ==
  T` for an `Option<T>`), so a `forall` over `Option` items is carried past a
  `replace` of one of them (`tests/compound_items.evg`).
- Two array fields of one struct are known apart: a write to an item of one
  keeps what is known of every item of the other, so a fact may pair them
  (`entry[i] == address + flags[i]`, `tests/sibling_items.evg`).
- A repeat literal `[x; n]` of a constant `x` (a number, a struct of
  constants, a variant of constants such as `Option<T>::None()`) holds the
  same value in every item, so a `forall` over its items is known where it
  is born, in the struct it builds and behind the pointer it is stored
  through (`*memory = [0; n]` gives `memory[i] == 0`,
  `tests/repeat_birth.evg`). An `x` made at run time is evaluated per item
  and gives no `forall`; a write through an index to a local array ends
  what is known of its items.
- Gap: an item fact whose sides differ by one of two constants
  (`e[i] == a + 3 || e[i] == a + 7`) is not carried past a write to that
  item; keep the constant in a second array and pair them as above.
- A caller that has stated nothing about items skips an item `ensures` at
  its calls. That skips a use, never a proof.
- A chain of about three calls is followed; after that, state it again.
- The item is a number (`u8`, `usize`, ...) or a struct whose fields are.
  In a generic body the items of a `Vec<T>` may only be compared with each
  other.

**Values move.** When a `Vec` reallocates, its items move to a new block. A
reference into the old block is dead; what was known of an item still is:

```evg
if v[0] == 7 {
    v.push(1);
    fact still = v[0] == 7;
}
```

An address is not a value: one taken before the call is not known equal to
the same item's address after it (`tests/reject/address_moved_valued.evg`),
while the item still equals what it held (`tests/address_moved_values.evg`).

One clause says so, `modifies run[old(n)..]`:

```evg
mut method& push(value: T)
    ensures self.len == old(self.len) + 1
    modifies self.data[old(self.len)..]
```

It promises two things: the items of the run below the entry `n` are the
values they were, wherever the run now is, and `n` is at least what it was.
`n` is any `usize` behind the same `&mut` parameter. The clause says nothing
of other fields; what is written of them is inferred, as always. It is an
obligation like an `ensures`: on every path each store into the run must
start at or past the entry `n`, each call that writes the run must keep it
too, and `n` must not have shrunk at the `return`. A `by {trustme}` function
is believed, and `std::alloc::resize`, the one that reallocates, says it.

A function that states nothing keeps the items when nothing in it writes the
run or its `n` except calls that keep them. So your own function built on
`push` needs no text, however often it pushes. One that stores into a run
itself states the clause or keeps nothing. Pushing and popping keeps
nothing, and neither does writing one run from two different `n`.

The caller keeps what it knows of `v[i]` when it can prove `i` below the
length at the call: the value, its fields, which variant it is, and a
`forall` over the items. It does not keep what an item points at (the items
of a `Vec` in a `Vec`, the count behind an `Rc`). When one branch reallocates
and the other does not, both agree on the items afterwards
(`tests/values_move.evg`). A store through a slice `&mut run[low..high]` keeps
the items below `low` in the same way.

A loop knows by itself that the length does not fall when every write to it in
the body is a call that promises so. The items still need their loop fact,
nothing else (`tests/loop_grows.evg`):

```evg
fact start = v[0] == 7;
for i in 0..100 {
    v.push(i);
}
fact still = v[0] == 7;
```

A `pop`, a store to the length or a new `Vec` anywhere in the body, also in a
branch, ends that. When an item is not known to be below the length where the
loop writes past it, the error names the item.

Moving the whole `Vec` keeps what is known of its items, with no text: into
another variable, a struct field, an argument or the result
(`tests/moved_vec.evg`):

```evg
if v[0] == 7 {
    let held = Held { run: v };
    fact still = held.run[0] == 7;
}
```

What an item points at is forgotten here too, and `std::mem::replace` promises
nothing of what it returns.

**Frames.** A call changes only what its callee writes. Each function's
write set is worked out once, while that function is checked: places reached
from its parameters, as fields and `*`, a run behind a pointer counting as
one place. `EVG_TRACE=1` prints them (`foo modifies *y if the test at
a.evg:2:9 holds`). A write under an `if` on parameters the function never
assigns, or after an early `return` from one, carries that test: the caller
replays it on its arguments and keeps the place's value where it is false.

```evg
fn foo(x: usize, y: &mut usize) {
    if x & 0x1 == 0 {
        *y += 1;
    }
}
```

After `foo(3, &mut y)`, and inside `if x & 0x1 != 0` after `foo(x, &mut y)`,
`y` keeps its value. `modifies` may state the places instead, each with an
optional condition, a proposition over the values at entry:
`modifies pair.a, pair.b if wide`. Every write of the body to a parameter the
clause names must land in a named place, and where the place has a
condition, the condition must hold at the write (or follow from the
callee's own condition, at a call). Callers see the stated places. `Vec`
states its own: `swap` writes `self.data`; `truncate`, `clear` and `remove`
write `self.len` and `self.data`; so a caller keeps the capacity across all of
them and the length across `swap` (`tests/vec_modifies.evg`).
Places are followed word by word up to 512 words into a value, so a large
struct keeps a `Vec` length that a call only grows (`tests/frame_wide.evg`).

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
- A run that is a slice `&a[low..high]` has the values of `a` moved down by
  `low`, so a `prop` over a suffix is provable, and a write to `a` outside
  the slice keeps what is known of the slice.

Why this is sound: a `prop` that mentions itself means the least truth
that satisfies its body, which exists because it mentions itself only
where that can make it truer. Build that truth in rounds from "never". In
each round the body at `(a, n)` reads `a` below `n` and asks about smaller
lengths, so by induction on the rounds two runs that agree below `n` get
the same answer at `n`. An index below zero reads nothing real and is taken
to be the same for every run: inside such a `prop`, `a[n - 1]` at `n == 0`
is not the byte before a slice. A read written beside its own bound, as in
`1 <= n && a[n - 1] < 128`, can never be below zero and costs the solver
nothing more.

It may mention itself only where that can only make it truer: not under
`!`, before `=>`, beside `<=>` or `==`, in a `forall` guard, or in an
argument. That is what makes the definition mean something: `prop liar(n) =
!liar(n);` is refused. An argument cannot hold a `forall`.

**Inside an ideal fn.** `prop` is also a statement of an `ideal fn` body
(nowhere else in a body). It sees the ideal fn's parameters (`T`, `less`),
the compile-time `let`s before it and the file's constants, and it is named
by the propositions written after it in that body: the `where`, `ensures`
and facts of the fns, lambdas and structs it makes. It means the file-level
`prop` with those values in place, and an application of the ideal fn makes
one, so equal arguments share it and other arguments do not. The proof cache
keys its atoms by where it is written and the closed-over types and
functions, never by the order instances were made (`tests/fn_props.evg`,
`tests/reject/fn_prop_*.evg`).

```evg
ideal fn ordered(T: type, less: fn(&T, &T) -> bool) -> fn(&array_head(T), usize) -> bool {
	prop sorted(run, n) = n < 2 || (!less(&run[n - 1], &run[n - 2]) && sorted(run, n - 1));
	fn(items: &array_head(T, n: ideal len), len: usize) -> bool ensures result => sorted(items, len) {
		...
	}
}
```

**Calls.** A function that returns `bool` may be called in a proposition
when it takes no capture and each argument is, or points at, numbers and
truths (no pointer, no union). `less(&a, &b)` is then a truth that depends
only on the values behind its arguments, and every call that runs, anywhere
in the program, teaches `result == less(&a, &b)`. A body that is one
comparison of fields and parameters (`a.key < b.key || a.key == b.key && a.rank
< b.rank`, other such calls inside) also gives the solver its meaning, at each
index a `forall` is used or proven at. This holds only if the function is
quiet: given the same arguments it gives the same answer and changes
nothing, so it stores outside its locals, drops, and calls only quiet
functions or ones that never return. The compiler checks that and refuses the
proposition otherwise (`tests/comparator_proposition.evg`,
`tests/reject/comparator_*.evg`).

Not there yet: a call whose argument holds a pointer (a `str`). Its answer
depends on memory behind the pointer, so the truth would have to change
exactly when that memory is written. That needs a memory version per kind of
item (u8 runs, `str` runs, ...) that every store, call and wide view advances
only for the kinds it may write, so that sorting a run of `str` does not
forget what is known of the bytes they point at.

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
changed. A loop inside another carries the outer loop's facts as its own
wherever they hold as it starts and its body keeps them, so they are never
restated; one it does not keep is left out of it (`tests/loop_facts_carried.evg`). A `continue` in a `while` proves the facts where it stands, on its
own path; the end of the body proves them after its `if`s have joined, where
less is known, so a loop that steps by a width it chose says `continue` in
each arm. A number an `if`/`else if` chain sets to `x + a`, `x + b`, ... in
its arms is known to lie between the smallest and largest of them, so
`depth += 1` in one arm, `depth -= 1` in another and nothing in a third keep
`depth + at <= len` with `at -= 1` in each. The body of `for i in from..to` starts knowing `i < to`, and
`from <= i` unless it writes `i` or takes its address.

**What a loop forgets.** At the top of a loop the compiler forgets what it
knew of every byte the body may write, so what it keeps holds on every pass.
It takes the writes one by one:

- A write through a pointer variable the loop never writes and whose address
  is never taken, or through a field address taken from it earlier on the same
  straight path, as `&mut self.right`, or into a local, forgets the bytes it
  names. A call forgets only the words the callee's summary writes. A union
  counts as any other field.
- What the written bytes point to is forgotten too, and so is everything a
  write through any other pointer (one loaded, taken from an item, or changed
  in the loop) may reach. A struct such a pointer may reach is forgotten
  whole, under every name.

```evg
for at in start..end + 1 {
    trace.add(self.outline.points[at], &mut self.coverage);
}
```

keeps `self.outline.points.len`: `add` writes the local `trace` and
`self.coverage`. With `trace` holding a `&mut self.outline` it is forgotten.

A store through a `shared` pointer forgets every struct behind a pointer. A
struct with an `ideal` field handed to a call is forgotten whole, and so is a
local whose field is assigned by name when it holds an array or an `ideal`
field or the field is a union. The pointers beside a written field are
forgotten, which costs knowledge but never soundness.

Where paths meet after a `continue` or a `break`, each value is known by the
path that was taken, exactly as after an `if` and its `else`: with
`if skip { continue; } v.push(i); count += 1;` the loop keeps
`v.len == count`. Two such jumps in one body are a branch inside a branch,
which the prover's depth may not reach.

**`update`.** An invariant has to break for a moment: in `Rc::clone` the
count is bumped before the new share exists. `update` marks that window
(`std/mem/rc.evg`):

```evg
method& clone() -> Self {
    update self.count_is_accurate by {
        if self.payload.count == usize::MAX {
            panic("an Rc cannot be shared more than {usize::MAX} times");
        }
        self.payload.count += 1;
        Self { payload: self.payload }
    }
}
```

Read it as: "`count_is_accurate` held before. Inside `by` it is off. After
`by` it holds again": the count rose by one, and so did the shares, by the
handle the block returns. When the fact needs a step the prover cannot find
alone, `with { ...; }` before `by` lists lines the compiler proves from the
code first, then proves the fact from the old fact plus those lines, as
`take` below does. This is one induction step written out by hand.

Inside `by` nobody may assume the fact. The struct cannot be copied, and a
call cannot take an argument through which the callee could reach it, under
any name. A read through another name for it learns nothing.

**A transition.** Inconsistent reads are allowed; inconsistent writes are
not. A write through a `&volatile` must be proven consistent: an item of a
`Volatile(array(T, N))` is written only where the compiler proves its index is
inside the range this thread holds, which no other thread's view covers
(ranges, below). A read through a `&volatile` is allowed and assumes
nothing, a plain write through one is refused, and an atomic transition is how
a write earns a consistent view. A transition is spelled `atomic update`: it
updates a fact of a place behind a `&volatile`, which other threads see, so
nothing in it is written but one atomic operation, and what a thread learns
is whether it is the one thread that may use a `Volatile(T)`. A plain
`update` of such a place is refused, and so is an `atomic update` of a place
no `&volatile` reaches.

```evg
type Seat<T> = struct {
    data: Volatile(T);
    word: usize;
} where {
    fact unlocked = self.word == 0 <=> inconsistent(self.data);
};

fn take(seat: &volatile Self) -> usize ensures result == 0 => consistent(seat.data) {
    atomic update seat.unlocked with { consistent(seat.data); } by {
        compare_and_swap(&seat.word, 0, 1)
    }
}
```

This is what a `Mutex` holds its value in; the words it sleeps on are beside it.

A `Volatile(T)` always holds a whole `T`; what changes is whether a thread's
view of it is consistent, a whole `T` that keeps its facts. It is made from a
`T`, with no thread's view consistent. In a contract `consistent(x)` says this
thread's view is, and `inconsistent(x)` that it is not; in a struct's fact,
which speaks for every thread, `inconsistent(x)` says no thread's view is.
Reached other than through a `&volatile`, no other thread can reach it, so it
is used as the `T` it is (`self.data as T` in a `drop` or `into_inner`). The
one line of a transition is `consistent(place)` or `inconsistent(place)`, and
the `by` is one call of an operation whose `ensures` is `atomic(...)`. The
compiler assumes the facts of the struct just before the instant, with the
word and the views unknown, and proves they hold just after whether or not the
operation took effect. This thread's view is consistent only where the facts
force that the operation took effect (a failed swap gives nothing), and
nothing is known of the word afterwards. Taking a view is refused when this
thread's is already consistent, and giving it up unless it is; `&mut place as
&mut T` behind a `&volatile` is allowed exactly when it is. A `&volatile` into
a struct with facts is taken only in such a `by`; a call given a `&volatile`
forgets what it pointed at, and also this thread's view when the callee may
make a transition. The words admit more than one consistent view at once, as
a reader-writer lock or a word-sized atomic could grant while no thread
writes; today one view at a time is all a transition grants, which is what
`Mutex` needs, since it lends a `&mut T`.

A consistent view is a claim about bytes other threads wrote, so assuming it
at an instant is a visibility claim as well as an atomicity one. Every atomic
operation promises, beside its `atomic(...)`, that the writes a thread made
before it are readable by any thread whose later operation on the same word
sees its effect (`platform::atomic`'s `///`). That is what carries a view
across threads: the thread giving one up writes the `T` and then makes its
operation (`Seat::give`'s `atomic_store`, in `Mutex::unlock`), and the thread taking one makes
its operation, sees that effect (`take`'s `compare_and_swap` from 0), and so
reads every write the last holder made. Nothing here leans on the machine's
own ordering; on a weakly ordered one the operations must be built to keep the
promise, not the proofs rewritten.

Being woken leans on more, and is argued, not proven, since a wake that never
comes hangs a program without breaking it. A `Mutex`'s unlocker writes one word
and reads another, and its sleeper does the same the other way round; one of
them sees the other's write only because sequential consistency puts every
atomic operation, on any word, in one order all threads agree on. A port owes
that too. A channel's waits do not need it: both sides meet under its lock.
A `shared(volatile T)`'s count is transitioned too: `atomic update` of the
fact that claims it, with no line, its `by` making exactly one atomic
operation (`fetch_add`, `fetch_sub`) and the copies, deaths and cast to
`owned` that go with it. The compiler forgets the count and the shares, assumes
the fact at the instant, and proves it after on every path that returns; once
the last pointer is cast to `owned` nothing is claimed, so nothing is owed.
The count alone needs only the instant. Freeing needs the visibility promise:
each drop's `fetch_sub` comes after every read its thread made of the value,
and the drop that sees one handle left sees every earlier drop's effect, so
it reads, drops and frees after all of them.
A field behind a `shared(volatile T)` whose type holds a `Volatile` in its own
bytes is reached only by a `&volatile` of the whole field. Every holder then
meets it as the rest of this section says, by its own transitions, and no
`&const` of it exists to assume facts another holder breaks. The rest of the
target has no `&volatile` but the count's, so nothing writes what a `&const`
reads. Which rule a field is under depends on its type alone, so all holders
agree; a generic is asked again for each type it is made for.
A field of `T | shape(T)` may be transitioned the same way, with
the line `typeof(place) == T`: the place holds the `T` while no thread does,
and a `shape(T)` while one does.

**Ranges.** A `Volatile(array(T, N))` place is claimed a range at a time,
`consistent(place[low..high])` and `inconsistent(place[low..high])`, which
`std::region::log` uses for its append-only log:

```evg
type Log = struct {
    state: usize;
    bytes: Volatile(array(u8, 4096));
} where {
    fact published = consistent(self.bytes[0..self.state / 2]);
    fact writing = self.state % 2 == 0 <=> inconsistent(self.bytes[self.state / 2..ROOM]);
};

fn published(log: &volatile Log, from: usize, to: usize)
    where consistent(log.bytes[from..ROOM]) && inconsistent(log.bytes[0..from])
        && from < ROOM && from <= to && to <= ROOM
{
    atomic update log.writing with { consistent(log.bytes[0..to]); } by {
        atomic_store(&log.state, to + to)
    }
}
```

`state` is the published length doubled, plus one while a writer holds the
rest: a writer takes it with `compare_and_swap(&log.state, seen, seen + 1)` from
an even `seen` and publishes with `atomic_store(&log.state, to + to)`.

Every thread sees the same two marks: items below the published mark are
consistent for every thread and are never written again, items from it up to
the held mark belong to the one thread that holds them, and the rest is
nobody's. In a struct's fact `consistent(r)` says `r` is published and
`inconsistent(r)` that no thread holds or has published any of it. A thread
carries its own view: how much of the published part it has seen, and the
range it holds, if any. In a contract `consistent(r)` says `r` is inside one of
the two, and `inconsistent(r)` that `r` starts at or past what it has seen and
holds none of it. Writing an item through the `&volatile` asks for a proof that
its index is inside the range this thread holds, and a slice
`&place[low..high]` is taken only of a consistent range; any other item is read one word at a time and assumes
nothing. A transition's line names a range, and the compiler decides what the
operation did from the facts, which hold whether or not it took effect:

- an operation that leaves the facts true as they were is a look: the line's
  range must be published, and this thread then sees everything published at
  that instant (`atomic_load`);
- taking a range needs nothing held, starts exactly at the published mark (a
  gap is refused), and must make the facts true with this thread holding it
  (`compare_and_swap`);
- `consistent(place[0..high])` by the thread that holds a range publishes up to
  `high`, which may not be below the published mark nor past what it holds,
  and gives the rest of its range up;
- `inconsistent(r)` covering all it holds gives the range up unpublished.

The published mark only grows, so what a thread has seen stays consistent.
Publishing and looking are the same visibility promise as a `Mutex`'s: the
writer's `atomic_store` of the mark comes after its writes into the range, and
a reader whose `atomic_load` sees that mark reads those bytes. A
call that may make a transition forgets this thread's view of what it is given,
and borrows into the array end at the next transition, as at a `Mutex`'s
unlock.

A single-producer single-consumer ring is the next user and fits the same
claims. Its words `head` and `tail` are counters that only grow, and the item
at counter `c` lives at `c % N`. The consumer holds the full slots
`[tail..head)` and the producer the free ones `[head..tail + N)`; nothing is
published. A push writes inside the producer's range and hands `[head..head + 1)`
to the consumer with one store of `head`; a pop reads inside the consumer's
range and hands `[tail..tail + 1)` back with one store of `tail`. Its facts read
`consistent(self.items[self.tail..self.head])` for the full slots and the same
of `[head..tail + N]` for the free ones, each held by one side. What it needs
beyond the log: two held ranges per place, each with its own start and end
term, where the log's one held range starts at its published mark, and
membership tested as `(i - low) % N < high - low` with `high - low <= N` instead
of `low <= i < high`. A thread's view is already a pair of terms the facts name,
never a count from zero, so the claim machinery stays: the ring adds kinds of
mark, not a new model.

**Erased functions.** Induction over a number with no loop to carry it is a
recursive function whose purpose is its `ensures`.

```evg
fn twice(n: usize, total: usize) where total == 2 * n ensures total >= n {
    if n == 0 {
        return;
    }
    twice(n - 1, total - 2);
}
```

A function is erased when running it could change nothing: it returns
nothing, states an `ensures`, takes nothing it could write through, and
its body stores nothing, drops nothing, has no loop, runs only quiet
operations and calls only erased functions. A call to it proves the
`where`, learns the `ensures`, and is then left out of the code; the
function itself is never emitted. Its body is the proof, checked like any
body. Such a function may call itself: its first parameter must be a
number, and the call must pass a first argument that is not negative and
is smaller than its own, so the calls end and the callee's `ensures` is
the induction hypothesis. Two such functions calling each other are not
erased, nor is one whose first parameter is not a number. Anything the
compiler cannot see is effect-free keeps the call, which costs time and
never soundness: a function that is run cannot prove `ensures false` by
never returning without also never returning to its caller.

A proof by cases returns in every case, one `if` each, which keeps every
goal small. `shorter` in `tests/induction.evg` cuts a recursive `prop`
short:

```evg
prop zeros(bytes, count) = count == 0 || (bytes[count - 1] == 0 && zeros(bytes, count - 1));

fn shorter(n: usize, a: &array_head(u8, n: ideal room), room: usize, k: usize)
    where k <= n && n <= room && zeros(a, n)
    ensures zeros(a, k)
{
    if k == n {
        return;
    }
    shorter(n - 1, a, room, k);
}
```

`raise` in `std/heap/class.evg` is one; most facts that hold position by
position are better said with a `forall`: `std::utf8` says every byte of a
valid run is right where it stands, so a cut at a scalar's start, a pushed
scalar and two runs joined are proven from the fact itself (section 4),
with no induction.

A function may also take `Integer` and `Rational` parameters:
it is then a lemma, must be erased, and an `if` in its body tests a
proposition (section 7).

### 7. Quantifiers over a whole domain

```evg
prop converges(s, l) = forall(k: Integer) where k >= 1 {
	exists(big: Integer) {
		forall(n: Integer) where n >= big { k * (s(n) - l) < 1 && k * (l - s(n)) < 1 }
	}
};
```

A `forall` over an `Integer` whose `where` gives its variable a lower and
an upper bound (`0 <= i && i < n`) is section 4's: a range, used at the
indices it reads. Any other `forall` (no `where`, one bound, over a
`Rational` or a `Boolean`) and every `exists` (same shape, `exists(x: D)
where g { p }`) quantifies over the whole domain. Every `forall` in the
tree when these arrived was of the first kind (291 of them), so none
changed meaning.

A quantified proposition over a whole domain is an atom to the solver: a
truth it knows or does not, compared by its text up to the names of its
variables. It is never split, never searched and never instantiated by
itself. It is used only through five rules, each one step at a lemma, a
function erased as section 6 says. A lemma may take an `Integer` or a
`Rational` (a function that takes one must be erased, and is refused
otherwise), and a `Call<A, R>` generic whose `A` is one of those and whose
`R` is one of those or `bool`: `s(n)` on such an `s` is a symbol applied to `n`, the
same value wherever the same `s` meets the same `n`, which the solver
never runs. A call to a lemma is proof only and makes no code; its
arguments are propositions' expressions, so `at(k + 1)` passes `k + 1`.

- **forall-intro.** A lemma whose `ensures` is `forall(x: D) where g { p }`
  (or a `prop` that is one) has `x` in scope in its body, a fresh value of
  `D` of which `g` is known and nothing else; the body proves `p` of it.
  Several `forall`s nested at the top of the `ensures` name several.
- **forall-elim.** Inside a lemma, a `forall` it knows (from its `where`,
  a call's `ensures`, a fact) is taken at each of the lemma's own
  parameters of the domain and its variables from the rules here, and at
  nothing else. To use one at a term, call a lemma that takes the term.
- **exists-intro.** An `exists` goal is tried at the same values: one of
  them that meets the body is the witness. `fn some(n: Integer) where p(n)
  ensures exists(m: Integer) { p(m) } {}` is the shape.
- **exists-elim.** A lemma whose `where` is `exists(x: D) where g { p }` has
  `x` in scope in its body, a fresh value of which `g` and `p` are known.
- **Induction** is derived: `std::math::ideal::induction::induction` concludes
  `forall(n: Integer) where n >= 0 { p(n) }` from `p(0)` and `p(n) => p(n +
  1)`, by forall-intro and an erased recursive lemma `reached(n, p)` that
  steps `n` down to 0 with an `if n == 0`. An `if` in a lemma's body tests a
  proposition: both arms are checked, each knowing its side.

A goal that needs a `forall` at a value no lemma names is refused, and the
error says to pass the value to a lemma that takes it; an `exists` with no
named witness is refused the same way (`tests/reject/quantifier_*.evg`).
`std::math::ideal::limit` proves `lim 1/n = 0` in five lemmas with no
`trustme` (`tests/quantifiers.evg`).

The limit is said with `1 / k` for every `k >= 1` instead of every rational
`eps > 0`. Over the rationals the two agree, since some `1 / k` lies below
any positive rational. That is a theorem about rationals, from the fact
that a positive rational's denominator bounds it below; once the solver
knows a rational as a numerator over a denominator, the `eps` limit arrives
as a theorem with its equivalence proof, and no axiom is ever needed.

Why this is sound. Each rule is a rule of natural deduction, and the lemma
gives each its side condition.

- An atom is a closed proposition: its variable is renamed to a binder that
  appears nowhere else, so what the solver learns of the atom as a whole
  says nothing of any particular value. Two atoms equal as text up to the
  names of their variables are the same proposition.
- Intro and exists-elim are the two rules with an eigenvariable: the value
  must be fresh, mentioned by no hypothesis and not by the conclusion. The
  variable is in scope only in the lemma's body, so the `where` and the
  other `ensures`, written outside that scope, cannot name it; it is a new
  unknown of the solver, equal to nothing. The lemma scope gives the
  eigenvariable condition for free. A body that proves `p` of a value
  nothing is known of but `g` proves it of every value meeting `g`; a body
  that proves a goal from `p` of a witness it knows nothing else of proves
  it from the `exists`. Each clause binds its own variables, so two
  `exists` in one `where` never share a witness, and a call of the lemma,
  also a recursive one, sees the quantifiers as atoms.
- Elim and exists-intro instantiate at a value of the domain: `forall x.
  p(x)` gives `p(t)`, and `p(t)` gives `exists x. p(x)`. A known false
  `exists` is a `forall` of the negation and is used the same way. The
  values are terms of the right domain: an `Integer` atom is never taken
  at a `Rational`.
- A symbol `s(n)` is a function of its arguments and nothing else: equal
  arguments give equal values, which is all the solver assumes.
- A lemma is erased, so its proof is checked and never run: it returns
  nothing, writes nothing, loops nowhere and calls only lemmas and quiet
  functions, also through its proof-only calls, so two lemmas proving each
  other are refused (`tests/reject/lemma_mutual.evg`); one that calls
  itself passes a smaller first argument that is not negative, the
  induction section 6 states. Its parameters are proof-only slots that hold
  no bytes; its calls sit in proof-only code, which nothing emits, and its
  body is emptied once proven, so no ideal value reaches the machine.

### 8. `trustme`

```evg
fact held = typeof(*slot) == T by {trustme};
mut method& free(old: Block) by {trustme} { ... }
```

`trustme` proves anything, including false things. A trusted fact is
believed from then on. A trusted function's body is not checked, its contract
is believed by every caller, and only there may a cast forge a pointer. A
struct's own facts cannot be trusted.

It exists because some truths live outside the language: what a syscall
does, what the CPU does, what the bytes at an address are.

An operation (`= register_op(...)`, `= stack_op(...)`) is declared only
under `machines/` and `platforms/`. A machine's operations are the
language's instructions and any code calls them: `+`, a lane shuffle,
`copy_bytes`, each total once its `where` and the lengths its parameters
name are proven. A platform's operation reaches outside the program, so it
is *raw*: only a `by {trustme}` function calls it. A platform vouches for
one by declaring it `by {trustme}`; then its types and `where` are its whole
contract and any code calls it.

```evg
fn write(fd: isize, buffer: &array_head(u8, n: ideal count), count: usize) -> isize
    by {trustme}
    = register_op(system_call(1), operands: [RDI, RSI, RDX], result: RAX, clobbers: [RCX, R11]);

fn raw_open(path: usize, flags: isize, mode: isize) -> isize
    = register_op(system_call(2), operands: [RDI, RSI, RDX], result: RAX, clobbers: [RCX, R11]);

fn storage() -> &mut array(usize, 64) = register_op(runtime);
```

`write` is checked at each call like a function. `raw_open` takes a number
for an address, so `open`, trusted, makes that number from a slice whose last
byte its `where` says is zero. `storage` is the allocator's own words:
nothing makes it safe to hand out, so it stays raw and only the two trusted
functions of `std/heap/storage.evg`, which hand out values, and the thread
start that moves a finished thread's shelves reach it.

Every guarantee Evergreen makes is "true, if every `trustme` is true". A
wrong `trustme` is the only way to get a segfault besides stack overflow. So:
keep them few, keep them at the bottom of the stack, and `grep trustme` is
the audit. Inside them, a reference made from a number is always spelled
`forge(&T, n)`, so `grep forge` lists every such address.

## Facts about what a struct borrows

A struct's fact may read through one of the struct's own `&const` or
`&mut` fields, one step and no further, and never through a `&T` field,
which may be either (`doc/BASICS.md`, "A struct that holds a `&T`"):

```evg
prop ascii(bytes, count) = count == 0 || (bytes[count - 1] < 128 && ascii(bytes, count - 1));

type Ascii = struct {
    data: &const array_head(u8, n: ideal self.len);
    len: usize;
} where {
    fact plain = ascii(self.data, self.len);
};
```

The struct is then a *view*: its fact is about bytes it does not own.
Nothing freezes the owner while a view lives. The rule is

> the fact is held until write.

A view's fact is true from where the view is made until something writes
what the fact reads, and that write ends it. What happens at the write
depends on where the view is.

**A view in the frame**: a local, a parameter, a call's result, or a field
by value of one of those. The function it lives in sees every write, so the
view simply stops being known to hold:

- the fact is assumed once, where the view arrives: as a parameter, as the
  result of a call, or copied out of memory. A struct literal proves it. A
  read of a field assumes nothing more;
- a write that can reach what the view borrows forgets the fact, the way it
  forgets any `fact` about those bytes. Section 5 says which writes keep
  it: a write at or past the length a `prop` reads, and for a view of
  `&bytes[low..high]` a write below `low` as well. A write through a
  pointer that may alias, or a call that may write the bytes, forgets it;
- nothing is refused. `text.len` and `text.data[i]` still work;
- the function proves the fact again wherever somebody else will take it
  for granted: when the view, or anything holding it by value, is passed to
  a call, returned, or stored into memory, and when a call is given a
  reference that can reach the local the view sits in. A view whose fact
  ended is refused there:

  ```
  cannot prove this `Ascii` still holds the fact at …, which is held until what it borrows is written
  ```

**A stored view**: in a union (so in an `Option`), in an array, or behind
any pointer (a `Vec`'s items, a struct reached through a reference). Whoever
reads it there assumes the fact, and no one function sees both the reader
and the write. So the write is refused:

```
this writes what a view kept in `texts` borrows, and a fact about borrowed bytes is held until they are written
```

The check follows the order of the code: bytes may be written before a view
of them is stored, and never after, in that function. A call counts as a
write to everything it may write through its arguments.

**A holder.** Through a `&mut` field the struct may also write what its
fact reads. That is a transition, as for its own fields: a write through
`self.data` proves the fact again where the statement ends, `update
self.small with {...} by {...}` spans several, and a `&mut` into the field
lives one statement. Handing the holder to a call proves the fact there; the
callee keeps it by the same rule, so after the call the caller has it back.
A write by anyone else is the rule above: it ends the fact
(`tests/mut_view.evg`, `tests/reject/mut_view_*.evg`).

**Across a call** nothing new is needed. A call is already refused when two
of the references it passes reach the same storage and one of them can
write it. So a function never receives a view together with a way to write
its bytes, and what it reaches through one writable parameter is borrowed
by no view it reaches through another.

Why this is sound. Say a view is *held* when its fact is true of memory as
it is now. The claim, at every point outside an `update`:

> every stored view is held, and a view in a frame is held unless the
> verifier, in the function whose frame it is, knows nothing of its fact.

- *Made.* A struct literal proves the fact.
- *Assumed.* A fact is assumed for a parameter (the caller proved it at
  the call, and the callee has written nothing yet), for a call's result
  (the callee proved it at its `return`), and for a view read out of memory
  (stored views are held). It is not assumed for a view read through a
  pointer that may point at one of the function's own locals.
- *Written.* A write to bytes a view reads is made by some function, or
  by a call it makes. Views in its own frame: its verifier runs the write
  and forgets what it knew of those bytes, as it does for every local
  `fact`. Views it has stored, or handed to something that stored them:
  the borrow check has the loan from where the view is kept to the bytes,
  and refuses the write. Views in a caller's frame or stored by a caller:
  the caller sees the call as a write to what the argument reaches, and
  the same two cases apply to it, and so on up. Views the function was
  given: it has no way to write their bytes, by the rule for calls.
- *Handed on.* Each place a view leaves the frame (argument, reference,
  `return`, store) proves the fact, so nobody assumes a fact that ended.

Three things in this are argued and not checked by the compiler:

- a member of a generic such as `Vec<T>` is verified once for an unknown
  `T` and not again for a view type. It only moves its `T`s, receives each
  one held, and by the rule for calls cannot write what they borrow;
- the borrow check's picture of what each pointer reaches is what the
  refusal of writes relies on, as moves and frees already do;
- a struct that was handed in whole (a parameter's own contents) is taken
  to obey the rule for calls inside itself too.

What it costs in precision:

- a view that came back from a call has lost where its bytes are, so any
  write that might alias them ends it, even past its length;
- `let text = if c { a } else { b };` knows the fact of neither; ask a
  function for the view instead. A loop that reassigns a view states the
  fact before the loop;
- a view of a local array has no fact to prove, because only a run behind
  a pointer has values the solver follows.

A program with no such struct pays nothing: every check above is skipped
when no fact reads through a reference.

## Facts that read through a chain

A struct's fact may name a chain of fields that starts at one of its own
fields and steps through `shared` pointers, as many as the chain states:
`self.a.b.c`, each step a field of the type before it, a `shared` step read
through. The text names the path; nothing searches for one. A fact that
reads a `shared` field of the struct itself is the claim above, and reads
nothing else; a chain starts with a field held by value.

```evg
type Part = struct {
    file: Rc<String>;
    start: usize;
    len: usize;
} where {
    fact inside = self.start + self.len <= self.file.payload.data.bytes.len;
};
```

Other `Part`s, and every other `Rc<String>`, share the file. So the rule is

> the bytes a chain fact reads behind a `shared` pointer are frozen.

For each such fact the compiler records the bytes it reads behind each
`shared` step: the leaf fields it names (here `len` inside the `Vec` inside the
`Counted(String)`), and the pointer fields of the steps between. Then
anywhere in the program:

- a write through a `shared` pointer to the same type (or another instance
  of the same generic struct) that overlaps those bytes is refused where it
  is written:

  ```
  these bytes are read by `Part`'s fact `inside` through a `shared` pointer, so they are frozen: writing them could break that fact for another holder
  ```

- taking a `&volatile` of them is refused the same way, since an atomic
  operation writes through one;
- everything else of the target stays as it was: `count` beside `data` is
  still written by `Rc`, and `cap` beside `len` by nobody here.

A frozen read is checked for a struct the program mentions, even one it
never builds, so the refusal does not wait for the first `Part`.

Why this is sound. Behind a `shared` pointer only a number or a boolean is
written, and only by a store or an atomic operation through a `&volatile`;
both are refused on frozen bytes. A `&mut` is never taken from behind a
`shared`, and what an `owned` behind one holds is read-only there. The only
other way to the bytes is `shared(T) as owned(T)`, whose obligation is
`share_count == 1`: the one who casts holds the last pointer, so no `Part`
elsewhere reads the target. So while any pointer to the target lives, the
frozen bytes keep the value they had when it became shared, and the fact is
an ordinary fact about the struct's own fields: proven when the struct is
built or handed on, assumed where it arrives, and held until one of its
own fields is written, as every struct fact is. The fact held until write
(the views above) and Q60's transitions never meet a write to frozen bytes;
they govern the struct's own fields as before.

The verifier uses the freeze: a frozen read through a pointer `p` is the
same unknown, a function of `p`, wherever it is read, so it survives calls and
writes through other pointers, and two pointers proven equal read equal
bytes (`Rc::clone` ensures `result.payload == self.payload`, which is how
`Part::slice` proves a new `Part` without a check). `shared(T) as owned(T)`
gives the owned pointer a fresh name, so bytes written after that cast, and
shared again, are never confused with what was frozen before it.

## Ideal fields

```evg
type Fixed = struct {
    raw: u64;
    ideal exact: Integer;
    ideal error: Integer;
} where {
    fact close = self.raw * 256 - self.exact <= self.error && self.exact - self.raw * 256 <= self.error;
};

method add(other: Self) -> Self
    ensures result.exact == self.exact + other.exact && result.error == self.error + other.error
```

`ideal name: Integer;` is a field only propositions read. It takes no memory
and makes no code: `size_of(Fixed)` is 8. It is `n: ideal self.len` for a
number no stored field gives (`tests/ideal_fixed.evg`, `tests/ideal_text.evg`,
`tests/ideal_field.evg`).

- A struct literal gives each one a value: `Fixed { raw: n / 256, exact: n,
  error: 255 }`. The initializer is a proposition's expression: exact
  integer math, never run. It may read a value the literal moves.
- `s.exact = s.exact + 1;` writes it and makes no code. It is a write like
  any other: it needs a `&mut`, the struct's facts are proven when the
  statement ends, it goes in an `update` beside the stored write it belongs
  with, a caller forgets the field unless the callee's `ensures` says what it
  became, and a loop that writes it says so in a loop fact.
- Read anywhere else (`if s.exact == 5`, `&s.exact`, an argument) it is
  refused: ``is an `ideal` field, so it is read only in a proposition``.
- The value goes where the struct goes: a copy, a move, an argument, a
  result, into and out of a union, an `Option` or a generic `T`. `a == b` on
  two such structs includes it. `old(s.exact)` and `s.exact@marker` read it
  as it was.
- A write to a stored field keeps it, and so does a write through a narrower
  type (a `&mut u32` to one field, a union field copied from another
  struct): nothing of that type can hold it.
- A struct read from memory nothing is known of (a `Vec` item, a result with
  no `ensures`) has some value there, and its facts are all that is known of
  it.

Why no value is conjured: a struct begins at a literal, which states every
ideal field and proves the facts. After that the value is carried only by
what carries the struct as its own type, or as a union, array or generic
holding it. Every other way to come by a struct was already refused or
claims nothing: no cast makes a struct from a number or another struct; a
wide view needs an any-bytes type, which a struct with an ideal field is
not; an `owned(T | ())` cast leaves `()`; a union read `as T` proves
`typeof`; a `by {trustme}` function vouches for the facts of what it
returns. Such a struct stores something, so two of them are two places
(``has `ideal` fields and nothing stored``), and it is built where the
program runs, not in a `const`.

A field may also hold a type: `ideal T: type;`, or `ideal T: Shape;` for a
type that implements a trait. Its siblings' types may name it, `t: &T;`. A
literal gives it a type, `Boxed { T: Square, t: &square }`, and its other
fields are checked with that type put in; it is the only way to make one.
Read through a value, `T` is a type of that value alone: `b.t` is a `&b.T`,
another value's is a `&c.T`, and the two never meet, as two keys of two
arenas never do. Reading or writing `b.T` itself is refused. To the prover
every `x.T` is one type, as every key over one collection is: erasing them
is sound because `T` is proof-only and every value's fields are laid out and
called the same whatever type it holds, so nothing the program does can
depend on which (`tests/dynamic.evg`).

That last clause is one rule, checked: a field beside an ideal `T` reaches `T`
only through a pointer. It is checked by measuring each such field with `T`
standing for a type that has no size, recursing into whatever the field's
type is made of, a type an ideal fn makes included; the measuring succeeding
is the proof that every path to `T` crosses a pointer. So `&T` and a `fn(..)`
taking `&T` pass, and `t: T`, `Option<T>`, a struct an ideal fn makes holding
`T` and `size_of(T)` are refused, as is a value of `T` in a local (`*d.t`).
Without it two values holding an 8-byte and a 24-byte `T` would share one
layout and read each other's bytes (`tests/reject/ideal_field_*.evg`,
`tests/reject/ideal_type_value.evg`).

Limits: an ideal field that holds a number is an `Integer`. The items of an array of structs
are not followed one by one, as for their stored fields. A call that writes
any part of a struct through a `&mut` to it forgets its ideal fields, and
so does a loop that stores into it through a pointer, until a fact or an
`ensures` says them again.

A program with no ideal field pays nothing.

## Markers

`@name;` is a statement that names the point where it stands. It makes no
code. A proposition after it, in the same block or one inside it, can read
things as they were there:

```evg
@clean;
to[k] = 7;
fact before = at(clean, zeros(to, k));
fact same = forall(i: Integer) where 0 <= i && i < k { to[i] == (to@clean)[i] };
```

- `at(name, proposition)` is the proposition as it stood at the marker.
- `x@name` is the value of `x` at the marker. It binds like a field, so the
  value behind a reference is `(*count)@name`.
- `old(x)` is the same thing for the point where the function starts.

What is read at a marker is a value, so what is known of it never ends,
while a fact about the live bytes still ends at the write: a later write, a
call, a loop and a join all leave it as it was. A `&` to a run read at a
marker (`to@clean`, or a `str` or a view holding one) comes with the run's
values as they were there, and indexing it reads those. It is not the live
pointer, so `to@clean == to` is not known.

Any other pointer would point at what is there now, so a value that may
hold one is refused: a `&`, an `owned` or a `shared`, alone or inside a
struct, a tuple, a closure, an array or a union (so an `Option<&T>` and a
`Vec`), and a generic `T`. Read the part you need instead: `(*count)@name`,
`items.len@name`.

A write inside a range other things are known about is where a marker pays.
Opening a gap moves every element once, and the loop's facts must say where
each one came from (`tests/marker_insert.evg`):

```evg
fn insert(to: &mut array_head(u8, n: ideal room), room: usize, count: usize, gap: usize, value: u8)
    where gap <= count && count < room
    ensures to[gap] == value
    ensures forall(i: Integer) where 0 <= i && i < gap { to[i] == old(to[i]) }
    ensures forall(i: Integer) where gap <= i && i < count { to[i + 1] == old(to[i]) }
{
    @start;
    let at = count;
    fact inside = gap <= at && at <= count;
    fact below = forall(i: Integer) where 0 <= i && i <= at { to[i] == (to@start)[i] };
    fact above = forall(i: Integer) where at <= i && i < count { to[i + 1] == (to@start)[i] };
    while at > gap {
        to[at] = to[at - 1];
        at -= 1;
    }
    to[gap] = value;
}
```

Seventeen lines: four of contract, the marker and three loop facts, no hint
in the loop body and no induction. Without the marker the loop facts have no
name for the values on entry (`old` is an `ensures` word), so the function
would need a second run holding a copy.

How it works: the read is checked as if it were written at the marker, and
its result kept in a ghost local. So it sees only the names in scope at the
marker, and it costs what the same proposition written there would cost. A
marker nothing reads costs nothing.

Scope: a marker is visible like a `let`. One inside an `if` or a loop body
cannot be read after it, where not every path passed it; inside a loop body
it means this pass. A marker before a loop can be read inside the loop and
in its facts. A lambda's body sees only its own markers, and a `where`, an
`ensures`, a struct's fact and a `prop` see none.

## Borrows a fact retypes

A union place proven to hold one member borrows as that member. Where a `&T`
is asked for (a result, a field, an argument, a typed `let`) and the place is
`T | ...`, or a run of such items is asked for as an `array_head(T)`, `&place`
is a `&T`, and the obligation is the one a cast would carry, `typeof(place) ==
T` for each item, proven from flow or from the fact of the struct that holds
it. `Option::get` returns `&self.payload` under `where self is Some`;
`String` hands out `str { data: &self.bytes.data[0..len], len: len }`. No type
changes: the place already is a `T` there, and the borrow says so. It is an
ordinary borrow otherwise. Two references reaching the place passed to one
call, one able to write, are refused whatever types they wear
(`tests/reject/fact_borrow_two_views.evg`). The fact it rests on is about the
bytes and lasts until they are written: any write to the place, through
another reference or by the owner, ends the borrow, and a later use is refused
(`fact_borrow_stale_view`, `fact_borrow_after_emptied`); a write that leaves
the value alone, such as only clearing the flag, leaves the borrow valid
(`tests/fact_borrow.evg`). A reference made from an address is `forge`,
which nothing checks and only `by {trustme}` may call (`fact_borrow_forged`).
With nothing asking for the member, the borrow keeps the union type and
`&place as &T` names it.

## Wide views

Code reads and writes bytes as a wider number with members of the number,
`u64::read_le(&bytes[a..a + 8])` and `word.write_le(&mut bytes[a..a + 8])`
(`read_be`, `write_be`; vectors' `read_lanes(I)` and `write_lanes(I)`). Each is
one wide view, proven and with no `trustme`, written once in `core/byte_order.evg`.
The view itself is written only under `machines/` and `core/`; elsewhere it is
refused with `` `&array_head(u8)` does not become a `&u64`: read the bytes, as
in `u64::read_le(&bytes[a..a + 8])` ``. The rest of this section is the view
those members are made of:

```evg
*(&bytes[0..size_of(T)] as &const T)
*(&mut to[0..size_of(T)] as &mut (T | shape(T))) = self;
```

The cast is written on the borrow of the run, `&run[low..high] as &W`; a
reference that is already held is not cast (`as` changes a value you own:
`doc/BASICS.md`). `&array_head(T) as &W` is checked when `T` and `W` are both any-bytes types:
a machine number or vector (its machine file says `const ANY_BYTES: Boolean =
true;`), an array of them, or a struct of them with no fact and no padding.
`bool`, references, unions and structs with facts are not, so no cast makes a
value its type forbids. The obligation is the length: the run is exactly the
bytes of one `W` (`cannot prove these items are exactly the bytes of the type
they are cast to`), on top of the slice's own bounds. The reference keeps or
lowers its grant, so a `&` or `&const` run is never written. Where `W` is
aligned more strictly than `T` the machine must say `machine::has::UNALIGNED`.

Over items that may be empty, `&mut array_head(T | shape(T)) as &mut (W | shape(W))`: the
view holds a `W` exactly when every item beneath holds a `T`. Reading it
`as W` therefore proves all of them initialised; writing a `W` makes them all
`T`, and writing `shape(W)::uninit()` makes them all `shape(T)` and stores nothing.
`run[low..high] = shape(T)::uninit()` does the same for a run of any
length.

Why it is sound: every bit pattern is a `T` and a `W`, the bytes are inside
one array and all initialised when read, and a wide write is a write to the
items. The solver keeps no value across it: a write through the view forgets
what was known of every item of the array, a write to an item forgets the
view, and nothing is known of a value read through a view except its range,
so no proof depends on byte order. The members name the order they mean:
`read_le` is the view on a little-endian machine and turns the bytes on a
big-endian one, and `read_be` the reverse. Every machine here (x86_64, aarch64,
wasm32) is little-endian.

### Lending items as room

`write_le` takes `&mut array_head(u8 | shape(u8), n: ideal 8)` so that it fills
spare room, yet it is called on plain bytes too. A `&mut array_head(T)` is
lent where a `&mut array_head(T | shape(T))` is asked, and right after the
call the caller proves that every one of the lent items holds a `T` again,
from the callee's `ensures` alone (`cannot prove this call gives back a whole
item in every place it was lent as room`). An `ensures` that gives back only
some of the items does not qualify. Nothing known of the items' values
survives the call; what is known of their types resumes, as before the call,
only once that proof is made.

Why it is sound: during the call the items may be empty, but only the callee
holds them, through a `&mut`. A call that fails does not return: a panic ends
the process and runs no drop, so no caller ever sees an emptied item. When it
returns, every item is a `T` again, which is what the caller's type said.

### Owned memory

Memory that is owned and holds nothing can be owned as something else of
exactly its bytes, which is how an allocator's bytes become a `T` and go
back:

```evg
let memory = (got as Ok).data as owned(T | shape(T));
let items = block.data as owned(array_head(T | shape(T), n: ideal count));
self.alloc.free(block(hole as owned(array_head(u8 | shape(u8))), size_of(T)));
```

`owned(A | shape(A))` and `owned(array_head(A | shape(A)))` cast to `owned(B | shape(B))` and
`owned(array_head(B | shape(B), n: ideal count))` for any `A` and `B`. The
obligation is that the bytes are the same number, `items * size_of(A) ==
count * size_of(B)`, with a count that is not negative (the same `cannot
prove these items are exactly the bytes ...`). A run of `B` says its count
unless `B` is one byte. Everything in the result is `()`: what the memory
held is forgotten, as `std::mem::forget` forgets, and nothing can be read
until it is written. Two smaller casts complete it: `owned(T) as owned(T |
())`, which holds a `T`, and `owned(T | shape(T)) as owned(T)`, which must be proven
to.

Why it is sound: the cast consumes the only pointer to the memory, so nothing
else sees it change type; nothing is read as the new type before a write of
that type, so no bit pattern is trusted and `A` and `B` need not be any-bytes;
and the byte count is exact, so the memory goes back to its allocator with
the size it came with. The cast also tells the solver that the bytes fit in
a `usize`, which is true of every machine's memory. Alignment is not assumed
of the allocator: the cast is refused unless the machine says
`machine::has::UNALIGNED`, as both do. A machine that faults on an unaligned
read would need the allocator's alignment as a fact of `Block`, and the cast
to prove it.

`std::mem::box::Box` and `std::alloc::free` are these casts and nothing else.

## Floats

In a proposition `<`, `<=`, `>`, `>=` between floats are IEEE 754's: false
when either side is NaN, and `-0.0 < 0.0` is false. So `!(a < b)` does not
give `a >= b`, `x <= x` says "`x` is a number", and an `if x <= 1.0` teaches
exactly that. A literal with a fraction may stand on one side.

`==` in a proposition stays "the same value" (the same bits: a NaN is `==`
itself, `0.0` is not `-0.0`), as for every other type, because that is what a
move, a copy and a generic `ensures result == value` promise. IEEE equality is
written `a <= b && b <= a`, and that is what the `==` of code that runs is
known to compute; so `x == x` in code is not known true, and `a == b` in a
proposition gives no order (both may be NaN).

`x as Rational` is the exact number a float stands for: every finite float is
a fraction, `0.1` is `3602879701896397 / 2^55`. In a proposition a `Rational`
takes `+`, `-`, `*`, a unary `-`, and comparisons, with an `Integer` (a
literal) or a literal with a fraction (`0.1` there is exactly one tenth);
a machine number joins it as `n as Rational`. The solver orders floats by
that value: `a < b` is `a as Rational < b as Rational && b as Rational <=
inf`, where an infinity counts as `±2^1024` (`±2^128` for `f32`) and every NaN
as `2^1025` (`2^129`), so `x as Rational` held between two finite numbers
says `x` is a finite number. Two literals compare exactly. Between unknown
rationals `<` is strict: `x < 1` does not give `x <= 0.5`.
`tests/rational_values.evg`, `tests/sphere_lemmas.evg`.

An op that says `corners:` in the machine file carries bounds. Where each
operand is known between two finite literals (or, for an integer, inside its
type or literal bounds), the result is known between the least and the greatest
of the op's `fold:` at the corners of that box. IEEE rounding is monotone, so
this holds for `+ - *`, `min`, `max`, `neg`, `sqrt` on a box that is not
negative (`NOT_NEGATIVE`), `/` on a divisor box without zero (`NOT_ZERO`), and
the conversions to a float. So `x` in `[0, 1]` gives `x * 255.0 + 0.5` in
`[0.5, 255.5]`. The bounds are read as the solver holds them, an `if` or a
`where` right on the operand; a relation between two unknowns is not used, so
`x / (x + 1.0)` is only known in `[0, 1]` when written as `1.0 - 1.0 / (x + 1.0)`.

## Ideal code is checked by running it

`ideal fn`s run inside the compiler, so their contracts are checked by
execution: the `where` before the body and the `ensures` after it, on every
application. A broken one is a compile error at the application, and so is a
`fail(...)` the body reaches.

### What a call expands to

A call of an `ideal fn` that gives a `codeblock` stands for the code it gives.
Nothing about that code is trusted, and no rule is special to it: ideal code
makes the same tree a parser makes, a `let`, a call, a `match`, with the blocks
the call was given in their places, and that tree is lowered in the function
around the call. So the prover and the borrow checker see one function, the
one that would be there had the code been written out. In a `select` that is a
statement, the arms are the arms of a `match` on what the wait gave: the futures
were lent to the wait, which is over, and `self` is whole again. In one that is
a value they are anonymous functions, `x.map(fn(x) { .. }).first(..)` written
out, and are checked as closures are: what one holds of the function around it
is held until the future is gone.

- A block's own names mean what they mean where it is written, since it is
  lowered there. A name a former binds holds a `~`, which no source can spell:
  a block that says `won` is refused though the expansion of `select` binds one
  (`tests/reject/select_arm_internal.evg`), and a caller's own `won` is never
  hidden (`tests/select_sites.evg`).
- A block written once and spliced twice is code twice, checked twice.
- An error in a block is told where the block is written; one in what ideal
  code made is told at the call.
- What ideal code asks of the place (`stands_alone`, `locals_of`) only chooses
  which code to give; whatever it gives is checked the same.
- Such a call is not a proposition, and the same block in a built function
  (`FnBuilder::build`) is in another function, where the locals of this one
  are not: it is refused by name (`tests/reject/codeblock_outer_local.evg`).

## A proof is remembered

The compiler keeps a file of the routines it has proven
([architecture](ARCHITECTURE.md#a-proof-is-done-once)) and does not prove
one again. A hit means: this same compiler binary once proved a routine with
the same instructions, the same types down to their facts, the same callee
contracts and write summaries, the same operations and the same borrow ties.
The verifier reads nothing else, so it would prove this one too.

What that rests on beyond the verifier itself is one hash: 128 bits, not
cryptographic. Among n routines ever proven by one compiler binary a false
hit has odds near n^2 / 2^129, under 10^-26 for a million, and a damaged
file adds nothing to them. A compiler stamped when it was built trusts the
stamp to be the hash of its own bytes.

## What is trusted

A proven program is correct if these are:

- every `trustme`,
- the machine and platform directories: the contracts on their ops and the
  bytes they emit. A contract has to say what the machine really does; the
  compiler also uses it to work out `op(known, known)` ahead of time,
- the compiler and its solver.

Nothing else. No test is needed for a property that has a fact.

An op's contract is its `where` and the lengths its parameters name: `to:
&mut array_head(u8 | shape(u8), n: ideal count)` is an obligation at every call, as
it is for a function. An op that states an `ensures` must say `by {trustme}`,
since nothing proves it; the verifier assumes it at each use. It may relate
only the operands, `result` and literals. A clause `p => q` at the top is
decided where the op stands: `q` is learned if `p` is known there, and nothing
otherwise (an `if` on `p` before the op is how to get it). `result == v`
makes the result that value. What `+` or `<` means is these lines in
`machines/*/`, not the compiler: `grep -rn "ensures" machines` lists them (51
on each machine: integer `add sub mul div rem and`, comparisons, conversions,
`bool`'s ops, and for floats the comparisons, `min max abs neg sqrt`, sign
facts of `add` and `mul`, and the conversions); an op that says `corners:`
is `by {trustme}` too, and `grep -rn "corners:" machines` lists the float ops
whose bounds pass through. A platform op that any code may
call says `by {trustme}`; one that takes a number for an address, or whose
safety no `where` can state, is raw, and a `by {trustme}` function beside it
states the contract. So `grep -rn trustme platforms core` is what Evergreen
assumes about the outside world:

- A trusted op: the system does what the op's types say and nothing else. It
  reads or writes only through the references given, within the lengths
  named, and a number it takes is one it checks itself (a descriptor, a
  flag, a GL name, an EGL handle). These are the system calls of
  `x86_64-linux` and `android/aarch64` (`write`, `close`, `mmap` at no
  chosen address, `pipe`, `dup2`, `fork`, `wait4`, `getrandom`,
  `clock_gettime`, `exit`, the ten of `sockets`, the five of `epoll` with
  `fcntl` only setting status flags), wasm32-wasi's imports but `args_get` and `fd_read`,
  all of wasm32-web's (`system`, `dom`, `fetch`), libc's `abs` and `ldexp`,
  and in `activity/` `choreographer::instance`, `input::thread_looper`,
  `egl::error` and the twelve GL calls that take only numbers.
- `arguments` (x86_64-linux, aarch64-android): the stack the program
  started on holds a count and then that many pointers, each an
  `std::str::ended::Ended`: the first byte of a run that ends in a zero byte,
  is shorter than `usize::MAX` and lives as long as the program.
- `arguments` (wasm32-wasi): its two cache words are zero or what `gather`
  put there, the address `reserve` gave and the count `args_sizes_get`
  gave, and `args_get` wrote that many pointers at that address, each an
  `Ended` as above.
- `compare_and_swap`, `atomic_store`, `atomic_load`, `fetch_add`, `fetch_sub`
  (x86_64-linux, `platform::atomic`): `lock cmpxchg`, `xchg`, an aligned
  `mov` and `lock xadd` do what their `atomic(...)` says, at one instant, and
  are sequentially consistent: writes made before one are readable by a
  thread whose later operation on the same word sees its effect, and all of
  them, on every word, fall in one order threads agree on. x86's total
  store order gives that with no fence. aarch64 has no `platform::atomic`
  yet, so `use platform::atomic` is refused there; its port owes the same
  promise from `ldaxr`/`stlxr` (or `ldar`/`stlr`), and plain `ldxr`/`stxr`
  would keep the `atomic(...)` but break it.
- `futex_sleep`, `futex_wake`, `eventfd2` (x86_64-linux): the kernel only reads
  the word, and the call writes no memory. Neither promises anything: a caller
  asks again after either.
- A target has at most `usize::MAX / size_of(usize)` `shared` pointers: each
  is a word of memory. So a count that equals `share_count` never wraps when
  one more is made.
- `platform::thread::both` (x86_64-linux): `clone` with a copy of the
  caller's frame starts a thread on a fresh stack with its own allocator words
  behind `FS`; it runs only `task` through a pointer to the parent's record,
  and leaves; the parent waits on the cleared thread id before it reads the
  result, moves the thread's free lists into its own and unmaps the stack.
  The thread reads every write the parent made before `clone`, and the parent
  reads every write the thread made once it sees the id cleared: the kernel
  orders `clone`, the clearing store and the futex wake.
  `futex_wait`: the kernel only reads the word.
- `read` (both): the first `result` bytes of the buffer are bytes, and the
  rest are as they were. That `result` is no more than the room is not
  assumed: `std::fs::receive` checks it and aborts.
- `open` (x86_64-linux): the system reads the path up to its first zero
  byte, which the `where` puts inside the slice.
- `gather` (wasm32-wasi): `reserve` gave the bytes it asked for and
  `args_get` writes the pointers and the text inside them.
- `serve` (android, `platforms/android/serve.evg`): what Android passes
  each typed entry `serve` installs is what that callback takes (an
  `ANativeActivity`, its window, queue or content rectangle, or the data
  `serve` asked to be given back), the `start` it makes again with
  `std::mem::stateless` has no bytes (`where size_of(F) == 0`), every callback `serve` or a `Head` asks
  for is given the address of a record `serve` made, a record whose first
  word is `type_id(T)` holds a `T`, and a record is freed only when no
  descriptor, queue or frame still names it. `Head::frame`, `work`, `listen`
  and the `Host` members ask for those callbacks; a `Head` cannot be made
  outside `serve`, since its `Key` cannot be written.
- `Activity::record`, `Window::width`, `input::next` and the other members
  of a handle: the reference came from `serve`, which lends it only while
  its slot holds it.
- `egl::choose_config`, `egl::create_context`: EGL reads the attributes up
  to the first `NONE`, which the `where` puts inside the slice, and writes
  one config and one count.
- `egl::query_surface`, `gles::shader_status`, `gles::program_status`,
  `gles::generate_buffer`, `gles::generate_texture`, `input::next`: the call
  writes one value of the type behind the reference and nothing else.
- `gles::shader_source`: GL reads one pointer and one length, the `str`'s.
- `gles::bind_attribute`, `gles::uniform_location`: GL reads the name up to
  its first zero byte, which the `where` puts inside the slice.
- `gles::buffer_data<T>`: GL copies `count * size_of(T)` bytes, the slice.
- `gles::alpha_image`, `gles::alpha_rows`: with an unpack alignment of 1,
  which each sets first, GL reads `width * (count / width)` bytes, no more
  than the slice.
- `std::jni` (48, the only ones in `std` that speak for a system): Java's
  JNI does what its specification says when given a live reference, a
  method or field id of that class and arguments of the signature's kinds.
  The types give the first (a reference is made only there, is not `Copy`
  and cannot leave its `Local` or `Global`); each function checks the rest
  at run time and clears or returns any exception before it returns. Not
  checked: the class of an object argument, that a function `register` or
  `Callbacks::load` makes a native method takes what its signature says Java
  passes, and that an `Attachment` or `Frame` made by hand
  (`Vm::attach`, `Env::push`) stays on its thread and is dropped in order;
  `Vm::with` and `Env::frame` do both.
- `log::write_log`: the system reads the tag and the text up to their first
  zero bytes, which the `where` puts inside the slices.

- In `activity/`, each function that hands a handle to Android
  (`Window::width`, `egl::swap_buffers`, `input::finish`,
  `gles::compile_shader`, ... 30 of them): Android still honours it. For the
  `&const Native<K>` handles `serve` sees to that within an event; for the
  EGL and GL numbers nothing does: see below.

`argument` and `Ended::text`, and wasm32-wasi's `write` and `open`, are proven.
`std::fs` tests that a path ends in a zero byte before `open`.

Believed and not checked by anything:

- An Android handle (`Window`, `InputQueue`, `InputEvent`, `Activity`) is
  lent as a borrow for one event, but a borrow may still be stored in the
  app's own state and read at a later event, after its native object is
  gone: a plane that dies at another callback's event is not expressible. The
  EGL handles are still structs with an open number (Android's EGL checks
  them). `gles::attribute` and `draw_elements` are sound only with buffers
  bound that hold what the indices reach.
- `std::alloc` takes the number `reserve` returns for the address of that
  many fresh bytes, in `std::heap::storage::carved`; its other claims are listed
  in `doc/ALLOCATORS.md`.
- `Global::keep` (`std/alloc/alloc.evg`): the global allocator never frees what
  a `Leaked<u8>` owns, so the `StaticStr` it returns borrows nothing. That
  the owner came from `Global` is not checked (`doc/ALLOCATORS.md`).
- A C entry (`c_pointer`, `export`) is called by C with the arguments of its
  function's signature: nothing checks what C believes the function takes.
  Only numbers C may choose freely reach one outside a `by {trustme}`
  function.
- `platform::context` (shared objects, iOS): `pthread_once`,
  `pthread_key_create`, `pthread_getspecific`, `pthread_setspecific`,
  `calloc`, `mmap` and `mprotect` do what POSIX says; the block a key holds
  is the thread's own, and the stack `thread_stack` maps is used by one
  entry of that thread at a time, kept by the word beside its top.

`Ended` is a pointer and an `ideal len`, with the fact `data[len] == 0`. So
`arguments` is the one trusted function there, and `Ended::text`, the scan
for the zero, is proven: nobody can make an `Ended` of bytes with no zero.

# Proofs and Facts

Evergreen lets you, the programmer, prove facts about your code. This is a 
powerful and dangerous weapon. Let's see some examples.

```evg
fn foo(cond: bool) -> usize 
    ensures cond => result == 3
{
    if cond { 3 } else { rand::random() }
}
```

The most common way you'll interact with proofs and facts in Evergreen is with
`where` and `ensures` clauses. These clauses impose facts which the compiler
must be able to prove before (`where` clause) or after (`ensures` clause)
a function is called.

In the above example we see an `ensures` clause which says that if the `cond`
passed into `foo` is `true` then the result must be 3. Evergreen won't compile
if it couldn't prove that `ensures` clause.

The `ensures` clause also gives us a fact we can use after the function has
returned. Consider this:

```evg
fn baz(x: usize) where x == 3 {}

fn bar(b: bool) {
    let y = foo(b);
    if b {
        baz(y);
    }
}
```

`baz` needs `y == 3`, and nothing is written to prove it. Nothing has to be.

> **Status.** Everything from here down is a proposal for review. What exists
> today: `where`, `ensures`, `fact`, `by` steps, `update`, lemmas and
> `trustme`. What does not: the limit of 8, the `cases` step and markers.
> The complete examples below that use neither a marker nor `cases` were
> run through today's compiler and behave as described.

## What the compiler does on its own

The first draft of this page proved `y == 3` by hand in nine lines. Each of
those lines is something the compiler can look up:

| The draft's step | Why it is free |
|---|---|
| `foo::ensures` | the `ensures` of a call you made is known from that line on |
| `nomut(@1, y, b)` | the compiler knows every place each statement writes, so a fact about `y` lasts until something writes `y` |
| `@2 => b` | inside `if b`, `b` is known |
| `unconditional(b, ...)` | `b` and `b => y == 3` give `y == 3` |

None of these is a guess, so none of them can blow up. The full list of what
is automatic:

- **What is known here.** The `where` of the function you are in, the
  `ensures` of every call made so far, the `where` of every type you hold,
  the condition of every `if` you are inside, and every earlier `fact`.
- **Equality.** If `a == b`, anything said about `a` is said about `b`.
- **Whole-number arithmetic** with `+`, `-`, comparisons and multiplying by
  a constant.
- **One-way use of an either/or.** From `a => b` and `a` you get `b`. From
  `a || b` and `!a` you get `b`. The compiler follows these as far as they
  go. It does not guess which side is true.
- **`forall` at the places you mention.** A `forall` over `i` is used at
  every index that appears in the goal or in a known fact, and at the new
  indices that turns up, for a few rounds.

Today 90% of obligations are settled by these alone (4,134 of the 4,599 in
one check of `std` and `selfhost`).

## The limit

A proof gets slow for one reason: a known fact that says either/or. `a || b`
is two possible worlds, and the goal has to hold in both. If neither side
can be ruled out the compiler has to try each, and inside each world the
next either/or doubles it again. Ten of them stacked is a thousand worlds.

You rarely write those either/ors yourself. They arrive on their own:

- After an `if`, everything learned inside the branch becomes "if the
  condition held, then ...".
- A type's `where` can hold one. Every `Vec` carries "`data` is `Null`, or
  `data` is a pointer".
- A call that writes a place only under a condition leaves "if the
  condition held, the place is new, otherwise it is unchanged".

Today the compiler will try up to 20,000 worlds for one obligation, twice.
That is the stall we hit in `collect_item`: 27 either/ors in scope, one of
them relevant, the other 13 it tried first each doubling the work, and about
20 ms per world.

**Proposal: one obligation may look at 8 worlds, and no more.**

- The number is part of the language. It is not a setting and it never
  grows.
- It counts worlds, not seconds, so a proof that passes on your machine
  passes on every machine, every time.
- Past 8 the compiler stops at once and names the either/ors it was
  choosing between. The `collect_item` proof would have failed in well
  under a second instead of running for minutes.

What that costs, measured on the same 4,599 obligations:

| Limit | Obligations that would stop passing |
|---|---|
| 1 world | 465 |
| 4 | 273 |
| 8 | 89 |
| 16 | 61 |
| 64 | 35 |

The 89 over a limit of 8 take 64% of all proving time today. They are 35
call preconditions, 25 invariant checks after a write, 13 postconditions, 6
loop facts, 5 `update` re-proofs and 5 others. I have not yet looked at how
many of them share a cause or how hard each is to fix.

The limit bounds how many worlds, not how long one takes. One world costs
about as much as reading every fact in scope once. Half of all obligations
have under 100 facts in scope; the largest today has 3,884 and takes 70 ms
per world. Small functions keep that number small, and it is the second
thing worth a limit if the first is not enough.

## When you have to prove something

### 1. The compiler cannot tell which either/or matters

Say which one. A case is written as two stepping stones:

```evg
fn pick(c: bool) -> usize
    ensures result < 3
{
    let y = if c { 1 } else { 2 };
    fact small = y < 3 by {
        c => y < 3;
        !c => y < 3;
    };
    y
}
```

Each step is proven from what is known plus the steps above it. `c => y < 3`
is one world, because `c` is given. So is `!c => y < 3`. The fact then
follows from the two steps without trying anything.

With only one either/or in scope the compiler would have found this alone.
You need it when there are many and the one that matters is yours to know.

Proposed shorthand, so the goal is not repeated:

```evg
fact small = y < 3 by {
    cases c;
};
```

`cases c;` proves the rest of the block once with `c` known and once with
`!c` known. Each of those gets its own 8 worlds. Three nested `cases` are
eight proofs, and you can see that in the source.

### 2. The fact is true at every step, and the steps are many

A `forall` is followed for a few links and no further:

```evg
lemma near(n: Integer, a: &array_head(type: u8, n: ideal n))
    where 7 <= n
    where forall(i: Integer) where 0 <= i && i + 1 < n { a[i] <= a[i + 1] }
    ensures a[0] <= a[6]
{
}
```

That passes. Ask for `a[0] <= a[20]` and it fails: nobody walks twenty
links for you. "True at the start and every step keeps it true" is
induction, and induction is always yours to write, as a lemma:

```evg
lemma climbs(j: Integer, n: Integer, a: &array_head(type: u8, n: ideal n))
    where 0 <= j && j < n
    where forall(i: Integer) where 0 <= i && i + 1 < n { a[i] <= a[i + 1] }
    ensures a[0] <= a[j]
{
    if j == 0 {
        return;
    }
    climbs(j - 1, n, a);
}
```

After `climbs(20, n, a);` the fact `a[0] <= a[20]` is known. The lemma was
proven once, for every `j`, and using it costs one lookup. See LOGIC.md for
how lemmas work.

### 3. The gap is too wide

The goal is true, but several facts have to be combined to see it. Give
stepping stones. A step is a smaller fact, never an instruction:

```evg
fact fits = i + 1 <= self.cap by {
    i < self.len;
    self.len <= self.cap;
};
```

### 4. The compiler does not know the operation

`x * y` with two unknowns, `&`, `|`, `^`, and a recursive `prop` more than
one step deep are opaque. State what you need about them as a lemma.

### What you never write

Which call's `ensures` you are using, that a variable has not changed, that
you are inside a branch, or that `a` and `a => b` give `b`.

## Markers

In order to prove things we sometimes need to name a moment in the code.
Markers start with an `@` symbol and may contain numbers, letters, and
underscores. Markers are scoped and refer to events in the code.

```evg
let y = foo(b); @first
```

Proposal: a marker's job is to name values, since the steps that needed it
to name events are now automatic. `x@first` is the value `x` had at
`@first`:

```evg
self.len = self.len + 1; @grown
self.push(t);
fact two = self.len == self.len@grown + 1;
```

This would replace `old(...)`, which can only name the start of the
function or of an `update`, and the `ideal let before = ...` snapshots that
`std/string` takes by hand.

## `update`

A `fact` on a type must hold after every single write. Sometimes two writes
only make sense together:

```evg
type Window = struct {
    low: usize;
    high: usize;
} where {
    fact ordered = self.low <= self.high;
};

impl Window {
    mut method& slide(amount: usize)
        where self.high < 1000 && amount < 1000
    {
        self.low = self.low + amount;
        self.high = self.high + amount;
    }
}
```

```
error: cannot prove writing `self.low` keeps invariant `ordered`
```

Between the two lines `low` may be above `high`. `update` marks that window:

```evg
update self.ordered with {
    self.low == old(self.low) + amount;
    self.high == old(self.high) + amount;
} by {
    self.low = self.low + amount;
    self.high = self.high + amount;
}
```

Read it as: "`ordered` held before. Inside `by` it is switched off. When
`by` ends, the `with` lines are true, and with them `ordered` holds again."

What the compiler does, in order:

1. Runs the `by` block without checking `ordered` after each write.
2. Proves each `with` line from the code. `old(x)` is `x` as it was when
   the `update` began.
3. Proves `ordered` once, with the `with` lines known.

The `with` lines are stepping stones, the same as the steps of a `fact`.
They say what the block did in the terms the fact cares about, so step 3 is
a small proof.

When to reach for it:

- **The fact has to break for a moment.** `Vec::push` writes the new
  element and then bumps `len`; "every slot below `len` holds a `T`" is
  false in between.
- **One fact, many writes.** Outside an `update` every write re-proves each
  fact that reads what was written: 493 of the 4,599 obligations are of
  that kind, and 26 of the 89 over the limit. Inside an `update` the named
  fact is proven once at the end.

Under the limit of 8:

- Re-proving a `forall` fact after one element was written needs two
  worlds in principle: the index is the one just written, or it is not.
  Today's compiler takes 18 to 20 for `Vec`'s `initialized_up_to_length`
  and 9 for `filled` and `dropped` in `DefaultVec`, because it tries other
  either/ors first. Those are 5 of the 89. Either the compiler learns to
  try the written index first, or the `update` names it with `cases`.
- When step 3 fails, the fix is another `with` line or a named case, never
  a bigger limit.

Two things I would change, for you to accept or reject:

- `old(...)` becomes a marker: `update self.ordered @before with { self.low
  == self.low@before + amount; ... }`. One way to name an earlier value
  instead of two.
- `by` means "here is the proof" after a `fact` and "here is the code"
  after an `update`. I would rename one of them. I have no strong
  preference which.

## What this changes in the compiler

1. The search limit goes from 20,000 to 8, counted in worlds, and the error
   names the either/ors it was choosing between.
2. The 89 obligations over the limit get a `with` line, two stepping
   stones, or a smaller function. This is the real work and I have not
   sized it.
3. `cases` as a step. Optional: two stepping stones already do it.
4. Markers. Independent of the rest.

## Questions

1. Is 8 the number? The table above is the cost of each choice.
2. Do you want `cases`, or only the two-step form?
3. Should markers replace `old(...)`?
4. The draft had `prop name: p;` followed by `prove(name) by {...}`. Today
   `fact name = p by {...};` states and proves in one line. I would keep
   `fact` and not add `prove`.

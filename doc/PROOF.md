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
if the `ensures` clause isn't proven. In the above example the `ensures` clause
is automatically proven by evergreen. This is not always the case, as you can
see here:

```evg
fn bar<T>(
    usize n,
    array_head(T, ideal n)& head
) 
```

The `ensures` clause also gives us a fact we can use after the function has
returned. Consider this:

```evg
fn baz(x: usize) where x == 3 {}

fn bar() {
    let b = rand::bool();
    let y = foo(b);
    if b {
        baz(y);
    }
}
```

`baz` needs `y == 3`, and nothing is written to prove it. Nothing has to be:
the compiler supplies the proof. Here is the same function with that proof
written out in full, so that nothing is left for the compiler to supply:

```evg
fn bar() {
    let b = rand::bool();
    let y = foo(b); @1

    prop y_is_3_if_b: b => y == 3;
    prove(y_is_3_if_b) by {
        @1
        foo::ensures;
        nomut(@1, y, b);
    };

    if b { @2
        prove(y == 3) by {
            y_is_3_if_b;
            nomut(@1, y, b);
            @2 => b;
            unconditional(b, y_is_3_if_b);
        };
        baz(y);
    }
}
```

The two functions mean the same thing. You may write the second one. The
compiler checks every line of it and then tells you that you did not have
to:

```
note: `b => y == 3` is proven without this proof
note: `y == 3` is proven without this proof
```

> **Status.** Everything from here down is a proposal for review. What exists
> today: `where`, `ensures`, `fact`, `update`, `prop`, `lemma` and `trustme`
> (LOGIC.md describes them). What does not: `by { steps }` on a `fact` (the
> only `by` is `by {trustme}`), the written-out proof above (`prove`,
> markers and its four cited steps), the note about a proof that was not
> needed, the ladder below, the `cases` step, and `Integer` parameters on a
> `lemma`. Where an example below gives a `fact` steps in a `by`, today
> each step is its own `fact` on the line above the goal. The two lemmas
> below were run through today's compiler as written.

## Start with nothing automatic

The written-out `bar` is the language. A proof is a list of steps, each
step cites a rule, and the compiler checks each one by looking it up. It
never searches, so it cannot blow up.

| The written step | The fact it gives | How it is checked |
|---|---|---|
| `foo::ensures` | `b => y == 3`, as of `@1` | read the `ensures` of the call at `@1` |
| `nomut(@1, y, b)` | `y` and `b` are what they were at `@1` | no statement since `@1` writes `y` or `b` |
| `@2 => b` | `b`, as of `@2` | `@2` is the start of `if b` |
| `unconditional(b, y_is_3_if_b)` | `y == 3` | `b` is known and `b => y == 3` is known |

`@2 => b` says `b` held on entering the branch and nothing more. It is
`nomut` that carries it down to `baz(y)`. Had the branch written `b` first,
the proof would stop there.

The short `bar` is the same proof with every step left out. A step may be
left out only when the compiler can find it by a rule that has a cost
bound holding for every program. That is the whole test. Rules get added
one at a time, and one that cannot pass the test stays yours to write.

## The ladder

Each row is one rule the compiler may apply for you. "Facts" means the
facts in scope at the obligation.

| | Rule | The step it saves | Worst cost | Verdict |
|---|---|---|---|---|
| 1 | The goal is a known fact | `foo::ensures`, a named `prop` | one pass over the facts | safe |
| 2 | Nothing wrote it | `nomut` | per write, one look at each fact reading that place | safe |
| 3 | `a` and `a => b` give `b`; `a \|\| b` and `!a` give `b` | `unconditional` | each either/or is revisited once per new fact | safe |
| 4 | `a == b`, so what holds of `a` holds of `b` | substitution | near-linear in the terms | safe |
| 5 | Whole-number comparisons | arithmetic steps | bounded for `x <= y + 3`; not for the general form | safe in a restricted form |
| 6 | `forall` at an index you mention | instantiation | one round is bounded; each further round can multiply the last | one round |
| 7 | Guess a side of an either/or | `cases` | doubles per guess | not automatic |
| 8 | True at every step | a lemma | no bound | never |

Rules 1 to 4 are bookkeeping. Rule 2 is the list of writes the compiler
already keeps for every statement and every call. Rules 1 to 4 are what the
short `bar` uses, and all it uses.

Rule 5's restricted form compares two unknowns and a constant, as in
`x <= y + 3`. Those chain: `i < len` and `len <= cap` give `i + 1 <= cap`.

Rule 7 is where proofs blow up. A known `a || b` is two possible worlds,
and the goal has to hold in both. When neither side can be ruled out the
compiler has to try each, and inside each world the next either/or doubles
the work again. Ten of them stacked is a thousand worlds.

What today's compiler does for the rules that are not plainly safe:

- **5.** The general form: any sum of unknowns with constant multipliers,
  solved exactly, splitting up to six deep when a whole-number answer is
  needed. Six deep is 64 sub-problems in the worst case.
- **6.** Five rounds.
- **7.** Up to 20,000 worlds, twice. This is the stall we hit in
  `collect_item`: 27 either/ors in scope, one of them relevant, the 13 it
  tried first each doubling the work, at about 20 ms per world.

### What each rule costs to give up

Measured on the 4,599 obligations in one check of `std` and `selfhost`.

Rule 7, by how many worlds one obligation may look at:

| Worlds | Obligations that stop passing |
|---|---|
| 1 (no guessing) | 465 |
| 4 | 273 |
| 8 | 89 |
| 16 | 61 |
| 64 | 35 |

4,134 obligations, 90%, pass with no guess at all. The 465 that need one
would each need a named case (see below). The 89 that need more than 8
take 64% of all proving time today.

Rules 5 and 6 I have not measured. Almost every obligation is arithmetic
(an index in bounds, a sum that does not overflow), so rule 5 cannot go.
What I do not know is how many need more than the restricted form, or more
than one round of rule 6. That count comes before anything is switched
off.

### Where to start

Rules 1 to 4, rule 5 restricted, rule 6 at one round, no guessing. Then
each step up is a decision with a number next to it.

My first proposal was a fixed limit of 8 worlds. It is still a hard bound,
8 times the cost of one world, and it leaves 89 obligations to fix where
no guessing leaves 465. Against it: a proof that passes on its third guess
can fail when the order of guesses changes, and nothing in the source
shows that it depended on one. Starting at none and adding is the safer
order.

### Why not start at literally nothing

With no rule on, every `a + 1` needs a written proof that it does not
overflow, every `v[i]` one that `i` is in bounds, and every call one for
each `where`. That is 4,599 written proofs where `std` and `selfhost` have
69 today, and none of that code compiles until rules 1 to 5 are back.

So I would keep rule-by-rule as the definition and arrive from the other
side: measure which rules each obligation uses, then switch off the
unbounded part of one rule at a time and fix what stops passing. The
language ends up in the same place, and `std` compiles the whole way
there.

### The size of the scope

Every bound above is in terms of the facts in scope, so that number is the
other thing to keep small. Half of all obligations have under 100 facts in
scope. The largest today has 3,884 and takes 70 ms for one pass. Small
functions keep it small. It may want its own limit.

### Where either/ors come from

You rarely write them yourself. They arrive on their own:

- After an `if`, everything learned inside the branch becomes "if the
  condition held, then ...".
- A type's `where` can hold one. Every `Vec` carries "`data` is `Null`, or
  `data` is a pointer".
- A call that writes a place only under a condition leaves "if the
  condition held, the place is new, otherwise it is unchanged".

With no guessing, rule 3 still uses every one of these whose condition is
known. You write a case only when the goal holds on both sides and for a
different reason on each.

### A proof you did not need

Before the compiler checks a proof you wrote, it tries the goal with the
automatic rules alone. If that is enough, you get the note above and the
program still compiles.

- **It cannot slow a build.** The try uses only rules that have a bound.
- **The proof is still checked.** A wrong step is an error whether or not
  the proof was needed.
- **The note is stable.** It depends only on which rules are automatic,
  never on the order the compiler tried things in.
- **It is per proof, not per step.** Finding the one spare step among five
  means proving the goal five more times. That belongs in a separate
  command, not in every build.

## When you have to prove something

### 1. The compiler cannot tell which either/or matters

Say which one. A case is written as two stepping stones (proposed form;
today they are two `fact`s above the goal):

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
needs no guess, because `c` is given. Neither does `!c => y < 3`. The fact
then follows from the two steps by rule 3.

Today's compiler finds this one alone, by guessing `c`. With no guessing
it is yours to write. This is the shape most of the 465 should have: the
goal holds on both sides of an `if`, for a different reason on each.

Proposed shorthand, so the goal is not repeated:

```evg
fact small = y < 3 by {
    cases c;
};
```

`cases c;` proves the rest of the block once with `c` known and once with
`!c` known. Neither half is a guess, because you chose the split. Three
nested `cases` are eight proofs, and you can see that in the source.

### 2. The fact is true at every step, and the steps are many

A `forall` is followed for a few links and no further:

```evg
lemma near(n: usize, a: &array_head(u8, n: ideal n))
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
lemma climbs(j: usize, n: usize, a: &array_head(u8, n: ideal n))
    where j < n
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
stepping stones. A step is a smaller fact, never an instruction (proposed
form; today each is a `fact` of its own):

```evg
fact fits = i + 1 <= self.cap by {
    i < self.len;
    self.len <= self.cap;
};
```

### 4. The compiler does not know the operation

`x * y` with two unknowns, `&`, `|`, `^`, and a recursive `prop` more than
one step deep are opaque. State what you need about them as a lemma.

### What you never have to write

Which call's `ensures` you are using, that a variable has not changed, that
you are inside a branch, or that `a` and `a => b` give `b`. Those are the
four cited steps of the written-out `bar`, and writing them earns the note.

## Markers

In order to prove things we sometimes need to name a moment in the code.
Markers start with an `@` symbol and may contain numbers, letters, and
underscores. Markers are scoped and refer to events in the code. In the
written-out `bar`, `@1` is the event when `y` is assigned `foo(b)` and `@2`
is entering the `if`.

Proposal: a marker also names values. `x@first` is the value `x` had at
`@first`, so `nomut(@1, y, b)` is the plain fact `y == y@1 && b == b@1`.
Outside a written-out proof that is the use a marker gets most:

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
  that kind, and 26 of the 89 that need more than 8 worlds. Inside an
  `update` the named fact is proven once at the end.

With no guessing:

- Re-proving a `forall` fact after one element was written is two cases:
  the index is the one just written, or it is not. Today's compiler gets
  there by guessing and takes 18 to 20 worlds for `Vec`'s
  `initialized_up_to_length` and 9 for `filled` and `dropped` in
  `DefaultVec`, because it tries other either/ors first.
- That split is a candidate for a rule of its own. The compiler knows
  which index was written, so it is one split on a term it can name, at a
  fixed cost of two proofs. Without that rule every `update` of an array
  fact names the case with `cases`.
- When step 3 fails, the fix is another `with` line or a named case, never
  more searching.

Two things I would change, for you to accept or reject:

- `old(...)` becomes a marker: `update self.ordered @before with { self.low
  == self.low@before + amount; ... }`. One way to name an earlier value
  instead of two.
- `by` means "here is the proof" after a `fact` and "here is the code"
  after an `update`. I would rename one of them. I have no strong
  preference which.

## What this changes in the compiler

1. Measure. For each of the 4,599 obligations, record which rules it used:
   guesses, arithmetic outside the restricted form, `forall` rounds past
   the first. Nothing about checking changes.
2. Guessing goes. The error names the either/ors the goal depends on. The
   465 obligations that guessed get `cases`, stepping stones, a `with`
   line or a smaller function. This is the real work and I have not sized
   it beyond that count.
3. Rules 5 and 6 are cut to their bounded forms, by the numbers from
   step 1.
4. `cases` as a step.
5. The note for a proof that was not needed.
6. Markers, the four cited steps and `prop`/`prove`, so that the
   written-out `bar` compiles as spelled.

## Questions

1. No guessing to start, or the fixed limit of 8? The table under the
   ladder is the price of each: 465 obligations to fix, or 89.
2. Is arriving from the other side acceptable: keep `std` compiling and
   switch off one unbounded thing at a time, with the written-out form as
   the definition? Or do you want a compiler with every rule off first?
3. Should the split on a written index be a rule of its own?
4. Should markers replace `old(...)`?
5. The written-out `bar` states with `prop name: p;` and proves with
   `prove(name) by {...}`. Today `fact name = p by {...};` does both in
   one line. I would keep `fact` and not add a second spelling.
6. The written-out `bar` cites rules where today a step is a plain fact.
   The four cited steps are rules 1 to 4, so nobody ever has to type
   them. I would still add them: they are the definition, and they let
   the compiler print the proof it found in a form you can paste back in.

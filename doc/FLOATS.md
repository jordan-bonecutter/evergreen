# Proofs about floats

Status: order (5), corner bounds (5b) and values (5d, Q39) are built; `examples/rattle/ray_tracer` proves its colours finite and in range (5c). This says what Rattle proves for the same program, how Evergreen could prove it, in what order, and what Jordan has to rule on first (F1 to F6 at the end).

## 1. What Rattle states and how

Sizes are `wc -l` of Rattle's ray tracer (ported here as `examples/rattle/ray_tracer`): program 609 lines, its contracts' specification 268, proofs for `plain` 1,138, shared lemmas 2,048 (error analysis, geometry, pixels, sines), the real-number path tracer 339. The float model, the reals and the IEEE definitions are libraries outside that count. No axiom, `admit` or `sorry` in any of it; the float ops are definitions with proven lemmas, not postulates.

How a float is talked about:

- `real x` is the rational a float stands for (0 for NaN and the infinities); `IsFinite x` is a separate statement.
- One judgement carries everything: `Near size error a x` says `a` is finite, `|x| <= size` and `|real a - x| <= error`.
- Each op has a proven rule, for example `Near-add`: from `Near s e a x` and `Near t g b y`, `Near (s + t) (e + g + ulp * (s + t)) (a + b) (x + y)`, given the sum fits. The error is relative to the size bound (`ulp = 2^-53 * 9/8`) plus an absolute `2^-120` for underflow. `sqrt` adds one more `tiny`. Comparisons are exact.
- Bounds are composed by a rule engine: `search steps depth 9` builds the chain of `Near-*` rules along the formula and `linear` discharges every side condition. A typical line: `squares : Near 4096 (ε / 64 * size) … (R * R - c · c) = check (search steps depth 9) (linear …)`.

| Theorem | Statement | Proof lines |
|---|---|---|
| `render` | the result is in `picture 1e-9 lines scene`: a picture the real path tracer allows with tolerance at most 1e-9; ends, no panic | 10, plus a 5 line loop invariant |
| `pixel` | the colour is one `spec.pixel` allows for the 289 throws | 25 |
| `sample` | one throw is within the tolerance of the specification's sample | 12 |
| `radiance` | within `7 * bounces` units of a run of the specification's `radiance`; total by the measure `bounces` | 70 |
| `sunlight` | within tolerance of the specification's sunlight | 20 |
| `first_hit` | `IsFirst`: the nearest hit, nothing entered before it | 55 |
| `hit_ball`, `chord` | meets and cuts the ball as the specification says | 100, plus 137 of geometry |
| `hit_block`, `slab` | the same for a block | 122 + 87, plus 190 of geometry |
| `aim` | the ray tracks the real one and `length toward == 1` in the specification's sense | 55 |
| `on_sphere` | within ε/16 of the real point on the unit sphere | 15 |
| `develop` | for the exact light there is a tone with `tone * (light + 1/32) == light` and `|byte - 255 * tone| < 1` | 8, plus the pixel lemmas |
| throws | the 289 = 17² dice are a stratified pattern in every pair | 67, inline |
| `sin`, `cos` | within a part in 2^56, a library contract proven elsewhere | not in the example |
| finite, no overflow, no bad index | part of every `Near`; the default tactic answers the integer goals | 0 |

The specification is a set of allowed results (`May A = A -> Type`), recursive on `bounces`, over Dedekind reals with real `sin`, `cos` and π. That it converges to the rendering equation is a separate development about the specification.

So Rattle's 1,138 lines for 609 of program is 190% proof, 500% with the shared lemmas. The lines are short because a tactic searches; that search is what Evergreen will not have.

## 2. Where Evergreen is

- A proposition may compare two floats only with `==`, meaning the same bits. Ordering and literals with a fraction are refused (`Lowering::relate`, `Lowering::constant`).
- The verifier models a float as an opaque value. A float op teaches it nothing.
- A machine op's `where` is read from the machine file and proven at each use (`Verifier::obey`). An op's `ensures` is not read. What integer `add` promises is written in `Verifier::computed`, by the op's name, and not in `machines/`.
- Each float op has a `fold:` in the machine file that computes the op on known operands.
- README3 has `lemma` with a measure, `ideal let`, `integer`, and names `std::rational`. It says nothing about reals, floats in propositions, or a function that must end.

## 3. Design

### 3.1 Two views of a float in a proposition

**Order.** `a < b`, `a <= b` between floats in a proposition mean what the machine's comparison means: neither is NaN and `a` is below `b`. So `if x <= 1.0` teaches exactly `x <= 1.0`, `x >= 0.0 && x <= 1.0` says "a number in the unit interval", and `!(a < b)` does not give `a >= b`. Finite is `x >= f64::MIN && x <= f64::MAX`, an ordinary fact.

For the solver a float gets two unknowns, made only when a proposition orders it: a truth `nan(x)` and an integer `rank(x)`, its position among the numbers (`-0.0` and `0.0` share one, the infinities are the ends). A literal's rank is its bits read as sign and magnitude. `a < b` is `!nan(a) && !nan(b) && rank(a) < rank(b)`. Rank is a true integer, so the existing linear arithmetic is sound on it with no change, and it costs nothing in a function that orders no float. Rank is not additive: this view cannot say `a + b`.

**Value.** `x as Real` is the number a finite float stands for; exact arithmetic on it, as `x as Integer` gives today for machine integers. Asking for the value of a float not known finite is refused, as `data[i]` is refused out of bounds. This is the view the error bounds need. It needs F3.

### 3.2 What each op promises

In `machines/*/float.evg`, as `ensures` on the op next to its `fold:`. Order statements, all true of IEEE round-to-nearest because rounding is monotone and never crosses a representable number:

| Op | Promise |
|---|---|
| `lt le gt ge` | the result is the proposition of the same name |
| `eq` | `result <=> (self <= other && other <= self)`; so `x == x` in code is not known true |
| `min`, `max` | when both are numbers, `result <= self && result <= other` (or `>=`), and the result is one of them in rank |
| `neg`, `abs` | `abs`: `result >= 0.0` when `self` is a number; `neg` swaps the order |
| `add` | `self >= 0.0 && other >= 0.0 => result >= self && result >= other`; the mirror for two negatives; between the two for mixed signs |
| `mul` | `self >= 0.0 && self <= 1.0 && other >= 0.0 && other <= MAX => result >= 0.0 && result <= other` |
| `div` | `self >= 0.0 && self <= other && other > 0.0 && self <= MAX => result >= 0.0 && result <= 1.0` |
| `sqrt` | `self >= 0.0 => result >= 0.0`, and `result <= self` when `self >= 1.0` |
| cast to an integer `T` | `self > T::MIN - 1 && self < T::MAX + 1 => ` the result is `self` rounded toward zero; otherwise nothing |

These do not give a bound on a sum from bounds on its parts (`p <= 255.0` gives `p + 0.5 <= 255.5`). That is interval arithmetic: every float op but `rem` is monotone in each operand on a sign-fixed box, so when both operands have constant bounds the result lies between the op applied to the corners, and the machine's own `fold:` already computes those exactly. The verifier keeps constant bounds for integer terms now (`Hull`). What is missing is a place for the machine to say "monotone": F2.

Value statements, for stage 2, the standard model:

- `add sub mul div`: when the exact result `r` has `|r| <= MAX`, the result is finite and `|result - r| <= 2^-53 * |r| + 2^-1075`. Exact (no error): `neg`, `abs`, `min`, `max`, a product with a power of two that does not underflow, `a - b` when `b / 2 <= a <= 2 * b`, any sum or product of integers below 2^53.
- `sqrt`: for finite `self >= 0`, `|result - sqrt(self)| <= 2^-53 * sqrt(self)`.
- integer to float: exact below 2^53, else the same relative bound.

Trust: these lines replace nothing; they join the machine's emitters and folds, which are trusted now. Each is checked by `tests/folds.sh`-style runs of the op against the statement on random and edge operands.

### 3.3 Composing error bounds without rule chains

Rattle's `Near size error` is the right content. Its cost is the search that builds the chain. In Evergreen the chain is the program: put the two bounds in the type and let ideal code compute them.

```evg
ideal fn Near(size: Rational, error: Rational) -> type {
    struct {
        value: f64;
        ideal exact: Real;
        fact near = exact >= -size && exact <= size && value as Real - exact >= -error && value as Real - exact <= error;
    } impl {
        method add(other: Near(t, g)) -> Near(size + t, error + g + ULP * (size + t)) ...
    }
}
```

`size` and `error` are compile-time numbers, so the new bound of each op is computed by running an `ideal fn`, with no solver search and no hint. The solver's work is once, in the body of each of the eight methods, checked once (`check-once`): linear arithmetic plus two nonlinear steps, `|a * b - x * y| <= |a| * g + |y| * e` for `mul` and its twin for `div`. Both are "a product of two terms with constant bounds is within the product of the bounds", the rule `gaps/product_fits.evg` already asks for. Its cost is bounded: it fires only for a product whose two factors have constant hulls and adds two linear facts.

The ray tracer's `Vec3` becomes three `Near`s, or `Vec3(size, error)`. A function whose bound depends on a run-time value (a loop that sums 289 samples) states it as a loop fact with the count in it; that is the linear case.

This needs ideal fields (README3 names ideal bindings; none exist), `Real` or `Rational` in propositions, and a type parameter computed from two others. F3, F4.

Without ideal fields the fallback is interval facts on plain `f64`s (`x >= 0.0 && x <= 1.0`) carried by 3.2. That proves ranges and finiteness, never accuracy.

## 4. Stages

Sizes are lines of proposition and proof text in the ray tracer, then compiler and library work. "Stated" lines count toward Jordan's 20%.

| # | Theorem | Needs | Ray tracer | Compiler, std |
|---|---|---|---|---|
| 1 | `develop` gives the byte of a number in `[0.5, 255.5]`; colour channels and `fraction` stay in `[0, 1]`; `nonzero` is not zero | order view, order promises, corner bounds | 6 lines of `where`/`ensures` | 250 lines in lowering and verifier, 25 in each machine |
| 2 | `develop` is within one of `255 * tone` for the exact tone | value view, `Near` | 3 | 400 (reals in propositions, ideal fields), `std::near` 150 |
| 3 | `aim` is a unit ray within ε; `on_sphere` within ε | 2, `sqrt`, a contract on `std::trig` | 10 | product rule 80; trig contract: F6 |
| 4 | a ball and a block are met as a real-number `prop` says | 3 | 40, plus two `prop`s of 15 lines | none if 3 holds |
| 5 | `first_hit` is the nearest | exact comparisons, one loop fact | 8 | none |
| 6 | the 289 throws are stratified | integers only | 10 | none; could be done today |
| 7 | `radiance` ends | a measure on a `fn` | 1 | F5 |
| 8 | `render` is a picture the real path tracer allows | a recursive `prop` over reals for the specification, induction (`lemma`) | 120 of specification, 60 of facts | `lemma` with a measure (README3), unbuilt |

Stages 1 to 7 are about 80 lines against 900 of program, under 10%. Stage 8 is where it would pass 20%: the specification alone is 120 lines. Whether it belongs in Evergreen props at all is F5. Honest risk: stage 4's error budget (Rattle spends 500 lines of geometry lemmas there) is the place the `Near` types may not be enough, and hand-written `lemma`s would appear.

Cost rule for every stage: a function that orders no float and holds no `Near` makes no new term. Measured against `take5` on hello, days 01 05 08 09 10 12 and self-compile before each merge; over 0.05% is a defect.

## 5. What is built (Q37, Q38)

Order in propositions is IEEE (3.1, with `rank(NaN)` above the infinity in place of a separate `nan(x)`), and `==` stays the same value: read as IEEE it would make every generic `ensures result == value` false at a NaN. Ops' `ensures` are read from the machine files and are `by {trustme}`; integer and `bool` promises moved there and `Verifier::computed` is gone.

Float promises, the same on x86_64, x86_64/v3, wasm32 and aarch64 (each holds on every machine whatever it does with a NaN; `tests/float_promises.evg` runs every one on NaNs, zeros and infinities on all four):

- `lt le gt ge`: the proposition of the same name. `eq`: `self <= other && other <= self`; `ne`: its negation.
- `abs`: a number gives `result >= 0.0`; `self >= 0.0` gives the same value. `neg`: positive to negative, negative to positive, zero to zero.
- `sqrt`: `self >= 0.0` gives `result >= 0.0`; `self >= 1.0` gives `1.0 <= result <= self`; `self` in `[0, 1]` gives `self <= result <= 1.0`.
- `min`, `max`: the smaller (larger) operand itself when they differ; equal to both when they are equal; below (above) both when both are numbers. Nothing when one is NaN: x86 gives the second operand, wasm NaN.
- `add`: two `>= 0.0` give a result `>=` each; mirrored for two `<= 0.0`. `mul`: two in `[0, 1]` give a result in `[0, 1]` and `<=` each.
- to an integer: `-1.0 < self < 1.0` gives 0, nothing else (out of range differs by machine). From an integer: a number, with the integer's sign. `f32`/`f64`: a number stays a number and keeps its sign.

Not promised, because false: `div` and wider `mul` (`inf / inf`, `0 * inf`), `sub`. A promise `p => q` is used only where `p` is already known, so `fn f(a) ensures a >= 0.0 => result >= 0.0 { a.sqrt() }` needs an `if`; assuming the implication instead made a function with many signed divisions overrun the prover.

Stage 1 is reached with corner bounds (5b).

## 5b. Corner bounds (F2)

A machine op may say `corners: [d, ...]`, one domain per operand: `ANYWHERE`, `NOT_ZERO`, `NOT_NEGATIVE` (`core::float_fold`). It is `by {trustme}` like an `ensures`. Where every operand is held between two finite literals (an integer: its literal bounds, else its type), the verifier folds the op at the 2^n corners with its own `fold:` and assumes the result lies between the least and the greatest; when they agree on a nonzero number it is that number. Sound because round-to-nearest is monotone and the exact op on such a box is extreme at a corner: `add sub mul min max neg` anywhere, `div` with a divisor box without zero, `sqrt` on a box that is not negative, conversions to a float. A finite box rules out `inf - inf` and `0 * inf`. Bounds are read from the prover's bounds table at the op (direct facts and `if`s), as exact rationals rounded outward to floats, so an op whose operands have no literal bounds costs nothing. Known limits: a relation between two unknowns is not used (`x / (x + c)` stays unbounded; `1 - c / (x + c)` is bounded); a bound does not cross a call unless the callee states it; the `sqrt` fold declines a subnormal corner.

## 5c. What the ray tracer proves

- Every colour component is finite: light is in `[0, BRIGHTEST]` (`Light`, 1e240), the 289-sample sum in `[0, BRIGHTEST * 1e17]` (`Total`; a Light is under half an ulp of that bound, so adding one rounds back to it), positions in `[-4, 4]` (`Place`), ray directions have each component in `±[STEEP, 1]` (`Heading`), so every slab division is by a number away from zero and every square root is of a number that is not negative.
- `develop`'s tone is in `[0, 1]` before it becomes a byte (`fact toned`).
- The picture is `Grid(Color)`: its shape fact says width times height pixels.
- Runtime-checked: `std::trig`'s `sin` and `cos` lie in `[-1, 1]` (Q42: trig is proven separately; `within_one` panics otherwise).
- Two clamps the exact geometry makes no-ops, each a contract: a unit component is in `[-1, 1]` (`share`), and a block hit's coordinate is inside its slab when `t` is between the slab's enter and exit (`Slab::at`). Neither fired at 32x18 or 96x54.
- Not proven: the hit point is on the shape, the nearest hit, accuracy against exact arithmetic. That needs Q39's values (`x as Rational`) and products of unknowns the solver can multiply out; today `times(a, b)` is opaque.

## 5d. Values (Q39)

A float in a proposition is its exact value: `x as Rational`, and the order of 5 is the order of those values (infinities at `±2^1024`, NaN at `2^1025`). The solver's numbers are exact fractions of big integers (`compiler/numbers.evg`: a machine word below 2^62, past it an index into a table of fractions; past 4096 bits a step is left out, never decided). Strict and non-strict bounds are kept apart for rationals (a constant carries an infinitesimal), integer bounds still round to the next integer. Products are multiplied out to monomials (LOGIC.md, 3). This replaced the 62-bit "giant" ranks, whose pairwise ordering facts crowded out the facts they were meant to serve (`tests/float_wide.evg`: eight bounded floats called with literals).

What stage 3 in the tracer still needs is the link from a float op to the exact result: per-op `ensures` that `result as Rational` is within an ulp-relative bound of `self as Rational + other as Rational` (3.2), and ideal `Rational` fields (Q40 allows only `Integer`) so `Near` can carry the exact value. The geometry itself is proven in exact form (`tests/sphere_lemmas.evg`).

## 6. Questions for Jordan

**F1. Float order in propositions.** May a proposition order floats and name fraction literals, meaning the machine's comparison (false when either is NaN), while `==` keeps meaning the same bits? The other choice is to refuse order until a float is known to be a number. Recommend: yes, the machine's meaning, so an `if` teaches exactly what it tested.

**F2. Where float promises live.** Should the verifier read `ensures` on a machine op, and how does a machine say an op is monotone so constant bounds pass through it: a `register_op` key beside `fold:` (for example `rises: [true, true]`), or by op name in the compiler as integer ops are today? Recommend: `ensures` on the op plus the key, and move integer `add`'s promise to the machine file the same way later.

**F3. Real numbers.** What does a proposition call the exact number: a new ideal `Real`, or `Rational` (every finite float is one) with `sqrt`, `sin` and π as opaque functions known only by their defining facts? Recommend: `Rational` with opaque functions; no construction of the reals, since no theorem here needs a limit.

**F4. Ideal fields.** `Near` needs a field that exists only in propositions (`ideal exact`). README3 has `ideal let` and the board replaced it with `@name` markers; a field is neither. Recommend: `ideal name: T;` in a struct, zero size, readable only in ghost code.

**F5. How far.** Should the path tracer over the reals be written as Evergreen `prop`s and `render` proven against it (stage 8, needs `lemma` and takes the example past 20%), and should "this function ends" be statable (a measure on a recursive `fn`)? Recommend: stop at stage 7, state the measure as `where` on the recursive call's argument as `radiance` nearly does, and leave stage 8 until `lemma` exists.

**F6. `sin` and `cos`.** Rattle's are proven to a part in 2^56; ours are tested. Recommend: one `by {trustme}` contract on `std::trig` stating that bound, tested against a reference, and a separate project to prove it.

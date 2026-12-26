# Proofs about floats

What Evergreen proves about floats today, what Rattle proves about the same ray tracer, and what is left between them. The language rules are in LOGIC.md, "Floats"; this is the plan around them.

## 1. What Rattle states and how

Sizes are `wc -l` of Rattle's ray tracer (ported here as `examples/rattle/ray_tracer`): program 609 lines, its contracts' specification 268, proofs for `plain` 1,138, shared lemmas 2,048 (error analysis, geometry, pixels, sines), the real-number path tracer 339. The float model, the reals and the IEEE definitions are libraries outside that count. No axiom, `admit` or `sorry` in any of it; the float ops are definitions with proven lemmas, not postulates.

How a float is talked about:

- `real x` is the rational a float stands for (0 for NaN and the infinities); `IsFinite x` is a separate statement.
- One judgement carries everything: `Near size error a x` says `a` is finite, `|x| <= size` and `|real a - x| <= error`.
- Each op has a proven rule, for example `Near-add`: from `Near s e a x` and `Near t g b y`, `Near (s + t) (e + g + ulp * (s + t)) (a + b) (x + y)`, given the sum fits. The error is relative to the size bound (`ulp = 2^-53 * 9/8`) plus an absolute `2^-120` for underflow. `sqrt` adds one more `tiny`. Comparisons are exact.
- Bounds are composed by a rule engine: `search steps depth 9` builds the chain of `Near-*` rules along the formula and `linear` discharges every side condition.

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

The specification is a set of allowed results (`May A = A -> Type`), recursive on `bounces`, over Dedekind reals with real `sin`, `cos` and π. So Rattle's 1,138 lines for 609 of program is 190% proof, 500% with the shared lemmas. The lines are short because a tactic searches; that search is what Evergreen will not have.

## 2. What is built

**Order (Q37).** `<`, `<=`, `>`, `>=` between floats in a proposition are IEEE's, and `==` stays the same bits, since a generic `ensures result == value` would otherwise be false at a NaN.

**Values (Q39).** `x as Rational` is the exact number a float stands for; the solver orders floats by it (infinities at `±2^1024`, NaN at `2^1025`). Its numbers are exact fractions of big integers (`compiler/numbers.evg`), strict and non-strict bounds are kept apart, and products are multiplied out to monomials (`tests/rational_values.evg`, `tests/float_wide.evg`).

**Op promises (Q38).** An op's `ensures` is read from the machine file and is `by {trustme}`. The same on x86_64, x86_64/v3, wasm32 and aarch64, each true whatever the machine does with a NaN (`tests/float_promises.evg` runs every one on NaNs, zeros and infinities on all four):

- `lt le gt ge`: the proposition of the same name. `eq`: `self <= other && other <= self`; `ne`: its negation.
- `abs`: a number gives `result >= 0.0`; `self >= 0.0` gives the same value. `neg`: positive to negative, negative to positive, zero to zero.
- `sqrt`: `self >= 0.0` gives `result >= 0.0`; `self >= 1.0` gives `1.0 <= result <= self`; `self` in `[0, 1]` gives `self <= result <= 1.0`.
- `min`, `max`: the smaller (larger) operand itself when they differ; equal to both when they are equal; below (above) both when both are numbers. Nothing when one is NaN: x86 gives the second operand, wasm NaN.
- `add`: two `>= 0.0` give a result `>=` each; mirrored for two `<= 0.0`. `mul`: two in `[0, 1]` give a result in `[0, 1]` and `<=` each.
- to an integer: `-1.0 < self < 1.0` gives 0, nothing else (out of range differs by machine). From an integer: a number, with the integer's sign. `f32`/`f64`: a number stays a number and keeps its sign.

Not promised, because false: `div` and wider `mul` (`inf / inf`, `0 * inf`), `sub`. A promise `p => q` is used only where `p` is already known, so `fn f(a) ensures a >= 0.0 => result >= 0.0 { a.sqrt() }` needs an `if`.

**Corner bounds.** A machine op may say `corners: [d, ...]`, one domain per operand: `ANYWHERE`, `NOT_ZERO`, `NOT_NEGATIVE` (`core::float_fold`), `by {trustme}` like an `ensures`. Where every operand is held between two finite literals (an integer: its literal bounds, else its type), the verifier folds the op at the 2^n corners with its own `fold:` and assumes the result lies between the least and the greatest. Sound because round-to-nearest is monotone and the exact op on such a box is extreme at a corner: `add sub mul min max neg` anywhere, `div` with a divisor box without zero, `sqrt` on a box that is not negative, conversions to a float. Limits: a relation between two unknowns is not used (`x / (x + c)` stays unbounded; `1 - c / (x + c)` is bounded); a bound does not cross a call unless the callee states it; the `sqrt` fold declines a subnormal corner.

**What the ray tracer proves.**

- Every colour component is finite: light is in `[0, BRIGHTEST]` (`Light`, 1e240), the 289-sample sum in `[0, BRIGHTEST * 1e17]` (`Total`), positions in `[-4, 4]` (`Place`), ray directions have each component in `±[STEEP, 1]` (`Heading`), so every slab division is by a number away from zero and every square root is of a number that is not negative.
- `develop`'s tone is in `[0, 1]` before it becomes a byte (`fact toned`).
- The picture is `Grid(Color)`: its shape fact says width times height pixels.
- Runtime-checked: `std::trig`'s `sin` and `cos` lie in `[-1, 1]` (Q42: trig is proven separately; `within_one` panics otherwise).
- Two clamps the exact geometry makes no-ops, each a contract: a unit component is in `[-1, 1]` (`share`), and a block hit's coordinate is inside its slab when `t` is between the slab's enter and exit (`Slab::at`).
- The geometry is proven in exact form on its own (`tests/sphere_lemmas.evg`).

## 3. What is not built

Not proven: that the hit point is on the shape, the nearest hit, accuracy against exact arithmetic. Each needs the link from a float op to its exact result.

**Accuracy promises.** Per-op `ensures` in the machine files, the standard model: for `add sub mul div`, when the exact result `r` has `|r| <= MAX`, the result is finite and `|result as Rational - r| <= 2^-53 * |r| + 2^-1075`; `sqrt` the same relative bound; integer to float exact below 2^53. Exact cases (`neg`, `abs`, `min`, `max`, a product with a power of two that does not underflow, `a - b` when `b / 2 <= a <= 2 * b`) need no bound. Each is checked by running the op against the statement on random and edge operands, as `tests/folds.sh` does for folds.

**A `Near` type in place of rule chains.** Rattle's `Near size error` is the right content; its cost is the search that builds the chain. In Evergreen the chain is the program: the bounds are type parameters and an `ideal fn` computes each op's new ones, so no solver search and no hint.

```evg
ideal fn Near(size: Rational, error: Rational) -> type {
	struct {
		value: f64;
		ideal exact: Rational;
	} where {
		fact near = self.exact >= -size && self.exact <= size
			&& self.value as Rational - self.exact >= -error
			&& self.value as Rational - self.exact <= error;
	}
}
```

Each of the eight methods is verified once: linear arithmetic plus, for `mul` and `div`, "a product of two terms with constant bounds is within the product of the bounds". It needs ideal fields of type `Rational` (today `ideal name: Integer;` only) and a type parameter computed from two others. The ray tracer's `Vec3` becomes three `Near`s; a loop that sums 289 samples states its bound as a loop fact with the count in it.

**Stages left.** Lines of proposition and proof text in the ray tracer, then compiler and library work.

| Theorem | Needs | Ray tracer | Compiler, std |
|---|---|---|---|
| `develop` is within one of `255 * tone` for the exact tone | accuracy promises, `Near` | 3 | `Rational` ideal fields; `std::near` 150 |
| `aim` is a unit ray within ε; `on_sphere` within ε | the above, `sqrt`, a contract on `std::trig` | 10 | product rule 80 |
| a ball and a block are met as a real-number `prop` says | the above | 40, plus two `prop`s of 15 lines | none |
| `first_hit` is the nearest | exact comparisons, one loop fact | 8 | none |
| the 289 throws are stratified | integers only | 10 | none; could be done today |
| `render` is a picture the real path tracer allows | a recursive `prop` over rationals for the specification, proven by induction (LOGIC.md, section 6: an erased function calling itself on a smaller number) | 120 of specification, 60 of facts | none expected |

All but the last are about 70 lines against 900 of program, under 10%. The last passes 20%: the specification alone is 120 lines. Risk: the block and ball error budget (Rattle spends 500 lines of geometry there) is where `Near` types may not be enough.

Cost rule for every stage: a function that orders no float and holds no `Near` makes no new term; measured on hello, the AoC days and self-compile before each merge.

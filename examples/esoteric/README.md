# Esoteric types

Types whose `where` is a piece of mathematics: primes, perfect squares, busy
beaver numbers, Collatz walks, Pythagorean triples. About 1100 lines, no
`trustme`, nothing added to `std`. `main.evg` builds one of each and prints
`expected`; every limitation met on the way is a probe in `probes/` whose
`.err` holds the compiler's exact words, so `check.sh` breaks the day the
prover learns the trick.

```sh
./examples/esoteric/check.sh build/stage2
```

## The ladder

A value of one of these types cannot exist unless its `where` holds. There
are three ways to make one, and each type offers the highest rung it can.

1. **A literal, judged by the compiler.** `let seven: SmallPrime = 7;`,
   `Multiple(3) { value: 12 }`, `Triple { a: 3, b: 4, c: 5 }` compile because
   the compiler works the `where` out on the literal, unfolding a recursive
   `prop` as far as it goes. A literal that breaks it does not compile
   (`probes/seven_of_three`, `seven_is_odd`, `flat_triangle` and their
   neighbours).
2. **A value proven when it is made.** `Multiple(D)::times(k)` is `k * D` and
   needs no check; `Even::next` is two past an even number; `Square::forgotten`
   turns the square of a known root into a `Square`; `Ascending::merged` weaves
   two sorted runs and proves the result sorted.
3. **An `Option`, at the honest boundary.** `Square::of(n)`,
   `SmallPrime::of(n)`, `Multiple(D)::of(n)` take a number nobody knew until
   the program ran, so the answer may be none. `Rooted::of`, `Triple::euclid`
   and `Fibonacci::next` return none where the value would not fit in `u64`.

## The types

| file | the type | how it is checked |
|---|---|---|
| `prime.evg` | `Prime`: no number from 2 to one below it divides it | literals only: a proposition divides only by a constant, so `coprime_below(self, self - 1)` is unfolded on the literal |
| `small_prime.evg` | `SmallPrime`: a prime below 121 | 2, 3, 5 and 7 each leave it alone; `of` checks a run-time number with `spares` |
| `sieve.evg` | `sieve(limit)`: a `Vec<SmallPrime>` | the crossed-out table cannot say why a survivor is prime, so each is checked again |
| `certified_prime.evg` | `CertifiedPrime`: any prime in `u64`, carrying its proof | one `Indivisible` per trial divisor up to the square root (31621 of them for 1000000007) |
| `indivisible.evg` | `Indivisible`: `n` is `quotient` whole `d`s and a `rest` between 1 and `d - 1` | a struct fact, never a division inside a proposition |
| `goldbach.evg` | `Goldbach`: an even number and the two `SmallPrime`s that add up to it | a search among the sieve's primes |
| `square.evg` | `Square`: any perfect square, `is_square(self)` meaning some number climbing from 0 squares to it | literals by the compiler; `of` by Newton's root and `found`, an erased lemma that costs nothing when it runs |
| `square_of.evg` | `SquareOf<Other: k>`: the square of a value the program names when it runs | `root(k, of)` reads the root off the type |
| `rooted.evg` | `Rooted`: a square that stores its root | a struct fact; `next` steps by `2r + 1` |
| `multiple.evg` | `Multiple(D)`: a multiple of `D`, its `prop` written inside the ideal fn | literals judged; `times` proven; `of` at the boundary |
| `even.evg` | `Even`: even said only through odd, two propositions that define each other and never divide | literals judged; `of` counts up flipping parity; `next` unfolds twice |
| `perfect.evg` | `Perfect`: a perfect number below ten thousand | the compiler searches for them while it compiles (`perfect_numbers(10000)`) |
| `triple.evg` | `Triple`: three whole sides of a right triangle | `euclid(m, n)`: the solver multiplies out `(m² - n²)² + (2mn)²` into `(m² + n²)²` with no hints |
| `inverse.evg` | `Inverse`: a number and its inverse modulo 97 | `flipped` swaps them, which multiplication does not notice |
| `step.evg`, `collatz.evg` | `Step`: one Collatz move; `Collatz`: a whole trajectory down to 1 | each step checked by `Step`, the chain by a `forall` |
| `reaches_one.evg` | `ReachesOne`: reaches 1 within a thousand steps, no trajectory kept | `halved` and `tripled` carry `reaches` back one step at a time |
| `fibonacci.evg` | `Fibonacci`: two neighbouring Fibonacci numbers and, for proofs only, where they stand | an `ideal index` field |
| `ascending.evg`, `rising.evg` | `Ascending`: a `Vec` that never goes down; `Rising`: five bytes that never go down, written as a literal | a `forall` fact; `Rising` judged on the literal's items |
| `probability.evg` | `Probability`: an `f64` between 0 and 1 | products and complements stay inside, seen from each operation's bounds at the corners |
| `busy_beaver.evg`, `turing.evg` | `BusyBeaver(steps)`: a busy beaver number | the definition is ideal code that runs Turing machines; see below |

## The busy beaver

`BusyBeaver(steps)` is an ideal fn returning a type, with
`where is_busy_beaver(steps)`, so naming the type runs the definition. A
proposition cannot range over machines, so `is_busy_beaver` is ideal code: for
one and two states it enumerates all 25 and 6561 two-symbol machines, runs
each until it halts or is shown never to halt (no halting entry is reachable,
the tape repeats, or the head is a translated cycler), and asks whether
`steps` is the most any of them takes. Anything undecided stops the compile,
so the number is never a guess. `BusyBeaver(22)` is refused
(`probes/unnamed_beaver`, `probes/not_a_beaver`).

From three states on part of the definition is cited, each part named in the
file: the deciders do not settle one three-state machine
(`probes/three_states` names it), so that no three- or four-state machine
halts later than 21 or 107 is taken from Lin and Rado (1965) and Brady (1983),
while the champions are still run here. For five states both halves are cited
(Marxen and Buntrock 1989; bbchallenge 2024, proven in Coq): running the
champion's 47176870 steps in ideal code runs out of memory, because ideal
integers are not freed while a loop runs.

## The probes

What the prover cannot do yet, each with the exact refusal:

| probe | what it shows |
|---|---|
| `prime_closed_call` | a call whose arguments are all literals is not unfolded the way a literal is: `spared(7, 2)` cannot prove `coprime_below(7, 2)` |
| `remainder_parity` | a run-time `%` teaches no proposition: after `if n % 2 == 0` the `where n % 2 == 0` of a callee is not known (`remainder.evg` works around it from the quotient) |
| `quotient_unmentioned` | `let half = at / 2;` is not linked to `at / 2` until a fact mentions it (`fact exact = quotient == n / D;` and its kind are written four times here) |
| `remainder_split_budget` | three `% c` clauses in scope spend the split budget, and the refusal blames an unrelated subtraction's overflow |
| `bounded_product` | `value < 97 && candidate < 97` does not show `value * candidate` fits, which is why `Rooted::of` keeps its `checked_mul` |
| `atom_arguments` | `rest + 1 == left` does not stand for `rest == left - 1` when it is a recursive proposition's argument |
| `forall_disjunction` | a `forall` whose body is a disjunction is not carried past `push`; `Step` holds the disjunction as its own fact instead |
| `read_reproves` | reading an item of a struct in a loop counts as a possible write and re-proves the struct's facts |
| `square_parameter_fact` | a by-value refinement parameter's fact is not assumed at the `ensures` (and the message prints `of.` with an empty field) |
| `square_untold`, `square_runtime` | an `Integer` generic is not inferred from the arguments, and a run-time root cannot be one; `SquareOf<Other: k>` is the run-time spelling |
| `prime_by_reference` | a struct fact may not pass `&self.value` to a function |
| `collatz_over_budget`, `prime_composite_any_size`, `square_ten_any`, `square_ten`, `prime_composite`, `unsorted_literal` | literals that break the `where` of a type written inline in the probe |
| `seven_of_three`, `seven_is_odd`, `ninety_one_is_seven_thirteens`, `twenty_seven_is_imperfect`, `ten_has_no_root`, `flat_triangle`, `wrong_inverse`, `divisible_indivisible`, `odd_step_halved` | a literal that breaks each type in this directory |

A probe is a single file when it restates what it needs, and a directory of
symbolic links when it uses the types here, since a lone program does not see
the files beside it.

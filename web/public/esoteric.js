// The esoteric track: types whose `where` is a piece of mathematics, from examples/esoteric.
// web/check.sh holds every program here to what its lesson says, refusals included.
export const lessons = [
  {
    id: "esoteric-even",
    title: "A type with a definition",
    topic: "Refinements",
    minutes: "2 min",
    introduction: "A `prop` names a proposition. `even` and `odd` here define each other and never divide: a number is even when it is 0 or its neighbour below is odd. `type Even = u64 where even(self);` is a `u64` that only an even number can be. When you write a literal, the compiler judges the `where` itself, unfolding the propositions one neighbour at a time until it reaches 0.",
    goal: "Run the starter and read why 7 is refused. Then give `Even` a literal it accepts.",
    expected: {"output": "10\n", "result": "()"},
    hints: ["The refusal names the proposition that is false: `even(7)`. Unfolding goes 7, 6, 5, … and lands on `odd(0)`, which is false.", "Write `let ten: Even = 10;` and print `ten.into_u64()`."],
    takeaway: "A refinement's `where` is the whole definition of the type. A literal is judged where it is written, so a wrong one never compiles: there is no odd `Even` to check for at run time.",
    refusal: "main.evg:10:20: this literal breaks the `where` of `Even`: `even(7)` is false\n",
    starter: `/// \`n\` is even, said only through its neighbour being odd.
prop even(n) = n == 0 || (n > 0 && odd(n - 1));
/// \`n\` is odd, said only through its neighbour being even.
prop odd(n) = n > 0 && even(n - 1);

/// An even number, by two propositions that define each other and never divide.
type Even = u64 where even(self);

fn main() {
	let seven: Even = 7;
	print("{seven.into_u64()}\\n");
}
`,
    solution: `/// \`n\` is even, said only through its neighbour being odd.
prop even(n) = n == 0 || (n > 0 && odd(n - 1));
/// \`n\` is odd, said only through its neighbour being even.
prop odd(n) = n > 0 && even(n - 1);

/// An even number, by two propositions that define each other and never divide.
type Even = u64 where even(self);

fn main() {
	let ten: Even = 10;
	print("{ten.into_u64()}\\n");
}
`,
  },
  {
    id: "esoteric-prime",
    title: "A prime of any size",
    topic: "Refinements",
    minutes: "2 min",
    introduction: "`coprime_below(n, d)` says no number from 2 to `d` divides `n`, one divisor per unfolding. `Prime` asks it of every number below itself. A proposition may divide only by a constant, so for a number known only when the program runs this cannot be proven; for a literal the compiler unfolds it all the way down, 96 steps for 97.",
    goal: "Read which divisor breaks 91, then make the program print a prime.",
    expected: {"output": "97\n", "result": "()"},
    hints: ["91 is 7 × 13, so `coprime_below(91, 90)` is false.", "97 has no divisor below it but 1: write `let ninety_seven: Prime = 97;`."],
    takeaway: "A definition can be as expensive as the mathematics demands, because only literals are judged with it. Making primes at run time needs a cheaper certificate, which is the next idea: build the value so that it proves itself.",
    refusal: "main.evg:8:26: this literal breaks the `where` of `Prime`: `coprime_below(91, 90)` is false\n",
    starter: `/// No number from 2 to \`d\` divides \`n\`.
prop coprime_below(n, d) = d < 2 || (n % d != 0 && coprime_below(n, d - 1));

/// A prime of any size: no number from 2 up to one below it divides it.
type Prime = u64 where self >= 2 && coprime_below(self, self - 1);

fn main() {
	let ninety_one: Prime = 91;
	print("{ninety_one.into_u64()}\\n");
}
`,
    solution: `/// No number from 2 to \`d\` divides \`n\`.
prop coprime_below(n, d) = d < 2 || (n % d != 0 && coprime_below(n, d - 1));

/// A prime of any size: no number from 2 up to one below it divides it.
type Prime = u64 where self >= 2 && coprime_below(self, self - 1);

fn main() {
	let ninety_seven: Prime = 97;
	print("{ninety_seven.into_u64()}\\n");
}
`,
  },
  {
    id: "esoteric-perfect",
    title: "The compiler searches",
    topic: "Ideal code",
    minutes: "3 min",
    introduction: "An `ideal fn` runs inside the compiler, on exact `Integer`s that never overflow. `perfect_numbers(10000)` tries every number below ten thousand, summing its divisors, and the constant `PERFECT` holds what it found. `Perfect` is then a number equal to one of those four. Nothing of the search is left in the program.",
    goal: "27 is refused. Pick a perfect number the search finds and print it.",
    expected: {"output": "496\n", "result": "()"},
    hints: ["A perfect number is the sum of its divisors below it: 6 = 1 + 2 + 3.", "Below ten thousand there are 6, 28, 496 and 8128. Write `let guess: Perfect = 496;`."],
    takeaway: "Ideal code is ordinary code that the compiler runs. A type can be built from the answer of a search, and the search costs the compiler time, not the program.",
    refusal: "main.evg:40:23: this literal breaks the `where` of `Perfect`\n",
    starter: `/// The sum of the divisors of \`n\` below \`n\`, pairing each divisor below the square root with its
/// partner above it.
ideal fn aliquot(n: Integer) -> Integer {
	if n < 2 {
		return 0;
	}
	let sum = 1;
	let d = 2;
	while d * d <= n {
		if n % d == 0 {
			sum += d;
			if d * d != n {
				sum += n / d;
			}
		}
		d += 1;
	}
	sum
}

/// Every perfect number below \`limit\`, the numbers that are the sum of their other divisors.
ideal fn perfect_numbers(limit: Integer) -> list(Integer) {
	let found: list(Integer) = [];
	for n in 2..limit {
		if aliquot(n) == n {
			found = found ++ [n];
		}
	}
	found
}

/// The perfect numbers below ten thousand, searched for by the compiler.
const PERFECT: array(u64, 4) = perfect_numbers(10000);

/// A perfect number below ten thousand.
type Perfect = u64
	where self == PERFECT[0] || self == PERFECT[1] || self == PERFECT[2] || self == PERFECT[3];

fn main() {
	let guess: Perfect = 27;
	print("{guess.into_u64()}\\n");
}
`,
    solution: `/// The sum of the divisors of \`n\` below \`n\`, pairing each divisor below the square root with its
/// partner above it.
ideal fn aliquot(n: Integer) -> Integer {
	if n < 2 {
		return 0;
	}
	let sum = 1;
	let d = 2;
	while d * d <= n {
		if n % d == 0 {
			sum += d;
			if d * d != n {
				sum += n / d;
			}
		}
		d += 1;
	}
	sum
}

/// Every perfect number below \`limit\`, the numbers that are the sum of their other divisors.
ideal fn perfect_numbers(limit: Integer) -> list(Integer) {
	let found: list(Integer) = [];
	for n in 2..limit {
		if aliquot(n) == n {
			found = found ++ [n];
		}
	}
	found
}

/// The perfect numbers below ten thousand, searched for by the compiler.
const PERFECT: array(u64, 4) = perfect_numbers(10000);

/// A perfect number below ten thousand.
type Perfect = u64
	where self == PERFECT[0] || self == PERFECT[1] || self == PERFECT[2] || self == PERFECT[3];

fn main() {
	let guess: Perfect = 496;
	print("{guess.into_u64()}\\n");
}
`,
  },
  {
    id: "esoteric-rising",
    title: "A fact about every item",
    topic: "Refinements",
    minutes: "2 min",
    introduction: "`forall(i: Integer) where 1 <= i && i < 5 { self[i - 1] <= self[i] }` claims something of every index. `Rising` is five bytes that never go down. On a literal the compiler checks the claim at each index, and when one fails the refusal names the index and the item.",
    goal: "Read which item breaks the order, then fix the literal so it never goes down.",
    expected: {"output": "rising: ends at 9\n", "result": "()"},
    hints: ["At `i` == 3 the item is 5, but the one before it is 7.", "`[1, 2, 2, 5, 9]` never goes down: equal neighbours are allowed by `<=`."],
    takeaway: "A `forall` is one claim about a whole domain. On a literal it is checked item by item; on a value made at run time it is a fact the code that makes the value must prove.",
    refusal: "main.evg:13:23: this literal breaks the `where` of `Rising`: at `i` == 3 the item is 5\n",
    starter: `/// Five bytes that never go down, written as a literal: the compiler judges the \`forall\` on the
/// literal's items.
type Rising = array(u8, 5)
	where forall(i: Integer) where 1 <= i && i < 5 { self[i - 1] <= self[i] };

impl Rising {
	method top() -> u8 {
		self.base()[4]
	}
}

fn main() {
	let rising: Rising = [1, 2, 7, 5, 9];
	print("rising: ends at {rising.top()}\\n");
}
`,
    solution: `/// Five bytes that never go down, written as a literal: the compiler judges the \`forall\` on the
/// literal's items.
type Rising = array(u8, 5)
	where forall(i: Integer) where 1 <= i && i < 5 { self[i - 1] <= self[i] };

impl Rising {
	method top() -> u8 {
		self.base()[4]
	}
}

fn main() {
	let rising: Rising = [1, 2, 2, 5, 9];
	print("rising: ends at {rising.top()}\\n");
}
`,
  },
  {
    id: "esoteric-multiple",
    title: "A multiple cannot be anything else",
    topic: "The ladder",
    minutes: "3 min",
    introduction: "`Multiple(D)` is an ideal fn that returns a type, so `Multiple(3)` and `Multiple(6)` are different types, each with its own `divides`. There are three ways to make one, and this track climbs them. A literal is judged by the compiler: `Multiple(3) { value: 12 }` compiles and 7 does not. `times(k)` makes `k * D`, a multiple by the way it is made, with nothing to check. `of(n)` takes a number nobody knew until the program ran, so it is the one place an `Option` belongs.",
    goal: "Run the starter: the literal 7 breaks the fact. Make the written multiple one the compiler accepts.",
    expected: {"output": "12 15 false\n", "result": "()"},
    hints: ["The fact `divided` says `self.value % 3 == 0`, and 7 leaves 1.", "Write `Multiple(3) { value: 12 }`. Then `of(13)` gives none, which `read is Some` prints as false."],
    takeaway: "The type's whole point is that a non-multiple cannot exist. It is refused at compile time when it is written, proven when it is made, and only a number arriving from outside gets an `Option`.",
    refusal: "main.evg:27:28: cannot prove the fact `divided` of `Multiple(3)`; it is false here\n",
    starter: `/// A multiple of \`D\`, its fact a proposition written inside the ideal fn, so each \`D\` makes its own.
ideal fn Multiple(D: Integer) -> type {
	prop divides(n) = n % D == 0;
	struct {
		value: u64;
	} where {
		fact divided = divides(self.value);
	} impl {
		/// \`count\` \`D\`s, a multiple by the way it is made.
		fn times(count: u64) -> Self where count <= u64::MAX / D {
			Self { value: count * D }
		}

		/// \`n\`, if it is a multiple: the one door for a number nobody knows until it runs.
		fn of(n: u64) -> Option<Self> {
			let quotient = n / D;
			fact exact = quotient == n / D;
			if n - quotient * D == 0 {
				return Option::Some(Self { value: n });
			}
			Option::None()
		}
	}
}

fn main() {
	let written = Multiple(3) { value: 7 };
	let made = Multiple(3)::times(5);
	let read = Multiple(3)::of(written.value + 1);
	print("{written.value} {made.value} {read is Some}\\n");
}
`,
    solution: `/// A multiple of \`D\`, its fact a proposition written inside the ideal fn, so each \`D\` makes its own.
ideal fn Multiple(D: Integer) -> type {
	prop divides(n) = n % D == 0;
	struct {
		value: u64;
	} where {
		fact divided = divides(self.value);
	} impl {
		/// \`count\` \`D\`s, a multiple by the way it is made.
		fn times(count: u64) -> Self where count <= u64::MAX / D {
			Self { value: count * D }
		}

		/// \`n\`, if it is a multiple: the one door for a number nobody knows until it runs.
		fn of(n: u64) -> Option<Self> {
			let quotient = n / D;
			fact exact = quotient == n / D;
			if n - quotient * D == 0 {
				return Option::Some(Self { value: n });
			}
			Option::None()
		}
	}
}

fn main() {
	let written = Multiple(3) { value: 12 };
	let made = Multiple(3)::times(5);
	let read = Multiple(3)::of(written.value + 1);
	print("{written.value} {made.value} {read is Some}\\n");
}
`,
  },
  {
    id: "esoteric-next",
    title: "Proven when it is made",
    topic: "The ladder",
    minutes: "3 min",
    introduction: "`next` makes the even number two past `self`. The compiler proves `even(n + 2)` by unfolding twice, to `odd(n + 1)` and then `even(n)`, which `self` already holds. What it cannot know is that `n + 2` fits in a `u64`: past the top, the machine's sum says nothing, so the new value has no proof.",
    goal: "Give `next` a `where` that keeps `n + 2` inside a `u64`, so the result is proven even with no run-time check.",
    expected: {"output": "4\n", "result": "()"},
    hints: ["The refusal points at the `+` that may not fit.", "Add `where self.into_u64() < u64::MAX - 1` before the `ensures`."],
    takeaway: "A value made by a function with the right contract needs no check: the caller proves the `where`, and the body proves the type. `zero.next().next()` is 4, and the program does nothing to confirm it.",
    refusal: "main.evg:9:3: cannot prove the `where` of `Even`; the operation at main.evg:9:24 may not fit in `u64`, and then nothing is known of its result\n",
    starter: `prop even(n) = n == 0 || (n > 0 && odd(n - 1));
prop odd(n) = n > 0 && even(n - 1);

type Even = u64 where even(self);

impl Even {
	/// The even number two past this one: two flips land back on even.
	method next() -> Even ensures result.into_u64() == self.into_u64() + 2 {
		Even(self.into_u64() + 2)
	}
}

fn main() {
	let zero: Even = 0;
	print("{zero.next().next().into_u64()}\\n");
}
`,
    solution: `prop even(n) = n == 0 || (n > 0 && odd(n - 1));
prop odd(n) = n > 0 && even(n - 1);

type Even = u64 where even(self);

impl Even {
	/// The even number two past this one: two flips land back on even.
	method next() -> Even
		where self.into_u64() < u64::MAX - 1
		ensures result.into_u64() == self.into_u64() + 2
	{
		Even(self.into_u64() + 2)
	}
}

fn main() {
	let zero: Even = 0;
	print("{zero.next().next().into_u64()}\\n");
}
`,
  },
  {
    id: "esoteric-boundary",
    title: "The honest boundary",
    topic: "The ladder",
    minutes: "3 min",
    introduction: "When a number arrives at run time, `Even::of(n)` must answer whether it is even, so it returns an `Option`. It counts up to `n` flipping `landed` at each step. The loop is checked once for any iteration, so whatever the compiler should still know after it must be a `fact` stated before it: here, that `landed` tells exactly which of `even(k)` and `odd(k)` holds.",
    goal: "Add the loop's invariant so that `landed` at the end proves `even(n)`.",
    expected: {"output": "true false\n", "result": "()"},
    hints: ["Before the `while`, `k` is 0 and `landed` is true, and `even(0)` holds.", "Add `fact parity = (landed => even(k)) && (!landed => odd(k));` right after `fact inside`."],
    takeaway: "An `Option` is honest only where a value really may not qualify. Even there, the `Some` is proven: the loop's invariant carries the definition from 0 up to `n`.",
    refusal: "main.evg:17:24: cannot prove the `where` of `Even`; nothing known rules out `n` == 1\n",
    starter: `prop even(n) = n == 0 || (n > 0 && odd(n - 1));
prop odd(n) = n > 0 && even(n - 1);

type Even = u64 where even(self);

impl Even {
	/// \`n\`, if counting up to it lands on even, one flip per step.
	fn of(n: u64) -> Option<Even> {
		let k: u64 = 0;
		let landed = true;
		fact inside = k <= n;
		while k < n {
			k += 1;
			landed = !landed;
		}
		if landed {
			return Option::Some(Even(n));
		}
		Option::None()
	}
}

fn main() {
	print("{Even::of(10) is Some} {Even::of(7) is Some}\\n");
}
`,
    solution: `prop even(n) = n == 0 || (n > 0 && odd(n - 1));
prop odd(n) = n > 0 && even(n - 1);

type Even = u64 where even(self);

impl Even {
	/// \`n\`, if counting up to it lands on even, one flip per step.
	fn of(n: u64) -> Option<Even> {
		let k: u64 = 0;
		let landed = true;
		fact inside = k <= n;
		fact parity = (landed => even(k)) && (!landed => odd(k));
		while k < n {
			k += 1;
			landed = !landed;
		}
		if landed {
			return Option::Some(Even(n));
		}
		Option::None()
	}
}

fn main() {
	print("{Even::of(10) is Some} {Even::of(7) is Some}\\n");
}
`,
  },
  {
    id: "esoteric-lemma",
    title: "A lemma that costs nothing",
    topic: "Proofs",
    minutes: "4 min",
    introduction: "`Square` is any perfect square: `is_square(n)` means some number climbing from 0 squares to `n`. `Square::of` finds a root by Newton's method and checks that it squares back. That shows `square_from(n, r)`, a root found at `r`, but the type wants a climb from 0. `found(r, n)` is a lemma: a function that only proves, recursing down from `r` to 0, and it is erased, so calling it costs nothing when the program runs.",
    goal: "Run the starter to see what `of` cannot prove, then call the lemma that bridges `r` to 0.",
    expected: {"output": "16 true false\n", "result": "()"},
    hints: ["`found` needs `r * r <= n && square_from(n, r)`, which the check above it established.", "Add `found(r, n);` just before `Option::Some(Square(n))`."],
    takeaway: "A lemma turns a fact the code can check into the fact the type is defined by. Its recursion is a proof by induction, and none of it reaches the executable.",
    refusal: "main.evg:40:16: cannot prove the `where` of `Square`; nothing known rules out `n` == 1\n",
    starter: `/// Some number from \`r\` up squares to \`n\`: the search for a root climbs while the square is below.
prop square_from(n, r) = r * r == n || (r * r < n && square_from(n, r + 1));
/// \`n\` is a perfect square: some whole number squares to it.
prop is_square(n) = square_from(n, 0);

/// Any perfect square. A literal is judged by the compiler climbing to its root; a number met at
/// run time is checked by Newton's root and \`found\`, which costs nothing when it runs.
type Square = u64 where is_square(self);

/// A root found at \`r\` is a root found climbing from 0: every rung below \`r\` squares below \`n\`.
fn found(r: u64, n: u64) where r * r <= n && square_from(n, r) ensures square_from(n, 0) {
	if r == 0 {
		return;
	}
	found(r - 1, n);
}

/// The whole square root of \`n\`, by Newton's steps down from \`n\`.
fn newton_root(n: u64) -> u64 {
	if n < 2 {
		return n;
	}
	let r = n;
	let next = (r + n / r) / 2;
	while next < r && next > 0 {
		r = next;
		next = (r + n / r) / 2;
	}
	r
}

impl Square {
	/// \`n\`, if its root squares back to it.
	fn of(n: u64) -> Option<Square> {
		let r = newton_root(n);
		let square = r.checked_mul(r);
		if square is None || (square as Some) != n {
			return Option::None();
		}
		Option::Some(Square(n))
	}
}

fn main() {
	let sixteen: Square = 16;
	print("{sixteen.into_u64()} {Square::of(1000000) is Some} {Square::of(1000001) is Some}\\n");
}
`,
    solution: `/// Some number from \`r\` up squares to \`n\`: the search for a root climbs while the square is below.
prop square_from(n, r) = r * r == n || (r * r < n && square_from(n, r + 1));
/// \`n\` is a perfect square: some whole number squares to it.
prop is_square(n) = square_from(n, 0);

/// Any perfect square. A literal is judged by the compiler climbing to its root; a number met at
/// run time is checked by Newton's root and \`found\`, which costs nothing when it runs.
type Square = u64 where is_square(self);

/// A root found at \`r\` is a root found climbing from 0: every rung below \`r\` squares below \`n\`.
fn found(r: u64, n: u64) where r * r <= n && square_from(n, r) ensures square_from(n, 0) {
	if r == 0 {
		return;
	}
	found(r - 1, n);
}

/// The whole square root of \`n\`, by Newton's steps down from \`n\`.
fn newton_root(n: u64) -> u64 {
	if n < 2 {
		return n;
	}
	let r = n;
	let next = (r + n / r) / 2;
	while next < r && next > 0 {
		r = next;
		next = (r + n / r) / 2;
	}
	r
}

impl Square {
	/// \`n\`, if its root squares back to it.
	fn of(n: u64) -> Option<Square> {
		let r = newton_root(n);
		let square = r.checked_mul(r);
		if square is None || (square as Some) != n {
			return Option::None();
		}
		found(r, n);
		Option::Some(Square(n))
	}
}

fn main() {
	let sixteen: Square = 16;
	print("{sixteen.into_u64()} {Square::of(1000000) is Some} {Square::of(1000001) is Some}\\n");
}
`,
  },
  {
    id: "esoteric-root",
    title: "A square that knows its root",
    topic: "Refinements",
    minutes: "3 min",
    introduction: "`SquareOf<Other: three>` is a number that is the square of the value in `three`, a variable the program names when it runs. The parameter is `ideal`: it lives only in the type, and `root(n, of)` reads the root back off it, proving `result * result == of`. A literal is judged with the variable's known value.",
    goal: "10 is not the square of 3. Make `nine` one, and both roots print.",
    expected: {"output": "9 has root 3\n169 has root 13\n", "result": "()"},
    hints: ["The refusal shows the value it judged with: `three` == 3.", "Write `let nine: SquareOf<Other: three> = 9;`."],
    takeaway: "A type can mention a run-time value without storing it. The second square is built from `checked_mul`, whose answer is the honest boundary: 13 × 13 fits, so the `Some` holds a proven square.",
    refusal: "main.evg:11:37: cannot prove the `where` of `SquareOf<Other: three>`; it is false here: `three` == 3\n",
    starter: `/// A number that is the square of \`Other\`, a value the program names when it runs.
type SquareOf<Other: ideal u64> = u64 where self == Other * Other;

/// The root of a square of \`n\`, read off its type.
fn root(n: u64, of: SquareOf<Other: n>) -> u64 ensures result * result == of.into_u64() {
	n
}

fn main() {
	let three: u64 = 3;
	let nine: SquareOf<Other: three> = 10;
	print("{nine.into_u64()} has root {root(three, nine)}\\n");
	let thirteen: u64 = 13;
	let product = thirteen.checked_mul(thirteen);
	if product is Some {
		let squared = SquareOf<Other: thirteen>(product as Some);
		print("{squared.into_u64()} has root {root(thirteen, squared)}\\n");
	}
}
`,
    solution: `/// A number that is the square of \`Other\`, a value the program names when it runs.
type SquareOf<Other: ideal u64> = u64 where self == Other * Other;

/// The root of a square of \`n\`, read off its type.
fn root(n: u64, of: SquareOf<Other: n>) -> u64 ensures result * result == of.into_u64() {
	n
}

fn main() {
	let three: u64 = 3;
	let nine: SquareOf<Other: three> = 9;
	print("{nine.into_u64()} has root {root(three, nine)}\\n");
	let thirteen: u64 = 13;
	let product = thirteen.checked_mul(thirteen);
	if product is Some {
		let squared = SquareOf<Other: thirteen>(product as Some);
		print("{squared.into_u64()} has root {root(thirteen, squared)}\\n");
	}
}
`,
  },
  {
    id: "esoteric-euclid",
    title: "Euclid, with no hints",
    topic: "Proofs",
    minutes: "3 min",
    introduction: "`Triple` holds three sides with `a² + b² == c²`. A literal is judged by arithmetic. `euclid(m, n)` builds `m² - n²`, `2mn` and `m² + n²`, and the solver proves the fact by multiplying out `(m² - n²)² + (2mn)²` into `(m² + n²)²` on its own. The `Option` is only for sides that would not fit in a `u64`.",
    goal: "3, 4 and 6 is no right triangle. Fix the written triple.",
    expected: {"output": "3² + 4² = 5²\n21² + 20² = 29²\n", "result": "()"},
    hints: ["9 + 16 is 25, not 36.", "Write `Triple { a: 3, b: 4, c: 5 }`."],
    takeaway: "The prover handles polynomial identities like this one with no hints. A wrong triangle cannot be written, and a right one comes from Euclid's formula proven once for every `m` and `n`.",
    refusal: "main.evg:31:21: cannot prove the fact `right` of `Triple`; it is false here\n",
    starter: `/// Three sides of a right triangle with whole lengths.
type Triple = struct {
	a: u64;
	b: u64;
	c: u64;
} where {
	fact right = self.a * self.a + self.b * self.b == self.c * self.c;
};

impl Triple {
	/// Euclid's triple of \`m\` and \`n\`: \`m² - n²\`, \`2mn\` and \`m² + n²\`. The proof is the solver
	/// multiplying out \`(m² - n²)² + (2mn)²\` into \`(m² + n²)²\`, four factors deep.
	fn euclid(m: u64, n: u64) -> Option<Triple> {
		let mm = m.checked_mul(m);
		let nn = n.checked_mul(n);
		let mn = m.checked_mul(n);
		if mm is None || nn is None || mn is None {
			return Option::None();
		}
		let big = mm as Some;
		let small = nn as Some;
		let cross = mn as Some;
		if small >= big || big > u64::MAX - small || cross > u64::MAX / 2 {
			return Option::None();
		}
		Option::Some(Triple { a: big - small, b: 2 * cross, c: big + small })
	}
}

fn main() {
	let plain = Triple { a: 3, b: 4, c: 6 };
	print("{plain.a}² + {plain.b}² = {plain.c}²\\n");
	let found = Triple::euclid(5, 2);
	if found is Some {
		let sides = found as Some;
		print("{sides.a}² + {sides.b}² = {sides.c}²\\n");
	}
}
`,
    solution: `/// Three sides of a right triangle with whole lengths.
type Triple = struct {
	a: u64;
	b: u64;
	c: u64;
} where {
	fact right = self.a * self.a + self.b * self.b == self.c * self.c;
};

impl Triple {
	/// Euclid's triple of \`m\` and \`n\`: \`m² - n²\`, \`2mn\` and \`m² + n²\`. The proof is the solver
	/// multiplying out \`(m² - n²)² + (2mn)²\` into \`(m² + n²)²\`, four factors deep.
	fn euclid(m: u64, n: u64) -> Option<Triple> {
		let mm = m.checked_mul(m);
		let nn = n.checked_mul(n);
		let mn = m.checked_mul(n);
		if mm is None || nn is None || mn is None {
			return Option::None();
		}
		let big = mm as Some;
		let small = nn as Some;
		let cross = mn as Some;
		if small >= big || big > u64::MAX - small || cross > u64::MAX / 2 {
			return Option::None();
		}
		Option::Some(Triple { a: big - small, b: 2 * cross, c: big + small })
	}
}

fn main() {
	let plain = Triple { a: 3, b: 4, c: 5 };
	print("{plain.a}² + {plain.b}² = {plain.c}²\\n");
	let found = Triple::euclid(5, 2);
	if found is Some {
		let sides = found as Some;
		print("{sides.a}² + {sides.b}² = {sides.c}²\\n");
	}
}
`,
  },
  {
    id: "esoteric-collatz",
    title: "Open mathematics, within a budget",
    topic: "Refinements",
    minutes: "2 min",
    introduction: "Whether every Collatz walk reaches 1 is unknown, so no type can promise it. `reaches(n, k)` asks a smaller question: does the walk from `n` reach 1 within `k` steps? Each unfolding takes one step of the walk. The walk from 27 climbs to 9232 and needs 111 steps.",
    goal: "27 does not reach 1 within a hundred steps. Give the type a budget it fits in.",
    expected: {"output": "27\n", "result": "()"},
    hints: ["The refusal says `reaches(27, 100)` is false: the walk is longer than 100.", "Change the `where` to `reaches(self, 1000)`."],
    takeaway: "When the full statement is open mathematics, a type can still state a bounded, checkable one. The compiler walks the 111 steps once, while compiling.",
    refusal: "main.evg:10:28: this literal breaks the `where` of `ReachesOne`: `reaches(27, 100)` is false\n",
    starter: `/// The Collatz walk from \`n\` comes down to 1 within \`k\` steps.
prop reaches(n, k) = n == 1
	|| (k > 0
		&& ((n % 2 == 0 && reaches(n / 2, k - 1)) || (n % 2 == 1 && reaches(3 * n + 1, k - 1))));

/// A number whose Collatz walk comes down to 1 within a hundred steps.
type ReachesOne = u64 where reaches(self, 100);

fn main() {
	let written: ReachesOne = 27;
	print("{written.into_u64()}\\n");
}
`,
    solution: `/// The Collatz walk from \`n\` comes down to 1 within \`k\` steps.
prop reaches(n, k) = n == 1
	|| (k > 0
		&& ((n % 2 == 0 && reaches(n / 2, k - 1)) || (n % 2 == 1 && reaches(3 * n + 1, k - 1))));

/// A number whose Collatz walk comes down to 1 within a thousand steps.
type ReachesOne = u64 where reaches(self, 1000);

fn main() {
	let written: ReachesOne = 27;
	print("{written.into_u64()}\\n");
}
`,
  },
  {
    id: "esoteric-quotient",
    title: "Helping the prover",
    topic: "Reading refusals",
    minutes: "3 min",
    introduction: "Sometimes a refusal is about what the prover knows, not about the program. `halving` divides an even `at` by 2, and `Halving` needs `to * 2 == from`. That is true, but a local holding `at / 2` is not linked to the quotient until something mentions it, so the prover sees an unknown `half` and offers a counterexample.",
    goal: "Read the counterexample, then state the link so the fact follows.",
    expected: {"output": "10 halves to 5\n", "result": "()"},
    hints: ["The counterexample `at == 2` means: with what it knows, the prover cannot tie `half` to 1.", "Add `fact exact = half == at / 2;` after the division. A quotient by a constant is known exactly once mentioned."],
    takeaway: "A `fact` can be a hint as well as a claim: proving it is easy, and once proven it is known. examples/esoteric keeps each of these gaps as a probe, so the day the prover learns the trick, the probe says so.",
    refusal: "main.evg:12:10: cannot prove the fact `halved` of `Halving`; nothing known rules out `at` == 2\n",
    starter: `/// One move of the Collatz map, kept when it halves: \`to\` is half of \`from\`.
type Halving = struct {
	from: u64;
	to: u64;
} where {
	fact halved = self.to * 2 == self.from;
};

/// The halving step from \`at\`, which is even.
fn halving(at: u64) -> Halving where at % 2 == 0 {
	let half = at / 2;
	Halving { from: at, to: half }
}

fn main() {
	let step = halving(10);
	print("{step.from} halves to {step.to}\\n");
}
`,
    solution: `/// One move of the Collatz map, kept when it halves: \`to\` is half of \`from\`.
type Halving = struct {
	from: u64;
	to: u64;
} where {
	fact halved = self.to * 2 == self.from;
};

/// The halving step from \`at\`, which is even.
fn halving(at: u64) -> Halving where at % 2 == 0 {
	let half = at / 2;
	fact exact = half == at / 2;
	Halving { from: at, to: half }
}

fn main() {
	let step = halving(10);
	print("{step.from} halves to {step.to}\\n");
}
`,
  },
  {
    id: "esoteric-beaver",
    title: "The definition is the type",
    topic: "Ideal code",
    minutes: "4 min",
    introduction: "A busy beaver number is the most steps any halting Turing machine of a given size takes. No proposition can range over machines, so `is_busy_beaver` is ideal code: it builds every two-symbol machine of one and two states, 25 and 6561 of them, runs each until it halts or is shown never to halt, and compares. `BusyBeaver(steps)` returns a type whose `where` is that definition, so naming the type runs it.",
    goal: "5 is not a busy beaver number. Name one the definition accepts.",
    expected: {"output": "6\n", "result": "()"},
    hints: ["Some two-state machine halts after 6 steps, later than 5, so 5 falls short.", "Write `let six = BusyBeaver(6) { steps: 6 };` and print `six.steps`."],
    takeaway: "The compiler derived BB(2) = 6 by running machines, and a wrong number does not compile. Past two states the deciders here cannot settle every machine; examples/esoteric carries on to five states and names exactly what it cites.",
    refusal: "main.evg:208:23: this does not meet the `where` of `BusyBeaver`: `is_busy_beaver(5)` is false\n",
    starter: `/// \`steps\` is a busy beaver number: for some number of states, one two-symbol machine of that
/// many states halts from a blank tape after exactly \`steps\` steps, and none halts later. A
/// proposition cannot range over machines, so this is ideal code, and only running every machine
/// can check it. Past two states the deciders below cannot settle every machine, so this lesson
/// stops there; examples/esoteric/busy_beaver.evg carries on, citing what it cannot run.
ideal fn is_busy_beaver(steps: Integer) -> Boolean {
	for states in 1..3 {
		if !none_halt_later(states, steps) {
			return false;
		}
		if some_halt_after(states, steps) {
			return true;
		}
	}
	fail("past two states this lesson settles nothing")
}

/// A busy beaver number. Naming the type runs \`is_busy_beaver\` on its steps, so only a number
/// that meets the definition names one.
ideal fn BusyBeaver(steps: Integer) -> type where is_busy_beaver(steps) {
	struct {
		steps: u64;
	} where {
		fact counted = self.steps == steps;
	}
}

/// Whether a halting entry can be reached from state 0 at all, whatever the tape holds.
ideal fn may_halt(table: list(Integer)) -> Boolean {
	let seen: list(Integer) = [0];
	let at = 0;
	while at < seen.len() {
		let state = seen[at];
		at += 1;
		for symbol in 0..2 {
			let next = table[state * 2 + symbol] % 10 - 1;
			if next < 0 {
				return true;
			}
			let fresh = true;
			for k in 0..seen.len() {
				if seen[k] == next {
					fresh = false;
				}
			}
			if fresh {
				seen = seen ++ [next];
			}
		}
	}
	false
}

ideal fn lowest(trail: list(Integer), from: Integer) -> Integer {
	let least = trail[from];
	for i in from..trail.len() {
		if trail[i] < least {
			least = trail[i];
		}
	}
	least
}

ideal fn highest(trail: list(Integer), from: Integer) -> Integer {
	let most = trail[from];
	for i in from..trail.len() {
		if trail[i] > most {
			most = trail[i];
		}
	}
	most
}

/// The steps \`table\` takes to halt, or -1 once it is shown to run forever: no halting entry is
/// reachable, the whole tape around the head repeats, or the head twice breaks its record on one
/// side in one state with the same cells behind it as far as it has wandered back since (a
/// translated cycler, which repeats that stretch forever). Undecided past \`cap\`, a compile error.
ideal fn halts(table: list(Integer), cap: Integer) -> Integer {
	if !may_halt(table) {
		return -1;
	}
	let left = 0;
	let right = 0;
	let state = 0;
	let count = 0;
	let at = 0;
	let trail: list(Integer) = [0];
	let most = 0;
	let least = 0;
	let rights: list(Integer) = [];
	let lefts: list(Integer) = [];
	let saved_state = 0;
	let saved_left = 0;
	let saved_right = 0;
	let saving = 1;
	while count < cap {
		let entry = table[state * 2 + right % 2];
		count += 1;
		state = entry % 10 - 1;
		if state < 0 {
			return count;
		}
		right = right - right % 2 + entry / 100;
		if (entry / 10) % 10 == 1 {
			left = left * 2 + right % 2;
			right = right / 2;
			at += 1;
		} else {
			right = right * 2 + left % 2;
			left = left / 2;
			at -= 1;
		}
		trail = trail ++ [at];
		if state == saved_state && left == saved_left && right == saved_right {
			return -1;
		}
		if count == saving {
			saved_state = state;
			saved_left = left;
			saved_right = right;
			saving = saving * 2;
		}
		if at > most {
			most = at;
			for k in 0..rights.len() / 3 {
				let window = 1 << (at - lowest(trail, rights[k * 3 + 1]));
				if rights[k * 3] == state && left % window == rights[k * 3 + 2] % window {
					return -1;
				}
			}
			rights = rights ++ [state, count, left];
		}
		if at < least {
			least = at;
			for k in 0..lefts.len() / 3 {
				let window = 1 << (highest(trail, lefts[k * 3 + 1]) - at + 1);
				if lefts[k * 3] == state && right % window == lefts[k * 3 + 2] % window {
					return -1;
				}
			}
			lefts = lefts ++ [state, count, right];
		}
	}
	fail(
		"the machine {written(table)} neither halts nor is shown to run forever within {cap} steps"
	)
}

/// A table as text, its entries apart.
ideal fn written(table: list(Integer)) -> list(Byte) {
	let text = "[{table[0]}";
	for i in 1..table.len() {
		text = text ++ ", {table[i]}";
	}
	text ++ "]"
}

/// The machine numbered \`number\` among all of \`states\` states: each entry is one of \`4 * states\`
/// moves or a halt, and every halt is the same halt.
ideal fn machine(states: Integer, number: Integer) -> list(Integer) {
	let choices = 4 * states + 1;
	let rest = number;
	let table: list(Integer) = [];
	for i in 0..2 * states {
		let choice = rest % choices;
		rest = rest / choices;
		if choice == 0 {
			table = table ++ [110];
		} else {
			let move = choice - 1;
			table = table ++ [(move % 2) * 100 + ((move / 2) % 2) * 10 + move / 4 + 1];
		}
	}
	table
}

/// How many machines of \`states\` states there are.
ideal fn machines(states: Integer) -> Integer {
	let count = 1;
	for i in 0..2 * states {
		count = count * (4 * states + 1);
	}
	count
}

/// Whether some machine of \`states\` states halts after exactly \`steps\` steps, by running every one.
ideal fn some_halt_after(states: Integer, steps: Integer) -> Boolean {
	for number in 0..machines(states) {
		if halts(machine(states, number), steps + 100) == steps {
			return true;
		}
	}
	false
}

/// Whether no machine of \`states\` states halts later than \`steps\` steps, by running every one
/// until it halts or is shown to run forever.
ideal fn none_halt_later(states: Integer, steps: Integer) -> Boolean {
	for number in 0..machines(states) {
		if halts(machine(states, number), steps + 100) > steps {
			return false;
		}
	}
	true
}

fn main() {
	let five = BusyBeaver(5) { steps: 5 };
	print("{five.steps}\\n");
}
`,
    solution: `/// \`steps\` is a busy beaver number: for some number of states, one two-symbol machine of that
/// many states halts from a blank tape after exactly \`steps\` steps, and none halts later. A
/// proposition cannot range over machines, so this is ideal code, and only running every machine
/// can check it. Past two states the deciders below cannot settle every machine, so this lesson
/// stops there; examples/esoteric/busy_beaver.evg carries on, citing what it cannot run.
ideal fn is_busy_beaver(steps: Integer) -> Boolean {
	for states in 1..3 {
		if !none_halt_later(states, steps) {
			return false;
		}
		if some_halt_after(states, steps) {
			return true;
		}
	}
	fail("past two states this lesson settles nothing")
}

/// A busy beaver number. Naming the type runs \`is_busy_beaver\` on its steps, so only a number
/// that meets the definition names one.
ideal fn BusyBeaver(steps: Integer) -> type where is_busy_beaver(steps) {
	struct {
		steps: u64;
	} where {
		fact counted = self.steps == steps;
	}
}

/// Whether a halting entry can be reached from state 0 at all, whatever the tape holds.
ideal fn may_halt(table: list(Integer)) -> Boolean {
	let seen: list(Integer) = [0];
	let at = 0;
	while at < seen.len() {
		let state = seen[at];
		at += 1;
		for symbol in 0..2 {
			let next = table[state * 2 + symbol] % 10 - 1;
			if next < 0 {
				return true;
			}
			let fresh = true;
			for k in 0..seen.len() {
				if seen[k] == next {
					fresh = false;
				}
			}
			if fresh {
				seen = seen ++ [next];
			}
		}
	}
	false
}

ideal fn lowest(trail: list(Integer), from: Integer) -> Integer {
	let least = trail[from];
	for i in from..trail.len() {
		if trail[i] < least {
			least = trail[i];
		}
	}
	least
}

ideal fn highest(trail: list(Integer), from: Integer) -> Integer {
	let most = trail[from];
	for i in from..trail.len() {
		if trail[i] > most {
			most = trail[i];
		}
	}
	most
}

/// The steps \`table\` takes to halt, or -1 once it is shown to run forever: no halting entry is
/// reachable, the whole tape around the head repeats, or the head twice breaks its record on one
/// side in one state with the same cells behind it as far as it has wandered back since (a
/// translated cycler, which repeats that stretch forever). Undecided past \`cap\`, a compile error.
ideal fn halts(table: list(Integer), cap: Integer) -> Integer {
	if !may_halt(table) {
		return -1;
	}
	let left = 0;
	let right = 0;
	let state = 0;
	let count = 0;
	let at = 0;
	let trail: list(Integer) = [0];
	let most = 0;
	let least = 0;
	let rights: list(Integer) = [];
	let lefts: list(Integer) = [];
	let saved_state = 0;
	let saved_left = 0;
	let saved_right = 0;
	let saving = 1;
	while count < cap {
		let entry = table[state * 2 + right % 2];
		count += 1;
		state = entry % 10 - 1;
		if state < 0 {
			return count;
		}
		right = right - right % 2 + entry / 100;
		if (entry / 10) % 10 == 1 {
			left = left * 2 + right % 2;
			right = right / 2;
			at += 1;
		} else {
			right = right * 2 + left % 2;
			left = left / 2;
			at -= 1;
		}
		trail = trail ++ [at];
		if state == saved_state && left == saved_left && right == saved_right {
			return -1;
		}
		if count == saving {
			saved_state = state;
			saved_left = left;
			saved_right = right;
			saving = saving * 2;
		}
		if at > most {
			most = at;
			for k in 0..rights.len() / 3 {
				let window = 1 << (at - lowest(trail, rights[k * 3 + 1]));
				if rights[k * 3] == state && left % window == rights[k * 3 + 2] % window {
					return -1;
				}
			}
			rights = rights ++ [state, count, left];
		}
		if at < least {
			least = at;
			for k in 0..lefts.len() / 3 {
				let window = 1 << (highest(trail, lefts[k * 3 + 1]) - at + 1);
				if lefts[k * 3] == state && right % window == lefts[k * 3 + 2] % window {
					return -1;
				}
			}
			lefts = lefts ++ [state, count, right];
		}
	}
	fail(
		"the machine {written(table)} neither halts nor is shown to run forever within {cap} steps"
	)
}

/// A table as text, its entries apart.
ideal fn written(table: list(Integer)) -> list(Byte) {
	let text = "[{table[0]}";
	for i in 1..table.len() {
		text = text ++ ", {table[i]}";
	}
	text ++ "]"
}

/// The machine numbered \`number\` among all of \`states\` states: each entry is one of \`4 * states\`
/// moves or a halt, and every halt is the same halt.
ideal fn machine(states: Integer, number: Integer) -> list(Integer) {
	let choices = 4 * states + 1;
	let rest = number;
	let table: list(Integer) = [];
	for i in 0..2 * states {
		let choice = rest % choices;
		rest = rest / choices;
		if choice == 0 {
			table = table ++ [110];
		} else {
			let move = choice - 1;
			table = table ++ [(move % 2) * 100 + ((move / 2) % 2) * 10 + move / 4 + 1];
		}
	}
	table
}

/// How many machines of \`states\` states there are.
ideal fn machines(states: Integer) -> Integer {
	let count = 1;
	for i in 0..2 * states {
		count = count * (4 * states + 1);
	}
	count
}

/// Whether some machine of \`states\` states halts after exactly \`steps\` steps, by running every one.
ideal fn some_halt_after(states: Integer, steps: Integer) -> Boolean {
	for number in 0..machines(states) {
		if halts(machine(states, number), steps + 100) == steps {
			return true;
		}
	}
	false
}

/// Whether no machine of \`states\` states halts later than \`steps\` steps, by running every one
/// until it halts or is shown to run forever.
ideal fn none_halt_later(states: Integer, steps: Integer) -> Boolean {
	for number in 0..machines(states) {
		if halts(machine(states, number), steps + 100) > steps {
			return false;
		}
	}
	true
}

fn main() {
	let six = BusyBeaver(6) { steps: 6 };
	print("{six.steps}\\n");
}
`,
  },
];

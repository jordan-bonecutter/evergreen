export const examples = {
  hello: `fn main() {
	print("Hello, Evergreen!\\n");
}
`,
  nonzero: `type NonZero = usize where self != 0;

impl NonZero {
	fn new(x: usize) -> Self
		where x != 0
	{
		NonZero(x)
	}
}

fn main() {
	let my_nonzero = NonZero::new(10);
	print("{my_nonzero.into_usize()}\\n");
}
`,
  error: `fn increment(n: usize) -> usize
	where n < usize::MAX
	ensures result == n + 1
{
	n + 1
}

fn main() {
	print("{increment(usize::MAX)}\\n");
}
`,
  vec: `fn main() {
	let numbers = Vec<usize>::new();
	numbers.push(20);
	numbers.push(22);
	print("{numbers[0] + numbers[1]}\\n");
}
`,
  result: `fn halve(n: usize) -> Result<usize, ()>
	ensures result is Ok => (result as Ok) == n / 2
{
	if n % 2 == 0 { Result::Ok(n / 2) } else { Result::Err(()) }
}

fn main() {
	let outcome = halve(84);
	if outcome is Err {
		print("odd input\\n");
		return;
	}
	print("{outcome as Ok}\\n");
}
`,
  utf8: `use std::utf8::view::Utf8View;

fn main() -> Result<(), String> {
	let checked = Utf8View::validate("héllo → wörld ✓");
	if checked is Err {
		return Result::Err("invalid");
	}
	let text = checked as Ok;
	print("{text} has {text.len} bytes\\n");
	Result::Ok(())
}
`,
  prime: `/// No number from 2 to \`d\` divides \`n\`.
prop coprime_below(n, d) = d < 2 || (n % d != 0 && coprime_below(n, d - 1));

/// A prime of any size: no number from 2 up to one below it divides it. A proposition divides only
/// by a constant, so this holds only of a literal, which the compiler judges by unfolding.
type Prime = u64 where self >= 2 && coprime_below(self, self - 1);

impl Prime {
	method below() -> u64 {
		self.into_u64() - 1
	}
}

/// \`d\` does not divide \`n\`: \`n\` is \`quotient\` whole \`d\`s and a \`rest\` between 1 and \`d - 1\`.
type Indivisible = struct {
	n: u64;
	d: u64;
	quotient: u64;
	rest: u64;
} where {
	fact leaves = self.n == self.quotient * self.d + self.rest
		&& 0 < self.rest
		&& self.rest < self.d;
};

impl Indivisible {
	fn of(n: u64, d: u64) -> Option<Indivisible>
		ensures result is Some => (result as Some).n == n && (result as Some).d == d
		where d != 0
	{
		let quotient = n / d;
		let rest = n - quotient * d;
		if rest == 0 {
			return Option::None();
		}
		Option::Some(Indivisible { n: n, d: d, quotient: quotient, rest: rest })
	}
}

/// A prime of any size carrying its proof: for each \`d\` from 2 while \`d * d\` is at most the value,
/// the \`Indivisible\` that shows \`d\` leaves it a remainder. A divisor past the square root would
/// pair with one below it, so these are all the trials there are.
type CertifiedPrime = struct {
	value: u64;
	bound: u64;
	trials: Vec<Indivisible>;
} where {
	fact big = self.value >= 2;
	fact tried = forall(i: Integer) where 0 <= i && i < self.trials.len {
		self.trials[i].n == self.value && self.trials[i].d == i + 2
	};
	fact counted = self.bound == self.trials.len + 2;
	fact enough = self.bound * self.bound > self.value;
};

impl CertifiedPrime {
	fn of(value: u64) -> Option<CertifiedPrime> {
		if value < 2 {
			return Option::None();
		}
		let trials = Vec<Indivisible>::new();
		let d: u64 = 2;
		fact counted = d == trials.len + 2;
		fact tried = forall(i: Integer) where 0 <= i && i < trials.len {
			trials[i].n == value && trials[i].d == i + 2
		};
		while true {
			let quotient = value / d;
			if d > quotient {
				fact past = d * (d - quotient - 1) >= 0;
				return Option::Some(CertifiedPrime { value: value, bound: d, trials: trials });
			}
			let trial = Indivisible::of(value, d);
			if trial is None || d == u64::MAX {
				return Option::None();
			}
			trials.push(trial as Some);
			d += 1;
		}
		Option::None()
	}
}

fn main() {
	let written: Prime = 97;
	print("{written.into_u64()} is prime, judged while compiling\\n");
	let big = CertifiedPrime::of(1000000007);
	if big is Some {
		let certified = big as Some;
		print("{certified.value} is prime by {certified.trials.len} witnesses\\n");
	}
	print("1000000008 certified: {CertifiedPrime::of(1000000008) is Some}\\n");
}
`,
  square: `/// Some number from \`r\` up squares to \`n\`: the search for a root climbs while the square is below.
prop square_from(n, r) = r * r == n || (r * r < n && square_from(n, r + 1));
/// \`n\` is a perfect square: some whole number squares to it.
prop is_square(n) = square_from(n, 0);

/// Any perfect square: some whole number squares to it, said with no root in sight.
type Square = u64 where is_square(self);

/// A number that is the square of \`Other\`, a value the program names when it runs.
type SquareOf<Other: ideal u64> = u64 where self == Other * Other;

/// The root of a square of \`n\`, read off its type.
fn root(n: u64, of: SquareOf<Other: n>) -> u64 ensures result * result == of.into_u64() {
	n
}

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

	/// The square of \`k\`, forgetting \`k\`: the root its type names is the one \`is_square\` wants.
	fn forgotten(k: u64, of: SquareOf<Other: k>) -> Square {
		let n = of.into_u64();
		found(k, n);
		Square(n)
	}
}

fn main() {
	let sixteen: Square = 16;
	let three: u64 = 3;
	let nine: SquareOf<Other: three> = 9;
	print("{sixteen.into_u64()}, and {nine.into_u64()} has root {root(three, nine)}\\n");
	let any = Square::forgotten(three, nine);
	print(
		"{any.into_u64()} with its root forgotten; 1000000 by Newton: {Square::of(1000000) is Some}\\n"
	);
}
`,
  multiple: `/// A multiple of \`D\`, its fact a proposition written inside the ideal fn, so each \`D\` makes its own.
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
  even: `prop even(n) = n == 0 || (n > 0 && odd(n - 1));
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
  collatz: `/// The Collatz walk from \`n\` comes down to 1 within \`k\` steps.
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
  perfect: `/// The sum of the divisors of \`n\` below \`n\`, pairing each divisor below the square root with its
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
  rising: `/// Five bytes that never go down, written as a literal: the compiler judges the \`forall\` on the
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
  beaver: `/// \`steps\` is a busy beaver number: for some number of states, one two-symbol machine of that
/// many states halts from a blank tape after exactly \`steps\` steps, and none halts later. A
/// proposition cannot range over machines, so this is ideal code, and only running every machine
/// can check it. Past two states the deciders below cannot settle every machine, so this program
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
	fail("past two states this program settles nothing")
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
};

// What the compiler says of the examples written to be refused; web/check.sh holds it to this.
export const refusals = {
  error: "main.evg:9:19: cannot prove `n < usize::MAX` for `increment`; it is false here: `n` == 4294967295\n",
};

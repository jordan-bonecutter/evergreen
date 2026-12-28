// The showcase: short programs, each compiled and run by web/check.sh, with the refusals and std
// excerpts it shows held to the compiler's words and the library's text.
export const exhibits = [
  {
    id: "vec",
    title: "Indexing with no bounds check",
    prose: "`values[i]` compiles only where `i < values.len` is proven: by a loop's range, by a `where`, or by a `fact`. Once proven, the read is a plain load. Rust checks every `v[i]` at run time and panics, or skips the check inside `unsafe { get_unchecked(i) }` and leaves the proof to you. When a proof is missing, the refusal names what the prover could not rule out.",
    expected: {"output": "12 5\n", "result": "()"},
    source: `/// The sum of \`values\`: the loop's bound proves every \`values[i]\` is inside.
fn total(values: &Vec<u64>) -> u64 {
	let sum: u64 = 0;
	for i in 0..values.len {
		sum += values[i];
	}
	sum
}

/// The item at \`at\`, where the caller has proven it is there.
fn at(values: &Vec<u64>, at: usize) -> u64 where at < values.len {
	values[at]
}

fn main() {
	let values = Vec<u64>::new();
	values.push(3);
	values.push(4);
	values.push(5);
	fact three = values.len == 3;
	print("{total(&values)} {at(&values, 2)}\\n");
}
`,
    change: "Take the `where` off `at`",
    broken: `/// The sum of \`values\`: the loop's bound proves every \`values[i]\` is inside.
fn total(values: &Vec<u64>) -> u64 {
	let sum: u64 = 0;
	for i in 0..values.len {
		sum += values[i];
	}
	sum
}

/// The item at \`at\`, where the caller has proven it is there.
fn at(values: &Vec<u64>, at: usize) -> u64 {
	values[at]
}

fn main() {
	let values = Vec<u64>::new();
	values.push(3);
	values.push(4);
	values.push(5);
	fact three = values.len == 3;
	print("{total(&values)} {at(&values, 2)}\\n");
}
`,
    refusal: "main.evg:12:8: cannot prove `at < self.len` for `[]`; nothing known rules out `values.len` == 0 and `at` == 0\n",
  },
  {
    id: "rc",
    title: "Rc with no unsafe",
    prose: "std's `Rc` is about sixty lines of ordinary Evergreen with no `trustme`. Its count is a fact, `count_is_accurate`, and every `clone` and `drop` proves it again inside an `update`. Rust's `Rc` is built from raw pointers and `unsafe` blocks that its compiler takes on trust.",
    expected: {"output": "shared and shared are one value: true\n", "result": "()"},
    source: `use std::rc::Rc;

fn main() {
	let first = Rc<String>::new("shared" as String);
	let second = first.clone();
	print("{first.get()} and {second.get()} are one value: {first.same(&second)}\\n");
}
`,
    library: { path: "std/rc.evg", excerpt: `ideal fn Rc(T: type) -> type {
	struct {
		payload: shared(Counted(T));
	} where {
		fact count_is_accurate = self.payload.count == share_count(self.payload);
	}` },
  },
  {
    id: "vtable",
    title: "Dynamic traits as library code",
    prose: "A `Vec<Forgotten(Shape)>` holds circles and squares, each calling through its own table. The tables are built by ideal code in std, not by the compiler, while Rust builds `dyn Trait` into its compiler. Witness types make `a.vtable.area(b.t)` a compile error. One `trustme` remains, `forgotten` in `std/ideal/dynamic.evg`, and its doc comment names the proof that will retire it.",
    expected: {"output": "12\n25\n", "result": "()"},
    source: `use std::ideal::dynamic::dynamic;
use std::ideal::forgotten::Forgotten;

trait Shape {
	method& area() -> u64;
}

type Circle = struct {
	radius: u64;
};

impl Shape for Circle {
	method& area() -> u64 {
		3 * self.radius * self.radius
	}
}

type Square = struct {
	side: u64;
};

impl Shape for Square {
	method& area() -> u64 {
		self.side * self.side
	}
}

/// The area of a shape whose type is forgotten, through the table it carries.
fn area(shape: &Forgotten(Shape)) -> u64 {
	shape.vtable.area(shape.t)
}

fn main() {
	let circle = Circle { radius: 2 };
	let square = Square { side: 5 };
	let shapes = Vec<Forgotten(Shape)>::new();
	shapes.push(dynamic(Shape, Circle)::new(&circle).forgotten());
	shapes.push(dynamic(Shape, Square)::new(&square).forgotten());
	for i in 0..shapes.len {
		print("{area(&shapes[i])}\\n");
	}
}
`,
    library: { path: "std/ideal/vtable.evg", excerpt: `ideal fn vtable(t: type, T: type) -> type {
	let ret = StructBuilder::new();
	let slots: list(fn) = [];
	for m in Method::of(t) {
		ret = ret.add_field(m.name, m.replace(t, T));
		if implements(T, t) {
			slots = slots ++ [member_of(T, m.name)];
		}
	}
	ret.build() impl {
		fn new() -> Self {
			from_functions(Self, slots)
		}
	}
}` },
  },
  {
    id: "close",
    title: "A leaked socket is a compile error",
    prose: "A type that implements `Close` has no implicit end, so letting one go out of scope is refused and the `Result` of closing is always handled. In Rust, `Drop` runs implicitly and cannot report failure (`File` drops an error from closing), and `#[must_use]` is a warning, not a rule. std's `File` and `Socket` implement `Close` the same way.",
    expected: {"output": "connected on 7\nclosed\n", "result": "()"},
    source: `/// A connection that must be closed: closing can fail, and the failure is the caller's to handle.
type Socket = struct {
	descriptor: u32;
};

impl Close for Socket {
	type Fault = String;

	method close() -> Result<(), String> {
		if self.descriptor == 0 { Result::Err("closed twice") } else { Result::Ok(()) }
	}
}

fn connect() -> Socket {
	Socket { descriptor: 7 }
}

fn main() -> Result<(), String> {
	let socket = connect();
	print("connected on {socket.descriptor}\\n");
	socket.close()?;
	print("closed\\n");
	Result::Ok(())
}
`,
    change: "Forget `socket.close()?`",
    broken: `/// A connection that must be closed: closing can fail, and the failure is the caller's to handle.
type Socket = struct {
	descriptor: u32;
};

impl Close for Socket {
	type Fault = String;

	method close() -> Result<(), String> {
		if self.descriptor == 0 { Result::Err("closed twice") } else { Result::Ok(()) }
	}
}

fn connect() -> Socket {
	Socket { descriptor: 7 }
}

fn main() -> Result<(), String> {
	let socket = connect();
	print("connected on {socket.descriptor}\\n");
	print("closed\\n");
	Result::Ok(())
}
`,
    refusal: "main.evg:19:22: `socket` is of type `Socket`, which implements `Close`, so it has no implicit end: call `close()` and handle its `Result` before its scope ends, or move it on\n",
  },
  {
    id: "refs",
    title: "One accessor for readers and writers",
    prose: "`&T` is perfect: a function's result is as writable as the arguments its caller passed, so `longest` serves a reader and a writer. Rust writes such functions twice, `get` and `get_mut`, `iter` and `iter_mut`, `as_ref` and `as_mut`, because a signature fixes its mutability.",
    expected: {"output": "9\nevergreen! oak\n", "result": "()"},
    source: `/// The longer of two strings. One function serves readers and writers: the result is as writable
/// as the arguments the caller gave.
fn longest(a: &String, b: &String) -> &String {
	if a.len() >= b.len() { a } else { b }
}

fn main() {
	let x = "evergreen" as String;
	let y = "oak" as String;
	print("{longest(&x, &y).len()}\\n");
	longest(&mut x, &mut y).push_str("!");
	print("{x} {y}\\n");
}
`,
  },
  {
    id: "limit",
    title: "Mathematics in the standard library",
    prose: "std proves that 1/n converges to 0 in five lemmas with no axiom, and a program can lean on that proof in a `where` and an `ensures`. Rust has no way to state a theorem; that takes a separate proof assistant such as Coq or Lean.",
    expected: {"output": "lim 1/n = 0 is proven where this compiles\n", "result": "()"},
    source: `use std::math::ideal::limit::converges;
use std::math::ideal::limit::reciprocal;
use std::math::ideal::limit::reciprocal_vanishes;

/// Any \`s\` that is \`1 / n\` converges to 0: the proof is std's, five lemmas and no axiom.
fn vanishing<S: Call<Integer, Rational>>(s: S) where reciprocal(s) ensures converges(s, 0) {
	reciprocal_vanishes(s);
}

fn main() {
	print("lim 1/n = 0 is proven where this compiles\\n");
}
`,
    library: { path: "std/math/ideal/limit.evg", excerpt: `/// \`1 / n\` converges to 0.
fn reciprocal_vanishes<S: Call<Integer, Rational>>(s: S)
	where reciprocal(s)
	ensures converges(s, 0)
{
	reciprocal_tail(s, k);
	reciprocal_place(s, k, k + 1);
}` },
  },
  {
    id: "multiple",
    title: "A value that cannot exist",
    prose: "`Multiple(3) { value: 7 }` does not compile: the compiler judges the literal against the type's fact. In Rust, a newtype with an invariant checks it at run time, in a constructor that returns a `Result`. Here only `of`, for a number that arrives while the program runs, returns an `Option`, and even its `Some` is proven; `times` needs no check at all.",
    expected: {"output": "12 15 false\n", "result": "()"},
    source: `/// A multiple of \`D\`, its fact a proposition written inside the ideal fn, so each \`D\` makes its own.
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
    change: "Write `Multiple(3) { value: 7 }` instead of 12",
    broken: `/// A multiple of \`D\`, its fact a proposition written inside the ideal fn, so each \`D\` makes its own.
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
    refusal: "main.evg:27:28: cannot prove the fact `divided` of `Multiple(3)`; it is false here\n",
  },
  {
    id: "beaver",
    title: "The definition is the type",
    prose: "`BusyBeaver(6)` compiles because naming the type runs its definition: every two-symbol Turing machine of one and two states, each run until it halts or is shown never to. Rust can run a `const fn` and stop the build with an `assert!`, but that check sits beside the type, not in it. Here no value of `BusyBeaver(5)` can be written anywhere.",
    expected: {"output": "6\n", "result": "()"},
    source: `/// \`steps\` is a busy beaver number: for some number of states, one two-symbol machine of that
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
    change: "Ask for `BusyBeaver(5)`",
    broken: `/// \`steps\` is a busy beaver number: for some number of states, one two-symbol machine of that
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
	let five = BusyBeaver(5) { steps: 5 };
	print("{five.steps}\\n");
}
`,
    refusal: "main.evg:208:23: this does not meet the `where` of `BusyBeaver`: `is_busy_beaver(5)` is false\n",
  },
];

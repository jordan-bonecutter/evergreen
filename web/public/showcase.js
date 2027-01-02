// The showcase: whole programs, each compiled (and run where it can be) by web/check.sh with its
// one-line twin, and the std excerpts held to the library's text.
export const exhibits = [
  {
    id: "vec",
    title: "The fact a Vec keeps, and the update that keeps it",
    intro: "A `Vec` is not trusted to be right: it states what holds of its memory as facts, the compiler proves them after every write, and every caller gets to use them.",
    parts: [
      {
        heading: "The fact",
        prose: "`initialized_up_to_length` says every slot below `len` holds a `T`. Every caller inherits it: `values[i]` needs only `i < values.len`, proven by a loop's range, a `where` or a `fact`, and then the read is a plain load, because the fact already says a `T` is there. Rust checks `v[i]` at run time and panics, or skips the check inside `unsafe { get_unchecked(i) }` and leaves the proof to you.",
        library: [
          {
            path: "std/collections/vec.evg",
            excerpt: `type Vec<T, A: Allocator = Global> = struct {
	capacity: usize;
	len: usize;
	data: Null | owned(array_head(T | shape(T), n: ideal self.capacity));
	alloc: A;
} where {
	fact length_fits = self.len <= self.capacity;
	fact empty_is_null = self.capacity == 0 <=> typeof(self.data) == Null;
	fact initialized_up_to_length = forall(i: Integer) where 0 <= i && i < self.capacity {
		(i < self.len => typeof(self.data[i]) == T)
			&& (needs_drop(T) && self.len <= i => typeof(self.data[i]) != T)
	};
};`,
          },
        ],
        program: {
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
          output: `12 5
`,
          change: "Take the `where` off `at`",
          twin: `/// The sum of \`values\`: the loop's bound proves every \`values[i]\` is inside.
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
          twinRefusal: `main.evg:12:8: cannot prove \`at < self.len\` for \`[]\`; nothing known rules out \`values.len\` == 0 and \`at\` == 0
`,
        },
      },
      {
        heading: "A write that breaks it",
        prose: "The fields are open: any code may write `items.len` or a slot of `items.data`, as Rust's `set_len` lets `unsafe` code do. The fact is proven again after each statement, so raising `len` before the new slot holds a `T` is refused on that line, and the refusal names the fact it broke.",
        program: {
          source: `/// Appends \`value\` in room the vector already has, writing its storage directly.
fn push_within(items: &mut Vec<u64>, value: u64)
	where items.len < items.capacity
	ensures items.len == old(items.len) + 1
{
	items.len += 1;
	items.data[items.len - 1] = value;
}

fn main() {
	let items = Vec<u64>::with_capacity(4);
	push_within(&mut items, 7);
	push_within(&mut items, 8);
	for i in 0..items.len {
		print("{items[i]}\\n");
	}
}
`,
          refusal: `main.evg:6:2: cannot prove the fact \`initialized_up_to_length\` of \`Vec<u64>\`; \`items.len\` was written at main.evg:6:2
`,
        },
      },
      {
        heading: "The update clause",
        prose: "`update items.initialized_up_to_length by { … }` opens a window in which the fact may be false, and at its end the compiler proves it again. It does not prove the whole world afresh: it starts from the fact as it held before and proves the step, one more slot holding a `T` and a `len` one longer. std's own `push` and `pop` are written this way. Rust's `Vec::push` makes the same writes inside `unsafe` and asks you to trust them.",
        program: {
          source: `/// Appends \`value\` in room the vector already has, writing its storage directly.
fn push_within(items: &mut Vec<u64>, value: u64)
	where items.len < items.capacity
	ensures items.len == old(items.len) + 1
{
	update items.initialized_up_to_length by {
		items.len += 1;
		items.data[items.len - 1] = value;
	}
}

fn main() {
	let items = Vec<u64>::with_capacity(4);
	push_within(&mut items, 7);
	push_within(&mut items, 8);
	for i in 0..items.len {
		print("{items[i]}\\n");
	}
}
`,
          output: `7
8
`,
          change: "Take the `update` away",
          twin: `/// Appends \`value\` in room the vector already has, writing its storage directly.
fn push_within(items: &mut Vec<u64>, value: u64)
	where items.len < items.capacity
	ensures items.len == old(items.len) + 1
{
	items.len += 1;
	items.data[items.len - 1] = value;
}

fn main() {
	let items = Vec<u64>::with_capacity(4);
	push_within(&mut items, 7);
	push_within(&mut items, 8);
	for i in 0..items.len {
		print("{items[i]}\\n");
	}
}
`,
          twinRefusal: `main.evg:6:2: cannot prove the fact \`initialized_up_to_length\` of \`Vec<u64>\`; \`items.len\` was written at main.evg:6:2
`,
        },
      },
    ],
  },
  {
    id: "rc",
    title: "Rc, counted honestly with no unsafe",
    intro: "std's `Rc` is a page of ordinary Evergreen with no `trustme`. Rust's `Rc` is built from raw pointers inside `unsafe` blocks that its compiler takes on trust.",
    parts: [
      {
        heading: "The fact",
        prose: "`count_is_accurate` ties the count stored beside the value to `share_count(self.payload)`, the number of handles the compiler sees sharing it. Because the fact holds of every `Rc`, the count can be trusted when the last handle frees the value.",
        library: [
          {
            path: "std/mem/rc.evg",
            excerpt: `type Rc<T> = struct {
	payload: shared(Counted(T));
} where {
	fact count_is_accurate = self.payload.count == share_count(self.payload);
};`,
          },
        ],
        program: {
          source: `use std::mem::rc::Rc;

fn main() {
	let first = Rc<String>::new("shared" as String);
	let second = first.clone();
	print("{first.get()} and {second.get()} are one value: {first.same(&second)}\\n");
}
`,
          output: `shared and shared are one value: true
`,
        },
      },
      {
        heading: "A write that breaks it",
        prose: "Bumping the count by hand is a write the fact covers, so outside an `update` it is refused: for a moment the count says two while one handle exists.",
        program: {
          source: `use std::mem::rc::Rc;

/// Another handle to the same string, counted by hand: the count goes up inside the \`update\`
/// that proves \`count_is_accurate\` again.
fn another(handle: &Rc<String>) -> Rc<String> {
	if handle.payload.count == usize::MAX {
		panic("too many handles");
	}
	handle.payload.count += 1;
	Rc<String> { payload: handle.payload }
}

fn main() {
	let first = Rc<String>::new("shared" as String);
	let second = another(&first);
	print("{second.get()}: {first.same(&second)}\\n");
}
`,
          refusal: `main.evg:9:2: cannot prove the fact \`count_is_accurate\` of \`shared(Counted(String))\`; it is false here
`,
        },
      },
      {
        heading: "Clone and drop: the update clause",
        prose: "Inside `update … by { }` the count goes up and the new handle is made, and at the end the count and the share count agree again. std's `clone` and `drop` are this pair exactly: one adds a handle and a count, the other takes both away, and each proves only its own step.",
        library: [
          {
            path: "std/mem/rc.evg",
            excerpt: `impl<T> Drop for Rc<T> {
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
	/// Another handle to the same value, counted: a clone costs a count, not a copy of the value.
	method& clone() -> Self ensures result.payload == self.payload {
		update self.count_is_accurate by {
			if self.payload.count == usize::MAX {
				panic("an Rc cannot be shared more than {usize::MAX} times");
			}
			self.payload.count += 1;
			Self { payload: self.payload }
		}
	}
}`,
          },
        ],
        program: {
          source: `use std::mem::rc::Rc;

/// Another handle to the same string, counted by hand: the count goes up inside the \`update\`
/// that proves \`count_is_accurate\` again.
fn another(handle: &Rc<String>) -> Rc<String> {
	update handle.count_is_accurate by {
		if handle.payload.count == usize::MAX {
			panic("too many handles");
		}
		handle.payload.count += 1;
		Rc<String> { payload: handle.payload }
	}
}

fn main() {
	let first = Rc<String>::new("shared" as String);
	let second = another(&first);
	print("{second.get()}: {first.same(&second)}\\n");
}
`,
          output: `shared: true
`,
          change: "Take the `update` away",
          twin: `use std::mem::rc::Rc;

/// Another handle to the same string, counted by hand: the count goes up inside the \`update\`
/// that proves \`count_is_accurate\` again.
fn another(handle: &Rc<String>) -> Rc<String> {
	if handle.payload.count == usize::MAX {
		panic("too many handles");
	}
	handle.payload.count += 1;
	Rc<String> { payload: handle.payload }
}

fn main() {
	let first = Rc<String>::new("shared" as String);
	let second = another(&first);
	print("{second.get()}: {first.same(&second)}\\n");
}
`,
          twinRefusal: `main.evg:9:2: cannot prove the fact \`count_is_accurate\` of \`shared(Counted(String))\`; it is false here
`,
        },
      },
    ],
  },
  {
    id: "vtable",
    title: "Types are data: dynamic traits in a page of library code",
    intro: "Evergreen's compile-time layer treats traits, types and functions as ordinary values: a trait's methods are a list you map over, a struct type is built the way you build a value, and what comes out is checked exactly like code you wrote. Dynamic traits are the demonstration. Rust builds `dyn Trait` into its compiler; here it is these two files of std, which anyone could have written.",
    parts: [
      {
        heading: "The whole implementation",
        prose: "`vtable(t, T)` is an `ideal fn` that returns a type. It reflects: `Method::of(t)` is the trait's methods as a list. It maps: each method becomes a field whose signature `m.replace(t, T)` rewrites to take a `T`. It builds: `StructBuilder` makes the struct type from those fields. It attaches an `impl` whose `new` fills the slots with `T`'s own methods. `dynamic(t)` pairs a reference with that table, and its `ideal T` field, which exists only for the proof, keeps the two speaking of the same value. This is the reach of Rust's procedural macros with the type checker still on: no token streams and no separate build step. Nothing here is trusted: there is no `trustme` in either file.",
        library: [
          {
            path: "std/ideal/vtable.evg",
            excerpt: `use std::ideal::argument::Argument;
use std::ideal::fn_builder::FnBuilder;
use std::ideal::method::Method;
use std::ideal::struct_builder::StructBuilder;

/// The table of \`t\`'s members for \`T\`: a field for each, holding \`T\`'s own with the receiver
/// spelled first. \`new\` is a built constructor putting \`T\`'s members, by name, in the fields, each
/// taken as a \`fn(..)\` the way \`as\` takes one, so each \`T\` has its own table as select's glue does; a \`T\` that does not implement
/// \`t\`, such as the type a \`dynamic\` holds, gives the table's type alone.
ideal fn vtable(t: trait, T: type) -> type {
	let ret = StructBuilder::new();
	let names: list(list(Byte)) = [];
	let slots: list(Argument) = [];
	for m in Method::of(t) {
		ret = ret.add_field(m.name, m.replace(t, T));
		if implements(T, t) {
			names = names ++ [m.name];
			slots = slots ++ [Argument::function(member_of(T, m.name))];
		}
	}
	ret.build() impl {
		fn new() -> Self = FnBuilder::new([], Self).construct(Self, names, slots).build();
	}
}`,
          },
          {
            path: "std/ideal/dynamic.evg",
            excerpt: `use std::ideal::vtable::vtable;

/// A value seen only as a \`t\`: its type \`T\` is proof-only, and the reference and the table are
/// both read as that \`T\`, so only this value's table takes this value's reference. Every
/// \`dynamic(t)\` is the same two words, whatever \`T\` each one holds.
ideal fn dynamic(t: trait) -> type {
	struct {
		ideal T: t;
		t: &T;
		vtable: vtable(t, T);
	} impl {
		fn new<Of: t>(of: &Of) -> Self {
			Self { T: Of, t: of, vtable: vtable(t, Of)::new() }
		}
	}
}`,
          },
        ],
      },
      {
        heading: "Using it",
        prose: "A `Vec<dynamic(Shape)>` holds circles and squares, each calling through its own table. Every `dynamic(Shape)` is the same two words whatever it holds, and the proof-only `T` makes a table take only its own value's reference.",
        program: {
          source: `use std::ideal::dynamic::dynamic;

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

/// The area of a shape whose type only its table knows.
fn area(shape: &dynamic(Shape)) -> u64 {
	shape.vtable.area(shape.t)
}

fn main() {
	let circle = Circle { radius: 2 };
	let square = Square { side: 5 };
	let shapes = Vec<dynamic(Shape)>::new();
	shapes.push(dynamic(Shape)::new(&circle));
	shapes.push(dynamic(Shape)::new(&square));
	for i in 0..shapes.len {
		print("{area(&shapes[i])}\\n");
	}
}
`,
          output: `12
25
`,
        },
      },
    ],
  },
  {
    id: "close",
    title: "A leaked socket is a compile error",
    intro: "A type that implements `Close` has no implicit end, so letting one go out of scope is refused and the `Result` of closing is always handled. In Rust, `Drop` runs implicitly and cannot report failure (`File` drops an error from closing), and `#[must_use]` is a warning, not a rule. std's `File` and `Socket` implement `Close` the same way.",
    parts: [
      {
        program: {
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
          output: `connected on 7
closed
`,
          change: "Forget `socket.close()?`",
          twin: `/// A connection that must be closed: closing can fail, and the failure is the caller's to handle.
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
          twinRefusal: `main.evg:19:22: \`socket\` is of type \`Socket\`, which implements \`Close\`, so it has no implicit end: call \`close()\` and handle its \`Result\` before its scope ends, or move it on
`,
        },
      },
    ],
  },
  {
    id: "refs",
    title: "One accessor for readers and writers",
    intro: "`&T` is perfect: a function's result is as writable as the arguments its caller passed, so `longest` serves a reader and a writer. Rust writes such functions twice, `get` and `get_mut`, `iter` and `iter_mut`, `as_ref` and `as_mut`, because a signature fixes its mutability.",
    parts: [
      {
        program: {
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
          output: `9
evergreen! oak
`,
        },
      },
    ],
  },
  {
    id: "mutex",
    title: "A Mutex with no unsafe",
    intro: "std's `Mutex` keeps its data in a `Volatile(T)` and states one fact: the lock word is 0 exactly when no thread holds a consistent view of the data. `lock` and `unlock` are `atomic update`s of that fact, so `get` compiles only where this thread has proven it holds the lock. An unsynchronized access cannot be written at all. Rust's `Mutex` is safe to use too, but inside it, and in every `Send` and `Sync` impl, is `unsafe` code taken on faith. Here the mutex is checked by the same prover as everything else on this page. What is trusted is the three machine operations it stands on, `compare_and_swap`, `atomic_store` and `atomic_load`, each `by {trustme}` with the guarantee it states, and starting a thread.",
    parts: [
      {
        prose: "This program starts a thread, which the page's wasm32 target cannot, so here it is checked for x86_64 Linux and not run.",
        library: [
          {
            path: "std/sync/mutex.evg",
            excerpt: `type Mutex<T> = struct {
	data: Volatile(T);
	word: usize;
} where {
	fact unlocked = self.word == 0 <=> inconsistent(self.data);
};

impl<T> Mutex<T> {
	fn new(value: T) -> Self {
		Self { data: value, word: 0 }
	}

	fn try_lock(mutex: &volatile Self) -> bool ensures result => consistent(mutex.data) {
		Self::take(mutex) == 0
	}

	fn take(mutex: &volatile Self) -> usize ensures result == 0 => consistent(mutex.data) {
		atomic update mutex.unlocked with {
			consistent(mutex.data);
		} by {
			compare_and_swap(&mutex.word, 0, 1)
		}
	}

	fn lock(mutex: &volatile Self) ensures consistent(mutex.data) {
		while !Self::try_lock(mutex) {}
	}

	fn get(mutex: &volatile Self) -> &mut T
		where consistent(mutex.data)
		ensures plane(result) == plane(mutex.data)
	{
		&mut mutex.data as &mut T
	}

	fn unlock(mutex: &volatile Self) where consistent(mutex.data) {
		atomic update mutex.unlocked with {
			inconsistent(mutex.data);
		} by {
			atomic_store(&mutex.word, 0)
		}
	}`,
          },
        ],
        program: {
          source: `use std::sync::mutex::Mutex;
use std::thread::both;

/// Adds \`count\` ones to the shared total, taking the lock for each.
fn count_up(total: &volatile Mutex<u64>, count: u64) {
	for i in 0..count {
		Mutex<u64>::with(total, fn(value: &mut u64) {
			*value += 1;
		});
	}
}

fn main() {
	let shared = Mutex<u64>::new(0);
	let total = &volatile shared;
	both(fn() {
		count_up(total, 1000);
	}, fn() {
		count_up(total, 1000);
	});
	Mutex<u64>::lock(total);
	print("{*Mutex<u64>::get(total)}\\n");
	Mutex<u64>::unlock(total);
}
`,
          output: `2000
`,
          change: "Reach for the data without the lock",
          twin: `use std::sync::mutex::Mutex;
use std::thread::both;

/// Adds \`count\` ones to the shared total, taking the lock for each.
fn count_up(total: &volatile Mutex<u64>, count: u64) {
	for i in 0..count {
		*Mutex<u64>::get(total) += 1;
	}
}

fn main() {
	let shared = Mutex<u64>::new(0);
	let total = &volatile shared;
	both(fn() {
		count_up(total, 1000);
	}, fn() {
		count_up(total, 1000);
	});
	Mutex<u64>::lock(total);
	print("{*Mutex<u64>::get(total)}\\n");
	Mutex<u64>::unlock(total);
}
`,
          twinRefusal: `main.evg:7:19: cannot prove \`consistent(mutex.data)\` for \`get\`; nothing known here implies it
`,
          target: "x86_64-linux",
        },
      },
    ],
  },
  {
    id: "limit",
    title: "Mathematics in the standard library",
    intro: "std proves that 1/n converges to 0 in five lemmas with no axiom, and a program can lean on that proof in a `where` and an `ensures`. Rust has no way to state a theorem; that takes a separate proof assistant such as Coq or Lean.",
    parts: [
      {
        library: [
          {
            path: "std/math/ideal/limit.evg",
            excerpt: `/// \`1 / n\` converges to 0.
fn reciprocal_vanishes<S: Call<Integer, Rational>>(s: S)
	where reciprocal(s)
	ensures converges(s, 0)
{
	reciprocal_tail(s, k);
	reciprocal_place(s, k, k + 1);
}`,
          },
        ],
        program: {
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
          output: `lim 1/n = 0 is proven where this compiles
`,
        },
      },
    ],
  },
  {
    id: "multiple",
    title: "A value that cannot exist",
    intro: "`Multiple(3) { value: 7 }` does not compile: the compiler judges the literal against the type's fact. In Rust, a newtype with an invariant checks it at run time, in a constructor that returns a `Result`. Here only `of`, for a number that arrives while the program runs, returns an `Option`, and even its `Some` is proven; `times` needs no check at all.",
    parts: [
      {
        program: {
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
          output: `12 15 false
`,
          change: "Write `Multiple(3) { value: 7 }` instead of 12",
          twin: `/// A multiple of \`D\`, its fact a proposition written inside the ideal fn, so each \`D\` makes its own.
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
          twinRefusal: `main.evg:27:28: cannot prove the fact \`divided\` of \`Multiple(3)\`; it is false here
`,
        },
      },
    ],
  },
  {
    id: "prime",
    title: "A prime of any size, and a prime with its certificate",
    intro: "`Prime` is defined the way a mathematician would: no number from 2 to one below it divides it. A proposition divides only by constants, so the compiler judges that definition on a literal by unfolding it, and 91 is refused because 7 divides it. A number that arrives at run time cannot be judged that way, so `CertifiedPrime` carries a certificate instead: one `Indivisible` per trial divisor up to the square root, each a struct whose fact shows a nonzero remainder. The compiler checks the certificate's shape, so nothing about primality is taken on a function's word. Rust would return a `bool` from a test and leave the caller to believe it.",
    parts: [
      {
        program: {
          source: `/// No number from 2 to \`d\` divides \`n\`.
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
          output: `97 is prime, judged while compiling
1000000007 is prime by 31621 witnesses
1000000008 certified: false
`,
          change: "Write `let written: Prime = 91;`",
          twin: `/// No number from 2 to \`d\` divides \`n\`.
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
	let written: Prime = 91;
	print("{written.into_u64()} is prime, judged while compiling\\n");
	let big = CertifiedPrime::of(1000000007);
	if big is Some {
		let certified = big as Some;
		print("{certified.value} is prime by {certified.trials.len} witnesses\\n");
	}
	print("1000000008 certified: {CertifiedPrime::of(1000000008) is Some}\\n");
}
`,
          twinRefusal: `main.evg:85:23: this literal breaks the \`where\` of \`Prime\`: \`coprime_below(91, 90)\` is false
`,
        },
      },
    ],
  },
  {
    id: "square",
    title: "A square that knows its root",
    intro: "`SquareOf<Other: three>` is a number that is the square of whatever `three` holds, a value the program names while it runs, and `root(three, nine)` reads the root back off the type. The type names the value `three` held when the square was made. `Square::forgotten` is the honest way out: it gives the root up and keeps only `is_square`, which an erased lemma, `found`, proves from it at no run-time cost. `Square::of` checks a number met at run time by Newton's method, and the same lemma turns the check into the proof. Rust's types cannot mention a run-time value at all.",
    parts: [
      {
        prose: "Write to `three` after the square is made and the old square no longer matches it: the refusal names two `three`s, the one the square was made from and the one there is now.",
        program: {
          source: `/// Some number from \`r\` up squares to \`n\`: the search for a root climbs while the square is below.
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
          output: `16, and 9 has root 3
9 with its root forgotten; 1000000 by Newton: true
`,
          change: "Write `three = 4;` after the square is made",
          twin: `/// Some number from \`r\` up squares to \`n\`: the search for a root climbs while the square is below.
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
	three = 4;
	print("{sixteen.into_u64()}, and {nine.into_u64()} has root {root(three, nine)}\\n");
	let any = Square::forgotten(three, nine);
	print(
		"{any.into_u64()} with its root forgotten; 1000000 by Newton: {Square::of(1000000) is Some}\\n"
	);
}
`,
          twinRefusal: `main.evg:64:75: expected \`SquareOf<Other: three>\`, found \`SquareOf<Other: three>\`: the two name different values, because the one named was replaced or declared again
`,
        },
      },
    ],
  },
  {
    id: "even",
    title: "Proven when it is made",
    intro: "`Even` is defined by two propositions that call each other, with no division in sight. `next` adds 2 and its `ensures` carries the fact through the arithmetic: the compiler unfolds `even(n + 2)` twice, back to `even(n)`, which `self` already holds. What it cannot know on its own is that `n + 2` fits in a `u64`, so the `where` says so, and `zero.next().next()` is proven 4 with nothing checked when it runs.",
    parts: [
      {
        program: {
          source: `prop even(n) = n == 0 || (n > 0 && odd(n - 1));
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
          output: `4
`,
          change: "Take the `where` off `next`",
          twin: `prop even(n) = n == 0 || (n > 0 && odd(n - 1));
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
          twinRefusal: `main.evg:9:3: cannot prove the \`where\` of \`Even\`; the operation at main.evg:9:24 may not fit in \`u64\`, and then nothing is known of its result
`,
        },
      },
    ],
  },
  {
    id: "collatz",
    title: "Open mathematics, within a budget",
    intro: "Whether every Collatz walk reaches 1 is unknown, so no type can promise it. `ReachesOne` asks a question that can be settled: does the walk reach 1 within a thousand steps? Each unfolding of `reaches` is one step of the walk, and the compiler walks it while compiling: from 27 it climbs to 9232 and comes down in 111 steps.",
    parts: [
      {
        program: {
          source: `/// The Collatz walk from \`n\` comes down to 1 within \`k\` steps.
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
          output: `27
`,
          change: "Give the budget a hundred steps",
          twin: `/// The Collatz walk from \`n\` comes down to 1 within \`k\` steps.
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
          twinRefusal: `main.evg:10:28: this literal breaks the \`where\` of \`ReachesOne\`: \`reaches(27, 100)\` is false
`,
        },
      },
    ],
  },
  {
    id: "beaver",
    title: "The definition is the type",
    intro: "`BusyBeaver(6)` compiles because naming the type runs its definition: every two-symbol Turing machine of one and two states, each run until it halts or is shown never to. Rust can run a `const fn` and stop the build with an `assert!`, but that check sits beside the type, not in it. Here no value of `BusyBeaver(5)` can be written anywhere.",
    parts: [
      {
        program: {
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
          output: `6
`,
          change: "Ask for `BusyBeaver(5)`",
          twin: `/// \`steps\` is a busy beaver number: for some number of states, one two-symbol machine of that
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
          twinRefusal: `main.evg:208:23: this does not meet the \`where\` of \`BusyBeaver\`: \`is_busy_beaver(5)\` is false
`,
        },
      },
    ],
  },
];

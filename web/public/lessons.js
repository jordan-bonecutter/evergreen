// Each solution is checked by the real browser compiler in the test suite.
export const lessons = [
  {
    id: "hello",
    title: "Hello, Evergreen",
    topic: "The basics",
    minutes: "1 min",
    introduction: "Every program starts at `main`. `println` from `std::io` writes a line of text, and `use` brings it into scope. A semicolon finishes the statement.",
    goal: "Make the program print Hello, Evergreen! on its own line.",
    expected: {
  "output": "Hello, Evergreen!\n",
  "result": "()"
},
    hints: [
  "Put text inside double quotes.",
  "Replace the empty string with \"Hello, Evergreen!\". Keep the semicolon."
],
    takeaway: "You just compiled Evergreen to WebAssembly and ran it in your browser. main returns unit, written (), when it has no return value.",
    starter: `use std::io::println;

fn main() {
    println("");
}
`,
    solution: `use std::io::println;

fn main() {
    println("Hello, Evergreen!");
}
`
  },
  {
    id: "values",
    title: "Values & expressions",
    topic: "The basics",
    minutes: "2 min",
    introduction: "`let` binds a value, and `: usize` gives it an unsigned machine integer type. The last expression in a function is its return value when it has no semicolon.",
    goal: "Use the two bindings to return 42 from main. Replace the final 0 with an addition.",
    expected: {
  "output": "",
  "result": "42"
},
    hints: [
  "Add base and extra with +.",
  "The final line should be base + extra, without a semicolon. A semicolon would discard the value."
],
    takeaway: "Functions declare their return type with ->. usize is a 64-bit unsigned integer on every Evergreen target.",
    starter: `fn main() -> usize {
    let base: usize = 40;
    let extra: usize = 2;
    0
}
`,
    solution: `fn main() -> usize {
    let base: usize = 40;
    let extra: usize = 2;
    base + extra
}
`
  },
  {
    id: "contracts",
    title: "Promises at the boundary",
    topic: "Contracts",
    minutes: "2 min",
    introduction: "`where` is a precondition: the caller must establish it. `ensures` is a postcondition: the function must establish it. Here, the input bound makes adding one exact instead of potentially overflowing.",
    goal: "Run the starter to see the failed precondition. Then change only the call in main so increment returns 42.",
    expected: {
  "output": "",
  "result": "42"
},
    hints: [
  "usize::MAX is the largest usize, so it cannot satisfy n < usize::MAX.",
  "Call increment(41). Its precondition holds, and its result is 42."
],
    takeaway: "The caller proves where; the implementation proves ensures. A precondition failure stops compilation before any program runs.",
    starter: `fn increment(n: usize) -> usize
    where n < usize::MAX
    ensures result == n + 1
{
    n + 1
}

fn main() -> usize {
    increment(usize::MAX)
}
`,
    solution: `fn increment(n: usize) -> usize
    where n < usize::MAX
    ensures result == n + 1
{
    n + 1
}

fn main() -> usize {
    increment(41)
}
`
  },
  {
    id: "invariants",
    title: "A type with a rule",
    topic: "Invariants",
    minutes: "2 min",
    introduction: "`type NonZero = usize where self != 0;` gives a name and an invariant to a `usize`. Here, `self` is the integer itself. Constructing `NonZero(value)` requires the compiler to prove that the value is nonzero. `as usize` reads the plain integer back out.",
    goal: "Construct a valid `NonZero` with the value 42, then return it as a usize. Keep the invariant intact.",
    expected: {
  "output": "",
  "result": "42"
},
    hints: [
  "The starter constructs `NonZero(0)`, but zero violates `self != 0`.",
  "Change the construction to `NonZero(42)`. The final `answer as usize` already converts it back."
],
    takeaway: "`NonZero` has the representation and arithmetic of `usize`, with the extra rule that its value cannot be zero. Every explicit construction must establish that rule.",
    starter: `type NonZero = usize where self != 0;

fn main() -> usize {
    let answer = NonZero(0);
    answer as usize
}
`,
    solution: `type NonZero = usize where self != 0;

fn main() -> usize {
    let answer = NonZero(42);
    answer as usize
}
`,
    revision: 3
  },
  {
    id: "overflow",
    title: "Machine numbers & ideal integers",
    revision: 2,
    introduction: "A `u8` holds values from 0 to 255. Adding 250 and 10 has the mathematical answer 260, which does not fit. Evergreen allows the machine addition, but its overflow result is unspecified: you cannot rely on it wrapping to 4. The ideal type `integer` represents mathematical integers without machine overflow. `integer::from(value)` gives the mathematical view of a value. An `ideal let` binding exists only for checking, is erased from the executable, and cannot supply a runtime result. A `fact` is a claim the compiler must prove where it is written.",
    goal: "Run the starter: the supplied fact `fits` fails because the mathematical sum exceeds 255. Change only `right` so the sum is exactly 255 and both supplied facts hold.",
    expected: { output: "", result: "255" },
    hints: [
      "The code computes the sum twice: `machine_sum` uses `u8` arithmetic, while `exact_sum` uses ideal `integer` arithmetic. The supplied facts connect them when the sum fits.",
      "There is room for 5 above 250 before reaching `u8::MAX`.",
      "Change `let right: u8 = 10;` to `let right: u8 = 5;`. Keep the ideal binding and both supplied facts."
    ],
    takeaway: "A `fact` is a compile-time check, not a runtime assertion. `integer::from(left) + integer::from(right)` describes the exact mathematical sum. Converting `machine_sum` afterward cannot recover an already overflowing result. Next, see how a runtime check lets you safely use an observed result even when the addition overflows.",
    starter: `fn main() -> u8 {
    let left: u8 = 250;
    let right: u8 = 10;
    let machine_sum: u8 = left + right;

    ideal let exact_sum = integer::from(left) + integer::from(right);

    fact fits = exact_sum <= integer::from(u8::MAX);
    fact agrees = integer::from(machine_sum) == exact_sum;

    machine_sum
}
`,
    solution: `fn main() -> u8 {
    let left: u8 = 250;
    let right: u8 = 5;
    let machine_sum: u8 = left + right;

    ideal let exact_sum = integer::from(left) + integer::from(right);

    fact fits = exact_sum <= integer::from(u8::MAX);
    fact agrees = integer::from(machine_sum) == exact_sum;

    machine_sum
}
`
  },
  {
    id: "observed-overflow",
    title: "Overflow, then inspect",
    revision: 3,
    introduction: "Overflow itself is allowed. Here, `250 + 10` cannot fit in a `u8`, but the result is still a valid `u8`. Store it once in `candidate`. The runtime condition `if candidate < 10` inspects that actual value. Inside its true branch, the compiler can use the condition to establish `accept_small`’s precondition. The other branch handles values that do not qualify. No particular overflow result or wrapping behavior is assumed.",
    goal: "Check at runtime whether `candidate` is safe to pass into `accept_small`. Add an `if` that calls it only when `candidate < 10`; otherwise print the skip message and return 42. Keep the overflowing addition and `accept_small`’s precondition. The starter fails verification until the call is guarded.",
    expected: {
      outputs: ["Accepted: the observed value is below 10.\n", "Skipped: the observed value is 10 or greater.\n"],
      result: "42"
    },
    hints: [
      "`accept_small` requires its argument to be below 10. Test that condition on the stored `candidate` before making the call.",
      "Use `if candidate < 10 { accept_small(candidate) } else { ... }`. Only the true branch gets to rely on `candidate < 10`.",
      "In the `else` branch, call `println(\"Skipped: the observed value is 10 or greater.\");` and finish with `42` without a semicolon."
    ],
    takeaway: "An unspecified value can be inspected and used once its actual value satisfies the requirements. This is defined, typed behavior, rather than C-style undefined behavior. You cannot infer `candidate == 4` just because an implementation currently wraps that way. The branch proves a property of this stored result; it does not prove that the original mathematical sum fit or that another overflowing evaluation would give the same value.",
    starter: `use std::io::println;

fn accept_small(value: u8) -> usize
    where value < 10
{
    println("Accepted: the observed value is below 10.");
    42
}

fn main() -> usize {
    let candidate: u8 = 250 + 10;
    accept_small(candidate)
}
`,
    solution: `use std::io::println;

fn accept_small(value: u8) -> usize
    where value < 10
{
    println("Accepted: the observed value is below 10.");
    42
}

fn main() -> usize {
    let candidate: u8 = 250 + 10;
    if candidate < 10 {
        accept_small(candidate)
    } else {
        println("Skipped: the observed value is 10 or greater.");
        42
    }
}
`
  },
  {
    id: "nonzero-add",
    revision: 3,
    title: "Keep the sum nonzero",
    introduction: "An `impl NonZero` block defines operations on the type. `method add(other: Self) -> Self` receives the value you call it on as `self`; `Self` means `NonZero` here. The body is already written, but it cannot compile: even two positive machine integers can overflow. An unspecified overflow result cannot be proved nonzero. Use the exact `integer::from` sum from the earlier overflow example to describe when the machine sum fits.",
    goal: "Run the starter to see the failed invariant. Add a `where` clause to `.add` that bounds the mathematical sum by `usize::MAX`. Keep the body and the call in `main`.",
    expected: {
  "output": "",
  "result": "42"
},
    hints: [
  "You already used `where` to restrict inputs. Both operands are nonzero; what is missing is a guarantee that their sum fits in `usize`.",
  "Convert each operand before adding: `integer::from(self) + integer::from(other)`. Compare that sum with `integer::from(usize::MAX)`.",
  "Add `where integer::from(self) + integer::from(other) <= integer::from(usize::MAX)` between the return type and the opening brace."
],
    takeaway: "The type invariant describes valid values. The method precondition describes when an operation can preserve that invariant. With no overflow and both operands positive, their sum is nonzero.",
    starter: `type NonZero = usize where self != 0;

impl NonZero {
    method add(other: Self) -> Self
    {
        NonZero(self as usize + other as usize)
    }
}

fn main() -> usize {
    let first = NonZero(10);
    let second = NonZero(32);
    first.add(second) as usize
}
`,
    solution: `type NonZero = usize where self != 0;

impl NonZero {
    method add(other: Self) -> Self
        where integer::from(self) + integer::from(other) <= integer::from(usize::MAX)
    {
        NonZero(self as usize + other as usize)
    }
}

fn main() -> usize {
    let first = NonZero(10);
    let second = NonZero(32);
    first.add(second) as usize
}
`
  },
  {
    id: "bounds",
    title: "Make indexing safe",
    topic: "Memory & bounds",
    minutes: "3 min",
    revision: 2,
    introduction: "A `str` is a length plus a reference to its bytes: `text.len` and `text.data`. Indexing `text.data[index]` is only allowed when the compiler can prove the index is below the length. A function is checked for every input its contract permits, even if `main` happens to pass a safe index.",
    goal: "Add a where clause to read_at that guarantees its index is in bounds. Keep the byte access and the call in main.",
    expected: {
  "output": "",
  "result": "101"
},
    hints: [
  "Valid indices are 0 up to, but not including, text.len. usize already excludes negative numbers.",
  "Add where index < text.len, between the return type and the opening brace."
],
    takeaway: "A safe call in main cannot rescue an unconstrained function. The contract gives read_at a bound for all its callers, and each caller must prove that bound. The result 101 is the byte value of the letter e.",
    starter: `fn read_at(text: str, index: usize) -> u8
{
    text.data[index]
}

fn main() -> u8 {
    read_at("evergreen", 0)
}
`,
    solution: `fn read_at(text: str, index: usize) -> u8
    where index < text.len
{
    text.data[index]
}

fn main() -> u8 {
    read_at("evergreen", 0)
}
`
  },
  {
    id: "proof-equality",
    title: "Your first fact",
    demonstration: true,
    revision: 2,
    introduction: "A `fact` states a claim the compiler must prove at that point in the program, using everything it knows so far. The claim after `fact known =` becomes a goal: something that needs evidence. Once proved, `known` is available as evidence for everything that follows. You are operating on knowledge, not modifying a runtime value.",
    goal: "Run the complete example. Read how the goal is settled below; no code changes are needed yet.",
    expected: {
  "output": "",
  "result": "42"
},
    hints: [
  "The fact is already provable. Run it to see that the compiler accepts it."
],
    walkthrough: [
  {
    "title": "The goal",
    "text": "The pending goal is the claim written after `fact known =`. The context contains `let answer: usize = 42`.",
    "goals": "Current goal: answer == 42"
  },
  {
    "title": "Settled by the context",
    "text": "The binding tells the prover that `answer` is `42`, so the goal is `42 == 42`. The equality is established, so there are no pending goals. `known` now names the checked evidence.",
    "goals": "42 == 42  ✓\nPending goals: none"
  }
],
    takeaway: "A fact works on knowledge about the program. Proving it records evidence under its name. It does not assign a value to `answer` or add runtime work.",
    starter: `fn main() -> usize {
    let answer: usize = 42;
    fact known = answer == 42;
    answer
}
`,
    solution: `fn main() -> usize {
    let answer: usize = 42;
    fact known = answer == 42;
    answer
}
`
  },
  {
    id: "proof-arithmetic",
    title: "Facts about unknown inputs",
    demonstration: true,
    revision: 2,
    introduction: "Now the goal is an inequality about an unknown input. The compiler’s integer arithmetic procedure proves it from the context: the input bounds, the `where` clause, and definitions such as `next = n + 1`. Every allowed input must work.",
    goal: "Run the complete example. Compare this goal with the equality in the previous lesson. No code changes are required.",
    expected: {
  "output": "",
  "result": "42"
},
    hints: [
  "This fact is already provable. Read the available facts and the goal below, then run it."
],
    walkthrough: [
  {
    "title": "Before the fact",
    "text": "The goal is `next > n`. The definition says `next = n + 1`, and `where n < usize::MAX` guarantees the addition does not overflow.",
    "goals": "Context: n < usize::MAX\n         next = n + 1\nCurrent goal: next > n"
  },
  {
    "title": "Arithmetic settles it",
    "text": "One added to an integer is larger when the machine addition is exact. The arithmetic procedure establishes that inequality. The name `grows` now refers to its evidence.",
    "goals": "next > n  ✓\nPending goals: none"
  },
  {
    "title": "At the return",
    "text": "After returning `next`, the function must establish `result > n`. The evidence `grows` is in scope, and `result` is the returned `next`, so the postcondition holds.",
    "goals": "Postcondition: result > n\nEvidence: grows  ✓"
  }
],
    takeaway: "Facts are proved by the compiler’s own prover, which combines equalities, integer arithmetic, and the contracts in scope. Writing a fact makes an intermediate step of the reasoning explicit and reusable.",
    starter: `fn increment(n: usize) -> usize
    where n < usize::MAX
    ensures result > n
{
    let next = n + 1;
    fact grows = next > n;
    next
}

fn main() -> usize {
    increment(41)
}
`,
    solution: `fn increment(n: usize) -> usize
    where n < usize::MAX
    ensures result > n
{
    let next = n + 1;
    fact grows = next > n;
    next
}

fn main() -> usize {
    increment(41)
}
`
  },
  {
    id: "proof-example",
    title: "Follow a fact",
    topic: "Proofs",
    minutes: "3 min",
    revision: 2,
    introduction: "This time the claim contains two parts joined by `&&`: `next == n + 1` and `next > n`. The prover must establish both. The first follows from the definition of `next`; the second from the input bound. The postcondition then restates both parts about `result`.",
    goal: "The fact is already written for you. Run it with 10, then change only the call in main to increment(41) and run again. Read the comments beside the fact; you’ll use the same pattern next.",
    expected: {
  "output": "",
  "result": "42"
},
    hints: [
  "Leave the fact as it is. Only the input in main needs to change.",
  "Change increment(10) to increment(41)."
],
    takeaway: "The fact holds for every n allowed by where, so changing the caller does not require a new proof. Next you’ll make a promise about subtraction hold by fixing the contract.",
    starter: `fn increment(n: usize) -> usize
    where n < usize::MAX
    ensures result == n + 1 && result > n
{
    let next = n + 1;
    fact correct = next == n + 1 && next > n;
    next
}

fn main() -> usize {
    increment(10)
}
`,
    solution: `fn increment(n: usize) -> usize
    where n < usize::MAX
    ensures result == n + 1 && result > n
{
    let next = n + 1;
    fact correct = next == n + 1 && next > n;
    next
}

fn main() -> usize {
    increment(41)
}
`,
    walkthrough: [
  {
    "title": "The conjunction",
    "text": "There is one pending goal: the whole conjunction written after `fact correct =`.",
    "goals": "Current goal: next == n + 1 && next > n"
  },
  {
    "title": "The equality",
    "text": "The definition of `next` makes the first part `(n + 1) == (n + 1)`, which holds by definition.",
    "goals": "1. next == n + 1   ✓\n2. next > n        ← pending"
  },
  {
    "title": "The inequality",
    "text": "Using `n < usize::MAX`, the arithmetic procedure establishes the remaining inequality. Both parts are proved, so `correct` is now checked evidence for their conjunction. The postcondition reuses it.",
    "goals": "1. next == n + 1   ✓\n2. next > n        ✓\nPending goals: none"
  }
]
  },
  {
    id: "proof-challenge",
    title: "Make the promise hold",
    topic: "Proofs",
    minutes: "3 min",
    revision: 3,
    introduction: "Subtraction has the same shape, but the promise `result == n - 1 && result < n` is false for `n == 0`: unsigned subtraction underflows there, and the unspecified result is not smaller than zero. The function is checked for every input its contract permits, so the contract must exclude zero.",
    goal: "Run the starter to see the failed postcondition. Add a `where` clause that excludes zero so the promise holds for every allowed input. Keep the body, the fact, and the call in main.",
    expected: {
  "output": "",
  "result": "42"
},
    hints: [
  "The compiler reports that `next < n` cannot be proved. Which input breaks it?",
  "At zero, `n - 1` underflows. A precondition `where n > 0` excludes exactly that input.",
  "Add `where n > 0` between the return type and `ensures`."
],
    why: "The function promises a smaller result for every allowed input, not just 43. At zero, unsigned subtraction can underflow, so strict decrease would not follow. The precondition excludes zero; the prover uses that bound to justify the promise. Facts and contracts are checked during compilation and erased from the executable.",
    takeaway: "You made a promise true by narrowing the contract: the caller must now prove n > 0, and the implementation gets that bound for free. Try `where n >= 0` instead and see why the proof fails again.",
    starter: `fn decrement(n: usize) -> usize
    ensures result == n - 1 && result < n
{
    let next = n - 1;
    fact correct = next == n - 1 && next < n;
    next
}

fn main() -> usize {
    decrement(43)
}
`,
    solution: `fn decrement(n: usize) -> usize
    where n > 0
    ensures result == n - 1 && result < n
{
    let next = n - 1;
    fact correct = next == n - 1 && next < n;
    next
}

fn main() -> usize {
    decrement(43)
}
`
  },
  {
    id: "loop-invariant",
    title: "What stays true in a loop",
    demonstration: true,
    revision: 2,
    introduction: "`where` describes what must be true when a function starts. A `fact` stated before a loop is a loop invariant: it must hold before the first iteration and after every iteration, and the compiler checks one arbitrary iteration rather than running the loop. Every variable the loop writes becomes unknown at the top of the body; the facts in scope are what the body gets to assume.",
    goal: "Run this complete loop and follow why it must finish at 42. The invariant is supplied here; you’ll use this pattern in the final example.",
    expected: {
  "output": "",
  "result": "42"
},
    hints: [
  "No changes needed. The loop and its invariant are complete."
],
    walkthrough: [
  {
    "title": "Before the loop",
    "text": "`count` is zero, so `count <= 42` holds. This establishes the fact at entry.",
    "goals": "count = 0\nFact bounded: count <= 42  ✓"
  },
  {
    "title": "One arbitrary iteration",
    "text": "Assume the fact and the guard `count < 42`. Adding one preserves `count <= 42`. This argument applies to every iteration.",
    "goals": "Before: count < 42\nAfter increment: count <= 42  ✓"
  },
  {
    "title": "At loop exit",
    "text": "The guard is false, so `count >= 42`. The fact still says `count <= 42`. Together they force `count == 42`, which the final fact states.",
    "goals": "count >= 42 && count <= 42\nFact finished: count == 42  ✓"
  }
],
    takeaway: "An invariant carries a useful fact across an unknown number of iterations. At exit, combine it with the false loop guard to establish the result.",
    starter: `fn main() -> usize {
    let count: usize = 0;
    fact bounded = count <= 42;
    while count < 42 {
        count = count + 1;
    }
    fact finished = count == 42;
    count
}
`,
    solution: `fn main() -> usize {
    let count: usize = 0;
    fact bounded = count <= 42;
    while count < 42 {
        count = count + 1;
    }
    fact finished = count == 42;
    count
}
`
  },
  {
    id: "forall",
    title: "Prove it for every index",
    demonstration: true,
    revision: 2,
    introduction: "`forall(i: integer)` means “for every mathematical integer i.” Its `where` clause restricts which integers are included. The claim below says that every index from 0 through 41 can advance once without passing 42. The prover picks an arbitrary index, assumes only its domain bounds, and shows the body. Because the argument uses only those bounds, it covers every index in the domain.",
    goal: "Run the complete fact. Follow how a “for every index” claim becomes one arithmetic goal. This fact does not execute a loop or test all 42 cases.",
    expected: {
  "output": "",
  "result": "42"
},
    hints: [
  "The fact is supplied. The prover introduces an arbitrary index and proves the arithmetic claim about it."
],
    walkthrough: [
  {
    "title": "The quantified claim",
    "text": "The goal is a universally quantified claim. There is not yet an individual index to reason about.",
    "goals": "For every integer i with 0 <= i < 42:\n    prove i + 1 <= 42"
  },
  {
    "title": "An arbitrary index",
    "text": "The prover takes an arbitrary mathematical integer `i`. Its domain supplies `0 <= i` and `i < 42`. The goal is just the body of the claim.",
    "goals": "Context: 0 <= i && i < 42\nCurrent goal: i + 1 <= 42"
  },
  {
    "title": "Settled by arithmetic",
    "text": "The arithmetic procedure proves this goal from the domain bounds. No special value for `i` was chosen, so the result establishes the entire `forall` claim.",
    "goals": "i + 1 <= 42  ✓\nPending goals: none"
  }
],
    takeaway: "A runtime loop performs work repeatedly. A `forall` fact establishes one argument for an arbitrary member of a domain. The fact is erased; the program does not enumerate the domain.",
    starter: `fn main() -> usize {
    fact bounded = forall(i: integer) where 0 <= i && i < 42 {
        i + 1 <= 42
    };
    42
}
`,
    solution: `fn main() -> usize {
    fact bounded = forall(i: integer) where 0 <= i && i < 42 {
        i + 1 <= 42
    };
    42
}
`
  },
  {
    id: "loop-forall",
    title: "Bring the loop and fact together",
    revision: 2,
    introduction: "This loop counts to 42. Now prove that every visited index is below 42. The universal fact at the end quantifies over indices below `count`; it needs the exit fact `count == 42`, which in turn needs the loop invariant. The starter is missing the invariant, so the exit fact cannot be proved.",
    goal: "Restore the loop invariant `count <= 42` before the loop. Keep the loop, its exit fact, and the universal claim.",
    expected: {
  "output": "",
  "result": "42"
},
    hints: [
  "Add `fact bounded = count <= 42;` right before the `while`. Without an upper bound, the exit condition alone cannot establish equality to 42.",
  "Once `finished` is proved, the universal fact follows: an index smaller than `count` is smaller than 42."
],
    why: "The loop guard is only known while the body runs. The invariant preserves the upper bound across iterations, so the false guard at exit establishes count == 42. The universal fact then uses that exit fact to cover every index in the visited range. Without the invariant, the exit equality is unproved and everything after it fails. These are compile-time obligations, not runtime tests.",
    takeaway: "You combined a loop invariant, an exit fact, and a universal claim. The loop does the work; the invariant connects its iterations; the forall fact reasons about every visited index in one argument.",
    starter: `fn main() -> usize {
    let count: usize = 0;
    while count < 42 {
        count = count + 1;
    }
    fact finished = count == 42;
    fact visited_in_bounds = forall(i: integer) where 0 <= i && i < count {
        i < 42
    };
    count
}
`,
    solution: `fn main() -> usize {
    let count: usize = 0;
    fact bounded = count <= 42;
    while count < 42 {
        count = count + 1;
    }
    fact finished = count == 42;
    fact visited_in_bounds = forall(i: integer) where 0 <= i && i < count {
        i < 42
    };
    count
}
`
  },
  {
    id: "vectors",
    title: "A growable vector",
    topic: "Standard library",
    minutes: "2 min",
    introduction: "`Vec` from `std::vec` grows on the heap. `push` appends and `get` returns a reference to an element. `get` requires `idx < self.len`, and every `push` records that the length grew, so the compiler can check the index.",
    goal: "Read the second element. The starter asks for index 5, which no proof can justify.",
    expected: {
  "output": "",
  "result": "42"
},
    hints: [
  "Two pushes make the length 2, so only indices 0 and 1 are provable.",
  "Replace `get(5)` with `get(1)`."
],
    takeaway: "Bounds are preconditions, not runtime checks. The facts left behind by `push` are what make the call provable.",
    starter: `use std::vec::Vec;

fn main() -> usize {
    let numbers = Vec::<usize>::new();
    numbers.push(7);
    numbers.push(42);
    *numbers.get(5)
}
`,
    solution: `use std::vec::Vec;

fn main() -> usize {
    let numbers = Vec::<usize>::new();
    numbers.push(7);
    numbers.push(42);
    *numbers.get(1)
}
`
  },
  {
    id: "frames",
    title: "What a call may change",
    topic: "Ownership & frames",
    minutes: "2 min",
    introduction: "A call changes only what the callee writes. The compiler reads that write set off the method body, so after `hit()` the caller still knows everything about `misses` without `hit` saying a word about it. An `ensures` describes what changed, never what stayed the same.",
    goal: "Make the fact about `misses` hold. The starter's `hit` also resets `misses`, so the caller's knowledge of it is gone.",
    expected: {
  "output": "",
  "result": "7"
},
    hints: [
  "The fact fails because `hit` writes `self.misses`, and the compiler saw that write in the body.",
  "Delete the line `self.misses = 0;` from `hit`."
],
    takeaway: "Frames are inferred: the fields a method leaves alone keep their values at every call site. You never list untouched fields in `ensures`.",
    starter: `type Tally = struct {
    hits: usize;
    misses: usize;
};

impl Tally {
    mut method& hit()
        where self.hits < 1000
        ensures self.hits == old(self.hits) + 1
    {
        self.hits = self.hits + 1;
        self.misses = 0;
    }
}

fn main() -> usize {
    let tally = Tally {hits: 0, misses: 5};
    tally.hit();
    tally.hit();
    fact kept = tally.misses == 5;
    tally.hits + tally.misses
}
`,
    solution: `type Tally = struct {
    hits: usize;
    misses: usize;
};

impl Tally {
    mut method& hit()
        where self.hits < 1000
        ensures self.hits == old(self.hits) + 1
    {
        self.hits = self.hits + 1;
    }
}

fn main() -> usize {
    let tally = Tally {hits: 0, misses: 5};
    tally.hit();
    tally.hit();
    fact kept = tally.misses == 5;
    tally.hits + tally.misses
}
`
  },
  {
    id: "modifies",
    title: "Declaring a frame",
    topic: "Ownership & frames",
    minutes: "2 min",
    introduction: "`modifies` states the write set instead of letting the compiler infer it, and the body is checked against the clause: every write must land inside a declared place. The starter declares that `reset` writes only `hits`, but its body also writes `misses`.",
    goal: "Make the declaration match the body so both counters are provably zero afterwards.",
    expected: {
  "output": "",
  "result": "42"
},
    hints: [
  "The error names the write that the clause does not cover.",
  "Write `modifies self.hits, self.misses` and promise both are zero in `ensures`."
],
    takeaway: "A declared frame is a contract about what may change, checked like any other. Callers rely on it the same way they rely on an inferred one.",
    starter: `type Tally = struct {
    hits: usize;
    misses: usize;
};

impl Tally {
    mut method& reset()
        modifies self.hits
        ensures self.hits == 0
    {
        self.hits = 0;
        self.misses = 0;
    }
}

fn main() -> usize {
    let tally = Tally {hits: 3, misses: 4};
    tally.reset();
    fact cleared = tally.hits == 0 && tally.misses == 0;
    42 + tally.hits + tally.misses
}
`,
    solution: `type Tally = struct {
    hits: usize;
    misses: usize;
};

impl Tally {
    mut method& reset()
        modifies self.hits, self.misses
        ensures self.hits == 0 && self.misses == 0
    {
        self.hits = 0;
        self.misses = 0;
    }
}

fn main() -> usize {
    let tally = Tally {hits: 3, misses: 4};
    tally.reset();
    fact cleared = tally.hits == 0 && tally.misses == 0;
    42 + tally.hits + tally.misses
}
`
  },
  {
    id: "borrows",
    title: "A borrow dies with its storage",
    topic: "Ownership & frames",
    minutes: "2 min",
    introduction: "`get` returns a reference into the vector's storage. `push` may move that storage to a bigger allocation, and the compiler tracks exactly that: the old plane is dead, and a reference into it may no longer be read. There is no way to reach freed memory.",
    goal: "Read the first element after the second push. The starter reads it through a reference taken before the push.",
    expected: {
  "output": "",
  "result": "42"
},
    hints: [
  "The reference `first` was taken before `push` reallocated.",
  "Move `let first = numbers.get(0);` below the second push."
],
    takeaway: "Every reference is tied to the plane it points into. Moves, drops, scope ends and reallocations kill planes, and a dead plane cannot be dereferenced.",
    starter: `use std::vec::Vec;

fn main() -> usize {
    let numbers = Vec::<usize>::new();
    numbers.push(40);
    let first = numbers.get(0);
    numbers.push(2);
    *first + numbers.length()
}
`,
    solution: `use std::vec::Vec;

fn main() -> usize {
    let numbers = Vec::<usize>::new();
    numbers.push(40);
    numbers.push(2);
    let first = numbers.get(0);
    *first + numbers.length()
}
`
  },
  {
    id: "hashmap",
    title: "Keys and values",
    topic: "Standard library",
    minutes: "2 min",
    introduction: "`HashMap` from `std::map` stores values under keys; `insert`, `get`, `contains` and `remove` are the whole interface, and `len` counts entries by an invariant the compiler checks. `get` returns an `Option<&V>`, and `Option::get` requires that the option is `Some`. The starter reads the option without checking it, so the compiler cannot prove the precondition.",
    goal: "Check the option before reading it. Return the stored value when the key is present and 0 otherwise.",
    expected: {
  "output": "",
  "result": "42"
},
    hints: [
  "`found.is_some()` is a runtime check the compiler understands.",
  "Write `if found.is_some() { **found.get() } else { 0 }`."
],
    takeaway: "A lookup can fail, so its result is an option. Reading through it is only allowed once the code has established that it holds a value.",
    starter: `use std::map::HashMap;

fn main() -> usize {
    let ages = HashMap::<str, usize>::new();
    ages.insert("ada", 36);
    ages.insert("alan", 42);
    let found = ages.get(&"alan");
    **found.get()
}
`,
    solution: `use std::map::HashMap;

fn main() -> usize {
    let ages = HashMap::<str, usize>::new();
    ages.insert("ada", 36);
    ages.insert("alan", 42);
    let found = ages.get(&"alan");
    if found.is_some() { **found.get() } else { 0 }
}
`
  },
  {
    id: "utf8",
    title: "Strings are UTF-8",
    topic: "Standard library",
    minutes: "3 min",
    introduction: "A `str` is a slice of bytes. `String` from `std::string` owns bytes and carries an invariant: they are valid UTF-8, a recursive proposition defined in `std::str`. Literals are known to be valid, so `String::from` accepts them directly. Bytes from anywhere else go through `Utf8::validate`, which returns a `Result`.",
    goal: "Handle the `Err` case of `validate` before converting the result into a `String`. The starter extracts the `Ok` payload without checking.",
    expected: {
  "output": "héllo → wörld\n",
  "result": "0"
},
    hints: [
  "Extracting `checked as Ok` needs a proof that the result is `Ok`.",
  "Add `if checked is Err { return 1; }` before the conversion."
],
    takeaway: "Every `String` is valid UTF-8 by construction. The checker only let you build one from bytes once the validator's `Ok` outcome was established.",
    starter: `use std::io::println;
use std::str::Utf8;
use std::string::String;

fn main() -> usize {
    let checked = Utf8::validate("héllo → wörld");
    let text = String::from(checked as Ok);
    println(text.as_str());
    0
}
`,
    solution: `use std::io::println;
use std::str::Utf8;
use std::string::String;

fn main() -> usize {
    let checked = Utf8::validate("héllo → wörld");
    if checked is Err {
        return 1;
    }
    let text = String::from(checked as Ok);
    println(text.as_str());
    0
}
`
  },
  {
    id: "recursive-prop",
    title: "A recursive proposition",
    topic: "Induction",
    minutes: "3 min",
    introduction: "A `prop` item names a proposition with parameters. It may refer to itself, which defines a property by recursion over a length: `zeros(a, n)` holds when `n` is 0 or the last byte is 0 and the shorter prefix satisfies `zeros`. The checker unfolds the definition one step at a time, so a concrete length is proved by unfolding.",
    goal: "Make the fact `all_zero` provable. The starter pushes a 7, so the definition cannot be unfolded to `true`.",
    expected: {
  "output": "",
  "result": "1"
},
    hints: [
  "Unfolding `zeros(bytes.data, 1)` needs `bytes.data[0] == 0` and then `zeros(bytes.data, 0)`, which unfolds to `true`.",
  "Push 0 instead of 7."
],
    takeaway: "Recursive propositions describe structure over whole arrays. The checker unfolds them lazily, and the facts recorded by `push` feed each step.",
    starter: `use std::vec::Vec;

prop zeros(a, n) = n == 0 || (1 <= n && a[n - 1] == 0 && zeros(a, n - 1));

fn main() -> usize {
    let bytes = Vec::<u8>::new();
    bytes.push(7);
    fact all_zero = zeros(bytes.data, bytes.len);
    bytes.length()
}
`,
    solution: `use std::vec::Vec;

prop zeros(a, n) = n == 0 || (1 <= n && a[n - 1] == 0 && zeros(a, n - 1));

fn main() -> usize {
    let bytes = Vec::<u8>::new();
    bytes.push(0);
    fact all_zero = zeros(bytes.data, bytes.len);
    bytes.length()
}
`
  },
  {
    id: "induction",
    title: "Proof by induction",
    topic: "Induction",
    minutes: "4 min",
    introduction: "A `lemma` is a function that exists only for the checker: it is erased from the program. Its first parameter is the induction measure, and it may call itself on a strictly smaller value. The call's `ensures` is the induction hypothesis. This lemma shows that an array of zeros satisfies the recursive `zeros` proposition for any length.",
    goal: "Complete the inductive step. After handling `n == 0`, apply the lemma to the prefix of length `n - 1` so the postcondition follows by one unfolding.",
    expected: {
  "output": "",
  "result": "3"
},
    hints: [
  "The prefix is `&a[0..n - 1]`, and the measure for it is `n - 1`.",
  "Add `zeros_of_bound(n - 1, &a[0..n - 1]);` after the `if`."
],
    takeaway: "Induction is a recursive lemma with a decreasing measure. The checker verifies each step modularly and erases all of it from the compiled program.",
    starter: `use std::vec::Vec;

prop zeros(a, n) = n == 0 || (1 <= n && a[n - 1] == 0 && zeros(a, n - 1));

lemma zeros_of_bound(n: integer, a: &array_head<element: u8, n: ideal n>)
    where 0 <= n
    where forall(i: integer) where 0 <= i && i < n { a[i] == 0 }
    ensures zeros(a, n)
{
    if n == 0 {
        return;
    }
}

fn main() -> usize {
    let bytes = Vec::<u8>::new();
    let i = 0;
    fact filled = forall(j: integer) where 0 <= j && j < bytes.len { bytes.data[j] == 0 };
    while i < 3 {
        bytes.push(0);
        i = i + 1;
    }
    let count = bytes.length();
    zeros_of_bound(count, &bytes.data[0..count]);
    fact all_zero = zeros(bytes.data, count);
    count
}
`,
    solution: `use std::vec::Vec;

prop zeros(a, n) = n == 0 || (1 <= n && a[n - 1] == 0 && zeros(a, n - 1));

lemma zeros_of_bound(n: integer, a: &array_head<element: u8, n: ideal n>)
    where 0 <= n
    where forall(i: integer) where 0 <= i && i < n { a[i] == 0 }
    ensures zeros(a, n)
{
    if n == 0 {
        return;
    }
    zeros_of_bound(n - 1, &a[0..n - 1]);
}

fn main() -> usize {
    let bytes = Vec::<u8>::new();
    let i = 0;
    fact filled = forall(j: integer) where 0 <= j && j < bytes.len { bytes.data[j] == 0 };
    while i < 3 {
        bytes.push(0);
        i = i + 1;
    }
    let count = bytes.length();
    zeros_of_bound(count, &bytes.data[0..count]);
    fact all_zero = zeros(bytes.data, count);
    count
}
`
  },
];

// Progress requires a successful real run. Source spelling is deliberately unrestricted.
export function meetsGoal(lesson, execution) {
  return execution.ok === true && !execution.runtimeError
    && (lesson.expected.outputs?.includes(execution.output) ?? execution.output === lesson.expected.output)
    && execution.result === lesson.expected.result
    && (execution.assumptions ?? []).every(a => a.goal.startsWith('external contract for std::'));
}

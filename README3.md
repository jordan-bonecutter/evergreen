# Requirements

## Machine Types

Machine types are defined in a `target.evg` file a la:

```evg
type usize = make_type(
    size: 8,
    align: 8,
    represents: repr::Integral {signed: false, bits: 64, encoding: repr::Binary, endian: repr::Little}
);
```

In there should be as many native types as that arch supports.

## Basic types

You can define a type like this:

```evg
type NonZero = usize;
```

Add a constraint:

```evg
type NonZero = usize where self != 0;
```

Add methods and associated functions like this:

```evg
impl NonZero {
    fn new(value: usize) -> Self
        where value != 0
        ensures result == value
    {
        Self(value)
    }

    method& as_usize() -> usize {
        // we'll talk about rules of as later
        *self as usize
    }

    method add(other: usize) -> usize {
        self.as_usize() + other
    }
}
```

Types are by default copiable. The built-in `NonCopiable` type tag can be 
applied to your own type if you want:

```evg
type FileDescriptor = isize where Self is NonCopiable;
```

You can also make your own type tags:

```evg
tag Sensitive;

type Password = String where Self is Sensitive;
```

And tags can be used to selectively implement functions:

```evg
fn debug<T>(t: T) where !(T is Sensitive) {...}
```

Types cannot be transmuted. This is the "only rule of evergreen". So the 
following:

```evg
type NonZero = usize where self != 0;

fn foo(x: usize) {}

fn main() {
    let x = NonZero(10);
    foo(x);
}
```

is not permitted! However there are rules for changing the type of a value, but
first we should talk about planes.

## Planes

The Evergreen compiler tracks all live memory in "Planes". Planes are places 
that values can live. So the stack is a plane. A function's stack within the
stack is a plane. A struct variable within that function's stack is a plane. A
field of that struct is a plane. Each plane has a type. A plane's type changes
under the following events:

- It's moved out of. When a plane of type T is moved out of it now has the type
shape(T).
- The builtin swap_type(a, b) function is successfully called. This function is
safe to call if:
    * neither a nor b have any active dependent ideal references out to them at
      the time
      - we will likely lift this over time but for now it seems reasonable
    * a and b have identical bitwise representations
- Before a plane of type T is initialized it has type `shape(T)`.
- After a value is dropped

These are the only scenarios under which the type of a value changes.

Types are decided statically, so a local (or a field of one) moved out on one
branch of an `if` and left in place on the other is dropped at the end of the
other branch, and has type `shape(T)` after the join; there are no runtime
drop flags. The same goes for assignment: the previous value of the place is
dropped first. `drop(x)` is only written when a payload is live or not
depending on a runtime flag the compiler cannot see, as in `Option::drop`.

## Raw unions

Oftentimes it is necessary to represent a plane which can be multiple different
types, and for this we need Raw unions.

```evg
type Option<T> = struct {
    data: T | shape(T);
    ok: bool;
} where self.ok <=> typeof(self.data) == T;
```

Raw unions are automatically tagged with the `Undroppable` type tag which
means that they cannot be dropped *unless* every type in the union is tagged 
with the `NoDrop` tag, meaning this type can safely transition to a `shape(T)`
without needing a drop method call. As such structs which contain them must
handle them appropriately:

```
impl<T> Drop for Option<T> {
    fn drop(self) {
        let {data, ok} = self; // here we destructure self, else we risk a recursive drop
        if ok {
            drop(data);
        }
        // no else is needed because shape(T) is always NoDrop
    }
}
```

## Vector example

```evg
opaque type Vec<A, T> = struct {
    alloc: A;
    cap: usize;
    len: usize;
    // n is an ideal reference which lets the pointer type depend on another
    // value: it is not stored at runtime, but the checker knows the run holds
    // exactly cap elements, and a pointer with a different n is a different type.
    data: Null | unique(array_head(type: T | shape(T), n: ideal self.cap), allocator: ideal self.alloc);
} where {
    fact length_fits: self.len <= self.cap;
    fact empty_is_null: self.cap == 0 <=> typeof(self.data) == Null;
    fact initialized_up_to_length: forall(i: integer) where i < self.cap {
        typeof(self.data[i]) == T <=> i < self.len
    };
}

impl<A=Global, T> Vec<A, T> {
    const CAP_INIT: usize = 2;
    const CAP_GROW: usize = 2;

    fn new() -> Self {
        Self{
            alloc: Global::new(),
            cap: 0,
            len: 0,
            data: Null::of<T>()
        }
    }

    method& push_without_resize(t: T)
        where self.len < self.cap
        ensures 
            self.data[old(self.len)] = t &&
            self.len = old(self.len) + 1
    {
        // an update block suspends a fact while its dependencies change.
        // everything known at entry stays known inside the block, including
        // the fact itself about the old state. at the end the conditions in
        // `with` must hold and the fact must be re-established.
        update initialized_up_to_length with {
            typeof(self.data[self.len]) == T;
            self.len == old(self.len) + 1;
        } by {
            swap_types(self.data[self.len], t);
            self.len = self.len + 1;
        }
    }

    method& push(t: T)
        ensures self.data[old(self.len)] == t && self.len == old(self.len) + 1
    {
        if self.len == self.cap {
            self.resize()
        }

        self.push_without_resize(t)
    }

    method& resize()
        where self.len == self.cap
        modifies self.alloc, plane(self.data), self.cap, self.data[old(self.len)..]
        ensures self.len < self.cap
    {
        if self.cap == 0 {
            self.data = self.alloc.make_array::<ideal T>(
                &self.cap,
                Self::CAP_INIT
            );
        } else {
            // allocator has some smartness to it.
            // it handles ideal references. ideal references can only be
            // used if they are actualized by the exact instance they refernce
            // which is why we need to pass it in here.
            self.alloc.try_resize(
                &self.data,
                &self.cap,
                self.cap * Self::CAP_GROW
            ).or_panic();
        }
    }

    // the compiler automatically tracks from which plane a borrow
    method& get(idx: usize) -> &T 
        where idx < self.len
    {
        &self.data[idx]
    }
}

impl<T> Drop for Vec<T> {
    method drop() {
        let {alloc, cap, len, data} = self;
        if cap == 0 {
            return;
        }
        
        fact initialized_up_to_len: forall(i: integer) where i < cap {
            typeof(data[i]) == T <=> i < cap
        };

        while len >= 0 {
            update initialized_up_to_len with {
                typeof(data[len]) == shape(T);
                len = len - 1;
            } by {
                drop(data[len]);
                len = len - 1;
            }
        }

        alloc.free(data);
    }
}
```

A similar updating strategy can be used to implement `Rc`:

```evg
type RcPayload<T> = struct {
    data: T;
    count: usize;
}

type Rc<A, T> = struct {
    alloc: A;
    payload: shared(*T, allocator: ideal self.alloc);
} where {
    fact count_is_accurate: self.payload.count == share_count(self.payload);
}

impl<A, T> Rc<A, T> {
    fn new(t: T) -> Self {
        let alloc = A::new();
        let payload = alloc.make<ideal RcPayload<T>>();
        Self {
            alloc,
            payload: ideal self.alloc,
        }
    }

    mut method& clone() -> Self
        ensures if old(self.payload.count) == usize::MAX { panic } else { result.payload == self.payload }
    {
        update Self::count_is_accurate with {
            self.payload.count == old(self.payload.count) + 1;
            share_count(self.payload) == old(share_count(self.payload)) + 1;
        } by {
            if self.payload.count == usize::MAX {
                panic();
            }
            self.payload.count = self.payload.count + 1;
            Self{
                alloc: self.alloc.clone(),
                payload: self.payload
            }
        }
    }
}

impl<A, T> Drop for Rc<A, T> {
    method drop() {
        let {payload} = self;
        payload.count = payload.count - 1;
        if payload.count == 0 {
            // the conditions for a transmutation are satisfied.
            drop(payload as unique<RcPayload<T>>);
        }
    }
}
```

Transmutation by `as` can be performed if two types have:
- The same shape
- All preconditions of the type being transmuted into are met

## The power of this paradigm

We can safely represent undefined behavior

```evg
fn do_thing(x: usize) where x < 10 {...}

fn foo() {
    let ub = usize::MAX + 1; // undefined! but ok, compiler knows this
    if ub < 10 {
        do_thing(ub);
    }
}
```

Even race conditions can be (I believe) safely represented in the language - 
as long as there is no proof-fact as a result of the data race then it is legal!

## References

References come in 3 flavors:

- Const references `&const T`
- Mutable references `&mut T`
- Perfect references `&T`

Consider the following function:

```evg
fn add_into(a: &mut usize, b: &const usize) {
    *a = *a + *b;
}
```

This function declares that a is mutable, meaning the function code has 
permission to write into a. Similarly b is declared as const, meaning we don't
have access to write into it. Evergreen uses these types to modularly prove
function validity.

Perfect references are useful for utility types:

```evg
opaque type Option<T> struct {
    data: T | shape(T);
    ok: bool;
} where ok <=> typeof(data) == T;

impl<T> Option<T> {
    method& get() where self.ok {
        &self.data
    }
}
```

Perfect references have the same permissions as const references syntactically
but may be upgraded to mutable references if called from a parent mut reference.
Another example would be the following function:

```evg
fn max(a: &usize, b: &usize) -> &usize 
    where plane(result) == plane(*a) <=> *a > *b
{
    if *a > *b {
        a
    } else {
        b
    }
}
```

We may call this function:

```
let x: usize = 10;
let y: usize = 11;
let max_ref = max(&mut x, &mut y); // max_ref is a &mut usize
*max_ref = *max_ref + 1;

let a: usize = 12;
let b: usize = 13;
let max_ref = max(&a, &b); // max_ref is a &const usize.
```
In order to upgrade a `&T` into a `&mut T` every potential plane of the 
resultant value which is passed into the function/method must be `&mut`
The `&` operator will always give you a `&const T`, a perfect reference can
only be created as a function/method argument. This is why `Vec::get`,
`Option::get` and `Box::get` have no `get_mut` twin: each is a `method&`
returning `&T` with `ensures plane(result) == plane(...)`, so the result is
writable exactly when the receiver is.

## Opaque Types
Opaque types have fields who are hidden outside the current module. They should
be used sparingly, it is a code smell. Usually for implementing data structures.
Runtime code in another module cannot read, destructure or construct the
fields; ghost code (facts, contracts, ideal bindings and lemma calls) may name
them, so a caller can still state `v.len == 3`.

## Modules
Every directory is a module. Code within a module is accessible to each other.
Only types, functions, and constants declared with `pub` at the beginning may
be accessible by other modules.

To use another module you can use:

```evg
use std::vec::Vec;
```

`use` statements are scoped.

## Ideal Types

Ideal types describe mathematical values used during checking. Their values
have no runtime representation: they can appear in propositions, proofs,
constraints, and ideal computations, but cannot be stored in runtime fields
or used to decide runtime control flow. Ideal computations are erased from
the compiled program.

The built-in `integer` type represents mathematical integers, including
negative numbers, with no fixed bit width and no overflow. It is independent
of the target architecture. The compiler must represent integer constants
exactly rather than silently limiting them to a machine integer type.

Use `integer::from(value)` to describe the mathematical value of a machine
integer:

```evg
fn increment(n: usize) -> usize
    where integer::from(n) + 1 <= integer::from(usize::MAX)
    ensures integer::from(result) == integer::from(n) + 1
{
    n + 1
}
```

The addition in the precondition is mathematical addition; the addition in
the body is a machine operation. The precondition establishes that the
machine operation can represent the mathematical result. Converting the
result of a machine operation to `integer` does not retroactively prevent
overflow in that operation.

Ideal values need not be known constants. `integer::from(n)` can remain
symbolic while checking a function whose argument is only known at runtime.
An ideal binding captures a mathematical value at that point in the program:

```evg
ideal let previous = integer::from(n);
```

Changing `n` later does not change `previous`. This differs from an ideal
reference to a plane, which expresses a dependency on that place. Evidence
about the contents of a plane refers to the revision for which it was proven.

An ideal-only type such as `integer` is also distinct from a runtime type
passed as an ideal generic argument. In `VTable<T: ideal type>`, the type
witness is ideal, but `T` may be a runtime type and `&T` is a runtime pointer.
Erasing the witness does not erase the data it describes.

## Traits

A trait is a group of:
- Functions
- Methods
- Associated Types
- Associated Constants

That a type may implement. For example:

```evg
trait Add<Rhs = Self> {
    type Out;

    method add(other: Rhs) -> Out;
}
```

## Frames

A call changes only what the callee writes. Each function's write set is
worked out once, while the function itself is checked: every assignment,
`swap_types`, `drop` and move is recorded as a place reachable from `self`
or a `&mut` parameter, and a call it makes adds the callee's own write set,
so the sets compose through any depth of calls. The result is an implicit
`modifies`, and it is all a caller ever sees of the body. Everything else
keeps its value, so an `ensures` says what changed and never lists what did
not. A write on one branch of an `if` is recorded with the branch's
condition when that condition is about values the function was handed, so

    mut method& mark(a: usize) {
        if a == 0 { self.x = 1; } else { self.y = 2; }
    }

writes `self.x if a == 0, self.y if a != 0`: after `mark(0)` the caller
still knows `self.y`. An early `return` counts the same way. A condition
that reads anything else, such as a local, the result of a call or an `is`
test, is dropped and the write counts as possible on every call. An
indexed write whose index is a value the function was handed, such as
`self.data[old(self.len)]`, stays element-precise; any other index counts as
the whole array. A function that calls itself, directly or through others,
is taken to write everything it borrows mutably unless it declares
`modifies`, and so is a method that returns `&mut`, since the caller may
write through the result. `EVG_TRACE=1` prints each function's inferred
write set.

A method that returns a reference can say which plane it refers to:
`ensures plane(result) == plane(self.data[idx])` makes the result an alias of
that element, so a write through it is a write to the element and nothing
else, and the method itself writes nothing. Without such a clause a
`&mut`-returning method is taken to write everything it could reach.

Borrows are checked on the same planes. Storage dies when a value is moved
or dropped, when a local goes out of scope, and when a callee may free or
reallocate it, which is what `modifies *data` says for a unique pointer:
the old pointee's plane is dead and the pointer gets a fresh one. A
reference returned by a call is tied to the receiver and to every reference
argument, so the first of those to die kills the result. Dereferencing or
returning a reference into dead storage is an error; this is why a
`&self.data[i]` cannot survive a `push` and why a function cannot hand back
a reference to its own local.

`modifies` declares the write set instead, as places, array elements or
ranges: `modifies self.len, self.data[old(self.len)]` or
`modifies *n, data[old(*n)..count]`, where `a[low..]` runs to the end.
An entry may carry a condition over the values before the call,
`modifies self.x if a == 0, self.y if a != 0`: the body must prove the
condition wherever it writes that place, and a caller keeps the place's
value whenever the condition is false.
`plane(p)` for a unique pointer `p` is a transmutation: the pointee moves
to a new plane, so references into the old one die, but its contents carry
over unchanged. A reallocation is therefore `modifies plane(*data), *n,
data[old(*n)..count]`: new plane, new length, and only the tail is new
storage. The body is checked against the clause, so every write must prove
it lands inside a declared place; replacing the pointer itself is allowed
under `plane(p)` only where it provably holds `Null`. A call inside the body
contributes the callee's own `modifies`, instantiated with the arguments, so
`Vec::push` is known to write `plane(self.data)`, `self.cap`, `self.len` and
`self.data[old(self.len)..]` without saying so, and callers keep every
element below the old length by frame alone. `extern` and abstract trait
methods have no body and are taken at their word, and an implementation's
writes must fit its trait method's `modifies`.

A trait method's `where` and `ensures` are the contract callers see through
a bound such as `K: Hash`, so every `impl Trait for Type` is checked against
them: each method must have the declared signature, its own precondition
must follow from the trait's, its postcondition must imply the trait's, and
it may panic only where the trait's `ensures` allows. A trait method
declared without `ensures` promises no result but forbids panicking, since
nothing in the declaration says otherwise. The trait's own `where` clause,
such as `where Self is Fungible`, is checked against the implementing type.

## Ideal Generics

Ideal generics are useful for representing data which is tied to a value.
A contrived example is the `Twice` type which enforces that values of `Twice`
are twice some ideal value.

```evg
type Twice<other: ideal usize> usize where self == 2 * (*other);

impl<Other: ideal usize> Twice {
    fn new(other: Other) -> Self {
        other * 2
    }
}

fn foo() {
    let x: usize = 10;
    let y = Twice::new(x);

    x = x + 1; // not allowed!
}
```

Here we have defined the ideal generic to hold to a reference, which means that
when the value at that plane is destroyed, so must the instance of this `Twice`.

A more real-world example might be:


```evg
type ObjectStore<T> struct {
    inner: HashMap<usize, T>;
    next: usize;
}

type ObjectStoreKey<T, Store: ideal ObjectStore<T>> usize where Store.inner.populated(self);

impl<T> ObjectStore<T> {
    fn put(t: T) -> ObjectStoreKey<T, Store: self> 
        ensures
            self.inner.populated(result)
    {
        // the ensures statement works as long as the inner hash map is well
        // implemented
        let key = self.next;
        self.next = self.next + 1;
        self.inner.put(key, t);
        ObjectStoreKey(key)
    }

    fn get_perfect(k: usize) where self.inner.populated(k) {
        self.inner.get_perfect(k)
    }
}

impl<Store: ideal ObjectStore> ObjectStoreKey {
    fn lookup(store: actual(ObjectStore)) -> V {
        store.get_perfect(self as usize)
    }
}
```

This is nice because, normally, `ObjectStore<K, V>` would need to return an
`Option<V>` in case we provided a bad `K` value. But we can now guarantee in
the type system that the key we have exists within this object store. I believe
there is a good amount more machinery here but I think it could definitely work.
We have declared the ideal generic on the `ObjectStore` value, so it doesn't
care if the object moves.

We can also use them to make VTables:

```
type VTable<T: ideal type> struct {
    data: &T;
    f: fn(&T);
}
```

An ideal type can only be used behind a pointer or as an argument to a function.

Unlike regular generics, ideal generics do not need to be known at time-of-call
in order to be utilized because the ideal value cannot affect their sizes.

- Ideal generic values: `actual` means the value must be the same one that 
created the ideal generic. It follows moves.
- Ideal generic types: must be used behind a reference.

## Patterns

Patterns are like Rust enums:

```evg
type Option<T> pattern {
    Some(T),
    None
}
```

A `match` takes a place, names one arm per variant (or `_`), and binds the
payload by moving it out of the place. It must be exhaustive. `value is Ok`
tests a variant and `value as Ok` extracts the payload once the variant is
proven; `match` is sugar over those two.

```evg
fn area(figure: Shape) -> usize {
    match figure {
        Circle(radius) => 3 * radius * radius,
        Square(side) => side * side,
        Empty => 0,
    }
}
```

Except that you can choose how to implement them. This is to get around silly
compiler optimizations:

```evg
type OptionPointerlike<T> T | Null 
    where 
        T is PointerLike &&
        self == Null::value() <=> typeof(self) == Null;

impl<T> Option<T> for T where T is PointerLike with OptionPointerLike<T> {
    // you need to prove one and only one variant is active at a time
    fact single_variant_active: ...;

    impl Some {
        fact active: self != Null::value();
        
        fn make(t: T) -> Self {
            Self(t)
        }

        method& is() -> bool where result <=> active {
            *self != Null::value()
        }

        method& get() -> T where active {
            self as &T
        }
    }

    impl None {
        fact active: self == Null::value();

        fn make() -> Self {
            Self(Null::value())
        }

        method& is() -> bool where result <=> active {
            *self == Null::value()
        }

        method& get() -> () where active {
            ()
        }
    }
}
```

## How it works

Evergreen keeps:

- An immutable list of planes. Each plane is an immutable tree where each node
has a type. The tree is sparse, for instance an array of 1000000 items can be
sparsely represented.
- An immutable dag of facts. Facts depend on each other and may point into 
planes to prove things.

These are updated at each code point. They are "immutable" because of the "old"
directive which lets us point back in time to older states of the program to
prove things.

## Reference permissions

References can be declared as &const in a function to guarantee that they 
cannot modify the pointees.

## Proof language

`prop`: a proposition (not yet proven).
`fact`: a proven proposition
`prove`: the act of proving a `prop` into a `fact`.

```evg
prop three_plus_one_equals_four: 3 + 1 == 4;
fact x = prove(three_plus_one_equals_four) by {omega};

prop two_plus_two_equals_four: 2 + 2 == 4;
fact y = prove(two_plus_two_equals_four) by {omega};

prop three_plus_one_equals_two_plus_two = 3 + 1 == 2 + 2;
fact z = prove(three_plus_one_equals_two_plus_two) by {
    // in a proof we apply steps (with the implication arrow)
    // and then can use those sequentially. may need ur help nailing these down
    right(x) == right(y) => left(x) == left(y);
    left(x) == left(y) => 3 + 1 == 2 + 2;
}
```

The `trustme` operation can imply anything:

```evg
type x: usize = 10;
fact x == 9 by {trustme};
```

### Propositions with parameters

`prop name(params) = proposition;` names a proposition over places and
values. A call `name(args)` inside a proposition expands the body with the
arguments substituted. A `prop` may mention itself; then a call becomes an
atom and the checker records its one-step unfolding (two levels deep), so a
recursive definition over a length is used the way the loop that walks it is
written:

```evg
pub prop utf8(bytes, len) = len == 0
    || (1 <= len && bytes[len - 1] < 128 && utf8(bytes, len - 1))
    || (2 <= len && two(bytes[len - 2], bytes[len - 1]) && utf8(bytes, len - 2))
    || ...;
```

A proposition may call a `prop` but not a function. A function call in a
`where`, `ensures`, `fact` or `forall` would never be executed, so a
function that loops forever with `ensures false` would let the checker
assume anything; with no such calls, a function that never returns is simply
never observed, and runtime functions need no termination proof. Conditions
of `if` and `while` are executed and may call freely. Lemmas are ghost code,
so inside them calls to functions are rejected as well.

### Lemmas

`lemma name(measure: integer, ...) where ... ensures ... { body }` is a
function that exists only for the checker; calls to it are erased. Its first
parameter is the induction measure: a recursive call must pass a strictly
smaller nonnegative value, and the callee's `ensures` is the induction
hypothesis. `integer` parameters are allowed and machine integers coerce to
them; `if` may branch on a proposition inside a lemma. Writing the proof as
a case analysis that returns in every case keeps each obligation small.

```evg
pub lemma utf8_prefix(n: integer, a: &array_head(type: u8, n: ideal n), b: &array_head(type: u8, n: ideal n))
    where 0 <= n
    where forall(i: integer) where 0 <= i && i < n { a[i] == b[i] }
    ensures utf8(a, n) => utf8(b, n)
{
    if n == 0 {
        return;
    }
    if a[n - 1] < 128 {
        utf8_prefix(n - 1, &a[0..n - 1], &b[0..n - 1]);
        return;
    }
    ...
}
```

## Loops and bits

`while` loops carry the `fact`s stated before them as invariants. `break`
leaves the loop keeping only those facts; `continue` restarts it, and both must
re-establish the facts first. `&`, `|`, `^`, `<<` and `>>` are the usual
bitwise operators on machine integers; a shift by a constant is exact
multiplication or division in proofs, other bit operations are opaque to the
prover beyond their machine range.

## Standard library

`std` is written in Evergreen and verified like any program. `std::alloc`
holds the `Allocator` trait and `Global`, a size-class allocator over the raw
primitives in `std::mem` and the per-target system layer `std::sys`.
`std::vec::Vec`, `std::rc::Rc`, `std::option::Option` and `std::result::Result`
follow the examples above; the allocator's `try_resize` promises only that
elements keep their value (for union-typed elements that includes which
member they hold) and that the head is longer. `std::slice::Slice<T>` is a length
with a borrowed run `&array_head(type: T, n: ideal self.len)`, and `std::str`
defines `str = Slice<u8>`; literals have that type and are assumed to be valid
UTF-8, and `&bytes[low..high]` borrows a run whose length the type carries. `std::str` also defines the recursive proposition `utf8`, the
refinement `Utf8 = str where utf8(self.data, self.len)` with
`Utf8::validate`, and the lemmas `utf8_prefix`, `utf8_concat` and
`utf8_ascii`. `std::string::String` owns a `Vec<u8>` whose bytes are valid
UTF-8 by invariant: `String::from` and `push_str` take a `str` known to be
valid, `push_usize` appends decimal digits, and `std::fs::read_file`
validates what it reads. `std::io` prints, `std::fs` opens, reads, writes and
removes files, and `std::map::HashMap` is an open-addressing table over
`std::hash::{Hash, Eq}`. The map's invariant `fulls(self.slots, self.cap,
self.len)` is a recursive `prop` counting the full slots, so `len` is the
number of entries by construction; `insert`, `remove` (which shifts later
entries back into the hole) and `grow` maintain it with two lemmas,
`fulls_same` and `fulls_flip`, each call site taking an `ideal let` snapshot
of the slots before the write. The shifting loop body is its own function,
`move_entry`, so that the loop's back edge sees only a contract.

## Self-hosting

`selfhost/` is the compiler written in Evergreen, one directory module:
`lexer.evg` turns a `str` into `Vec<Lexed>`, `ast.evg` mirrors the syntax
tree (variants carry one struct payload each; `Box<Expr>` for single
children, `Vec` for lists), `parser.evg` is a recursive-descent parser
whose `fail` records the first error and leaves every later call a no-op,
`printer.evg` prints a module back as source, `model.evg` holds the lowered
program (types, declarations, namespaces), `scope.evg` resolves paths and
lowers type expressions, and `resolve.evg` collects every module's items and
lowers their declarations, `types.evg` and `layout.evg` port the type helpers
and memory layouts, `lower.evg` lowers functions to the IR in `ir.evg`, and
`asm.evg`, `x86.evg` and `elf.evg` assemble x86-64 code into an ELF image.
The driver is split by concern: `command.evg` turns the arguments into a
`Command`, `load.evg` reads the target file, the standard library tree and
the program (one file or a directory) into modules, `report.evg` prints
diagnostics and summaries, `proofs.evg` replays obligation dumps,
`text.evg` holds the `str` helpers, and `main.evg` matches on the command:

```
evg print <file>                 echo the parsed module
evg resolve <path>               report how many items were lowered
evg check <path>                 report diagnostics and the obligation count
evg build <path> -o <output>     write an executable
evg proofs <file>                replay an obligation dump
```

`--std <directory>` and `--target <file>` default to `std` and
`targets/x86_64.evg` under the current directory. Arguments come from
`std::env`: the entry stub stores the initial stack pointer at
`RUNTIME + 1024`, and `count()`/`arg(i)` read `argc` and `argv` from
there. Directories are listed with `std::fs::list` over `getdents64`.
Every step returns a `Result`, so a failure is a value, not an output
parameter, and nothing is dropped by hand.

`tests/selfhost.rs` builds the self-hosted compiler with the Rust compiler
(stage 1) and runs it like any other compiler: it compares its resolver
with the Rust one, runs the examples it builds, and bootstraps it: stage 1
builds stage 2, and stage 2 builds a byte-identical stage 3. The
self-hosted checker lives in `check.evg`, `planes.evg`, `facts.evg`,
`tags.evg`, `frame.evg`, `eval.evg`, `desugar.evg`, `exec.evg`,
`calls.evg` and `conform.evg`, one concern per file, and keeps the Rust
diagnostics verbatim so `tests/selfhost.rs` can compare both checkers'
diagnostics and obligation counts file by file; `workers.evg` runs it on
one thread per CPU. Its prover is `term.evg` (terms and propositions),
`congruence.evg` (congruence closure), `linear.evg` (exact rational simplex
with branch and bound over `std::bigint` and `std::rational`) and
`search.evg` (the tableau). With `EVG_OBLIGATIONS=<file>` the Rust checker
appends every obligation it proves as S-expressions, and `evg proofs
<file>` replays such a file, which is how `tests/selfhost.rs` checks that
both provers reach the same verdicts.

The resolver's methods share one frame contract, the module-level
`prop kept(before, after)`: namespaces and module paths keep their length,
the declaration tables never shrink. Every mutating method `ensures
kept(old(self.program), self.program) || panic`, and a loop that calls such
methods restates it as a scoped fact over an `ideal let entry = self.program`
snapshot, so a guard like `id < self.program.types.length()` still holds
after the calls that follow it.

## Outcomes and panics

An `ensures` clause is a predicate over how the function ends. `panic` names
the panicking outcome; on a panic every atom about the post state (`result`,
a `&mut` target, `self` of a `mut method&`) is false. A function without
`ensures` promises nothing, so it may panic; an `ensures` that never mentions
`panic` forbids panicking. To prove a program never panics
give `main` an `ensures`, because then every callee must be shown not to panic
in the state it is called from.

```evg
impl<T, E> Result<T, E> {
    pub method or_panic() -> T
        ensures match old(self) {
            Ok(x) => result == x,
            Err(_) => panic,
        }
    {
        if self is Ok { self as Ok } else { panic() }
    }
}

pub mut method& push(t: T)
    ensures (self.data[old(self.len)] == t && self.len == old(self.len) + 1) || panic
```

`match` in a proposition takes a pattern value, binds payloads, and must be
exhaustive. Calls into functions without `ensures` use a whole-program
approximation: such a function may panic if its body can reach `panic()`,
where free and associated calls are resolved exactly and method calls by
name among methods.

## Undefined behavior

- Overflow/Underflow
- Concurrent writes to a plane

^ These are allowed, granted that the results are not in a proof.

## Aliasing

Pointer arguments into a function cannot currently alias. This means their
planes are completely nonoverlapping (only applies to references, applies all
the way down the tree).

## Mutability

Compiler tracks what memory is changed because it knows what plane everything
is in.

A function can modify anything in scope, it is not limited to reference params.

## Plane tracing

Typically this is easy, but in the following scenario:

```evg
fn max(a: &usize, b: &usize) -> &usize {
    if *a > *b { a } else { b }
}
```

In this case the compiler will, by default, track the resultant value as coming
from "both planes". It will track all possible planes. However we could write

```evg
fn max(a: &usize, b: &usize) -> &usize ensures plane(*result) == plane(*a) <=> *a > *b {
    if *a > *b { a } else { b }
}
```

## Built in pointer types:

- `*T`: a raw pointer to a `T`. The compiler knows it points at a `T`, but nothing borrows it: whoever holds a `*T` is responsible for cleaning it up, so a `*T` never appears on its own; it is always wrapped in `unique` or `shared`
- `array_head(type: T, n: ideal len)`: a raw pointer to the head of a run of `len` elements. Like `*T` it only exists behind a pointer wrapper or a reference; there is no unsized element type
- `unique(*T, allocator: ideal a)`: noncopiable owning pointer type
- `shared(*T, allocator: ideal a)`: copiable owning pointer type. every copy raises `share_count`, every copy that dies lowers it; the pointer can be turned back into a `unique` once `share_count == 1` is proven
- `unique(array_head(type: T, n: ideal len), allocator: ideal a)` and the `shared` form: owned runs
- `&array_head(type: T, n: ideal len)` and `&mut array_head(type: T, n: ideal len)`: borrowed runs of `len` elements, what `&a[low..high]` produces. `std::slice::Slice<T>` pairs a run with its length as a plain struct and `str` is its byte form
- `&T`, `&mut T`, `&const T`: borrowed, certainly someone else's; see References

## Threads

A thread runs a task: a value whose type implements `std::thread::Task`.
`spawn(task)` moves the task to a new thread, which calls `run` on it once;
`join()` consumes the `Thread<T>` handle, waits for `run` to return and
gives the task back, with whatever `run` wrote into it. That is the whole
interface. Nothing is shared between threads: `spawn` requires
`T is Sendable`, a builtin tag that holds for machine types, structs and
patterns whose members are sendable, and `unique` pointers to sendable
pointees. References and `shared` pointers are never sendable, so a task
cannot borrow anything from the thread that spawned it and two threads can
never hold the same plane. Writes from two threads to one plane are
undefined behavior, and the type rule is what makes them impossible.
`Thread<T>` has no `Drop`, so a spawned thread must be joined.

```evg
type Counter = struct {
    values: Vec<usize>;
    seen: usize;
};

impl Task for Counter {
    mut method& run() ensures true || panic {
        self.seen = self.values.length();
    }
}

let thread = spawn(Counter {values: values, seen: 0});
let counter = thread.join();
```

`Task::run` declares `ensures true || panic`: a task may panic, and a panic
in any thread ends the whole process (the runtime exits with `exit_group`).

The runtime is small. On x86-64 `std::thread::start` is an intrinsic that
maps a 256 MiB stack, writes the task's address into the new stack as the
receiver argument, calls `clone` with the thread flags
(`CLONE_VM | CLONE_FS | CLONE_FILES | CLONE_SIGHAND | CLONE_THREAD |
CLONE_SYSVSEM | CLONE_PARENT_SETTID | CLONE_CHILD_CLEARTID |
CLONE_CHILD_SETTID`) and, in the child, calls the task's `run`, unmaps its
own stack and exits the thread. The control word the kernel writes the
thread id into lives in a `unique` cell owned by the handle; it is cleared
and its futex woken when the thread exits, and `join` waits on it with
`futex`. The kernel writes that word behind the type system, so the checker
may assume nothing about it. That is what the `Volatile` tag says, and the
control word is declared with it:

```
type Word = usize where Self is Volatile;

type Cell = struct {
    word: Word;
};
```

`Volatile` is a builtin tag for a plain alias of a machine type: no facts,
no struct, no pattern. A volatile place is read and written like any other,
but the checker assumes nothing about its value. Every read yields a fresh
value of the underlying machine type, so `cell.word` is a `usize` the
checker knows only the range of, and a write stores and then forgets what
was stored: `cell.word = 5; fact stable = cell.word == 5;` does not prove.
References and pointers to volatile places are ordinary ones (`&mut Word`,
`unique(*Word)`), and reading through them yields the machine type. Nothing
becomes volatile by crossing a thread boundary: a task is moved, so the
spawner can no longer see it and the thread owns it outright, and its facts
stay true on the other side. Volatile is for the words two parties can
reach at once. The self-hosted checker implements the rule; the Rust
checker accepts the tag and treats the word as ordinary data. The global
allocator guards each size class's free list, and the bump cursor, with
its own spin lock built on `std::mem::exchange` (an `xchg`), so every
thread may allocate and threads only wait on each other when they free
and claim blocks of the same size at the same moment. On wasm32
there are no threads: `spawn` runs the task inline and `join` returns at
once.

Both compilers check in parallel. The Rust checker gives every type, every
bodied function and every impl to a pool of worker threads, one `Checker`
per worker, and reports diagnostics in declaration order; `EVG_THREADS=n`
sets the pool size and `EVG_OBLIGATIONS` forces one worker so the dump
stays in order. Within a unit the Rust checker does not prove as it walks:
each obligation is recorded with the hypotheses in force and the walk goes
on as if it held, and when the unit ends its obligations are proved on as
many threads as are idle, with the earliest failure in walk order reported.
Terms are reference counted atomically so an obligation can move between
threads. The self-hosted checker proves as it walks: its terms are owned
trees, so sending an obligation to another thread means copying every
hypothesis, which costs about as much as the proof itself. The self-hosted checker spawns one `Worker` task per CPU
(`std::thread::available_parallelism`), each of which loads and resolves
the program for itself, since a `&Program` cannot cross a thread, and
checks every `stride`-th type and impl and every `stride`-th function in
order of body size, largest first, so no worker is left holding all the
big bodies; the driver merges the reports by unit.

## Stuffs

Use induction heavily. If a proof ever gets too hairy think, "how do I know 
this works?". It's usually through induction, not through some crazy long
proof. See old vec impls for examples of how to mess this up.

The proof checking must be "modular" - meaning that we can check a function
and the contracts of its calling code to see if it's correct.

## Proof caching

Re-checking `std` on every build is the slow part of the test suite. The fix
is a content-addressed cache: hash each obligation's hypotheses and goal
together with the prover version and remember on disk which obligations were
proved. A zero-knowledge proof is the wrong tool here: ZK hides the witness
from the verifier, but nothing is being hidden, and the cache's job is to skip
work this machine already did. If a third party ever has to trust a build
without re-running the checker, the right object is a proof certificate the
checker can replay cheaply, which is not zero-knowledge either.

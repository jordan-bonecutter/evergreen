# The Basics

Evergreen aims to be a language that makes the fewest assumptions, thereby
maximizing power to the programmer. This starts off with how Evergreen handles
basic types, in that it doesn't.

## Ideal vs Actual Types

Evergreen has a powerful compiler which allows for arbitrary code execution at
compile time. It does this via a concept of `ideal` types and functions.
A function or type being `ideal` simply means that it can neither be called
nor represented at runtime. This allows for more expressive and powerful
metaprogramming than generics, but Evergreen still has generics as many things
are more simply expressed using them. `ideal` functions can return actual 
values but may only operate on `ideal` arguments.

`ideal` functions all run at compile time and are "pure-ish". "Pure-ish" means
that any nonpure operations are guaranteed to only run once and then their
output is cached, so from the perspective of the compile-time metaprogram
they are pure. Because of this evergreen's compiler is essentially a sandboxed
functional programming language for generating the output program.

### Built-in Ideal Types

Evergreen has a few built-in `ideal` types:

- `Integer`: an arbitrary length type for numbers which can be expressed as a
  series of digits without any fractional part.
- `Rational`: an arbitary length type for numbers which can be expressed as
  the result of adding, subtracting, multiplying, and dividing any other 
  `Rational` or `Integer` number.
- `Char`: a unicode code point.
- `Byte`: an 8 bit integer. It is its own type, not an `Integer`. A written
  number such as `0x7F` is a `Byte` wherever one is expected. A computed
  `Integer` becomes one with `Byte::from(n)`, which fails if it does not fit,
  and `Integer::from(b)` goes back.
- `Boolean`: is either true or false.
- `Estr`: is an alias for `list<Char>` and represents strings at compile time.

### Ideal Composite Types

There are also 3 ways to make an ideal composite type:

- `list`: a series of values of the same type with an integer length.
- `struct`: a series of name-type mappings where each mapping must be present
  to instantiate the struct. A mapped value may be accessed via the `.`
  operator. These are product types.
- `pattern`: a series of name-type mappings where only one mapping must be present
  to instantiate the `pattern`. These are sum types.

`ideal` types cannot be mutated and cannot be borrowed, they may only be
copied. They may also not be dropped.

### Built-in Actual Types

Evergreen's built-in actual types are limited to "smart" pointers, which are
just these 3:

```evg
array_head(type: T, n: ideal usize) // This points at the head of an array of size
                                    // n. It is *not* a fat pointer. It is created
                                    // by calling the built in function array_head
                                    // and giving it a T and an ideal size. This
                                    // type is rather low level and it's preferrable
                                    // to use the slice type defined in the stdlib
                                    // for non-owned array data. However it is
                                    // necessary to use this type in Vec's definition
                                    // and in some other places.
                                    
owned(type: T where pointer(T))     // This restricts a raw pointer type (created
                                    // either from a * or an array_head) to have
                                    // a single logical owner. It may be borrowed
                                    // but only owned once.

shared(type: T where pointer(T))    // This allows a raw pointer type (created from
                                    // either a * or an array_head) to have many
                                    // logical owners. The number of owners can
                                    // be deduced from the compiler built-in
                                    // share_count function.
```

"Smart" is in quotes because these pointers are not smart in the way, say, 
Rust's `Rc` is smart. Rather, they are smart in that they annotate pointers
with extra data at compile time and are erased by runtime. These pointer types
are needed for implementing things like `Rc`, `Vec`, and friends safely in the
language.

Evergreen has one pre-defined type:

```evg
type bool = make_type(size: 1, alignment: 1)
    where list<Byte>::from(self) == [0] || list<Byte>::from(self) == [1];

ideal trait FromLiteral<L> {
    // proving this fact is part of the impl contract!
    fact lossless = forall(x: L) {
        Self::into(Self::from(x)) == x
    };

    ideal fn from(x: L) -> list<Byte>;
    ideal fn into(x: list<Byte>) -> L;
}

ideal impl FromLiteral<Boolean> for bool {
    ideal fn from(x: Boolean) -> list<Byte>
        ensures
            result.len() == 1 &&
            (x <=> result == [1]) &&
            (!x <=> result == [0])
    {
        if x { [1] } else { [0] }
    }

    ideal fn into(x: list<Byte>) -> Boolean
        where x.len() == 1
        ensures
            (result <=> x == [1]) &&
            (!result <=> x == [0])
    {
        x == [1]
    }
}
```

This is the real text of `core/core.evg`. The fact is written once, in the
trait, and the compiler proves it for every impl. `<=>` binds looser than
`&&`, so each one is parenthesized.

It also pre-defined `Result` and `Option`, since these are very useful in
defining other types.

An architecture should define:

```evg
type usize;
type u8;
type u16;
type u32;
type u64;

type isize;
type i8;
type i16;
type i32;
type i64;
```

### Ideal Composite Types

Ideal composite types may only contain other ideal types. Instances are 
immutable and cannot be borrowed.

## The `make_type` Primitive

Most languages have built in basic types. Evergreen does not, rather it has
a built in compiler function for creating a type:

```evg
extern ideal fn make_type(
    size: Integer,
    alignment: Integer,
) -> type;
```

Types should then implement the corresponding `ideal trait FromLiteral` so that
the compiler can create them from a literal. Here is `usize` on a 64 bit little
endian architecture:

```evg
type usize = make_type(size: 8, alignment: 8) where {
    Self is Whole;
    Self is Unsigned;
};

impl usize {
    const MIN: Self = 0;
    const MAX: Self = 18446744073709551615;
}

ideal impl TryFromLiteral<Integer> for usize {
    ideal fn try_from(x: Integer) -> Result<list<Byte>, estr>
        ensures result is Ok => (result as Ok).len() == size_of(Self)
    {
        if x < Self::MIN {
            return Err($"usize values must be >= {Self::MIN}");
        }
        if x > Self::MAX {
            return Err($"usize values must be <= {Self::MAX}");
        }
        Ok(little_endian(x, size_of(Self)))
    }

    ideal fn into(x: list<Byte>) -> Integer
        where x.len() == size_of(Self)
    {
        unsigned(x)
    }
}
```

The contract lives in the trait:

```evg
ideal trait TryFromLiteral<L> {
    fact lossless = forall(x: L) {
        let made = Self::try_from(x);
        made is Ok => Self::into(made as Ok) == x
    };

    fact bounded = forall(bytes: list<Byte>) where bytes.len() == size_of(Self) {
        Self::MIN <= Self::into(bytes) && Self::into(bytes) <= Self::MAX
    };

    ideal fn try_from(x: L) -> Result<list<Byte>, estr>;
    ideal fn into(x: list<Byte>) -> L;
}
```

Things to know:

- `MIN` and `MAX` are written once. `try_from` reads them, programs read
  them, and `bounded` proves they are honest: whatever 8 bytes a `usize`
  holds, `into` lands between them. That proof is what lets the solver assume
  `0 <= n` for any `n: usize`.
- In ideal code an actual constant is its written value, so `Self::MAX` there
  is the Integer 18446744073709551615 and no conversion runs.
- `Whole` and `Unsigned` are tags the machine uses to pick ops (see
  ARCHITECTURE.md).
- `estr` is `list<Char>`. `little_endian` and `unsigned` come from
  `core/bytes.evg`.

## Floats and `TryFromLossy`

A float cannot hold most numbers you can write. `0.1` has no exact binary
form, so making an `f64` from it has to round. That is a different promise
from `TryFromLiteral`, so it is a different trait:

```evg
ideal trait TryFromLossy<L> {
    ideal fn try_from(x: L) -> Result<list<Byte>, Estr>
        ensures result is Ok => Self::into(result as Ok) is Some;

    ideal fn into(x: list<Byte>) -> Option<L>;
}
```

- `try_from` may change the value. It still fails when nothing is close:
  `let x: f32 = 1e39;` is "this is too large for a 32 bit float".
- `into` returns an `Option` because not every float is a number: infinity
  and NaN have no `Rational`.
- There is no `lossless` fact, on purpose. What is checked instead is that
  every conversion picked the nearest float: `float_literal` in
  `core/floats.evg` carries that as an `ensures`, and an `ideal fn`'s
  `ensures` is checked on every call.

A machine's float types are two short impls:

```evg
pub type f64 = make_type(size: 8, alignment: 8) where Self is Float;

ideal impl BinaryFloat for f64 {
    ideal fn bits(x: list<Byte>) -> Integer {
        unsigned(x)
    }

    ideal fn bytes(bits: Integer) -> list<Byte> {
        little_endian(bits, size_of(Self))
    }
}

ideal impl TryFromLossy<Rational> for f64 {
    ideal fn try_from(x: Rational) -> Result<list<Byte>, Estr> {
        match float_literal(x, size_of(Self)) {
            Ok(bits) => Ok(Self::bytes(bits)),
            Err(reason) => Err(reason),
        }
    }

    ideal fn into(x: list<Byte>) -> Option<Rational>
        where x.len() == size_of(Self)
    {
        float_value(Self::bits(x), size_of(Self))
    }
}
```

`BinaryFloat` only says which byte is which; the IEEE 754 rules themselves
are in `core/floats.evg`, written once with exact `Rational` arithmetic.

A written number like `0.1` or `2.5e-3` is an exact `Rational` until it meets
a float type. `0.1 + 0.2 == 0.3` is true for written numbers and false once
they are `f64`s. See LOGIC.md.

A machine must also say how big a pointer is:

```evg
ideal impl RegisterMachine {
    ideal fn pointer_size() -> Integer {
        8
    }
    ...
}
```

## Raw Union Types

In order to implement types like `Result` we need raw unions. Raw unions let us
treat memory locations as either an instance of `T` or `U`. Let's see how we
might implement a `Result` type:

```evg
opaque type Result<T, E> = struct {
    payload: T | E;
    ok: bool;
} where ok <=> typeof(self.payload) == T;

impl<T, E> Result<T, E> {
    fn make_ok(t: T) -> Self {
        Self{payload: t, ok: true}
    }

    fn make_err(e: E) -> Self {
        Self{payload: e, ok: false}
    }
}
```

## Changing a Type with `as`

`x as U` gives the value in `x` the type `U`. The bytes stay as they are, so
no code runs. It compiles only when both of these hold:

- The type of `x` and `U` have the same shape.
- The value meets everything `U` requires. The compiler proves that where the
  `as` is written.

```evg
type Small = u8 where self < 10;

fn digit(d: Small) -> u8
    ensures result < 58
{
    48 + d as u8
}

fn main() -> isize {
    let seven: u8 = 7;
    digit(seven as Small) as isize
}
```

`seven as Small` has to prove `7 < 10`. `d as u8` has nothing to prove,
because a `u8` requires nothing a `Small` does not already have.

What is proven depends on what `U` adds:

| From | To | Proven |
| --- | --- | --- |
| `T` | `type U = T where ...` | the facts of `U` |
| `type U = T where ...` | `T` | nothing |
| `A \| B` | `A` | `typeof(x) == A` |
| `A` | `A \| B` | nothing |
| `unique(array_head(type: T \| shape(T), ...))` | `unique(array_head(type: T, ...))` | every element is a `T` |
| `unique(array_head(type: T, ...))` | `unique(array_head(type: T \| shape(T), ...))` | nothing |
| `&array_head(type: T \| shape(T), ...)` | `&array_head(type: T, ...)` | every element is a `T` |

Things to know:

- Nothing else changes a type. A `let` with a type, a `return`, an
  assignment, an argument and a struct field all take the exact type or
  are rejected.
- A value that cannot be copied moves into its new type, and the old name is
  gone, as with any other move.
- A struct or a pattern has its own shape, so two of them with the same
  fields still do not convert.
- An `array_head(type: T, ...)` holds a `T` in every element at all times.
  An element can be read, assigned or swapped with another `T`. It cannot be
  moved out or dropped. To take the elements apart, give the array the type
  `T | shape(T)` first. `std/default_vec/default_vec.evg` does both: `new_in` fills
  an array and then narrows it, `drop` widens it and then drops each element.
- Behind a reference an array can be narrowed and never widened. Whoever
  owns the array still relies on its type.
- Inside a proposition `as` only checks the shapes. Nothing is proven and
  nothing moves.

Three other things are written `as` and are not type changes:

- Between two number types it is a conversion. It runs the target's `cast`
  op and the bytes can change. When `U` is a number type with facts, the
  facts are proven after the conversion.
- `x as Full` on a pattern reads the payload of that variant.
- `unique(...) as shared(...)` and back change who owns the allocation.

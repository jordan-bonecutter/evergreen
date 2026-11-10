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
- `Char`: a unicode character.
- `Byte`: an 8 bit integer
- `Boolean`: is either true or false.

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

Evergreen has no built in actual types in the compiler, however it does have 
one pre-defined actual type:

```evg
type bool = make_type(
    size: 1,
    alignment: 1,
) where 
    list<byte>::from(self) == [0] && 
    list<byte>::from(self) == [1];

ideal impl FromLiteral<Boolean> for bool {
    // proving this fact is part of the impl contract!
    fact lossless = forall(x: Boolean) {
        bool::into(bool::from(x)) == x
    };

    ideal fn from(x: Boolean) -> list<Byte>
        ensures 
            result.len() == 1 &&
            x  <=> result == [1] &&
            !x <=> result == [0]
    {
        if x { [1] } else { [0] }
    }

    ideal fn into(x: list<Byte>) -> Boolean 
        where x.len() == 1
        ensures
            result  <=> x == [1] &&
            !result <=> x == [0]
    {
        x == [1]
    }
}
```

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
    size: Integer;
    alignment: Integer;
) -> type;
```

Types should then implement the corresponding `ideal trait FromLiteral` so that
the compiler can create them from a literal. Here is an example for `usize` on
a 64 bit big endian architecture:

```evg
type usize = make_type(
    size: 8,
    alignment: 8,
);

impl usize {
    const MAX: Self = 0xffffffffffffffff;
}

ideal impl TryFromLiteral<Integer> for usize {
    fact lossless = forall(x: Integer) {
        let result = try_from(x);
        result is ok => into(result as Ok) == x;
    };

    ideal fn try_from(x: Integer) -> Result<list<byte>, estr>
        ensures
            result is Ok => (result as Ok).len() == 8
    {
        if x < 0 {
            "usize values must be >= 0"
        }

        if x > Integer::from(Self::MAX) {
            $"usize values must be <= {Self::MAX}"
        }

        [
            x & 0xff,
            (x >> 8) & 0xff,
            (x >> 16) & 0xff,
            (x >> 24) & 0xff,
            (x >> 32) & 0xff,
            (x >> 40) & 0xff,
            (x >> 48) & 0xff,
            (x >> 56) & 0xff,
        ]
    }

    ideal fn into(x: list<byte>) -> Integer {
        // ... you get the idea!
    }
}
```

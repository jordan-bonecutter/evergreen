# Compiler Architecture

The compiler is very generic. It supports 3 types of backends:

- Register machines (modern CPUs)
- Stack machines (WASM)
- Transpilers

Each of these define the basic types they support (should be the types defined
in BASICS.md, otherwise the program probably won't compile due to missing 
types). Then it defined operations on those basic types and how to emit them.
From this the compiler can generate code.

Register machines and stack machines are built. Transpilers are not yet.

## The compiler knows no machine and no operating system

There is no x86, ARM, WASM, ELF or Linux in the Rust source. A target is two
directories of Evergreen, a machine and a platform:

```
machines/aarch64/
    types.evg       the types, their tags, MIN and MAX
    literals.evg    how a literal becomes bytes
    asm.evg         the registers and instruction encodings
    machine.evg     what kind of machine this is, and its pointer size
    ops.evg         +, -, <, as, ... on integers
    floats.evg      the same on f32 and f64
    memory.evg      raw load, store, exchange

platforms/linux/
    elf.evg         the file format
    sys.evg         std::sys, the part every machine shares
    aarch64/        std::sys for one machine: entry, panic, system calls
    x86_64/
```

`evg build program.evg --target aarch64-linux` loads `machines/aarch64`, then
`std`, then `platforms/linux` together with `platforms/linux/aarch64` as the
module `std::sys`, then your program. A platform supports a machine by having
a directory for it; `x86_64-web` is an error because `platforms/web/x86_64`
does not exist.

Built today: `x86_64-linux`, `aarch64-linux`, `wasm32-web`.

The pieces the compiler asks for are all `ideal fn`s, so "generating code"
means "running the target's Evergreen at compile time and writing down the
bytes it returns". `core/` holds what every target shares: the traits below,
`bool`, byte helpers like `little_endian`, and an exact model of IEEE 754
floats.

## The pipeline

```
source ──parse──► AST ──resolve──► program ──check──► proven program
                                      │                     │
                                 ideal world            lower to IR
                              (ideal fns, impls,            │
                               consts, the target)     machine driver ──► bytes
                                      ▲                     │
                                      └── asks the target ──┘
```

- **Ideal world** (`src/ideal`). Every `ideal fn`, `ideal impl`, `ideal trait`
  and ideal constant, from every file. A small interpreter runs them. Its
  `where` and `ensures` are checked on every call it makes.
- **Check** (`src/check`, `src/logic`). Proves every obligation in runtime
  code. See LOGIC.md.
- **Lower** (`src/codegen/lower.rs`). Turns functions into a tiny IR that
  only talks about two values, a frame, and memory.
- **Machine driver** (`src/codegen/register.rs`, `stack.rs`). Walks the IR.
  For each instruction it calls the target.

## Saying what kind of machine you are

A machine inhabits exactly one kind by implementing its trait once, with no
`for`:

```evg
ideal impl RegisterMachine {
    ideal fn pointer_size() -> Integer {
        8
    }

    ideal fn registers() -> list<Register> {
        [RAX, RBX, RCX, RDX, RSI, RDI, R8, R9, R10, R11]
    }

    ideal fn move(to: Register, from: Register) -> list<Byte> {
        rex(true, from, to) ++ [0x89] ++ direct(from.code, to)
    }

    ...
}
```

The traits live in `core/core.evg`. The compiler refuses a machine that
implements neither, or that is missing a function.

Every machine must say its `pointer_size()`. References, `unique`, `shared`
and `Null` are that many bytes: 8 on x86_64 and aarch64, 4 on wasm32. It is
separate from `usize`, which is just another type the machine defines.

The platform inhabits the matching trait the same way:

```evg
ideal impl RegisterPlatform {
    ideal fn start(main: Integer) -> list<Byte> { ... }
    ideal fn panic() -> list<Byte> { ... }
    ideal fn program(code: list<Byte>) -> list<Byte> {
        elf(0xB7, code)
    }
}
```

`RegisterPlatform` is the entry code, the panic routine and the file format.
`StackPlatform` is `panic`, where data lives, and the module with its
imports.

### Register machine

The target lists its registers. The compiler keeps its two working values in
the first two, uses the third for counts and the fourth as a spare. The rest
belong to ops.

It then answers questions like:

| Function | Meaning |
|---|---|
| `constant(to, value)` | put a number in a register |
| `literal(to, bytes)` | put a literal's bytes in a register |
| `load(to, base, offset, size)` / `store(base, from, size)` | memory |
| `load_frame` / `store_frame` / `frame_address` | the current frame |
| `push` / `pop` / `grow_stack` / `shrink_stack` | the stack |
| `add` / `multiply` / `equal` / `unequal` | word math the compiler itself needs for addresses and tags |
| `copy(to, from, count)` | move bytes |
| `enter(frame)` / `leave()` | function entry and exit |
| `call(distance)` / `jump(distance)` / `jump_if_zero(r, distance)` / `address(to, distance)` | control flow |

A distance is measured from the end of the code that mentions it. The
compiler asks once with `0` to learn the size, lays everything out, then asks
again with the real distance. So these encodings must not change size.

### Stack machine

No registers. Every answer is code that pops its inputs and pushes its
output.

| Function | Meaning |
|---|---|
| `constant(value)` / `literal(bytes)` | push |
| `get(local)` / `set(local)` | locals: 0 is the argument, 1 the frame, 2 and 3 the compiler's two values, the rest are spill slots |
| `frame()` / `stack()` | push the frame or stack address |
| `address()` | turn the word on top into a memory address |
| `load(size)` / `store(size)` / `copy()` | memory |
| `add()` / `multiply()` / `equal()` / `unequal()` | word math |
| `when(then, otherwise)` | pop a word, run one arm |
| `repeat(test, body)` | loop while `test` leaves a non-zero word |
| `branch(depth)` | leave `depth` enclosing blocks; `when` is one deep, `repeat` is two (0 continues, 1 breaks) |
| `routine(frame, slots, body)` | a function |

Control flow is nested code instead of jumps, so there are no distances.

### Transpiler

Planned as the third trait: values are text, an op returns an expression,
`when` and `repeat` return statements, `program` returns a source file.

## Ops

An op is a function whose body does not run. It says what to emit.

```evg
pub op add<T: Whole>(a: T, b: T) -> T
    ensures (T::MIN <= a + b && a + b <= T::MAX) => result == a + b
{
    mov_rr(result, a) ++ alu(ADD, result, b)
}
```

- The header is a normal contract. The checker uses it: `x + y` on a `usize`
  means exactly what this `ensures` says, no more. It is trusted, like
  `trustme`.
- The body is ideal code. On a register machine each parameter name and
  `result` is the `Register` holding it. On a stack machine the operands are
  already on the stack and the body is just the instruction: `[0x7C]`.
- `a + b` looks for `op add`, `a < b` for `op lt`, `x as T` for `op cast`,
  and so on (`sub mul div rem and or xor shl shr neg eq ne le gt ge`).
- Ops are picked by type. `T: Unsigned` and `T: Signed` are tags the machine
  puts on its types, which is how one `div` handles every unsigned type.
  `size_of(T)` is available in the body.

When an op's whole contract is `ensures result == f(...)`, that is its
definition: the checker uses `f(...)` itself as the result instead of an
unknown value with a fact about it. Float ops are written this way, with `f`
an `ideal fn` from `core/floats.evg`:

```evg
pub op add<T: Float>(a: T, b: T) -> T
    ensures result == float_sum(a, b)
{
    float_binary(0x58, result, a, b, size_of(T))
}
```

Floats travel in ordinary registers as bit patterns; the op moves them into
float registers, computes, and moves the answer back.

When an instruction needs particular registers, pin them:

```evg
pub op div<T: Unsigned>(a: T in RAX, b: T) -> T in RAX clobbers [RDX]
    ensures b != 0 => result == a / b
{
    ZERO_RDX ++ divide(b, 6)
}
```

Everything not pinned gets its own free register, never one that is pinned or
clobbered.

System calls are ops too. They live in the platform, per machine, because
both the numbers and the registers differ (`platforms/linux/x86_64`):

```evg
pub op write(fd: isize in RDI, buf: &const u8 in RSI, len: usize in RDX) -> isize in RAX clobbers [RCX, R11]
    ensures result <= len as isize
{
    system_call(1)
}
```

## What is still fixed in the compiler

- Values are at most 8 bytes in a register; bigger things live in memory. A
  pattern's tag is 8 bytes.
- Arguments and results travel through memory. A function receives one
  pointer.
- Locals sit below the frame address, arguments 16 bytes above it.
- `==` and `<` on integer types mean "compare the Integers". The target only
  says how to emit them.
- The allocator's five pointer-juggling primitives in `std/alloc` are
  compiler intrinsics.
- An op cannot name anything outside itself. Windows needs that: its system
  calls go through an import table.

## Adding a machine

1. Copy the closest directory in `machines/`.
2. Rewrite `asm.evg` and `machine.evg`.
3. Rewrite the bodies in `ops.evg` and `memory.evg`. Change a contract only
   if the machine really behaves differently.
4. Add `platforms/<platform>/<machine>/` for each platform it should run on.

aarch64 was added this way with no change to the compiler.

## Adding a platform

1. Make `platforms/<name>/` with the shared part of `std::sys`.
2. For each machine, add `platforms/<name>/<machine>/` with the platform
   trait (`start`, `panic`, `program`) and the system ops.
3. If programs need a host to run, add `run.mjs`; `evg run` hands it the
   output file. Otherwise `evg run` executes the file, through
   `qemu-<machine>` when the machine is not the host's.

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

## The compiler knows no machine

There is no x86 and no WASM in the Rust source. A target is a directory of
Evergreen files:

```
targets/x86_64/
    types.evg       the types, their ranges, MIN and MAX
    literals.evg    how a literal becomes bytes
    asm.evg         the registers and instruction encodings
    machine.evg     what kind of machine this is
    ops.evg         +, -, <, as, ...
```

`evg build program.evg --target targets/wasm32` loads that directory, then
`std`, then your program. The pieces the compiler asks a target for are all
`ideal fn`s, so "generating code" means "running the target's Evergreen at
compile time and writing down the bytes it returns".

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

A target inhabits exactly one kind by implementing its trait once, with no
`for`:

```evg
ideal impl RegisterMachine {
    ideal fn registers() -> list<Register> {
        [RAX, RBX, RCX, RDX, RSI, RDI, R8, R9, R10, R11]
    }

    ideal fn move(to: Register, from: Register) -> list<Byte> {
        rex(true, from, to) ++ [0x89] ++ direct(from.code, to)
    }

    ...
}
```

The traits live in `core/core.evg`. The compiler refuses a target that
implements neither, or that is missing a function.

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
| `panic()` / `start(main)` / `program(code)` | the panic routine, the entry code, the file format |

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
| `routine(frame, slots, body)` / `program(routines, main, result, data)` | a function, the module |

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
- Ops are picked by type. `T: Unsigned` and `T: Signed` are tags the target
  puts on its types, which is how one `div` handles every unsigned type.
  `size_of(T)` is available in the body.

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

System calls and raw memory access are ops too. They live in
`std/sys/<target>.evg`:

```evg
pub op write(fd: isize in RDI, buf: &const u8 in RSI, len: usize in RDX) -> isize in RAX clobbers [RCX, R11]
    ensures result <= len as isize
{
    system_call(1)
}
```

## What is still fixed in the compiler

- Values are at most 8 bytes in a register; bigger things live in memory.
- Arguments and results travel through memory. A function receives one
  pointer.
- Locals sit below the frame address, arguments 16 bytes above it.
- `==` and `<` on integer types mean "compare the Integers". The target only
  says how to emit them.
- The allocator's five pointer-juggling primitives in `std/alloc` are
  compiler intrinsics.

## Adding a target

1. Copy `targets/x86_64`.
2. Rewrite `asm.evg` and `machine.evg` for your machine.
3. Rewrite the bodies in `ops.evg`. Change a contract only if your machine
   really behaves differently.
4. Add `std/sys/<name>.evg` for talking to the outside world.

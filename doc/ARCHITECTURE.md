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
    types.evg       the types, MIN and MAX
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

Built today: `x86_64-linux`, `aarch64-linux`, `x86_64-windows`, `wasm32-web`,
`cil-dotnet`.

The pieces the compiler asks for are all `ideal fn`s, so "generating code"
means "running the target's Evergreen at compile time and writing down the
bytes it returns". `core/` holds what every target shares: the traits below, `bool`, what each
operator means, byte helpers like `little_endian`, and an exact model of
IEEE 754 floats.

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
  and ideal constant, from every file. An ideal function or constant belongs
  to the module it is written in, like any other item. A name is looked up in
  its own module, then in what that module imports with `use`, then in the
  machine, then in core. `module::name` always works. So a program may call
  its own function `word` even though the machine has one too. Ideal types,
  their variants and ideal traits are still one shared namespace. All of it is type checked when it is
  loaded, including code no program happens to run, and every registration is
  checked against its emitter. Then a small interpreter runs it. `where` and
  `ensures` are checked on every call it makes.
- **Check** (`src/check`, `src/logic`). Proves every obligation in runtime
  code. See LOGIC.md.
- **Lower** (`src/codegen/lower.rs`). Turns every function `main` reaches
  into the level 1 IR (`src/codegen/core.rs`), once per set of type
  arguments. It does not work out the type of any expression: the checker
  records each one as it proves the function, and lowering reads them. So a
  program is always checked before it is lowered. Lowering still decides
  which function a call reaches, because that depends on the type arguments. Level 1 is deliberately small. Its only types are a size and an
  alignment. Pointers are untyped and every read says how many bytes it
  reads. Drops are already written out as plain calls. What is left is
  locals, memory, ops, calls, `if`, `switch` and `loop`. A `match` is one
  `switch` on the tag. `EVG_IR=1` prints it.
- **Fold** (`src/codegen/fold.rs`). Works out what is already known. A
  number assigned once to a local replaces every read of it, and an op on
  known numbers is computed from the op's own contract.
- **Prune** (`src/codegen/prune.rs`). Removes what cannot matter from
  level 1: branches whose condition is known, code after a `return`, stores
  nobody reads, calls to functions that do nothing, and then every function
  and string nothing reaches any more. Fold and prune repeat until neither
  finds anything.
- **Stack code** (`src/codegen/stack/`). For a stack machine, level 1
  becomes stack code: every value is pushed, every instruction pops its
  inputs, and locals live in a frame in memory. Each instruction is one
  function of the machine's trait, so `src/codegen/stack.rs` only walks it
  and asks the target.
- **Register code** (`src/codegen/register/`). For a register machine, level
  1 becomes flat code with labels and jumps over as many registers as it
  likes. An allocator then gives each of those a real register from
  `registers()`, puts every op's operands and result where its registration
  says, moves anything else out of the registers the op destroys, and spills
  to the frame when it runs out. Locals still live in the frame: only the
  values inside one statement ride in registers. Each instruction is one
  function of the machine's trait, so `src/codegen/register.rs` only walks it
  and asks the target.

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

The target lists its registers, and the compiler uses all of them. The first
one also carries the address a result goes to when a function is called.

It then answers questions like:

| Function | Meaning |
|---|---|
| `constant(to, value)` | put a number in a register |
| `literal(to, bytes)` | put a literal's bytes in a register |
| `load(to, base, offset, size)` / `store(base, from, size)` | memory |
| `load_frame` / `store_frame` / `frame_address` | the current frame |
| `grow_stack` / `shrink_stack` | the stack |
| `narrow(to, size)` | keep the low `size` bytes of a register |
| `add` / `multiply` / `equal` / `unequal` | word math the compiler itself needs for addresses and tags |
| `copy(to, from, count)` | move bytes |
| `enter(frame)` / `leave()` | function entry and exit |
| `call(distance)` / `jump(distance)` / `jump_if_zero(r, distance)` / `address(to, distance)` | control flow |

Each of these may be handed any registers, and may change only the one it
is told to write (`to`). `copy` writes none, so it must leave every register
as it found it. An op is different: it says what it needs with `operands`,
`result` and `clobbers`, and may destroy its own operands.

A distance is measured from the end of the code that mentions it. The
compiler asks once with `0` to learn the size, lays everything out, then asks
again with the real distance. So these encodings must not change size.

### Stack machine

No registers. Every answer is code that pops its inputs and pushes its
output.

| Function | Meaning |
|---|---|
| `constant(value)` / `literal(bytes)` | push |
| `frame()` / `stack()` / `result()` | push the frame address, the outgoing-arguments address, or the address the result goes to |
| `address()` | turn the word on top into a memory address |
| `load(size)` / `store(size)` / `copy()` | memory |
| `narrow(size)` | keep the low `size` bytes of the word on top |
| `add()` / `multiply()` / `equal()` / `unequal()` | word math |
| `routine(frame, depth, body)` | a function, with the deepest the stack gets |

Scratch locals are the machine's own business: the compiler never asks for
one.

A stack machine also says how control flows, by implementing exactly one of
two more traits.

`Blocks`, for a machine whose control flow is nested code (WASM). There are
no distances:

| Function | Meaning |
|---|---|
| `when(then, otherwise)` | pop a word, run one arm |
| `choose(targets, arms, otherwise)` | pop a number `n` and run `arms[targets[n]]`, or `otherwise` when there is none: a jump table |
| `repeat(test, body)` | loop while `test` leaves a non-zero word |
| `branch(depth)` | leave `depth` enclosing blocks; `when` is one deep, `repeat` is two (0 continues, 1 breaks) |

`Jumps`, for a machine that jumps to offsets (.NET). Distances work as they
do for a register machine, so these encodings must not change size:

| Function | Meaning |
|---|---|
| `jump(distance)` | go there |
| `jump_if_zero(distance)` | pop a word, go there if it is zero |
| `jump_table(distances)` | pop a number `n` and go to `distances[n]`, or fall through when there is none |

### Transpiler

Planned as the third trait: values are text, an op returns an expression,
`when` and `repeat` return statements, `program` returns a source file.

## Ops

An op is a function the machine implements directly. It has three parts.

`core/ops.evg` says what it means, once, for every machine:

```evg
pub fn add<T: Whole>(a: T, b: T) -> T
    ensures (T::MIN <= a + b && a + b <= T::MAX) => result == a + b;
```

The machine writes an `ideal fn` that emits it, and joins the two with the
built-in `register_op`:

```evg
ideal fn emit_add_whole(result: Register, a: Register, b: Register) -> list<Byte> {
    mov_rr(result, a) ++ alu(ADD, result, b)
}

pub fn add<T: Whole>(a: T, b: T) -> T = register_op(emit_add_whole, atomic: true);
```

- The registration repeats the signature so it is clear which `add` it is,
  and takes core's contract. A registration that matches nothing core
  promises is an error. A machine that really behaves differently writes its
  own `ensures` on the registration, and that one is used.
- The contract is what the checker uses: `x + y` on a `usize` means exactly
  what that `ensures` says, no more. It is trusted, like `trustme`.
- An op core does not know about, like a system call, carries its contract
  on the registration.
- The emitter is plain ideal code with honest types. On a register machine it
  takes the `Register` holding the result, then one per operand. On a stack
  machine it takes nothing: the operands are already on the stack, so
  `emit_add_whole` is just `[0x7C]`.
- `a + b` looks for a registered `add`, `a < b` for `lt`, `x as T` for
  `cast`, and so on (`sub mul div rem and or xor shl shr neg eq ne le gt ge`).
- Registered functions with one name are picked by type. `T: Unsigned` and
  `T: Signed` are tags the machine puts on its types, which is how one `div`
  handles every unsigned type. An emitter that needs the size is generic and
  is passed as `emit_lt_signed::<T>`; inside it `size_of(T)` works.
- Two functions can share an emitter. On x86_64 `div` and `rem` both register
  `emit_divide_unsigned` and differ only in where the result is.

`register_op` takes the emitter and then, by name:

| Argument | Meaning |
|---|---|
| `operands: [Some(RAX), None]` | where each operand must be; `None` is anywhere |
| `result: Some(RAX)` | where the result appears |
| `clobbers: [RDX]` | registers the code destroys |
| `atomic: true` | whether other threads can see it half done. Required. |

```evg
pub fn div<T: Unsigned>(a: T, b: T) -> T = register_op(emit_divide_unsigned, operands: [Some(RAX), None], result: Some(RAX), clobbers: [RDX], atomic: true);
```

Everything not placed gets its own free register, never one that is named in
`operands`, `result` or `clobbers`. A stack machine has no registers, so
giving it any of those three is an error.

`atomic` is recorded on every op and nothing reads it yet. It is there for
threads: arithmetic is `true` because it touches no memory, a system call is
`false`, and `exchange` is `true` on x86_64 and aarch64 but `false` on
wasm32, where it is a load followed by a store.

When an op's whole contract is `ensures result == f(...)`, that is its
definition: the checker uses `f(...)` itself as the result instead of an
unknown value with a fact about it. Float ops are written this way, with `f`
an `ideal fn` from `core/floats.evg`:

```evg
pub fn add<T: Float>(a: T, b: T) -> T
    ensures result == float_sum(a, b);
```

Floats travel in ordinary registers as bit patterns; the emitter moves them
into float registers, computes, and moves the answer back.

System calls are registered the same way. They live in the platform, per
machine, because both the numbers and the registers differ
(`platforms/linux/x86_64`):

```evg
ideal fn emit_write(result: Register, fd: Register, buf: Register, len: Register) -> list<Byte> {
    system_call(1)
}

pub fn write(fd: isize, buf: &const u8, len: usize) -> isize
    ensures result <= len as isize
    = register_op(emit_write, operands: [Some(RDI), Some(RSI), Some(RDX)], result: Some(RAX), clobbers: [RCX, R11], atomic: false);
```

Any program can register its own op the same way.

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

## Windows

Windows has no stable system calls: a program calls `kernel32.dll` through an
import table the loader fills in. `platforms/windows` does that without any
help from the compiler, because the platform owns the whole file:

- `pe.evg` writes the executable. It puts the import table at a fixed
  address, so slot `k` is always at `import_address(k)`.
- An emitter calls a Windows function with one instruction that reads that
  slot: `call [import_address(WRITE_FILE)]`.
- `windows_call` wraps it in what the Windows calling convention wants: a 16
  byte aligned stack and room for the callee to spill its arguments.
- `sys.evg` builds the rest of `std::sys` in ordinary Evergreen on top:
  `open` picks `CreateFileA` arguments, `reserve` commits arena memory with
  `VirtualAlloc`.

To call another Windows function, add its name to `IMPORTS` and register an
op that calls its slot.

Not there yet: `std::env` sees no arguments, and listing a directory returns
an error.

## .NET

`cil-dotnet` builds a .NET assembly: `evg build program.evg --target
cil-dotnet -o program.dll`, then `dotnet exec --runtimeconfig
platforms/dotnet/runtimeconfig.json program.dll`.

- `machines/cil` is a stack machine with `Jumps`. Every word on the stack is
  a 64 bit integer. A float is its bits, and is turned into a real float only
  around the instruction that needs one.
- `platforms/dotnet/assembly.evg` writes the whole file: the PE headers, the
  metadata tables and every method body. Each Evergreen function is a global
  static method that takes the address its result goes to.
- The program uses none of .NET's objects. Its memory comes from `mmap`, its
  stack is a block of that memory, and pointers are plain integers. So the
  garbage collector has nothing of ours to trace, move or free: Evergreen's
  ownership still decides when memory is released.
- `std::sys` is the Linux one. Each system op calls the function of the same
  name in `libc` through P/Invoke, so files work as they do on Linux, and the
  assembly runs wherever a `libc` with those names exists.

Not there yet: `std::env` sees no arguments, and an error from the system is
`-1` rather than the negated error number.

## The compiler in Evergreen

`selfhost/` is the start of the compiler written in Evergreen, built by the
Rust compiler. So far it reads a program, resolves its names and runs its
ideal code.

```
evg build selfhost -o stage1
./stage1 print examples/vec.evg
./stage1 resolve examples/vec.evg --target x86_64-linux
./stage1 evaluate examples/vec.evg --target x86_64-linux
```

| Stage | Files | What it does |
|---|---|---|
| Parse | `lexer.evg`, `ast.evg`, `parser.evg`, `printer.evg` | Source text to a tree, and back to text. |
| Load | `load.evg`, `command.evg` | Reads core, the machine, std, the platform and the program as modules. |
| Resolve | `resolve.evg`, `scope.evg`, `names.evg`, `model.evg`, `world.evg`, `contracts.evg` | Turns names into the program model: types, functions, traits, impls, the ideal world, and each op with its contract from core. |
| Evaluate | `value.evg`, `evaluate.evg`, `operators.evg`, `conform.evg`, `literal.evg` | Runs ideal code: constants, literals, sizes, and the machine's emitters. |

Each stage has a test in `tests/selfhost.rs` that requires the same answer
from the Rust compiler:

- `print` parses a file and writes it back out. The Rust parser must read the
  same tree from the output as from the original, for every `.evg` file in
  the repository.
- `resolve` prints how many of each kind of item it found, the pointer size,
  and the signature of every function. The Rust resolver must give the same
  lines, for one program on each of the five targets and for `selfhost/`
  itself.
- `evaluate` prints the size of every made type, every ideal constant, about
  six hundred literals written to bytes and read back, and the bytes of every
  op's emitter for every made type. The Rust evaluator must give the same
  values and the same error messages, on each of the five targets. That is
  about 1,600 lines per target.

Like any Evergreen program, `selfhost/` only builds once the checker has
proven it safe.

The self-hosted evaluator differs from the Rust one in two ways:

- It finds an ideal name when it runs the code: the function's own module
  first, then what the module imports, then the machine, then core. The Rust
  compiler rewrites every name before it runs anything. The answers are the
  same.
- A list is copied when it is read, where Rust shares it.

Not done yet:

- The ideal type checker, and proving the facts in ideal traits. Those need
  the prover.
- Deep recursion in ideal code. Each ideal call uses about 16 KB of machine
  stack, so stage1 runs out near a thousand calls deep on a 16 MB stack. The
  machines and platforms in this repository go 19 deep. The cause is in the
  compiler, not the evaluator: a function's locals never share stack space,
  so a function with many branches has a very large frame.

## Adding a machine

1. Copy the closest directory in `machines/`.
2. Rewrite `asm.evg` and `machine.evg`.
3. Rewrite the emitters in `ops.evg`, `floats.evg` and `memory.evg`. Write a
   contract there only if the machine really behaves differently from core.
4. Add `platforms/<platform>/<machine>/` for each platform it should run on.

aarch64 was added this way with no change to the compiler.

## Adding a platform

1. Make `platforms/<name>/` with the shared part of `std::sys`.
2. For each machine, add `platforms/<name>/<machine>/` with the platform
   trait (`start`, `panic`, `program`) and the system ops.
`evg run` only runs programs built for the computer it is on. For any other
target, `evg build` and take the file there. `platforms/web/run.mjs` is the
host a WASM build needs: `node platforms/web/run.mjs program`.

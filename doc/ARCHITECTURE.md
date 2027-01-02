# Compiler architecture

The compiler is `compiler/`, about 15,000 lines of Evergreen. `seed/` is a
small Rust program whose only job is to compile it once: it parses, runs
ideal code and emits x86_64, and checks nothing.

```sh
cargo build --release --manifest-path seed/Cargo.toml
./seed/target/release/seed compiler/main.evg -o build/stage1
./build/stage1 compiler/main.evg -o build/stage2
```

`stage1` is the first compiler that verifies and borrow-checks, so `stage2`
is the first checked build. `./verify.sh` builds all three stages, requires
`stage2` and `stage3` to be the same bytes, and runs `tests/`, the Advent of
Code days and the wasm32 tests.

By default it opens no window and reaches no other machine: the X11 and
Wayland checks talk to stand-in servers in `examples/x11` and
`examples/wayland`. `EVG_WINDOWS=1` also runs them against the live X
server and compositor, opening windows; `EVG_ONLINE=1` lets the TLS check
fetch from public hosts; `EVG_AUDIO=1` lets the audio check play a muted
second to the default sink.

Every compile error teaches: it names its cause, not only what failed.
`tests/teaching/check.sh` fails verify when a `tests/reject/*.err` golden
says one of the shapes `untaught` in `tests/teaching/check.evg` lists (such
as a bare `cannot prove this fact`) with no note after it, so a new error
whose golden cannot teach does not merge.

`./verify.sh` skips a test step that passed before with nothing it consumed
changed, as Go's test cache does; `./verify.sh --all` runs every step. The
seed, the stages and the fixed point, the language server and `fmt-check` are
built every time. A step is one test on one machine, one reject, one proof
test, one library target, one Advent of Code day, the editor tests, or one
check script. Its key is the compiler (`build/stage2` hashed without its
stamp, so a commit alone changes nothing), the step's command and the shell
functions around it, `EVG_WINDOWS`, `EVG_ONLINE` and `EVG_AUDIO`, and what
the step consumed: every compile appends to the file `EVG_INPUTS` names the
files whose text it read, the folders whose `.evg` files it listed, the
files `read_file` took in and the folders `read_dir` listed, and the
paths it looked for (`compiler/inputs.evg`), and the step adds what it
declares, a test its `.out` or `.err` and a check script the globs, tools
and variables on its `# inputs:` line. A folder counts as the names of its
`.evg` files with no line starting `fn main(`, which must agree with
`packages.evg`'s `defines_main`. Only passes are remembered, in `tests/`
under the proof cache's root (`EVG_CACHE`, `XDG_CACHE_HOME/evg` or
`~/.cache/evg`), each manifest written by rename and each pass an empty
file, so lanes and worktrees share them safely. A folder's listing is checked
again only after some step has run. A check script
with no `# inputs:` line always runs: `audio`, `wayland`, `x11`, `os`,
`tls`, `android_jni` and `ml_dsa` depend on the machine, the network or
fresh random input. Not seen: a file a program reads as it runs that no
compile read and no `# inputs:` line names, and any tool a script does not
name. The last line before `VERIFIED` counts the steps run and skipped.
`EVG_TEST_TIMES=file` appends each step run as its start, end and name,
tab-separated, to find the slow ones. A compile also names on `EVG_INPUTS`
the file of remembered proofs it opened, which is not an input; a reject
whose compile in `tests/reject` opened none during this run is not refused
again by `tests/proofs.sh`, since remembered proofs cannot reach it.

After the stages, `verify.sh` runs its lanes four at a time (`VERIFY_JOBS=n`
for another width): each machine's tests, each check script, each example,
and `tests/run.sh` and `tests/proofs.sh` split by `shards` into halves that
take every other step (`EVG_TEST_SHARD=i/n`). A lane's output is held until
the lanes before it finish, so the log reads in a fixed order; the first lane
to fail ends the run, stopping the lanes after it. The steps named in `timed`
(the editor tests, the async idle-timeout examples) run afterwards one at a
time, so their time limits see an idle machine.

## The pipeline

`compiler/main.evg` is the whole driver.

| Step | Files | What it does |
|------|-------|--------------|
| Parse | `lexer`, `parser`, `tree`, `node` | Source to a flat tree of `Node`s |
| Evaluate | `evaluator`, `types`, `value`, `builtins` | Runs ideal code: types, constants, the functions an `ideal fn` returns, and the target's own functions. A file is one module however it is named: `load` knows it by its real path, and messages show the name it was first loaded by. A directory's files without `fn main` are one package (`package`, `packages`): a name a file's own scope lacks is looked up there before the builtins and the prelude, a path step into a directory that finds no file or subdirectory takes the package's item, and a file parsed only for its package turns on the work for `ideal` type parameters (`ideals`) once one of its items is used, not when it is parsed. Ideal lists, and structs as the list of their fields, are immutable nodes in `Ideals` (a leaf of values or of packed bytes, or a depth-balanced join), so `++` copies at most 32 items and a memo key names a list argument by one canonical id; between turns, a loop lets go of the wide Integers nothing still names (`compact`) |
| Lower | `lowering`, `inst`, `routine` | Every function reachable from `main` becomes a routine: instructions over slots in a frame. So does every other function in the program's own files, so that it is checked; `ideal fn`s and what they return are checked where they are used. Contracts, facts and casts become proof instructions between `GHOST` and `REAL`. A field read assumes its struct's facts, except where every fact links a union field's `typeof` to other fields (`Node`, `Value`, `Option`): there only a read of a union field assumes them, and a write, move or lending call through another field assumes them just before it |
| Check | `check`, `borrows`, `areas`, `ownership`, `summary` | Moves, drops and references. Leaves one summary per routine: what it frees, writes and keeps. Routines that call each other are summarised together until nothing grows, re-checking in each round only those whose callees' summaries grew |
| Verify | `verifier`, `cell` | Runs each routine symbolically and hands every obligation to the prover. A routine of a generic is run once, with its parameters abstract. A call forgets, behind a `&mut` argument, only the places its callee's summary names: each a path of byte ranges and dereferences from a parameter, written when a test of the callee's own unchanged parameters holds (replayed at the call), so the caller keeps a place's value where that test is false. Facts behind `shared` pointers survive a call whose summary writes nothing of their type at their bytes. Then strips the proof instructions |
| Prove | `prover`, `terms`, `classes`, `inequalities`, `elimination` | Bounded: equality classes, linear inequalities, a few case splits. It gives up rather than search. Before searching, a goal that an implication's conclusion mentions (a value joined from an `if`) is split once on that implication's condition; whether a sum stays in its type's range is asked without case splits |
| Inline | `inline`, `chains`, `locals`, `pieces`, `repeats`, `folds`, `sweep`, `flags`, `divisions`, `sinks`, `forward`, `selects` | Splices small routines into their callers, drops what nothing calls, and simplifies what results (below) |
| Emit | `backend`, `stack_backend` | Asks the machine for the bytes of each instruction and the platform for the file around them; `backend` leaves out a branch to where control would fall anyway, and an `if` whose arm only branches away is one `jump_unless_zero`; a value loaded only to be tested is tested in memory (`jump_if_zero_at`), and a literal stored through a pointer or into the frame is one `store_constant`; a slot first written inside an arm within a loop and read on a path that skips that write (a union piece only the longer variant writes) keeps its register through the whole loop |

### Inlining

- **Splicing.** A routine that calls nothing also goes into callers that are
  already large, even from inside a spliced routine, while its copies add at
  most `GROWTH` instructions. A routine of up to 128 instructions that only
  one routine reachable from `main` calls is spliced where that routine calls
  it inside a loop. `#[no_inline]` is never spliced.
- **Branches.** A value whose flag is known in each arm of the `if` that made
  it has the test that follows moved into the arms (`joins`), so
  `try_index(i).or_panic()` is one test; the comparison that made the flag
  stays right before its `if`, one compare and jump. A chain of `&&` or `||`
  in a condition branches at each test (a `||` whose arm only leaves is one
  test-and-leave per operand, with no block around them), and so does a `&&`
  value an inlined routine hands to the chain, as its last operand or under a
  `!`, when nothing else reads it. A block nothing branches out of is
  dropped. A block whose end only one branch reaches (its last instruction
  branches, returns or calls something that never returns) keeps, after its
  end, what was known at that branch. An `if` on a one-byte slot known on every
  path to it becomes the arm it takes, a branch to a block followed by such a
  test goes where the test would send it, and what follows a branch is
  dropped. An `if` on a byte compared with 0 tests the byte, arms swapped for
  `== 0` (lowering where it is written, `zeros` after inlining), so a
  pattern's tag costs what a flag does. A `!` of a comparison is the opposite
  comparison, and so is a comparison whose only use is an `if` that just
  branches (`==` and `!=` always, the orderings unless the type is a float),
  so the branch is one jump. A test guarding a call that never returns, as
  `or_panic` does, jumps over the call, and the guarded work follows it. On a
  register machine, an `if` whose two arms do the same work on different
  operands is one copy of that work on operands picked by a conditional move
  (`selects`, the machine's `move_unless_zero`); an `if` that only picks a
  value stays a branch.
- **Copies.** A read of a copy reads the original while neither is written
  and the block or arm around the copy has not ended, or past that end when
  no loop surrounds it or the original is not written from the start of the
  outermost loop around it on. A copy out of a slot nothing writes is
  dropped. A second copy out of an address-taken local reads the first while
  no store, returning call or write to the local comes between. An
  instruction whose result is only copied writes where the copy went. A
  write to a slot nothing reads is dropped. A load or store through a pointer
  that only ever points at one local is a copy. A struct slot whose address
  nobody takes is split into one slot per piece, each able to live in a
  register.
- **Repeated work.** Equal float literals share a slot, and equal integer
  literals are one value (`3 * x` twice is computed once). An operation on
  machine values already computed from the same operands is not computed
  again: an operation declared in a machine type is a function of its
  operands, as the verifier takes it; a system call is not. A load is not
  repeated while no store, returning call or memory operation comes between.
  A field address (`OFFSET`, `ELEMENT`) is not computed twice. A comparison of
  the same values as an earlier one whose result is known, its opposite, or
  a `!` of one, takes that known value.
- **Arithmetic and addresses.** An operation on literals whose machine gave
  it a `fold:` is computed by `repeats` (`folds`, below). A float divided by a
  literal power of two is multiplied by its inverse. An unsigned division or
  remainder by a literal is a shift or mask for a power of two, otherwise a
  multiplication by its inverse (`mul_high`, where the machine has one). A
  load or store through a pointer plus a fixed offset uses the base pointer at
  the summed offset. An element at a literal index is the pointer plus a fixed
  offset, and when only loads and stores in the same straight run use it (as
  inlined `u64::read_le` and `write_le` do) they take the base pointer at that
  offset (`forward`). A literal first operand of `add`, `mul`, `and`, `or`,
  `xor`, `eq` or `ne` on machine values becomes the second, so it can be an
  immediate.
- **Placement.** A computation an early `return` does not need moves below
  it, and a literal moves next to the operation that takes it.

`derive(...)` is written out by the parser too, as patterns are: `derive`
builds each member from the fields (or variants) and calls into
`std::ops::clone`, `std::ops::eq`, `std::ops::hash` and `std::serde` for the per-field work.
Each of those is an `ideal fn` of the field's type that returns the function
to call and `fail`s, naming the field, for a type that cannot do it.
`derive(Deserialize)` parses each fact again with `self.x` read from the
local `self.x` that holds the decoded field, so the check that runs is the
fact itself. Nothing after the parser knows the word.

A routine is checked and verified against the summaries and contracts of
what it calls, never their bodies. Routines with nothing to prove are not
verified; a fact the compiler hands out, such as the one a `for` gives its
counter, is not something to prove.

A name the parser writes for the program (`core::decimal` for a float literal,
`core::std` for a range, `core::shape`, `core::bool` and `core::u8` in a
pattern) starts with `core::`, which no program can spell as one name. `lookup`
finds it among the builtins, the prelude and the roots only, whatever the
program declares.

## A generic is verified once

Before the first `Vec<usize>` is lowered, `Vec` is applied to an abstract
`T`. A generic the program's own files declare has every member of that
instance lowered, checked and verified. A generic from a library has a
member of it lowered, checked and verified when the same declaration is
first lowered for some type: a library member the program never calls is
not lowered, so that compile does not check its proof.
`tests/library.sh`, which `verify.sh` runs, checks them all: `--library`
takes every file it is given as the program's own and stops after
verifying, with no `main`, so every function and every member of every
generic in `core`, `std`, the machine and the platform is lowered, checked
and verified, once for each machine and platform (files that need another
machine or platform are left out by name there). The
abstract `T` is the worst case of a type: it is opaque bytes of unknown size
that may own, lend and write, it has only its bounds' members, and
`size_of(T)` and `needs_drop(T)` lower to unknown values, so both arms of an
`if` on them are verified. A generic with a count parameter (`N: Integer`, the
length of an `array(T, N)`) has no abstract instance: each length used is
verified as its own function. What it calls is lowered for the same `T`, so the
summaries the proof relies on cover what any type could do.

One thing about `T` is left to the types that are used: whether what it holds
writes. `made.push(items.pop())` passes the borrow check for the abstract
`T`, though for `&mut usize` the two arguments may reach one number. The borrow
check runs for every type, whichever proof it shares, and refuses
`turned<&mut usize>` at the call that asks for it
(`tests/reject/generic_moves_writers`). A write through such a `T` is still
counted as one in the summary.

The verifier then skips a routine of `Vec<usize>` when the same declaration
was verified in the abstract instance. It does not skip, and so verifies the
routine for that type as before, when:

- a type argument holds a `shared` pointer (the abstract `T` is taken not to)
  or is itself a union (its members would join the body's own unions);
- the type makes two members of a union the same, as `T | shape(T)` does for a `shape`:
  the evaluator marks the scopes around every `|` that lost a member and
  around every call whose run lost one, remembered runs included, and a
  routine is not skipped when a run it sits in is marked, or when a type made
  in a marked run is reachable from the types of its slots;
- the abstract routine calls, however indirectly, a bound's member in a way
  that is not sealed (below);
- the routine has a call whose references the borrow check could not tell
  apart, which only the verifier can settle;
- the routine has more to prove or more calls than the abstract one;
- the routine is not in the abstract instance at all: a `const` member, a
  function literal nobody abstract calls, or anything inside an `ideal fn`.

Routines are still lowered, borrow-checked and emitted for each type, except
that instances whose arguments differ only in the values their ideal
parameters name share one routine: a proposition cannot read an ideal
parameter, so the code and proofs are the same. The values are compared with
each frame's stamp renamed in order of first appearance, so
`Vec<Id<T, In: self@3.all>>` and `Vec<Id<T, In: self@9.all>>` share, and two
arguments that name one value stay apart from two that name different ones.

The members of an `impl` that fixes an argument (`impl<T> Vec<T, Global>`,
`impl Pair<u8>`) are not in the abstract instance. Each such `impl` is swept
in an instance of its own, where the fixed parameters are what it names and
the rest are abstract, so `Vec<T>::new` is verified once too.
A trait such an `impl` claims belongs to the instances where its arguments
stand, that instance of its own among them and the fully abstract one not;
when the abstract instance is made, two impls of one trait that fix no
parameter differently are refused. An `impl` header's `where` is one more
entry of the same list, the condition paired with `true`, so it stands
where the condition evaluates to `true`; `needs_drop` of an abstract type
answers there (it needs one unless `Copy` or said `!needs_drop`), so the
members are swept in the abstract instance.

An `impl` in a trait's file for a type declared elsewhere (`trait_homes`)
is kept on the trait's node and registered when that file is parsed. When
first asked about, its header is written in the type's terms: the same list
an `impl` in the type's file has, each name borrowed from the trait's file
carried in as the type it names, so `stands`, `covers`, `unmet` and
`abstract` read it unchanged. Its members sit in a scope of the trait's file
that holds the type's parameters and `Self`. `claimed`, `type_member`,
`derives_close` and `uncovered` ask these impls after the type's own; a
method call checks the trait is in sight where the call is written.

### A bound's member

A member of a bound, called on an abstract type, has no body. Its summary is
the worst a body could do to a proof and the least it could do to a borrow:
it writes everything it is handed a writing reference to, whole, and it
lends, ties and frees nothing. So the abstract proof never assumes a place
the member could reach keeps its value, and `ensures self.inner ==
old(self.inner)` after `self.inner.poke()` is refused in the generic itself
(`tests/reject/bound_member_writes_receiver`).

What the empty summary does not cover is a reference the member keeps or
gives back. A call is *sealed*, and does not stop the skip, when

- its result is zero-sized or of a type that holds no reference, and
- each argument is zero-sized, or of a type that holds no reference, or is
  the first argument and a reference to an abstract type (the receiver).

Any other call to a bodiless member makes the routine, and every routine
that calls it, verified again for each type, where the real member's summary
is known.

Why a sealed call is safe to verify once. The routine for a type runs the
same instructions as the abstract one, so its proof is the abstract proof if
each call in it may be assumed to do no more than the abstract proof assumed:

- *contract.* The real member's `where` is no stronger and its `ensures` no
  weaker than the trait's; that is proved when the `impl` is checked
  (`tests/reject/allocator_contract_weaker`).
- *writes.* A body writes only through references it holds. The arguments
  hold none but the receiver. Through the receiver it reaches the receiver's
  own bytes, which the abstract proof takes as written, and whatever the
  references inside those bytes reach. The routine cannot name those: the
  type is opaque to it. Another path of its own to the same bytes would be a
  second reference beside a writing one, which the borrow check refuses where
  the two are passed together
  (`tests/reject/bound_member_receiver_is_argument`), for each type.
- *references kept.* The result holds none and no argument but the receiver
  holds one, so nothing the routine goes on to use can point into what the
  member touched, and the member can store a reference nowhere but inside
  the receiver. A member that returns one
  (`tests/reject/bound_member_result_lends`) or takes one
  (`tests/reject/bound_member_writes_sibling`) is not sealed.
- *moves and drops.* These are the borrow check's, which still runs for
  each type with the real summaries.

So `self.alloc.try_allocate(bytes)` leaves `Vec<T>` verified once.

A whole write in a loop costs the loop what it knew about the struct around
the receiver: `for i in 0..self.items.len { self.inner.poke(self.items[i]) }`
cannot prove the index, with a bound's member or any other method that
writes `self.inner`. A `while` that reads `self.items.len` each time can.

## A proof is done once

`proofs` gives every routine the verifier is about to run a 128-bit key, and
`proven` keeps the keys of the routines that proved in a file under
`$EVG_CACHE`, else `$XDG_CACHE_HOME/evg`, else `~/.cache/evg` (named by the
compiler's path, salted inside by its binary, so another build resets it,
and by `$EVG_CACHE_IDENTITY` when set, so one binary can keep two caches);
with none of those set it sits next to the compiler as `<compiler>.proofs`.
A routine whose key is there is not run again. The file is read once and
written once, and only when a key was added. Nothing turns this off: a proof
is remembered, never skipped. Deleting the cache directory is always safe.

The key covers what the verifier reads and nothing else:

| The verifier reads | The key holds |
|---|---|
| itself | the compiler's identity (below) |
| the widths of a pointer and of a borrow word, whether the program has views and the routine heeds them | each |
| the routine's slots and instructions | each one, with every id replaced by what it names |
| a type | its whole record: kind, size, alignment, count, flags, what it is a form of, ownership, whether it moves or needs a drop, fields with their offsets (an ideal field by where it is declared), members, pointee, `MIN` and `MAX`, where it is declared, and the instructions of its fact (a refinement's `where` and a pattern case's fact are facts) |
| a callee | the instructions of its contract (`where`, `ensures`) and its summary: what it writes, inferred or stated, and what its result borrows. Never its body |
| an operation | its name and the instructions of its `where` and `ensures` |
| which member of a union an instruction names, when two differ only in an ideal argument | how many alike members stand before it |
| a literal, a data address | the bytes, the length |
| the borrow ties of the routine's slots | each tie's two areas, as paths from their slots |
| a position | only where the proof reads one: a marker's file and offset |

The verifier compares types only with their ideal arguments erased
(`doc/IDEAL.md`, "What the prover sees"), so the key does not hold which value
an argument names: there is nothing the verifier could do differently.

Ids are numbers this compile handed out, so a type, a callee or an operation
is hashed by its content, and a cycle (a struct that points at itself) by how
far back on the walk it closes. Two types with one digest in one compile,
unless erasure makes them one, make every routine that reaches them
unremembered, so equal keys mean the two
routines are the same up to a renaming of ids. Nothing is kept about a
routine that fails: an error is always found again, with the same message.

A record cannot grow unseen. `proofs` rebuilds each record it hashes
(`TypeInfo`, `Field`, `Inst`, `Storage`, `Sized`) as a literal that names
every field, each one either passed through the digest or set to nothing
because what the id names is hashed beside it. A new field is a compile
error there until someone decides which. An instruction kind is either
listed as holding only numbers of its own routine (`PLAIN`), handled by name
(`ODD`), or it makes the routine unremembered.

The compiler's identity is a hash of its whole binary. `--stamp` appends
that hash to the executable being written, and a compiler that finds the
stamp at its own end reads it instead of hashing itself; `verify.sh` stamps
the stages.

The file is a header (magic, the compiler's identity, the count) and a table
of 16-byte keys, open-addressed, a power of two of slots from 256 to 2^20. A
file that is missing, short or of another compiler is an empty one. A damaged
key is a key no routine has, at the odds of the hash itself.

Borrow checking and lowering are not remembered: a routine is hashed from its
lowered form, and the borrow summaries are part of its callers' keys.

## The compiler knows no machine

There is no x86, wasm, ELF or Linux in `compiler/`. A target is a machine
and a platform, both Evergreen:

```
machines/x86_64/               types, operators as bytes, registers, frame access
machines/x86_64/v3/            what an x86_64 with AVX2 does differently
machines/wasm32/
platforms/parts/linux_x86_64/  entry point, system calls, executable header
platforms/wasm32-wasi/
```

A machine that defines `registers` gets `backend`, any other gets
`stack_backend`. Every value has a place in the frame. `backend` gives a
local or parameter of 1, 2, 4 or 8 bytes a register for its whole life
instead (`homes`), and so one of any size whose type the machine made with
`float:`, unless its address is taken or an operation that needs
the register falls inside that life. A call preserves half the registers: a
routine saves the ones it uses, and a value that lives across a call takes
one of those. The saving waits until the routine is past the top-level
statements that hold its early returns and no call that comes back: until
then nothing may settle in a preserved register, and a parameter bound for
one stays in the register it arrived in. When registers run out the lighter value loses its; the
routine is then settled again without the losers, at most twice, so
their registers are free from the start. Arguments of 1, 2, 4 or 8 bytes travel in the other half and
a result of that size comes back in the first register; anything else goes
through the frame, and a local that is returned whole, or received whole
from a call, is built where the result travels. The emitters call the
machine's ideal functions (`load_frame`, `store_frame`, `call`,
`jump_if_zero`, …) at compile time and write down the bytes they return.
Bytes asked for again with the same operands are copied. When two answers
for operands that differ only in one number of the same sign and bit length, and both or
neither a multiple of the access size, differ only where that number sits as
1, 2, 4 or 8 little-endian bytes, later numbers of that class are written
there without asking; `--check` asks anyway and stops if the bytes differ.

`--check` also follows every path of every finished routine (`unwritten`,
`written`): a slot read where some path has not written it is a compiler error,
naming the routine, the slot and where the slot comes from. It knows what a test
of a flag or a tag says about what was written, so a payload read in the arm its
tag allows passes. The bytes of a union and padding (`Storage::vague`) may be
passed on unwritten. `clash` asks the same walk whether a value from before a
loop is read inside it after another slot took its register. `verify.sh` checks
everything it compiles.
(Without the multiple, an aarch64 `str w1, [x0, #1169]` was written as the
scaled form two aligned offsets had taught.) `doc/BASICS.md` shows how a
machine defines an operator.

### A narrower machine

A machine is a directory, and a directory inside it is a narrower machine:
`machines/x86_64/v3/` is the x86_64 that has AVX2, and `--machine x86_64/v3`
picks it. `machine::name` is `name.evg` in that directory, or else in the one
above, up to `machines/`. So a narrower machine holds only what differs: a
file with a new name adds, a file with a name from above replaces, and
nothing is copied. That lookup is all the compiler knows about it.

The base machine is cut into files where narrowing is expected.
`machines/x86_64/` has three such files, and `v3/` replaces each:

| File | `x86_64` | `x86_64/v3` |
|------|----------|-------------|
| `simd.evg` | how an instruction on `xmm` registers is written: SSE | VEX, three operands, so no float or vector instruction is an SSE one and there is no switch between the two to pay for (no `vzeroupper` anywhere) |
| `bits.evg` | `count_ones` as a loop | `popcnt` |
| `cpu.evg` | nothing | `unfit`, the `cpuid` test of the level |
| `has.evg` | `BYTE_SHUFFLE` and `WIDE_LANES` are false | true |

and `v3/` adds `shuffle.evg`, `wide.evg` and `wide_lanes.evg`. A 32-byte
vector needed nothing new from the compiler: it is a `float:` type of size 32,
and the machine's `copy`, `load` and `store` are told the size.

The library asks at compile time and nothing is decided while the program
runs: `if machine::has::WIDE_LANES { … } else { … }` lowers one arm only, and
a name from a module the machine lacks is never looked up in the other.
The platform puts the machine's `unfit()` first in the program; when it is
not empty, as on `x86_64/v3`, a processor that fails it gets a message and
exit code 1 instead of an illegal instruction.

`machines/x86_64/v3/aes/` is such a third machine, the `v3` that also has AES
rounds and a carry-less multiply: it replaces `has.evg` and `cpu.evg` and adds
`cipher.evg` and the folds of its operations, `cipher_folds.evg`.

Another machine, say `x86_64/v3/v4`: make the directory, replace `has.evg`
and `cpu.evg`, add or replace what it does better, add a constant to every
`has.evg` for what the library should ask about, and run the tests with
`--machine x86_64/v3/v4`.

### A new machine

`machines/aarch64/` and `platforms/android/aarch64/` were added without a
change to `compiler/`: `--machine aarch64 --platform android/aarch64` gives a
static position-independent executable for an arm64 Android or Linux kernel.
What a register machine must define:

- `machine.evg`: `pointer_size`, `block_size`, `registers`, `float_registers` and the
  encoders `backend` asks for (`enter`, `leave`, `constant`, `copy`,
  `load_frame`, `store_frame`, `frame_address`, `load`, `store`,
  `store_constant`, `store_frame_constant`, `add_constant`, `element`,
  `constant_ahead`, `data_address`, `call`, `jump`, `jump_if_zero`,
  `jump_unless_zero`, `jump_if_zero_at`, `jump_unless_zero_at`,
  `move_unless_zero`). The first two of `registers` are scratch and carry
  results, the next half are saved by the routine that uses them, the rest
  carry arguments, last first; the first two float registers are scratch.
  A register the machine wants for itself is one it does not list: aarch64
  keeps `x16`, `x17`, `v30` and `v31` as scratch inside its own encodings,
  `x8` for the system call number and `x28` for the platform.
- `types.evg` with `bool`, `unsigned`, `signed`, `float`, `vector`: the
  types and their operations, `memory.evg` (`copy_bytes`, `move_bytes`,
  `fill_bytes`), `has.evg`, and `lanes.evg` for what `std` does with vectors.
- The platform: `platform.evg` (`start`, `header`), `system.evg`,
  `state.evg` (where the initial stack and the runtime's storage are) and
  the other files `std` names (`sockets`, `epoll`, `epoll_event`,
  `timespec`).

What the frame must look like: `enter(frame)` leaves the frame register
pointing at two saved words with the caller's outgoing arguments 16 bytes
above it and `frame` bytes below it, since slots are offsets from it of
either sign. On aarch64 that is `stp x29, x30, [sp, #-16]!`, so every routine
saves the link register.

What the compiler asks of every machine, found by adding one with fixed
4-byte instructions, three-operand operations and no flags between
instructions:

- An encoding with a distance has the same length for every distance, since
  it is written before the distance is known. aarch64 fails the compile when
  a conditional jump inside one routine exceeds 1MB or data is more than 16MB
  from the instruction that takes its address, rather than branch around a
  longer jump.
- A flag never lives between two instructions of the IR: a comparison and
  its jump are one `branch:` encoding.
- An operation is not told where it sits, so it cannot address memory
  relative to itself. The platform's two words of state (the initial stack
  and the runtime's storage) are reached through `x28`, which `start` sets.
- The learner of where a number sits in an encoding only finds whole
  little-endian bytes. aarch64 numbers are bit fields, so each new number
  asks the machine; compiling the compiler for aarch64 takes 0.76 s against
  0.59 s for x86_64.
- The lane folds live in `machines/x86_64/lane_folds.evg`, so the aarch64
  lanes have no `fold:` yet.

`tests/aarch64/encodings.evg` asks the machine for every instruction form
with edge operands and `encodings.s` is the assembly they must be;
`verify.sh` assembles it with `llvm-mc` and compares the bytes, compiles
every test, day and the compiler for aarch64, and runs them when
`qemu-aarch64` is installed.

### 32-bit ARM

`machines/arm32/` is ARMv7-A in A32 with VFPv3 and NEON, and
`--machine arm32 --platform arm32-linux` a static ELF32 executable for Linux.
A register holds 4 bytes there, which the backend asks the machine
(`Types::word` is the pointer size of a register machine): a value is whole
in a register up to that size, a struct crosses a call a word at a time, and
an argument on the stack takes cells of a word.

- `u64` and `i64` are still `make_type(size: 8, alignment: 8)`, and each of
  their operations is a `soft_op`: a function over the two `u32` halves
  (`wide_unsigned.evg`, `wide_signed.evg`), built from four operations that
  carry between words (`cmn`/`adc`, `cmp`/`sbc`, `umull`/`mla`, `cmp`/`sbcs`).
  The program, the folder and the prover see the same `add` with the same
  `fold:` and `ensures` as on a 64-bit machine; after the checks each use is a
  call, which inlining usually dissolves into its halves in registers.
  Division of 64 bits is a loop in `wide.evg`.
- The base of ARMv7-A has no divide instruction, so a 32-bit `div` is a
  shift-and-subtract loop written inline (`ops.evg` `long_division`).
- `R10` is the platform's register, as `x28` is on aarch64, `IP` and `LR` the
  machine's scratch. Floats live in `Q0` to `Q6`, a single and a double in the
  low bits of a quad register, so only `Q0` to `Q7` hold them.
- An `f64` does not fit a word, so it crosses a call through the frame.
- The vectors are the software lanes of wasm32, shared from
  `machines/parts/word_lanes/`.

- An atomic operation (`platforms/parts/threads_arm32/atomic.evg`) stands
  between two `dmb ish`, and one that writes is a loop of `ldrex` and `strex`.
  A thread (`platforms/arm32-linux/thread.evg`) is `clone` into a copy of the
  frame that started it, as on x86_64; where x86_64 finds a thread's storage
  through `fs`, arm32 gives the child its own `R10`.

`tests/arm32/encodings.sh` holds every encoder to `llvm-mc`. When `qemu-arm`
is installed `verify.sh` runs every test, `tests/check` (threads, channels,
mutexes) and every day of `aoc/2025` for arm32, and has the compiler built
for arm32 compile the compiler to the bytes the x86_64 one gives;
`tests/library.sh` verifies for `arm32-linux` every library file it verifies
for `x86_64-linux`. Not there: a program linked for the system's `ld.so`
(`platform::library`, EGL and GBM), which on a 32-bit ARM Linux would call C
with floats in VFP registers, a convention `machines/arm32/shared` does not
have; and Android's `NativeActivity`, whose glue counts in 8-byte words.

### A shared object

`--machine aarch64/shared --platform android/aarch64/shared/native_activity` gives
`libmain.so` for Android's `NativeActivity`, and `--machine x86_64/shared
--platform x86_64-linux/shared` an object that `dlopen` loads. C calls into
it, it calls C, and neither side knows the other is not C.

A platform narrows as a machine does: `platform::name` is `name.evg` in the
platform's directory, then in the directories its `parents` file names, or
else in the one above, up to `platforms/`. So
`shared/` holds only what a shared object does differently and keeps the
system calls of the platform around it. `platforms/android/` holds what
Android declares on every machine and `android/aarch64/` the system calls
and the ELF of that machine. `android/x86_64/`, what an x86_64 emulator runs,
holds only `parents` and `shared/`: its `parents` names `parts/android`
(Android's resolver, zone and `shared/libc.evg`, which names Android's two
libraries) and then `x86_64-linux`, whose system calls and ELF it uses, and
`shared/parents` names `parts/android/shared` and `x86_64-linux/shared`.
`parts/android/shared/native_activity/` only says that the object is
`libmain.so`.

| File | What it says |
|------|--------------|
| `core/shared_object.evg` | the file: ELF headers, `.dynsym`, `.dynstr`, `.hash`, `.rela.dyn`, `.dynamic`, the table of imported addresses, section headers, all from an `Object` of names. No PLT: one `GLOB_DAT` relocation per import, bound when loaded. An `Object` whose `word` is 4 is ELF32 with `.rel.dyn`. Exported data are a zeroed segment past the code (`.bss`), and `DT_INIT` names the code that fills them |
| `machines/aarch64/shared/foreign.evg`, `machines/x86_64/shared/foreign.evg`, `machines/arm32/shared/foreign.evg` | the C calling convention, both ways; a plain executable has no `machine::foreign`. arm32's is the soft-float one of `armeabi-v7a`: C takes and gives every float in core registers and on the stack |
| `machines/x86_64/shared/roster.evg` | the registers without `r15`, which a shared object keeps for the platform as aarch64 keeps `x28` |
| `platforms/*/shared/elf.evg`, `parts/linux/shared/host.evg`, `libc.evg` | the `Object`: its name, the libraries it needs, the names it imports; the exports are the program's own `export`s |
| `platforms/parts/linux/shared/platform.evg` | `start` is empty, `entry` a C entry, `header` the file with the exports |
| `platforms/parts/c_entries/context.evg`, `platforms/*/threads.evg` | a thread's context and its own stack, made when an entry first needs them; shared objects and iOS take `context.evg` through their `parents` |
| `platforms/parts/linux/shared/state.evg` | the allocator's storage is the thread's context; `runtime_address` and `environment_list` (libc's `environ`) read the object's own storage |
| `platforms/android/` | Android's names (`names.evg`) and the declarations of what `examples/android` and `std::ui::android` call: EGL, GLES2, the input queue, the window, each handle its own one-field type (`EglSurface`, `GlTexture`, `InputQueue`, …) |

**Calling C.** A foreign function is a platform operation, as a system call
is and as `platforms/wasm32-web/dom.evg` declares the browser's:

```evg
fn ldexp(value: f64, exponent: i32) -> f64
    by {trustme}
    = register_op(foreign(imported("ldexp"), "fw"), operands: places("fw"), result: FLOAT, clobbers: CLOBBERED);
```

`by {trustme}` says any code may call it: `ldexp` takes two numbers and
touches nothing else. `qsort` and `strlen` take addresses as numbers, so they
are raw and only a `by {trustme}` function calls them.

The string has one letter per parameter: `f` for an `f64`, `s` for an `f32`
and anything else for a word. The two floats go the same way where C takes
floats in float registers; `machines/arm32/shared`, whose C takes a single as
one word and a double as two, tells them apart. `places` pins each to the register the convention gives it, and
one past the last register (the ninth word or float on aarch64, the seventh
word on x86_64) to a spare register that `foreign` stores on the stack before
the call. `foreign` aligns the stack on x86_64, tells a variadic function how
many floats came in registers, and calls through the table. `imported` fails
the compile when the platform's list has no such name. A result narrower
than a word is declared as such; the bytes above it are ignored.

**Calling a C function pointer.** `platform::indirect` (`platforms/android/`
and `x86_64-linux/shared/`) has `call0` to `call6`, which call the address in
their first argument with up to six words and return a word, and the same
with an `f32` or `f64` result or last argument. `indirect(kinds)` is
`foreign` with the address taken from a register that the convention leaves
free (`pointed(kinds)`), so stack arguments, alignment and floats are the
same code. All are raw. `std::jni` calls Java through them: a `JNIEnv` is a
pointer to a table of 233 such addresses.

**Being called by C.** `c_pointer(f)` is the address of a C entry for the
function `f`, and `export("name", f)` also gives that entry a dynamic symbol;
both are builtins the compiler answers. `f` is a function value that
captures nothing (a named function, a generic one's instance such as
`frame<T>`, or an anonymous `fn` that names no local) whose parameters and
result are numbers, `bool`s or references. Since C may pass any bits, a
function taking a reference, a `bool` or a type not every bit pattern is
(`Thread`, `Reference<Any>`), or having a `where`, is given to C only inside
a `by {trustme}` function. A closure is refused, as is a struct parameter,
and so is `c_pointer` on a platform with no C entries. A shared object has
no `start`; its `main` is only where lowering starts, and never runs.

The entry is code the compiler writes after the routines, one per function
C may call (`backend.evg` `entries`, `machine::foreign::entry`): it saves
what C keeps and Evergreen does not, stores the argument registers, points
`r15` or `x28` at a three-word record on its own frame (where the object's
storage and imports are, a zero word, the thread's context), moves each
argument to the register or stack slot Evergreen's convention gives it, calls
`f` and moves a float result to the float register. No Evergreen function is
already a C function: the argument registers, the scratch registers and the
platform register all differ, so every entry is such a wrapper, and it costs
a few stores and loads.

An entry is one of three tiers, chosen per function (`c_entries.evg`):

| The function | Its entry |
|---|---|
| has a bound on its stack and never reaches the allocator's storage | sets up nothing more: the direct path |
| reaches the allocator (an operation of `platform::state::runtime`, transitively) | calls `platform::context::thread_storage`, which makes the thread's context once per thread C made: a `pthread_once` key, a block from `calloc` holding the allocator's storage, freed by the key's destructor (itself a `c_pointer`) |
| can call itself again, so its stack has no bound C could know | `thread_stack`: the same context, plus an 8 MiB stack of Evergreen's own under a 64 KiB page nothing may touch, made the first time; the entry runs the function there, so C's stack only ever holds the entry's fixed frame, and an overflow faults on the guard page and kills the process, never unwinding into C. An entry entered again while that stack is in use (C calling back during a call to C) stays on it |

A function's bound is its frame plus the largest bound among what it calls
(`stack_bounds`, after inlining, with the frame sizes the backend chose);
calls on a dead end, a straight run that ends in a call that never returns,
are left out, since a function C may call is proven not to panic. What C
functions an entry calls take stack this does not count. A platform without
`context.evg` (none today but the executables, which take no C entries) refuses the last two tiers with the function's
name and the routine that recurs.

On Android `platform::serve::serve<T: Guest>(start)` exports
`ANativeActivity_onCreate` as `created<T, F>`, which installs one typed entry
per callback (`destroyed<T>`, `window_created<T>`, …) in the activity's
table and keeps one record per activity: a `Head` (the `type_id` of `T`, a
slot for the window and one for the input queue, the descriptors it watches,
whether a frame is asked, the entries it hands Android for frames and
looper events) and then the `T`. Every callback it asks for carries that
record's address, and a record is read only when its `type_id` is `T`'s.
`start` captures nothing (`where size_of(F) == 0`), and `created` makes it
again with `std::mem::stateless`. Serving two app types is refused, since
the activity has one entry. A handle is a `&const Native<K>`, a reference to
bytes nobody may touch, so no safe code makes one from a number.

What the compiler needed: `platform::name` falls back as `machine::name`
did (`Roots` learns where `platforms/` is and walks each target's chain of
directories, `parents` files included), and an operation whose bytes are fixed may take more than 6
values, since only bytes that depend on the registers are remembered under
a key that packs six of them (2 lines in `backend.evg`).

**Giving C a datum.** `export_data("name", fill)` gives the object a data
symbol `name`: room for the `T` of `fill: fn(&mut T)`, which the loader
gives zeroed and `fill` is run on once, as the object's `DT_INIT`, before
`dlopen` returns. So a table a host looks up by name and reads (its version,
the addresses of texts, `c_pointer`s) is written by ordinary code, and no
address is known while compiling. `fill` is a C entry like any other, given
to the loader by a `by {trustme}` function since it takes a reference and
since all zero bytes must be a `T`. The platform's `loader`
(`parts/linux/shared/platform.evg`) writes the `DT_INIT` function with
`machine::foreign::filling`; the backend puts it last in the code.

`--machine arm32/shared --platform android/arm32/shared` gives an
`armeabi-v7a` object (ELF32, `e_flags` 0x5000200 as Android's own). A host's
own object is a platform in its own root whose `parents` names
`android/arm32/shared`, `android/arm32` and `android` and whose `host.evg`
says the object's name, the libraries it needs and the names it imports
(`tests/arm32/shared/root/platforms/aeli/`). A C entry for a 4-byte machine
takes no integer wider than a register. `tests/arm32/shared/check.sh`: C
compiled as Thumb for the soft-float ABI loads the object under `qemu-arm`,
reads the datum, and calls and is called with words, singles, doubles in
register pairs and on the stack, on the allocator's and on Evergreen's own
stack.

What ran where. `tests/shared/check.sh`, in `verify.sh`: C compiled by the
system `cc` loads the x86_64 object with `dlopen`, calls its export, is
handed C entries and calls them with words, floats, ten words and twelve
mixed arguments, while Evergreen calls `abs`, `strlen`, `ldexp`, `qsort` with
an entry, and `snprintf` with twelve words and nine floats; on a thread C
made it calls an allocating entry and recursive ones on Evergreen's stack,
one of which sorts with a recursive comparator. The same test and
`examples/android` run for arm64 under `qemu-aarch64`, against a loader and
a stand-in for Android written in C (`tests/shared/loader.c`,
`examples/android/host.c`) and compiled by `clang` for arm64, when `clang`,
`lld` and `qemu-aarch64` are there. `examples/android/emulator.sh` runs the
activity on an x86_64 Android emulator. No arm64 Android has run it.
`tests/shared` also calls C through pointers (six words with one over 32
bits, a float result, a double argument, nine words and nine doubles) and
calls its own entries through a table it builds, on both machines.
`examples/android_jni` ran on the emulator (Android 13); its log is in its
README.

### An executable that loads libraries

A plain x86_64-linux executable is static. One that lowers an operation
of `platform::loader` (`platforms/x86_64-linux/loader.evg`) is linked for
glibc's `ld.so`: the backend takes `linked_start` and `linked_header` from
that module instead of `start` and `header` from `platform::platform`
(`Evaluator::operating_module`: the module counts only when an operation of
it was lowered, so every other program's bytes are unchanged). The header is
the same `ET_EXEC` at 0x400000 with `PT_INTERP`, `PT_DYNAMIC`, `DT_NEEDED
libc.so.6` and two weak `GLOB_DAT` imports, `dlopen` and `dlsym`, bound into
the runtime page; the machine and the code do not change. Evergreen keeps its
runtime in `FS` and glibc its thread, so `linked_start` saves glibc's `FS`
before the usual start takes it, and the loader's `foreign` is the one
crossing into C: it gives glibc its `FS` (`wrfsbase` when `AT_HWCAP2` has
FSGSBASE, else two `arch_prctl`s) for the call and takes ours back. C runs on
the main thread only and is never handed an address of ours to call, so no C
entry (`c_pointer`, `export`) exists in such a program. `platform::gles` and
`framebuffer` (`platforms/parts/gles`, `parts/renderbuffer`, shared with
Android and iOS through `parents`), `egl` and `gbm` call through a table at
0x401800 that `platform::imports::bound` fills from `dlsym` (EGL, GBM) and
`eglGetProcAddress` (GL and EGL's extensions); `std::ui::wayland::accelerated`
is what uses it.

### iOS

`--machine aarch64/shared --platform ios/aarch64` gives a Mach-O executable
whose every system function is a libSystem import; see `doc/IOS.md`.

### Windows

`--machine x86_64 --platform x86_64-windows` gives a PE32+ console executable
whose every system function is a KERNEL32 import called with the Win64
convention from the platform, no compiler change; see `doc/WINDOWS.md`.

### Symbols

`--symbols` names every routine for gdb, perf, addr2line and
llvm-symbolizer: `compiler/symbols.evg` appends `.symtab`, `.strtab` and a
section header table to the ELF the platform wrote, keeping its sections
(a shared object's `.dynsym` and `.text`), and patches only the header's
section fields, so the loaded bytes are those of a build without it. An
address comes from the `PT_LOAD` holding the code, so no platform constant
is repeated. A name is the module, the type and the function, with what a
generic was made for: `main::Board::moved`, `std::collections::vec::Vec<u8>::push`,
`std::io::print<String>`. A platform that does not write a 64-bit ELF
refuses the flag. `tests/symbols/check.sh` reads the names back with
`readelf` and compares the bytes with a build without the flag.

### What an operation computes

An operation may say what it computes beside how it is encoded:

```evg
method add(other: Self) -> Self = register_op(arithmetic(ADD), immediate: arithmetic_constant(ADD), fold: fold::sum);
fn pair_products(a: u16x8, b: u16x8) -> u32x4 = register_op(lanewise(PAIR_PRODUCTS), fold: lane_folds::products_in_pairs);
```

`fold:` is an ideal function from the operands to the result, and
`stack_op(bytes, fold: …)` takes one too. An operand of up to 8 bytes arrives
as an Integer, its bytes read unsigned, as `immediate:` gets it; a wider one
as its list of bytes. The fold returns an Integer, of which the low bytes of
the result's size are kept (so `a + b` wraps), or the result's bytes. No
bytes means no fold for these values: a division by zero stays in the
program and traps. The shared ones are split by how often a program needs them, since a file
is read when the first fold in it is: `core/fold.evg` (`+ - *` and the bit
operations, 43 lines, which nearly every program folds), `core/sized_fold.evg`
(what depends on the size: shifts, division, comparisons, casts, counts) and
`core/float_fold.evg`; the lanes of x86_64 are
`machines/x86_64/lane_folds.evg`.

Folding has no pass of its own: `repeats`, which already knows which slots
are written once, asks `folds` at each operation that has a `fold:` and
whose operands are each a slot written once, whole, by a literal, by a copy
of one or by an earlier fold; the operation becomes a literal of the bytes
its fold returns. So `((8192 as u16).into_u32()) | (b << 16)` and
`u16x8::splat(128)` cost nothing at run time, through calls that were
inlined too. A `fold:` is not evaluated, and its module not read, before
the first operation that needs it. What every program pays is the text of
the entries in the machine's integer and float types, which is parsed like
any other source, at about 250 instructions a byte: the 67 entries are
2.6KB and 0.8M instructions of hello world's 100.4M. One that folds
`+` pays 0.2M more to read `core/fold.evg`. The evaluator still computes an untyped `7 << 16` itself, as an
Integer, before any machine type is involved.

Where the result lives is the literal's business. In an integer register it
is the machine's `constant`. In a `float:` register of 8 bytes or more it is
loaded by `constant_ahead(to, size, distance)` from a pool after the code,
where equal constants are one entry (`movsd`, `movups`, or `vmovups` for 32
bytes); all zeros are `constant(to, 0)`. In the frame it is stored a word
at a time. wasm32 has no vector instructions: a vector there is two `u64`s,
its operations are functions, and they fold through the integer folds once
inlined.

A wrong fold is a miscompile, so every fold has a row in `tests/folds.evg`,
which computes each operation on literals and on the same values returned
from a function that is not inlined, and counts the differences, on all
three machines. `--folds` prints where each operation the compiler folded is
declared; `tests/folds.sh` requires every line of the machine's files that
has a `fold:` to be among them, so a fold without a row fails `verify.sh`.

Float arithmetic, `sqrt`, `min`, `max`, comparisons and the casts between
floats and integers fold through `core/float_fold.evg`, which rounds to
nearest even as the instructions do, overflows to an infinity and gives the
machine's own NaN (`NAN_IS_NEGATIVE` in its `float_ops.evg`). It declines
where machines differ: a signaling NaN, `min` or `max` of equals (the zeros)
or of a NaN, `sqrt` or a cast of an infinity or a NaN, a float outside
`0 ..< 2^(bits - 1)` cast to an integer, and a `u64` of 2^63 or more cast to
a float. The evaluator asks the same folds for arithmetic on constants
declared `f32` or `f64` (`computed` in `folds`), so a constant has the bits
the program would compute; it holds such a value as the type and its bits.

The compiler had no folding of operations to hand over. What it still knows
about operations stays, because moving it would cost lines or compile time:

- Which operations commute (`forward`, two lines that compare the name with
  `add`, `mul`, `and`, `or`, `xor`, `eq`, `ne`). A `commutes:` entry is two
  lines less there and four more in `builtins` and `OpInfo`, and about 300
  bytes in the integer types that every program parses, some 0.1M
  instructions.
- `div` and `rem` by a literal as a shift, a mask or a `mul_high`
  (`divisions`, 193 lines). It finds `shr`, `and`, `mul_high` and `sub` by
  name and builds several instructions; a machine entry would have to
  return instructions, which no entry does yet.
- A float divided by a literal power of two as a multiplication
  (`lowering`, 9 lines that read the IEEE exponent). As an entry it would
  call the evaluator and read `core/float_fold.evg`, about 1.5M
  instructions in each program that has such a division.

`core/` is what every target shares and `std/` is the library; both are
ordinary Evergreen, loaded from the directory given by `--root`.

### Structs in registers

`part` (`words.evg`) runs before `spread` on a machine with `registers`.

*Which.* A type of 9 to 24 bytes travels as words when each 8 bytes of it
hold, from their first byte, 1, 2, 4 or 8 bytes of fields and then padding
only, and no field is a `float:` type wider than a word. `str`, `Span`,
`Option<usize>` (8 bytes and 1), `Vec`, `String` and three floats do; three
`u8`s in one word do not, nor a 16-byte vector. The rule reads the type, so
caller and callee agree without seeing each other; a union counts as its
bytes.

*Arguments.* A call's argument list has one entry per word, and the routine
has one incoming slot per word, copied on arrival into the slot the struct
had. Nothing later knows they were one struct: words of 1, 2, 4 or 8 bytes
already travel in registers, and `pieces` splits the struct unless its
address is taken or the routine reads half a word; then it stays in the
frame and its words are stored there, which is still right.

*Results.* Two words only; three cost the compiler more than they saved. No
instruction has two destinations, and no pass learns a new one. The call's
own result is the first word. The second is an operation the compiler makes
that takes nothing, emits no bytes and has its result pinned to the second
register (`take`); it sits directly after the call. A `return` gives the
first word, and directly before it sits an operation whose operand is pinned
to that register and which has no result (`give`). Every pass already treats
an operation it cannot see into as reading its operands, writing its result,
and not to be dropped, merged or moved, so none changes. The backend refuses
a `take` that does not directly follow its call or a `give` that does not
directly precede its `return`, so a pass that broke the pairing would stop
the compile rather than miscompile.

*`homes`.* A word is a slot of 1, 2, 4 or 8 bytes; the carrier register of a
parameter is ranked by its incoming offset. A parameter read once after a
call stays where it arrived.

*Dead ends.* A straight run of instructions that ends in a call that never
returns (a failure path: build the message, report, abort) is not on the
way to anything. Its calls do not count as crossings for a value born
before it; instead the backend stores each such value held in a register a
call may clobber to its frame slot once on the way in and reads it from
there inside the run. A value that lives only inside the run does not make
the routine save a kept register.

*The machine.* Nothing new is stated. `registers()` already orders them: the
first two are scratch and never a home, so the two result words come back in
them; the upper half carry arguments, last first.

*wasm32.* `part` does not run. On the stack machine the IR is what it was
and structs cross calls through the frame in linear memory; a `take` would
be a further value of a multi-value call, but every slot lives in memory
there, so there is nothing to gain until slots become wasm locals. Imports
and exports are untouched.

*Fixed boundaries.* On a register machine there is none between routines:
every call is direct, to a routine of this program; `start` calls `main`
with nothing; a system call or a call to C is an operation whose registers
the platform pins, and C enters through a C entry (A shared object, above).

## Where the time goes

Compiling the compiler: borrow analysis over a third, verifying and proving
about 15%, parsing through lowering about 10%, the rest inlining and
emitting.

The borrow analysis does little work per call; its cost is the code this
compiler emits for itself. A program runs 1 to 2.6 times the instructions
`rustc -O` would give it, and a sixth to a half those of a `rustc` debug build.

## Where the frame traffic goes

Sampled at take5 b795fbbe, with every frame load and store the backend emits
tagged by why its slot has no register. Share of all instructions run:

| Why | Self-compile | Day 9 | Day 10 | Ray tracer |
|-----|-----:|-----:|-----:|-----:|
| The slot is a struct, not 1, 2, 4 or 8 bytes, that `pieces` could not split because it is passed to or returned from a call whole | 9.9 | 7.0 | 2.4 | 8.3 |
| Saving and restoring the registers a call preserves | 7.8 | 0.9 | 5.6 | 0.5 |
| A value lost its register to a heavier one, or found none free, or none preserved | 1.7 | 2.5 | 0.6 | 0.9 |
| Parameters stored on arrival, arguments loaded for a call | 1.0 | 0 | 1.4 | 0 |
| Its address is taken | 0.5 | 0 | 3.9 | 0.2 |
| A float alive across a call | 0 | 0 | 0 | 0.4 |
| All | 21 | 10.4 | 14 | 10.3 |

In self-compile the struct traffic is 3.6 copying arguments out, 1.8 copies
between slots, 1.8 loads and stores through pointers, 1.0 operands read, 1.6
results coming back. Of the saving and restoring, about 3 is in calls of a
routine that themselves make no call, so nothing needed preserving: about 1.3
of it at a return that comes before the routine's first call, the rest where
the calls sit in an arm or a loop that was not taken.

With structs crossing calls as words (above), self-compile's frame traffic
goes from 20.2 to 17.6: the struct row from 9.6 to 5.8 (arguments 3.3 to
1.7, results 0.8 to 0.6, copies 2.0 to 1.4), while values that lost their
register or found none preserved rise from 2.6 to 3.0, because the words now
compete for registers. What is left in the struct row is structs wider than
three words, three-word results, and structs whose address is taken.

So an allocator that splits lifetimes has only the third row to win, and it
was not built. What was: the late saving above, which takes self-compile
from 7.8 to 7.3 (0.5% fewer instructions) and helps where early returns are
hot. Measured and left out, each because the compiler got slower by about
what its own code got faster:

- Saving only inside the one `if` arm that holds every call, and handing the
  parameters back to their registers at its end. It rarely applies: a local
  made before the arm and used after it has to settle in a preserved
  register.
- Structs of 9 to 16 bytes travelling as separate words, so both sides can
  split them (branch `regalloc-apart`). Day 9's struct traffic goes away,
  but its hot routine then has too many parameters in registers to save
  late, and `pieces` rewrites every routine that takes a `str` or a `Span`.

What would pay next, largest first: results of two words coming back in
registers, which needs an instruction with two destinations; structs of 24
bytes (`Vec`, `String`, a vector of three floats) travelling apart; a value
that is alive across a call only in a cold arm keeping a register the call
does not preserve and being saved around that call.

# Performance history

Millions of user-space instructions (`perf_event_open`, children
included), one row per measured `take5` commit or `perf-guard` fix.
"self" is `build/stage2 compiler/main.evg`; "compile" is stage2 compiling
the day's `evg/main.evg`; "run" is the program on `input.txt`.

## Self-compile

| Commit | What landed | self | vs previous |
|--------|-------------|-----:|------------:|
| 65cdd73 | 02:00 baseline | 5,222 | |
| d9983e4 | `try_index` returns `Option(&T)` | 5,425 | +3.9% |
| 4acc661 | generics verified once | 4,746 | -12.5% |
| 26653a2 | proven `Vec` index: ~1,650 `try_index(..).unwrap()` in the compiler | 6,280 | +32.3% |
| aa5d06e | lambdas: 338 more compiler lines and the `Call` trait; same speed on the same source | 6,634 | +5.6% |
| 88cea18 | png, jpeg, http, regex, time | 6,632 | 0 |
| 515ba71 | perf-guard: a comparison stays next to its `if` when `joins` wraps it in a block; `Grid` index proven | 6,161 | -7.1% |
| dbb33ae | tuples; same speed on the same source | 6,718 | +1.3% over 88cea18 |
| 9459be1 | owning `Result<T, E>` | 6,725 | +0.1% |
| 7c9ee1a | props; +0.7% on the same source, the rest is its source | 6,862 | +2.0% |
| 15c1c87 | merges perf-guard 515ba71 | 6,374 | -7.1% |
| abe0e03 | size-where; same speed on the same source | 6,492 | +1.9% |
| 9037680 | perf-guard: merge sort without the right-end test (9214e3f); a test guarding a call that never returns jumps over it | 6,335 | -2.4% (-2.9% on the same source) |
| 3788c91 | generics3 (tags as implications, constant-factor products) | 6,276 | -0.9% |
| ee993fcb | take5 e74bb357: lambdas (captures, `Call<(A, B), R>`), about 570 more compiler lines | 6,620 | +5.5% |
| 58da92cd | perf-guard: borrow ties filed by slot and cached per area (24f59dd4); spilled areas marked, not searched | 6,339 | -4.2% |
| 5d95ae98 | take5 with async | 6,339 | 0 |
| b6c4b476 | perf-guard: distinct borrow cache keys (73ef3ff2), `VecIter::next` inlined (9272ebbd), literal first operands become immediates | 6,354 | +0.2% (the compiler's own source grew) |
| 48556b04 | take5 with jpeg-turbo2 (16-byte `mem::initialize`) | 6,364 | +0.2% |
| c0112fd0 | perf-guard: equal integer literals are one value for repeated operations | 6,370 | +0.1% |
| 5df975b1 | take5: props2's frame rule and lemmas | 6,437 | +1.0% |
| bee9c1dc | take5 with jpeg-turbo3, proven-routines, wasm-ui and lambda-moves (+0.3%: its own 83 lines and one more `Lowering` field; same speed on the same source) | 6,465 | +0.4% |
| d969e080 | jpeg-turbo4 (encoder) | 6,466 | 0 |
| 5376750d | jank-guard run 2: `==` in propositions, proven `str` slices, division obligation (also +4% on every day's compile) | 6,787 | +5.0% |
| f8d2a102 | machine-v3 | 6,804 | +0.3% |
| 6990c1ee | proven-str: borrowed facts, `Utf8` (+0.1% on the same source; the rest is 548 more lines) | 6,925 | +1.8% |
| ed7cc9ea | jpeg-turbo5 | 6,923 | 0 |
| perf-guard | imported `const` arrays indexed from program data (5c45629d); an element at a literal index is an offset (f2253166) | 6,938 | +0.2%, of which -0.03% on the same source (the rest is the source) |
| 3b50dabf | take5 as `regalloc` merged it | 6,951 | |
| 482070f6 | regalloc: a routine saves the preserved registers only once it is past its early returns | 6,918 | -0.5% |
| 328b19d1 | allocator-core: `Vec<T, A = Global>`, default type arguments | 6,942 | -0.1% over 3b50dabf |
| fb37834b | take5 with jpeg-turbo5 and perf-guard run 7 | 6,953 | +0.2% |
| 7fd62bf9 | jank-guard run 3: an `ensures` no longer assumes the facts of the structs it reads; `Grid` proves its index | 6,774 | -2.6% |
| b0eba366 | regalloc: registers saved late | 6,781 | +0.1% |
| 7a6b7afb | result-types: +0.07% on the same source; the rest is its 240 lines, which cost 135M to check because lowering a function early (`ahead` calls `function`) makes all of lowering one cycle of calls | 6,987 | +3.0% |
| a20a402e | patterns: +0.1% on the same source; the rest is 519 more compiler lines, spread over the new parser, lowering and verifier routines with no one routine standing out | 7,226 | +3.4% |
| perf-guard | the borrow summaries of a cycle of calls re-check only the routines whose callees' summaries grew (83cf53ef), same output | 6,813 | -5.7% |
| perf-guard | a single-caller routine is spliced into its caller's loops and a branch to the next instruction is not emitted (0d4ec0c5); `gives_other` split (132fdde4) | 6,800 | -0.2% |
| 4596d145 | take5 with markers, machine folds, allocator impls | 7,041 | +3.5% |
| perf-guard run 9 | `if a \|\| b { return }` is a test-and-leave per operand (00f0570f); `Vec::filled` of 1, 2, 4 or 8-byte `Copy` items is one `rep stos` (2c614369) | 7,011 | -0.4% |
| 8923a5b9 | result-types2: +2M on the same source; the rest is its 205 compiler lines (0.54M a line) | 7,124 | +1.6% |
| 96eb7f31 | machine-fold2: folding inside `repeats`, -13M on the same source | 7,109 | -0.2% |
| be5b4bd4 | struct-registers: -187M on the same source, +90M its source | 7,013 | -1.4% |
| perf-guard run 10 | the backend reuses the bytes it already encoded for the same operands (b313ec73), same output | 6,929 | -1.2% |
| perf-guard run 10 | a copy out of a slot nothing writes leaves a mention, so a loop-carried struct piece keeps its register (17c79256, a miscompile fix) | 6,980 | +0.7% |
| perf-guard run 11 | an emitter's varying number is written into the bytes it was learned at (2c46ab11), same output | 6,500 | -7.6% on the same source |
| perf-guard run 11 | the verifier forgets dead locals' cells; constant division counts reads once (2042a9a3), same output | 6,514 | -0.1% on the same source |
| take5 e7f47a3d | allocator5, utf8 induction, impl-traits (+190M: 400 compiler lines), jank-guard run 6 | 7,300 | |
| perf-guard run 11 | the sweep mention only for a target named in a later loop (f5ae902e, -0.6% on the same source); `--check` refuses a value read around a loop whose register is shared inside it; merged with take5 | 6,786 | -7.0% |
| take5 bb1bfb73 | prover-attack | 6,844 | +0.9% |
| perf-guard run 12 | a call images each distinct area of its callee's ties once, binds again only when the state those images read changed, keeps a call's targets until a slot they read is written, and finds an existing area without building one (664de37b), same output | 6,516 | -5.1% on the same source |
| perf-guard run 12 | a repeated list is one reserved run and bytes are read once per item (3ad84444): the ELF header's zeros cost 1.6M a compile instead of 2.7M | | |
| perf-guard run 12 | merged with take5 09ad60a7 (6,926) | 6,583 | -5.0% |
| perf-guard run 13 | base (take5 0f470d33) | 6,604 | |
| perf-guard run 13 | a cycle member's new ties under its first parameter are copied at once into members that pass it through unchanged (6b8db03e): 810 settle examinations become 664 | 6,531 | -1.5% on the same source |
| perf-guard run 13 | `Lowering::has_facts` remembered per type (25e02165) | 6,455 | -1.3% on the same source |
| perf-guard run 13 | integer parsing without a division per digit (72fa1b26) | 6,455 | 0 |
| perf-guard run 14 | base (take5 c2954def) | 6,452 | |
| perf-guard run 14 | a block reached by one branch keeps what that branch knew; equal comparisons and field addresses computed once; flags and repeats tables filled at once (b05635e3) | 6,466 | -0.7% on the same source |
| perf-guard run 14 | a load or store through a pointer plus a fixed offset uses the summed offset (ab1478a5) | 6,339 | -2.8% on the same source |
| perf-guard run 14 | comparisons matched by what their operands hold, opposites and negations (42dd2147) | 6,345 | -0.2% on the same source |
| perf-guard run 14 | field pointers of locals become copies (locals, 08f82922); a call that never returns is not a write (bad6a6fc) | 6,353 | 0 on the same source |
| perf-guard run 15 | base (take5 cd319c62) | 6,405 | |
| perf-guard run 15 | a sum's range is tried without the prover's case search; a goal about a value joined from an `if` splits once on its condition (83c08899), same output on 732 compiles | 6,387 | -0.3% on the same source (6,401 -> 6,383) |
| perf-guard run 16 | base (take5 02d64933) | 6,398 | |
| perf-guard run 16 | a read of a non-union field of `Node`, `Value` or `Option` assumes no facts; the union field's read, or a write through the struct, does (2a6e6a98), same output on 735 compiles | 6,145 | -4.3% on the same source (6,421 -> 6,145) |
| perf-guard run 16 | the lexer tests bytes instead of slicing and searching strings (991ea253, a02b6934): one lex of the compiler and std 160M -> 111M, every day's compile -4M | 6,081 | -1.0% |
| perf-guard run 16 | a call forgets only the fields of a `&mut` argument its callee writes, directly or through what they own or borrow (0a64c628), same output on 735 compiles | 6,069 | -0.2% |
| perf-guard run 16 | `Vec::push` splices as a room test and a store; a full Vec calls `#[no_inline] push_grown` (936c455d) | 5,968 | -1.7% (same source 6,106 -> 5,968) |
| perf-guard run 17 | base (take5 4243782a) | 5,883 | |
| perf-guard run 17 | a `&&` value an inlined routine hands to an `if`, directly, as the last operand of another `&&` or under a `!`, is threaded like any chain; the chain pass counts reads only when it threads (74301ba2) | 5,881 | -0.4% on the same source (5,906 -> 5,881) |
| perf-guard run 17 | an `if` on a value whose arm only leaves is one `jump_unless_zero` (cf3a2693) | 5,884 | 0 on the same source |
| perf-guard run 17 | a chain value is only flattened when nothing outside the chain reads it (exprc eval 1,641 -> 1,638) | 5,890 | 0 on the same source (5,915 -> 5,890 over run 17's base) |
| perf-guard run 18 | base (take5 1de48df9) | 5,915 | |
| perf-guard run 18 | `cmp $0, mem` for a value loaded only to be tested, `mov $imm, mem` for a stored literal, encodings of literal operands learned, a copy out of an address-taken local reused (bd0a5636) | 5,938 | 0 on the same source (5,938.9 -> 5,937.7); its 130 lines cost 22M |
| perf-guard run 18 | a copy's alias lasts past the end of a block or `if`; a write to an unaliased slot skips the alias scan (b1925ebe) | 5,911 | -0.5% on the same source (5,939.9 -> 5,911.1) |
| perf-guard run 19 | base (take5 b4134780) | 5,912 | |
| perf-guard run 19 | the prover interns a term in place at the end of its arena with one probe; `HashMap::get_or_insert` (cead0154), same output on 922 compiles | 5,773 | -2.4% on the same source (5,910.0 -> 5,767.5) |
| perf-guard run 19 | the evaluator's memo hashes a key once and keeps entry hashes; homes evict only busy registers (aa104a35), same output on 922 compiles | 5,752 | -0.5% on the same source (5,780.1 -> 5,751.8) |
| perf-guard run 19 | a repeated operation is keyed on the once-written slot its instruction named, not the twice-written alias it reads (94d07e1f) | 5,762 | 0 on the same source (5,761.8 -> 5,762.4) |
| perf-guard run 20 | base (take5 2c8e2de3) | 5,813 | |
| perf-guard run 20 | a name carries its word's 8-byte code from the lexer and a scope a mask of the codes bound in it; locals are found by code (f2a6184b), same output on 1,006 compiles | 5,791 | -0.5% on the same source (5,822.4 -> 5,791.3) |
| perf-guard run 20 | the x86_64 machine names its two float encoders instead of reading `float_ops` (c319ea64); machine files only | 5,790 | 0 |
| perf-guard run 20 | homes count crossed calls once per routine, rounds start from filled vectors (170dc296), same output on 1,014 compiles | 5,823 | -0.3% on the same source (5,837.7 -> 5,823.1) |
| perf-guard run 20 | merged with take5 ea8a27d3 (jank guard 12) | 5,896 | -0.7% on the same source (take5's compiler 5,939.3); take5 on its own source 5,928.9 |
| perf-guard run 21 | base (take5 38c86fa5) | 5,896 | |
| perf-guard run 21 | homes nest only between the first loop and the last, and test only slots first written there for a carried value (402430d4), same output on 1,251 compiles | 5,896 | 0 on the same source (5,896.9 -> 5,894.0) |
| perf-guard run 21 | a copy's alias made inside a block outlives the block, and one made before a loop enters it, unless its source is written at or after the start of the outermost loop around it (c05d172a) | 5,875 | -0.5% on the same source (5,894.5 -> 5,867.3) |
| perf-guard run 21 | x86_64 adds or subtracts a constant into another register with one `lea` instead of `mov` and `add`/`sub`; machine file only (a404e3db) | 5,867 | -0.2% on the same source (5,867.3 -> 5,857.5) |
| perf-guard run 21 | the backend repeats a learned encoding and fills a shape by copying 8 bytes at a time within the code instead of pushing each byte, same output on 1,254 compiles | 5,861 | -0.3% on the same source (5,857.5 -> 5,839.1); its 35 lines cost about 12M |
| perf-guard run 22 | base (take5 57838171) | 5,913 | |
| perf-guard run 22 | the inliner counts a routine's callers among the routines reachable from `main` only, so a routine whose other callers are unreachable trait thunks is spliced into its one caller's loop | 5,920 | +0.05% on the same source (5,912.5 -> 5,915.4) |
| perf-guard run 23 | base (take5 a9094c9b) | 5,920 | |
| perf-guard run 23 | the sweep drops a zero-sized copy whose destination nothing reads (2435d95c) | 5,892 | -0.5% on the same source (5,920.0 -> 5,891.8) |
| perf-guard run 23 | the sweep reads instructions in place and revisits only the writes it skipped; a routine's returns are found from its end (91c28d40), same output | 5,859 | -0.7% on the same source (5,891.8 -> 5,853.1) |
| perf-guard run 23 | merged with take5 ee53af5f (jank guard 13) | 5,868 | 0 on the same source (5,853.6) |
| perf-guard run 23 | a jump landing on an unconditional branch takes the branch's target, and the branch is left out when nothing falls into it (f29c967d) | 5,869 | -0.06% on the same source (5,853.6 -> 5,850.3) |
| perf-guard run 24 | base (take5 56f240dd) | 5,868 | |
| perf-guard run 24 | a copy of 16 bytes or more through the frame moves 16 bytes at a time through a spare vector register, 32 on x86_64/v3 (e70e5083) | 5,580 | -4.9% on the same source (5,870.9 -> 5,580.5) |
| perf-guard run 24 | a whole-width copy of a pointer to a local is followed like an offset of zero, except into a local a call writes whole (ad491f11) | 5,593 | 0 on the same source (5,580.5 -> 5,581.1) |
| perf-guard run 24 | a once-called routine whose one caller is spliced into a loop is spliced with it (ac6b6254) | 5,593 | -0.05% on the same source (5,581.1 -> 5,578.1) |
| take5 15750d0b | string builders (`"{x}"` where an `IntoString` is wanted), main returns `Result`, number conversion methods, `CallOnce` | 5,727 | |
| take5 15ba4ee4 | ideal generics over values: `Arena`/`Id`, the borrow checker's areas typed by their collection | 6,182 | +7.9% |
| take5 f231e270 | perfect references in struct fields | 6,302 | +1.9% |
| perf-guard run 25 | instances whose arguments differ only in the values their ideal parameters name share one routine; spellings compared without building strings (daa9d696) | 6,213 | -2.1% on the same source (6,345.5 -> 6,213.3) |
| e7ca0111 | take5 with `shape(T)`, as `option-patterns` branched from it | 6,393 | |
| option-patterns | payloads and `match` in propositions: +0.02% on the same source with the same output (6,399.8 -> 6,400.9); the rest is 95 compiler lines | 6,461 | +1.1% |
| option-patterns | `Option` and `Result` are patterns: the new compiler builds the old source in 6,467.8 against 6,464.6, with the same output. A `u8` tag for two variants would cost +22.8% (7,935), `some` as a function that calls `Some` +11.7% (7,216), members that call `take` +0.8% (6,524) | 6,468 | +0.1% |
| take5 39a71cc1 | perf-guard run 26 base: run 25 merged | 6,235 | |
| take5 214cc651 | `as` only on owned values (+2M on the same source) | 6,245 | +0.2% |
| take5 2ef54a96 | refinement types (+2M on the same source, the rest its source) | 6,264 | +0.3% |
| take5 e7ca0111 | `shape(T)`: 79M is `Vec::truncate`'s `data[len..self.len] = shape(T)`, 48M its compiler lines (see run 26) | 6,396 | +2.1% |
| take5 1f2216b2 | constant fact checks (0 on the same source) | 6,423 | +0.4% |
| take5 1de317a8 | `a..b` range values (+4M on the same source) | 6,432 | +0.1% |
| take5 65869fe5 | ideal fields, view checks per routine (+15M on the same source, +92M its source) | 6,538 | +1.7% |
| take5 f7e66448 | JNI (std only), prover fix | 6,537 | 0 |
| take5 a722f2ea | `Option`, `Result` as patterns (+1.5M on the same source) | 6,620 | +1.3% |
| take5 8f5c4ccc | integer conversions are methods | 6,641 | +0.3% |
| take5 82c0a7f6 | for-every carry (+19M on the same source: the carry is tried first on every `forall` goal; every day's compile +4 to +7%) | 6,710 | +1.0% |
| perf-guard run 26 | the carry is tried first only where the goal or a fact it reads looks at a neighbouring position (58946bce) | 6,697 | -2.4M over 8f5c4ccc's compiler on its source (6,659.7 -> 6,643.8, no carry 6,641.0) |
| perf-guard run 26 | a flag tested through a negation or behind a short arm of copies is threaded; `for i in (a..b)` counts (2e49f0e0) | 6,720 | +4M on the same source |
| perf-guard run 26 | one-byte tags followed by number (ee77ae71) | 6,750 | +4M on the same source |
| take5 e00486ed | offsets, language server hooks | 6,859 | |
| perf-guard run 26 | merged with take5 e00486ed | 6,899 | -0.1% on the same source (6,859.4 -> 6,852.1); its own 200 compiler lines cost 47M |
| take5 da0a5ce9 | base of `numbered-tags` | 8,664 | |
| numbered-tags | every pattern's tag is a `u8`, `Option`'s and `Result`'s too. Before the optimiser learned it: 10,630 (+22.7%) | 8,694 | +0.4%; +0.2% on the same source |

Where self-compile went on 2026-12-23, from 6,370 (c0112fd0) to 7,226
(a20a402e), +13%: today's compiler compiles c0112fd0's source in 5,919,
7% less than that morning's did, so no pass is slower than it was. All the
growth is source: 2,018 more compiler lines (+8.3%) cost 889M (+15%). About
0.3M a line is usual; dearer were jank-guard run 2 (130M for 140 lines: the
division obligation and proven `str` slices, which every program pays),
result-types (135M for 240 lines) and patterns (224M for 519 lines).

Run 10 measured each merge between run 8 and 4596d145 on the same
source (a merge's compiler on its parent's source) to split pass speed from
new source: proven-str4 6,795 (-5M); jank-guard run 4 6,831 (+1M same
source, +35M its 141 lines); machine-fold 6,901 (+16M same source, +54M its
248 compiler and 337 core lines, and 1.5 to 1.9M on every day's compile);
fixed-argument `impl`s and bare names 6,969 (+6M same source, +62M its 144
lines); markers 7,041 (-9M same source, +81M its 208 lines). machine-fold2
took back 13M of machine-fold's 16M; about 0.7M of the per-day cost is gone.

Unused text in a `std` module costs about 240 instructions a byte (lexing,
parsing, scope tables); unused functions in the program's own modules cost
about 4,300 a byte because they are checked (72b3b520). Hello world is 97M:
5M lowering, 27M checking, 39M verifying, 4M passes, 22M emitting (17.5M of
it in `routines` for 15 routines).

Emitting is 1,420M of the self-compile after b313ec73 (5,507M stop before
it). It still asks the machine file about 50k times: 13.8k `call`s (every
call's distance differs), 13.5k frame loads and stores at offsets not seen
before and 5k branch entries, at roughly 10k instructions
each in the evaluator.

Run 11: of the 43k machine-file evaluations left after b313ec73, 35k
differed from an earlier one only in a call distance, frame offset or
constant. The backend now keys a second cache on the operands with that
number replaced by its sign and bit length; two answers of one class that
differ only where the number sits as 1, 2, 4 or 8 little-endian bytes give
the field, and later numbers are written there. `--check` evaluates anyway
and stops on a difference: byte-identical on every test, day and the
compiler on x86_64, x86_64/v3 and wasm32. Emit fell from 1,420M to 920M;
hello world's emit (22M) is mostly the first evaluation of each machine
function, and 3.2M of every compile is the ELF header's 8 KB of zeros built
as an evaluator list, twice.

Where self-compile goes (cut compilers, run 11): reading 5M, lowering and
checking 2,744M, verifying 1,535M, passes 1,299M, emitting 919M. About 40%
of checking is borrow ties: 783k callee ties bound at 46k call sites,
about 1.2k instructions each; `eval` carries 135 ties and `member` 141,
and `Evaluator` methods call them constantly. impl-traits' +142M (93549679,
on one compiler) is +119M checking, +19M verifying, +25M passes, +25M
emit; it adds 42k ties (+5.4%), its five new `Evaluator` methods bind
19k of them. The cost of compiler lines is the summaries of the
`&mut self` cycle they call into, not the lines.

Verification was superlinear in a function's length: generated functions
of N statements (pg11/gen.py) cost per statement, at N = 100 / 400 / 800,
0.53 / 0.46 / 0.70M (field writes), 0.53 / 0.43 / 0.56M (guarded `if`),
1.0 / 1.1 / 1.9M (guarded index). Cells of dead temporaries stayed in the
verifier's list, so every write scanned all of them, and constant division
recounted a slot's reads over the whole routine. After 2042a9a3 field
writes are linear (0.12M), `if` is linear; guarded indexing is still
n^1.5 in the prover (`find`, `merge`, `bound`). An `if` used as a value
costs 5.4M per statement at any size, ten times the statement form: the
prover's case split, not the function's size.

`--check` over every test, day and the compiler on x86_64 and x86_64/v3
(283 compiles): shapes never differ. The loop check (a value that can
arrive over a loop's back edge, followed through copies, read while its
register is given to another value inside the loop) catches
`tests/loop_carried_piece` when the sweep mention is removed, and flags 29
compiles in 15 sources with the mention; the ones read were `Option`
payloads copied on the `none` path, whose value is never used, so the check
cannot yet tell a real case from those.

Two verifier cliffs met while doing this: facts about a struct's words past
the 64th are cleared together, so adding a field before `Backend::labels`
lost `labels.len` after every call that writes a later field (the shapes'
maps went at the end and `labels` moved first); and passing `&mut
self.field` to a function forgets the lengths of the caller's other fields
(`Lives::measure`).

Run 12, borrow ties. The self-compile's borrow analysis cost 2,046M (a
second analysis of every routine added that much): 49,335 bindings of
827,785 callee ties at 37,932 calls, 4,162 examinations of 3,355
routines. A tie set is a cross product: the 218 ties of a `Lowering`
method are 11 holder areas (strs and views inside `self`'s vectors) times
19 frozen origins (the deep contents of other fields), the closure of strs
copied between fields, and every member of the `&mut self` cycle carries
it. The cost was imaging, not the pairs: every binding recomputed the image
of each callee area (965k computations, half of them for the callee's
freed areas), and a call whose first binding grew the state bound again
(11.4k second bindings). Now a summary keeps its distinct areas and its ties
as pairs of positions in that list, each area is imaged once a binding, a
call binds again only when a slot its images read was written, what a
call's arguments point at is kept until such a write, and an area lookup
does not build an `Area`: 160 second bindings, 38,163 bindings of 734k ties,
self-compile -347M. `--check`-style A/B (pg12 `abpatch.py`, not committed):
a compiler that binds every call both ways and recomputes every kept target
agreed on all 1,002 compiles (tests and days on x86_64, v3 and wasm32, the
542 refused programs, the compiler), and stopped on the first difference
when the rebinding was broken on purpose. Settling the cycles is still about
a third of the analysis: the 96-member cycle takes three rounds (ties
11 -> 85 -> 208 -> 208 per member), each member examined four times; that is
the next lever, with how many freed areas a call images.

Run 12, small days. Splicing a shared routine of up to 128 instructions
where it is the first call of a loop (the `for` step, `step-splice` side
branch): day 1 1.433 -> 1.307M, day 3 1.73 -> 1.68, day 5 1.777 -> 1.726,
day 6 1.711 -> 1.693, day 7 0.589 -> 0.565, day 11 2.82 -> 2.74, day 12
3.596 -> 3.372; self-compile +9M and day 10's compile +3.6M (its four
copies of the lines iterator's `next`). Not merged: compile cost rises. The
rest of the gap is not calls: day 5 spends 47% in `u64::parse` (about 45
instructions a digit, the overflow test divides) and 38% in the two `Split`
iterators' byte scan; day 1 72% in `turned`.

Run 12, the loop check. Over today's 322 `--check` compiles (tests, days,
examples and the compiler on x86_64 and v3) it flagged 76; they were a
payload read under its `Option`'s flag, where the payload is left from the
last turn only on paths that set the flag to zero. The check now follows
one-byte slots known to be zero (zero literals and copies of them, never a
slot whose address is taken), marks a carried value as carried only while
such a flag is zero, carries that through copies of the flag, and drops it
in the arm an `if` on the flag (or a copy of it) takes; a size-zero copy
ends a carried value but leaves a known zero. 16 compiles in 8 sources are
still flagged (`associated`, `async`, `http_exchange`, `http_messages`,
`same_types`, `uuid`, the ray tracer, the compiler), so it is not yet a gate
in `verify.sh`; with the sweep mention removed it still refuses
`tests/loop_carried_piece`.

Not done in run 12: day 9 (the `locals` OFFSET patch with the loop check),
the `if`-as-value cliff (6.4M a statement against 0.47M for the statement
form, measured again), guarded indexing's n^1.5 in the prover, and JPEG
encode.

Run 13, the cost of a compiler line. The run-12 experiment again (pg13
`mksrc.py`, self-compile of a source with one more method, same compiler):
a 4-line `Check` method nothing calls costs 0.3M (it did before run 12 as
well); the same method called from `Check::moved` 2.0M (checking 1.0M,
passes 0.2M, emitting 0.8M: the caller's register allocation, not more
machine-file evaluations, which stay at 15,657); a 5-line `Verifier` method
joining the 76-member `&mut self` cycle 2.1M (checking 1.9M); a copied
20-line `Lowering::invert` 2.8M (1.2M checking, 2.0M verifying), a 20-line
`Verifier` method 2.6M, `Evaluator::claims` 7.8M (5.5M verifying). Half of
the borrow analysis (69 of 139 ms) is re-examining cycle members while they
settle. Members that pass their first parameter on unchanged now receive a
callee's new ties under that parameter at once (only ties a binding would
copy as they are: frozen origin, outer holder, not a view, and only along
calls where every first-parameter area of the callee's ties images to
itself); the 96-member cycle settles in 229 examinations instead of 366,
the 41-member one in 68 instead of 77: -98M. Spreading freed areas the
same way saved 25 more examinations but cost more than they saved, because
earlier frees make each examination dearer. The A/B oracle (1,036 compiles:
tests, days and examples on x86_64, v3 and wasm32, the 542 refused programs,
the compiler) is identical; a summary dump shows 15 of the compiler's 3,394
routines end with one tie more than before (sound: a tie only refuses more),
which an extra examination round on the old compiler does not produce, so
the settled result depends on the order ties arrive in.

Run 13, strings8's +95M on the same source (2310fbd1 against e6f6e779 on
e6f6e779's source): the std change costs nothing (-1M), the verifier's value
model +11M, `compiler/lowering.evg` +83M, of which 81M is `Lowering::field`
calling `has_facts` twice for every field access outside a recall. The IR
and the borrow analysis's work are identical. The fix for that branch is to
compute it once (`pg13/strings8-has-facts-once.patch`); on take5 the same
function cost 83M of every self-compile and is now cached per type.

Run 13, the small days. Integer parsing divided by 10 per digit to test for
overflow and made two `if` values per digit; a constant bound first (a
value at most (MAX - 9) / 10 cannot overflow) and statements instead of
values give day 5 1.777 -> 1.455M (rustc 1.3), day 1 1.433 -> 1.254M (rustc
1.1), day 12 3.596 -> 3.340M (rustc 3.3), exprc compile -6% and eval -9%;
day compiles move -0.8 to +0.8M. `step-splice` limited to a callee with at
most two call sites (pg13 `step-splice-sites2.patch`): self-compile +1.4M,
day 1 1.254 -> 1.128 (rustc 1.1), day 3 1.732 -> 1.682, day 6 1.711 -> 1.693,
compiles +0.2 to +0.4M on those three; days 5, 7, 10, 11 and 12 lose their
gain (their `next` has more sites). Not merged: compile cost is not <= 0.

Run 13, day 9. The `locals` OFFSET patch (pg10) on today's compiler: day 9
52.05 -> 50.57M, `tests/state_machines` now passes, the `--check` loop
check flags the same 16 compiles as without it; self-compile +16M (+0.25%),
so it stays off take5 (`pg13/locals.patch`). Not done: `flags`/`ahead` past
the never-returning guard and the second bounds test on `outside`.

Run 14, day 9 (52.0M -> 45.5M, rustc 29.0M). The guard `Grid::index`
makes, `BLOCK { BLOCK { if col >= cols br; if row < rows else br 2 } call
outside }`, is entered after its end only by the `br 2`; `repeats` and
`flags` now keep, at such an end, the loads, operations and flag values
known at that branch, and a call that never returns ends a path for them.
`flags` matches a comparison with an earlier one of the same operands
(copies by source and the writes since, literals by bytes), its opposite
(`OpInfo.opposite`) and a `!` of one, so `pop`'s `len == 0` after the
`while`'s `!is_empty()` and `unwrap`'s flag fold; a test of a comparison
nothing else reads is now dropped (`sweep` treats branch-form operations as
pure). `OFFSET` and `ELEMENT` are computed once like loads, and a load or
store through `p = q + k` reads `q` at the summed offset: that alone is
-127M on the self-compile (the compiler's `self.a.b`), every day's compile
-1.5%. The `locals` patch in its cheap form (tables by `filled`, the chain
walk only where a field pointer of a local exists) is free. Per neighbour
of the flood, about 65 instructions -> about 54; what remains against
rustc's 24: the `&Grid` header (columns, rows, cells) of `wall` and the
local `outside` is reloaded after every store (no alias facts reach the
passes), `push`'s capacity test is 7 instructions (`if self.len ==
self.capacity` in `std` makes the compiler's code 300M slower: the inliner
no longer splices `push`), and two copies of the cell. Measured and left:
copies of a field of an unexposed local numbered like loads (day 9 the
same, self-compile +2M); `push` as above.

Run 14, the cost of a compiler method (pg13 `mksrc.py`, take5's compiler ->
run 14's on the same source): a 4-line `Check` method nothing calls 0.4 ->
0.4M, called from `Check::moved` 2.0 -> 1.8M, a copied 20-line
`Lowering::invert` 2.0 -> 2.1M, `Evaluator::claims` 6.8 -> 6.7M. Not under
0.7M; not investigated further this run. Lowering, checking, borrows and
verifying by routine name (pg `mktime.sh`, ms, summed over every routine of
that name): `statement` 5.6, `new` 5.3, `lower` 5.3, `step` 4.6, `survey`
3.5, `invoke` 3.3, `reuse` 3.2, `runs` 3.2, `run` 3.2, `reaches` 2.7, of
513 ms; borrows and verifying dominate each, and `main` is charged 142 ms
of checking (the attribution counts the whole queue there).

Run 14, the loop check. `same_types`, `png` and zlib's `decompress` were
benign: the check kept a path alive after a branch out of the loop, so a
value defined on the only path into a block's end looked carried; a branch
now ends the path (16 flagged compiles -> 12, and `tests/loop_carried_piece`
is still refused with the sweep mention removed). `uuid` (and `http_*`) is
the `Option` pattern: the payload is copied whole on the `none` path and
read only under `present`, but a second `Option`'s zero flag in the same
loop takes over the payload's guard, and the flag's copies lose their
identity at joins. Keeping the first guard and moving it along a payload
copy followed by its flag copy clears `uuid` and `http_*` but brings back
`same_types` and flags day 10: one guard per value is not enough, so it is
not committed. Still flagged: `async`, `uuid`, `http_exchange`,
`http_messages`, the ray tracer and the compiler. Not a gate: `--check` on
the compiler is 94.7G instructions against 6.4G (15 times a compile).

Run 14, small days. `step-splice` (sites <= 2) on run 14: self-compile
+1.4M, day 1 1.241 -> 1.115M (rustc 1.1), day 3 1.560 -> 1.510, day 6 1.636
-> 1.617, compiles +0.1 to +0.2M; not merged (`pg13/step-splice-sites2.patch`
applies as is). Day 5's `Split` scans, day 6's `solve_down` and the
`if`-as-value lowering were not reached.

Run 15, the `if`-as-value cliff (pg11 `gen.py`, a function of N statements,
per statement): `if` statement 0.47M, `total = (if k > i { total % 1000 }
else { 1 }) + 1` 7.2M, and the same written as statements (`let t = 1; if
k > i { t = total % 1000 }; total = t + 1`) 6.9M, so the cliff is not the
`if` value but the join: every `add` asks the prover whether the sum stays in
its type's range (`narrowed`, an opportunistic proof whose failure only
makes a fresh value), and after a join the proof failed through the full
case search, eight case splits over every open clause the join left. A
sum's range is now tried without `cases` (`follows`), and before searching,
a goal whose atoms an implication mentions splits once on that
implication's condition and proves each side directly (`forked`, at most
two conditions). 7.2M -> 1.77M a statement (an `if` value whose arms bound
the sum, such as `(if c { 5 } else { 1 }) + 1`, costs 0.28M); binaries are
byte-identical on 732 compiles (tests, days, examples, the compiler, and the
messages of the 566 refused programs). Dropping the search from `narrowed`
altogether would make it 0.55M, but `tests/lemma`, `prover_steps` and
`utf8_view` then lose a range their proofs need. The compiler has about 340
`if` values (`= if`, `(if`, `, if`, `return if`); self-compile -18M on the
same source, every day's compile -0.3 to -2.8M.

Run 15, the cost of a called method (pg13 `mksrc.py` on take5 cd319c62,
phases from cut compilers): a 4-line `Check` method nothing calls -0.4M,
called from `Check::moved` 0.5M (check +0.9, emit -0.6: under the 0.7M
target on today's take5 already), a copied 20-line `Lowering::invert` 2.6M
(check 1.0, verify 1.9), `Evaluator::claims` 6.6M (check 2.1, verify 5.4);
after 83c08899 0.6 / 2.7 / 6.7M. Verifying `claims` 1,500 times over
(pg15 `rep.py`) puts 5.3M on each verification: 31 calls, of which the one
returning a `&Node` (`tree.expect`) costs about 1.6M, because the callee's
result is given `Node`'s fact, 34 `kind == K <=> typeof(payload) == T`
clauses (343 instructions) built as terms and assumed. Over a self-compile
`stated` is 6% of all instructions: 226 given and 142 proven `Node` facts,
213 `Vec<usize>` and so on; leaving out only the given `Node` facts of call
results still compiles the compiler and saves 84M (an upper bound; a
lazy statement that waits for a `typeof` or an `as` would need its own undo
at every join, so it was not built). Verification is superlinear in a
routine's calls on a wide `&mut self` (pg15 `gen2.py`: 40 `Vec` fields, N
calls of `self.touch()` and reads, verify per call 0.6 / 1.2 / 2.1M at N =
50 / 100 / 200; 4 fields 0.3 / 0.5 / 0.7M): each call spills the callee's
whole `&mut self` (80 areas) and `sweep` tests every remembered region's
plane against each of them; in the self-compile that is only 526k such
tests, so it is not where the compiler's verification goes.

Run 15, day 9 alias facts. A routine's read-only reference parameter (not
`&mut`, no `shared` reachable) is never written while the routine runs:
the checker refuses a call where a writable argument reaches what another
argument reaches (`two references passed to this call reach ...`), a `&` is
read-only all the way down, and a parameter's borrow lasts the whole call;
spliced copies keep the guarantee because the spliced body runs exactly
while the call would. `repeats` then kept loads through such a pointer, and
through pointers loaded, offset or copied from it, across stores (pg15
`frozen-loads-calls.patch`): day 9 45.5 -> 44.6M, day 8 138.4 -> 138.9M,
the compiler's own code +52M slower (the kept values live longer and
spill); killed at calls as well, day 9 46.0M. Not merged. `push` with its
own `if self.len == self.capacity { self.reserve(1) }` reproduces +296M on
the compiler's code (`push` grows past the inliner's 25-instruction limit
once `reserve` is spliced into it, so `push` is called everywhere); keeping
calls inside an `if` arm unspliced when that keeps a routine under the
limit (pg15 `push-guarded.patch`) still leaves the compiler +178M and day 9
at 54.5M. Not merged.

Run 15, small days. `str::find` scanning 16 bytes at a time with
`machine::lanes::matching` (SSE2 on every x86_64, integer lanes on wasm32;
pg15 `simd-find.patch`): day 3 1.6 -> 1.3M, day 5 1.4 -> 1.3, day 6 1.6 ->
1.5, day 7 0.5 -> 0.4, day 4 12.9 -> 12.7, self-compile -10M, but every
day's compile +3.5 to +7M (+3.3M checking the lanes module, +1.6M emitting
its first SSE instructions), so it is not merged. `step-splice` (sites <= 2)
on run 15: self-compile +1.4M again. Day 6's `solve_down` is the solution's
shape (an `Option(u64)` per character and a bound test in `cell`), not std.

Run 15, the loop check: still the same 12 compiles in 6 sources. Read in
the IR: `async` (routine 23), the compiler (routine 88) and, per run 14,
`uuid` and `http_*` are an `Option` payload left unset on the `none` path
next to a flag set to a literal; the ray tracer (routine 14) is a union
whose shorter variant leaves 4 payload bytes unset before the whole value is
stored. Benign: no BLOCK. `--check` on the compiler stops at routine 88
after 94G instructions, and all of that is the loop check, not the
encoding check (with the shape caches left on it costs the same): it walks
every loop once per candidate slot with per-slot state the size of the
routine's slots. Testing the cheap register conditions first, reading an
instruction's operands instead of scanning every slot, stopping at the
first carried read and keeping no state on dead paths take it to 77G; to
gate it, the walk needs sparse state (the few slots a candidate's value is
copied into) instead of four routine-sized vectors copied at every block.

Run 16, given facts. A field read of a struct with facts assumed them all:
`node.kind` stated `Node`'s 34 clauses (343 instructions) each time. When
every fact of a struct links a union field's `typeof` to other fields (it is
`A <=> typeof(self.u) == T`, `A => ...` or a conjunction of those: `Node`,
`Value`, `Option`), a clause can only be used together with a tag, and a tag
comes from reading the union field, so only that read assumes the facts; a
write, a move out of a union or a lending call through such a read assumes
them just before it, where they still hold. Deferring a given fact can only
lose proofs; none was lost on the 735 compiles. Given `Node` facts in a
self-compile 226 -> 35; what is still stated is 3.7% of a self-compile
(`Node` proven at its literals 0.8%, `Vec` given 1.4%, needed by index
proofs: a `Vec` read of `len` would need its facts split per clause).

Run 16, loading. For a small program, reading std is a fifth of its compile:
lexing was 143 instructions a byte (160M of a self-compile, 13% of a
90M compile), parsing about 7% more. `punct_length` searched three strings
per mark and every token start sliced the rest of the file to test for
`//`; a word's letters were tested as values. Now 111M a lex.

Run 16, `str::find` with SIMD on today's compiler: runs as in run 15, every
day's compile +2.7 to +6.6M. Not checking: `find` lowers no other routine.
The cost is loading `vector_ops`, `lanes` and `bits` (lexing and parsing,
about 1M per 100 lines), evaluating the ops' emitters, which look names up
through `use ...::*` chains that are searched again on every lookup
(caching each table's results cost more than it saved: +75M), and 1.6M
emitting the first SSE instructions. Not merged.

Run 16, `Verifier::spin` with proven indexing (its two `for` loops over
`cells` and a local `wipes`): +15.6M on today's compiler, 15.3M per
verification of `spin`. Half of it is its calls: every call on `&mut self`
spilled every field of the `Verifier`, and `sweep` followed every spilled
plane. A summary now also records the words of a parameter through which a
routine writes deeper memory, and a call forgets only the fields its callee
writes (gen2, 40 `Vec` fields, 200 `self.touch()` calls: 561M -> 389M), but
`spin`'s callees write through `self.borrows` and `self.lowering`, and a
written `&mut` field still spills the whole struct it points at: `spin` +8.7M.

Run 16, day 9. `frozen-loads-calls.patch` on today's tree: self-compile
+33M, day 9 45.1 -> 45.6M, every compile +0.7 to +1.8M. Not merged.
`push` as a test plus a `#[no_inline]` slow path (merged): day 9
45.5 -> 45.1M; the two cell copies per neighbour were not reached.

Run 17, hello world by phase (73.6M; cut compilers that stop before each
phase): up to checking 4.6; checking 21.6, which includes the lowering
and loading it asks for on demand; verifying 23.0; the inline passes 4.5;
emitting 19.9 (72% of it the evaluator running the machine's encoders). It reads 34 files, 81.8KB, of std, core, the machine
and the platform; lexing is 6.9M and parsing 7.0M (doubling each in
`load`). Every file is loaded because a name resolves to it: `use` is
already lazy, but a lookup that misses searches each `use ...::*` in order
and so loads every glob target before the one that has the name
(`machine.evg` loads `float_ops` and `simd` to find `RAX`), and
`is_float(T)` evaluates `f32`, loading `float.evg`. 28KB of the 62KB of
function bodies are never evaluated or lowered (`core/integer.evg` 6KB,
`float_ops` 4.4KB, `str` 4KB, `vec` 4.2KB, `mem` 2.1KB, `decimal` 1.5KB),
so skipping unused bodies saves at most a third of reading, about 5M a
compile; not built. Searching `use ...::*` chains is under 1M on hello and
1.5M on day 9 (the search doubled), so no index was built. What hello
pays most for is verifying the 33 library routines it reaches, which
`tests/library.sh` already verified: `library-verify.patch` (pg17), which
skips verifying a routine from a library file unless it is a member of a
generic instanced for the program's types, takes hello 73.6 -> 52.5M and
every day's compile down 15 to 27% (day 9 232.5 -> 188.4, day 1 113.3 ->
85.2), self-compile -0.6%. It changes what a compile proves, so it waits
for Jordan. `simd-find.patch` on today's tree: days +4.4 to +6.6M (with the
library patch too); not merged.

Run 17, booleans. `is_digit` used as `while i < s.len && is_digit(s[i])`,
`!is_digit(b)` or `a && is_digit(b)` kept `setcc`, `movzbq`, `test` and a
second jump: the inlined `&&` sat at the end of another `&&`'s arm, or
under a `!`. `chains` now moves such an inner link out as a sibling link
of the outer chain, and turns `!x` after a chain into an `if` with the arms
swapped, when nothing outside the chain reads the value. 1,062 -> 987
value-then-test sites in the compiler. An inlined routine that returns
early (`if x > 30 { return true; } x == 1`) still makes a value. Most of
the pass's cost was its use counts, for every slot and instruction of
every routine twice; they are now counted only when threading and filled
in bulk.

Run 17, day 9 against rustc, one neighbour pushed, from `objdump`:
ours 55 instructions, rustc's 38 (`Vec<Vec<bool>>`, so its index is two
loads and a `lea` where ours is an `imul`). Ours spends more on:
the index of `outside[cell]` computed again for the store after the read
(6: `columns`, `imul`, `add`, pointer, `lea`); the cell copied into
`reach`'s parameter registers and `&reached` made again (3); `movzbl`,
`test` where rustc does `cmpb $0, (mem)` (2); `mov $1, r; mov rb, (mem)`
for `movb $1, (mem)` (1); the Vec length loaded three times in a push
where rustc keeps it in a register (2); `je` over `jmp` for
`if wall[cell] { return }` (2, now one `jne`: 45.1 -> 44.8M). Header
loads: ours loads `wall`'s columns, rows and pointer once per neighbour
and `outside`'s columns three times; rustc loads `xs.len`, `ys.len`,
`outside`'s length and pointer from its stack frame each time too, so
hoisting `&` headers out of the loop would beat rustc's loop, not close
the gap; the gap is the repeated index and the parameter copies.

Run 17, day 10 (83.6 -> 84.1M at 936c455d): `combos_by_parity` pushes into
1,024 group Vecs that each start empty, so `push_grown` is called at each
growth, passing the item. `grow-one.patch` (pg17: `if len == capacity {
self.grow_one() }` then the store, the slow path taking no item) gives
84.1 -> 83.6M, but every day's compile +6M, from the join proof in `push`;
not merged.

Run 18, day 9 (44.8 -> 40.5M; rustc 29.0M). Per pushed neighbour, from
`objdump`: 55 instructions -> 51. `outside`'s columns and cell pointer
were copied out of the frame twice per neighbour because `outside`'s
address is taken (the first `reach` is not spliced), and a copy out of an
address-taken local was never reused; it now is while no store, returning
call or write to that local comes between. The cell test is `cmpb $0,
(mem)` and the store `movb $1, (mem)`. A read of a copy now reads the
original after the block around the copy ends; that made the outside
index's first operand the twice-written cell column, which repeated
operations cannot key on, so the store computes `row * columns + column`
again (4 instructions). Releasing at block ends only the aliases of
slots written more than once (`unsettle.patch`, pg18) gives back those 4
(day 9 40.5 -> 38.9M) but self-compile +14M, every day's compile +0.1 to
+0.4M, day 8 run +1.0M; not merged. Keeping, after an `if` whose arm
only leaves, the loads known before it (the Vec length in `push`) costs
self-compile +18M and day 10's run +0.8M; not merged. Left: the cell
copied into `reach`'s parameters and `&reached` made again (3), the Vec
length loaded after the item store (1).

Run 18, emit. A hello world's emit (19.9M) is 0.4M setting up the
backend, 1.4M + 0.9M the ELF header (evaluating `platform`, `elf`), 0.4M
the entry and 16.6M the routines: 630 IR instructions, 439 machine
evaluations (302 encoders, 113 branches, 23 literal operands), so about
35K instructions an evaluation, nearly all cold: the first call of each
machine function resolves its names, loads `float_ops` and `simd` (hello
does copy through `xmm`) and fills the memo. On the compiler the same
backend makes 16,761 evaluations; an operation with a literal operand was
evaluated every time (4,697) and is now learned like the others (973), but
an evaluation there costs about 2K, so that was 2.4M. The self-compile's
emit is 843M and is not the evaluator: register homes (`settle` 107M,
`house`, `survey`, `visit`), the shape cache (`fill` 32M, `usable` 16M,
the `Transfer` maps' probing 37M) and name resolution in the evaluator
(39M). Every line added to `machine.evg` or `asm.evg` is read by every
compile (about 0.3M per KB lexed and parsed), so the new encoders were
cut to 29 lines. Hello now: 4.7 / 21.6 / 22.5 / 4.2 / 20.2 = 73.2M
(lower / check / verify / passes / emit).

Run 18, verify over the 12 days' compiles (about 46M a day): the prover's
term store is the top entry, `Terms::finish` interning every term in a
`HashMap(Vec(usize), usize)`, which hashes the key twice on a miss (`get`
then `insert`) and copies it; its probe is 10% of the phase. Then
`combined`, `enlist`, `collect`, `add`, `eliminate`: the prover itself,
which a jank-guard agent is changing, so nothing was cut. Day 10's
`push_grown` (run 17) needs `std/collections/vec.evg`, also being changed; left.

Run 19, verify over the 12 days' compiles: 473.6M -> 423.4M. `Terms`
pushes a term's words onto the end of its children arena, hashes them
there and probes once; a hit drops the words, a miss keeps them as the
term's children, so there is no key `Vec` and no copy. Each term's hash is
kept, so a probe compares hashes before words and growing never rehashes.
The prover's next entries (`combined` 24.7M, `collect` 14.8M, `enlist`
13.8M, `add` 13.5M, `eliminate` 9.3M) are its arithmetic and walks, not
container costs; nothing was cut. `HashMap::get_or_insert(key, value)`
probes once and returns the value already there, or none after inserting;
it serves the shape cache, closures and item types (no measurable change
alone). `Memo` as a `HashMap(Vec(usize), ...)` (`memo-hashmap.patch`, pg19)
costs self-compile +42M and day 9's compile +5M: a call's key is built
per evaluation and the evaluation between the lookup and the insert inserts
too, so one probe cannot serve both. It keeps its arena of words; it now
hashes a key once and keeps entry hashes (-28M with the homes change).
`Areas`, `Summary` and `Roster` were left for the arena agent.

Run 19, emit on the self-compile (854M): `Homes::settle` 113M, mostly
linear walks of every instruction and slot up to three rounds; its
eviction scanned all 30 registers at every instruction with a busy mask,
and now walks the mask's bits. The next entries are the evaluator memo's
hash (39M, now hashed once), `HashMap(str, ...)` probes and `str` compares
for names (38M + 15M; every mention walks the local scopes comparing names
by bytes before the per-node cache), `fill` 32M, `house` 26M, `key_value`
24M, `usable` 16M, `repeat` 13M (byte-at-a-time pushes).

Run 19, hello (new source, take5 cfa76d09's std): 4.7 / 21.9 / 20.3 /
4.3 / 19.2 = 70.4M (was 73.4M). Hello copies through `xmm` because
`String::push_str` goes through `std::mem::initialize`, which moves 16
bytes at a time as `u8x16`; the emit loads `float_ops` and `simd` (175
lines) besides `platform`, `cpu` and `elf`. Not cut: the target (14M) needs
local names resolved without walking scopes by string, which is the
evaluator's design rather than a container.

Run 19, day 9 (40.5 -> 39.6M; rustc 29.0M). `unsettle.patch` dropped
aliases of twice-written slots at block ends; refusing those aliases
outright gives 38.2M but day 8 +8.6M, day 10 +3.2M, self-compile +18M
(`alias-rule.patch`, pg19). The cheap form keeps every alias and keys the
repeated operation on the slot the instruction named when that slot is
written once and the alias it reads is not: the result depends only on the
once-written value, so the key outlives the alias safely. `flood_outside`
434 -> 417 instructions, about 4 a neighbour (51 -> 47). Left: the cell
copied into `reach`'s parameters and `&reached` rebuilt (3), the Vec
length reloaded after the item store (1). Day 10's `push_grown` regression
is recovered (83.6M before the split, 83.2M now); closed.

Run 20, names in the evaluator. A mention walked the local scopes
comparing `str`s before the per-node cache. Scopes are not lexical slots:
a function call is one scope, a `let` binds by name into it (a second
`let` of the name replaces the value), and a name is local only once its
`let` has run, so a mention cannot be bound to a fixed slot without
changing that model. Instead each word token's `Symbol` (its first 8 bytes,
0 when longer) travels into `Named`, `Binding` and `Let`; a `Local` keeps
it, and a scope keeps a 64-bit mask of the codes bound in it. Two names
are equal exactly when their codes are equal and, for code 0, their bytes
are, so the walk compares one word and skips a scope whose mask lacks the
name; nothing invalidates it, since a scope only gains names until it
closes. Hashing names at each bind instead cost hello +0.4M. A front cache
of each mention's last resolution on the node (`seen`, a `Vec` of
sightings) saved 0.5M a day but cost the self-compile +100M: the writes
from `mentioned` made the evaluator's checking and verifying dearer, not
the rounds (4,403 vs 4,421 routine analyses). Not kept. Hello's emit
loaded `float_ops` (124 lines) only for `FLOAT_LOAD`, `FLOAT_STORE` and
the glob search for `through`: the machine now names `float_copy` and
`float_constant` and keeps the two opcodes, so `float_ops` is read only by
programs with float arithmetic (every day -0.8M). `simd` stays: hello's
16-byte copies are `movups` through `through`, and `vector_ops` is read
for `u8x16`'s methods. Hello by phase on take5 ea8a27d3: 4.7 / 23.6 /
21.3 / 4.4 / 18.9 = 72.9M; with run 20: 4.7 / 23.3 / 21.3 / 4.4 / 16.7 =
70.4M. Emit, sampled: name lookup was 22% of hello's emit (the local walk
and `str` compares about half, the `Mention` probe a fifth, the rest first
resolutions that load modules), now 12%, with `found` 5%; the rest of the
emit is the evaluator running encoders (`run`, `key_value`, `bytes_into`,
`concat`). The 14M target is not reached.

Run 20, `Homes::settle`. Rounds: of 2,301 settles on the self-compile,
617 are re-settles after an eviction; they replay 145K instructions
on top of the first rounds' 190K. Resuming a round from the first instruction where an evicted
slot was housed would be exact (everything before it is decided the same
way) but saves only 13% of the replay: 339 of the 617 re-settles are
caused by evicting a parameter, housed before the first instruction; not
built. The call counts, the same in every round, are now made once per
routine, and `heads`, `held` and `lent` are filled in bulk (-14.6M).
`wanted` walks 171K steps in all, so it is not the cost.

Run 20, day 9 after jank guard 12 (39.6 -> 42.0M, rustc 29.0M): 47
instructions per pushed neighbour against rustc's 38. Ours spends more on:
the cell copied into `reach`'s parameter registers (2) and `&reached` made
again (1), the Vec length loaded again after the capacity test and after
the item stores (2), `lea` then `cmpb $0, (reg)` where an indexed operand
would do (1), `mov`, `sub` for `column - 1` (1). The copies are the
alias rule the jank guard just narrowed in loops; left. zlib decompress:
take5 ba3a6863 removed `append_near` from the fast loop, so item 5 has
nothing left to spill.

Run 21, aliases after a block (soundness). `repeats` reads `from` in place
of `to` after a copy `to = from` whose `to` is written once. Before jank
guard 12 such an alias outlived every block but a loop; after it, every
block end dropped every alias. Run 21 drops at a block's `else` or `end`
only the aliases made inside that block (the copy is `to`'s one write, so
`latest[to]`, one past the last write's position, is past the block's
opening), and at a block end or a loop start only those whose `from` is
written at or after the start of the outermost loop around the point
(`latest[from] > outer`); outside every loop nothing is dropped. Why each
kept alias is sound, back edges included. (1) Made before the block
opened, in the innermost construct still open: every path from that
construct's entry to a later read passes the copy at that construct's top
level, a branch to a loop head re-enters before the copy, and nested loops
start by dropping aliases whose source the loop can write; so on every path
the last copy before the read is followed by a forward path, on which any
write to `from` comes earlier in program order than the read and drops the
alias (`overwrite`). (2) Made inside the block, `from` not written at or
after the outermost loop's start: `from` is constant from that point on,
including around every back edge, and `to` is only ever written by the
copy, so `to` equals `from` whenever `to` has been written; on a path
where it has not, `to` is never written in the routine and its read sees
no defined value either way. (3) Outside every loop there are no back
edges: a path that skips the copy reaches the read with `to` never
written. A loop start keeps an alias by (2) alone. Tested: jank guard 12's
585 generated programs (unions, options, copies, pieces; x86_64,
x86_64/v3, wasm32: all as before, `m_copy_loop` refused on wasm32 before
and after) and 600 more from its copy generator (seeds 5000, 9000), all
three targets, plus `tests/alias_after_block`. Day 9 run 42.0 -> 39.6M,
day 8 136.9 -> 134.9M, day 10 83.4 -> 83.1M, every day's compile -1.2 to
-3.1M.

Run 21, register homes' carried slots (af64c5c8). The rule pins 79 slots
on the self-compile and 3 on day 9 (all three Option payloads in
`flood_outside`: the payload written in the `some` arm and read under a
test of the flag, or copied whole with the Option). Pinning them costs the
compiler about 1M (scan kept, result ignored: 5,896.9 -> 5,896.0); the
rest of the +16M was the analysis: nesting every instruction of a routine
with a loop 7.4M, the slot loop 4.3M, the scans 3.5M. A pinned payload is
read only when its flag is set, and the flag is written on every turn, so
the pins are loose, but telling that apart needs the flag's value on each
path; not built. Nesting now walks only from the first loop to the last
and collects the slots first written there (83K of 196K instructions,
3,788 scans); -2.9M on the same source.

Run 21, examples re-measured (run 20 skipped them). On take5 38c86fa5
against run 19: the ray tracer 2,625 -> 2,639M (+0.5%), `decompress python
-6` 128 -> 132.6M (+3.4%, already 132.2M when run 20's numbers were
taken), zlib compress 730 -> 725M (-0.7%); exprc, JPEG and zlib decompress
within 0.3%. With run 21: the alias rule alone moves zlib compress 724.8 ->
729.7M (+0.7%) and everything else 0 to -0.4%; the `lea` brings zlib
compress to 718.6M and JPEG to 313.9 / 393.2 / 402.0M (-1.6 to -1.9%).

Run 21, day 9 (42.0 -> 38.3M; rustc 29.0M): 44 instructions per pushed
neighbour against rustc's 38 (run 20: 47). The alias rule above gives
back the cell copied into `reach`'s parameters (now once per popped cell,
not per neighbour), and `column - 1` is one `lea`. Left: `&reached` made
again (1), the Vec length loaded again after the capacity test and after
the item stores (2), `lea` then `cmpb $0, (reg)` where `cmpb $0,
(base,index)` would do (1). The indexed test needs a fused element, load
and branch in `Backend::step` with an encoder of base, index, scale,
offset, size and distance, one more than `encoding` carries; not built.

Run 21, emit on the self-compile. `Shape::fill` and `Backend::repeat`
pushed a learned encoding back onto the code byte by byte (32M and 13M
sampled); they now copy 8 bytes at a time within the code (`copy_back`,
proven, the same loop as zlib's `copy_words`). Using zlib's `repeat_last`
itself cost the self-compile +23M to read and prove `std::zlib::common::bytes`
and did not pay. `paste` (encoded bytes into the code, 7M) could use
`std::mem::initialize`, but its proof would cost about what it saves; left.
`house` (register homes, 32M sampled), `key_value` (21M, the evaluator's
memo keys) and `usable` (17M, a shape probe per transfer) remain. The
largest entry on the self-compile, `known` at 111M sampled, is `areas.evg`
(the verifier's areas, being changed by the arena agent), not the emit.

Run 21, hello by phase (take5 38c86fa5 -> run 21): 4.7 / 23.3 / 21.3 /
4.4 / 16.7 = 70.4M -> 4.7 / 23.2 / 21.0 / 4.3 / 16.3 = 69.5M. Hello's emit
sampled against a compiler stopped before emit: the evaluator running
encoders (`eval` 1.5M, `run` 0.8M, `slot` 0.7M, `found` 0.6M, `mentioned`
0.4M, `binary`, `operate`, `bind_coded` 0.3M each), memo keys (`key_value`
0.6M), turning the result lists into bytes (`bytes_into` 0.5M, `concat`
0.3M). No single general cost is near the 2.3M the 14M target needs: an
encoder evaluation is about 37K instructions, almost all first calls; not
cut.

Run 22, known flags through chains (patch, not merged). A 5-link
`first(start).and_then(Second {}).map(Scale).map_error(Shift).or_with(Fallback)`
is 47 instructions with 4 flag tests; the hand ladder is 39 with 2. Each
link is an inlined `if self.ok { return ... }`, a block whose one branch
leaves its `if`, followed by the next link's test of the flag the arms
just stored. `pg22/threading.patch` replaces `joins` with one general
tail duplication: after an `if` or such a block T, a following test F
(an `if`, or such a block, within 4 data instructions) whose flag is a
known literal, a copy of one, a `!` of one, or the condition of an
enclosing `if` on the path, at the end of each arm of T (recursively into
an `if` or block that ends an arm) gets F's taken arm copied there (at
most 12 instructions, 36 a merge, slots local to F renamed so each copy
writes its own); at most one arm whose flag is unknown takes F whole.
No arm may be reached by a branch to T's end. An `if` whose one arm
ends in a call that never returns is then laid out with that arm first,
so the other is the fall-through. The chain becomes 41 instructions with
2 tests (the ladder's 39 has three epilogues; what is left is phi copies
`mov r9,rdi; mov rdi,rsi; mov rsi,rdx` and a dead `mov r8d,0`); `asked`
(`if o.is_none() { return } o.unwrap()`) loses its second test. The
jank guard's generated programs agree on all three machines (gu 240,
go 168, gc 80, gp 76, gc2 300, gc3 300; gm 20 of 21, `m_copy_loop` does
not compile for wasm32 on take5 either). Cost: the pass is 160M against
the old 55M on the self-compile (one survey of slot occurrences for the
renaming, the walk, the layout); same source 5,875.5 -> 5,986.7M (+1.9%),
day compiles +0.3 to +0.5%. Gains: exprc compile 2,184.7 -> 2,143.9M and
eval 1,633.1 -> 1,592.3M (-1.9, -2.5%), day 10 run 83.0 -> 82.2M, the
chain-written HTTP examples 0.1 to 0.8% smaller (server 60,736 -> 60,544
bytes, async server 137,224 -> 137,128, loopback 27,712 -> 27,496;
compile +0.1 to +0.7M), everything else unchanged. The compiler's own
code is no faster (its code is ladders: compiled by the patch it runs
+0.15%). Measured on the way: making every early-return block an
`if`/`else` first costs +24% (the unwrap shape `jb; call abort` becomes
`jae; ...; jmp`), and copying a halting arm into an `else` costs +2%
until it is laid out first. Not merged: compile speed first.

Run 22, pipelines (take5 1406d496, `pipe`). `find` already equalled the
loop. `filter(f).count()` and `map(f).collect()` left `Filtered::next`
and `Mapped::next` out of line although each has one caller in a loop:
the inliner counted three callers, two of them two-instruction trait
thunks nothing reachable calls. Counting callers from routines reachable
from `main` (merged above) splices them: `filter.count` goes from 50
instructions in two routines (20 + 30 with a call per item) to one of 29
against the loop's 22, `map.collect` from 81 (44 + 37) to 64 against 51.
What is left per item (count: 14 against 10) is the iterator state kept
in the frame behind `lea r9,[rbp-0x28]` (`&mut self.items` of a spliced
`next`): two reloads of `[r9]` and a load and store of `[r9+8]`, and a
double jump at the exit of the nested loop. Not done.

Run 22, `--check`. On the compiler itself it is flag-free on x86_64 and
x86_64/v3 and gives the same bytes, but takes 18.3 and 19.0 s against 0.65
s without it; `tests/*.evg` and the days under `--check` on both machines
ran over 6 minutes before being stopped (verify is 47 s). Not gated; the
jank guard's report of a 138-line program (`gc/c0038_i64`) running over 10
minutes says the check's own walk blows up and needs bounding first.

Run 22, not reached: day 9's leftovers, the python -6 zlib stream and the
ray tracer differences, the three reverted day conversions (the edit
script is written against 1406d496 and no longer applies to take5).

Run 23, ghost copies. A zero-sized copy (`x = y :0`) writes no bytes; it
only keeps `x` live in register homes. The sweep counted it as neither a
write it may drop nor a read, so the ghosts of an `Option`'s `none` arm
before an abort reached the backend: 9,909 of them on the self-compile
(24,232 with the threading patch, whose layout leaves them in place of
`forward`'s `guarded`). The sweep now drops one whose destination nothing
reads, like any other idle write: no read can observe it, and the
destination's liveness matters only where it is read. -0.5% on the same
source, every day -0.2 to -0.4%, runs and examples unchanged.

Run 23, the sweep. `unwritten` copied every instruction twice and
`unread` rescanned every instruction until no slot changed. It now reads
in place, moves only what shifts, and after one backward pass revisits only
the skipped writes (the same fixpoint: a slot's read set only grows, and a
skipped write is reconsidered exactly when its slot becomes read).
`Routine::returns` looks from the end, where a returning routine has its
`RETURN`. Same output on the compiler and every day; -0.7% on the same
source.

Run 23, the threading patch (`pg23/threading23.patch`, not merged). The
pass went from 142M to 90M on the self-compile (the old `joins` is 55M):
only routines with a candidate (an `end` followed within 4 data
instructions by a test of a flag that traces to a copy or a `!`) are copied
at all, survey slot counts once per routine and the occurrences inside the
merged span per merge (a slot is local when the two counts agree), the
region is laid out straight from the rebuilt tail instead of being written
back and copied out again, `passed` tests whether an arm halts before
looking for its `if`, a block's branches come from one pairing pass, and
the second fit after the survey is gone (the survey runs first). The patch
also makes `forward`'s `guarded` dead (same output without it on the
compiler and every day), which removes 24M. Same source with the patch:
+3.3M (+0.06%) over its parent; new source +1% (750 more lines). The chain
is 41 instructions against the ladder's 39: phi copies across the arms of
the last links (`mov r9,rdi; mov rdi,rsi; mov rsi,rdx`; the ranges of
copied slots run through every arm, so `inherit` cannot reuse a dying
source's register) and one dead flag store. A sweep rule that drops a write
with no read at or after its position, or after the start of its outermost
loop (`pg23/deadstore.patch`; reads before that position cannot be reached
from it: without a back edge control only moves forward, and every back edge
around it stays inside that loop) makes the chain 40 but costs 17 to 26M,
because `unread` then has to propagate liveness from live readers only.
Not merged: chain 41 is two from the ladder.

Run 23, pipelines. `filter(f).count()` was 28 against the loop's 21: the
Filtered iterator stayed in the frame because `next`'s `self` reached the
spliced code through a copy of `&iter`, which `localize` treated as an
escape. Treating a whole-width copy of a pointer to a local like an offset
of zero (`pg23/locals.patch`, rewrites through the copy become direct, and
the copy is dropped) makes it 22. The double jump out of the nested loop
was a jump to an unconditional branch; the backend now sends every jump
landing on such a branch to its target and leaves the branch out when the
code before it cannot fall into it (f29c967d). Sound: no code runs between
the landing and the branch, so machine state at the target is the same,
and a branch whose label is the target of a loop is patched to the loop's
start exactly as `BR 0` would. Together, `count` is 21 = the loop and `find`
25 against 26. The localize rule is not merged: day 9 runs 38.34 -> 38.64M
(+0.8%; a fully localized `Vec` in `solve` is read from the frame twice where
the pointer form kept one load), while days 1, 4, 5, 10 and 12 gain 0.4 to
2%. `map(f).collect()` stays 64 against 50: `next` returns an `Option`
whose flag is tested three times; the threading patch would remove the
tests but rejects the span because its 5 ghost copies count against the
12-instruction limit.

Run 23, `--check`. All its cost was `clash`, not the learned shapes (with
`clash` off the compiler takes 0.64 s with `--check`): for every loop and
every slot it scanned every slot for a sharer and walked the loop body with
a dense copy of every slot's state, copied again at every opener. Sharers are
now counted once per loop per register, the walk keeps only the slots whose
state is not the default, stops when no slot and no saved state can hold
the value any more, and once the value is read only looks for a write of the
slot. Same verdicts (the compiler, tests and days stay flag-free on x86_64
and x86_64/v3). The compiler: 17.1 s -> 1.3 s; `gc/c0038_i64` from over 60
s to 1.1 s. The gate (`pg23/check-gate.sh`: tests and days on both
machines) takes 13 s, 28% of verify, because it compiles every test again
twice and `--check` still doubles a test's compile (69.3G against 32.8G
instructions over the tests); not gated.

Run 23, not reached: the three reverted day conversions and the pipeline
compile cost against `sum_with`/`count_with`, day 9's leftovers, the python
-6 zlib stream and the ray tracer.

Run 24, struct copies (e70e5083). A struct that has no register home is
copied through the frame: `load`, `store` and frame-to-frame `copy` moved it
8 bytes at a time through a general register, so `v.push(*r)` of a 112-byte
`Inst` was 14 loads and 14 stores into the temporary and 14 and 14 out of it
(`copy_all` in the probe: 123 instructions, 56 of them the copy). Pieces of
16 bytes or more now go through the first spare vector register (`movups`;
`vmovups` of 32 bytes on x86_64/v3, from the machine's `block_size`), so the
same copy is 7 + 7 and 7 + 7 (`*to = *from` of 112 bytes: 62 -> 34
instructions). Sound: the spare float registers are never homes (homes start
above `SPARE`) and hold nothing between instructions, and the order of the
pieces is unchanged, so each copy reads and writes the same bytes as before.
Same source -4.9%, the compiler 198KB smaller, day compiles -3 to -4%, ray
tracer 2,635.5 -> 2,598.5M (now under run 19's 2,625M), JPEG -2.2 to -3.4%,
zlib compress -0.4%, every day's run equal or faster (days 10 to 12 -0.4 to
-0.6%). Cycles fall less than instructions (2,603 -> 2,561M).

Run 24, copying straight from source to destination (patch, not merged:
`pg24/moves.patch` with `pg24/partb/moves.evg` and `passage.evg`). A late
pass on register machines turns `t = *(p + o)` whose `t` is written once, not
address-taken and read only after it, into a `MOVE` at each `STORE` of `t`
(and a narrower load at each copy out of `t`, at most one other reader keeps
a load of its own): the move loads every piece into vector registers before
storing any, so it is a memmove and overlap needs no argument. A reader is
taken only when the walk from the load reaches it with no store, call or
impure operation on any path, `p` unwritten, no loop opened after the load
still open, and without leaving the load's own block or arm; back edges:
every path to such a reader passes the load after the last entry to the
construct that holds both, and loops between are walked whole. `copy_all`'s
push becomes 14 moves; but the compiler has 44 such copies (most structs are
already split into pieces), the pass costs 13.8M and saves 14.8M, same source
+4M, no run anywhere changes. Not merged.

Run 24, localize (ad491f11). `pg23/locals.patch` made day 9 slower because
`solve`'s `floor` (64 bytes, written whole by `Floor::around`'s call) cannot
be split into pieces: once localized, each field read was a frame copy,
where through the pointer `repeats` shared one load across the loop body.
Splitting call results into pieces fixed that and made day 8 -4.5%, but cost
the self-compile +0.7% and day 9 +2.9% (eight more slots fighting for
registers); sharing repeated copies out of frame slots in `repeats` made day
9 -0.15% but cost +11M. Merged instead: a pointer chain is not followed into
a local that a call or operation writes whole with a non-word result (it
stays behind its pointer). Soundness of the copy rule, back edges included:
each link of the chain (`ADDRESS`, `OFFSET`, or the whole-width `COPY`) is
the only write to its slot, so whenever a link has been written it holds the
same address on every turn of every loop (a local's address is fixed for the
activation); any other use of a link (a call, a store of it, a partial copy)
loosens the whole chain; accesses past the local's size mark it `wide`; and
a loosened copy loosens its bases before the rewrite, so a copy that stays
never reads a dropped `ADDRESS` (`tests/localize_copied_pointer` crashes when
that order is wrong). Generated programs: jank guard 12's sets (gu 240, go
168, gc 80, gp 76, gm 20 of 21 as before) and 240 fresh `gen_alias.py`
programs (seeds 24001, 24500; two refused by the checker for an untyped
literal) agree on x86_64, x86_64/v3 and wasm32. Days 1, 5, 12 runs -2.0,
-0.6, -1.5%, day 9 -0.06%, zlib compress -0.6%.

Run 24, splicing through a closure (ac6b6254). A routine called once whose
one caller is itself called once and is being spliced into a loop is now
spliced with it, as if the call had been written in that loop; its own
routine is then called by nothing. This puts `is_fresh` into day 5's
`filter(..).count()` loop. Day 10 82.3 -> 78.8M, exprc compile -4.3%, eval
-0.7%, every day's compile -0.1 to -0.3M, same source -3M.

Run 24, pipelines (instructions per item on 100,000 items, including the
push that builds the input): `filter(f).count()` 45.3 -> 40.7 against the
loop's 38.7, `map(f).collect()` 60.1 against 51.1, `map(f).sum()` 48.1
against 39.1, `find` 39.1 against 38.0. The chain is 47 against the ladder's
39 (41 with the threading patch).

Run 24, the day conversions against current take5. Day 5's
`available.filter(closure).count()` runs 1.3984M against the template's
1.3945M (+0.28%; +2.4% before ac6b6254): the `Filtered` lives in the frame
because `Split::next` takes `&mut` of its first field, so the captured `&fresh`
is reloaded each item. Day 6's two `iter().map(closure).sum()` run +1.35%:
`VecIter::next`'s `Option` flag is stored and tested twice per item (`mov
$1; test; jne; test; je`), the case the threading patch is for. Neither is
committed; day 12 was not redone. Compile by phase, day 6 template ->
pipeline: lowering and checking 42.5 -> 44.6M (the `Mapped` and `sum`
instances, one per closure type), verifying 32.8 -> 33.0, the inline passes
13.7 -> 14.1, emit 30.7 -> 31.5; total 119.7 -> 123.2M. Not cut.

Run 24, threading (`pg23/threading23.patch` on run 24): same source +7.1M
(+0.13%), 794 more lines net, chain 41, `map(f).collect()` still 60.1 per
item: dropping unread ghost copies does not let it take the `Option` span.
Not reduced; still a patch.

Run 24, `--check`: on the tests it still nearly doubles the compile (31.2G
-> 60.7G instructions), on the days +40% (1.75G -> 2.44G). verify now
compiles the days (x86_64, and again for x86_64/v3) and the rattle examples
with `--check`; the tests stay unchecked. verify takes 39 s.

Run 24, not reached: day 9 (44 against rustc's 38 per neighbour), the python
-6 zlib stream (131.8M), `pg23/deadstore.patch`.

Run 25, where ideal generics' +8% went. The run-25 base compiler (f231e270)
compiles the source before the merge (15750d0b) in 5,800.8M and the merge's
source (15ba4ee4) in 6,211.1M, +410M: lowering and the borrow check +285M,
verifying +56M, the optimising passes +47M, emit +23M. `compiler/borrows.evg`
written with key types is not the cost: it lowers to 8,261 instructions in
117 routines against 8,254 before. The costs were: (1) a type that names a
value is spelled with the frame of the function naming it (`self@12.areas.all`),
so every function in `borrows.evg` that touched `self.loans` made its own
`Vec<Lent<Home: ..>>`, `Option<&Lent<..>>` and so on, each with its own
routines: 3,923 routines became 4,844, 2,337 types 5,671, run memo entries
1,452 to 2,845; (2) the spelling machinery in lowering (spellings are lists of
byte values: `is_byte`, `push_bytes`, `key_value`, string allocation), which
made lowering alone 640 -> 774M (+21%) while the lowered code grew 5%
(125,018 -> 131,227 instructions); (3) the feature's own compiler source:
the evaluator lowers to 1,905 more instructions and lowering to 2,178 more.

Run 25, sharing (daa9d696). A routine is requested under a key of its
declaration, every scope around it (table, locals, implementor) and, for a
type that names a value, its template and arguments, with each frame stamp
(`@12`, `@12#2`, `~123`, `?4`) renamed in order of first appearance. A
second function with the same key takes the first one's routine. Sound
because a proposition cannot read an ideal parameter (lowering refuses it),
so code and proofs do not depend on the value named, and because only stamps
are renamed: two arguments that name one value keep one name and the rest of
each spelling (paths, prefixes) is compared as written, so the body's type
checks see the same text. 728 routines are shared (4,855 -> 4,127, 181
keys). Also: `rebased` returns a type that names none of the roots it
replaces without rebuilding it, `tied`, `resulting` and `names` walk the
type without collecting spellings, and a run's memo key packs a list of
bytes eight to a word. Same source 6,345.5 -> 6,213.3M (-2.1%); sharing
alone was -1.5%, the rest -0.6%. Lowering now 766M. Renaming whole spellings
(not just stamps) shares 2KB more and is -0.3% more, but makes `x.a` and
`x.a.b` look unrelated to the key, so it was not taken. Every test, day and
example compiles byte-identical except `tests/tied_ids` (18,984 -> 18,040
bytes).

Run 25, programs that use no keys, compilers built from each commit and
compiling its own std (hello / day 8 / 9 / 10 compile): 1d369263 69.2 /
180.5 / 214.5 / 169.5; CallOnce 862abb58 69.3 / 180.7 / 214.6 / 169.6;
15750d0b 69.2 / 180.6 / 214.5 / 169.6; ideal generics 15ba4ee4 69.4 / 181.0
/ 215.0 / 170.1 (+0.2 to +0.3%); perfect fields f231e270 69.9 / 182.4 /
216.8 / 171.8 (+0.7 to +1.0%; hello's binary is identical, day 9's differs in
a few bytes, same size). Day 9 by phase, 15ba4ee4 -> f231e270: lowering and
borrow check 61.9 -> 63.3M, verifying 82.0 -> 82.3, optimising 25.8 ->
25.8, emit 45.3 -> 45.4: the cost is in lowering and checking, spread thin
(no new routine above 0.1% of the compile; `carries`, `lendable` and the
`each` lookups of `next`/`iter` together under 0.2%). Not cut. The string
builder cost was not re-measured: commits before 1d369263 no longer compile
with today's compiler (`as` between numbers), and std's own messages use
builders, so no program is free of it.

Run 25, not reached: the iterator `Option` flag threading
(`pg23/threading23.patch`, last measured +7.1M same source, chain 41 per
item against 39).

Run 26, `shape(T)` (+131M). By phase (cut compilers): lowering and the
borrow check +109M, verifying +8M, passes +9M, emit +5M. The shape compiler
on the old compiler source with the new std costs 6,347 (+83M); the
compiler's own 220 new lines are the other 48M. Of the 83M: `Vec::truncate`
writing `self.data[len..self.len] = shape(T)` is 79M (the old trusted
`vacate` call in its place: 6,268). The run assignment's `TAG` kills the
items through the pointer, so `truncate`'s borrow summary records a free of
the Vec's items; every `clear`, `truncate` and `drop` of a Vec of items that
need no drop passes it up the `&mut self` cycle: summary frees 115,235 ->
125,439, imaged at each call site (`image`, `strike`, `bind`). The kill is
needed (a `&T` into an item must not outlive its becoming a `shape`), and
the trusted `vacate` it replaced did not record it, so it stays. `Option`'s
`T | shape(T)` is 10.6M, the store checks (`VACANT`) 3M, sort's
`needs_drop` facts 1.4M.

Run 26, ideal fields and view checks (65869fe5, +106M): +15M on the same
source, the rest its source; lowering and checking +56M, verifying +35M,
passes +11M, emit +6M. Not split further.

Run 26, the for-every carry (82c0a7f6) cost every day's compile 4 to 7%
(day 2 168.9 -> 181.4M, hello 70.9 -> 73.5M) for 0.3% of the self-compile:
`supposed` costs about 380k instructions a goal and was tried before the
ordinary proof on every `forall` goal (`ranged`, `seamed` likewise). Only
facts that read a neighbouring position (`a[i - 1]`, `a[i + 2]`) need it
first: an ordinary proof fails slowly there (utf8_push 1,810M with the
ordinary proof first). The carry is now tried first when the goal reads
the array at `index + k`, or a known fact it reads does; otherwise after the
ordinary proof. Day 2 169.8M, hello 70.9M; utf8 141.3 -> 134.4, utf8_view
180.4 -> 173.5, utf8_push 211.5 -> 202.4, utf8_append 183.2 -> 176.1.

Run 26, iterator flags (per item, 1M items): `(0..n).map(f).sum()` 15 ->
8 against the `for` loop's 7. `Range::next`'s tag was tested after its block
through `is_none`'s negation, and `Mapped::next`'s `none` arm stored its own
tag before branching out, so neither block was threaded. The flag pass now
watches the operand of a negation that sits between a block and its test,
and copies an arm of up to six literals and copies into the branch that
leaves through it; the outer test is then threaded too, and the `unwrap`'s
never-taken panic goes. `for i in (a..b)` parses as the counted loop.
Same source +4M (the pass); 250 test binaries are smaller, `png` (+96 bytes)
and `time` (+552) larger by copied arms, no run slower.

Run 26, numbered tags: the flag pass followed only 0 and 1. It now keeps a
one-byte slot's number, threads a block whose exit is tested by `tag ==
literal` (the comparison decided by the op's `fold:`), and decides such a
comparison when the tag is known. Three-variant early exits (`if s is End {
break } if s is Skip { continue }`, `Skip` never made) 11 -> 6 per item, the
same as two variants. A `match` whose three arms all continue is not
threaded (14.0 per item against two variants' 14.3), and nor is a loop
that makes all three variants (15.5): following it would need the rest of
the loop copied per variant. Same source +4M.

Run 26, not reached: key-type spellings (`compiler/instance_key.evg`),
perfect-fields and string builders.

`numbered-tags`, a `u8` tag for two variants. What the `bool` had: its test
is an `if` on the byte, where `tag == 0` was a literal, a comparison and an
`if`. `joins` saw no flag before its test and left `try_index(i).unwrap()` as
two tests: letting it take the `else` arm of the test brought self-compile
from +22.5% to +2.0%. The rest: the comparison is not made at all where an
`if` asks it (lowering; `zeros` after inlining and in `&&` chains), a literal
no longer waits before the load it is compared with, and `flags` knows a byte
that is only known not to be 0, leaves through an `else`, and skips an `if`
whose only arm is its `else`. Day 7 runs 4.2% fewer instructions, day 6 1.1%,
no day, zlib or the ray tracer more; binaries are 0.1 to 1.1% smaller on all
three machines, the compiler 0.3% larger. Compiling a day costs +0.7 to +1.0%
(1.2 to 2.0M): verifying a number costs more than verifying a truth (its
bounds, and `!= 0` as `< 0 || > 0`), about 1.6M of day 5's 79M, and 0.6M is
lowering. Paid back in part by unused blocks dropped in place (`loosen`, -3M
of `fmt_check`'s 869M) and by the verifier keeping its table of type models
between routines. A three-variant loop is as it was.

## Days

Compile / run, Evergreen.

| Commit | 01 | 02 | 03 | 04 | 05 | 06 | 07 | 08 | 09 | 10 | 11 | 12 |
|--------|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 65cdd73 | 101 / 1.4 | 185 / 0.4 | 91 / 1.8 | 132 / 12.7 | 185 / 1.9 | 140 / 2.3 | 107 / 0.5 | 277 / 372 | 274 / 76.7 | 211 / 93.4 | 159 / 3.2 | 286 / 4.1 |
| d9983e4 | 102 / 1.4 | 169 / 0.4 | 92 / 1.7 | 132 / 12.2 | 168 / 1.9 | 140 / 1.8 | 107 / 0.5 | 240 / 456 | 257 / 71.1 | 211 / 89.0 | 158 / 3.1 | 268 / 4.0 |
| 4acc661 | 126 / 1.4 | 172 / 0.4 | 116 / 1.7 | 136 / 12.2 | 181 / 1.9 | 144 / 1.8 | 125 / 0.5 | 234 / 456 | 227 / 71.1 | 194 / 89.0 | 154 / 3.1 | 238 / 4.0 |
| 26653a2 | 138 / 1.4 | 189 / 0.4 | 127 / 1.7 | 148 / 15.3 | 198 / 1.9 | 157 / 1.9 | 138 / 0.6 | 259 / 461 | 248 / 115.8 | 217 / 95.0 | 174 / 3.3 | 269 / 3.9 |
| 88cea18 | 142 / 1.5 | 191 / 0.4 | 130 / 1.8 | 150 / 15.3 | 201 / 1.9 | 159 / 1.8 | 140 / 0.7 | 263 / 461 | 250 / 115.8 | 221 / 90.1 | 178 / 3.3 | 271 / 3.9 |
| 515ba71 | 134 / 1.5 | 180 / 0.4 | 122 / 1.8 | 142 / 13.9 | 189 / 1.9 | 150 / 1.8 | 132 / 0.7 | 247 / 458 | 242 / 70.6 | 208 / 88.8 | 167 / 3.1 | 255 / 3.9 |
| 7c9ee1a | 145 / 1.5 | 196 / 0.4 | 133 / 1.8 | 154 / 15.3 | 206 / 1.9 | 162 / 1.8 | 144 / 0.7 | 269 / 461 | 255 / 115.8 | 225 / 90.1 | 181 / 3.3 | 277 / 3.9 |
| abe0e03 | 137 / 1.5 | 185 / 0.4 | 125 / 1.8 | 145 / 13.9 | 194 / 1.9 | 154 / 1.8 | 135 / 0.7 | 253 / 458 | 247 / 70.6 | 212 / 88.8 | 171 / 3.1 | 261 / 3.9 |
| 9037680 | 134 / 1.5 | 185 / 0.4 | 123 / 1.8 | 143 / 13.5 | 195 / 1.9 | 151 / 1.7 | 133 / 0.6 | 256 / 425 | 247 / 70.4 | 208 / 88.4 | 167 / 3.0 | 259 / 3.9 |
| 58da92cd | 137 / 1.5 | 188 / 0.4 | 125 / 1.8 | 145 / 13.5 | 200 / 1.8 | 153 / 1.7 | 135 / 0.6 | 227 / 141 | 251 / 70.4 | 211 / 88.4 | 170 / 3.0 | 262 / 3.9 |
| b6c4b476 | 137 / 1.5 | 188 / 0.4 | 125 / 1.8 | 144 / 13.5 | 200 / 1.8 | 153 / 1.7 | 135 / 0.6 | 227 / 141 | 251 / 70.4 | 211 / 88.4 | 170 / 3.0 | 262 / 3.9 |
| 48556b04 | 141 / 1.5 | 193 / 0.4 | 129 / 1.8 | 149 / 13.5 | 204 / 1.8 | 157 / 1.7 | 139 / 0.6 | 232 / 141 | 255 / 70.4 | 215 / 88.4 | 174 / 3.0 | 266 / 3.9 |
| c0112fd0 | 141 / 1.5 | 193 / 0.4 | 129 / 1.8 | 149 / 13.5 | 204 / 1.8 | 157 / 1.7 | 139 / 0.6 | 232 / 141 | 255 / 69.3 | 215 / 88.4 | 174 / 3.0 | 266 / 3.9 |
| bee9c1dc | 139 / 1.5 | 190 / 0.4 | 128 / 1.8 | 147 / 13.5 | 201 / 1.8 | 156 / 1.7 | 137 / 0.6 | 229 / 141 | 252 / 69.3 | 213 / 88.4 | 172 / 3.0 | 263 / 3.9 |
| ed7cc9ea | 149 / 1.5 | 207 / 0.4 | 139 / 1.8 | 155 / 13.5 | 213 / 1.8 | 164 / 1.7 | 145 / 0.6 | 239 / 141 | 264 / 69.3 | 231 / 88.2 | 180 / 3.0 | 281 / 3.7 |
| perf-guard | 148 / 1.5 | 207 / 0.4 | 138 / 1.8 | 154 / 13.5 | 212 / 1.8 | 164 / 1.7 | 144 / 0.6 | 239 / 141 | 264 / 69.3 | 231 / 88.1 | 180 / 3.0 | 280 / 3.7 |
| 3b50dabf | 148 / 1.5 | 207 / 0.4 | 139 / 1.8 | 155 / 13.5 | 212 / 1.8 | 164 / 1.7 | 145 / 0.6 | 239 / 141 | 263 / 69.3 | 231 / 88.2 | 180 / 3.0 | 280 / 3.7 |
| 482070f6 | 148 / 1.5 | 206 / 0.4 | 138 / 1.8 | 154 / 13.5 | 211 / 1.8 | 163 / 1.7 | 144 / 0.6 | 238 / 141 | 263 / 69.3 | 230 / 88.2 | 179 / 3.0 | 279 / 3.7 |
| 328b19d1 | 150 / 1.5 | 209 / 0.4 | 141 / 1.8 | 157 / 13.5 | 214 / 1.8 | 166 / 1.7 | 148 / 0.6 | 241 / 141 | 266 / 68.3 | 233 / 87.5 | 182 / 3.0 | 282 / 3.7 |
| fb37834b | 150 / 1.5 | 208 / 0.4 | 140 / 1.8 | 157 / 13.5 | 214 / 1.8 | 165 / 1.7 | 147 / 0.6 | 240 / 141 | 265 / 68.3 | 232 / 87.4 | 182 / 3.0 | 281 / 3.7 |
| 7fd62bf9 | 143 / 1.5 | 199 / 0.4 | 133 / 1.8 | 149 / 13.5 | 205 / 1.8 | 158 / 1.7 | 140 / 0.6 | 232 / 141 | 260 / 68.7 | 223 / 87.4 | 174 / 3.0 | 272 / 3.7 |
| b0eba366 | 142 / 1.5 | 199 / 0.4 | 133 / 1.8 | 149 / 13.5 | 204 / 1.8 | 158 / 1.7 | 140 / 0.6 | 231 / 141 | 259 / 67.6 | 223 / 87.4 | 174 / 3.0 | 272 / 3.7 |
| 7a6b7afb | 142 / 1.5 | 199 / 0.4 | 133 / 1.8 | 149 / 13.5 | 204 / 1.8 | 158 / 1.7 | 140 / 0.6 | 232 / 141 | 260 / 67.6 | 223 / 87.4 | 174 / 3.0 | 272 / 3.7 |
| a20a402e | 142 / 1.5 | 199 / 0.4 | 133 / 1.8 | 149 / 13.5 | 204 / 1.8 | 158 / 1.7 | 140 / 0.6 | 231 / 141 | 259 / 67.9 | 223 / 87.5 | 174 / 3.0 | 271 / 3.7 |
| perf-guard | 142 / 1.5 | 198 / 0.4 | 133 / 1.8 | 149 / 13.5 | 204 / 1.8 | 157 / 1.7 | 140 / 0.6 | 231 / 141 | 263 / 57.7 | 222 / 87.4 | 174 / 3.0 | 270 / 3.7 |
| 4596d145 | 144 / 1.4 | 200 / 0.4 | 135 / 1.8 | 150 / 13.4 | 205 / 1.8 | 159 / 1.7 | 141 / 0.6 | 232 / 141 | 265 / 56.6 | 223 / 87.4 | 175 / 3.0 | 271 / 3.7 |
| perf-guard run 9 | 144 / 1.4 | 200 / 0.4 | 135 / 1.8 | 150 / 13.4 | 204 / 1.8 | 159 / 1.7 | 141 / 0.6 | 231 / 141 | 264 / 51.7 | 222 / 87.2 | 174 / 2.9 | 269 / 3.7 |
| be5b4bd4 | 140 / 1.4 | 194 / 0.4 | 131 / 1.7 | 145 / 13.4 | 200 / 1.8 | 154 / 1.7 | 137 / 0.6 | 226 / 139 | 257 / 52.0 | 216 / 82.6 | 169 / 2.8 | 263 / 3.6 |
| perf-guard run 10 | 140 / 1.5 | 194 / 0.4 | 131 / 1.7 | 145 / 13.4 | 201 / 1.8 | 154 / 1.7 | 137 / 0.6 | 226 / 139 | 257 / 52.1 | 217 / 82.3 | 170 / 2.8 | 265 / 3.6 |
| take5 e7f47a3d | 124 / 1.5 | 196 / 0.4 | 115 / 1.7 | 134 / 13.4 | 190 / 1.8 | 143 / 1.7 | 126 / 0.6 | 217 / 139 | 262 / 52.1 | 208 / 84.2 | 160 / 2.8 | 256 / 3.7 |
| perf-guard run 11 | 122 / 1.4 | 192 / 0.4 | 113 / 1.7 | 130 / 13.4 | 186 / 1.8 | 139 / 1.7 | 122 / 0.6 | 210 / 139 | 252 / 52.0 | 196 / 83.9 | 152 / 2.8 | 244 / 3.6 |
| take5 09ad60a7 | 123 / 1.4 | 193 / 0.4 | 113 / 1.7 | 131 / 13.4 | 187 / 1.8 | 140 / 1.7 | 123 / 0.6 | 211 / 139 | 253 / 52.0 | 197 / 83.9 | 153 / 2.8 | 245 / 3.6 |
| perf-guard run 12 | 121 / 1.4 | 191 / 0.4 | 112 / 1.7 | 129 / 13.4 | 185 / 1.8 | 138 / 1.7 | 121 / 0.6 | 209 / 139 | 251 / 52.0 | 195 / 83.9 | 151 / 2.8 | 243 / 3.6 |
| perf-guard run 13 | 121 / 1.25 | 192 / 0.37 | 112 / 1.7 | 129 / 13.4 | 185 / 1.46 | 138 / 1.7 | 121 / 0.6 | 208 / 139 | 250 / 52.0 | 195 / 83.8 | 151 / 2.8 | 243 / 3.34 |
| perf-guard run 14 | 118 / 1.24 | 186 / 0.4 | 109 / 1.56 | 126 / 12.9 | 180 / 1.45 | 134 / 1.64 | 118 / 0.55 | 202 / 138 | 242 / 45.5 | 190 / 83.6 | 147 / 2.74 | 236 / 3.31 |
| take5 cd319c62 | 118 / 1.2 | 187 / 0.4 | 109 / 1.6 | 126 / 12.9 | 180 / 1.4 | 134 / 1.6 | 118 / 0.5 | 202 / 138 | 242 / 45.5 | 190 / 83.6 | 147 / 2.7 | 236 / 3.3 |
| perf-guard run 15 | 118 / 1.2 | 184 / 0.4 | 109 / 1.6 | 125 / 12.9 | 179 / 1.4 | 135 / 1.6 | 117 / 0.5 | 200 / 138 | 240 / 45.5 | 189 / 83.6 | 146 / 2.7 | 234 / 3.3 |
| take5 02d64933 | 118 / 1.2 | 184 / 0.4 | 109 / 1.6 | 125 / 12.9 | 179 / 1.4 | 135 / 1.6 | 117 / 0.5 | 200 / 138 | 240 / 45.5 | 189 / 83.6 | 146 / 2.7 | 234 / 3.3 |
| perf-guard run 16 | 114 / 1.2 | 179 / 0.4 | 104 / 1.6 | 121 / 12.6 | 173 / 1.4 | 130 / 1.6 | 113 / 0.5 | 195 / 137 | 233 / 45.1 | 183 / 84.1 | 142 / 2.7 | 228 / 3.3 |
| take5 4243782a | 113 / 1.2 | 178 / 0.4 | 104 / 1.6 | 120 / 12.6 | 172 / 1.4 | 129 / 1.6 | 112 / 0.5 | 194 / 137 | 231 / 45.1 | 182 / 84.1 | 140 / 2.7 | 226 / 3.3 |
| perf-guard run 17 | 112 / 1.2 | 176 / 0.4 | 103 / 1.6 | 119 / 12.6 | 171 / 1.4 | 129 / 1.5 | 112 / 0.5 | 192 / 137 | 229 / 44.8 | 181 / 84.1 | 140 / 2.7 | 224 / 3.3 |
| take5 1de48df9 | 113 / 1.2 | 177 / 0.4 | 104 / 1.6 | 119 / 12.6 | 171 / 1.4 | 129 / 1.5 | 112 / 0.5 | 193 / 137 | 229 / 44.8 | 181 / 84.1 | 140 / 2.7 | 225 / 3.3 |
| perf-guard run 18 | 112 / 1.2 | 176 / 0.4 | 103 / 1.6 | 119 / 12.0 | 171 / 1.4 | 129 / 1.4 | 112 / 0.5 | 192 / 134 | 228 / 40.5 | 181 / 83.4 | 140 / 2.7 | 224 / 3.3 |
| take5 b4134780 | 112 / 1.2 | 176 / 0.4 | 103 / 1.6 | 119 / 12.0 | 171 / 1.4 | 129 / 1.4 | 112 / 0.5 | 192 / 134 | 228 / 40.5 | 181 / 83.4 | 140 / 2.7 | 224 / 3.3 |
| perf-guard run 19 | 108 / 1.2 | 167 / 0.4 | 100 / 1.6 | 115 / 12.0 | 163 / 1.4 | 124 / 1.4 | 107 / 0.5 | 183 / 134 | 217 / 39.6 | 175 / 83.2 | 135 / 2.7 | 215 / 3.3 |
| take5 ea8a27d3 | 111 / 1.2 | 171 / 0.4 | 102 / 1.6 | 118 / 12.1 | 166 / 1.4 | 128 / 1.5 | 110 / 0.5 | 188 / 137 | 223 / 42.0 | 179 / 83.4 | 139 / 2.7 | 220 / 3.3 |
| perf-guard run 20 | 108 / 1.2 | 167 / 0.4 | 99 / 1.6 | 114 / 12.1 | 162 / 1.4 | 124 / 1.5 | 107 / 0.5 | 183 / 137 | 218 / 42.0 | 174 / 83.4 | 135 / 2.7 | 215 / 3.3 |
| perf-guard run 21 | 106 / 1.2 | 165 / 0.4 | 98 / 1.5 | 113 / 11.7 | 160 / 1.4 | 122 / 1.4 | 106 / 0.5 | 180 / 135 | 214 / 38.3 | 173 / 83.0 | 133 / 2.7 | 212 / 3.2 |
| take5 57838171 | 109 / 1.2 | 168 / 0.4 | 103 / 1.6 | 116 / 11.7 | 167 / 1.4 | 126 / 1.4 | 109 / 0.5 | 186 / 135 | 220 / 38.3 | 176 / 83.0 | 136 / 2.7 | 216 / 3.2 |
| perf-guard run 22 | 109 / 1.1 | 168 / 0.4 | 103 / 1.6 | 116 / 11.7 | 167 / 1.4 | 126 / 1.4 | 110 / 0.5 | 186 / 135 | 220 / 38.3 | 176 / 83.0 | 136 / 2.7 | 216 / 3.2 |
| perf-guard run 23 | 108 / 1.1 | 167 / 0.4 | 103 / 1.6 | 116 / 11.7 | 166 / 1.4 | 125 / 1.4 | 109 / 0.5 | 185 / 135 | 218 / 38.2 | 174 / 82.7 | 135 / 2.7 | 214 / 3.2 |
| perf-guard run 24 | 105 / 1.1 | 162 / 0.4 | 99 / 1.6 | 111 / 11.7 | 160 / 1.4 | 120 / 1.4 | 105 / 0.5 | 179 / 135 | 210 / 38.2 | 167 / 78.8 | 130 / 2.7 | 206 / 3.1 |
| take5 f231e270 | 108 / 1.1 | 166 / 0.4 | 103 / 1.6 | 116 / 11.7 | 164 / 1.4 | 125 / 1.4 | 109 / 0.5 | 182 / 135 | 217 / 38.2 | 172 / 78.2 | 134 / 2.7 | 210 / 3.1 |
| perf-guard run 25 | 108 / 1.1 | 166 / 0.4 | 103 / 1.6 | 116 / 11.7 | 164 / 1.4 | 125 / 1.4 | 109 / 0.5 | 182 / 135 | 217 / 38.2 | 172 / 78.2 | 134 / 2.7 | 210 / 3.1 |
| take5 e00486ed | 117 / 1.1 | 182 / 0.4 | 111 / 1.6 | 124 / 11.7 | 178 / 1.4 | 133 / 1.4 | 117 / 0.5 | 198 / 135 | 233 / 38.2 | 181 / 78.1 | 143 / 2.7 | 225 / 3.1 |
| perf-guard run 26 | 111 / 1.0 | 170 / 0.4 | 105 / 1.6 | 118 / 11.7 | 168 / 1.4 | 127 / 1.4 | 111 / 0.5 | 188 / 135 | 221 / 38.2 | 175 / 78.0 | 137 / 2.7 | 216 / 3.1 |
| take5 da0a5ce9 | 131 / 1.0 | 190 / 0.4 | 124 / 1.6 | 138 / 11.7 | 190 / 1.4 | 148 / 1.4 | 130 / 0.5 | 210 / 135 | 243 / 38.2 | 198 / 77.9 | 158 / 2.7 | 240 / 3.1 |
| numbered-tags | 132 / 1.0 | 192 / 0.4 | 125 / 1.5 | 139 / 11.6 | 192 / 1.4 | 150 / 1.3 | 132 / 0.5 | 211 / 135 | 245 / 38.1 | 200 / 77.3 | 160 / 2.7 | 241 / 3.1 |
Day 8 went from 342 to 456 at 33d98d0 on purpose: the branch-free merge
runs more instructions in fewer cycles (193M against 207M). At 2ef4dc75 it
sorts with `sort_by_key`, a radix sort: 141M instructions and 67M cycles
(best of 9) against rustc's 234M and 70M.

Self-compile cost of one more `Vec` field on `Lowering`: 5.4M instructions
(4 fields) or 2.6M (40 fields) before 24f59dd4, 3.3M and 1.9M after
58da92cd.

## References

rustc 1.99 `-O` and `go build` (fresh cache warmed with the standard
library), compile / run. Compiling counts every process the driver starts.

| | 01 | 02 | 03 | 04 | 05 | 06 | 07 | 08 | 09 | 10 | 11 | 12 |
|-|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| rustc -O | 394 / 1.1 | 633 / 911 | 525 / 1.7 | 565 / 28.6 | 1,578 / 1.3 | 931 / 1.0 | 427 / 0.7 | 2,182 / 234 | 1,944 / 29.0 | 1,849 / 145 | 1,346 / 4.7 | 3,115 / 3.3 |
| go build | 893 / 1.7 | 905 / 1,073 | 886 / 2.7 | 901 / 70.7 | 1,016 / 2.2 | 927 / 2.9 | 889 / 1.2 | 1,125 / 725 | 1,071 / 44.8 | 999 / 202 | 929 / 4.2 | 1,103 / 5.2 |

## Rattle examples

Run instructions (M) on the inputs of `examples/rattle/*/bench.sh`;
the ray tracer renders stairs 32x18.

| Commit | ray_tracer | zlib compress | zlib decompress | decompress python -6 | exprc compile | exprc eval |
|--------|-----------:|--------------:|----------------:|---------------------:|--------------:|-----------:|
| 88cea18 | 2,713 | 864 | 159 | 149 | 3,406 | 2,009 |
| 515ba71 | 2,655 | 831 | 154 | 142 | 3,396 | 1,997 |
| 9037680 | 2,636 | 820 | 152 | 140 | 3,393 | 1,993 |
| 58da92cd | 2,636 | 820 | 152 | 140 | 3,393 | 1,993 |
| b6c4b476 | 2,636 | 818 | 152 | 140 | 3,388 | 1,995 |
| perf-guard | 2,636 | 786 | 152 | 140 | 3,106 | 1,995 |
| 3b50dabf | 2,636 | 786 | 152 | 140 | 3,050 | 1,939 |
| 482070f6 | 2,636 | 785 | 150 | 138 | 2,851 | 1,939 |
| a20a402e | 2,635 | 784 | 150 | 138 | 2,843 | 1,935 |
| perf-guard | 2,635 | 777 | 150 | 138 | 2,678 | 1,885 |
| 4596d145 | 2,630 | 777 | 150 | 138 | 2,672 | 1,885 |
| perf-guard run 9 | 2,630 | 776 | 150 | 138 | 2,672 | 1,885 |
| be5b4bd4 | 2,626 | 773 | 149 | 137 | 2,607 | 1,822 |
| perf-guard run 10 | 2,632 | 773 | 149 | 137 | 2,610 | 1,825 |
| perf-guard run 11 | 2,633 | 773 | 149 | 137 | 2,607 | 1,822 |
| perf-guard run 12 | 2,633 | 773 | 149 | 137 | 2,607 | 1,822 |
| perf-guard run 13 | 2,633 | 773 | 149 | 137 | 2,448 | 1,663 |
| perf-guard run 14 | 2,633 | 747 | 143 | 131 | 2,413 | 1,661 |
| perf-guard run 16 | 2,633 | 739 | 143 | 131 | 2,208 | 1,638 |
| perf-guard run 17 | 2,633 | 726 | 141 | 129 | 2,208 | 1,638 |
| perf-guard run 18 | 2,625 | 730 | 141 | 128 | 2,192 | 1,636 |
| perf-guard run 19 | 2,625 | 730 | 141 | 128 | 2,192 | 1,636 |
| take5 38c86fa5 | 2,639 | 725 | 142 | 133 | 2,198 | 1,634 |
| perf-guard run 21 | 2,636 | 719 | 142 | 132 | 2,185 | 1,633 |
| perf-guard run 22 | 2,636 | 719 | 142 | 132 | 2,185 | 1,633 |
| perf-guard run 23 | 2,636 | 719 | 142 | 132 | 2,180 | 1,631 |
| perf-guard run 24 | 2,599 | 712 | 142 | 132 | 2,087 | 1,619 |

## Day 9 against rustc

69.3M for three runs, then 67.9M at a20a402e, now 57.7M against rustc's
28.3M. `Grid` proving its index (7fd62bf9) cost 0.4M at the time; under
today's compiler the proven form is 0.6M cheaper than the old one.
`reach` (101 instructions, five calls, all from `flood_outside`) was never
spliced: the earlier `LIMIT` experiment spliced everything under a larger
size and grew self-compile 18%, and splicing every single-caller routine
grows it 3.2%. Splicing a single-caller routine only where its caller
calls it inside a loop gives the whole gain of writing `reach` out by hand
(67.9 -> 57.7) and makes self-compile 0.3% faster.

What rustc's flood does per neighbour in about 24 instructions and ours in
about 65, by size:

1. `outside[cell] = true` after `outside[cell]` was read computes the
   whole grid index again (about 16 instructions); rustc stores through the
   address it read. The read and the write are separated by the join of
   `wall[cell] || outside[cell]`, which `repeats` does not look across.
2. `outside` and `reached` have their address taken, so `columns`, `rows`,
   the cell pointer and the `Vec` length are loaded from the frame at every
   access (about 6); rustc keeps them in registers.
3. `pop` tests the length the `while` just tested, and `unwrap` tests the
   `Option` flag after a join that already knows it (about 6).
4. `||` is made into a value and tested again (about 3).

The grid index itself: two bound tests, `imul`, `add`, load of the cell
pointer and the byte, 8 instructions once the fields are in registers;
rustc's `Vec<Vec<bool>>` pays the same with a second bounds test instead
of the `imul`. Outside the flood: `Vec::filled` is 10% of the run, a store
loop of 6 instructions per byte where rustc gets zeroed pages from
`calloc` (a bulk fill for any `T` needs a `trustme` primitive like
`std::mem::initialize_block`); and in `solve`, `abs`, `max` and `min` are
branches (about 12 instructions a pair more than rustc's `cmov`s).

Run 9 (on 032732a3, 57.7M): the `||` in `reach` became one test-and-leave
per operand, so the index the read computed is still known at the write
(57.7 -> 57.2); `Vec::filled` became one `rep stos` (57.2 -> 52.8, and
self-compile 0.3% faster). On take5 4596d145 that is 56.6 -> 51.7M and 13.9M
-> 12.4M cycles, against rustc's 29.0M and about 8.4M. Branch misses are
under 0.1M on every day, so a conditional move has no cycles to win.

Run 9, measured and not merged:

- `chains-reuse` (032bb58e) again: self-compile +0.6%, day 9 unchanged.
  Its threaded `||` still left the read's work inside a block that
  `repeats` forgets at its end.
- `selects-lopsided` (a8ec3298): `abs` as compute-and-`cmov`, and arms that
  end in a branch to the next instruction counted as plain arms. Day 9
  52.8 -> 53.6M instructions, 11.4 -> 11.3M cycles, self-compile +0.6%.
  Pure picks (`max`, `min`) as well: 54.8M and 11.8M cycles. The flag is
  made into a byte and tested again (`setl`, `movzbq`, `test`) before the
  `cmov`; a machine `select` fused with the comparison, as `branch` is, would
  be needed for it to pay.
- Loads through a field pointer (`OFFSET`) of a local's address followed
  into the local (`locals`): day 9 52.8 -> 51.3M, zlib -0.5%, self-compile
  +0.33% (half of it the compiler's own code), and `tests/state_machines`
  loops forever once the local is split into pieces. Not committed.
- A `||` whose arm is a call that never returns, as `Grid::index`'s bound
  test, as one test-and-call per operand: day 9 52.8 -> 54.8M.

Run 11, the small days against rustc (profiled run instructions): start-up,
reading the input and printing are under 0.5% on each. Day 1 (1.5M against
1.1M) is 72% `turned` and 24% the line iterator's `next`; day 5 (1.8M
against 1.3M) is 83% one `next` of 127 IR instructions that is never
spliced (the split iterator over the ID lines); day 6 (1.7M against 1.0M)
is 49% an iterator `next` and 47% `solve_down`. The gap is iterator `next`
calls not inlined into their loops.

Run 10, measured and not merged:

- Widening, in `homes`, every slot that a path through its loop reads before
  writing (a structured must-write walk, 64 slots at a time) also fixes the
  loop-carried miscompile, but costs +1.4% self-compile and day 9 +0.5M
  against +0.7% for the `sweep` mention, because it cannot tell an `unwrap`
  whose write and read sit under the same flag from a real carried value.
- `struct-registers-three` (d96ba288) on run 10: self-compile +0.5%, day 8
  139.2 -> 133.7M, every other day and example unchanged. Self-compile comes
  first, so it stays on its branch.

Tried and not merged, because self-compile got slower and no day got faster:
`hoist-loads` (c1627e06, loads through a reference lifted out of loops with
no store or returning call: +0.3% self-compile, no day changed; every hot loop
stores) and `repeats-versions` (919d0459, repeated operations matched on
operands written more than once: +0.06% self-compile, day 10 -0.2%; it does
remove JPEG's `3 * x` repeats), `chains-reuse` (032bb58e, `||` whose arm
ends in a load threaded into branches, and repeated work kept after a block
when every exit comes after it: day 9 69.3 -> 68.7, self-compile +0.25%, the
pass itself costing 14M).

Also not merged: `regalloc-apart` (f02b71e8, structs of 9 to 16 bytes passed
as separate words: self-compile +0.2%, exprc eval -2.7%, JPEG decode up to
-0.6%, day 9 up 0.4%; with 32 bytes day 10 -4.2% and self-compile +0.5%).
Where the frame traffic comes from is in `doc/ARCHITECTURE.md`.

## JPEG encoder

`std::jpeg::encoder` on `bench/noisy.ppm`, quality 85, against cjpeg
(libjpeg-turbo, same bytes out). Run instructions (M).

| Commit | 4:2:0 standard | 4:2:0 optimised | 4:4:4 standard |
|--------|---------------:|----------------:|---------------:|
| ed7cc9ea | 330.9 | 418.0 | 421.2 |
| perf-guard | 324.6 | 406.2 | 413.8 |
| a20a402e | 324.8 | 406.4 | 414.1 |
| perf-guard run 8 | 323.7 | 404.8 | 413.9 |
| 4596d145 | 317.7 | 398.7 | 406.6 |
| perf-guard run 9 | 317.7 | 398.7 | 406.6 |
| be5b4bd4 | 320.3 | 401.4 | 409.2 |
| perf-guard run 10 | 320.3 | 401.4 | 409.2 |
| perf-guard run 11 | 320.3 | 401.4 | 409.2 |
| perf-guard run 12 | 320.3 | 401.4 | 409.2 |
| perf-guard run 13 | 320.3 | 401.4 | 409.2 |
| perf-guard run 14 | 320.3 | 401.4 | 409.2 |
| perf-guard run 16 | 320.1 | 401.2 | 408.8 |
| perf-guard run 17 | 320.1 | 401.2 | 408.8 |
| perf-guard run 18 | 319.7 | 400.8 | 408.1 |
| perf-guard run 19 | 319.7 | 400.8 | 408.1 |
| take5 38c86fa5 | 320.0 | 401.1 | 408.6 |
| perf-guard run 21 | 313.9 | 393.2 | 402.0 |
| perf-guard run 22 | 313.9 | 393.2 | 402.0 |
| perf-guard run 23 | 313.9 | 393.2 | 402.0 |
| perf-guard run 24 | 307.0 | 386.4 | 388.4 |
| cjpeg | 98.7 | 168.6 | 143.8 |

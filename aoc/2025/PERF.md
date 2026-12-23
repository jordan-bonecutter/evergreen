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

Where self-compile went on 2026-12-23, from 6,370 (c0112fd0) to 7,226
(a20a402e), +13%: today's compiler compiles c0112fd0's source in 5,919,
7% less than that morning's did, so no pass is slower than it was. All the
growth is source: 2,018 more compiler lines (+8.3%) cost 889M (+15%). About
0.3M a line is usual; dearer were jank-guard run 2 (130M for 140 lines: the
division obligation and proven `str` slices, which every program pays),
result-types (135M for 240 lines) and patterns (224M for 519 lines).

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
| cjpeg | 98.7 | 168.6 | 143.8 |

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
| cjpeg | 98.7 | 168.6 | 143.8 |

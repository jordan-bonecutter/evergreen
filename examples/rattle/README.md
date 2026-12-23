# Rattle's examples in Evergreen

Ports of the examples in [Rattle](https://github.com/anthropics/rattle). Each has a `check.sh COMPILER`, and `verify.sh` runs them all.

| Example | Ported | Check |
|---|---|---|
| `ray_tracer` (`plain`) | yes | the image is byte-identical to the one rustc's build of Rattle's source writes; `ray_tracer png` writes it as a PNG with `std::png` |
| `exprc` | yes | compiled programs print what the interpreter prints |
| `zlib` | yes, one compression level | round trips, Python's zlib reads our streams and we read its, damaged streams are refused |
| `ray_tracer` (`fast`) | no | needs SIMD and threads |
| `chunks` | no | needs threads |
| `rounding` | no | needs a full `f64` libm with the same results as Rust's core |

## What is proven

Rattle proves both programs correct against a specification. The ports do not: they prove memory safety, given the `trustme` functions listed below, and almost nothing about what the bytes mean. The checks above are tests.

"Proven" is by the compiler, "checked" is a test at run time that stops the program, "tested" is `check.sh`.

### zlib

| Rattle states and proves | Evergreen |
|---|---|
| `compress` writes a stream the reference decoder (500 lines following RFC 1950 and 1951) turns back into the input | tested: six inputs round trip and Python's zlib reads them |
| `decompress` returns exactly what the reference decoder returns, and refuses exactly what it refuses | tested: Python's streams at four levels and two strategies, 400 damaged streams |
| the round trip `decompress(compress(x)) == x`, from those two contracts | tested |
| the stream is no longer than stored blocks, and starts with `0x78` | tested; the fallback to stored blocks is the same code as Rattle's |
| Adler-32 equals a fold of the per-byte step, in the wide kernel too | tested |
| the bit reader's word is the next bits of the stream; the bit writer appends exactly the bits it is given | neither |
| every decode table entry advances the reference decoder by the same bits and bytes | neither |
| a canonical code is assigned as the RFC says, and only complete codes of lengths up to 15 are written (Rattle checks the lengths at run time and proves the check) | neither |
| each token is a literal of the input or a repeat whose bytes match (`IsMatch`); the search itself has no contract | neither: `Repeat::found` compares the bytes and states nothing |
| a repeat reaches no further back than the output so far | proven: `repeat_last` and `append_step` ask for it, the decoder tests it |
| every index is in bounds, no sum overflows, no shift is too wide | array and `str` indices proven; `Vec` indices checked; sums wrap |
| never panics and always ends (`#![total]`) | neither: no way to state it |
| `main` reads standard input, writes a right output and exits 0, or exits 2 on an invalid stream | tested |

Rattle trusts: its proof checker, front end, x86 and Linux models, and that the reference decoder is the format, which it tests against zlib. No `unsafe` or axiom in the example. It does not prove how well it compresses.

Evergreen trusts six `by {trustme}` functions: `word`, `append_pair`, `append_word`, `append_step`, `repeat_last` (`std/zlib/common/bytes.evg`, wide loads and stores) and `swap` (`std/zlib/deflate/last_places.evg`). Each states a `where` its callers prove. `swap` could be two proven `Vec` indices, but those cost 37% more instructions to compress, so it stays.

### ray_tracer (`plain`)

| Rattle states and proves | Evergreen |
|---|---|
| `render` returns a picture the specification allows: a path tracer over the real numbers, exact up to 1e-9 | tested: the same bytes as rustc's build of Rattle's source, one scene, one size |
| each float operation is within a stated error of the real one, and every result is finite | neither |
| `first_hit` is the nearest hit and nothing is entered before it; a ball and a block are met as the specification says | neither |
| `aim` gives a unit ray; `on_sphere` is on the unit sphere; `develop` rounds a tone to a byte either way | neither |
| the 289 throws are stratified in every pair of dice | neither |
| `radiance` ends: it recurs with one bounce fewer | not stated; the same argument holds |
| each throw has the dice a path of four bounces needs | proven: `radiance` asks `rolled + 3 * bounces == 16`, so `Dice::face` needs no check |
| one pixel for each of `width * height` places, no overflow, no index out of bounds, no panic | `things[i]` and `noise[i]` checked; the count is not stated (`gaps/product_fits.evg`) |
| the specification converges to the rendering equation (about the specification, not the code) | neither |

Rattle trusts IEEE arithmetic and `sqrt` as the machine's; its `sin` and `cos` are proven to a part in 2^56. Ours are `std::trig`, tested.

### What the proof language lacks

Rattle's theorems are stated over lists with recursive functions and proven by induction, in a separate proof assistant (7,600 lines of zlib, 20,000 of specification and proof). Evergreen's props are comparisons, `forall` over an index, and nothing recursive. Each file in `gaps/` is the smallest program that shows one missing piece; all are refused today.

| Missing | Shown by | Needed for | Smallest addition |
|---|---|---|---|
| a named proposition | `gaps/proposition_call.evg` | writing a definition once: a loop fact and an `ensures` repeat it today | `prop name(params) = p;`, expanded where used (README3) |
| recursion in a proposition, and induction | README3's `utf8` and `utf8_prefix` | every statement about a stream: "these bits decode to these bytes", Adler-32, a code's Kraft sum | recursive `prop` unfolded a fixed number of times, and `lemma` with a measure (README3; `take3` had both) |
| a number computed in a proposition | `ideal fn` refuses a `usize` argument | Adler-32 as a value, the canonical code of a symbol | an `ideal fn` over `Integer` applied to program values, opaque unless unfolded |
| state that exists only for proofs | none: no syntax | tying the decoder's buffered word to a place in the stream, and the queued tokens to the input | `ideal let` and ideal fields (README3 names `ideal let`) |
| a fact about borrowed bytes on a type | `gaps/borrowed_fact.evg` | `Utf8` as a `str` known to be valid | a struct fact that reads through a `&const` field |
| a `forall` kept through an `if` | `gaps/forall_join.evg` | any loop that steps by a width it chose | prove the loop fact once per path into the join |
| bit facts | `gaps/bit_bounds.evg` | `word >> 56 <= 255`; equal words have equal bytes; `trailing_zeros` of a nonzero word is under 64 | contracts on the machine's `shr` and `trailing_zeros` |
| a product of bounded numbers | `gaps/product_fits.evg` | `width * height` pixels | bound `a * b` by the bounds of `a` and `b` |
| "this never panics" | none: no syntax | Rattle's `#![total]` | `take3`: an `ensures` that does not name `panic` forbids it |
| a proven `Vec` index that costs nothing | `swap` in `std/zlib/deflate/last_places.evg` | dropping that `trustme` | leave out the test where `at < len` is proven |
| real numbers and rounding | LOGIC.md, "What is not known" | every ray tracer theorem | a bound on each float operation's error; large |

With the first four, zlib can be specified the way `take3` specified UTF-8: a recursive `prop` saying which bytes a stream stands for, a lemma that a stream stands for at most one byte string (that is the round trip), then `ensures` on `compress` and `decompress`. UTF-8 itself needs no recursion: it can be defined one byte at a time with `forall` (a lead byte is followed by its continuation bytes, a continuation byte has a lead at most three back). That definition is accepted today as an `ensures`, written out twice, but the validator's loop fact is not kept; `gaps/forall_join.evg` is the smallest case.

## Speed

Measured 2026-12-23 on an i7-1165G7, best of several runs. Rattle is its own compiler at `-O3 --whole-program`, built from source and with no proofs checked. rustc is 1.99 `-O` on Rattle's ray tracer source.

| | Evergreen | Rattle | Other |
|---|---|---|---|
| `ray_tracer` plain, stairs 32x18 | 171 ms, 764M cycles | 177 ms, 779M cycles | rustc: 174 ms, 759M cycles |
| `ray_tracer` plain, stairs 64x36 | 683 ms | 692 ms | rustc: 700 ms |
| `zlib` decompress, 8.1 MB | 12.6 ms, 40M cycles | 14.4 ms, 29M cycles | system zlib 1.4: 24.7 ms |
| `zlib` compress, 8.1 MB to 1.78 MB | 49.5 ms, 193M cycles | level 3: 29.1 ms, 102M cycles | system zlib 1.4 level 3: 78.2 ms, to 1.80 MB |

All three ray tracers write the same bytes. The ray tracer's cycle counts move by 1% between runs, so it is level with rustc and a little ahead of Rattle. Rattle's zlib takes just over half our cycles to compress and 72% of them to decompress, and its `fast` ray tracer, which we have not ported, renders stairs 32x18 in 11 ms.

## Where the ports differ from Rattle's source

- `ray_tracer`: a `Slab` holds only where the ray enters and leaves. Its face and normal are found for the one side that is hit, where Rattle finds them for every slab.
- `zlib`: the wide loads, stores and copies, and the load of 16 bytes as a `u8x16`, are `by {trustme}` functions in `std/zlib/common/bytes.evg`, and so is the unchecked table write in `std/zlib/deflate/last_places.evg`. Each states a `where` its callers prove.
- `zlib`: the compressor has one level, near zlib's level 3.

## What the others still do better

rustc runs the ray tracer in 19% fewer instructions for the same cycles: both builds wait on the same six divisions for each slab.

- It knows `things[i]` is in bounds. We check at run time until `Vec` indexing is proven.
- It keeps a ray's fields in registers across the loop. We reload some from the stack.

Rattle's zlib decoder takes 70 instructions for each step of the stream where ours takes 119, and its compressor 24 for each byte where ours takes 77.

- Our decode loop needs more values than there are registers, and a value keeps one register or none for its whole life.
- Rattle looks up the next table entry before it writes the current one.
- Its match length compares 32 bytes at a time and its search uses 512-bit vectors (AVX-512). Our Adler-32 and match length take 16 bytes at a time with SSE2 (`u8x16`), which every x86_64 has, and our search is scalar.

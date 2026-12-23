# Rattle's examples in Evergreen

Ports of the examples in [Rattle](https://github.com/anthropics/rattle). Each has a `check.sh COMPILER`, and `verify.sh` runs them all.

| Example | Ported | Check |
|---|---|---|
| `ray_tracer` (`plain`) | yes | the image is byte-identical to the one rustc's build of Rattle's source writes |
| `exprc` | yes | compiled programs print what the interpreter prints |
| `zlib` | yes, one compression level | round trips, Python's zlib reads our streams and we read its, damaged streams are refused |
| `ray_tracer` (`fast`) | no | needs SIMD and threads |
| `chunks` | no | needs threads |
| `rounding` | no | needs a full `f64` libm with the same results as Rust's core |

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
- `zlib`: the wide loads, stores and copies, and the load of 16 bytes as a `u8x16`, are `by {trustme}` functions in `common/bytes.evg`, and so is the unchecked table write in `deflate/last_places.evg`. Each states a `where` its callers prove.
- `zlib`: the compressor has one level, near zlib's level 3.

## What the others still do better

rustc runs the ray tracer in 19% fewer instructions for the same cycles: both builds wait on the same six divisions for each slab.

- It knows `things[i]` is in bounds. We check at run time until `Vec` indexing is proven.
- It keeps a ray's fields in registers across the loop. We reload some from the stack.

Rattle's zlib decoder takes 70 instructions for each step of the stream where ours takes 119, and its compressor 24 for each byte where ours takes 77.

- Our decode loop needs more values than there are registers, and a value keeps one register or none for its whole life.
- Rattle looks up the next table entry before it writes the current one.
- Its match length compares 32 bytes at a time and its search uses 512-bit vectors (AVX-512). Our Adler-32 and match length take 16 bytes at a time with SSE2 (`u8x16`), which every x86_64 has, and our search is scalar.

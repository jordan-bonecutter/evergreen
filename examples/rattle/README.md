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

Measured 2026-12-23 on an i7-1165G7, best of 7. No Rattle-built binaries yet: its bootstrap had not finished.

| | Evergreen | Reference |
|---|---|---|
| `ray_tracer`, stairs 32x18 | 184 ms, 755M cycles, 2721M instructions | rustc 1.99 `-O` on Rattle's source: 184 ms, 761M cycles, 2227M instructions |
| `zlib` decompress, 8.1 MB | 18.4 ms | system zlib 1.4: 21.7 ms |
| `zlib` compress, 8.1 MB | 70.5 ms, to 1.78 MB | system zlib 1.4 level 3: 82.2 ms, to 1.80 MB |

The ray tracer's wall times differ by less than the noise between runs; the cycle counts repeat to 0.5%.

Rattle's README says its zlib is about 1.5 times as fast as libdeflate. We have not matched that.

## Where the ports differ from Rattle's source

- `ray_tracer`: a `Slab` holds only where the ray enters and leaves. Its face and normal are found for the one side that is hit, where Rattle finds them for every slab.
- `zlib`: the wide loads, stores and copies are `by {trustme}` functions in `common/bytes.evg`. Each states a `where` its callers prove.
- `zlib`: the compressor has one level, near zlib's level 3.

## What rustc still does better on the ray tracer

It runs 18% fewer instructions in the same cycles: both builds wait on the same six divisions for each slab.

- It knows `things[i]` is in bounds. We check at run time until `Vec` indexing is proven.
- It keeps a ray's fields in registers across the loop. We reload some from the stack.
- It pairs the low and high side of each slab in one SIMD register. Turning that off costs rustc nothing here.

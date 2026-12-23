# Jank

Kept by the jank guard. One line each: what, where, kind, status. Fixed items
leave after one run.

## Open

- `Vec::truncate` promises nothing about `len`. An `ensures` proved through early returns and a `fact` before the `needs_drop` loop costs self-compile +24M (+0.35%), almost all of it the restructured body in every `Vec` instance, so it was not kept. `std/vec.evg`. workaround-forcing. open.
- A `drop` that uses a reference its value holds is refused at a line inside `std/vec.evg` (`tests/reject/allocator_drop_uses_reference`), not at the user's type; the test breaks whenever `vec.evg` moves. wrong-message. open.
- A function given for a trait whose `call` has an `ensures` is proven against it, but each use of the generic is verified against the function's own contract, so a function without the `ensures` is refused at the generic's `ensures`, not at the use (LAMBDAS.md open 6). wrong-message, workaround-forcing. open.
- A generic function whose type parameter appears only in its result cannot be called without it (`OneOf` aliases). `std/async/`. workaround-forcing. open.
- An owner may be written in place while a `&const` view of it lives, so no type can hold a fact about borrowed bytes. Writing an item, a local or a callee-written item under a live reference is allowed; reallocating, freeing, moving, reassigning, `pop`, `truncate` and `clear` are refused; facts through the view are forgotten on the write. needs Jordan.
- `HashMap` states no facts (`keys.len == values.len`, slots a power of two, entries at most `keys.len`), so its ten lookups are `try_index(..).unwrap()`; it is still `ideal fn HashMap(K, V)`. Needs a forall over the slots' values and an `update` per insert. `std/map.evg`. leftover. open.
- `Vec::truncate` promises nothing about `len`: the `needs_drop` loop's `ensures` does not prove through the join of its two arms. `std/vec.evg`. workaround-forcing. open.
- A type with a `&T` field is refused only once something uses it. silent-accept (minor). open.
- `sort_by_key`'s bucket writes are `try_index(..).unwrap()`: proving them needs a count over a run the prover cannot state. `std/radix.evg`. workaround-forcing. accepted.
- Sites that now check at run time because a proof needed more than a `where` or an existing branch: `try_slice`/`try_after` in `compiler/lexer.evg` (9) and `compiler/lsp/` (16), `tests/png.evg` (5), `aoc/2025/day10`, `std/zlib/deflate/blocks.evg` (1); `checked_div` in `aoc/2025/day02` and `tests/constant_division.evg`; `.max(1)` on a divisor in `examples/rattle/ray_tracer/tracer.evg`, `aoc/2025/day02`, `aoc/2025/day12`, `std/jpeg/picture.evg`. Each wants a fact on its struct. open.
- `Place::none()` is slot 0, a real slot (the first parameter): an instruction that leaves `to` unset "writes" it. Drop calls were one; others may remain. `compiler/place.evg`. sentinel. open.
- The seed resolves a bare call `operation(..)` inside an `impl` to the method of that name and stage2 to the free function, so a free function cannot share a name with a member of the caller's type. wrong-message, seed/stage2 disagree. open.
- `print("{flag}")` with a `bool` is refused (`bool` has no method `format`). leftover. open.

## Fixed this run

- An unproven `where` named a line of the callee's file (`cannot prove the `where` at ./machines/x86_64/unsigned.evg:52:53`); it now restates the clause at the use: ``cannot prove `other != 0` for `/` ``, ``cannot prove `data: &array_head(u8, n: ideal len)` for `sum` ``. The clause is re-read from the source only when the proof fails (`compiler/clause.evg`). Self-compile +25M, all of it the new lines.
- `F: Call<usize, usize> + Copy` did not parse. `tests/bounds_in_either_order`.
- A drop call wrote slot 0 (`Place::none()`), which is the first parameter, so a loop that dropped a value forgot that parameter's fields; `tests/png.evg` and `tests/jpeg.evg` no longer copy theirs. `tests/parameter_kept_past_drop`. Self-compile -3M.
- "a proposition cannot call ``" names the member as written (`min`).
- `Option<usize | ()>` and `Vec<usize | ()>` are refused at the user's type, not inside `std/`. `tests/reject/option_of_type_holding_unit`.
- Values taken from two fields of `self` passed together were refused as aliases ("Join aliasing", Jordan: aliases are free within a function and checked at every call): what is reached two references below a parameter stays within the field it came through. `std/async/join.evg` uses `some(...)` again. `tests/values_taken_from_two_fields`, `tests/reject/value_taken_passed_beside_its_field`.
- Signed integers have `checked_mul`, proven like the unsigned one: `result.present => result.value as T == value * by`. `tests/checked_multiplication_signed`.

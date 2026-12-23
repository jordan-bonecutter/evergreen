# Jank

Kept by the jank guard. One line each: what, where, kind, status. Fixed items
leave after one run.

## Open

- `checked_mul` exists only on unsigned types; a signed one needs its overflow proven per sign. leftover. open.

- A function given for a trait whose `call` has an `ensures` is proven against it, but each use of the generic is verified against the function's own contract, so a function without the `ensures` is refused at the generic's `ensures`, not at the use (LAMBDAS.md open 6). wrong-message, workaround-forcing. open.
- A loop whose body allocates forgets the fields of a by-value `str` parameter but not of a local copy (`fn f(file: str) { for n in 0..file.len { String::new().push_str(file.slice(0, n)); } }` fails, `let text = file;` passes); `tests/png.evg` and `tests/jpeg.evg` copy their parameter. workaround-forcing. open.
- A `&mut` to an `Option`'s payload whose call result is kept in a local is refused ("must be used at once"), so `OneOf` still moves its future out, polls and moves it back; `Then`, `Fill` and `Accept` no longer do. `std/async/one_of.evg`. workaround-forcing. open.
- `Option((T, U))::some((first, second))` with two values moved out of `self` is refused ("two references reach `self`"), while the same value built as a literal is accepted: aliasing is checked at calls, not where a struct is built, and refusing the call is the sound half. `std/async/join.evg`. leftover (two ways). needs Jordan: check aliasing where a struct holding two writers is built, or accept the literal as the one way.
- A generic function whose type parameter appears only in its result cannot be called without it (`OneOf` aliases). `std/async/`. workaround-forcing. open.
- An owner may be written in place while a `&const` view of it lives, so no type can hold a fact about borrowed bytes. Writing an item, a local or a callee-written item under a live reference is allowed; reallocating, freeing, moving, reassigning, `pop`, `truncate` and `clear` are refused; facts through the view are forgotten on the write. needs Jordan.
- `HashMap` states no facts (`keys.len == values.len`, slots a power of two, entries at most `keys.len`), so its ten lookups are `try_index(..).unwrap()`; it is still `ideal fn HashMap(K, V)`. Needs a forall over the slots' values and an `update` per insert. `std/map.evg`. leftover. open.
- `Vec::truncate` promises nothing about `len`: the `needs_drop` loop's `ensures` does not prove through the join of its two arms. `std/vec.evg`. workaround-forcing. open.
- A type with a `&T` field is refused only once something uses it. silent-accept (minor). open.
- A proposition that calls a `const` member (`old(self.len).min(len)`) is refused with "a proposition cannot call ``", naming nothing. wrong-message. open.
- `Option<T>` where `T` holds `()` (`Option<usize | ()>`) is refused inside `std/option.evg` (its tag fact cannot hold for a self-union). wrong-message. open.
- `sort_by_key`'s bucket writes are `try_index(..).unwrap()`: proving them needs a count over a run the prover cannot state. `std/radix.evg`. workaround-forcing. accepted.
- Sites that now check at run time because a proof needed more than a `where` or an existing branch: `try_slice`/`try_after` in `compiler/lexer.evg` (9) and `compiler/lsp/` (16), `tests/png.evg` (5), `aoc/2025/day10`, `std/zlib/deflate/blocks.evg` (1); `checked_div` in `aoc/2025/day02` and `tests/constant_division.evg`; `.max(1)` on a divisor in `examples/rattle/ray_tracer/tracer.evg`, `aoc/2025/day02`, `aoc/2025/day12`, `std/jpeg/picture.evg`. Each wants a fact on its struct. open.

## Fixed this run

- `checked_mul` (unsigned types) promises its payload is exactly `a * b`, and `std::grid`'s `Grid` carries `cells.len == columns * rows`, so its index is proven rather than compared with `cells.len`. Facts about products were dropped when the branch that first made the product closed; they are now kept for the whole routine. `tests/checked_multiplication`. Day 9 run 69.3M → 69.7M (the two compares stay: `column < columns`, `row < rows`).

- A callee's `ensures` assumed the facts of every struct it read (each `unwrap` held `Option`'s `tagged`); the caller assumes them where it reads the struct. Self-compile 6,799M → 6,606M. 667046d.
- A machine operation's `where` was ignored and division's rule was built into the verifier by the names `div`/`rem`; the `where` is now proven at each use, division's rule is stated in both machines, and an `ensures` on an operation is refused. `tests/reject/divisor_unproven`.
- Five near-misses against "fact held until write" are now reject tests (`tests/reject/view_captured_then_written`, `view_written_by_closure`, `view_of_value_behind_pointer_written`, `view_read_back_through_reference`, `view_through_generic_then_written`).

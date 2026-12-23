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
- A union holding a member with a `drop` is never dropped: `let held: Loud | u64 = Loud { id: 1 }; held = 3;` never runs `Loud`'s `drop`, nor does the end of scope. leak (silent). needs Jordan: drop by the tag at run time, or refuse an owning member in a raw union.
- `Option(u8 | u64)::some(x)` is refused inside `std/option.evg` (`expected u8 | usize | (), found u8 | usize`), and `Vec(Rc(u64))::push` inside `std/vec.evg` ("passes a `shared` pointer inside an `update`"). wrong-message, false refusal. open.
- An anonymous union given as an associated type takes that name everywhere: after `type Item = u8 | u64;` an unrelated `u8 | u64` prints as `Item`. wrong-message. open.
- A type mismatch in a function's tail or `return` is reported at the function's first column, not the expression (`tests/reject/associated_apart`). wrong-message. open.
- `type Item` given twice in one `impl`, or two traits with a `type Item` implemented by one type, are not reported as such; the last one wins and a later member is refused with "does not have the signature". wrong-message. open.
- A generic whose two `return`s give a closure applied at two types is refused as "each `fn` it makes is a type of its own"; an `impl` member whose body only panics is refused with "does not have the signature" naming no types; `drop` that gives a value is refused with no place. wrong-message. open.
- `fn(..)` returning a closure that captures a `&mut usize` parameter, or a `mut method&` returning a closure that writes `self`, is refused as returning a reference that does not outlive the call; the `&` versions are accepted. possible false refusal. open.
- `return panic("no");` before a later `7 as usize` is refused ("gives a `usize` and an earlier `return` a `never`"). false refusal. open.
- The coordinator's report that a loop writing three `&mut Vec(u8)` keeps only two lengths did not reproduce (direct writes through three `&mut Vec(u16)` parameters, `for` or `while` with `x < a.len && x < b.len && x < c.len`, all keep their lengths); a loop that hands `&mut v` to a callee loses `v.len`, as documented. needs the failing form.

## Fixed this run

- An unproven `where` named a line of the callee's file (`cannot prove the `where` at ./machines/x86_64/unsigned.evg:52:53`); it now restates the clause at the use: ``cannot prove `other != 0` for `/` ``, ``cannot prove `data: &array_head(u8, n: ideal len)` for `sum` ``. The clause is re-read from the source only when the proof fails (`compiler/clause.evg`). Self-compile +25M, all of it the new lines.
- `F: Call<usize, usize> + Copy` did not parse. `tests/bounds_in_either_order`.
- A drop call wrote slot 0 (`Place::none()`), which is the first parameter, so a loop that dropped a value forgot that parameter's fields; `tests/png.evg` and `tests/jpeg.evg` no longer copy theirs. `tests/parameter_kept_past_drop`. Self-compile -3M.
- "a proposition cannot call ``" names the member as written (`min`).
- `Option<usize | ()>` and `Vec<usize | ()>` are refused at the user's type, not inside `std/`. `tests/reject/option_of_type_holding_unit`.
- Values taken from two fields of `self` passed together were refused as aliases ("Join aliasing", Jordan: aliases are free within a function and checked at every call): what is reached two references below a parameter stays within the field it came through. `std/async/join.evg` uses `some(...)` again. `tests/values_taken_from_two_fields`, `tests/reject/value_taken_passed_beside_its_field`.
- Signed integers have `checked_mul`, proven like the unsigned one: `result.present => result.value as T == value * by`. `tests/checked_multiplication_signed`.
- Returning or reassigning a union given a member that does not fill it (`String | ()` given `()`) panicked the compiler (`this Option is empty`); it is known to hold a value now, and "used before it holds a value" replaces the crash when it is not. `tests/union_given_unit`.
- How a closure captured a value depended on whether a method with no `->` it calls had been lowered: the capture analysis read the result as `never`, so the closure copied `square` and a `fact` the program broke was proven. A result not worked out yet is now taken as a writer, so the closure borrows; working it out there instead (lowering the callee ahead) cost self-compile 38M. Ghost calls of such a function say "a proposition cannot call `three`" instead of "`never` has no size"; a paused routine keeps its `ensures` tail. `tests/closure_writes_through_inferred_reference`, `tests/reject/closure_writes_through_inferred_reference`.
- Adversarial review of results without `->` (about 70 programs) and associated types (30): ten near-misses are reject tests (`tests/reject/inferred_*`, `tests/reject/associated_*`).
- Division as a proof obligation (item 5): a cheap path for a nonzero literal divisor, and for one guarded by a dominating `!= 0` test, saves 7.9M and 13.8M at run time but its own lines cost 12M and 33M to compile; not kept.

# Jank

Kept by the jank guard. One line each: what, where, kind, status. Fixed items
leave after one run.

## Open

- An `impl Trait` member giving `Option<Self>`, `&Self` or any other type built from `Self` gives it built from the type inside. leak. open.
- `Vec::truncate` promises nothing about `len`. An `ensures` proved through early returns and a `fact` before the `needs_drop` loop costs self-compile +24M (+0.35%), almost all of it the restructured body in every `Vec` instance, so it was not kept. `std/vec.evg`. workaround-forcing. open.
- A function given for a trait whose `call` has an `ensures` is proven against it, but each use of the generic is verified against the function's own contract, so a function without the `ensures` is refused at the generic's `ensures`, not at the use (LAMBDAS.md open 6). wrong-message, workaround-forcing. open.
- A generic function whose type parameter appears only in its result cannot be called without it (`OneOf` aliases). `std/async/`. workaround-forcing. open.
- An owner may be written in place while a `&const` view of it lives, so no type can hold a fact about borrowed bytes. Writing an item, a local or a callee-written item under a live reference is allowed; reallocating, freeing, moving, reassigning, `pop`, `truncate` and `clear` are refused; facts through the view are forgotten on the write. needs Jordan.
- `HashMap` states no facts (`keys.len == values.len`, slots a power of two, entries at most `keys.len`), so its ten lookups are `try_index(..).unwrap()`; it is still `ideal fn HashMap(K, V)`. Needs a forall over the slots' values and an `update` per insert. `std/map.evg`. leftover. open.
- A type with a `&T` field is refused only once something uses it. silent-accept (minor). open.
- `sort_by_key`'s bucket writes are `try_index(..).unwrap()`: proving them needs a count over a run the prover cannot state. `std/radix.evg`. workaround-forcing. accepted.
- Sites that now check at run time because a proof needed more than a `where` or an existing branch: `try_slice`/`try_after` in `compiler/lexer.evg` (9) and `compiler/lsp/` (16), `tests/png.evg` (5), `aoc/2025/day10`, `std/zlib/deflate/blocks.evg` (1); `checked_div` in `aoc/2025/day02` and `tests/constant_division.evg`; `.max(1)` on a divisor in `examples/rattle/ray_tracer/tracer.evg`, `aoc/2025/day02`, `aoc/2025/day12`, `std/jpeg/picture.evg`. Each wants a fact on its struct. open.
- `Place::none()` is slot 0, a real slot (the first parameter): an instruction that leaves `to` unset "writes" it. Drop calls were one; others may remain. `compiler/place.evg`. sentinel. open.
- A union holding a member with a `drop` is never dropped: `let held: Loud | u64 = Loud { id: 1 }; held = 3;` never runs `Loud`'s `drop`, nor does the end of scope. leak (silent). needs Jordan: drop by the tag at run time, or refuse an owning member in a raw union.
- `Option(u8 | u64)::some(x)` is refused inside `std/option.evg` (`expected u8 | usize | (), found u8 | usize`), and `Vec(Rc(u64))::push` inside `std/vec.evg` ("passes a `shared` pointer inside an `update`"). wrong-message, false refusal. open.
- An anonymous union given as an associated type takes that name everywhere: after `type Item = u8 | u64;` an unrelated `u8 | u64` prints as `Item`. wrong-message. open.
- One type cannot implement two traits that both declare `type Item` (or any member of the same name): a type's members share one namespace, so the second is refused as declared again. needs Jordan if such pairs are wanted.
- A generic whose two `return`s give a closure applied at two types is refused as "each `fn` it makes is a type of its own"; an `impl` member whose body only panics is refused with "does not have the signature" naming no types; `drop` that gives a value is refused with no place. wrong-message. open.
- `fn(..)` returning a closure that captures a `&mut usize` parameter, or a `mut method&` returning a closure that writes `self`, is refused as returning a reference that does not outlive the call; the `&` versions are accepted. possible false refusal. open.
- `return panic("no");` before a later `7 as usize` is refused ("gives a `usize` and an earlier `return` a `never`"). false refusal. open.
- The coordinator's report that a loop writing three `&mut Vec(u8)` keeps only two lengths did not reproduce (direct writes through three `&mut Vec(u16)` parameters, `for` or `while` with `x < a.len && x < b.len && x < c.len`, all keep their lengths); a loop that hands `&mut v` to a callee loses `v.len`, as documented. needs the failing form.

## Fixed this run

- The seed resolved a bare call `operation(..)` inside an `impl` to the method of that name; like stage2 it now skips members taking `self`, so a free function may share a name with a method. `tests/free_function_shares_member_name`.
- A broken struct fact named a line of the declaring file (`cannot prove the fact at ./std/rc.evg:9:53`); it names the fact and the type now (``cannot prove the fact `count_is_accurate` of `shared(Counted(usize))` ``). Self-compile +5.0M.
- A `drop` using a reference its value holds was refused at `std/vec.evg`'s `drop`; it points at the field holding the reference now (``the `drop` of `Vec<u8, Counting>` cannot use the references its value holds``). Self-compile +5.3M.
- A mismatch, an unproven `ensures`, a broken fact or an escaping reference in a function's tail value was reported at the function's first column; it points at the tail expression now (29 reject tests moved). An `if` value written inline in the function that lowers a body cost +17.6M, because the checker splits the whole function on it; as a small `given_at` method it costs +4.6M.
- `print("{flag}")` with a `bool` was refused (`bool` has no method `format`); `bool` formats as `true`/`false` on both machines (`core/boolean.evg`). `tests/bool_formats`. Self-compile -1.4M.
- Two items of one name in a module or a type (two `fn twice`, `type Item` given twice, or two traits' `type Item` on one type) were silently resolved to the last; the second is refused as declared again. `tests/reject/function_declared_twice`, `associated_item_given_twice`, `associated_item_of_two_traits`. Self-compile +2.9M.
- `-> impl Trait` leaked the type inside three ways: a caller was told the inner method's own `ensures` (the call now goes through the trait's member, relayed), a trait member giving `Self` gave the inner type (it gives the opaque type), and an opaque reference could be dereferenced (refused). `tests/reject/opaque_ensures_of_inner`, `opaque_self_result`, `opaque_reference_dereferenced`, `tests/opaque_trait_contract`. Self-compile +2.3M; calling `meet` from `find` instead cost +86M, as `find`'s inferred writes grew for its every caller.
- A proposition could read a local after it moved (`let w = v; fact empty = v.len == 0;` compiled, speaking of the dead slot's bits); a ghost read of a moved or unset local is refused as at run time. `tests/reject/fact_reads_moved_local`. Self-compile +6.4M.

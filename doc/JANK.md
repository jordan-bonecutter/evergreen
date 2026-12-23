# Jank

Kept by the jank guard. One line each: what, where, kind, status. Fixed items
leave after one run.

## Open

- A proposition cannot relate two values of a type that is not a number, a boolean, a pointer or a type (`this operator cannot relate T and T`), so `Option::some`/`unwrap` and `Result` cannot promise their payload; `str::find`, `HashMap` and callers re-check with `try_index(..).unwrap()` or re-scan. `compiler/lowering.evg` `relate`. workaround-forcing. open.
- A function given for a trait whose `call` has an `ensures` is proven against it, but each use of the generic is verified against the function's own contract, so a function without the `ensures` is refused at the generic's `ensures`, not at the use (LAMBDAS.md open 6). wrong-message, workaround-forcing. open.
- `vacate`'s trusted body is empty, so its summary writes nothing: a reference into a `Vec` survives `truncate`/`clear` (types without `drop`) and reads a slot the `Vec` says holds `()`, while `pop` is refused. `std/alloc.evg`. silent-accept. open.
- `u8`/`u16`/`u32` shifted by 32 or more give 0 on x86_64 and the count masked on wasm32 (`1u32 << 33` is 0 and 2); no `where count < bits`. `machines/*/unsigned.evg`, `signed.evg`. silent-accept. needs Jordan.
- Division or remainder by zero is a hardware trap with no message, and no `where other != 0`. `machines/*/`. silent-accept. needs Jordan.
- An owner may be written in place while a `&const` view of it lives (`*text.bytes.try_index(0).unwrap() = 'b'` under `text.as_str()`), so no type can hold a fact about borrowed bytes. Allowed today: writing an item, a local or a callee-written item under a live reference; two `&mut` to one local. Refused: anything that may reallocate, free, move, reassign or `pop`. Facts through the view are forgotten on the write (sound). needs Jordan.
- `HashMap` states no facts (`keys.len == values.len`, slots a power of two, entries at most `keys.len`), so all ten lookups are `try_index(..).unwrap()`; it is also still `ideal fn HashMap(K, V)` where `Vec` and `Option` are generics. `std/map.evg`. leftover. open.
- Two ways to cut a `str`: `slice`/`after` panic, `std::part`'s `head`/`tail`/`part` ask for a proof. leftover. needs Jordan (one, or say which is for what).
- No way to view an `Option(String)` as an `Option(str)` without a helper (`borrowed` in `std/url/url.evg`): needs `as_ref` and a `map` that does not need its type argument written (LAMBDAS.md open 5). workaround-forcing. open.
- `Vec::truncate` promises nothing about `len`. `std/vec.evg`. workaround-forcing. open.
- A type with a `&T` field is refused only once something uses it. silent-accept (minor). open.
- `sort_by_key`'s bucket writes are `try_index(..).unwrap()`: proving them needs "`starts[d]` plus the items left with digit `d` is at most `len`", a count over a run the prover cannot state. `std/radix.evg`. workaround-forcing. accepted.

## Fixed this run

- Bounds on an `impl` were ignored; now refused. f11d3dc, `tests/reject/impl_bound`.
- A bare name inside an `impl` resolved to a method of the same name, which made `std::net` rename `listen`, `connect`, `accept`; renamed back. b82aac8, `tests/method_beside_import`.
- `fail` in an `ideal fn` pointed into the library; now at the application. bd6dad6, `tests/reject/time_layout_*`.
- An `ideal fn`'s `ensures` was parsed and never checked. 775a6be, `tests/reject/ideal_ensures_unmet`.
- `std/outcome.evg`, a second `Result` nothing used. 82dabf8.
- LOGIC.md described float facts, `represents`, ideal traits, symbolic ideal runs, `EVG_NO_FOLD` and `match`; PROOF.md claimed `by` steps and lemmas. 5db015f.
- Copying a generic `T` from behind a `&` said "this can write". c36f538, `tests/reject/generic_copied_from_reference`.
- A string literal and `str::slice`/`after` promised no length, so `std::part::nothing` existed. 3a1b8b9, `tests/str_lengths`.
- `partition_point` used `try_index(..).unwrap()`; proven. 5c7833b.
- `Grid` past the last row panicked as an empty `Option`. b140b98, superseded by take5's own fix in the merge.
- `hex_value` was written three times (uuid, url, regex) and `is_digit` twice; one each in `std::str`. 98191fb.
- BASICS.md said `v[i]` panics past the end; on a `Vec` it is a proof. This commit.

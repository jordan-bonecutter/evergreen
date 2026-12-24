# Language server status

Measured on this machine with `editor/test/client.mjs` driving
`build/evergreen-lsp` over stdio. `editor/test/lsp.test.mjs` (run by
`./verify.sh`) checks every capability below; `editor/test/fuzz.mjs` sends
mutated repository files and random requests (1,050 requests over 150
mutated files in about 2 s, the server never died).

## Capabilities

| Capability | Before (e7ca0111) | Now |
|---|---|---|
| Diagnostics | on open and save, the saved file, first error only | every edit, unsaved buffers of the whole project, debounced 150 ms, a running check cancelled by the next edit; every failing function reported (up to 16), related information from `at path:l:c`, a failed proof lists what the prover knew there; `std`/`core` files checked as the library (`--library`, every generic member verified) |
| Progress | none | `$/progress` begin/end with "verified" or "N errors"; inlay hints and semantic tokens refreshed when a check ends |
| Hover | declaration text from a syntactic typer | declaration, inferred writes, the type the compiler gave the expression, what the prover knows at the cursor |
| Definition | syntactic, guessed through unknown receivers | the call the compiler resolved (generics, traits), syntactic fallback |
| Type definition, implementation | no | type of the expression from the check; impl blocks of a type or trait, a trait member's implementations |
| References, highlight, rename | no | whole project (whole repository for `std` names), read/write kinds, prepare + validated rename |
| Call hierarchy | no | incoming (by reference) and outgoing (calls the check resolved) |
| Completion | members by syntactic receiver, paths, scope, keywords | receiver type from the check, struct literal fields, snippets with parameter placeholders, declaration as documentation |
| Signature help | no | parameters and the active one, through the resolved call |
| Inlay hints | no | `let` types, parameter names, `writes ...` after a signature |
| Semantic tokens | no | parameter, variable, property, function, method; `declaration`, `mutable`, `trusted`, `ideal` |
| Code actions | no | import a missing name, add `&`/`&mut`/`*`, `&const` to `&`, conversion method for a refused `as`, say a missing result type; extract a `let` |
| Symbols | flat document symbols | document symbols, workspace symbols ranked over the repository |
| Folding, selection range | no (tree-sitter folds) | braces and `use` runs; nested selection ranges |
| Robustness | each request in a forked child | same, plus a deadline per request (a hung child is killed), fuzzed |
| Formatting | no | no: there is no formatter and no agreed layout to enforce |

## Latency and memory

| Action | Before | Now |
|---|---|---|
| first diagnostics, `aoc/2025/day08` | 70 ms | 23 ms |
| first diagnostics, `std/vec.evg` | 28 ms (nothing verified) | 212 ms (the whole library verified) |
| first diagnostics, `compiler/lowering.evg` (32k-line program) | 1.1 s | 0.6 s |
| diagnostics after an edit in `lowering.evg` | never (save only) | 0.87 s: 150 ms debounce, the check, a second check after the error |
| hover in `lowering.evg` | 5–15 ms | 395 ms with what the prover knows (lowers and checks the program, verifies one function); 30 ms where there is nothing to prove |
| definition, completion, signature help in `lowering.evg` | 5–15 ms | 27–39 ms |
| references to `expr` (55 sites), to `Vec::try_index` (3,676 sites, whole repository) | none | 65 ms, 1.4 s |
| inlay hints, semantic tokens for `lowering.evg` | none | 20 ms, 44 ms |
| workspace symbols over the repository (3 MB) | none | 25 ms |
| memory | | server 41 MB; the largest check child 207 MB (the compiler) |

Everything runs in forked children of a single-threaded server that waits
on stdin and the running check with `epoll`, so typing never waits for a
check. A request costs a fork plus parsing the current file; requests are
answered one at a time.

## Bugs found and fixed

Diagnostics never followed unsaved edits; only a project's first error was
shown; when two open files shared a `main.evg` only the focused one was
checked as owned; the receiver typer was a second implementation of typing,
wrong for generics and traits (hover, definition and completion now read the
compiler's own types and calls); opening a second project dropped the first
one's results; local lookups rescanned the file for every binder, so
project-wide references took 16 s (now 1.4 s); text positions were
recomputed from the start of the file for every hint (5.7 s of inlay hints
on `lowering.evg`, now 20 ms).

## Missing, and why

- Errors after the first in one function: a failing function is checked
  again without its body, so a second error in the same body waits for the
  first to be fixed. Finer recovery needs the compiler to continue past an
  error inside a function, which it is not built to do.
- Hover knowledge on large programs costs a lowering of the whole program
  (0.4 s for the compiler). Caching it per function would need the compiler
  to lower one function and its callees' summaries alone.
- Incremental document sync, `textDocument/diagnostic` (pull), code lens,
  hierarchical document symbols, generating `impl` stubs or match arms:
  not built yet.
- Parse errors stop the check of that program; tree-sitter still highlights.

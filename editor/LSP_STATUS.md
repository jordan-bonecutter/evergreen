# Language server status

Measured on this machine with `editor/test/client.mjs` driving
`build/evergreen-lsp` over stdio. `editor/test/lsp.test.mjs` (run by
`./verify.sh`) checks every capability below, `editor/test/roots.test.mjs`
which programs a file is checked in; `editor/test/fuzz.mjs` sends
mutated repository files and random requests (1,050 requests over 150
mutated files in about 2 s, the server never died).

## Capabilities

| Capability | Before (e7ca0111) | Now |
|---|---|---|
| Diagnostics | on open and save, the saved file, first error only | every edit, unsaved buffers of the whole project, debounced 150 ms, a running check cancelled by the next edit; every failing function reported (up to 16), related information from `at path:l:c`, a failed proof lists what the prover knew there; every program that includes the file is checked (below) |
| Progress | none | `$/progress` begin/end with "verified" or "N errors"; inlay hints and semantic tokens refreshed when a check ends |
| Hover | declaration text from a syntactic typer | declaration, inferred writes, the type the compiler gave the expression, what the prover knows at the cursor |
| Definition | syntactic, guessed through unknown receivers | the call the compiler resolved (generics, traits); a member through the type the check gave its receiver; a compiler builtin lands in `core/builtin/builtin.evg`; nothing rather than a namesake |
| Type definition, implementation | no | type of the expression from the check; impl blocks of a type or trait, a trait member's implementations |
| References, highlight, rename | no | every program that includes the file declaring the name (whole repository for `std` names), read/write kinds, prepare + validated rename |
| Call hierarchy | no | incoming (by reference) and outgoing (calls the check resolved) |
| Completion | members by syntactic receiver, paths, scope, keywords | after a `.` only the members the check listed for the receiver's type (generic impls with their instance signatures, trait and derived methods, a bound's methods), typed through calls, `?` and field chains; types of `std` not yet imported once two letters are typed, adding the `use` line in order; struct literal fields, snippets, doc comments |
| Signature help | no | parameters and the active one, through the resolved call |
| Inlay hints | no | `let` types, parameter names, `writes ...` after a signature |
| Semantic tokens | no | parameter, variable, property, function, method; `declaration`, `mutable`, `trusted`, `ideal` |
| Code actions | no | import a missing name, add `&`/`&mut`/`*`, `&const` to `&`, conversion method for a refused `as`, say a missing result type; extract a `let` |
| Symbols | flat document symbols | document symbols, workspace symbols ranked over the repository and the open programs |
| Folding, selection range | no (tree-sitter folds) | braces and `use` runs; nested selection ranges |
| Robustness | each request in a forked child | same, plus a deadline per request (a hung child is killed), fuzzed |
| Formatting | no | `evergreen fmt` on the buffer; a buffer that does not parse is left alone |

## Which programs a file is checked in

There is no project file. Every file with a `fn main` is a program.

- A file is checked in every program that includes it. Programs are looked for
  in the file's directory and the directories above it, up to the one holding
  `core/prelude.evg` or `.git` (or the root of the file system), and in the
  directories below a `main.evg` that hold nested `main.evg` programs rooted
  there. A `main.evg` program includes its directory's other files and the files
  its paths (`use a::b::c`, `main::a::b`, `a::b::c()`) reach; any other file
  with a `fn main` includes only what its paths reach.
- The first is the file itself if it has a `fn main`, else the nearest
  `main.evg`, else the nearest other program by name. Hover, completion and
  the rest read that one. Its errors are shown before the others are looked
  for; the next edit cancels what is still running.
- An error several programs find is shown once. One that only some of the
  programs including that file find ends in `only in <program> for <platform>
  on <machine>`.
- A file no program includes is checked alone. Its paths start at the
  directory, among its own and those above, where most of them resolve.
- A file of `std`, `core`, `machines` or `platforms` is checked alone, then
  with every library file its target serves, so a changed contract shows what
  it breaks.

A program is checked for one target: the one that lacks the fewest of the
`platform::` modules it reaches, through `std` too. A module is lacking when
its file is not there, does not hold a name the program takes from it, or
needs a `machine::` module that is not there. Ties go to the first of
x86_64-linux, x86_64-linux/shared, android/aarch64/shared/native_activity,
android/x86_64/shared/native_activity, wasm32-web, wasm32-wasi.
A library file is not checked for a machine without a `machine::` module it
names; for those that need it there is x86_64/v3. Hover on `main`
says `checked for wasm32-web on wasm32`, and the progress message names the
program and target being checked. A program built for several targets
(`examples/ui_native`, also for arm64) is only checked for the first here.

## Latency and memory

| Action | Before | Now |
|---|---|---|
| first diagnostics, `aoc/2025/day08` | 70 ms | 23 ms |
| first diagnostics, `std/collections/vec.evg` | 28 ms (nothing verified) | 20 ms, the whole library after 0.45 s |
| first diagnostics, `compiler/lowering.evg` (32k-line program) | 1.1 s | 0.8 s, its second program after 1.9 s |
| finding the first program: a small one, `compiler/main.evg` | | 3 ms, 22 ms |
| opening one of the 300 programs in `tests/` | | 19 ms |
| diagnostics after an edit in `lowering.evg` | never (save only) | 0.87 s: 150 ms debounce, the check, a second check after the error |
| hover in `lowering.evg` | 5–15 ms | 395 ms with what the prover knows (lowers and checks the program, verifies one function); 30 ms where there is nothing to prove |
| definition, completion, signature help in `lowering.evg` | 5–15 ms | 27–39 ms |
| references to `expr` (55 sites), to `Vec::try_index` (3,676 sites, whole repository) | none | 65 ms, 1.4 s |
| inlay hints, semantic tokens for `lowering.evg` | none | 20 ms, 44 ms |
| workspace symbols over the repository (3 MB) | none | 25 ms |
| memory | | server 41 MB; the largest check child 1.3 GB resident, 1.4 GB mapped (the whole library), 0.7 GB for the compiler |

Everything runs in forked children of a single-threaded server whose
`std::async` executor waits on stdin, the running check and each request's
child, so typing never waits for a check or a request. A request costs two
forks (its own child, then one per attempt inside it) plus parsing the
current file; requests are answered as their children finish.

What one server may use is bounded (`editor/test/bounds.test.mjs`): one check
runs at a time and an edit kills it; the whole library, 1.3 GB and six
seconds, is checked only after three seconds without an edit, at nice 10; at
most five requests are answered at once, two of them hovers, the rest wait, and
`$/cancelRequest` stops one. A check may map 3 GB and a request's child 1.5 GB
(`RLIMIT_AS`), so a runaway dies alone and is reported as `out of memory`; the
kernel kills every child when its server ends, however it ends. Each editor
window starts its own server, so the bounds are per window.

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
- Builtins without a declaration in `core/builtin/builtin.evg`: `fail`,
  `register_op`, `stack_op`, the type names (`Integer`, `type`, `fn`, ...)
  and the proof words (`old`, `plane`, `typeof`, `exists`, `consistent`);
  hover on a proof word could read `doc/LOGIC.md` someday.

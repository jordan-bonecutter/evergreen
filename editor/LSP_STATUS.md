# Language server status

Measured with `editor/test/client.mjs` driving `build/evergreen-lsp` over
stdio on this machine. "Before" is `take5` at e7ca0111.

## Before (e7ca0111)

| Capability | State | Notes |
|---|---|---|
| Diagnostics | on open and save only | first error only; the saved file, never the buffer; stale while typing |
| Hover | yes | declaration text found by a syntactic typer; no types of expressions |
| Definition | yes | syntactic; a member through a receiver whose type is not spelled is guessed by a unique name |
| Completion | yes | members after `.`, `::` paths, scope, keywords; no docs, no snippets |
| Document symbols | yes | flat list |
| References, rename, highlight | no | |
| Signature help, inlay hints, semantic tokens | no | |
| Folding, selection range | no | tree-sitter folds in Neovim |
| Workspace symbols, call hierarchy | no | |
| Code actions, formatting | no | no formatter exists |
| Progress, cancellation | no | every request blocks; a slow check blocks nothing because it only runs on save |

Latency before (each request forks; the parent waits):

| Action | Time |
|---|---|
| first diagnostics, `std/vec.evg` | 28 ms |
| first diagnostics, `aoc/2025/day08` | 70 ms |
| first diagnostics, a file of the compiler (checks all 32k lines) | 1.1 s |
| hover / definition / completion | 5–15 ms |
| diagnostics after an unsaved edit | never |

Bugs found: diagnostics never follow unsaved edits; a project's second error
is never shown; when two open files share a `main.evg`, only the focused one
is checked as owned; the receiver typer is a second implementation of
typing and is wrong whenever a type comes from a generic or a trait.

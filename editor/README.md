# Editor support

## Language server

`compiler/language_server.evg` is an LSP server written in Evergreen. It
uses the compiler's own lexer, parser and evaluator, so it lives beside them.
Build it with a compiler from `doc/ARCHITECTURE.md`:

```sh
./build/stage2 compiler/language_server.evg -o build/evergreen-lsp
```

It gives:

- diagnostics on open and save: the compiler's first error, including borrow
  and proof failures, wherever it is. A file with `fn main` is checked as a
  program; any other file through the nearest `main.evg` above it.
- go to definition, hover (signature with `where`/`ensures`, or the type) and
  document symbols. A member after `.` is found through the declared type of
  the receiver when there is one, otherwise every member with that name.

It reads files from disk, so positions in unsaved edits may be off until you
save. Every request runs in a forked child, so a broken file never stops it.

## Neovim 0.12

```lua
dofile('/path/to/evergreen/editor/nvim/treesitter.lua')
dofile('/path/to/evergreen/editor/nvim/evergreen.lua')
```

`evergreen.lua` makes `*.evg` the `evg` filetype and starts
`build/evergreen-lsp` with `vim.lsp.config`/`vim.lsp.enable`. Set
`vim.g.evergreen_lsp` first to use a server elsewhere. `treesitter.lua` is
the highlighting; see its header for building the parser.

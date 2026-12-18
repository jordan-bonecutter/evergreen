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
  document symbols. A member after `.` is found through the receiver's type,
  read from declarations, return types (`result` too) and template
  arguments; with no type, only a member name declared once is found.
- completion after `.`, after `::` and on every identifier keystroke,
  filtered by the typed prefix.

Diagnostics check the saved file; everything else follows unsaved edits.
Every request runs in a forked child; when the buffer does not parse, it
tries again with the cursor's line blanked, then with the saved file.

## Neovim 0.12

```lua
dofile('/path/to/evergreen/editor/nvim/treesitter.lua')
dofile('/path/to/evergreen/editor/nvim/evergreen.lua')
```

`evergreen.lua` makes `*.evg` the `evg` filetype and starts
`build/evergreen-lsp` with `vim.lsp.config`/`vim.lsp.enable`. Set
`vim.g.evergreen_lsp` first to use a server elsewhere. `treesitter.lua` is
the highlighting; see its header for building the parser.

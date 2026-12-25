# Editor support

## Language server

`compiler/language_server.evg` is an LSP server written in Evergreen, built
from the compiler's own passes (`compiler/lsp/`). `./verify.sh` builds it as
`build/evergreen-lsp` and drives it with `editor/test/lsp.test.mjs`; by hand:

```sh
./build/stage2 compiler/language_server.evg -o build/evergreen-lsp
```

What it gives (status and timings in `editor/LSP_STATUS.md`):

- Diagnostics while you type, on the unsaved buffers, 150 ms after the last
  edit; a new edit cancels a check that is still running. Every error of the
  program, not only the first: after an error the program is checked again
  with that function's body left out, up to 16 times. A failed proof lists
  what the prover knew there (`known here: i <= v.len`); `at path:line:col` in
  a message is related information. Progress is reported while a check runs.
- Every program that includes the file is checked, the nearest `main.evg`
  first, each for the platform its imports ask for; `std` files alone, then
  with the whole library (`editor/LSP_STATUS.md`).
- Hover: the declaration with its `where`/`ensures`, what a function writes
  (`writes self.total`, the inferred `modifies`), the type the compiler gave
  the expression, and, inside a function, what the prover knows at that
  point.
- Inlay hints: inferred `let` types, parameter names, inferred writes after a
  function's signature.
- Definition through any receiver (the compiler's own call resolution),
  type definition, implementation (impl blocks of a type or trait, a trait
  member's implementations), references, document highlight, rename
  (project-wide, `std` included when the name is `std`'s).
- Completion: members by the receiver's checked type, `::` paths, scope,
  keywords, struct literal fields, snippets with parameter placeholders, the
  declaration as documentation; signature help with the active parameter.
- Code actions: import a missing name, add `&`/`&mut`/`*`, replace `&const`
  with `&`, write a conversion method for a refused `as`, say a missing
  result type; extract a selection into a `let`.
- Semantic tokens (parameters, locals, fields, functions, methods; modifiers
  `declaration`, `mutable`, `trusted` for calls into `by {trustme}`
  functions, `ideal`), document and workspace symbols, folding and selection
  ranges.

`textDocument/formatting` runs `evergreen fmt` on the buffer (see
`doc/BASICS.md`): tabs, one call of a broken chain per line, at most 100
columns. A buffer that does not parse is left alone.

After a new build, `:lsp restart evergreen` in Neovim starts it; a running
editor keeps the old one until then.

## Neovim 0.12

```lua
dofile('/path/to/evergreen/editor/nvim/treesitter.lua')
dofile('/path/to/evergreen/editor/nvim/evergreen.lua')
```

`evergreen.lua` makes `*.evg` the `evg` filetype, indents it with tabs, and starts
`build/evergreen-lsp` with `vim.lsp.config`/`vim.lsp.enable`. Set
`vim.g.evergreen_lsp` first to use a server elsewhere. `treesitter.lua` is
the highlighting; see its header for building the parser.

Neovim's defaults already map hover (`K`), rename (`grn`), code actions
(`gra`), references (`grr`), implementation (`gri`), type definition
(`grt`), document symbols (`gO`), signature help (`<C-S>` in insert mode) and
selection ranges (`an`/`in` in visual mode). The rest is opt-in:

```lua
vim.diagnostic.config({ virtual_text = true, float = { source = true } })

vim.api.nvim_create_autocmd('LspAttach', {
  callback = function(args)
    local client = vim.lsp.get_client_by_id(args.data.client_id)
    if not client or client.name ~= 'evergreen' then return end
    local buffer = args.buf
    vim.lsp.completion.enable(true, client.id, buffer, { autotrigger = true })
    vim.lsp.inlay_hint.enable(true, { bufnr = buffer })
    vim.keymap.set('n', 'gd', vim.lsp.buf.definition, { buffer = buffer })
    vim.keymap.set('n', 'gW', vim.lsp.buf.workspace_symbol, { buffer = buffer })
    vim.keymap.set('n', 'gl', vim.diagnostic.open_float, { buffer = buffer })
    vim.wo[0][0].foldmethod = 'expr'
    vim.wo[0][0].foldexpr = 'v:lua.vim.lsp.foldexpr()'
    vim.api.nvim_create_autocmd({ 'CursorHold', 'CursorHoldI' }, { buffer = buffer, callback = vim.lsp.buf.document_highlight })
    vim.api.nvim_create_autocmd('CursorMoved', { buffer = buffer, callback = vim.lsp.buf.clear_references })
    vim.api.nvim_create_autocmd('BufWritePre', { buffer = buffer, callback = function() vim.lsp.buf.format({ bufnr = buffer, id = client.id }) end })
  end,
})

vim.api.nvim_set_hl(0, '@lsp.mod.trusted', { undercurl = true, sp = 'Orange' })
vim.api.nvim_set_hl(0, '@lsp.mod.mutable', { underline = true })
vim.o.statusline = '%f %m%=%{v:lua.vim.lsp.status()} %l:%c'
```

The `BufWritePre` line formats on save. `gl` shows a whole diagnostic, including what the prover knew. `'updatetime'`
sets how soon `CursorHold` highlights.

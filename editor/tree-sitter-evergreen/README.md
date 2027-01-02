# tree-sitter-evergreen

A tree-sitter grammar for Evergreen (`.evg`), with Neovim queries for
highlighting, folds, locals, indents and textobjects. The grammar follows the
compiler's own lexer and parser: `compiler/lexer.evg`, `compiler/parser.evg`
and the precedence table in `compiler/operator.evg`.

## Build

Needs the `tree-sitter` CLI and a C compiler. Generated files (`src/`,
`parser/`) are not committed.

```sh
make -C editor/tree-sitter-evergreen        # src/parser.c, then parser/evergreen.so
make -C editor/tree-sitter-evergreen test   # test/corpus
```

Run `make` again after changing `grammar.js`.

## Neovim 0.12

No plugins needed. In `init.lua`:

```lua
dofile('/path/to/evergreen/editor/nvim/treesitter.lua')
```

or try it alone with `nvim -u editor/nvim/treesitter.lua compiler/homes.evg`.

`editor/nvim/treesitter.lua` gives `.evg` files the `evg` filetype, maps the
`evg` and `evergreen` filetypes to the `evergreen` language, loads
`parser/evergreen.so` with `vim.treesitter.language.add`, puts this directory
on the runtimepath for `queries/evergreen/`, and on `FileType` starts
highlighting and tree-sitter folding (opened to `foldlevel=99`).

Two captures are Evergreen's own and are linked by default (a colorscheme may
override them):

| Capture | For | Default link |
|---|---|---|
| `@keyword.contract` | `where` `ensures` `modifies` `fact` `forall` `update` `with` `by` | `PreProc` |
| `@keyword.trustme` | `trustme` | `Todo` |

Types are values in Evergreen, so a name is highlighted as a type by its
spelling: `Capitalised` is `@type`, `ALL_CAPS` is `@constant`, and the
builtin and machine types (`Integer`, `u8`, `usize`, `bool`, `str`, `type`,
`fn`, ...) are `@type.builtin`.

`indents.scm` and `textobjects.scm` use the nvim-treesitter and
nvim-treesitter-textobjects capture names. Neovim does not indent with
tree-sitter on its own, so without nvim-treesitter the buffer gets `cindent`.

## Known gaps

The grammar parses every current `.evg` file in the repository with no error
nodes; only the four syntax-error programs in `tests/reject/`
(`method_outside_impl`, `mut_method_by_value`, `trustme_misspelled`,
`trustme_on_struct_fact`) fail, as they should. Where it differs from the
compiler:

- A struct literal is any postfix expression followed by `{` outside a bare
  expression (an `if`/`while`/`for` header, a `->` result, a `where`/`ensures`
  condition, a `forall` guard or an `update` target). The compiler also
  requires the type to be a name, path or call, and the `{` to be followed by
  `}` or `field:`.
- An interpolation `{...}` in a string is parsed as an expression; the
  compiler finds its end by counting the braces outside the literals the hole
  holds, which comes to the same.
- `"""text"""` is a `string` as `"text"` is, with the same children; a raw
  string in one backtick or three is one `raw_string` token. Neither node
  says which lines of a laid-out literal lose their margin.
- `&&x` is one token to the compiler and so an error; here it is two borrows.
- `fn`, `type`, `ideal`, `fact` and `update` work as plain names where the
  compiler allows it. Other keywords used as names are untested.
- The compiler accepts `fn (...)` with no name as an item; this grammar does
  not.
- Semantic rules (`impl Name` needs `type Name = struct` in the same file) are
  not checked.

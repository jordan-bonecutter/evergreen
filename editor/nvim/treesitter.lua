-- Tree-sitter highlighting, folding and (with nvim-treesitter) indenting for
-- Evergreen in Neovim 0.12, with no plugins required.
--
-- Build the parser first:  make -C editor/tree-sitter-evergreen
-- Then, from init.lua:     dofile('/path/to/evergreen/editor/nvim/treesitter.lua')
-- Or try it alone:         nvim -u editor/nvim/treesitter.lua compiler/homes.evg

local source = debug.getinfo(1, 'S').source:gsub('^@', '')
local editor = vim.fs.dirname(vim.fs.dirname(vim.fn.fnamemodify(source, ':p')))
local grammar = editor .. '/tree-sitter-evergreen'
local parser = grammar .. '/parser/evergreen.so'

-- `.evg` files get the `evg` filetype; the language is `evergreen`. The
-- `evergreen` filetype is accepted too, in case another script names it so.
local filetypes = { 'evg', 'evergreen' }
vim.filetype.add({ extension = { evg = 'evg' } })
vim.treesitter.language.register('evergreen', filetypes)

-- queries/evergreen/*.scm
vim.opt.runtimepath:append(grammar)

local loaded = vim.uv.fs_stat(parser) ~= nil
if loaded then
  vim.treesitter.language.add('evergreen', { path = parser })
else
  vim.notify(
    'Evergreen: no tree-sitter parser at ' .. parser .. '; run `make -C ' .. grammar .. '`',
    vim.log.levels.WARN
  )
end

-- Captures only Evergreen uses. `default = true` lets a colorscheme override.
local function link_captures()
  vim.api.nvim_set_hl(0, '@keyword.contract.evergreen', { link = 'PreProc', default = true })
  vim.api.nvim_set_hl(0, '@keyword.trustme.evergreen', { link = 'Todo', default = true })
end
link_captures()

local group = vim.api.nvim_create_augroup('evergreen_treesitter', { clear = true })

vim.api.nvim_create_autocmd('ColorScheme', { group = group, callback = link_captures })

vim.api.nvim_create_autocmd('FileType', {
  group = group,
  pattern = filetypes,
  callback = function(args)
    vim.bo[args.buf].commentstring = '/// %s'
    if not loaded or not pcall(vim.treesitter.start, args.buf, 'evergreen') then
      return
    end
    for _, window in ipairs(vim.fn.win_findbuf(args.buf)) do
      local options = vim.wo[window][0]
      options.foldmethod = 'expr'
      options.foldexpr = 'v:lua.vim.treesitter.foldexpr()'
      options.foldlevel = 99
    end
    -- Neovim has no tree-sitter indenting of its own; nvim-treesitter reads
    -- queries/evergreen/indents.scm when it is installed.
    if pcall(require, 'nvim-treesitter') then
      vim.bo[args.buf].indentexpr = "v:lua.require'nvim-treesitter'.indentexpr()"
    else
      vim.bo[args.buf].cindent = true
    end
  end,
})

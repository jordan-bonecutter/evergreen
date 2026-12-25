local root = vim.fs.dirname(vim.fs.dirname(vim.fs.dirname(vim.fs.normalize(debug.getinfo(1, 'S').source:sub(2)))))

vim.filetype.add({ extension = { evg = 'evg' } })

vim.api.nvim_create_autocmd('FileType', {
  pattern = 'evg',
  callback = function(args)
    vim.bo[args.buf].expandtab = false
    vim.bo[args.buf].tabstop = 4
    vim.bo[args.buf].shiftwidth = 0
  end,
})

vim.lsp.config('evergreen', {
  cmd = { vim.g.evergreen_lsp or (root .. '/build/evergreen-lsp') },
  filetypes = { 'evg', 'evergreen' },
  root_markers = { 'core/prelude.evg', '.git' },
})

vim.lsp.enable('evergreen')

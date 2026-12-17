local root = vim.fs.dirname(vim.fs.dirname(vim.fs.dirname(vim.fs.normalize(debug.getinfo(1, 'S').source:sub(2)))))

vim.filetype.add({ extension = { evg = 'evg' } })

vim.lsp.config('evergreen', {
  cmd = { vim.g.evergreen_lsp or (root .. '/build/evergreen-lsp') },
  filetypes = { 'evg', 'evergreen' },
  root_markers = { 'core/prelude.evg', '.git' },
})

vim.lsp.enable('evergreen')

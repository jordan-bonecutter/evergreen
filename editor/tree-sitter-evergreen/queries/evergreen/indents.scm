; nvim-treesitter indent captures. Neovim itself does not read this file;
; editor/nvim/treesitter.lua uses it only when nvim-treesitter is installed.

[
  (block)
  (member_list)
  (field_declaration_list)
  (fact_list)
  (promise_list)
  (field_initializer_list)
  (arguments)
  (parameters)
  (array_expression)
  (repeat_expression)
  (parenthesized_expression)
  (tuple_expression)
  (forall_expression)
] @indent.begin

[
  "}"
  ")"
  "]"
] @indent.end @indent.branch

(else_clause
  "else" @indent.branch)

[
  (line_comment)
  (string)
] @indent.auto

; nvim-treesitter-textobjects captures.

(function_declaration
  body: (_) @function.inner) @function.outer

(method_declaration
  body: (_) @function.inner) @function.outer

(function_expression
  body: (_) @function.inner) @function.outer

(impl_block
  body: (member_list) @class.inner) @class.outer

(type_declaration
  value: (struct_type
    fields: (field_declaration_list) @class.inner)) @class.outer

(parameters
  "," @parameter.outer
  .
  (parameter) @parameter.inner @parameter.outer)

(parameters
  .
  (parameter) @parameter.inner @parameter.outer
  .
  ","? @parameter.outer)

(arguments
  (_) @parameter.inner)

(call_expression
  arguments: (arguments) @call.inner) @call.outer

(if_expression
  consequence: (block) @conditional.inner) @conditional.outer

(while_statement
  body: (block) @loop.inner) @loop.outer

(for_statement
  body: (block) @loop.inner) @loop.outer

(block) @block.outer

[
  (requires_clause)
  (ensures_clause)
  (fact)
] @statement.outer

(update_statement
  body: (block) @block.inner) @block.outer

(assignment
  left: (_) @assignment.lhs
  right: (_) @assignment.rhs) @assignment.outer

(let_declaration
  name: (_) @assignment.lhs
  value: (_) @assignment.rhs) @assignment.outer

(return_statement
  value: (_)? @return.inner) @return.outer

(line_comment) @comment.outer

(number) @number.inner

; Scopes

[
  (source_file)
  (block)
  (member_list)
  (function_declaration)
  (method_declaration)
  (function_expression)
  (for_statement)
  (forall_expression)
] @local.scope

; Definitions

(parameter
  name: (identifier) @local.definition.parameter)

(let_declaration
  name: (identifier) @local.definition.var)

(let_declaration
  name: (tuple_pattern
    (identifier) @local.definition.var))

(for_statement
  name: (identifier) @local.definition.var)

(forall_expression
  name: (identifier) @local.definition.var)

(function_declaration
  name: (identifier) @local.definition.function)

(method_declaration
  name: (identifier) @local.definition.method)

(type_declaration
  name: (identifier) @local.definition.type)

(const_declaration
  name: (identifier) @local.definition.constant)

(use_declaration
  path: (use_path
    (identifier) @local.definition.import
    .)
  !alias)

(use_declaration
  alias: (identifier) @local.definition.import)

; References

(identifier) @local.reference

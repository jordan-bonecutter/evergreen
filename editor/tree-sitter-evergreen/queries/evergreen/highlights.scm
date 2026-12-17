; Evergreen highlights. Later patterns win over earlier ones.

; ------------------------------------------------------------------ names

(identifier) @variable

; Types are values in Evergreen, so a type is recognised by its spelling.
((identifier) @type
  (#lua-match? @type "^[A-Z]"))

((identifier) @constant
  (#lua-match? @constant "^[A-Z][A-Z0-9_]+$"))

((identifier) @type.builtin
  (#any-of? @type.builtin
    "Integer" "Boolean" "Byte" "type" "fn" "never"
    "u8" "u16" "u32" "u64" "usize" "i8" "i16" "i32" "i64" "isize"
    "bool" "str"))

((identifier) @type.builtin
  (#eq? @type.builtin "Self"))

((identifier) @variable.builtin
  (#any-of? @variable.builtin "self" "result"))

(field_identifier) @variable.member

(parameter
  name: (identifier) @variable.parameter)

(named_argument
  name: (identifier) @variable.parameter)

(use_path
  (identifier) @module
  .
  "::")

(path_expression
  path: (identifier) @module
  (#lua-match? @module "^[a-z]"))

; --------------------------------------------------------- declarations

(type_declaration
  name: (identifier) @type.definition)

(const_declaration
  name: (identifier) @constant)

((const_declaration
  name: (identifier) @function
  value: [(call_expression) (function_expression)])
  (#lua-match? @function "^[a-z]"))

(impl_block
  name: (identifier) @type)

(function_declaration
  name: (identifier) @function)

; `ideal fn Vec(T: type) -> type` makes types.
((function_declaration
  name: (identifier) @type)
  (#lua-match? @type "^[A-Z]"))

(method_declaration
  name: (identifier) @function.method)

(function_expression
  name: (identifier) @function)

(fact
  name: (identifier) @label)

; --------------------------------------------------------------- calls

(call_expression
  function: (identifier) @function.call)

(call_expression
  function: (path_expression
    name: (identifier) @function.call))

(call_expression
  function: (field_expression
    field: (field_identifier) @function.method.call))

; `Vec(u8)`, `Option(T)`: a type made by an ideal function.
((call_expression
  function: (identifier) @type)
  (#lua-match? @type "^[A-Z]"))

((call_expression
  function: (identifier) @function.builtin)
  (#any-of? @function.builtin
    "owned" "shared" "list" "array" "array_head" "size_of" "align_of"
    "fail" "register_op" "stack_op" "has_member" "needs_drop"
    "old" "typeof" "share_count" "plane"))

(make_type_expression
  function: (identifier) @function.builtin)

; ------------------------------------------------------------ keywords

"use" @keyword.import

[
  "type"
  "struct"
  "impl"
] @keyword.type

[
  "const"
  "let"
] @keyword

[
  "fn"
  "method"
] @keyword.function

[
  (ideal)
  (mutable_specifier)
] @keyword.modifier

[
  "if"
  "else"
] @keyword.conditional

[
  "while"
  "for"
  "in"
  "break"
  "continue"
] @keyword.repeat

"return" @keyword.return

"as" @keyword.operator

; Contracts and proofs.
[
  "where"
  "ensures"
  "fact"
  "forall"
  "update"
  "with"
  "by"
] @keyword.contract

(trustme) @keyword.trustme

; ------------------------------------------------------------- literals

(number) @number

(char_literal) @character

(boolean) @boolean

(unit) @constant.builtin

(string) @string

(string_content) @string

(escape_sequence) @string.escape

(line_comment) @comment @spell

; ------------------------------------------------------------ operators

[
  "+" "-" "*" "/" "%" "++"
  "==" "!=" "<" "<=" ">" ">="
  "&" "|" "^" "<<" ">>"
  "&&" "||" "=>" "<=>" "!"
  "=" "+=" "-=" "*=" "/=" "%="
  ".."
  "->"
] @operator

(use_wildcard) @character.special

[
  "("
  ")"
  "["
  "]"
  "{"
  "}"
] @punctuation.bracket

[
  ","
  ";"
  ":"
  "."
  "::"
] @punctuation.delimiter

; `method&` reads as one keyword.
(receiver
  "&" @keyword.function)

; The braces of an interpolation stay special after the brackets above.
(interpolation
  "{" @punctuation.special
  "}" @punctuation.special)

(string
  "\"" @string)

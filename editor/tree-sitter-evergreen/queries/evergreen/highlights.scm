; Evergreen highlights. Later patterns win over earlier ones.

; ------------------------------------------------------------------ names

(identifier) @variable

; Types are values in Evergreen, so a type is recognised by its spelling.
((identifier) @type
  (#lua-match? @type "^[A-Z]"))

((identifier) @constant
  (#lua-match? @constant "^[A-Z][A-Z0-9_]+$"))

(inferred_type) @type.builtin

; The kind of an ideal fn's parameter that takes a trait.
(parameter_kind) @keyword

((identifier) @type.builtin
  (#any-of? @type.builtin
    "Integer" "Boolean" "Byte" "type" "template" "fn" "never"
    "u8" "u16" "u32" "u64" "usize" "i8" "i16" "i32" "i64" "isize"
    "f32" "f64" "bool" "str"))

((identifier) @type.builtin
  (#eq? @type.builtin "Self"))

((identifier) @variable.builtin
  (#any-of? @variable.builtin "self" "result"))

; The kind of an ideal fn's parameter that takes an unquoted identifier, alone or in a list or
; tuple; anywhere else `name` is a plain name.
(parameter
  type: (identifier) @type.builtin
  (#eq? @type.builtin "name"))

(parameter
  type: (_
    (arguments
      (identifier) @type.builtin
      (#eq? @type.builtin "name"))))

(parameter
  type: (_
    (arguments
      (tuple_expression
        (identifier) @type.builtin
        (#eq? @type.builtin "name")))))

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

(impl_block
  trait: (identifier) @type)

(trait_claim
  trait: (identifier) @type)

(trait_declaration
  name: (identifier) @type.definition)

(type_parameter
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

(marker_statement
  "@" @label
  name: (identifier) @label)

(marker_expression
  "@" @label
  marker: (identifier) @label)

; `at(name, proposition)` reads the proposition at the marker `name`.
((call_expression
  function: (identifier) @function.builtin
  arguments: (arguments
    .
    (identifier) @label))
  (#eq? @function.builtin "at"))

; --------------------------------------------------------------- calls

(call_expression
  function: (identifier) @function.call)

(call_expression
  function: (path_expression
    name: (identifier) @function.call))

(call_expression
  function: (field_expression
    field: (field_identifier) @function.method.call))

; `swapped<usize>(x)`, `Result<T, E>::Ok(x)`, `good.replaced<u8>(7)`.
(call_expression
  function: (generic_expression
    function: (identifier) @function.call))

(call_expression
  function: (generic_expression
    function: (path_expression
      name: (identifier) @function.call)))

(call_expression
  function: (generic_expression
    function: (field_expression
      field: (field_identifier) @function.method.call)))

; `Vec(u8)`, `Option(T)`: a type made by an ideal function.
((call_expression
  function: (identifier) @type)
  (#lua-match? @type "^[A-Z]"))

((call_expression
  function: (identifier) @function.builtin)
  (#any-of? @function.builtin
    "owned" "shared" "list" "array" "array_head" "size_of" "align_of"
    "fail" "register_op" "stack_op" "soft_op" "export_data" "has_member" "implements" "needs_drop" "type_id"
    "old" "typeof" "share_count" "plane" "shape" "writable" "returnof" "address"))

(make_type_expression
  function: (identifier) @function.builtin)

; `select(..) { woke = tick => .., }`: each arm names what its code reads.
(block_inputs
  name: (identifier) @variable.parameter)

; ------------------------------------------------------------ keywords

"use" @keyword.import

[
  "type"
  "struct"
  "impl"
  "trait"
  "pattern"
] @keyword.type

[
  "const"
  "let"
  "volatile"
] @keyword

[
  "fn"
  "method"
  "codeblock"
] @keyword.function

[
  (ideal)
  (mutable_specifier)
  "derive"
] @keyword.modifier

[
  "if"
  "else"
  "match"
] @keyword.conditional

[
  "while"
  "for"
  "in"
  "break"
  "continue"
] @keyword.repeat

"return" @keyword.return

[
  "as"
  "is"
] @keyword.operator

(use_declaration
  "as" @keyword.import)

(variant
  name: (identifier) @constructor)

(variant_block
  name: (identifier) @constructor)

(match_arm
  variant: (identifier) @constructor)

(is_expression
  variant: (identifier) @constructor)

; Contracts and proofs.
[
  "where"
  "ensures"
  "modifies"
  "fact"
  "prop"
  "forall"
  "exists"
  "update"
  (atomic)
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

(raw_string) @string

(string_content) @string

(escape_sequence) @string.escape

(doc_comment) @comment.documentation @spell

; ------------------------------------------------------------ operators

[
  "+" "-" "*" "/" "%" "++"
  "==" "!=" "<" "<=" ">" ">="
  "&" "|" "^" "<<" ">>"
  "&&" "||" "=>" "<=>" "!"
  "=" "+=" "-=" "*=" "/=" "%=" "&=" "|=" "^=" "<<=" ">>="
  ".."
  "->"
  "?"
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

; The brackets of `<T>` after the comparison operators above.
(type_parameters
  "<" @punctuation.bracket
  ">" @punctuation.bracket)

(type_arguments
  "<" @punctuation.bracket
  ">" @punctuation.bracket)

; `impl Trait for Type`, after the `for` of a loop above.
(impl_block
  "for" @keyword.type)

; `method&` reads as one keyword.
(receiver
  "&" @keyword.function)

; The braces of an interpolation stay special after the brackets above.
(interpolation
  "{" @punctuation.special
  "}" @punctuation.special)

(string
  "\"" @string)

(string
  "\"\"\"" @string)

(attribute) @attribute

; `Store: self.nodes`: the parameter is a type-level name, the path a value.
(ideal_argument
  name: (identifier) @type)

(ideal_path
  (identifier) @variable)
(cfg_test
  value: [
    (string)
    (raw_string)
  ] @string)

/**
 * @file Evergreen grammar for tree-sitter
 * @license MIT
 *
 * Follows the compiler's own lexer and parser: compiler/lexer.evg,
 * compiler/parser.evg and the precedence table in compiler/operator.evg.
 */

/// <reference types="tree-sitter-cli/dsl" />
// @ts-check

// compiler/operator.evg `level`, shifted up by one; every level is left
// associative because `binary` recurses with `level + 1`.
const PREC = {
  iff: 1,
  implies: 2,
  or: 3,
  and: 4,
  compare: 5,
  bit_or: 6,
  bit_xor: 7,
  bit_and: 8,
  shift: 9,
  additive: 10,
  multiplicative: 11,
  cast: 12,
  // A statement that starts with `if` or `{` ends at its closing brace.
  statement: 20,
};

const BINARY = [
  ['<=>', PREC.iff],
  ['=>', PREC.implies],
  ['||', PREC.or],
  ['&&', PREC.and],
  ['==', PREC.compare],
  ['!=', PREC.compare],
  ['<', PREC.compare],
  ['<=', PREC.compare],
  ['>', PREC.compare],
  ['>=', PREC.compare],
  ['|', PREC.bit_or],
  ['^', PREC.bit_xor],
  ['&', PREC.bit_and],
  ['<<', PREC.shift],
  ['>>', PREC.shift],
  ['+', PREC.additive],
  ['-', PREC.additive],
  ['++', PREC.additive],
  ['*', PREC.multiplicative],
  ['/', PREC.multiplicative],
  ['%', PREC.multiplicative],
];

const COMPOUND = ['+=', '-=', '*=', '/=', '%=', '&=', '|=', '^=', '<<=', '>>='];

/**
 * The compiler parses an expression in one of two modes: the full one, and a
 * "bare" one (`Parser::bare`) used where a `{` must open a block: `if`,
 * `while` and `for` headers, `->` results, `where`/`ensures` conditions,
 * `forall` guards and `update` targets. A bare expression never continues
 * into a struct literal. Both modes produce the same node names; the bare
 * rules are hidden and aliased.
 *
 * @param {boolean} bare
 */
function expressions(bare) {
  const p = bare ? '_bare_' : '_';
  /** @param {any} $ @param {string} name */
  const node = ($, name) => (bare ? alias($[p + name], $[name]) : $[name]);
  /** @param {any} $ */
  const expression = ($) => $[p + 'expression'];
  /** @param {any} $ */
  const formula = ($) => $[p + 'formula'];
  /** @param {any} $ */
  const operand = ($) => $[p + 'operand'];
  /** @param {any} $ */
  const postfix = ($) => $[p + 'postfix'];
  const name = (/** @type {string} */ rule) => (bare ? p + rule : rule);

  return {
    // A function's `= operation` body takes the rest of the expression, so a
    // function expression is never an operand.
    [p + 'expression']: ($) => choice(
      formula($),
      node($, 'function_expression'),
      ...(bare ? [] : [$.range]),
    ),

    [p + 'formula']: ($) => choice(
      node($, 'binary_expression'),
      node($, 'cast_expression'),
      node($, 'is_expression'),
      operand($),
    ),

    // `fn(...) -> T { ... }`, `fn(...) -> T = op` and `ideal fn name(...)`.
    // In `n: ideal fn(...)` the `ideal` belongs to the function, as in
    // `Parser::arguments`.
    [name('function_expression')]: ($) => {
      const rest = [
        $._signature,
        choice(
          field('body', $.block),
          seq('=', field('body', expression($))),
        ),
      ];
      return choice(
        seq('fn', ...rest),
        prec(1, seq(
          $.ideal,
          'fn',
          optional(seq(
            field('name', $.identifier),
            optional(field('type_parameters', $.type_parameters)),
          )),
          ...rest,
        )),
      );
    },

    // `Parser::unary`: what `as` and the unary operators apply to.
    [p + 'operand']: ($) => choice(
      node($, 'unary_expression'),
      node($, 'borrow_expression'),
      node($, 'form_expression'),
      postfix($),
    ),

    [name('binary_expression')]: ($) => choice(...BINARY.map(([operator, level]) =>
      prec.left(/** @type {number} */ (level), seq(
        field('left', formula($)),
        // @ts-ignore
        field('operator', operator),
        field('right', formula($)),
      )),
    )),

    // `Parser::cast`: `value as Type`, and `value as Variant` for the
    // payload of a pattern.
    [name('cast_expression')]: ($) => prec.left(PREC.cast, seq(
      field('value', choice(node($, 'cast_expression'), node($, 'is_expression'), operand($))),
      'as',
      field('type', operand($)),
    )),

    // `value is Variant` tests a pattern's variant.
    [name('is_expression')]: ($) => prec.left(PREC.cast, seq(
      field('value', choice(node($, 'cast_expression'), node($, 'is_expression'), operand($))),
      'is',
      field('variant', $.identifier),
    )),

    [name('unary_expression')]: ($) => seq(
      field('operator', choice('-', '!', '*')),
      field('operand', operand($)),
    ),

    // `mut Slice<T>`, `const Slice<T>`: which references a struct that
    // holds a `&T` was built from.
    [name('form_expression')]: ($) => prec(-1, seq(
      choice($.mutable_specifier, 'const'),
      field('type', operand($)),
    )),

    [name('borrow_expression')]: ($) => seq(
      '&',
      optional(choice($.mutable_specifier, 'const', 'volatile')),
      field('value', operand($)),
    ),

    // `Parser::postfix`.
    [p + 'postfix']: ($) => choice(
      node($, 'call_expression'),
      node($, 'field_expression'),
      node($, 'path_expression'),
      node($, 'index_expression'),
      node($, 'marker_expression'),
      node($, 'try_expression'),
      node($, 'generic_expression'),
      ...(bare ? [] : [$.struct_expression, $.holed_block, $.written_code]),
      $._primary,
    ),

    // `ret.build() impl { .. } impl Trait { .. }`: members for a built struct.
    [name('call_expression')]: ($) => prec.right(seq(
      field('function', postfix($)),
      field('arguments', $.arguments),
      optional(seq('impl', field('members', $.member_list))),
      repeat($.trait_claim),
    )),

    [name('field_expression')]: ($) => seq(
      field('value', postfix($)),
      '.',
      field('field', alias(choice($.identifier, $._tuple_index), $.field_identifier)),
    ),

    [name('path_expression')]: ($) => seq(
      field('path', postfix($)),
      '::',
      field('name', $.identifier),
    ),

    [name('index_expression')]: ($) => seq(
      field('value', postfix($)),
      '[',
      field('index', choice($._expression, $.open_range)),
      ']',
    ),

    // `x?`: the payload of an `Ok` or `Some`, or an early return of the
    // `Err` or `None`.
    [name('try_expression')]: ($) => seq(
      field('value', postfix($)),
      '?',
    ),

    // `x@name`: `x` as it was at the marker `@name;`.
    [name('marker_expression')]: ($) => seq(
      field('value', postfix($)),
      '@',
      field('marker', $.identifier),
    ),

    // `Pair<usize>`, `swapped<usize>(x)` and `name::<T>(x)`. Whether a `<`
    // opens arguments or compares is `Parser::applies`; here both are tried
    // and the arguments win when both parse.
    [name('generic_expression')]: ($) => prec.dynamic(1, seq(
      field('function', postfix($)),
      optional('::'),
      field('arguments', $.type_arguments),
    )),
  };
}

/**
 * A function or method; inside a `trait` it may end with `;` instead of a
 * body.
 *
 * @param {any} $
 * @param {boolean} method
 * @param {boolean} bodiless
 */
function declared($, method, bodiless) {
  return seq(
    ...(method ? [field('receiver', $.receiver)] : [optional($.ideal), 'fn']),
    field('name', $.identifier),
    optional(field('type_parameters', $.type_parameters)),
    $._signature,
    bodiless ? choice($._item_body, ';') : $._item_body,
  );
}

/**
 * `fn(A, B) -> R`, the type of a function, after an `ideal` of its own if it has one.
 *
 * @param {any} $
 */
function functionType($) {
  return seq(
    'fn',
    '(',
    sepTrailing($._type_argument, ','),
    ')',
    optional(seq('->', field('result', $._type_postfix))),
  );
}

/**
 * @param {RuleOrLiteral} rule
 * @param {RuleOrLiteral} separator
 */
function sepTrailing(rule, separator) {
  return optional(seq(rule, repeat(seq(separator, rule)), optional(separator)));
}

module.exports = grammar({
  name: 'evergreen',

  extras: ($) => [/\s/, $.doc_comment],

  word: ($) => $.identifier,

  supertypes: ($) => [$._expression, $._statement, $._item],

  // A `<` after a value either compares or opens type arguments; both are
  // tried, and `generic_expression` wins by dynamic precedence.
  conflicts: ($) => [
    [$._type_postfix, $._primary, $.block_inputs],
    [$._primary, $.block_inputs],
    [$._operand, $.generic_expression],
    [$._bare_operand, $._bare_generic_expression],
    [$.struct_type, $._plain_struct_type],
    [$._type_postfix, $._primary],
    [$._type_operand, $._primary],
    [$.parameters, $.function_type],
    [$.function_type],
  ],

  rules: {
    source_file: ($) => repeat(choice(
      $.attribute,
      $._item,
      $.impl_block,
      $.trait_declaration,
      $.prop_declaration,
    )),

    // ---------------------------------------------------------------- items

    _item: ($) => choice(
      $.use_declaration,
      $.type_declaration,
      $.const_declaration,
      $.function_declaration,
    ),

    // `use a::b::Item as Local;` binds the item under `Local` only. This
    // `as` follows a path, never a value, so it is not the cast.
    use_declaration: ($) => seq(
      'use',
      field('path', choice($.use_path, $.use_group)),
      optional(seq('as', field('alias', $.identifier))),
      ';',
    ),

    use_path: ($) => seq(
      $.identifier,
      repeat(seq('::', $.identifier)),
      optional(seq('::', choice($.use_wildcard, $.use_group))),
    ),

    // `use std::ops::{eq::Eq, hash::Hash};`: paths that start alike.
    use_group: ($) => seq(
      '{',
      $._use_entry,
      repeat(seq(',', $._use_entry)),
      optional(','),
      '}',
    ),

    _use_entry: ($) => seq($.use_path, optional(seq('as', field('alias', $.identifier)))),

    use_wildcard: (_) => '*',

    // `type` and `const` both make a CONST node; they are kept apart here so
    // a type's name can be highlighted as a type.
    // `type Name = Base where proposition;` is a refinement; with type
    // parameters each `where` instead constrains them.
    type_declaration: ($) => seq(
      'type',
      field('name', $.identifier),
      choice(
        seq(
          field('type_parameters', $.type_parameters),
          optional(seq(':', field('type', $._expression))),
          '=',
          choice(
            field('value', choice($._expression, $.pattern_type, $.derived_type)),
            seq(
              field('value', choice(alias($._plain_struct_type, $.struct_type), $.pattern_type, $.generic_expression, $.identifier)),
              repeat1(seq('where', field('same', choice($._bare_expression, $.where_bound)))),
            ),
          ),
        ),
        seq(
          optional(seq(':', field('type', $._expression))),
          '=',
          field('value', choice($._expression, $.pattern_type, $.derived_type)),
          optional(seq('where', field('refinement', $._expression))),
        ),
      ),
      ';',
    ),

    // `Parser::derived`: `derive(Clone, Eq) struct { ... }`, the traits the compiler writes
    // for the struct or pattern it marks.
    derived_type: ($) => seq(
      'derive',
      '(',
      sepTrailing(field('trait', $.identifier), ','),
      ')',
      field('type', choice($.struct_type, $.pattern_type)),
    ),

    // `Parser::pattern`: `pattern { Some(T), None }`, a set of variants with
    // at most one payload each; `Refused { code: u32; }` declares its payload
    // struct inline, made from its fields.
    pattern_type: ($) => seq('pattern', '{', sepTrailing($.variant, ','), '}'),

    variant: ($) => seq(
      field('name', $.identifier),
      optional(choice(
        seq('(', field('payload', $._expression), ')'),
        field('fields', $.field_declaration_list),
      )),
    ),

    const_declaration: ($) => seq(
      'const',
      field('name', $.identifier),
      optional(seq(':', field('type', $._expression))),
      '=',
      field('value', $._expression),
      ';',
    ),

    // `Parser::prop`: a named proposition, expanded where it is called. Its
    // parameters have no types.
    prop_declaration: ($) => seq(
      'prop',
      field('name', $.identifier),
      field('parameters', $.prop_parameters),
      '=',
      field('value', $._expression),
      ';',
    ),

    // In a trait a `prop` has no body: each `impl` gives it one.
    _trait_prop: ($) => seq(
      'prop',
      field('name', $.identifier),
      field('parameters', $.prop_parameters),
      ';',
    ),

    prop_parameters: ($) => seq('(', optional(seq($.identifier, repeat(seq(',', $.identifier)), optional(','))), ')'),

    // `#[no_inline]` and `#[cfg(...)]` before an item, which the compiler
    // reads as part of the item that follows; here they stand beside it.
    attribute: ($) => seq('#', '[', $.identifier, optional($.cfg_conditions), ']'),

    cfg_conditions: ($) => seq(
      '(',
      optional(seq($._cfg_condition, repeat(seq(',', $._cfg_condition)), optional(','))),
      ')',
    ),

    _cfg_condition: ($) => choice($.cfg_test, $.cfg_combination),

    cfg_test: ($) => seq(field('key', $.identifier), '=', field('value', choice($.string, $.raw_string))),

    cfg_combination: ($) => seq(field('name', $.identifier), $.cfg_conditions),

    function_declaration: ($) => declared($, false, false),

    _trait_function: ($) => declared($, false, true),

    // `method` takes `self`, `method&` takes `&self`, `mut method&` takes
    // `&mut self`.
    method_declaration: ($) => declared($, true, false),

    _trait_method: ($) => declared($, true, true),

    receiver: ($) => choice(
      'method',
      seq('method', '&'),
      seq($.mutable_specifier, 'method', '&'),
    ),

    ideal: (_) => 'ideal',

    // `atomic update` is a transition; `atomic` elsewhere is a plain name.
    atomic: (_) => 'atomic',

    mutable_specifier: (_) => 'mut',

    _signature: ($) => seq(
      field('parameters', $.parameters),
      optional(seq('->', field('result', choice($.inferred_type, $.opaque_type, $._bare_expression)))),
      repeat(choice($.requires_clause, $.ensures_clause, $.modifies_clause)),
      optional($.trustme_clause),
    ),

    // A body after `=` is an operation, as in `= register_op(...)`.
    _item_body: ($) => choice(
      field('body', $.block),
      seq('=', field('body', $._expression), ';'),
    ),

    parameters: ($) => seq('(', sepTrailing($.parameter, ','), ')'),

    // `t: trait` takes a trait, as `T: type` takes a type and `m: template` a literal's pieces;
    // `type` and `template` are names the highlights know, `trait` a keyword.
    parameter: ($) => seq(
      field('name', $.identifier),
      ':',
      field('type', choice($.parameter_kind, $.inferred_type, $._expression)),
    ),

    parameter_kind: (_) => 'trait',

    requires_clause: ($) => seq('where', field('condition', choice($._bare_expression, $.where_bound))),

    // `where Self::Item: Copy`: a bound on a type named through a parameter, as
    // `<T: Copy>` bounds the parameter itself.
    where_bound: ($) => seq(
      field('type', $._bare_expression),
      ':',
      field('bound', $._type_postfix),
      repeat(seq('+', field('bound', $._type_postfix))),
    ),

    ensures_clause: ($) => seq('ensures', field('condition', $._bare_expression)),

    modifies_clause: ($) => seq('modifies', $._modified_place, repeat(seq(',', $._modified_place))),

    _modified_place: ($) => seq($._bare_expression, optional(seq('if', field('condition', $._bare_expression)))),

    trustme_clause: ($) => seq('by', '{', $.trustme, '}'),

    trustme: (_) => 'trustme',

    // `impl Name`, `impl<T> Name<T>`, `impl Trait for Name`, `impl !Copy for Name`
    // and `impl<T> Name<T> where needs_drop(T)`.
    impl_block: ($) => seq(
      'impl',
      optional(field('type_parameters', $.type_parameters)),
      optional(seq(
        optional('!'),
        repeat(seq(field('trait_home', $.identifier), '::')),
        field('trait', $.identifier),
        optional(field('trait_arguments', $.type_arguments)),
        'for',
      )),
      field('name', $.identifier),
      optional(field('type_arguments', $.type_arguments)),
      repeat($.requires_clause),
      field('body', $.member_list),
    ),

    member_list: ($) => seq(
      '{',
      repeat(choice($.attribute, $._item, $.prop_declaration, $.method_declaration, $.variant_block)),
      '}',
    ),

    // `Parser::variant`: inside `impl Pattern for Type`, how the type shows
    // one variant: `fact active`, `make`, `is`, `take` and `get`.
    variant_block: ($) => seq(
      'impl',
      field('name', $.identifier),
      '{',
      repeat(choice($.fact, $.function_declaration, $.method_declaration)),
      '}',
    ),

    // `Parser::trait_item`: the members of an `impl`, where a function may
    // stop at `;` after its clauses.
    trait_declaration: ($) => seq(
      'trait',
      field('name', $.identifier),
      optional(field('type_parameters', $.type_parameters)),
      // `trait Greets: Named + Aged`: the traits whatever implements this one implements too.
      optional(seq(
        ':',
        field('bound', $._type_postfix),
        repeat(seq('+', field('bound', $._type_postfix))),
      )),
      field('body', alias($._trait_member_list, $.member_list)),
    ),

    _trait_member_list: ($) => seq(
      '{',
      repeat(choice(
        $.attribute,
        $.use_declaration,
        $.type_declaration,
        alias($._associated_type, $.type_declaration),
        $.const_declaration,
        alias($._trait_prop, $.prop_declaration),
        alias($._trait_function, $.function_declaration),
        alias($._trait_method, $.method_declaration),
      )),
      '}',
    ),

    // `-> infer`: the result is what the body gives.
    inferred_type: ($) => 'infer',

    // `-> impl Future<T> + Copy`: what the body gives, shown as its traits.
    opaque_type: ($) => seq(
      'impl',
      field('bound', $._type_postfix),
      repeat(seq('+', field('bound', $._type_postfix))),
    ),

    // `type Out;` in a trait: each `impl` gives it with `type Out = ...;`.
    // `type Work: Task;` bounds it as a type parameter is bounded.
    _associated_type: ($) => seq(
      'type',
      field('name', $.identifier),
      optional(seq(
        ':',
        field('bound', $._type_postfix),
        repeat(seq('+', field('bound', $._type_postfix))),
      )),
      ';',
    ),

    // ------------------------------------------------------------ generics

    // `<T, U: Shape + Other = Usual>` after a declared name: `Parser::generics`.
    type_parameters: ($) => seq('<', sepTrailing($.type_parameter, ','), '>'),

    // `Store: ideal Arena<T>` names a value, not a type.
    type_parameter: ($) => seq(
      field('name', $.identifier),
      optional(choice(
        seq(':', 'ideal', field('of', $._type_postfix)),
        seq(
          ':',
          field('bound', $._type_postfix),
          repeat(seq('+', field('bound', $._type_postfix))),
        ),
      )),
      optional(seq('=', field('default', $._type_argument))),
    ),

    // `<usize, &Pair<T>>` after a value: `Parser::applied`. What may stand
    // between the brackets is what `in_arguments` lets through, which keeps
    // `i < n && j > 0` a pair of comparisons. No rule here ends in `>>`, so
    // the lexer closes `Pair<Pair<usize>>` with two `>`.
    type_arguments: ($) => seq('<', sepTrailing(choice($._type_argument, $.ideal_argument), ','), '>'),

    _type_argument: ($) => choice(
      alias($._type_union, $.binary_expression),
      alias($._type_sum, $.binary_expression),
      alias($._type_product, $.binary_expression),
      $._type_operand,
    ),

    // `Tensor(rows * inputs)` and `n: ideal 3 * size`: a count worked out from others.
    _type_sum: ($) => prec.left(1, seq(
      field('left', $._type_argument),
      field('operator', choice('+', '-')),
      field('right', $._type_argument),
    )),

    _type_product: ($) => prec.left(2, seq(
      field('left', $._type_argument),
      field('operator', choice('*', '/', '%')),
      field('right', $._type_argument),
    )),

    // `Store: self.nodes`, the value an ideal parameter stands for.
    ideal_argument: ($) => seq(
      field('name', $.identifier),
      ':',
      field('value', $.ideal_path),
    ),

    ideal_path: ($) => seq(
      $.identifier,
      repeat(seq('.', choice($.identifier, $.number))),
    ),

    _type_union: ($) => prec.left(seq(
      field('left', $._type_argument),
      field('operator', '|'),
      field('right', $._type_argument),
    )),

    _type_operand: ($) => choice(
      alias($._type_borrow, $.borrow_expression),
      alias($._type_form, $.form_expression),
      $.function_type,
      $._type_postfix,
    ),

    _type_borrow: ($) => seq(
      '&',
      optional(choice($.mutable_specifier, 'const', 'volatile')),
      field('value', $._type_operand),
    ),

    _type_form: ($) => prec(-1, seq(
      choice($.mutable_specifier, 'const'),
      field('type', $._type_operand),
    )),

    _type_postfix: ($) => choice(
      $.identifier,
      $.number,
      $.unit,
      alias($._type_parenthesized, $.parenthesized_expression),
      alias($._type_tuple, $.tuple_expression),
      alias($._type_call, $.call_expression),
      alias($._type_path, $.path_expression),
      alias($._type_generic, $.generic_expression),
    ),

    _type_parenthesized: ($) => seq('(', $._type_argument, ')'),

    _type_tuple: ($) => seq('(', $._type_argument, ',', sepTrailing($._type_argument, ','), ')'),

    _type_call: ($) => seq(
      field('function', $._type_postfix),
      field('arguments', alias($._type_call_arguments, $.arguments)),
    ),

    _type_call_arguments: ($) => seq(
      '(',
      sepTrailing(choice(
        $._type_argument,
        alias($._type_named_argument, $.named_argument),
        alias($._type_const_argument, $.const_argument),
      ), ','),
      ')',
    ),

    _type_const_argument: ($) => seq('const', field('value', $._type_argument)),

    _type_named_argument: ($) => seq(
      field('name', $.identifier),
      ':',
      optional($.ideal),
      field('value', $._type_argument),
    ),

    _type_path: ($) => seq(
      field('path', $._type_postfix),
      '::',
      field('name', $.identifier),
    ),

    _type_generic: ($) => seq(
      field('function', $._type_postfix),
      optional('::'),
      field('arguments', $.type_arguments),
    ),

    // ---------------------------------------------------------- statements

    block: ($) => seq(
      '{',
      repeat($._statement),
      optional(field('value', $._expression)),
      '}',
    ),

    _statement: ($) => choice(
      $.let_declaration,
      $.while_statement,
      $.for_statement,
      $.break_statement,
      $.continue_statement,
      $.return_statement,
      alias($._fact_statement, $.fact),
      $.update_statement,
      $.marker_statement,
      $.prop_declaration,
      $.assignment,
      $.compound_assignment,
      $.expression_statement,
      prec(PREC.statement, $.if_expression),
      prec(PREC.statement, $.match_expression),
      prec(PREC.statement, $.block),
      $.empty_statement,
    ),

    empty_statement: (_) => ';',

    // `@name;` names the point where it stands.
    marker_statement: ($) => seq('@', field('name', $.identifier), ';'),

    tuple_pattern: ($) => seq('(', sepTrailing($.identifier, ','), ')'),

    // `let (a, b) = pair;` takes a tuple apart; the names are not nested.
    // `let x: usize;` has no value until it is assigned.
    let_declaration: ($) => seq(
      'let',
      field('name', choice($.identifier, $.tuple_pattern)),
      choice(
        seq(':', field('type', $._expression)),
        seq(
          optional(seq(':', field('type', $._expression))),
          '=',
          field('value', $._expression),
        ),
      ),
      ';',
    ),

    while_statement: ($) => seq(
      'while',
      field('condition', $._bare_expression),
      field('body', $.block),
    ),

    // `for i in a..b` counts; `for x in e` calls `e.next()`.
    for_statement: ($) => seq(
      'for',
      field('name', $.identifier),
      'in',
      choice(
        seq(field('start', $._bare_expression), '..', field('end', $._bare_expression)),
        field('iterable', $._bare_expression),
      ),
      field('body', $.block),
    ),

    break_statement: (_) => seq('break', ';'),

    continue_statement: (_) => seq('continue', ';'),

    return_statement: ($) => seq('return', optional(field('value', $._expression)), ';'),

    _fact_statement: ($) => seq(
      'fact',
      field('name', $.identifier),
      '=',
      field('value', $._expression),
      optional($.trustme_clause),
      ';',
    ),

    update_statement: ($) => seq(
      optional($.atomic),
      'update',
      field('fact', $._bare_expression),
      optional(seq('with', field('promises', $.promise_list))),
      'by',
      field('body', $.block),
    ),

    promise_list: ($) => seq('{', repeat(seq($._expression, ';')), '}'),

    assignment: ($) => seq(
      field('left', $._expression),
      '=',
      field('right', $._expression),
      ';',
    ),

    compound_assignment: ($) => seq(
      field('left', $._expression),
      field('operator', choice(...COMPOUND)),
      field('right', $._expression),
      ';',
    ),

    expression_statement: ($) => seq($._expression, ';'),

    // --------------------------------------------------------- expressions

    ...expressions(false),
    ...expressions(true),

    // `Parser::expression`: `low..high` is a `std::iter::range::Range`, and inside
    // `x[...]` a slice. Never in a bare expression, and never chained.
    range: ($) => seq(
      field('start', $._formula),
      '..',
      field('end', $._formula),
    ),

    // `x[low..]`, only in a `modifies`.
    open_range: ($) => seq(field('start', $._formula), '..'),

    // `Parser::starts_literal`: a name, path or call followed by `{` and
    // then `}` or `field:`. Never in a bare expression.
    struct_expression: ($) => seq(
      field('type', $._postfix),
      field('body', $.field_initializer_list),
    ),

    field_initializer_list: ($) => seq('{', sepTrailing($.field_initializer, ','), '}'),

    field_initializer: ($) => seq(
      field('field', alias($.identifier, $.field_identifier)),
      ':',
      field('value', $._expression),
    ),

    arguments: ($) => seq('(', sepTrailing(choice($._expression, $.named_argument, $.const_argument), ','), ')'),

    // `owned(const T)`: the owner reads and frees the `T`, never writes it.
    // `shared(volatile T)`: holders on any thread, touched only through atomic steps.
    const_argument: ($) => seq(choice('const', 'volatile'), field('value', $._expression)),

    // `n: ideal len` passes an ideal expression by name.
    named_argument: ($) => seq(
      field('name', $.identifier),
      ':',
      optional($.ideal),
      field('value', $._expression),
    ),

    _primary: ($) => choice(
      $.number,
      $.char_literal,
      $.string,
      $.raw_string,
      $.boolean,
      $.unit,
      $.parenthesized_expression,
      $.tuple_expression,
      $.array_expression,
      $.repeat_expression,
      $.block,
      $.if_expression,
      $.match_expression,
      $.struct_type,
      $.make_type_expression,
      $.function_type,
      $.codeblock_type,
      $.forall_expression,
      $.identifier,
      // `type` is also the name of a builtin type, and `ideal` not followed
      // by `fn` is a plain name.
      alias('type', $.identifier),
      prec(-2, alias('ideal', $.identifier)),
      prec(-2, alias('pattern', $.identifier)),
      // `Parser::statement`: `fact` and `update` start a statement only
      // when a name follows them.
      prec(1, alias('fact', $.identifier)),
      prec(1, alias('update', $.identifier)),
      prec(1, alias('atomic', $.identifier)),
    ),

    // `fn(&T, u8) -> R`: the type of a function, its parameters unnamed; `ideal fn(..)` is
    // that of one that runs in the compiler.
    function_type: ($) => choice(
      prec.right(functionType($)),
      prec.dynamic(1, prec.right(seq($.ideal, functionType($)))),
    ),

    // `codeblock(a: A) -> V`: the kind of a parameter that takes a block of code with a hole
    // for each name, and of the code an ideal fn gives.
    codeblock_type: ($) => prec.right(seq(
      'codeblock',
      field('holes', $.parameters),
      optional(seq('->', field('result', choice($.inferred_type, $._type_postfix)))),
    )),

    // `Parser::holed`: `(woke, late) { .. }`, a block that names its inputs, given where a
    // `codeblock` with holes is taken.
    holed_block: ($) => prec.dynamic(2, seq(
      field('inputs', $.block_inputs),
      field('body', $.block),
    )),

    // `codeblock { .. }`: code an ideal fn writes to give, not to run.
    written_code: ($) => prec.dynamic(2, seq('codeblock', field('body', $.block))),

    block_inputs: ($) => seq('(', field('name', $.identifier), repeat(seq(',', field('name', $.identifier))), optional(','), ')'),

    parenthesized_expression: ($) => seq('(', $._expression, ')'),

    // `(a, b)` and `(A, B)`; `(a,)` has one member, as in `Parser::tuple`.
    tuple_expression: ($) => seq('(', $._expression, ',', sepTrailing($._expression, ','), ')'),

    unit: (_) => seq('(', ')'),

    array_expression: ($) => seq('[', sepTrailing($._expression, ','), ']'),

    repeat_expression: ($) => seq(
      '[',
      field('value', $._expression),
      ';',
      field('count', $._expression),
      ']',
    ),

    if_expression: ($) => seq(
      'if',
      field('condition', $._bare_expression),
      field('consequence', $.block),
      optional(field('alternative', $.else_clause)),
    ),

    else_clause: ($) => seq('else', choice($.block, $.if_expression)),

    // `Parser::matched`: one arm per variant, `_` last for the rest. An arm
    // that ends in a block needs no comma.
    match_expression: ($) => seq(
      'match',
      field('value', $._bare_expression),
      field('body', $.match_block),
    ),

    match_block: ($) => seq('{', repeat($.match_arm), '}'),

    match_arm: ($) => seq(
      field('variant', $.identifier),
      optional(seq('(', field('payload', $.identifier), ')')),
      '=>',
      field('value', $._expression),
      optional(','),
    ),

    // Like `Parser::body`, a `where` or `impl` after the fields always
    // belongs to the struct.
    struct_type: ($) => prec.right(seq(
      'struct',
      field('fields', $.field_declaration_list),
      optional(seq('where', field('facts', $.fact_list))),
      optional(seq('impl', field('members', $.member_list))),
      repeat($.trait_claim),
    )),

    // `} impl Clone { ... }`: the struct an `ideal fn` returns claims a trait.
    trait_claim: ($) => seq(
      'impl',
      optional('!'),
      field('trait', $.identifier),
      optional(field('trait_arguments', $.type_arguments)),
      field('body', $.member_list),
    ),

    // A struct whose `where` is the declaration's: `} where A::Out == B::Out;`.
    _plain_struct_type: ($) => seq('struct', field('fields', $.field_declaration_list)),

    field_declaration_list: ($) => seq('{', repeat($.field_declaration), '}'),

    // `ideal exact: Integer;` is a field only propositions read.
    field_declaration: ($) => seq(
      optional($.ideal),
      field('name', choice(alias($.identifier, $.field_identifier), alias('ideal', $.field_identifier))),
      ':',
      field('type', $._expression),
      ';',
    ),

    fact_list: ($) => seq('{', repeat($.fact), '}'),

    fact: ($) => seq(
      'fact',
      field('name', $.identifier),
      '=',
      field('value', $._expression),
      ';',
    ),

    make_type_expression: ($) => prec.right(seq(
      field('function', alias('make_type', $.identifier)),
      field('arguments', $.arguments),
      optional(seq('impl', field('members', $.member_list))),
      repeat($.trait_claim),
    )),

    forall_expression: ($) => seq(
      choice('forall', 'exists'),
      '(',
      field('name', $.identifier),
      ':',
      field('type', $._expression),
      ')',
      optional(seq('where', field('guard', $._bare_expression))),
      field('body', $.block),
    ),

    // ------------------------------------------------------------- tokens

    boolean: (_) => choice('true', 'false'),

    // `0x1F`, `0b1010`, `1_000`: a digit, then letters, digits and `_`.
    number: (_) => /[0-9][0-9A-Za-z_]*(\.[0-9][0-9_]*)?/,

    // After a `.` digits name a tuple's member, so `pair.0.1` is two fields.
    _tuple_index: (_) => /[0-9]+/,

    char_literal: (_) => token(seq("'", choice(/[^\\']/, /\\./), "'")),

    // `"text {expression} more"`; `\{` writes a brace. Between `"""` a lone `"` or
    // `""` is text, and the string ends at the first `"""`.
    string: ($) => choice(
      seq(
        '"',
        repeat(choice(
          $.string_content,
          $.escape_sequence,
          $.interpolation,
        )),
        token.immediate('"'),
      ),
      seq(
        '"""',
        repeat(choice(
          alias($._block_content, $.string_content),
          $.escape_sequence,
          $.interpolation,
        )),
        token.immediate(prec(1, '"""')),
      ),
    ),

    string_content: (_) => token.immediate(prec(1, /[^"\\{]+/)),

    _block_content: (_) => token.immediate(prec(1, choice(/[^"\\{]+/, '"', '""'))),

    // `` `text` `` and ```` ```text``` ````: every byte is text up to the closing
    // backticks, and only three close what three opened.
    raw_string: (_) => token(choice(
      seq('```', repeat(choice(/[^`]/, /`[^`]/, /``[^`]/)), '```'),
      seq('`', /[^`]*/, '`'),
    )),

    escape_sequence: (_) => token.immediate(/\\./),

    interpolation: ($) => seq(token.immediate('{'), $._expression, '}'),

    identifier: (_) => /[A-Za-z_][A-Za-z0-9_]*/,

    doc_comment: (_) => token(seq('///', /[^\n]*/)),
  },
});

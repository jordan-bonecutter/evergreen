// Evergreen highlighting by tokens, after editor/tree-sitter-evergreen/queries/evergreen/highlights.scm:
// the same keyword groups and the same spelling rules for types and constants, without a parser.
const groups = {
  keyword: ['use', 'type', 'struct', 'impl', 'trait', 'pattern', 'const', 'let', 'volatile', 'fn', 'method',
    'ideal', 'mut', 'derive', 'if', 'else', 'match', 'while', 'for', 'in', 'break', 'continue', 'return', 'as', 'is'],
  contract: ['where', 'ensures', 'modifies', 'fact', 'prop', 'forall', 'exists', 'update', 'atomic', 'with', 'by', 'trustme'],
  builtin: ['Integer', 'Boolean', 'Byte', 'never', 'u8', 'u16', 'u32', 'u64', 'usize', 'i8', 'i16', 'i32', 'i64',
    'isize', 'f32', 'f64', 'bool', 'str', 'Self', 'self', 'result', 'true', 'false'],
};
const classOf = new Map(Object.entries(groups).flatMap(([name, words]) => words.map(word => [word, name])));

const token = /(\/\/\/[^\n]*)|("(?:[^"\\\n]|\\.)*"?)|('(?:[^'\\\n]|\\.)')|(\b0x[0-9A-Fa-f_]+\b|\b\d[\d_]*(?:\.\d+)?\b)|([A-Za-z_][A-Za-z0-9_]*)|(@[A-Za-z_]\w*)|([{}()[\];,.:<>=+\-*\/%&|^!?@]+)/g;

const escape = text => text.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

function wordClass(word) {
  if (classOf.has(word)) return classOf.get(word);
  if (/^[A-Z][A-Z0-9_]+$/.test(word)) return 'number';
  if (/^[A-Z]/.test(word)) return 'type';
  return '';
}

// `source` as HTML spans. `marks` are [start, end, className] ranges, wrapped over the tokens.
export function highlight(source, marks = []) {
  const pieces = [];
  let last = 0;
  for (const match of source.matchAll(token)) {
    if (match.index > last) pieces.push([last, match.index, '']);
    const [text, doc, string, char, number, word, marker] = match;
    const kind = doc ? 'comment' : string || char ? 'string' : number ? 'number'
      : word ? wordClass(word) : marker ? 'contract' : 'punct';
    pieces.push([match.index, match.index + text.length, kind]);
    last = match.index + text.length;
  }
  if (last < source.length) pieces.push([last, source.length, '']);
  const cuts = new Set([0, source.length, ...marks.flatMap(([start, end]) => [start, end])]);
  let html = '';
  for (const [start, end, kind] of pieces) {
    const edges = [start, ...[...cuts].filter(cut => cut > start && cut < end).sort((a, b) => a - b), end];
    for (let i = 0; i + 1 < edges.length; i++) {
      const text = escape(source.slice(edges[i], edges[i + 1]));
      const marked = marks.filter(([from, to]) => from <= edges[i] && edges[i + 1] <= to).map(mark => mark[2]);
      const classes = [kind, ...marked].filter(Boolean).join(' ');
      html += classes ? `<span class="${classes}">${text}</span>` : text;
    }
  }
  return html;
}

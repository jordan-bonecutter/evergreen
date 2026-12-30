import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { Client, position, uri } from './client.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, '../..');
const server = resolve(process.argv[2] ?? `${root}/build/evergreen-lsp`);
const survey = process.argv.includes('--survey');
const main = `${here}/methods/main.evg`;
const text = readFileSync(main, 'utf8');
const failures = [];
const timings = [];

const cases = [
  { name: 'generic Result receiver lists map_error with its instance signature', after: '\tlet length = outcome', typed: '\toutcome.', want: ['map_error', 'map', 'or', 'to_option'], detail: ['map_error', /CallOnce<str, G>>\(f: F\) -> Result<usize, G>/] },
  { name: 'plain struct value: its methods and fields, no globals, no constructors', after: '\tcounter.bump(2);', typed: '\tcounter.', want: ['bump', 'shown', 'total'], unwanted: ['new', 'halve', 'made', 'main', 'let', 'Counter'] },
  { name: '&T receiver', after: '\tchanged.bump(1);', typed: '\tseen.', want: ['bump', 'shown', 'total'], unwanted: ['look'] },
  { name: 'a parameter typed from a use below the cursor', after: '\tchanged.bump(1);', before: true, typed: '\tchanged.', want: ['bump', 'shown'] },
  { name: '&mut T receiver', after: '\tchanged.bump(1);', typed: '\tchanged.', want: ['bump', 'shown', 'total'], unwanted: ['look'] },
  { name: 'Vec<T> receiver lists push, len and try_index', after: '\tcounters.push(Counter::new());', typed: '\tcounters.', want: ['push', 'len', 'try_index', 'pop'], detail: ['push', /push\(value: Counter\)|push\(\w+: Counter\)/] },
  { name: 'element of a Vec<T> through try_index().or_panic()', after: '\tcounters.push(Counter::new());', typed: '\tcounters.try_index(0).or_panic().', want: ['bump', 'shown'] },
  { name: 'an iterator of a Vec<T> lists its combinators', after: '\tlet busy = counters', typed: '\tcounters.iter().', want: ['filter', 'map', 'count'] },
  { name: 'a combinator holding a lambda lists the combinators again', after: '\tlet busy = counters', typed: '\tcounters.iter().filter(fn(counter: &const Counter) -> bool { counter.total > 0 }).', want: ['map', 'count'] },
  { name: 'Option receiver from try_index', after: '\tcounters.push(Counter::new());', typed: '\tcounters.try_index(0).', want: ['or_panic', 'map'] },
  { name: 'trait-bound parameter M: Clone lists clone', after: '\titem.clone()', before: true, typed: '\titem.', want: ['clone'] },
  { name: 'derive(Clone, Eq) writes clone and eq', after: '\tlet point = Point', typed: '\tpoint.', want: ['clone', 'eq', 'x', 'y'] },
  { name: 'inferred let from a call', after: '\tother.bump(1);', typed: '\tother.', want: ['bump', 'shown'] },
  { name: 'call result directly', after: '\tother.bump(1);', typed: '\thalve(3).', want: ['map_error'] },
  { name: 'field chain a.b.c.', after: '\touter.inner.counter.bump(1);', typed: '\touter.inner.counter.', want: ['bump', 'shown', 'total'] },
  { name: 'field chain middle a.b.', after: '\touter.inner.counter.bump(1);', typed: '\touter.inner.', want: ['counter'], unwanted: ['bump'] },
  { name: 'after ? the Ok value', after: '\tlet counter = found(number)?;', typed: '\tcounter.', want: ['bump', 'shown'] },
  { name: 'directly after ?', after: '\tlet counter = found(number)?;', typed: '\tfound(number)?.', want: ['bump', 'shown'], unwanted: ['map_error'] },
  { name: 'std::time value', after: '\tlet spent: Nanoseconds', typed: '\tstart.', want: ['elapsed', 'add', 'sub'] },
  { name: 'self inside a method', after: '\t\tself.total += by;', typed: '\t\tself.', want: ['bump', 'shown', 'total'] },
  { name: 'self field chain inside a method', after: '\t\tself.total += by;', typed: '\t\tself.total.', want: ['add', 'eq'] },
  { name: 'an iterator lists the combinators bounded by `where Self::Item: Copy`', after: '\tlet idle = numbers.iter().count();', typed: '\tnumbers.iter().', want: ['filter', 'find', 'max_by', 'min_by', 'map', 'count'] },
  { name: 'mid-identifier narrows to the prefix', after: '\tlet length = outcome', typed: '\toutcome.ma', want: ['map', 'map_error'], only: true },
  { name: 'mid-identifier on a struct', after: '\tcounter.bump(2);', typed: '\tcounter.bu', want: ['bump'], only: true },
];

function edited(c) {
  const lines = text.split('\n');
  const index = lines.findIndex((line) => line.startsWith(c.after));
  if (index < 0) throw new Error(`no line ${c.after}`);
  lines.splice(c.before ? index : index + 1, 0, c.typed);
  const buffer = lines.join('\n');
  const p = position(buffer, `${c.typed}\n`, c.typed.length);
  return { buffer, p };
}

const client = new Client(server, root);
await client.initialize();
const done = client.checked();
client.open(main, text);
const verdict = await done;
if (verdict !== 'verified') throw new Error(`the methods program did not verify: ${verdict}`);

for (const c of cases) {
  const { buffer, p } = edited(c);
  client.change(main, buffer);
  const start = performance.now();
  let labels = [];
  try {
    const completion = await client.at('textDocument/completion', main, p.line, p.character);
    timings.push(performance.now() - start);
    labels = completion.items.map((item) => item.label);
    for (const name of c.want) assert.ok(labels.includes(name), `missing ${name}`);
    for (const name of c.unwanted ?? []) assert.ok(!labels.includes(name), `offers ${name}`);
    if (c.only) assert.deepEqual([...labels].sort(), [...c.want].sort());
    if (c.detail) {
      const item = completion.items.find((i) => i.label === c.detail[0]);
      assert.match(item.detail, c.detail[1]);
    }
    const methods = completion.items.filter((item) => item.kind === 2 || item.kind === 5).length;
    assert.equal(methods, completion.items.length, 'a dot offers only members');
    console.log(`ok ${c.name}`);
  } catch (error) {
    failures.push(c.name);
    console.log(`FAIL ${c.name}: ${error.message} (${labels.length} items: ${labels.slice(0, 12).join(' ')})`);
  }
}

async function completed(typed) {
  const lines = text.split('\n');
  const index = lines.findIndex((line) => line.startsWith('\tlet bytes'));
  lines.splice(index + 1, 0, typed);
  const buffer = lines.join('\n');
  client.change(main, buffer);
  const p = position(buffer, `${typed}\n`, typed.length);
  const start = performance.now();
  const completion = await client.at('textDocument/completion', main, p.line, p.character);
  timings.push(performance.now() - start);
  return completion;
}

const imports = [
  ['type position offers a std type and adds its use line in order', async () => {
    const completion = await completed('\tlet table: HashM');
    const item = completion.items.find((i) => i.label === 'HashMap');
    assert.ok(item, completion.items.map((i) => i.label).join(' '));
    assert.deepEqual(item.additionalTextEdits, [{ range: { start: { line: 3, character: 0 }, end: { line: 3, character: 0 } }, newText: 'use std::collections::map::HashMap;\n' }]);
  }],
  ['expression position offers a std type, its use line placed among the others', async () => {
    const completion = await completed('\tlet when = Zone');
    const item = completion.items.find((i) => i.label === 'Zoned');
    assert.ok(item, completion.items.map((i) => i.label).join(' '));
    assert.deepEqual(item.additionalTextEdits, [{ range: { start: { line: 6, character: 0 }, end: { line: 6, character: 0 } }, newText: 'use std::time::zoned::Zoned;\n' }]);
  }],
  ['an imported type comes first and adds nothing', async () => {
    const completion = await completed('\tlet when: Insta');
    const item = completion.items.find((i) => i.label === 'Instant');
    assert.ok(item && !item.additionalTextEdits, JSON.stringify(item));
    const imported = completion.items.filter((i) => !i.additionalTextEdits).map((i) => i.sortText);
    const offered = completion.items.filter((i) => i.additionalTextEdits).map((i) => i.sortText);
    for (const sort of offered) assert.ok(imported.every((s) => s < sort), `${imported} / ${offered}`);
  }],
  ['two std types of one name are both offered, each with its own use line', async () => {
    const completion = await completed('\tlet part: Ban');
    const edits = completion.items.filter((i) => i.label === 'Band').map((i) => i.additionalTextEdits[0].newText).sort();
    assert.deepEqual(edits, ['use std::jpeg::band::Band;\n', 'use std::ui::native::band::Band;\n']);
  }],
  ['one letter offers nothing from std and asks again', async () => {
    const completion = await completed('\tlet table: H');
    assert.ok(!completion.items.some((i) => i.additionalTextEdits), completion.items.map((i) => i.label).join(' '));
    assert.equal(completion.isIncomplete, true);
  }],
];
for (const [name, body] of imports) {
  try {
    await body();
    console.log(`ok ${name}`);
  } catch (error) {
    failures.push(name);
    console.log(`FAIL ${name}: ${error.message}`);
  }
}

const definitions = [
  { name: 'gd on a generic type at a use site lands on its declaration', needle: 'Vec<Counter>::new', offset: 1, file: 'std/collections/vec.evg', line: 'type Vec<' },
  { name: 'gd on a generic type in a signature', needle: '-> Result<usize, str> {\n\tif number', offset: 4, file: 'std/result.evg', line: 'type Result<' },
  { name: 'gd on a type argument', needle: 'Vec<Counter>::new', offset: 5, file: 'editor/test/methods/main.evg', line: 'type Counter' },
  { name: 'gd on a bound lands on the trait', needle: 'M: Clone', offset: 4, file: 'std/ops/clone.evg', line: 'trait Clone' },
  { name: 'gd on a type parameter lands on the parameter', needle: '&M) -> M', offset: 7, file: 'editor/test/methods/main.evg', line: 'fn twice<M', column: 9 },
  { name: 'gd on a method of a generic receiver', needle: 'outcome.map_error', offset: 9, file: 'std/result.evg', line: '\tmethod map_error' },
  { name: 'gd on a type an ideal fn makes', needle: 'spent: Nanoseconds', offset: 8, file: 'std/time/duration.evg', line: 'type Nanoseconds' },
  { name: 'gd on a field goes to its own type: left', needle: 'left.size', offset: 6, file: 'editor/test/methods/main.evg', line: '\tsize: usize;', occurrence: 0 },
  { name: 'gd on a field goes to its own type: right', needle: 'right.size', offset: 7, file: 'editor/test/methods/main.evg', line: '\tsize: usize;', occurrence: 1 },
  { name: 'gd on a method goes to its own impl: left', needle: 'left.grow', offset: 6, file: 'editor/test/methods/main.evg', line: '\tmethod& grow', occurrence: 0 },
  { name: 'gd on a method goes to its own impl: right', needle: 'right.grow', offset: 7, file: 'editor/test/methods/main.evg', line: '\tmethod& grow', occurrence: 1 },
  { name: 'gd on print', needle: 'print("', offset: 1, file: 'std/io/io.evg', line: 'fn print<' },
  { name: 'gd on size_of lands in core/builtin/builtin.evg', needle: 'size_of(Counter)', offset: 1, file: 'core/builtin/builtin.evg', line: 'ideal fn size_of' },
  { name: 'gd on address lands in core/builtin/builtin.evg', needle: 'address(&counter)', offset: 1, file: 'core/builtin/builtin.evg', line: 'ideal fn address' },
  { name: 'gd on select lands on the ideal fn, not on what it expands to', needle: 'select(&mut clock)', offset: 1, file: 'std/async/select.evg', line: 'ideal fn select' },
  { name: 'gd in an arm lands on the name the arm gives', needle: 'woke.elapsed()', offset: 1, file: 'editor/test/methods/main.evg', line: '\t\twoke = sleep' },
  { name: 'gd on a method called in an arm', needle: 'woke.elapsed()', offset: 6, file: 'std/time/instant.evg', line: '\tmethod& elapsed' },
  { name: 'gd on panic', needle: 'panic("nowhere")', offset: 1, file: 'std/io/io.evg', line: 'fn panic<' },
];

function lineOf(file, line, occurrence = 0) {
  const lines = readFileSync(`${root}/${file}`, 'utf8').split('\n');
  let seen = -1;
  for (let i = 0; i < lines.length; i++) {
    if (lines[i].startsWith(line) && ++seen === occurrence) return i;
  }
  throw new Error(`no ${line} in ${file}`);
}

client.change(main, text);
for (const c of definitions) {
  const p = position(text, c.needle, c.offset);
  try {
    const start = performance.now();
    const found = await client.at('textDocument/definition', main, p.line, p.character);
    timings.push(performance.now() - start);
    assert.ok(found && found.length === 1, `found ${JSON.stringify(found)}`);
    assert.equal(found[0].uri, uri(`${root}/${c.file}`), JSON.stringify(found));
    assert.equal(found[0].range.start.line, lineOf(c.file, c.line, c.occurrence), JSON.stringify(found));
    if (c.column !== undefined) assert.equal(found[0].range.start.character, c.column);
    console.log(`ok ${c.name}`);
  } catch (error) {
    failures.push(c.name);
    console.log(`FAIL ${c.name}: ${error.message}`);
  }
}

async function unresolved(name, typed, needle, offset) {
  const lines = text.split('\n');
  const index = lines.findIndex((line) => line.startsWith('\tlet bytes'));
  lines.splice(index + 1, 0, typed);
  const buffer = lines.join('\n');
  client.change(main, buffer);
  const p = position(buffer, needle, offset);
  try {
    const found = await client.at('textDocument/definition', main, p.line, p.character);
    assert.ok(!found || found.length === 0, JSON.stringify(found));
    console.log(`ok ${name}`);
  } catch (error) {
    failures.push(name);
    console.log(`FAIL ${name}: ${error.message}`);
  }
  client.change(main, text);
}
await unresolved('gd on a member of an unknown receiver finds nothing, not a namesake', '\tlet z = nothing.total;', 'nothing.total', 9);
await unresolved('gd on a member the receiver lacks finds nothing', '\tlet z = left.total;', 'left.total', 6);

for (const [needle, offset, wanted] of [['size_of(Counter)', 1, /The bytes a value of `T` takes/], ['print("', 1, /Writes `text` to standard output/], ['address(&counter)', 1, /Where the reference/], ['panic("nowhere")', 1, /exits with status 1/]]) {
  const name = `hover on ${needle.split('(')[0]} shows its doc comment`;
  try {
    const p = position(text, needle, offset);
    const hover = await client.at('textDocument/hover', main, p.line, p.character);
    assert.match(hover.contents.value, wanted);
    console.log(`ok ${name}`);
  } catch (error) {
    failures.push(name);
    console.log(`FAIL ${name}: ${error.message}`);
  }
}

const slowest = Math.max(...timings);
const mean = timings.reduce((a, b) => a + b, 0) / timings.length;
console.log(`completion and definition: mean ${mean.toFixed(1)} ms, slowest ${slowest.toFixed(1)} ms over ${timings.length}`);
if (slowest > 150) failures.push(`completion took ${slowest.toFixed(0)} ms`);
client.change(main, text);
await client.shutdown();
if (failures.length) {
  console.log(`${failures.length} resolution checks failed: ${failures.join(', ')}`);
  process.exit(survey ? 0 : 1);
}
console.log('resolution checks pass');

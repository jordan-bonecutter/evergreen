import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { Client, position } from './client.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, '../..');
const server = resolve(process.argv[2] ?? `${root}/build/evergreen-lsp`);
const survey = process.argv.includes('--survey');
const main = `${here}/methods/main.evg`;
const text = readFileSync(main, 'utf8');
const failures = [];
const timings = [];

const cases = [
  { name: 'generic Result receiver lists map_error with its instance signature', after: '\tlet length = outcome', typed: '\toutcome.', want: ['map_error', 'map', 'unwrap', 'or', 'to_option'], detail: ['map_error', /CallOnce<str, G>>\(f: F\) -> Result<usize, G>/] },
  { name: 'plain struct value: its methods and fields, no globals, no constructors', after: '\tcounter.bump(2);', typed: '\tcounter.', want: ['bump', 'shown', 'total'], unwanted: ['new', 'halve', 'made', 'main', 'let', 'Counter'] },
  { name: '&T receiver', after: '\tchanged.bump(1);', typed: '\tseen.', want: ['bump', 'shown', 'total'], unwanted: ['look'] },
  { name: '&mut T receiver', after: '\tchanged.bump(1);', typed: '\tchanged.', want: ['bump', 'shown', 'total'], unwanted: ['look'] },
  { name: 'Vec<T> receiver lists push, len and try_index', after: '\tcounters.push(Counter::new());', typed: '\tcounters.', want: ['push', 'len', 'try_index', 'pop'], detail: ['push', /push\(value: Counter\)|push\(\w+: Counter\)/] },
  { name: 'element of a Vec<T> through try_index().unwrap()', after: '\tcounters.push(Counter::new());', typed: '\tcounters.try_index(0).unwrap().', want: ['bump', 'shown'] },
  { name: 'Option receiver from try_index', after: '\tcounters.push(Counter::new());', typed: '\tcounters.try_index(0).', want: ['unwrap', 'is_some', 'map'] },
  { name: 'trait-bound parameter M: Clone lists clone', after: '\titem.clone()', before: true, typed: '\titem.', want: ['clone'] },
  { name: 'derive(Clone, Eq) writes clone and eq', after: '\tlet point = Point', typed: '\tpoint.', want: ['clone', 'eq', 'x', 'y'] },
  { name: 'inferred let from a call', after: '\tother.bump(1);', typed: '\tother.', want: ['bump', 'shown'] },
  { name: 'call result directly', after: '\tother.bump(1);', typed: '\thalve(3).', want: ['map_error', 'unwrap'] },
  { name: 'field chain a.b.c.', after: '\touter.inner.counter.bump(1);', typed: '\touter.inner.counter.', want: ['bump', 'shown', 'total'] },
  { name: 'field chain middle a.b.', after: '\touter.inner.counter.bump(1);', typed: '\touter.inner.', want: ['counter'], unwanted: ['bump'] },
  { name: 'after ? the Ok value', after: '\tlet counter = found(number)?;', typed: '\tcounter.', want: ['bump', 'shown'] },
  { name: 'directly after ?', after: '\tlet counter = found(number)?;', typed: '\tfound(number)?.', want: ['bump', 'shown'], unwanted: ['map_error'] },
  { name: 'std::time value', after: '\tlet spent = start.elapsed();', typed: '\tstart.', want: ['elapsed', 'add', 'sub'] },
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

const slowest = Math.max(...timings);
const mean = timings.reduce((a, b) => a + b, 0) / timings.length;
console.log(`completion after a dot: mean ${mean.toFixed(1)} ms, slowest ${slowest.toFixed(1)} ms over ${timings.length}`);
if (slowest > 250) failures.push(`completion took ${slowest.toFixed(0)} ms`);
client.change(main, text);
await client.shutdown();
if (failures.length) {
  console.log(`${failures.length} completion checks failed: ${failures.join(', ')}`);
  process.exit(survey ? 0 : 1);
}
console.log('completion checks pass');

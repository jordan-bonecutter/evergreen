import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { examples } from '../public/examples.js';
import { lessons, meetsGoal } from '../public/lessons.js';
import { runProgram, MAX_OUTPUT } from '../public/runtime.js';

const compiler = await WebAssembly.compile(await readFile(new URL('../dist/evergreen-compiler.wasm', import.meta.url)));

async function compile(source) {
  const { exports } = await WebAssembly.instantiate(compiler, {});
  const bytes = new TextEncoder().encode(source);
  const pointer = exports.evg_source_resize(bytes.length);
  assert.notEqual(pointer, 0);
  new Uint8Array(exports.memory.buffer, pointer, bytes.length).set(bytes);
  exports.evg_compile();
  const metadata = JSON.parse(new TextDecoder().decode(new Uint8Array(exports.memory.buffer, exports.evg_metadata_ptr(), exports.evg_metadata_len())));
  const module = new Uint8Array(exports.memory.buffer, exports.evg_module_ptr(), exports.evg_module_len()).slice();
  return { metadata, module };
}

async function execute(source) {
  const { metadata, module } = await compile(source);
  assert.equal(metadata.ok, true, JSON.stringify(metadata));
  assert.equal(WebAssembly.validate(module), true);
  return { ...await runProgram(module, metadata.resultKind), metadata };
}

test('the three core idea snippets verify and compile as displayed', async () => {
  const html = await readFile(new URL('../public/index.html', import.meta.url), 'utf8');
  const snippets = [...html.matchAll(/<code data-example="([^"]+)">([\s\S]*?)<\/code>/g)];
  assert.equal(snippets.length, 3);
  for (const [, name, encoded] of snippets) {
    const code = encoded.replaceAll('&gt;', '>').replaceAll('&lt;', '<').replaceAll('&amp;', '&');
    const source = name === 'contracts' ? `${code} fn main() {}` : `fn main() {${code}}`;
    const { metadata } = await compile(source);
    assert.equal(metadata.ok, true, `${name}: ${JSON.stringify(metadata)}`);
  }
});

test('the playground examples use the real compiler', async () => {
  const hello = await execute(examples.hello);
  assert.equal(hello.output, 'Hello, Evergreen!\n');
  assert.equal(hello.result, '()');
  assert.equal((await execute(examples.nonzero)).result, '0');
  assert.equal((await compile(examples.nonzero.replace('new(10)', 'new(0)'))).metadata.ok, false);
  assert.equal((await compile(examples.error)).metadata.ok, false);
  assert.equal((await execute(examples.error.replace('increment(usize::MAX)', 'increment(41)'))).result, '42');
  assert.equal((await execute(examples.vec)).result, '42');
  assert.equal((await execute(examples.result)).result, '42');
  assert.equal((await execute(examples.result.replace('halve(84)', 'halve(7)'))).output, 'odd input\n');
});

test('browser diagnostics name the source and the failed obligation', async () => {
  const { metadata, module } = await compile(examples.error);
  assert.equal(metadata.ok, false);
  assert.equal(metadata.stage, 'verify');
  assert.equal(module.length, 0);
  assert.match(metadata.error, /error: cannot prove precondition of `increment`/);
  assert.match(metadata.error, /--> main\.evg:\d+:\d+/);
  assert.match(metadata.error, /increment\(usize::MAX\)/);
  assert.match(metadata.error, /\^+/);
  assert.doesNotMatch(metadata.error, /\u001b\[/);
});

test('the Wasm ABI preserves unsigned 64-bit, signed, Boolean, unit, and UTF-8 output', async () => {
  for (const [source, expected] of [
    ['fn main() -> usize {usize::MAX}', '18446744073709551615'],
    ['fn main() -> isize {isize::MIN}', '-9223372036854775808'],
    ['fn main() -> bool {let n: usize = usize::MAX; n > 42}', 'true'],
    ['fn main() -> bool {let n: isize = -42; n < 0}', 'true'],
    ['fn main() {}', '()'],
    ['fn main() -> i8 {let x: i8 = -17; let p = &x; *p}', '-17'],
    ['fn main() -> u8 {let x: u8 = 250; x}', '250'],
  ]) assert.equal((await execute(source)).result, expected, source);
  const { output } = await execute('use std::io::print; fn main() {print("λ🌲\\n"); print("");}');
  assert.equal(output, 'λ🌲\n');
});

test('allocation, strings, and results run in the browser', async () => {
  const source = `use std::io::print;
use std::string::String;
fn main() -> usize {
    let s = String::new();
    s.push_str("answer = ");
    s.push_usize(42);
    s.push_ascii(10);
    print(s.as_str());
    s.len()
}`;
  const run = await execute(source);
  assert.equal(run.output, 'answer = 42\n');
  assert.equal(run.result, '12');
  assert.equal(run.metadata.assumptions.every(a => a.goal.startsWith('external contract for std::')), true);
});

test('console output is capped and the program is stopped', async () => {
  const verbose = await compile(`use std::io::print; fn main() {while true {print("${'x'.repeat(1000)}");}}`);
  assert.equal(verbose.metadata.ok, true, JSON.stringify(verbose.metadata));
  await assert.rejects(runProgram(verbose.module), error => {
    assert.equal(error.output.length, MAX_OUTPUT);
    assert.match(error.message, /100 KB/);
    return true;
  });
});

test('Learn solutions and worked examples complete their goals; unfinished exercises do not', async () => {
  for (const lesson of lessons) {
    const solution = await execute(lesson.solution);
    assert.equal(meetsGoal(lesson, {ok: true, ...solution.metadata, ...solution}), true, `${lesson.id}: ${JSON.stringify(solution)}`);
    const starter = await compile(lesson.starter);
    if (starter.metadata.ok) {
      const run = await runProgram(starter.module, starter.metadata.resultKind);
      assert.equal(meetsGoal(lesson, {...starter.metadata, ...run}), lesson.demonstration === true, lesson.id);
    } else {
      assert.equal(starter.metadata.stage, 'verify', lesson.id);
      assert.equal(starter.module.length, 0, lesson.id);
    }
  }
});

test('the decrement lesson rejects an underflow-permitting contract', async () => {
  const lesson = lessons.find(lesson => lesson.id === 'proof-challenge');
  for (const source of [lesson.starter, lesson.solution.replace('n > 0', 'n >= 0')]) {
    const {metadata, module} = await compile(source);
    assert.equal(metadata.ok, false, source);
    assert.equal(metadata.stage, 'verify');
    assert.equal(module.length, 0);
  }
  assert.equal(meetsGoal(lesson, {ok: true, output: '', result: '42', assumptions: [{goal: 'unchecked proof'}]}), false);
});

test('NonZero.add needs a bound that preserves the invariant for all callers', async () => {
  const lesson = lessons.find(lesson => lesson.id === 'nonzero-add');
  const starter = await compile(lesson.starter);
  assert.equal(starter.metadata.ok, false);
  assert.match(starter.metadata.error, /invariant/);
  for (const source of [
    lesson.solution.replace('integer::from(self) + integer::from(other) <= integer::from(usize::MAX)', 'true'),
    lesson.solution.replace('NonZero(10)', 'NonZero(usize::MAX)'),
  ]) assert.equal((await compile(source)).metadata.ok, false, source);
  assert.equal((await execute(lesson.solution)).result, '42');
});

test('the loop capstone needs its invariant', async () => {
  const lesson = lessons.find(lesson => lesson.id === 'loop-forall');
  for (const source of [lesson.starter, lesson.solution.replace('fact bounded = count <= 42;', 'fact bounded = true;')]) {
    const {metadata, module} = await compile(source);
    assert.equal(metadata.ok, false, source);
    assert.equal(module.length, 0);
  }
  assert.equal((await execute(lesson.solution)).result, '42');
});

test('the overflow lesson distinguishes an ideal sum from an unspecified machine result', async () => {
  const lesson = lessons.find(lesson => lesson.id === 'overflow');
  const starter = await compile(lesson.starter);
  assert.equal(starter.metadata.ok, false);
  assert.match(starter.metadata.error, /fits/);
  const withoutBound = lesson.starter.replace('    fact fits = exact_sum <= integer::from(u8::MAX);\n', '');
  const mismatch = await compile(withoutBound);
  assert.equal(mismatch.metadata.ok, false);
  assert.match(mismatch.metadata.error, /agrees/);
  const idealSum = lesson.starter
    .replace('    fact fits = exact_sum <= integer::from(u8::MAX);', '    fact mathematical = exact_sum == 260;')
    .replace('    fact agrees = integer::from(machine_sum) == exact_sum;', '');
  assert.equal((await compile(idealSum)).metadata.ok, true);
});

test('overflow is allowed and its stored result can satisfy a precondition after a runtime check', async () => {
  const lesson = lessons.find(lesson => lesson.id === 'observed-overflow');
  const starter = await compile(lesson.starter);
  assert.equal(starter.metadata.ok, false);
  assert.match(starter.metadata.error, /precondition of `accept_small`/);
  const run = await execute(lesson.solution);
  assert.equal(run.result, '42');
  assert.equal(lesson.expected.outputs.includes(run.output), true);
});

test('the frame lessons fail for the stated reason', async () => {
  for (const [id, pattern] of [['frames', /cannot prove fact/], ['modifies', /`modifies` does not declare/], ['borrows', /reallocated or freed/]]) {
    const lesson = lessons.find(lesson => lesson.id === id);
    const starter = await compile(lesson.starter);
    assert.equal(starter.metadata.ok, false, id);
    assert.match(starter.metadata.error, pattern, id);
  }
});

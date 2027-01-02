import assert from 'node:assert/strict';
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { Client, position, uri } from './client.mjs';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '../..');
const server = resolve(process.argv[2] ?? `${root}/build/evergreen-lsp`);
const failures = [];
const linux = 'x86_64-linux on x86_64';
const web = 'wasm32-web on wasm32';

mkdirSync(`${root}/build`, { recursive: true });
const inside = mkdtempSync(join(root, 'build/roots-'));
const outside = mkdtempSync(join(tmpdir(), 'evergreen-roots-'));

class Session {
  constructor(launch = {}) {
    this.client = new Client(launch.server ?? server, root, launch.options ?? {});
    this.checked = [];
    this.shown = new Map();
    this.times = [];
    this.client.listeners.push((message) => {
      if (message.method === '$/progress' && message.params.value.kind === 'report') this.checked.push(message.params.value.message);
      if (message.method === 'textDocument/publishDiagnostics') {
        this.shown.set(message.params.uri, message.params.diagnostics.map((d) => d.message));
        this.times.push([message.params.uri, performance.now()]);
      }
    });
  }

  async settle(act) {
    this.checked = [];
    this.times = [];
    const start = performance.now();
    const ended = this.client.checked(300000);
    act();
    const message = await ended;
    this.end = performance.now() - start;
    this.first = this.times.length ? this.times[0][1] - start : null;
    return message;
  }

  open(path, text) {
    return this.settle(() => this.client.open(path, text));
  }

  change(path, text) {
    return this.settle(() => this.client.change(path, text));
  }

  on(path) {
    return this.shown.get(uri(path)) ?? [];
  }

  timing() {
    return `first result ${this.first?.toFixed(0)} ms, all roots ${this.end.toFixed(0)} ms`;
  }
}

async function check(name, body, launch) {
  const session = new Session(launch);
  try {
    await session.client.initialize();
    const note = await body(session);
    assert.equal((await session.client.shutdown()).code, 0);
    console.log(`ok ${name}${note ? ` (${note})` : ''}`);
  } catch (error) {
    failures.push(name);
    console.log(`FAIL ${name}: ${error.stack}`);
    session.client.process.kill();
  }
}

function program(base, name, files) {
  const directory = join(base, name);
  for (const [path, text] of Object.entries(files)) {
    mkdirSync(dirname(join(directory, path)), { recursive: true });
    writeFileSync(join(directory, path), text);
  }
  return directory;
}

function titles(paths, target = linux) {
  return paths.map((path) => `${path} for ${target}`);
}

const shape = 'fn sides() -> usize {\n\t4\n}\n';
const user = (name) => `use shape::sides;\n\nfn main() {\n\tprint("${name} {sides()}\\n");\n}\n`;
const nested = (name) => `use main::shape::sides;\n\nfn main() {\n\tprint("${name} {sides()}\\n");\n}\n`;

await check('a file of the language server is checked as part of the language server only', async (session) => {
  assert.equal(await session.open(`${root}/compiler/lsp/uri.evg`), 'verified');
  assert.deepEqual(session.checked, titles(['compiler/lsp/main.evg']));
  return session.timing();
});

await check('a file of the compiler is checked in every program that includes it, main.evg first', async (session) => {
  const path = `${root}/compiler/integer.evg`;
  assert.equal(await session.open(path), 'verified');
  assert.equal(session.checked[0], `compiler/main.evg for ${linux}`);
  assert.deepEqual([...session.checked].sort(), titles(['compiler/bundler/main.evg', 'compiler/fmt/main.evg', 'compiler/lsp/main.evg', 'compiler/main.evg', 'compiler/prover_test/main.evg']));
  assert.ok(session.first < session.end / 1.5, session.timing());
  const timing = session.timing();
  const text = readFileSync(path, 'utf8');
  session.client.change(path, `${text}\nfn wrong() -> bool {\n\t1\n}\n`);
  await session.client.diagnostics(path);
  assert.match(session.on(path)[0], /expected a Boolean/);
  assert.equal(await session.change(path, text), 'verified');
  assert.deepEqual(session.on(path), []);
  return timing;
});

await check('each program of the compiler is its own directory, rooted at the compiler', async (session) => {
  for (const name of ['bundler', 'fmt', 'prover_test']) {
    assert.equal(await session.open(`${root}/compiler/${name}/main.evg`), 'verified');
    assert.equal(session.checked[0], `compiler/${name}/main.evg for ${linux}`);
  }
});

await check('a file of examples/ui_native is part of its main.evg and of each program nested under it that reaches it, a linked one too', async (session) => {
  const directory = `${root}/examples/ui_native`;
  const programs = (names) => titles(names.map((name) => `examples/ui_native/${name}`));
  assert.equal(await session.open(`${directory}/screen.evg`), 'verified');
  assert.deepEqual(session.checked, programs(['main.evg', 'feeds/main.evg', 'layers/main.evg', 'masks/main.evg', 'node_masks/main.evg', 'paths/main.evg', 'pictures/main.evg', 'strokes/main.evg']));
  assert.equal(await session.open(`${directory}/dashboard.evg`), 'verified');
  assert.deepEqual(session.checked, programs(['main.evg', 'bench/main.evg', 'frame/main.evg', 'strokes/main.evg']));
  return session.timing();
});

await check('one program in one directory', async (session) => {
  assert.equal(await session.open(`${root}/aoc/2025/day08/evg/circuits.evg`), 'verified');
  assert.deepEqual(session.checked, titles(['aoc/2025/day08/evg/main.evg']));
  return session.timing();
});

await check('opening one of the hundreds of programs in tests/ checks no other', async (session) => {
  assert.equal(await session.open(`${root}/tests/tuples.evg`), 'verified');
  assert.deepEqual(session.checked, titles(['tests/tuples.evg']));
  return session.timing();
});

await check('the platform modules a program imports choose its target, and hovering `main` names it', async (session) => {
  const examples = `${root}/examples`;
  const native = 'android/aarch64/shared/native_activity on aarch64/shared';
  for (const [name, target] of [['html/counter', web], ['ui/dashboard', web], ['android', native], ['android_ui', native], ['ui_native', linux]]) {
    assert.equal(await session.open(`${examples}/${name}/main.evg`), 'verified', name);
    assert.deepEqual(session.checked, titles([`examples/${name}/main.evg`], target));
  }
  const path = `${examples}/html/counter/main.evg`;
  const at = position(readFileSync(path, 'utf8'), 'fn main', 4);
  const hover = await session.client.at('textDocument/hover', path, at.line, at.character);
  assert.match(hover.contents.value, /checked for wasm32-web on wasm32/);
  const text = readFileSync(path, 'utf8').replace('fn main', 'use platform::dmo::open;\n\nfn stray() {\n\topen();\n}\n\nfn main');
  assert.equal(await session.change(path, text), '1 errors');
  assert.deepEqual(session.checked, titles(['examples/html/counter/main.evg'], web));
});

await check('a name reached through platform:: or machine:: is found on the target that has it', async (session) => {
  const ask = async (method, file, needle, offset) => {
    const path = `${root}/${file}`;
    const at = position(readFileSync(path, 'utf8'), needle, offset);
    return session.client.at(`textDocument/${method}`, path, at.line, at.character);
  };
  const places = async (file, needle, offset) =>
    ((await ask('definition', file, needle, offset)) ?? []).map((place) => {
      const line = readFileSync(new URL(place.uri), 'utf8').split('\n')[place.range.start.line];
      return [place.uri.replace(`${uri(root)}/`, ''), line.trim()];
    });
  const id = 'std/objc/id.evg';
  assert.deepEqual(await places(id, 'release(self.word())', 1), [['platforms/ios/objc.evg', 'fn release(object: usize)']]);
  assert.match((await ask('hover', id, 'release(self.word())', 1)).contents.value, /`platform::objc` resolves per target; this is ios\/aarch64's/);
  const shared = 'platforms/parts/linux/shared/state.evg';
  assert.equal((await places(shared, 'platform::elf::imported', 17))[0][0], 'platforms/parts/linux_x86_64/shared/elf.evg');
  assert.equal((await places(shared, 'machine::{foreign', 11))[0][0], 'machines/x86_64/shared/foreign.evg');
  assert.equal((await places('platforms/ios/aarch64/instance.evg', 'foreign::runtime', 11))[0][0], 'machines/aarch64/shared/foreign.evg');
  assert.equal((await places('std/download/fetch.evg', 'request(text.data', 1))[0][0], 'platforms/wasm32-web/fetch.evg');
  const several = 'platforms/android/aarch64/state.evg';
  assert.deepEqual((await places(several, 'INITIAL_STACK', 1)).map(([file]) => file), ['platforms/parts/linux_x86_64/elf.evg', 'platforms/android/aarch64/elf.evg']);
  assert.match((await ask('hover', several, 'INITIAL_STACK', 1)).contents.value, /this is x86_64-linux's; also declared for android\/aarch64/);
  assert.equal(await session.open(`${root}/${id}`), 'verified');
  assert.equal(session.checked[0], `${id} for ios/aarch64 on aarch64/shared`);
  assert.deepEqual(await places(id, 'self.word()', 6), [[id, 'method& word() -> usize by {trustme} {']]);
});

await check('a std file is checked alone, then with the whole library', async (session) => {
  const path = `${root}/std/str/cut.evg`;
  assert.equal(await session.open(path), 'verified');
  assert.deepEqual(session.checked, [`std/str/cut.evg for ${linux}`, `the whole library for ${linux}`]);
  const timing = session.timing();
  assert.notEqual(await session.change(path, readFileSync(path, 'utf8').replace('before', 'ahead')), 'verified');
  assert.deepEqual(session.on(path), []);
  assert.ok([...session.shown].some(([shown, messages]) => shown !== uri(path) && messages.some((m) => m.includes('before'))), JSON.stringify([...session.shown]));
  assert.equal(await session.change(path, readFileSync(path, 'utf8')), 'verified');
  assert.ok([...session.shown.values()].every((messages) => messages.length === 0));
  assert.equal(await session.open(`${root}/std/html/diff.evg`), 'verified');
  assert.deepEqual(session.checked, [`std/html/diff.evg for ${web}`, `the whole library for ${web}`]);
  return timing;
});

for (const [where, base] of [['in the repository', inside], ['in a directory of its own', outside]]) {
  const short = (title) => title.replace(/^.*?\/(shared|differing|nested|fresh|configured)\//, '');
  const checkedOn = (session, paths) => assert.deepEqual(session.checked.map(short), titles(paths));

  await check(`two programs share a file ${where}: an error is shown once, and rename changes both`, async (session) => {
    const directory = program(base, 'shared', { 'shape.evg': shape, 'main.evg': user('first'), 'second/main.evg': nested('second') });
    const path = `${directory}/shape.evg`;
    assert.equal(await session.open(path), 'verified');
    checkedOn(session, ['main.evg', 'second/main.evg']);
    assert.equal(await session.change(path, shape.replace('4', 'true')), '1 errors');
    assert.equal(session.on(path).length, 1);
    assert.doesNotMatch(session.on(path)[0], /only in/);
    assert.equal(await session.change(path, shape), 'verified');
    assert.deepEqual(session.on(path), []);
    const at = position(shape, 'sides');
    const edit = await session.client.at('textDocument/rename', path, at.line, at.character, { newName: 'corners' });
    assert.deepEqual(Object.keys(edit.changes).sort(), ['main', 'second/main', 'shape'].map((name) => uri(`${directory}/${name}.evg`)));
    assert.equal(edit.changes[uri(`${directory}/main.evg`)].length, 2);
    const references = await session.client.at('textDocument/references', path, at.line, at.character, { context: { includeDeclaration: true } });
    assert.equal(references.length, 5);
    if (!directory.includes('/build/')) {
      const symbols = await session.client.request('workspace/symbol', { query: 'sides' });
      assert.ok(symbols.some((s) => s.location.uri === uri(path)), JSON.stringify(symbols));
    }
  });

  await check(`an error in one program only says which ${where}`, async (session) => {
    const directory = program(base, 'differing', {
      'shape.evg': `use machine::cpu::*;\n\n${shape}`,
      'main.evg': user('linux'),
      'page/main.evg': 'use platform::dom::*;\nuse main::shape::sides;\n\nfn main() {\n\tprint("{sides()}\\n");\n}\n',
    });
    const path = `${directory}/shape.evg`;
    assert.equal(await session.open(path), '1 errors');
    assert.deepEqual(session.checked.map(short), [`main.evg for ${linux}`, `page/main.evg for ${web}`]);
    assert.equal(session.on(path).length, 1);
    assert.match(session.on(path)[0], /there is no `cpu` here\nonly in .*page\/main\.evg for wasm32-web on wasm32$/);
  });

  await check(`a #[cfg] item does not choose the target ${where}`, async (session) => {
    const directory = program(base, 'configured', {
      'main.evg': '#[cfg(platform = "wasm32-web")]\nuse platform::dom::*;\n\n#[cfg(platform = "wasm32-web")]\nfn page() {\n\tplatform::dom::insert(0, 0, 0);\n}\n\nfn main() {\n\tprint("hi\\n");\n}\n',
    });
    assert.equal(await session.open(`${directory}/main.evg`), 'verified');
    assert.deepEqual(session.checked.map(short), [`main.evg for ${linux}`]);
  });

  await check(`a program included by another is checked as itself first ${where}`, async (session) => {
    const directory = program(base, 'nested', {
      'inner.evg': 'fn answer() -> usize {\n\t42\n}\n\nfn main() {\n\tprint("{answer()}\\n");\n}\n',
      'main.evg': 'use inner::answer;\n\nfn main() {\n\tprint("outer {answer()}\\n");\n}\n',
    });
    assert.equal(await session.open(`${directory}/inner.evg`), 'verified');
    checkedOn(session, ['inner.evg', 'main.evg']);
    assert.equal(await session.open(`${directory}/main.evg`), 'verified');
    checkedOn(session, ['main.evg']);
    const text = readFileSync(`${directory}/inner.evg`, 'utf8').replace('answer() -> usize {\n\t42', 'answer(x: usize) -> usize {\n\tx').replace('{answer()}', '{answer(1)}');
    assert.equal(await session.change(`${directory}/inner.evg`, text), '1 errors');
    assert.deepEqual(session.on(`${directory}/inner.evg`), []);
    assert.equal(session.on(`${directory}/main.evg`).length, 1);
  });

  await check(`a new file not yet saved ${where}`, async (session) => {
    const directory = program(base, 'fresh', { 'main.evg': 'fn main() {\n\tprint("hello\\n");\n}\n', 'parts/old.evg': 'fn one() -> usize {\n\t1\n}\n' });
    const fresh = `${directory}/parts/fresh.evg`;
    const main = `${directory}/main.evg`;
    assert.equal(await session.open(fresh, 'use parts::old::one;\n\nfn two() -> usize {\n\tone() + 1\n}\n'), 'verified');
    checkedOn(session, ['parts/fresh.evg']);
    assert.equal(await session.change(fresh, 'fn two() -> bool {\n\t2\n}\n'), '1 errors');
    assert.equal(session.on(fresh).length, 1);
    await session.open(main);
    assert.equal(await session.change(main, 'use parts::fresh::two;\n\nfn main() {\n\tprint("{two()}\\n");\n}\n'), '1 errors');
    checkedOn(session, ['main.evg']);
    assert.equal(await session.change(fresh, 'fn two() -> usize {\n\t2\n}\n'), 'verified');
    checkedOn(session, ['main.evg']);
    assert.deepEqual(session.on(fresh), []);
    assert.deepEqual(session.on(main), []);
  });
}

await check('an edit in another program does not wait for the roots still being checked', async (session) => {
  const day = `${root}/aoc/2025/day08/evg/circuits.evg`;
  session.client.open(`${root}/compiler/integer.evg`);
  await session.client.diagnostics(`${root}/compiler/integer.evg`);
  const start = performance.now();
  const ended = session.client.checked(300000);
  session.client.open(day);
  await session.client.diagnostics(day);
  const waited = performance.now() - start;
  await ended;
  const sweep = performance.now() - start;
  assert.ok(waited < Math.max(1000, sweep / 3), `${waited.toFixed(0)} ms of a ${sweep.toFixed(0)} ms sweep`);
  return `first result ${waited.toFixed(0)} ms of ${sweep.toFixed(0)} ms`;
});

const cacheHome = process.env.XDG_CACHE_HOME || join(homedir(), '.cache');
mkdirSync(join(cacheHome, 'evg'), { recursive: true });
const away = mkdtempSync(join(cacheHome, 'evg', 'roots-'));
let written = '';
mkdirSync(`${away}/cache/library-0-0/std`, { recursive: true });
writeFileSync(`${away}/cache/library-0-0/std/gone.evg`, '');
const carried = () => {
  mkdirSync(`${away}/bin`, { recursive: true });
  copyFileSync(server, `${away}/bin/evergreen-lsp`);
  const env = { ...process.env, EVG_CACHE: `${away}/cache` };
  delete env.EVG_ROOT;
  return { server: `${away}/bin/evergreen-lsp`, options: { cwd: away, env } };
};

await check('a lone main.evg outside any checkout is checked with the library the server carries', async (session) => {
  assert.ok(!away.startsWith(`${root}/`), `${away} is inside the checkout`);
  const directory = program(away, 'lone', { 'main.evg': 'fn main() {\n\tlet v = Vec<u8>::new();\n\tv.push(1);\n\tprint("{v.len}\\n");\n}\n' });
  const path = `${directory}/main.evg`;
  assert.equal(await session.open(path), 'verified');
  const text = readFileSync(path, 'utf8');
  assert.equal(await session.change(path, text.replace('v.push(1)', 'v.push(true)')), '1 errors');
  assert.equal(session.on(path).length, 1);
  assert.equal(await session.change(path, text), 'verified');
  const at = position(text, 'push');
  const found = await session.client.at('textDocument/definition', path, at.line, at.character);
  const target = Array.isArray(found) ? found[0] : found;
  assert.ok(target.uri.startsWith(uri(`${away}/cache/library-`)), JSON.stringify(found));
  assert.ok(target.uri.endsWith('/std/collections/vec.evg'), JSON.stringify(found));
  assert.ok(!existsSync(`${away}/cache/library-0-0`));
  written = fileURLToPath(target.uri);
}, carried());

const whole = written ? readFileSync(written, 'utf8') : '';
if (written) writeFileSync(written, whole.slice(0, 100));
await check('the library written out is rewritten when a file of it is damaged', async (session) => {
  assert.ok(written, 'the carried library was never written out');
  assert.equal(await session.open(`${away}/lone/main.evg`), 'verified');
  assert.equal(readFileSync(written, 'utf8'), whole);
}, carried());

const layered = () => {
  program(away, 'overlay', {
    'std/marker.evg': 'fn marked() -> usize {\n\t7\n}\n',
    'std/kernel/lone.evg': 'fn solo() -> usize {\n\t1\n}\n',
  });
  const env = { ...process.env, EVG_ROOT: `${away}/overlay:${root}` };
  return { options: { cwd: away, env } };
};

await check('an overlay root named first in EVG_ROOT serves its modules and the checkout serves the rest', async (session) => {
  const directory = program(away, 'layered', {
    'main.evg': 'use std::kernel::solo;\nuse std::marker::marked;\n\nfn main() {\n\tlet v = Vec<usize>::new();\n\tv.push(marked());\n\tprint("{v.len} {solo()}\\n");\n}\n',
  });
  const path = `${directory}/main.evg`;
  const text = readFileSync(path, 'utf8');
  assert.equal(await session.open(path), 'verified');
  assert.deepEqual(session.on(path), []);
  const target = async (word) => {
    const at = position(text, word);
    const found = await session.client.at('textDocument/definition', path, at.line, at.character);
    return (Array.isArray(found) ? found[0] : found).uri;
  };
  assert.equal(await target('marked()'), uri(`${away}/overlay/std/marker.evg`));
  assert.equal(await target('solo()'), uri(`${away}/overlay/std/kernel/lone.evg`));
  assert.equal(await target('push'), uri(`${root}/std/collections/vec.evg`));
  assert.equal(await session.change(path, `use std::kernel::body::Body;\n${text}\nfn hidden(body: &Body) -> bool {\n\ttrue\n}\n`), '1 errors');
  assert.match(session.on(path)[0], /no `body`/);
}, layered());

rmSync(away, { recursive: true });
rmSync(outside, { recursive: true });
if (failures.length) {
  console.log(`${failures.length} root checks failed: ${failures.join(', ')}`);
  process.exit(1);
}
console.log('root checks pass');

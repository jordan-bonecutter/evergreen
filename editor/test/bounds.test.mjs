import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { Client } from './client.mjs';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '../..');
const server = resolve(process.argv[2] ?? `${root}/build/evergreen-lsp`);
const vec = `${root}/std/collections/vec.evg`;
const text = readFileSync(vec, 'utf8');
const LIBRARY = 'the whole library';
const failures = [];

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

function childrenOf(pid) {
  try {
    return readFileSync(`/proc/${pid}/task/${pid}/children`, 'utf8').trim().split(' ').filter(Boolean).map(Number);
  } catch {
    return [];
  }
}

function descendants(pid) {
  return childrenOf(pid).flatMap((child) => [child, ...descendants(child)]);
}

function field(pid, file, name) {
  try {
    return readFileSync(`/proc/${pid}/${file}`, 'utf8').split('\n').find((line) => line.startsWith(name)) ?? '';
  } catch {
    return '';
  }
}

const alive = (pid) => /State:\s+[^ZX]/.test(field(pid, 'status', 'State:'));

async function until(what, met, timeout = 20000) {
  const end = performance.now() + timeout;
  while (performance.now() < end) {
    const found = met();
    if (found) return found;
    await sleep(10);
  }
  throw new Error(`never: ${what}`);
}

async function check(name, body) {
  const client = new Client(server, root);
  try {
    await client.initialize();
    await body(client, client.process.pid);
    console.log(`ok ${name}`);
  } catch (error) {
    failures.push(name);
    console.log(`FAIL ${name}: ${error.stack}`);
  } finally {
    client.process.kill('SIGKILL');
  }
}

function libraryCheck(client, pid) {
  let named = false;
  client.listeners.push((m) => { if (m.method === '$/progress') named = (m.params.value.message ?? '').startsWith(LIBRARY); });
  return () => named && childrenOf(pid)[0];
}

await check('the whole library waits for quiet, is one bounded child that gives way, and dies with an edit', async (client, pid) => {
  const library = libraryCheck(client, pid);
  const opened = performance.now();
  client.open(vec, text);
  const child = await until('a check of the whole library', library);
  assert.ok(performance.now() - opened > 2500, 'the library was checked before the editor was quiet');
  await sleep(300);
  assert.deepEqual(descendants(pid), [child]);
  assert.match(field(child, 'limits', 'Max address space'), /\b3221225472 +3221225472\b/);
  assert.equal(readFileSync(`/proc/${child}/stat`, 'utf8').split(') ')[1].split(' ')[16], '10');
  client.change(vec, `${text}\n`);
  await until('the superseded check killed', () => !alive(child), 1000);
  let most = 0;
  for (let i = 0; i < 40; i++) {
    client.change(vec, text + '\n'.repeat(1 + (i % 2)));
    await sleep(50);
    most = Math.max(most, descendants(pid).length);
  }
  assert.ok(most <= 1, `${most} checks at once`);
});

for (const [how, end] of [['is killed', (client) => client.process.kill('SIGKILL')], ['exits', (client) => client.shutdown()]]) {
  await check(`a server that ${how} takes its checks with it`, async (client, pid) => {
    const library = libraryCheck(client, pid);
    client.open(vec, text);
    const child = await until('a check of the whole library', library);
    await end(client);
    await until('the check dead', () => !alive(child), 1000);
  });
}

await check('a burst of requests is answered a few at a time, and a cancelled one refused', async (client, pid) => {
  const evaluator = `${root}/compiler/evaluator.evg`;
  const ask = (method, line) => client.at(`textDocument/${method}`, evaluator, line, 12);
  let most = 0;
  const sampling = setInterval(() => { most = Math.max(most, childrenOf(pid).length); }, 2);
  const asked = [];
  for (let i = 0; i < 40; i++) asked.push(i % 8 === 0 ? ask('hover', 1470 + i).catch((error) => assert.match(error.message, /-32800/)) : ask('definition', 1470 + i));
  const cancelled = client.next;
  const refused = ask('hover', 1500).then(() => null, (error) => JSON.parse(error.message).code);
  client.notify('$/cancelRequest', { id: cancelled });
  assert.equal(await refused, -32800);
  await Promise.all(asked);
  clearInterval(sampling);
  assert.ok(most > 1 && most <= 5, `${most} requests at once`);
});

if (failures.length) {
  console.log(`${failures.length} bounds checks failed: ${failures.join(', ')}`);
  process.exit(1);
}
console.log('bounds checks pass');
process.exit(0);

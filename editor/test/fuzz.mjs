import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { Client } from './client.mjs';

const [server, root, count = '40', seed = '1'] = process.argv.slice(2);
const files = readFileSync(0, 'utf8').split('\n').filter(Boolean).map((file) => resolve(root, file));
let state = Number(seed);
function random(n) {
  state = (state * 1103515245 + 12345) % 2147483648;
  return state % n;
}

function mutate(text) {
  const at = random(text.length + 1);
  const choice = random(5);
  if (choice === 0) return text.slice(0, at);
  if (choice === 1) return text.slice(0, at) + text.slice(at + 1 + random(20));
  if (choice === 2) return text.slice(0, at) + '({[<.:;,"&|'[random(11)] + text.slice(at);
  if (choice === 3) return text.slice(0, at) + text.slice(random(text.length)).slice(0, 40) + text.slice(at);
  return text.replaceAll('{', '');
}

function place(text) {
  const lines = text.split('\n');
  const line = random(lines.length);
  return { line, character: random(lines[line].length + 2) };
}

const methods = ['textDocument/hover', 'textDocument/definition', 'textDocument/completion', 'textDocument/signatureHelp', 'textDocument/documentHighlight', 'textDocument/references', 'textDocument/prepareRename', 'textDocument/typeDefinition'];
const client = new Client(server, root);
await client.initialize();
let requests = 0;
const start = performance.now();
for (let round = 0; round < Number(count); round++) {
  const path = files[random(files.length)];
  let text = readFileSync(path, 'utf8');
  client.open(path, text);
  for (let edit = 0; edit < 4; edit++) {
    text = mutate(text);
    client.change(path, text);
    const p = place(text);
    const method = methods[random(methods.length)];
    await client.request(method, { textDocument: { uri: `file://${path}` }, position: p, context: { includeDeclaration: true } }, 20000);
    requests++;
  }
  await client.request('textDocument/inlayHint', { textDocument: { uri: `file://${path}` }, range: { start: { line: 0, character: 0 }, end: { line: 9999, character: 0 } } }, 20000);
  await client.request('textDocument/documentSymbol', { textDocument: { uri: `file://${path}` } }, 20000);
  await client.request('textDocument/foldingRange', { textDocument: { uri: `file://${path}` } }, 20000);
  requests += 3;
  client.notify('textDocument/didClose', { textDocument: { uri: `file://${path}` } });
  if (client.exited) break;
}
const alive = client.exited === null;
console.log(`${requests} requests over ${count} mutated files in ${((performance.now() - start) / 1000).toFixed(1)} s; server ${alive ? 'alive' : `died ${JSON.stringify(client.exited)}`}`);
if (alive) await client.shutdown();
process.exit(alive ? 0 : 1);

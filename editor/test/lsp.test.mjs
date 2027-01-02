import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { Client, position, uri } from './client.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, '../..');
const server = resolve(process.argv[2] ?? `${root}/build/evergreen-lsp`);
const main = `${here}/program/main.evg`;
const helper = `${here}/program/helper.evg`;
const mainText = readFileSync(main, 'utf8');
const failures = [];

async function check(name, body) {
  const start = performance.now();
  try {
    await body();
    console.log(`ok ${name} (${(performance.now() - start).toFixed(0)} ms)`);
  } catch (error) {
    failures.push(name);
    console.log(`FAIL ${name}: ${error.stack}`);
  }
}

function settled(client, path, wanted, timeout = 20000) {
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error(`diagnostics for ${path} never matched; last ${JSON.stringify(last)}`)), timeout);
    let last = null;
    const listener = (message) => {
      if (message.method !== 'textDocument/publishDiagnostics' || message.params.uri !== uri(path)) return;
      last = message.params.diagnostics;
      if (wanted(last)) {
        clearTimeout(timer);
        client.listeners = client.listeners.filter((l) => l !== listener);
        resolve(last);
      }
    };
    client.listeners.push(listener);
  });
}

function at(text, needle, offset = 0) {
  return position(text, needle, offset);
}

async function request(client, method, path, text, needle, offset, extra) {
  const p = at(text, needle, offset);
  return client.at(method, path, p.line, p.character, extra);
}

const client = new Client(server, root);

await check('initialize lists the capabilities', async () => {
  const result = await client.initialize();
  const capabilities = result.capabilities;
  for (const name of ['hoverProvider', 'definitionProvider', 'completionProvider', 'documentSymbolProvider']) {
    assert.ok(capabilities[name], name);
  }
});

await check('every error of the program is reported, not only the first', async () => {
  const waiting = settled(client, main, (d) => d.length >= 2);
  const done = client.checked();
  client.open(main, mainText);
  const diagnostics = await waiting;
  assert.equal(await done, '2 errors');
  const messages = diagnostics.map((d) => d.message);
  assert.ok(messages.some((m) => m.includes('expected `bool`, found `usize`')), messages.join('\n'));
  assert.ok(messages.some((m) => m.includes('cannot prove `at < self.len`')), messages.join('\n'));
  const proof = diagnostics.find((d) => d.message.includes('cannot prove'));
  assert.equal(proof.range.start.line, at(mainText, 'v[i]').line);
  assert.match(proof.message, /known here:\n(.|\n)*i <= v.len/);
});

await check('hover shows the declaration, its doc comment and the type the compiler gave', async () => {
  const hover = await request(client, 'textDocument/hover', main, mainText, 'double(3)', 1);
  assert.match(hover.contents.value, /fn double\(x: usize\) -> usize\n```\nTwice `x`.\n/);
  assert.match(hover.contents.value, /`usize`/);
  const local = await request(client, 'textDocument/hover', main, mainText, 'v.push', 0);
  assert.match(local.contents.value, /`Vec<usize>`/);
});

await check('definition follows a method call through the receiver type', async () => {
  const found = await request(client, 'textDocument/definition', main, mainText, 'counter.bump', 9);
  assert.equal(found.length, 1);
  assert.equal(found[0].uri, uri(helper));
  assert.equal(found[0].range.start.line, at(readFileSync(helper, 'utf8'), 'bump').line);
});

await check('completion after a dot lists the members of the receiver type', async () => {
  const completion = await request(client, 'textDocument/completion', main, mainText, 'counter.bump', 8);
  const labels = completion.items.map((item) => item.label);
  assert.ok(labels.includes('bump'), labels.join(' '));
  assert.ok(labels.includes('total'), labels.join(' '));
});

const helperText = readFileSync(helper, 'utf8');
const everything = { start: { line: 0, character: 0 }, end: { line: 1000, character: 0 } };

await check('inlay hints show inferred types, parameter names and inferred writes', async () => {
  const hints = await client.request('textDocument/inlayHint', { textDocument: { uri: uri(main) }, range: everything });
  const labels = hints.map((hint) => hint.label);
  assert.ok(labels.includes(': Vec<usize>'), labels.join(' '));
  assert.ok(labels.includes(': Counter'), labels.join(' '));
  assert.ok(labels.includes('by:'), labels.join(' '));
  client.open(helper, helperText);
  const writes = await client.request('textDocument/inlayHint', { textDocument: { uri: uri(helper) }, range: everything });
  assert.ok(writes.some((hint) => hint.label === 'writes self.total'), JSON.stringify(writes));
});

await check('hover inside a function shows what the prover knows there', async () => {
  const hover = await request(client, 'textDocument/hover', main, mainText, 'return v[i]', 7);
  assert.match(hover.contents.value, /known here:\n(.|\n)*`i <= v.len`/);
});

await check('hover on a method names what it writes', async () => {
  const hover = await request(client, 'textDocument/hover', main, mainText, 'counter.bump', 9);
  assert.match(hover.contents.value, /writes `self.total`/);
});

await check('signature help shows the parameters and the active one', async () => {
  const help = await request(client, 'textDocument/signatureHelp', main, mainText, 'counter.bump(2', 13);
  assert.equal(help.signatures[0].label, 'mut method& bump(by: usize)');
  assert.equal(help.signatures[0].parameters[0].label, 'by: usize');
  assert.equal(help.activeParameter, 0);
});

await check('references, highlights and rename cover every file', async () => {
  const references = await request(client, 'textDocument/references', main, mainText, 'counter.bump', 9, { context: { includeDeclaration: true } });
  assert.deepEqual(references.map((r) => r.uri).sort(), [uri(helper), uri(main)].sort());
  const highlights = await request(client, 'textDocument/documentHighlight', main, mainText, 'let v', 4);
  assert.equal(highlights.length, 3);
  assert.equal(highlights[0].kind, 3);
  const edit = await request(client, 'textDocument/rename', main, mainText, 'Counter::new', 2, { newName: 'Tally' });
  assert.equal(edit.changes[uri(main)].length, 2);
  assert.equal(edit.changes[uri(helper)].length, 2);
  const refused = await request(client, 'textDocument/rename', main, mainText, 'Counter::new', 2, { newName: '1 bad' });
  assert.equal(refused, null);
});

await check('workspace symbols, type definition, folding and selection ranges', async () => {
  const symbols = await client.request('workspace/symbol', { query: 'Counter' });
  assert.ok(symbols.some((s) => s.name === 'Counter' && s.location.uri === uri(helper)));
  const type = await request(client, 'textDocument/typeDefinition', main, mainText, 'counter.bump', 2);
  assert.equal(type[0].uri, uri(helper));
  const folds = await client.request('textDocument/foldingRange', { textDocument: { uri: uri(helper) } });
  assert.ok(folds.some((f) => f.startLine === 4 && f.endLine === 11), JSON.stringify(folds));
  const p = at(mainText, 'double(3)', 7);
  const selections = await client.request('textDocument/selectionRange', { textDocument: { uri: uri(main) }, positions: [p] });
  let depth = 0;
  for (let range = selections[0]; range; range = range.parent) depth++;
  assert.ok(depth >= 4, JSON.stringify(selections));
});

await check('code actions fix what the compiler names', async () => {
  const fixes = `${here}/fixes/main.evg`;
  const waiting = settled(client, fixes, (d) => d.length === 3);
  client.open(fixes);
  const diagnostics = await waiting;
  const titles = [];
  for (const diagnostic of diagnostics) {
    const actions = await client.request('textDocument/codeAction', { textDocument: { uri: uri(fixes) }, range: diagnostic.range, context: { diagnostics: [diagnostic] } });
    titles.push(...actions.map((action) => action.title));
  }
  assert.ok(titles.includes('Import `std::collections::map::HashMap`'), titles.join(' | '));
  assert.ok(titles.includes('Borrow with `&`'), titles.join(' | '));
  assert.ok(titles.includes('Write `.into_u8()`'), titles.join(' | '));
  const p = at(mainText, 'double(3)');
  const extract = await client.request('textDocument/codeAction', { textDocument: { uri: uri(main) }, range: { start: p, end: { line: p.line, character: p.character + 9 } }, context: { diagnostics: [] } });
  assert.equal(extract[0].title, 'Extract into a `let`');
  assert.ok(JSON.stringify(extract[0].edit).includes(JSON.stringify('let value = double(3);\n\t')), JSON.stringify(extract[0].edit));
});

await check('completion knows receiver types, struct literal fields and gives snippets', async () => {
  const typed = mainText.replace('\tcounter.bump(2);\n', '\tcounter.bump(2);\n\tlet other = Counter { to\n');
  client.change(main, typed);
  const p = at(typed, 'Counter { to', 12);
  const fields = await client.at('textDocument/completion', main, p.line, p.character);
  assert.ok(fields.items.some((item) => item.label === 'total' && item.insertText === 'total: '), JSON.stringify(fields) + JSON.stringify(p));
  const dotted = mainText.replace('\tcounter.bump(2);\n', '\tcounter.bump(2);\n\tv.pu\n');
  client.change(main, dotted);
  const q = at(dotted, '\tv.pu', 5);
  const members = await client.at('textDocument/completion', main, q.line, q.character);
  const push = members.items.find((item) => item.label === 'push');
  assert.ok(push, JSON.stringify(members.items.map((i) => i.label)));
  assert.match(push.documentation.value, /mut method& push/);
  client.change(main, mainText);
});

await check('completion through a nominal type lists its own impl, as for a refinement', async () => {
  try {
    for (const declared of ['type Ticket = usize;', 'type Ticket = usize where self != 0;']) {
      const declaring = `\n${declared}\n\nimpl Ticket {\n\tmethod later() -> usize {\n\t\tself.into_usize() + 1\n\t}\n}\n`;
      const done = client.checked();
      client.change(main, mainText.replace('\tcounter.bump(2);\n', '\tcounter.bump(2);\n\tlet id: Ticket = 4;\n') + declaring);
      await done;
      const typed = mainText.replace('\tcounter.bump(2);\n', '\tcounter.bump(2);\n\tlet id: Ticket = 4;\n\tid.l\n') + declaring;
      client.change(main, typed);
      const p = at(typed, '\tid.l', 5);
      const members = await client.at('textDocument/completion', main, p.line, p.character);
      const labels = members.items.map((item) => item.label);
      assert.deepEqual(labels, ['later'], declared);
    }
  } finally {
    client.change(main, mainText);
  }
});

await check('semantic tokens tell parameters, locals, fields and calls apart', async () => {
  const tokens = await client.request('textDocument/semanticTokens/full', { textDocument: { uri: uri(main) } });
  const decoded = [];
  let line = 0;
  let character = 0;
  for (let i = 0; i < tokens.data.length; i += 5) {
    const [dl, ds, length, type, modifiers] = tokens.data.slice(i, i + 5);
    line += dl;
    character = dl ? ds : character + ds;
    decoded.push(`${mainText.split('\n')[line].slice(character, character + length)}:${type}:${modifiers}`);
  }
  assert.ok(decoded.includes('first:3:1'), decoded.join(' '));
  assert.ok(decoded.includes('v:0:1'), decoded.join(' '));
  assert.ok(decoded.includes('len:2:0'), decoded.join(' '));
  assert.ok(decoded.includes('bump:4:0'), decoded.join(' '));
});

await check('implementation finds the impl blocks of a type', async () => {
  const found = await request(client, 'textDocument/implementation', main, mainText, 'Counter::new', 2);
  assert.equal(found.length, 1);
  assert.equal(found[0].uri, uri(helper));
  assert.equal(found[0].range.start.line, at(helperText, 'impl Counter').line);
});

await check('call hierarchy lists callers and callees', async () => {
  const items = await request(client, 'textDocument/prepareCallHierarchy', main, mainText, 'fn main', 3);
  const outgoing = await client.request('callHierarchy/outgoingCalls', { item: items[0] });
  assert.ok(outgoing.some((call) => call.to.name === 'bump' && call.to.uri === uri(helper)), JSON.stringify(outgoing.map((c) => c.to.name)));
  const doubled = await request(client, 'textDocument/prepareCallHierarchy', helper, helperText, 'fn double', 3);
  const incoming = await client.request('callHierarchy/incomingCalls', { item: doubled[0] });
  assert.deepEqual(incoming.map((call) => call.from.name), ['main']);
});

await check('patterns, match, ranges, ideal fields and conversions', async () => {
  const syntax = `${here}/syntax/main.evg`;
  const text = readFileSync(syntax, 'utf8');
  const done = client.checked();
  client.open(syntax, text);
  assert.equal(await done, 'verified');
  const hover = await request(client, 'textDocument/hover', syntax, text, 'let small', 5);
  assert.match(hover.contents.value, /`seven != 0`/);
  assert.doesNotMatch(hover.contents.value, /tag|payload/);
  const after = await request(client, 'textDocument/hover', syntax, text, 'let span', 5);
  assert.doesNotMatch(after.contents.value, /\bi\b/);
  const hints = await client.request('textDocument/inlayHint', { textDocument: { uri: uri(syntax) }, range: everything });
  const labels = hints.map((hint) => hint.label);
  assert.ok(labels.includes(': Range') && labels.includes(': u8') && !labels.includes('payload:'), labels.join(' '));
  const typed = text.replace('\tlet small = seven.into_u8();\n', '\tlet small = seven.into_u8();\n\tlet q = seven.into_u\n');
  client.change(syntax, typed);
  const p = at(typed, 'seven.into_u\n', 12);
  const completion = await client.at('textDocument/completion', syntax, p.line, p.character);
  const names = completion.items.map((item) => item.label);
  assert.ok(names.includes('into_u8') && names.includes('into_u8_trunc'), names.join(' '));
  client.change(syntax, text);
  const field = await request(client, 'textDocument/hover', syntax, text, 'exact: Integer', 2);
  assert.match(field.contents.value, /ideal exact: Integer/);
  const marked = text.replace('derive(Clone, Eq, Hash)', 'derive(Clone, Ha');
  client.change(syntax, marked);
  const d = at(marked, 'derive(Clone, Ha', 16);
  const derived = await client.at('textDocument/completion', syntax, d.line, d.character);
  assert.deepEqual(derived.items.map((item) => item.label), ['Hash'], JSON.stringify(derived.items));
  client.change(syntax, text);
});

await check('a renamed import leads to the item, and renaming it renames only the local name', async () => {
  const renamed = `${here}/renamed/main.evg`;
  const text = readFileSync(renamed, 'utf8');
  const done = client.checked();
  client.open(renamed, text);
  assert.equal(await done, 'verified');
  const image = `${root}/std/image/image.evg`;
  const found = await request(client, 'textDocument/definition', renamed, text, 'Bitmap::new', 2);
  assert.equal(found[0].uri, uri(image));
  assert.equal(found[0].range.start.line, at(readFileSync(image, 'utf8'), 'type Image').line);
  const hover = await request(client, 'textDocument/hover', renamed, text, '&Bitmap', 2);
  assert.match(hover.contents.value, /type Image<F: Layout = Rgba> = struct/);
  assert.match(hover.contents.value, /imported here as `Bitmap`/);
  const edit = await request(client, 'textDocument/rename', renamed, text, '&Bitmap', 2, { newName: 'Picture' });
  assert.deepEqual(Object.keys(edit.changes), [uri(renamed)]);
  assert.deepEqual(edit.changes[uri(renamed)].map((e) => e.range.start.line), [1, 3, 8]);
  const typed = text.replace('\tif made', '\tlet other = Bit\n\tif made');
  client.change(renamed, typed);
  const p = at(typed, 'Bit\n', 3);
  const completion = await client.at('textDocument/completion', renamed, p.line, p.character);
  const names = completion.items.map((item) => item.label);
  assert.ok(names.includes('Bitmap') && !names.includes('Image'), names.join(' '));
  client.change(renamed, text);
});

await check('a module named as a type is an error, and definition and hover go to the module', async () => {
  const modules = `${here}/modules/main.evg`;
  const text = readFileSync(modules, 'utf8');
  const waiting = settled(client, modules, (d) => d.length === 1);
  client.open(modules, text);
  const diagnostics = await waiting;
  assert.match(diagnostics[0].message, /^`time` is a module, not a type; name one of its types, such as `time::\w+`$/);
  assert.equal(diagnostics[0].range.start.line, at(text, 'timestamp: time').line);
  const directory = `${root}/std/time/`;
  const used = await request(client, 'textDocument/definition', modules, text, 'std::time;', 6);
  assert.equal(used.length, 1);
  assert.ok(used[0].uri.startsWith(uri(directory)), used[0].uri);
  assert.equal(used[0].range.start.line, 0);
  const typed = await request(client, 'textDocument/definition', modules, text, 'timestamp: time', 12);
  assert.deepEqual(typed, used);
  const file = await request(client, 'textDocument/definition', modules, text, 'std::time::zoned', 12);
  assert.equal(file[0].uri, uri(`${directory}zoned.evg`));
  const zoned = await request(client, 'textDocument/definition', modules, text, 'zoned::Zoned', 2);
  assert.deepEqual(zoned, file);
  const member = await request(client, 'textDocument/definition', modules, text, 'zoned::Zoned', 8);
  assert.equal(member[0].uri, uri(`${directory}zoned.evg`));
  assert.equal(member[0].range.start.line, at(readFileSync(`${directory}zoned.evg`, 'utf8'), 'type Zoned').line);
  const hover = await request(client, 'textDocument/hover', modules, text, 'std::time;', 6);
  assert.match(hover.contents.value, /module `time`, the directory `.*std\/time`/);
  assert.equal(await request(client, 'textDocument/rename', modules, text, 'std::time;', 6, { newName: 'clock' }), null);
  const listing = text.replace('fn main() {}', 'fn main() {\n\tlet stamp = time::Zo\n}');
  client.change(modules, listing);
  const p = at(listing, 'time::Zo', 8);
  const completion = await client.at('textDocument/completion', modules, p.line, p.character);
  assert.ok(completion.items.some((item) => item.label === 'Zoned'), JSON.stringify(completion.items.map((i) => i.label)));
  client.change(modules, text);
});

await check('a subdirectory names the root package main::, and definition follows it', async () => {
  const user = `${here}/rooted/sub/user.evg`;
  const text = readFileSync(user, 'utf8');
  const done = client.checked();
  client.open(user, text);
  assert.equal(await done, 'verified');
  const shape = `${here}/rooted/shape.evg`;
  const root = await request(client, 'textDocument/definition', user, text, 'main::shape::Shape', 0);
  assert.equal(root[0].uri, uri(shape));
  const file = await request(client, 'textDocument/definition', user, text, 'main::shape::Shape', 6);
  assert.equal(file[0].uri, uri(shape));
  assert.equal(file[0].range.start.line, 0);
  const item = await request(client, 'textDocument/definition', user, text, 'main::shape::unit', 13);
  assert.equal(item[0].uri, uri(shape));
  assert.equal(item[0].range.start.line, at(readFileSync(shape, 'utf8'), 'fn unit').line);
});

await check('hover lists the long facts after the short ones: item facts, then what a slot holds', async () => {
  const facts = `${here}/facts/main.evg`;
  const text = readFileSync(facts, 'utf8');
  const done = client.checked();
  client.open(facts, text);
  assert.equal(await done, 'verified');
  const inside = await request(client, 'textDocument/hover', facts, text, 'sum += 1', 1);
  const known = inside.contents.value.split('known here:\n')[1];
  const forall = known.indexOf('- `forall(i: Integer) where 0 <= i && i < v.len { v[i] < 10 }`');
  assert.ok(forall > 0, known);
  assert.ok(known.indexOf('v.len') < forall, known);
  const held = await request(client, 'textDocument/hover', facts, text, 'let shown', 5);
  assert.match(held.contents.value, /- `held holds a \w+`/);
});

await check('wrong argument types, unknown methods and syntax errors are shown after open and after every change, in a program and alone', async () => {
  const cases = [
    [`${here}/errors/shape.evg`, 'squared(self.side)', 'let flag = self.side > 1;'],
    [`${here}/alone/loose.evg`, 'squared(3)', 'let flag = true;'],
  ];
  for (const [path, call, binding] of cases) {
    const clean = readFileSync(path, 'utf8');
    const variants = [
      [clean.replace(call, 'squared(flag)'), 'expected `u8`, found `bool`', 'squared(flag)', 8],
      [clean.replace(call, 'flag.cube()'), '`bool` has no method `cube`', 'flag.cube()', 9],
      [clean.replace(binding, 'let = ;'), 'expected a name, found `=`', 'let = ;', 4],
    ];
    for (let i = 0; i < variants.length; i++) {
      const [text, message, needle, offset] = variants[i];
      const waiting = settled(client, path, (d) => d.some((one) => one.message.startsWith(message)));
      if (i === 0) client.open(path, text);
      else client.change(path, text);
      const diagnostics = await waiting;
      const shown = diagnostics.find((one) => one.message.startsWith(message));
      assert.deepEqual(shown.range.start, at(text, needle, offset), `${path}: ${message}`);
    }
    const back = settled(client, path, (d) => d.length === 0);
    client.change(path, clean);
    await back;
  }
});

await check('a check that stops in a file the editor does not show says so at the top of the open file', async () => {
  const cacheHome = process.env.XDG_CACHE_HOME || join(homedir(), '.cache');
  mkdirSync(join(cacheHome, 'evg'), { recursive: true });
  const away = mkdtempSync(join(cacheHome, 'evg', 'stopped-'));
  writeFileSync(`${away}/main.evg`, 'use helper::twice;\n\nfn main() {\n\tprint("{twice(2)}\\n");\n}\n');
  writeFileSync(`${away}/helper.evg`, 'fn twice(x: usize) -> usize {\n\tlet = x;\n\tx * 2\n}\n');
  const path = `${away}/main.evg`;
  const waiting = settled(client, path, (d) => d.length > 0);
  client.open(path);
  const diagnostics = await waiting;
  assert.deepEqual(diagnostics[0].range.start, { line: 0, character: 0 });
  assert.match(diagnostics[0].message, /^the check stopped in .*\/helper\.evg:2:6, before reaching this file's errors: expected a name, found `=`$/);
  assert.equal(diagnostics[0].relatedInformation[0].location.uri, uri(`${away}/helper.evg`));
});

await check('two types named Shape: definition, type definition and members follow the binding, never the name', async () => {
  const shapes = `${here}/shapes`;
  const mainPath = `${shapes}/main.evg`;
  const squarePath = `${shapes}/square/shape.evg`;
  const roundPath = `${shapes}/round/shape.evg`;
  const mainText = readFileSync(mainPath, 'utf8');
  const squareText = readFileSync(squarePath, 'utf8');
  const roundText = readFileSync(roundPath, 'utf8');
  client.open(squarePath, squareText);
  const done = client.checked();
  client.open(mainPath, mainText);
  assert.equal(await done, 'verified');
  const lands = async (method, path, text, needle, offset, target, targetText, targetNeedle, targetOffset) => {
    const found = await request(client, method, path, text, needle, offset);
    const place = Array.isArray(found) ? found[0] : found;
    assert.ok(place, `${needle}: nothing`);
    assert.equal(place.uri, uri(target), `${needle}: ${JSON.stringify(found)}`);
    assert.deepEqual(place.range.start, at(targetText, targetNeedle, targetOffset), `${needle}: ${JSON.stringify(found)}`);
  };
  const definition = 'textDocument/definition';
  await lands(definition, mainPath, mainText, 'Shape { radius', 1, roundPath, roundText, 'type Shape', 5);
  await lands(definition, mainPath, mainText, 'held: Shape', 7, roundPath, roundText, 'type Shape', 5);
  await lands(definition, squarePath, squareText, 'Shape { side', 1, squarePath, squareText, 'type Shape', 5);
  await lands(definition, mainPath, mainText, 'use round::Shape', 12, roundPath, roundText, 'type Shape', 5);
  await lands(definition, mainPath, mainText, 'use square::corners', 13, squarePath, squareText, 'fn corners', 3);
  await lands(definition, mainPath, mainText, 'circle.size', 8, roundPath, roundText, 'size() ->', 0);
  await lands(definition, mainPath, mainText, 'boxed.size', 7, squarePath, squareText, 'size() ->', 0);
  await lands('textDocument/typeDefinition', mainPath, mainText, 'boxed.size', 1, squarePath, squareText, 'type Shape', 5);
  await lands('textDocument/typeDefinition', mainPath, mainText, 'circle.size', 1, roundPath, roundText, 'type Shape', 5);
  const typed = mainText.replace('\tlet holder =', '\tlet length = boxed.size;\n\tlet holder =');
  client.change(mainPath, typed);
  await lands(definition, mainPath, typed, 'boxed.size;', 7, squarePath, squareText, 'size() ->', 0);
  const listing = mainText.replace('\tlet holder =', '\tboxed.\n\tlet holder =');
  client.change(mainPath, listing);
  const p = at(listing, '\tboxed.\n', 7);
  const members = (await client.at('textDocument/completion', mainPath, p.line, p.character)).items.map((item) => item.label);
  assert.ok(members.includes('side') && !members.includes('radius'), members.join(' '));
  client.change(mainPath, mainText);
});

await check('diagnostics follow unsaved edits', async () => {
  const fixed = mainText.replace('fn wrong(x: usize) -> bool {\n\tx + 1', 'fn wrong(x: usize) -> bool {\n\tx == 1').replace('if i <= v.len {', 'if i < v.len {');
  const waiting = settled(client, main, (d) => d.length === 0);
  client.change(main, fixed);
  await waiting;
  const broken = fixed.replace('let counter = Counter::new();', 'let counter = Counter::new(');
  const failing = settled(client, main, (d) => d.length === 1);
  client.change(main, broken);
  await failing;
  const back = settled(client, main, (d) => d.length === 2);
  client.change(main, mainText);
  await back;
});

await check('formatting rewrites the buffer with tabs and leaves a broken one alone', async () => {
  const messy = 'fn main() {\n  let x: usize = 1;\n    print("{x}\\n");\n}\n';
  client.change(main, messy);
  const edits = await client.request('textDocument/formatting', { textDocument: { uri: uri(main) }, options: { tabSize: 4, insertSpaces: false } });
  assert.equal(edits.length, 1, JSON.stringify(edits));
  assert.equal(edits[0].newText, 'fn main() {\n\tlet x: usize = 1;\n\tprint("{x}\\n");\n}\n');
  assert.deepEqual(edits[0].range.end, { line: 4, character: 0 });
  client.change(main, edits[0].newText);
  assert.deepEqual(await client.request('textDocument/formatting', { textDocument: { uri: uri(main) }, options: {} }), []);
  client.change(main, 'fn main() {\n');
  assert.equal(await client.request('textDocument/formatting', { textDocument: { uri: uri(main) }, options: {} }), null);
  const restored = settled(client, main, (d) => d.length === 2);
  client.change(main, mainText);
  await restored;
});

await check('the server survives truncated and garbled buffers', async () => {
  for (let cut = 0; cut < mainText.length; cut += 37) {
    const text = mainText.slice(0, cut);
    client.change(main, text);
    const p = position(text + '\n', '\n', 0, Math.max(0, text.split('\n').length - 1));
    await client.at('textDocument/hover', main, p.line, p.character);
    await client.at('textDocument/completion', main, p.line, p.character);
  }
  client.change(main, mainText.replaceAll('{', '}'));
  await client.at('textDocument/definition', main, 3, 4);
  client.change(main, '\u0000ÿþ""""');
  await client.at('textDocument/hover', main, 0, 2);
  assert.equal(client.exited, null);
  const restored = settled(client, main, (d) => d.length === 2);
  client.change(main, mainText);
  await restored;
});

await check('a call reaches the callable, a built type its attached members, a builtin its registration', async () => {
  const dynamic = `${root}/std/ideal/dynamic.evg`;
  const vtable = `${root}/std/ideal/vtable.evg`;
  const dynamicText = readFileSync(dynamic, 'utf8');
  const vtableText = readFileSync(vtable, 'utf8');
  client.open(dynamic, dynamicText);
  client.open(vtable, vtableText);
  const called = await request(client, 'textDocument/definition', dynamic, dynamicText, 'vtable(t, T)', 1);
  assert.equal(called[0].uri, uri(vtable));
  assert.equal(called[0].range.start.line, at(vtableText, 'ideal fn vtable').line);
  const built = await request(client, 'textDocument/definition', dynamic, dynamicText, 'new()', 1);
  assert.equal(built[0].uri, uri(vtable));
  assert.equal(built[0].range.start.line, at(vtableText, 'fn new()').line);
  const builder = `${root}/std/ideal/struct_builder.evg`;
  const builderText = readFileSync(builder, 'utf8');
  client.open(builder, builderText);
  const registered = await request(client, 'textDocument/definition', builder, builderText, 'struct_from(', 1);
  assert.ok(registered[0].uri.endsWith('/compiler/builtins.evg'), JSON.stringify(registered));
  const hover = await request(client, 'textDocument/hover', builder, builderText, 'struct_from(', 1);
  assert.match(hover.contents.value, /`struct_from` is built into the compiler/);
});

await check('an edit to a library file is verified as the library is, its refusal underlined where it stands', async () => {
  const vec = `${root}/std/collections/vec.evg`;
  const original = readFileSync(vec, 'utf8');
  const opening = '\t{\n\t\tif extra <= self.capacity - self.len {';
  assert.ok(original.includes(opening), 'reserve no longer opens as the sabotage expects');
  const broken = original.replace(opening, '\t{\n\t\tself.len += 1;\n\t\tif extra <= self.capacity - self.len {');
  const wrote = at(broken, 'self.len += 1;');
  const waiting = settled(client, vec, (d) => d.some((each) => each.message.includes('length_fits')));
  client.open(vec, broken);
  const diagnostics = await waiting;
  const refused = diagnostics.find((each) => each.message.includes('length_fits'));
  assert.equal(refused.range.start.line, wrote.line);
  assert.equal(refused.range.start.character, wrote.character);
  const restored = settled(client, vec, (d) => !d.some((each) => each.message.includes('length_fits')));
  client.change(vec, original);
  await restored;
});

await check('shutdown and exit', async () => {
  const ended = await client.shutdown();
  assert.equal(ended.code, 0);
});

if (failures.length) {
  console.log(`${failures.length} language server checks failed: ${failures.join(', ')}`);
  process.exit(1);
}
console.log('language server checks pass');

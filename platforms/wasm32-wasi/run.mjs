#!/usr/bin/env -S node --no-warnings
import { readFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import process from 'node:process';
import { WASI } from 'node:wasi';

const given = process.argv.slice(2);
const directory = resolve(given[0] === '--dir' ? given.splice(0, 2)[1] : '.');
if (given.length === 0) {
    console.error('usage: run.mjs [--dir directory] program.wasm [arguments]');
    process.exit(2);
}
const wasi = new WASI({ version: 'preview1', args: given, preopens: { [directory]: directory } });
const module = await WebAssembly.compile(await readFile(given[0]));
const instance = await WebAssembly.instantiate(module, wasi.getImportObject());
process.exitCode = wasi.start(instance);

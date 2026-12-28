// The compiler and the programs it makes are both wasm32-wasi modules, run over the files in
// memory that `wasi.js` gives them. No filesystem, network, or user code evaluated as JavaScript.
import { wasi } from './wasi.js';

export const MAX_OUTPUT = 100_000;

// The compiler marks the function each refusal blames with a line of its own, for the native
// compiler's retries; the page shows only the refusal.
const blame = /^\x01.*\n/gm;

// `target` is the platform to compile for: the page runs only wasm32-wasi, but it can check a
// program for another, such as one that starts threads.
export async function compileSource(compiler, library, source, target = 'wasm32-wasi') {
  const files = new Map([['evergreen', library], ['main.evg', source]]);
  const machine = target === 'x86_64-linux' ? 'x86_64' : 'wasm32';
  const host = wasi({
    args: ['evergreen', 'main.evg', '--machine', machine, '--platform', target, '-o', 'main.wasm'],
    files,
  });
  const instance = await WebAssembly.instantiate(compiler, host.imports);
  const { code, stdout, stderr } = host.start(instance);
  if (code !== 0) return { ok: false, error: (stdout + stderr).replace(blame, '').trimEnd() };
  return { ok: true, module: files.get('main.wasm') };
}

export async function runProgram(bytes) {
  const host = wasi({ args: ['main'], limit: MAX_OUTPUT });
  let output = '';
  try {
    const { instance } = await WebAssembly.instantiate(bytes, host.imports);
    const { code, stdout, stderr } = host.start(instance);
    output = stdout + stderr;
    if (code !== 0) return { output, runtimeError: `main ended with exit code ${code}.`, result: `exit ${code}` };
    return { output, result: '()' };
  } catch (cause) {
    const error = new Error(cause instanceof WebAssembly.RuntimeError
      ? `Execution stopped: ${cause.message}. The program may have reached its call, memory, or execution budget.`
      : cause.message ?? String(cause));
    error.output = (cause.stdout ?? '') + (cause.stderr ?? '') || output;
    throw error;
  }
}

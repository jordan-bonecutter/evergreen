import { compileSource, runProgram } from './runtime.js';

let compiler;
let library;

async function loadCompiler() {
  const [code, carried] = await Promise.all(['./evergreen-compiler.wasm', './evergreen-library.bin'].map(async name => {
    const response = await fetch(new URL(name, import.meta.url));
    if (!response.ok) throw new Error(`Compiler download failed (${response.status}).`);
    return response.arrayBuffer();
  }));
  compiler = await WebAssembly.compile(code);
  library = new Uint8Array(carried);
  self.postMessage({ type: 'ready' });
}

self.onmessage = async ({ data }) => {
  if (data.type === 'check') {
    let error;
    try {
      const compiled = await compileSource(compiler, library, new TextEncoder().encode(data.source), data.target);
      error = compiled.ok ? '' : compiled.error;
    } catch (failure) { error = failure.message ?? String(failure); }
    self.postMessage({ type: 'diagnostics', id: data.id, source: data.source, error });
    return;
  }
  if (data.type !== 'run') return;
  const started = performance.now();
  try {
    const source = new TextEncoder().encode(data.source);
    if (source.length > 100_000) throw new Error('Source exceeds the playground’s 100 KB limit.');
    self.postMessage({ type: 'phase', message: 'Checking proofs and compiling to Wasm…' });
    // Each compilation starts with fresh memory, even after a panic or failure.
    const compiled = await compileSource(compiler, library, source);
    if (!compiled.ok) { self.postMessage({ type: 'result', id: data.id, ok: false, stage: 'verify', error: compiled.error }); return; }
    const checked = Math.round(performance.now() - started);
    self.postMessage({ type: 'phase', message: 'Running compiled WebAssembly…' });
    let execution;
    try { execution = await runProgram(compiled.module); }
    catch (error) { execution = { runtimeError: error.message, output: error.output ?? '' }; }
    const module = compiled.module.slice();
    self.postMessage({
      type: 'result', id: data.id, ok: true, ...execution, checked,
      elapsed: Math.round(performance.now() - started), module: module.buffer,
    }, [module.buffer]);
  } catch (error) {
    self.postMessage({ type: 'result', id: data.id, ok: false, stage: 'compiler', error: error.message ?? String(error) });
  }
};

loadCompiler().catch(error => self.postMessage({ type: 'load-error', error: error.message }));

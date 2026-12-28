// Small live editors for pages with many programs: one compiler Worker shared by all of them,
// asked one thing at a time, and an editor checks itself only once it is seen or touched.
import { highlight } from './highlight.js';
import { diagnosticsOf } from './playground.js';

let worker;
let ready;
let current;
const queue = [];
let counter = 0;

function startWorker() {
  worker = new Worker(new URL('./worker.js', import.meta.url), { type: 'module' });
  ready = new Promise((resolve, reject) => {
    worker.onmessage = ({ data }) => {
      if (data.type === 'ready') resolve();
      else if (data.type === 'load-error') reject(new Error(data.error));
      else if ((data.type === 'result' || data.type === 'diagnostics') && current?.id === data.id) finish(data);
    };
  });
}

function finish(data) {
  clearTimeout(current.timer);
  current.resolve(data);
  current = undefined;
  pump();
}

async function pump() {
  if (current || queue.length === 0) return;
  current = queue.shift();
  try { await ready; } catch (error) { current.resolve({ ok: false, error: error.message }); current = undefined; pump(); return; }
  current.timer = setTimeout(() => {
    worker.terminate();
    startWorker();
    finish({ ok: false, error: 'Stopped after 20 seconds.' });
  }, 20_000);
  worker.postMessage({ type: current.type, id: current.id, source: current.source, target: current.target });
}

// Asks the shared compiler to `check` or `run` a source; a newer ask from the same editor replaces
// one still waiting.
function ask(owner, type, source, target) {
  if (!worker) startWorker();
  for (let i = queue.length - 1; i >= 0; i--) if (queue[i].owner === owner) queue.splice(i, 1)[0].resolve(null);
  return new Promise(resolve => {
    queue.push({ owner, type, source, target, id: ++counter, resolve });
    pump();
  });
}

function element(tag, className, text) {
  const made = document.createElement(tag);
  if (className) made.className = className;
  if (text !== undefined) made.textContent = text;
  return made;
}

// An editor over `source` inside `host`, with Run below it. Returns `set(text, pending)`, which
// replaces the text and shows `pending` until the compiler's own answer arrives.
// A `target` other than wasm32-wasi is checked but not run, since the page runs only wasm32.
export function liveEditor(host, source, caption, target) {
  const frame = element('div', 'live-editor playground');
  const toolbar = element('div', 'toolbar');
  const title = element('span', 'live-caption');
  title.append(element('span', 'file-dot'), document.createTextNode(` ${caption}`));
  const controls = element('div', 'run-controls');
  const reset = element('button', 'button quiet', 'Reset');
  const run = element('button', 'button primary', '▶ Run');
  reset.type = run.type = 'button';
  controls.append(reset);
  if (!target) controls.append(run);
  toolbar.append(title, controls);
  const wrap = element('div', 'editor-wrap');
  const numbers = element('pre');
  numbers.setAttribute('aria-hidden', 'true');
  const layer = element('div', 'editor-layer');
  const painted = element('pre', 'editor-highlight');
  painted.setAttribute('aria-hidden', 'true');
  const text = element('textarea');
  text.spellcheck = false;
  text.setAttribute('autocapitalize', 'off');
  text.setAttribute('autocomplete', 'off');
  text.setAttribute('wrap', 'off');
  text.setAttribute('aria-label', `${caption}, editable`);
  text.value = source;
  layer.append(painted, text);
  wrap.append(numbers, layer);
  const status = element('div', 'status-bar');
  const said = element('span', '', 'Edit the program: it is checked as you type.');
  said.setAttribute('role', 'status');
  status.append(said);
  const output = element('pre', 'live-output');
  output.hidden = true;
  frame.append(toolbar, wrap, status, output);
  host.append(frame);

  let diagnostics = [];
  let timer;
  let seen = false;

  function offsetOf(line, column) {
    const lines = text.value.split('\n');
    if (line < 1 || line > lines.length) return -1;
    return lines.slice(0, line - 1).reduce((sum, row) => sum + row.length + 1, 0) + Math.min(column - 1, lines[line - 1].length);
  }

  function paint() {
    const marks = diagnostics.flatMap(({ line, column }) => {
      const start = offsetOf(line, column);
      if (start < 0) return [];
      const word = /^[\w@]+|^[^\s]/.exec(text.value.slice(start));
      return [[start, start + (word ? word[0].length : 1), 'diagnostic']];
    });
    painted.innerHTML = `${highlight(text.value, marks)}\n`;
    const flagged = new Set(diagnostics.map(({ line }) => line));
    numbers.innerHTML = text.value.split('\n').map((_, i) =>
      flagged.has(i + 1) ? `<span class="has-diagnostic">${i + 1}</span>` : String(i + 1)).join('\n');
    wrap.style.height = `${Math.min(540, Math.max(120, text.value.split('\n').length * 21.6 + 46))}px`;
    painted.scrollTop = numbers.scrollTop = text.scrollTop;
    painted.scrollLeft = text.scrollLeft;
  }

  function show(error) {
    diagnostics = diagnosticsOf(error);
    paint();
    said.textContent = diagnostics.length
      ? `⚠ line ${diagnostics[0].line}: ${diagnostics[0].message}${diagnostics.length > 1 ? ` · ${diagnostics.length - 1} more` : ''}`
      : error ? `⚠ ${error}` : 'Checked as you type · the compiler accepts it';
    said.classList.toggle('is-refused', Boolean(error));
  }

  async function check() {
    const asked = text.value;
    const answer = await ask(frame, 'check', asked, target);
    if (answer && asked === text.value) show(answer.error ?? '');
  }

  function soon() {
    seen = true;
    clearTimeout(timer);
    timer = setTimeout(check, 400);
  }

  text.addEventListener('input', () => { paint(); output.hidden = true; soon(); });
  text.addEventListener('scroll', paint);
  text.addEventListener('keydown', event => {
    if (event.key === 'Tab' && !event.shiftKey && !event.altKey && !event.ctrlKey && !event.metaKey) {
      event.preventDefault();
      text.setRangeText('\t', text.selectionStart, text.selectionEnd, 'end');
      text.dispatchEvent(new Event('input'));
    }
  });
  run.addEventListener('click', async () => {
    const asked = text.value;
    run.disabled = true;
    said.textContent = 'Checking proofs, compiling and running…';
    const answer = await ask(frame, 'run', asked);
    run.disabled = false;
    if (!answer || asked !== text.value) return;
    show(answer.ok ? '' : answer.error ?? '');
    output.hidden = !answer.ok;
    output.textContent = answer.ok ? (answer.output || '(No console output.)') + (answer.runtimeError ? `\n${answer.runtimeError}` : '') : '';
  });
  reset.addEventListener('click', () => set(source));
  // Checked once it comes into view, so a long page does not compile every program at once.
  new IntersectionObserver((entries, observer) => {
    if (entries.some(entry => entry.isIntersecting)) { observer.disconnect(); if (!seen) soon(); }
  }, { rootMargin: '200px' }).observe(frame);
  paint();

  function set(value, pending) {
    text.value = value;
    output.hidden = true;
    diagnostics = [];
    paint();
    if (pending) { said.textContent = `⚠ ${pending.trimEnd()} (checking…)`; said.classList.add('is-refused'); }
    soon();
  }
  return { set, value: () => text.value };
}

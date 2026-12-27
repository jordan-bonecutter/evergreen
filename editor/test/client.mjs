import { spawn } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';

export function uri(path) {
  return pathToFileURL(path).href;
}

export class Client {
  constructor(server, root, options = {}) {
    this.process = spawn(server, [], { stdio: ['pipe', 'pipe', 'pipe'], ...options });
    this.buffer = Buffer.alloc(0);
    this.next = 1;
    this.waiting = new Map();
    this.notifications = [];
    this.listeners = [];
    this.stderr = '';
    this.exited = null;
    this.root = root;
    this.process.stdout.on('data', (chunk) => this.receive(chunk));
    this.process.stderr.on('data', (chunk) => { this.stderr += chunk; });
    this.process.on('exit', (code, signal) => {
      this.exited = { code, signal };
      for (const [, waiter] of this.waiting) {
        waiter.reject(new Error(`server exited (${code ?? signal}) ${this.stderr}`));
      }
      this.waiting.clear();
    });
  }

  receive(chunk) {
    this.buffer = Buffer.concat([this.buffer, chunk]);
    for (;;) {
      const header = this.buffer.indexOf('\r\n\r\n');
      if (header < 0) return;
      const match = /Content-Length: *(\d+)/i.exec(this.buffer.subarray(0, header).toString());
      if (!match) throw new Error('a message without Content-Length');
      const length = Number(match[1]);
      if (this.buffer.length < header + 4 + length) return;
      const body = this.buffer.subarray(header + 4, header + 4 + length).toString();
      this.buffer = this.buffer.subarray(header + 4 + length);
      this.dispatch(JSON.parse(body));
    }
  }

  dispatch(message) {
    if (message.id !== undefined && message.method === undefined) {
      const waiter = this.waiting.get(message.id);
      if (waiter) {
        this.waiting.delete(message.id);
        if (message.error) waiter.reject(new Error(JSON.stringify(message.error)));
        else waiter.resolve(message.result);
      }
      return;
    }
    if (message.id !== undefined) {
      this.send({ jsonrpc: '2.0', id: message.id, result: null });
      return;
    }
    this.notifications.push(message);
    for (const listener of [...this.listeners]) listener(message);
  }

  send(message) {
    const body = Buffer.from(JSON.stringify(message));
    this.process.stdin.write(`Content-Length: ${body.length}\r\n\r\n`);
    this.process.stdin.write(body);
  }

  request(method, params, timeout = 30000) {
    const id = this.next++;
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.waiting.delete(id);
        reject(new Error(`${method} timed out`));
      }, timeout);
      this.waiting.set(id, {
        resolve: (value) => { clearTimeout(timer); resolve(value); },
        reject: (error) => { clearTimeout(timer); reject(error); },
      });
      this.send({ jsonrpc: '2.0', id, method, params });
    });
  }

  notify(method, params) {
    this.send({ jsonrpc: '2.0', method, params });
  }

  diagnostics(path, timeout = 60000) {
    const wanted = uri(path);
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.listeners = this.listeners.filter((l) => l !== listener);
        reject(new Error(`no diagnostics for ${path}`));
      }, timeout);
      const listener = (message) => {
        if (message.method === 'textDocument/publishDiagnostics' && message.params.uri === wanted) {
          clearTimeout(timer);
          this.listeners = this.listeners.filter((l) => l !== listener);
          resolve(message.params.diagnostics);
        }
      };
      this.listeners.push(listener);
    });
  }

  checked(timeout = 60000) {
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error('the check never ended')), timeout);
      const listener = (message) => {
        if (message.method === '$/progress' && message.params.value.kind === 'end') {
          clearTimeout(timer);
          this.listeners = this.listeners.filter((l) => l !== listener);
          resolve(message.params.value.message);
        }
      };
      this.listeners.push(listener);
    });
  }

  async initialize() {
    const result = await this.request('initialize', {
      processId: process.pid,
      rootUri: uri(this.root),
      capabilities: { general: { positionEncodings: ['utf-8', 'utf-16'] }, window: { workDoneProgress: true } },
    });
    this.notify('initialized', {});
    return result;
  }

  open(path, text = readFileSync(path, 'utf8')) {
    this.versions = this.versions ?? new Map();
    this.versions.set(path, 1);
    this.notify('textDocument/didOpen', { textDocument: { uri: uri(path), languageId: 'evergreen', version: 1, text } });
  }

  change(path, text) {
    const version = this.versions.get(path) + 1;
    this.versions.set(path, version);
    this.notify('textDocument/didChange', { textDocument: { uri: uri(path), version }, contentChanges: [{ text }] });
  }

  at(method, path, line, character, extra = {}) {
    return this.request(method, { textDocument: { uri: uri(path) }, position: { line, character }, ...extra });
  }

  async shutdown() {
    if (this.exited) return this.exited;
    await this.request('shutdown', null);
    this.notify('exit', null);
    return new Promise((resolve) => {
      if (this.exited) resolve(this.exited);
      else this.process.on('exit', (code, signal) => resolve({ code, signal }));
    });
  }
}

export function position(text, needle, offset = 0, occurrence = 0) {
  let at = -1;
  for (let i = 0; i <= occurrence; i++) {
    at = text.indexOf(needle, at + 1);
    if (at < 0) throw new Error(`no ${needle}`);
  }
  at += offset;
  const before = text.slice(0, at);
  const line = before.split('\n').length - 1;
  const character = Buffer.byteLength(before.slice(before.lastIndexOf('\n') + 1));
  return { line, character };
}

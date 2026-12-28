// The few WASI preview1 calls an Evergreen wasm32-wasi program imports, over files held in memory.
// Works the same in a Worker and in Node, so the browser and web/check.sh share it.
const SUCCESS = 0;
const BADF = 8;
const INVAL = 28;
const NOENT = 44;
const NOTDIR = 54;
const CREATE = 1;
const DIRECTORY = 2;
const TRUNCATE = 8;
const APPEND = 1;
const PREOPENED = 3;

export class Exit extends Error {
  constructor(code) {
    super(`exited with ${code}`);
    this.code = code;
  }
}

// `files` maps a path to its bytes; files the program writes land there too.
// `limit` caps what stdout and stderr together may hold.
export function wasi({ args, files = new Map(), limit = Infinity }) {
  let memory;
  let written = 0;
  const output = { 1: [], 2: [] };
  const open = new Map();
  let next = PREOPENED + 1;
  const encoder = new TextEncoder();
  const view = () => new DataView(memory.buffer);
  const bytes = () => new Uint8Array(memory.buffer);
  const text = (pointer, length) => new TextDecoder().decode(bytes().subarray(pointer, pointer + length));
  const words = args.map(arg => encoder.encode(`${arg}\0`));
  const folder = path => [...files.keys()].some(name => name.startsWith(`${path}/`));

  function append(file, chunk) {
    const grown = new Uint8Array(file.data.length + chunk.length);
    grown.set(file.data);
    grown.set(chunk, file.data.length);
    file.data = grown;
    files.set(file.path, grown);
  }

  const imports = {
    args_sizes_get(count, size) {
      view().setUint32(count, words.length, true);
      view().setUint32(size, words.reduce((sum, word) => sum + word.length, 0), true);
      return SUCCESS;
    },
    args_get(pointers, buffer) {
      for (const [i, word] of words.entries()) {
        view().setUint32(pointers + 4 * i, buffer, true);
        bytes().set(word, buffer);
        buffer += word.length;
      }
      return SUCCESS;
    },
    fd_write(fd, vectors, count, done) {
      let total = 0;
      for (let i = 0; i < count; i++) {
        const pointer = view().getUint32(vectors + 8 * i, true);
        const length = view().getUint32(vectors + 8 * i + 4, true);
        const chunk = bytes().slice(pointer, pointer + length);
        if (fd === 1 || fd === 2) {
          written += length;
          if (written > limit) throw new Error(`Output exceeded its ${limit / 1000} KB limit.`);
          output[fd].push(chunk);
        } else if (open.has(fd)) {
          append(open.get(fd), chunk);
        } else {
          return BADF;
        }
        total += length;
      }
      view().setUint32(done, total, true);
      return SUCCESS;
    },
    fd_read(fd, vectors, count, done) {
      const file = open.get(fd);
      if (!file) return BADF;
      let total = 0;
      for (let i = 0; i < count; i++) {
        const pointer = view().getUint32(vectors + 8 * i, true);
        const length = view().getUint32(vectors + 8 * i + 4, true);
        const chunk = file.data.subarray(file.at, file.at + length);
        bytes().set(chunk, pointer);
        file.at += chunk.length;
        total += chunk.length;
      }
      view().setUint32(done, total, true);
      return SUCCESS;
    },
    path_open(directory, lookup, pointer, length, flags, rights, inherited, status, result) {
      if (directory !== PREOPENED) return BADF;
      const path = text(pointer, length).replace(/^\.\//, '');
      if (flags & DIRECTORY) {
        if (!folder(path) && path !== '.' && path !== '') return files.has(path) ? NOTDIR : NOENT;
        open.set(next, { path, data: new Uint8Array(), at: 0, folder: true });
      } else {
        if (!files.has(path)) {
          if (!(flags & CREATE)) return folder(path) ? INVAL : NOENT;
          files.set(path, new Uint8Array());
        }
        if (flags & TRUNCATE) files.set(path, new Uint8Array());
        const data = files.get(path);
        open.set(next, { path, data, at: status & APPEND ? data.length : 0 });
      }
      view().setUint32(result, next, true);
      next += 1;
      return SUCCESS;
    },
    fd_close(fd) {
      return open.delete(fd) ? SUCCESS : BADF;
    },
    proc_exit(code) {
      throw new Exit(code);
    },
    clock_time_get(clock, precision, time) {
      const now = clock === 0 ? BigInt(Date.now()) * 1_000_000n : BigInt(Math.round(performance.now() * 1e6));
      view().setBigUint64(time, now, true);
      return SUCCESS;
    },
    random_get(pointer, length) {
      crypto.getRandomValues(bytes().subarray(pointer, pointer + length));
      return SUCCESS;
    },
  };

  const joined = fd => {
    const all = new Uint8Array(output[fd].reduce((sum, chunk) => sum + chunk.length, 0));
    let at = 0;
    for (const chunk of output[fd]) { all.set(chunk, at); at += chunk.length; }
    return new TextDecoder().decode(all);
  };

  return {
    imports: { wasi_snapshot_preview1: imports },
    files,
    // Runs `_start` and gives the exit code with what the program printed.
    start(instance) {
      memory = instance.exports.memory;
      let code = 0;
      try {
        instance.exports._start();
      } catch (error) {
        if (!(error instanceof Exit)) throw Object.assign(error, { stdout: joined(1), stderr: joined(2) });
        code = error.code;
      }
      return { code, stdout: joined(1), stderr: joined(2) };
    },
  };
}

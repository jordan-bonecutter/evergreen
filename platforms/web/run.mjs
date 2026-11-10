import { readFileSync, writeSync } from 'node:fs';
const bytes = readFileSync(process.argv.at(-1));
let instance;
const imports = { evergreen: { console_write(fd, pointer, count) {
  const view = new Uint8Array(instance.exports.memory.buffer, Number(pointer), Number(count));
  writeSync(Number(fd), view);
  return 0n;
} } };
({ instance } = await WebAssembly.instantiate(bytes, imports));
try {
  const value = instance.exports.main();
  process.exit(Number(BigInt.asIntN(32, value)) & 255);
} catch (error) {
  process.stderr.write(`evergreen: ${error.message}\n`);
  process.exit(101);
}

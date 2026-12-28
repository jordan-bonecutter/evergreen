// Builds web/dist: the site, the compiler compiled to wasm32-wasi by an Evergreen compiler, and the
// library that compiler reads in place of the files a checkout would give it.
// usage: node web/build.mjs [path/to/evergreen-compiler]   (default build/stage2)
import { spawnSync } from 'node:child_process';
import { cpSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import path from 'node:path';

const web = path.dirname(fileURLToPath(import.meta.url));
const root = path.dirname(web);
const compiler = path.resolve(process.argv[2] ?? process.env.EVG_COMPILER ?? path.join(root, 'build/stage2'));
const work = path.join(root, 'build/web');
const dist = path.join(web, 'dist');

function run(program, ...args) {
  const result = spawnSync(program, args, { stdio: 'inherit', cwd: root });
  if (result.error) throw result.error;
  if (result.status !== 0) process.exit(result.status ?? 1);
}

// The compiler's own main forks a child per attempt to gather every failing function, which a
// page cannot do; the page's compiler makes one attempt, and leaves out `evergreen get`, whose
// git and processes a page does not have either.
function browserSource(into) {
  rmSync(into, { recursive: true, force: true });
  cpSync(path.join(root, 'compiler'), into, { recursive: true });
  for (const unused of ['getter.evg', 'git.evg']) rmSync(path.join(into, unused));
  const main = path.join(into, 'main.evg');
  let text = readFileSync(main, 'utf8');
  for (const name of ['close', 'dup2', 'fork', 'pipe2', 'wait4']) {
    text = text.replace(`use platform::system::${name};\n`, '');
  }
  text = text.replace('use getter::get_module;\n', '').replace('use starter::start_module;\n', '');
  const start = text.indexOf('fn main() {');
  const end = text.indexOf('\nfn split(');
  if (start < 0 || end < 0) throw new Error('compiler/main.evg no longer has the `fn main` then `fn split` this build replaces');
  text = `${text.slice(0, start)}fn main() {\n\tcompile(Options::read(), Vec<usize>::new());\n}\n${text.slice(end)}`;
  writeFileSync(main, text);
}

mkdirSync(work, { recursive: true });
browserSource(path.join(work, 'compiler'));
rmSync(dist, { recursive: true, force: true });
cpSync(path.join(web, 'public'), dist, { recursive: true });
run(compiler, path.join(work, 'compiler/main.evg'), '--machine', 'wasm32', '--platform', 'wasm32-wasi',
  '-o', path.join(dist, 'evergreen-compiler.wasm'));

// The library rides behind the compiler as a bundle with its length and mark, which is how a
// native compiler carries it; the worker hands these bytes to the page's compiler as its own file.
run(compiler, 'compiler/bundler', '-o', path.join(work, 'bundler'));
run(path.join(work, 'bundler'), '.', path.join(work, 'library.bundle'));
const bundle = readFileSync(path.join(work, 'library.bundle'));
const carried = Buffer.alloc(bundle.length + 16);
bundle.copy(carried);
carried.writeBigUInt64LE(BigInt(bundle.length), bundle.length);
carried.writeBigUInt64LE(0x4C444E5542475645n, bundle.length + 8);
writeFileSync(path.join(dist, 'evergreen-library.bin'), carried);

// Crop only the SVG page bounds; preserve the original drawing and its colors.
const logo = readFileSync(path.join(root, 'logo.svg'), 'utf8')
  .replace('viewBox="0 0 210 297"', 'viewBox="20 28 160 222"');
writeFileSync(path.join(dist, 'logo.svg'), logo);
// The favicon has its own square backdrop; page logos retain transparency.
const paths = [...logo.matchAll(/<path\b[\s\S]*?\/>/g)]
  .map(([element]) => element.replace(/\s+(?:inkscape|sodipodi):[\w-]+="[^"]*"/g, ''))
  .join('\n');
writeFileSync(path.join(dist, 'favicon.svg'), `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256">
  <rect width="256" height="256" rx="44" fill="white"/>
  <svg x="40" y="16" width="176" height="224" viewBox="20 28 160 222">${paths}</svg>
</svg>\n`);
console.log(`Built Evergreen website: ${dist} (${readdirSync(dist).length} files)`);

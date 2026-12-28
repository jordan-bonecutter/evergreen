// Runs every site program web/check.sh laid out through the page's own compiler, the wasm32
// build in web/dist, and holds it to the same words.
// usage: node web/check-browser.mjs web/public web/dist build/web/lessons
import { readFileSync, readdirSync, existsSync } from 'node:fs';
const [from, dist, out] = process.argv.slice(2);
const { compileSource, runProgram } = await import(`${from}/runtime.js`);
const compiler = await WebAssembly.compile(readFileSync(`${dist}/evergreen-compiler.wasm`));
const library = new Uint8Array(readFileSync(`${dist}/evergreen-library.bin`));
let wrong = 0;
for (const track of readdirSync(out)) {
	for (const lesson of readdirSync(`${out}/${track}`)) {
		for (const kind of readdirSync(`${out}/${track}/${lesson}`)) {
			const folder = `${out}/${track}/${lesson}/${kind}`;
			const expected = readdirSync(folder)
				.filter(name => name.startsWith('expected.'))
				.map(name => readFileSync(`${folder}/${name}`, 'utf8'));
			const native = existsSync(`${folder}/native`);
			const compiled = await compileSource(compiler, library, readFileSync(`${folder}/main.evg`), native ? 'x86_64-linux' : undefined);
			let said;
			if (existsSync(`${folder}/refuses`)) said = compiled.ok ? '(it compiled)' : `${compiled.error}\n`;
			else if (!compiled.ok) said = compiled.error;
			else if (native) said = null;
			else {
				const ran = await runProgram(compiled.module).catch(error => ({ output: error.message, runtimeError: 'stopped' }));
				said = ran.runtimeError ? `${ran.output}${ran.runtimeError}` : existsSync(`${folder}/runs`) ? null : ran.output;
			}
			if (said !== null && !expected.includes(said)) {
				wrong += 1;
				console.log(`${track}/${lesson}/${kind}: the browser's compiler said\n${said}\ninstead of\n${expected.join('or\n')}`);
			}
		}
	}
}
process.exit(wrong === 0 ? 0 : 1);

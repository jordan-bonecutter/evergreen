#!/usr/bin/env bash
# inputs: web/public/lessons.js web/public/examples.js web/public/showcase.js web/check.sh std/**
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=$(realpath "${1:?usage: check.sh path/to/evergreen-compiler [web/dist]}")
dist=${2:+$(realpath "$2")}
target=(--machine wasm32 --platform wasm32-wasi)
run=(node --no-warnings "$here/../platforms/wasm32-wasi/run.mjs")
root=$(cd "$here/.." && pwd)
out=$root/build/web/lessons
rm -rf "$out"
mkdir -p "$out"
node --input-type=module - "$here/public" "$out" "$root" <<'EOF' || exit 1
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
const [from, to, root] = process.argv.slice(2);
function program(folder, source, outputs, refusal, target) {
	mkdirSync(folder, { recursive: true });
	writeFileSync(`${folder}/main.evg`, source);
	if (target === 'x86_64-linux') writeFileSync(`${folder}/native`, '');
	if (refusal !== undefined) {
		writeFileSync(`${folder}/refuses`, '');
		writeFileSync(`${folder}/expected.0`, refusal);
	} else if (outputs === undefined) {
		writeFileSync(`${folder}/runs`, '');
	} else {
		outputs.forEach((text, i) => writeFileSync(`${folder}/expected.${i}`, text));
	}
}
for (const track of ['lessons']) {
	const { lessons } = await import(`${from}/${track}.js`);
	for (const lesson of lessons) {
		const outputs = lesson.expected.outputs ?? [lesson.expected.output];
		const started = lesson.starterOutput === undefined ? outputs : [lesson.starterOutput];
		program(`${to}/${track}/${lesson.id}/starter`, lesson.starter, started, lesson.refusal);
		program(`${to}/${track}/${lesson.id}/solution`, lesson.solution, outputs);
	}
}
const { exhibits } = await import(`${from}/showcase.js`);
for (const exhibit of exhibits) {
	for (const [i, part] of exhibit.parts.entries()) {
		const shown = part.program;
		const folder = `${to}/showcase/${exhibit.id}-${i + 1}`;
		if (shown) {
			const outputs = shown.output === undefined ? undefined : [shown.output];
			program(`${folder}/shown`, shown.source, outputs, shown.refusal, shown.target);
			if (shown.twin !== undefined) {
				const twinned = shown.twinOutput === undefined ? undefined : [shown.twinOutput];
				program(`${folder}/twin`, shown.twin, twinned, shown.twinRefusal, shown.target);
			}
		}
		for (const { path, excerpt } of part.library ?? []) {
			if (!readFileSync(`${root}/${path}`, 'utf8').includes(excerpt)) {
				console.log(`showcase/${exhibit.id}: its excerpt is no longer the text of ${path}`);
				process.exitCode = 1;
			}
		}
	}
}
const { examples, refusals } = await import(`${from}/examples.js`);
for (const [name, source] of Object.entries(examples)) {
	program(`${to}/examples/${name}/source`, source, undefined, refusals[name]);
}
EOF
matches() {
	local each
	for each in "$2"/expected.*; do
		cmp -s "$1" "$each" && return 0
	done
	return 1
}
failed=0
count=0
for folder in "$out"/*/*/*/; do
	name=${folder#"$out"/}
	name=${name%/}
	count=$((count + 1))
	aimed=("${target[@]}")
	running=("${run[@]}" program)
	if [ -e "$folder/native" ]; then
		aimed=(--machine x86_64 --platform x86_64-linux)
		running=(./program)
	fi
	if [ -e "$folder/refuses" ]; then
		if (cd "$folder" && ! "$compiler" main.evg --root "$root" "${aimed[@]}" -o program > said 2>&1) &&
			matches "$folder/said" "$folder"; then
			continue
		fi
		echo "$name: expected the refusal"
		cat "$folder"/expected.*
	else
		if (cd "$folder" && "$compiler" main.evg --root "$root" "${aimed[@]}" -o program > said 2>&1) &&
			(cd "$folder" && "${running[@]}" > printed 2>&1) &&
			{ [ -e "$folder/runs" ] || matches "$folder/printed" "$folder"; }; then
			continue
		fi
		echo "$name: expected it to compile and print"
		cat "$folder"/expected.* 2> /dev/null || true
	fi
	echo "but the compiler and program said"
	cat "$folder/said" "$folder/printed" 2> /dev/null || true
	failed=$((failed + 1))
done
if [ -n "$dist" ] && ! node "$here/check-browser.mjs" "$here/public" "$dist" "$out"; then
	failed=$((failed + 1))
fi
if [ "$failed" -ne 0 ]; then
	echo "$failed of $count site programs do not do what the site says"
	exit 1
fi
echo "web ok: all $count site programs compile for wasm32 and print what their lesson says, or refuse in its words${dist:+, natively and in the browser compiler}"

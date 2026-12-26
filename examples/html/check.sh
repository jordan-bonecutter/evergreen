#!/usr/bin/env bash
# inputs: examples/html/** platforms/wasm32-web/*.mjs tool:node examples/ui_native/*.ttf
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
mkdir -p "$root/build/html"
(cd "$root" && awk 'FNR == 1 { printf "\f%s\n", FILENAME } { print }' examples/html/todo/message.evg examples/html/todo/todo.evg) > "$root/build/html/std.txt"
for example in counter todo stopwatch shuffle docs; do
	program=$root/build/html/$example.wasm
	(cd "$here/$example" && "$compiler" main.evg --machine wasm32 --platform wasm32-web --root "$root" ${CHECK:+--check} -o "$program")
	node --no-warnings "$root/platforms/wasm32-web/run.mjs" "$program" "$here/$example/script" | cmp - "$here/$example/expected"
done
(cd "$here/docs" && "$compiler" doc.evg --root "$root" ${CHECK:+--check} -o "$root/build/html/doc")
(cd "$root" && build/html/doc examples::html::todo::todo examples/html/todo/message.evg) | cmp - "$here/docs/native"
echo "html ok"

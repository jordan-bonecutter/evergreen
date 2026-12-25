#!/usr/bin/env bash
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
mkdir -p "$root/build/ui"
(cd "$root" && awk 'FNR == 1 { printf "\f%s\n", FILENAME } { print }' examples/ui/todo/message.evg examples/ui/todo/todo.evg) > "$root/build/ui/std.txt"
for example in counter todo stopwatch shuffle docs dashboard swipe faces layers slide reach canvas; do
	program=$root/build/ui/$example.wasm
	(cd "$here/$example" && "$compiler" main.evg --machine wasm32 --platform wasm32-web --root "$root" ${CHECK:+--check} -o "$program")
	node --no-warnings "$root/platforms/wasm32-web/run.mjs" "$program" "$here/$example/script" | cmp - "$here/$example/expected"
done
(cd "$here/docs" && "$compiler" doc.evg --root "$root" ${CHECK:+--check} -o "$root/build/ui/doc")
(cd "$root" && build/ui/doc examples::ui::todo::todo examples/ui/todo/message.evg) | cmp - "$here/docs/native"
echo "ui ok"

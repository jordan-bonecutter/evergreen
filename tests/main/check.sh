#!/usr/bin/env bash
# inputs: tests/main/** platforms/wasm32-wasi/*.mjs platforms/wasm32-web/*.mjs tool:node tool:qemu-aarch64 tool:qemu-aarch64-static
set -eu
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
out=$root/build/main
mkdir -p "$out"
transcript() {
	local status=0
	"$@" > "$out/stdout" 2> "$out/stderr" || status=$?
	cat "$out/stdout"
	echo "stderr:"
	cat "$out/stderr"
	echo "status $status"
}
"$compiler" "$here/count.evg" -o "$out/count"
"$compiler" "$here/count.evg" --machine wasm32 --platform wasm32-wasi -o "$out/count.wasm"
"$compiler" "$here/web.evg" --machine wasm32 --platform wasm32-web -o "$out/web.wasm"
"$compiler" "$here/count.evg" --machine aarch64 --platform android/aarch64 -o "$out/count.arm"
transcript "$out/count" 3 | cmp - "$here/ok.out"
transcript "$out/count" 12 | cmp - "$here/err.out"
"$compiler" "$here/tried.evg" -o "$out/tried"
transcript "$out/tried" 3 | cmp - "$here/ok.out"
transcript "$out/tried" 12 | cmp - "$here/err.out"
transcript node --no-warnings "$root/platforms/wasm32-wasi/run.mjs" "$out/count.wasm" 3 | cmp - "$here/ok.out"
transcript node --no-warnings "$root/platforms/wasm32-wasi/run.mjs" "$out/count.wasm" 12 | cmp - "$here/err.out"
transcript node --no-warnings "$root/platforms/wasm32-web/run.mjs" "$out/web.wasm" | cmp - "$here/web.out"
arm=$(command -v qemu-aarch64 || command -v qemu-aarch64-static || true)
if [ -n "$arm" ]; then
	transcript "$arm" "$out/count.arm" 3 | cmp - "$here/ok.out"
	transcript "$arm" "$out/count.arm" 12 | cmp - "$here/err.out"
fi
echo "main ok: a main that gives an error writes it and exits with 1"

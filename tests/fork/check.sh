#!/usr/bin/env bash
# inputs: tests/fork/** tool:qemu-aarch64 tool:qemu-aarch64-static tool:qemu-arm tool:qemu-arm-static
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
out=$root/build/fork
mkdir -p "$out"
"$compiler" "$here/fork.evg" --check -o "$out/fork"
"$compiler" "$here/fork.evg" --platform android/x86_64 --check -o "$out/fork.android"
"$compiler" "$here/fork.evg" --machine aarch64 --platform android/aarch64 --check -o "$out/fork.arm"
"$out/fork" | cmp - "$here/fork.out"
"$out/fork.android" | cmp - "$here/fork.out"
"$compiler" "$here/fork.evg" --machine arm32 --platform arm32-linux --check -o "$out/fork.arm32"
arm=$(command -v qemu-aarch64 || command -v qemu-aarch64-static || true)
if [ -n "$arm" ]; then
	"$arm" "$out/fork.arm" | cmp - "$here/fork.out"
	echo "fork ok: a copy keeps its snapshot, answers through a pipe and is killed, waited for or let go, on x86_64 and aarch64"
else
	echo "fork ok: x86_64; aarch64 compiles, not run: no qemu-aarch64"
fi
arm32=$(command -v qemu-arm || command -v qemu-arm-static || true)
if [ -n "$arm32" ]; then
	"$arm32" "$out/fork.arm32" | cmp - "$here/fork.out"
	echo "fork ok: on arm32 too, a copy keeps its snapshot, answers through a pipe and is killed, waited for or let go"
else
	echo "fork ok: arm32 compiles, not run: no qemu-arm"
fi

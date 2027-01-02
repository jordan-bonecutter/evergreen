#!/usr/bin/env bash
# inputs: tests/mapping/** tool:qemu-aarch64 tool:qemu-aarch64-static tool:qemu-arm tool:qemu-arm-static
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
out=$root/build/mapping
mkdir -p "$out"
"$compiler" "$here/mapping.evg" --check -o "$out/mapping"
"$compiler" "$here/mapping.evg" --machine aarch64 --platform android/aarch64 --check -o "$out/mapping.arm"
"$out/mapping" | cmp - "$here/mapping.out"
"$compiler" "$here/mapping.evg" --machine arm32 --platform arm32-linux --check -o "$out/mapping.arm32"
arm=$(command -v qemu-aarch64 || command -v qemu-aarch64-static || true)
if [ -n "$arm" ]; then
	"$arm" "$out/mapping.arm" | cmp - "$here/mapping.out"
	echo "mapping ok: x86_64 and aarch64 map a memfd read-only and unmap it when dropped"
else
	echo "mapping ok: x86_64 maps a memfd read-only and unmaps it when dropped; aarch64 compiles, not run: no qemu-aarch64"
fi
arm32=$(command -v qemu-arm || command -v qemu-arm-static || true)
if [ -n "$arm32" ]; then
	"$arm32" "$out/mapping.arm32" | cmp - "$here/mapping.out"
	echo "mapping ok: on arm32 too, a memfd is mapped read-only and unmapped when dropped"
else
	echo "mapping ok: arm32 compiles, not run: no qemu-arm"
fi

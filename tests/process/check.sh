#!/usr/bin/env bash
# inputs: tests/process/** tool:cc tool:qemu-aarch64 tool:qemu-aarch64-static tool:qemu-arm tool:qemu-arm-static
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
out=$root/build/process
mkdir -p "$out"
export EVERGREEN_PROCESS=inherited
"$compiler" "$here/process.evg" --check -o "$out/process"
"$compiler" "$here/process.evg" --platform android/x86_64 --check -o "$out/process.android"
"$compiler" "$here/process.evg" --machine aarch64 --platform android/aarch64 --check -o "$out/process.arm"
"$compiler" "$here/process.evg" --machine x86_64/shared --platform x86_64-linux/shared --check -o "$out/libprocess.so"
"$compiler" "$here/process.evg" --machine x86_64/shared --platform android/x86_64/shared --check -o "$out/libprocess.android.so"
"$compiler" "$here/process.evg" --machine aarch64/shared --platform android/aarch64/shared --check -o "$out/libprocess.arm64.so"
"$out/process" | cmp - "$here/process.out"
"$out/process.android" | cmp - "$here/process.out"
"$compiler" "$here/process.evg" --machine arm32 --platform arm32-linux --check -o "$out/process.arm32"
arm=$(command -v qemu-aarch64 || command -v qemu-aarch64-static || true)
if [ -n "$arm" ]; then
	"$arm" "$out/process.arm" | cmp - "$here/process.out"
	echo "process ok: x86_64 and aarch64 executables fork and exec"
else
	echo "process ok: x86_64 executables fork and exec; aarch64 compiles, not run: no qemu-aarch64"
fi
arm32=$(command -v qemu-arm || command -v qemu-arm-static || true)
if [ -n "$arm32" ]; then
	"$arm32" "$out/process.arm32" | cmp - "$here/process.out"
	echo "process ok: on arm32 too, an executable forks and execs"
else
	echo "process ok: arm32 compiles, not run: no qemu-arm"
fi
if [ "$(uname -m)" = x86_64 ] && command -v cc > /dev/null; then
	cc -O1 -o "$out/host" "$here/host.c" -ldl
	"$out/host" "$out/libprocess.so" | cmp - "$here/process.out"
	echo "process ok: a shared object spawns through libc's posix_spawn with libc's environ"
else
	echo "process shared object not run: no cc"
fi

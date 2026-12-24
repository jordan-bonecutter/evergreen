#!/usr/bin/env bash
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
out=$root/build/shared
mkdir -p "$out"
source "$here/freestanding.sh"
"$compiler" "$here/main.evg" --root "$root" --machine x86_64/shared --platform x86_64-linux/shared --check -o "$out/libevergreen.so"
"$compiler" "$here/main.evg" --root "$root" --machine aarch64 --platform aarch64-android/shared --check -o "$out/libevergreen.arm64.so"
if [ "$(uname -m)" = x86_64 ] && command -v cc > /dev/null; then
	cc -O1 -o "$out/host" "$here/host.c" -ldl
	"$out/host" "$out/libevergreen.so" | cmp - "$here/expected"
	echo "shared ok: C loads an x86_64 object with dlopen, calls it and is called by it"
else
	echo "shared x86_64 object not run: no cc"
fi
if freestanding "$out/host.arm64" "$here/host.c" "$here/loader.c" "$here/libc.c"; then
	qemu-aarch64 "$out/host.arm64" "$out/libevergreen.arm64.so" | cmp - "$here/expected"
	echo "shared ok: C compiled for arm64 loads an arm64 object, calls it and is called by it"
else
	echo "shared arm64 object not run: no clang, lld or qemu-aarch64"
fi

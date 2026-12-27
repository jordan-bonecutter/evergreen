#!/usr/bin/env bash
# inputs: tests/shared/** tool:cc tool:clang tool:ld.lld tool:qemu-aarch64 env:ANDROID_HOME
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
out=$root/build/shared
mkdir -p "$out"
source "$here/freestanding.sh"
"$compiler" "$here/main.evg" --root "$root" --machine x86_64/shared --platform x86_64-linux/shared --check -o "$out/libevergreen.so"
"$compiler" "$here/main.evg" --root "$root" --machine aarch64/shared --platform android/aarch64/shared --check -o "$out/libevergreen.arm64.so"
refused() {
	local source=tests/shared/$1
	shift
	(cd "$root" && { "$compiler" "$source" "$@" -o "$out/refused" 2>&1 || true; } | cmp - "${source%.evg}.err")
}
for source in "$here"/reject/*.evg; do
	refused "reject/$(basename "$source")" --machine x86_64/shared --platform x86_64-linux/shared
	refused "reject/$(basename "$source")" --machine aarch64/shared --platform android/aarch64/shared
done
for source in "$here"/plain/*.evg; do
	refused "plain/$(basename "$source")" --machine aarch64 --platform android/aarch64
done
for source in "$here"/activity/*.evg; do
	refused "activity/$(basename "$source")" --machine aarch64/shared --platform android/aarch64/shared/native_activity
done
echo "shared ok: raw operations are refused outside a trusted function"
if [ "$(uname -m)" = x86_64 ] && command -v cc > /dev/null; then
	cc -O1 -pthread -o "$out/host" "$here/host.c" -ldl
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

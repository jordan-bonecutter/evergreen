#!/usr/bin/env bash
# inputs: tests/arm32/shared/** tests/shared/reject/** tests/shared/loader.c tests/shared/loader.h tests/shared/libc.c tests/shared/freestanding.sh tool:clang tool:ld.lld tool:qemu-arm env:ANDROID_HOME
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../../.." && pwd)
out=$root/build/arm32-shared
mkdir -p "$out"
source "$root/tests/shared/freestanding.sh"
"$compiler" "$here/main.evg" --root "$here/root" --root "$root" --machine arm32/shared --platform aeli --check -o "$out/libaeli.so"
refused() {
	(cd "$root" && { "$compiler" "$1" --machine arm32/shared --platform android/arm32/shared -o "$out/refused" 2>&1 || true; } | cmp - "${1%.evg}.err")
}
for source in "$root"/tests/shared/reject/*.evg; do
	refused "tests/shared/reject/$(basename "$source")"
done
for source in "$here"/reject/*.evg; do
	refused "tests/arm32/shared/reject/$(basename "$source")"
done
echo "arm32 shared ok: an armeabi-v7a object is built from a platform of the test's own root, and what C cannot be given is refused"
if freestanding32 "$out/host" "$here/host.c" "$root/tests/shared/loader.c" "$root/tests/shared/libc.c"; then
	qemu-arm "$out/host" "$out/libaeli.so" | cmp - "$here/expected"
	echo "arm32 shared ok: C compiled as Thumb for the soft-float ABI loads the object, reads its datum, calls it and is called by it"
else
	echo "arm32 shared object not run: no clang, lld or qemu-arm"
fi

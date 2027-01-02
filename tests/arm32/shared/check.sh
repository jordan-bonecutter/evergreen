#!/usr/bin/env bash
# inputs: tests/arm32/shared/** tests/shared/reject/** tests/shared/loader.c tests/shared/loader.h tests/shared/libc.c tool:clang tool:ld.lld tool:qemu-arm env:ANDROID_HOME
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../../.." && pwd)
out=$root/build/arm32-shared
mkdir -p "$out"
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
linker=$(command -v ld.lld || ls "${ANDROID_HOME:-$HOME/Android/Sdk}"/build-tools/*/lld-bin/lld 2> /dev/null | tail -1)
if ! command -v qemu-arm > /dev/null || ! command -v clang > /dev/null || [ -z "$linker" ]; then
	echo "arm32 shared object not run: no clang, lld or qemu-arm"
	exit 0
fi
flags="--target=armv7a-linux-gnueabi -march=armv7ve -mfloat-abi=softfp -mfpu=neon -ffreestanding -fno-stack-protector -O1 -DFREESTANDING"
clang $flags -marm -c "$root/tests/shared/loader.c" -o "$out/loader.o"
clang $flags -mthumb -c "$root/tests/shared/libc.c" -o "$out/libc.o"
clang $flags -mthumb -c "$here/host.c" -o "$out/host.o"
"$linker" -flavor gnu -static -o "$out/host" "$out/loader.o" "$out/libc.o" "$out/host.o"
qemu-arm "$out/host" "$out/libaeli.so" | cmp - "$here/expected"
echo "arm32 shared ok: C compiled as Thumb for the soft-float ABI loads the object, reads its datum, calls it and is called by it"

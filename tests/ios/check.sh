#!/usr/bin/env bash
# inputs: tests/ios/** tests/shared/freestanding.sh tool:llvm-objdump tool:clang tool:ld.lld tool:qemu-aarch64 env:ANDROID_HOME
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
out=$root/build/ios
mkdir -p "$out"
source "$root/tests/shared/freestanding.sh"
"$compiler" "$here/hello.evg" --root "$root" --machine aarch64/shared --platform ios/aarch64 --check -o "$out/hello"
"$compiler" "$here/objc.evg" --root "$root" --machine aarch64/shared --platform ios/aarch64 --check -o "$out/objc"
if command -v llvm-objdump > /dev/null; then
	llvm-objdump --macho --private-headers --bind "$out/hello" > "$out/hello.txt"
	while read -r wanted; do
		grep -Eq -- "$wanted" "$out/hello.txt" || { echo "FAIL ios: hello has no line like: $wanted"; exit 1; }
	done < "$here/wanted"
fi
if freestanding "$out/dyld" "$here/host.c" "$here/dyld.c" "$here/libsystem.c" "$here/objc.c" "$here/uikit.c" "$here/gles.c"; then
	qemu-aarch64 "$out/dyld" summary "$out/hello" | cmp - "$here/summary"
	qemu-aarch64 "$out/dyld" run "$out/hello" given "$out/kept" | cmp - "$here/expected"
	qemu-aarch64 "$out/dyld" run "$out/objc" | cmp - "$here/objc.out"
	echo "ios ok: a stand-in for dyld written in C reads the Mach-O back, binds it and runs it"
	echo "ios ok: Evergreen sends Objective-C messages checked against their type encodings and defines a class whose methods are typed C entries"
elif command -v clang > /dev/null && command -v qemu-aarch64 > /dev/null && { command -v ld.lld > /dev/null || ls "${ANDROID_HOME:-$HOME/Android/Sdk}"/build-tools/*/lld-bin/lld > /dev/null 2>&1; }; then
	echo "FAIL ios: the stand-in for dyld does not build"
	exit 1
else
	echo "ios compiles; not run: no clang, lld or qemu-aarch64"
fi

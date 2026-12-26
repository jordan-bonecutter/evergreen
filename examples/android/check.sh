#!/usr/bin/env bash
# inputs: examples/android/** tests/shared/** tool:llvm-readelf tool:clang tool:ld.lld tool:qemu-aarch64 env:ANDROID_HOME
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
out=$root/build/android
mkdir -p "$out"
source "$root/tests/shared/freestanding.sh"
(cd "$here" && "$compiler" main.evg --root "$root" --machine aarch64/shared --platform android/aarch64/shared/native_activity ${CHECK:+--check} -o "$out/libmain.so")
if command -v llvm-readelf > /dev/null; then
	llvm-readelf -h -l -d -r --dyn-syms "$out/libmain.so" > "$out/libmain.txt"
	while read -r wanted; do
		grep -Eq -- "$wanted" "$out/libmain.txt" || { echo "FAIL android: libmain.so has no line like: $wanted"; exit 1; }
	done < "$here/wanted"
	if grep -Eq 'RWE|TEXTREL' "$out/libmain.txt"; then
		echo "FAIL android: libmain.so has memory that is writable and executable"
		exit 1
	fi
fi
if freestanding "$out/host" "$here/host.c" "$root/tests/shared/loader.c" "$root/tests/shared/libc.c"; then
	qemu-aarch64 "$out/host" "$out/libmain.so" | cmp - "$here/expected"
	echo "android ok: a stand-in for Android written in C loads libmain.so and drives the activity"
	(cd "$here" && "$compiler" confused.evg --root "$root" --machine aarch64/shared --platform android/aarch64/shared/native_activity ${CHECK:+--check} -o "$out/libconfused.so")
	qemu-aarch64 "$out/host" "$out/libconfused.so" | cmp - "$here/confused.expected"
	echo "android ok: a program that serves a second app type never has the first one's record read as the second's"
else
	echo "android compiles; not run: no clang, lld or qemu-aarch64"
fi

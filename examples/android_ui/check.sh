#!/usr/bin/env bash
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
out=$root/build/android_ui
mkdir -p "$out/system/fonts"
source "$root/tests/shared/freestanding.sh"
(cd "$here" && "$compiler" main.evg --root "$root" --machine aarch64/shared --platform android/aarch64/shared/native_activity ${CHECK:+--check} -o "$out/libmain.so")
if command -v llvm-readelf > /dev/null; then
	llvm-readelf -h -l -d -r --dyn-syms "$out/libmain.so" > "$out/libmain.txt"
	while read -r wanted; do
		grep -Eq -- "$wanted" "$out/libmain.txt" || { echo "FAIL android_ui: libmain.so has no line like: $wanted"; exit 1; }
	done < "$here/wanted"
	if grep -Eq 'RWE|TEXTREL' "$out/libmain.txt"; then
		echo "FAIL android_ui: libmain.so has memory that is writable and executable"
		exit 1
	fi
fi
if freestanding "$out/host" "$here/host.c" "$root/tests/shared/loader.c" "$root/tests/shared/libc.c"; then
	cp "$root/examples/ui_native/LiberationSans-Regular.ttf" "$out/system/fonts/DroidSans.ttf"
	qemu-aarch64 -L "$out" "$out/host" "$out/libmain.so" | cmp - "$here/expected"
	echo "android_ui ok: a stand-in for Android records the GL calls of the dashboard's frames, a tap, a timer, a byte on stdin, a rotation, a hold and the fall it animates, swipes and a cancelled swipe"
else
	echo "android_ui compiles; not run: no clang, lld or qemu-aarch64"
fi

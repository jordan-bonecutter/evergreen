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
	qemu-aarch64 -L "$out" "$out/host" "$out/libmain.so" 320 > "$out/dense.trace"
	awk '/^-- vsync$/ { vsyncs++; next } /^swap/ && vsyncs == 1 { exit } vsyncs == 1' "$out/dense.trace" | cmp - "$here/dense"
	echo "android_ui ok: a stand-in for Android records the GL calls of the first frame at density 320 and of the dashboard's frames, a tap, a timer, a byte on stdin, a rotation, a hold and the fall it animates, swipes and a cancelled swipe, a live picture on an external texture under a fade drawn by its own masked program beside a box drawn by the masked plain program, touches on it in its units, the picture dropped and its slot made again, two fingers on it reported apart by their ids, and a hold by a second finger beside a touch"
else
	echo "android_ui compiles; not run: no clang, lld or qemu-aarch64"
fi
(cd "$here" && "$compiler" web.evg --root "$root" --machine wasm32 --platform wasm32-web ${CHECK:+--check} -o "$out/web.wasm")
node --no-warnings "$root/platforms/wasm32-web/run.mjs" "$out/web.wasm" "$here/web.script" > "$out/web.out"
[ "$(grep -cx 'no grow in a stack' "$out/web.out")" = 1 ] || { echo "FAIL android_ui: the web page did not print once that a grow is in a stack"; exit 1; }
sed -n '/^frame 16$/,/^<main>/s/^  //p' "$out/web.out" > "$out/web.frame"
awk '/^-- vsync$/ { vsyncs++; next } /^swap/ && vsyncs == 1 { exit } vsyncs == 1 && !/^log /' "$here/expected" > "$out/android.frame"
cmp "$out/android.frame" "$out/web.frame"
echo "android_ui ok on the web: the same page gives the same GL calls of its first frame under node as on the stand-in for Android"

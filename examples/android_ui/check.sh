#!/usr/bin/env bash
# inputs: examples/android_ui/** examples/ui_native/LiberationSans-Regular.ttf tests/shared/** platforms/wasm32-web/*.mjs tool:llvm-readelf tool:clang tool:ld.lld tool:qemu-aarch64 tool:node env:ANDROID_HOME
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
	qemu-aarch64 -L "$out" "$out/host" "$out/libmain.so" | tee "$out/android.trace" | cmp - "$here/expected"
	read -r top bottom sum < <(sed -n 's/^the dashboard.s first atlas upload: rows \([0-9]*\) to \([0-9]*\), \(-*[0-9]*\)$/\1 \2 \3/p' "$root/examples/ui_native/strokes.out")
	grep -m1 '^glTexSubImage2D' "$out/android.trace" | grep -qx "glTexSubImage2D 3553 0 0 $top 512 $((bottom - top)) 6406 5121 $sum" || { echo "FAIL android_ui: the first atlas rows uploaded are not the software renderer's, strokes included"; exit 1; }
	awk '/^-- vsync$/ { n++; taking = 1; next } /^swap/ { taking = 0 } taking { frame[n] = frame[n] $0 "\n" } /^glReadPixels/ && n != last { reads++; last = n; if (reads == 2) at = n } END { exit !(at && frame[at - 1] == frame[at + 1]) }' "$out/android.trace" || { echo "FAIL android_ui: the frame after the second frame that samples differs from the frame before it"; exit 1; }
	qemu-aarch64 -L "$out" "$out/host" "$out/libmain.so" 320 > "$out/dense.trace"
	awk '/^-- vsync$/ { vsyncs++; next } /^swap/ && vsyncs == 1 { exit } vsyncs == 1' "$out/dense.trace" | cmp - "$here/dense"
	echo "android_ui ok: a stand-in for Android records the GL calls of the first frame at density 320 and of the dashboard's frames, its first atlas upload, strokes included, the rows and checksum the software renderer drew from, a tap, a timer, a byte on stdin, a rotation, a hold and the fall it animates, swipes and a cancelled swipe, a live picture on an external texture under a fade drawn by its own masked program beside a box drawn by the masked plain program, touches on it in its units, samples of it asked in update and read back after the frame's draw through the renderer's pool and plain external program, one asked before its first frame, a second replacing the first and sized anew so the old target is swept, each flipped top to bottom and taken once, the frame after the second sampling frame the same as the one before it, and samples refused with no GL call past the cap, of no size, of an empty, negative or outside region, with no context and by a dead handle, streamed UYVY frames beside it uploaded once a frame after each show, only the newest of two, again on a new context and never after they are dropped, the picture dropped and its slot made again, two fingers on it reported apart by their ids,, a hold by a second finger beside a touch, and an every on the page counting two ticks then leaving it"
else
	echo "android_ui compiles; not run: no clang, lld or qemu-aarch64"
fi
cp "$root/examples/ui_native/LiberationSans-Regular.ttf" "$out/font.ttf"
(cd "$here" && "$compiler" web --root "$root" --machine wasm32 --platform wasm32-web ${CHECK:+--check} -o "$out/web.wasm")
node --no-warnings "$root/platforms/wasm32-web/run.mjs" "$out/web.wasm" "$here/web.script" > "$out/web.out"
[ "$(grep -cx 'no grow in a stack' "$out/web.out")" = 1 ] || { echo "FAIL android_ui: the web page did not print once that a grow is in a stack"; exit 1; }
sed -n '/^frame 16$/,/^<main>/s/^  //p' "$out/web.out" > "$out/web.frame"
awk '/^-- vsync$/ { vsyncs++; next } /^swap/ && vsyncs == 1 { exit } vsyncs == 1 && !/^log /' "$here/expected" > "$out/android.frame"
cmp "$out/android.frame" "$out/web.frame"
echo "android_ui ok on the web: the same page gives the same GL calls of its first frame under node as on the stand-in for Android"

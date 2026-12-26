#!/usr/bin/env bash
# inputs: tests/windows/** tool:cc tool:llvm-readobj tool:wine
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
out=$root/build/windows
mkdir -p "$out"
for program in hello system; do
	"$compiler" "$here/$program.evg" --root "$root" --machine x86_64 --platform x86_64-windows --check -o "$out/$program.exe"
done
"$compiler" "$here/hello.evg" --root "$root" --machine x86_64/v3 --platform x86_64-windows --check -o "$out/hello-v3.exe"
if command -v llvm-readobj > /dev/null; then
	llvm-readobj --file-headers --sections --coff-imports "$out/hello.exe" > "$out/hello.txt"
	while read -r wanted; do
		grep -Eq -- "$wanted" "$out/hello.txt" || { echo "FAIL windows: hello.exe has no line like: $wanted"; exit 1; }
	done < "$here/wanted"
fi
system() {
	local run=("$@")
	rm -rf "$out/place" && mkdir "$out/place"
	printf 'piped in' | EVERGREEN_WINDOWS='grüne Fichte' "${run[@]}" "$out/system.exe" "$out/place" 'two words' 'q"uote' 'back\slash' '' > "$out/system.txt" || [ $? = 7 ]
	cmp "$out/system.txt" "$here/system.out"
}
if [ "$(uname -m)" = x86_64 ] && command -v cc > /dev/null; then
	cc -O1 -fPIE -pie -o "$out/loader" "$here/loader.c"
	"$out/loader" summary "$out/hello.exe" | cmp - "$here/summary"
	"$out/loader" run "$out/hello.exe" | cmp - "$here/hello.out"
	"$out/loader" run "$out/hello-v3.exe" | cmp - "$here/hello.out"
	system "$out/loader" run
	"$out/loader" line "$out/system.exe" "system.exe $out/place a\\\\\\\"b \"c\"\"d\" e\\\\\\\\\"f g\" \"h\\i\"" < /dev/null > "$out/line.txt" || [ $? = 7 ]
	head -4 "$out/line.txt" | cmp - "$here/line.out"
	echo "windows ok: a stand-in for the Windows loader and kernel32 written in C reads the PE back, checks every import and the Win64 calls, and runs it"
else
	echo "windows compiles; stand-in not run: no x86_64 cc"
fi
if command -v wine > /dev/null; then
	export WINEPREFIX=$out/wine WINEDEBUG=-all
	unset DISPLAY WAYLAND_DISPLAY
	wine "$out/hello.exe" | tr -d '\r' | cmp - "$here/hello.out"
	echo "windows ok: hello runs under wine"
else
	echo "windows not run under wine: no wine"
fi

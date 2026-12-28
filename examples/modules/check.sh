#!/usr/bin/env bash
# inputs: examples/modules/**
set -eu
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
out=$root/build/modules
rm -rf "$out"
mkdir -p "$out/fresh"
cd "$root"
"$compiler" examples/modules/shapes ${CHECK:+--check} -o "$out/main"
"$out/main" | cmp - "$here/main.out"
"$compiler" examples/modules/shapes/perimeter ${CHECK:+--check} -o "$out/perimeter"
"$out/perimeter" | cmp - "$here/perimeter.out"
"$compiler" examples/modules/unused ${CHECK:+--check} -o "$out/unused"
"$out/unused" | cmp - "$here/unused.out"
for program in nest nest/middle nest/middle/inner; do
	"$compiler" "examples/modules/$program" ${CHECK:+--check} -o "$out/nest"
	"$out/nest"
done | cmp - "$here/nest.out"
for program in inside collision lone/alone.evg lone/asks.evg; do
	if "$compiler" "examples/modules/refused/$program" -o "$out/refused" 2>&1; then
		echo "FAIL modules: refused/$program compiles"
		exit 1
	fi
done | cmp - "$here/refused.err"
if "$compiler" examples/modules/twice -o "$out/twice" 2> "$out/twice.err"; then
	echo "FAIL modules: two files of one directory declare the same name and it compiles"
	exit 1
fi
cmp "$out/twice.err" "$here/twice.err"
cd "$out/fresh"
"$compiler" mod init
"$compiler" . --root "$root" ${CHECK:+--check} -o "$out/fresh/program"
"$out/fresh/program" | cmp - /dev/null
if "$compiler" mod init 2> /dev/null; then
	echo "FAIL modules: mod init wrote over a main.evg"
	exit 1
fi
echo "modules ok: the files of a directory are one module, main.evg runs when the directory is named, a subdirectory names the root package main::, a nested main.evg is rooted at the outermost one, a file main never calls into is still checked, a lone file takes in nothing of its directory, a name declared twice is refused, and mod init starts a program"

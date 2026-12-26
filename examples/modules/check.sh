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
"$compiler" examples/modules/shapes/perimeter.evg ${CHECK:+--check} -o "$out/perimeter"
"$out/perimeter" | cmp - "$here/perimeter.out"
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
echo "modules ok: the files of a directory are one module, main.evg runs when the directory is named, a name declared twice is refused, and mod init starts a program"

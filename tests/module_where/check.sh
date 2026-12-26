#!/usr/bin/env bash
# inputs: tests/module_where/**
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
out=$root/build/module_where
rm -rf "$out"
mkdir -p "$out"
cp "$here/main.evg" "$here/held.evg" "$out"
{
	printf 'const FILLER = ['
	for _ in $(seq 1110); do
		printf '[], '
	done
	echo '];'
} > "$out/filler.evg"
cd "$out"
"$compiler" main.evg --root "$root" --check -o held
[ "$(./held)" = 14 ]
echo "module_where ok: a where in one file of a module is not read in another file's scope"

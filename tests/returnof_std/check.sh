#!/usr/bin/env bash
# inputs: tests/returnof_std/** core/** std/** machines/** platforms/**
set -eu
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
fake=$root/build/returnof_std
rm -rf "$fake"
mkdir -p "$fake/std"
for entry in core machines platforms; do
	ln -s "$root/$entry" "$fake/$entry"
done
for entry in "$root"/std/*; do
	ln -s "$entry" "$fake/std/$(basename "$entry")"
done
cp "$here/probe.evg" "$fake/std/probe.evg"
if "$compiler" "$here/main.evg" --root "$fake" -o "$fake/main" 2> "$fake/err"; then
	echo "FAIL returnof_std: returnof in std compiled"
	exit 1
fi
sed "s|$fake/||" "$fake/err" | cmp - "$here/err.out"
echo "returnof_std ok: returnof in std is refused"

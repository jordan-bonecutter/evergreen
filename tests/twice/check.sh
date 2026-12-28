#!/usr/bin/env bash
# inputs: tests/twice/** core/** std/** machines/** platforms/**
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
out=$root/build/twice
rm -rf "$out"
mkdir -p "$out"
cp -r "$root/core" "$root/std" "$root/machines" "$root/platforms" "$here"/*.evg "$here/shapes" "$here/link_first" "$out"
cp -r "$here/calls" "$out/std/calls"
ln -s shapes "$out/link"
ln -s std "$out/library"
cd "$out"
for home in . "$out"; do
	for first in main.evg link_first; do
		"$compiler" "$first" --root "$home" --check -o linked
		./linked | cmp - "$here/linked.out"
	done
	for first in place act; do
		"$compiler" "${first}_first.evg" --root "$home" --check -o called
		./called | cmp - "$here/called.out"
	done
	for place in "" "$out/" ./std/../; do
		"$compiler" --library --root "$home" "${place}std/calls/place.evg" std/calls/act.evg
		"$compiler" --library --root "$home" "${place}std/calls/act.evg" std/calls/place.evg
		"$compiler" --library --root "$home" "${place}std/collections/vec.evg" "$out/std/collections/vec.evg" library/collections/vec.evg
		"$compiler" --library --root "$home" "${place}platforms/parts/linux_x86_64/system.evg"
	done
	"$compiler" --library --root "$home" --platform android/x86_64 platforms/parts/linux_x86_64/system.evg platforms/android/../parts/linux_x86_64/system.evg
done
echo "twice ok: a file reached by two names is one module"

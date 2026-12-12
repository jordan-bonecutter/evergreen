#!/usr/bin/env bash
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(dirname "$here")
compiler=${EVG:-$root/seed/target/debug/seed}
out=$root/build/tests
mkdir -p "$out"
failed=0
for source in "$here"/*.evg; do
	name=$(basename "$source" .evg)
	if ! "$compiler" "$source" -o "$out/$name"; then
		echo "FAIL $name: does not compile"
		failed=1
	elif ! "$out/$name" | cmp -s - "$here/$name.out"; then
		echo "FAIL $name: wrong output"
		failed=1
	fi
done
[ "$failed" = 0 ] && echo "all tests pass"
exit "$failed"

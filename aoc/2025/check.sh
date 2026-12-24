#!/usr/bin/env bash
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(dirname "$(dirname "$here")")
compiler=${EVG:-$root/build/stage1}
out=$root/build/aoc
mkdir -p "$out"
failed=0
for day in "$here"/day[0-9][0-9]; do
	name=$(basename "$day")
	if ! "$compiler" "$day/evg/main.evg" ${CHECK:+--check} -o "$out/$name"; then
		echo "FAIL $name: does not compile"
		failed=1
		continue
	fi
	for answers in "$day"/*.answers; do
		input=${answers%.answers}.txt
		[ -f "$input" ] || continue
		if ! "$out/$name" "$input" | cmp -s - "$answers"; then
			echo "FAIL $name: wrong answer for $(basename "$input")"
			failed=1
		fi
	done
done
[ "$failed" = 0 ] && echo "all days pass"
exit "$failed"

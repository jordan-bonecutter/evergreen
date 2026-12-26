#!/usr/bin/env bash
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(dirname "$(dirname "$here")")
cd "$root"
source tests/cache.sh
compiler=${EVG:-$root/build/stage1}
out=$root/build/aoc
mkdir -p "$out"
failed=0
solved() {
	local compiler=$1 day=$2 name answers input failed=0
	name=$(basename "$day")
	shift 2
	if ! "$compiler" "$day/evg/main.evg" "$@" -o "$out/$name"; then
		echo "FAIL $name: does not compile"
		return 1
	fi
	for answers in "$day"/*.answers; do
		input=${answers%.answers}.txt
		[ -f "$input" ] || continue
		if ! "$out/$name" "$input" | cmp -s - "$answers"; then
			echo "FAIL $name: wrong answer for $(basename "$input")"
			failed=1
		fi
	done
	return "$failed"
}
for day in aoc/2025/day[0-9][0-9]; do
	cached "$day" "glob $day/*.answers" "glob $day/*.txt" -- solved "$compiler" "$day" ${CHECK:+--check} || failed=1
done
[ "$failed" = 0 ] && echo "all days pass"
exit "$failed"

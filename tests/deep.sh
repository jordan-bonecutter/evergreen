#!/usr/bin/env bash
# inputs:
set -u
cd "$(dirname "${BASH_SOURCE[0]}")/.."
compiler=${EVG:-build/stage2}
mkdir -p build/tests
failed=0

implications() {
	echo "fn f(x: isize, y: isize, z: isize) -> isize"
	for ((i = 0; i < $1; i++)); do
		echo "    where x * y + $i <= z => x * y + $((i + 1)) <= z"
	done
	echo "    where x * y <= z"
	echo "    ensures x * y + $(($1 + 1)) <= z"
	printf '{\n    0\n}\n\nfn main() {}\n'
}

squares() {
	printf 'fn f(x0: isize'
	for ((i = 1; i <= $1; i++)); do
		printf ', x%d: isize' "$i"
	done
	echo ") -> isize"
	for ((i = 1; i <= $1; i++)); do
		echo "    where x$i == x$((i - 1)) * x$((i - 1))"
	done
	echo "    where x0 == x1"
	echo "    ensures x$1 == x0 + 1"
	printf '{\n    0\n}\n\nfn main() {}\n'
}

refused() {
	local name=$1 count=$2 column=$3 cause=$4 source=build/tests/deep_$1.evg
	"$name" "$count" > "$source"
	local expected="$source:$((count + 5)):5: cannot prove the \`ensures\` at $source:$((count + 3)):$column; $cause"
	if [ "$("$compiler" "$source" -o "build/tests/deep_$name" 2>&1)" != "$expected" ]; then
		echo "FAIL deep/$name: not refused with: $expected"
		failed=1
	fi
}

refused implications 20000 27 'nothing known rules out `z` == 0 and `x` == 1 and `y` == -20000'
refused squares 10000 20 'it is false here: `x0` == 0'
[ "$failed" = 0 ] && echo "deep facts are refused"
exit "$failed"

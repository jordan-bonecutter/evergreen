#!/usr/bin/env bash
set -u
cd "$(dirname "${BASH_SOURCE[0]}")/.."
compiler=${EVG:-build/stage1}
out=build/tests
mkdir -p "$out"
failed=0
for source in tests/*.evg; do
	name=$(basename "$source" .evg)
	if ! "$compiler" "$source" --check -o "$out/$name"; then
		echo "FAIL $name: does not compile"
		failed=1
	elif ! "$out/$name" | cmp -s - "tests/$name.out"; then
		echo "FAIL $name: wrong output"
		failed=1
	fi
done
for source in tests/check/*.evg; do
	name=$(basename "$source" .evg)
	if ! "$compiler" "$source" --check -o "$out/check_$name" || ! "$out/check_$name" | cmp -s - "tests/check/$name.out"; then
		echo "FAIL check/$name"
		failed=1
	fi
done
for source in tests/reject/*.evg; do
	name=$(basename "$source" .evg)
	if "$compiler" "$source" -o "$out/$name" 2>&1 | cmp -s - "tests/reject/$name.err"; then
		continue
	fi
	echo "FAIL reject/$name: wrong error"
	failed=1
done
if ! "$compiler" compiler/prover_test.evg -o "$out/prover" || ! "$out/prover" > /dev/null; then
	echo "FAIL prover"
	failed=1
fi
[ "$failed" = 0 ] && echo "all tests pass"
exit "$failed"

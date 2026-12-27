#!/usr/bin/env bash
set -u
cd "$(dirname "${BASH_SOURCE[0]}")/.."
source tests/cache.sh
compiler=${EVG:-build/stage1}
out=build/tests
mkdir -p "$out/untouched"
failed=0
program() {
	if ! "$1" "tests/$2.evg" --check -o "$out/$2"; then
		echo "FAIL $2: does not compile"
		return 1
	fi
	if ! "$out/$2" | cmp -s - "tests/$2.out"; then
		echo "FAIL $2: wrong output"
		return 1
	fi
}
checked() {
	if ! "$1" "tests/check/$2.evg" --check -o "$out/check_$2" || ! "$out/check_$2" | cmp -s - "tests/check/$2.out"; then
		echo "FAIL check/$2"
		return 1
	fi
}
refused() {
	rm -f "$out/untouched/$2"
	if ! "$1" "tests/reject/$2.evg" -o "$out/$2" 2>&1 | cmp -s - "tests/reject/$2.err"; then
		echo "FAIL reject/$2: wrong error"
		return 1
	fi
	if [ -n "${EVG_INPUTS:-}" ] && ! grep -q '^proofs ' "$EVG_INPUTS"; then
		: > "$out/untouched/$2"
	fi
}
refused_on() {
	local flags
	read -r -a flags < "tests/reject/$2/flags"
	if ! "$1" "tests/reject/$2/$3.evg" "${flags[@]}" -o "$out/$2_$3" 2>&1 | cmp -s - "tests/reject/$2/$3.err"; then
		echo "FAIL reject/$2/$3: wrong error"
		return 1
	fi
}
prover() {
	if ! "$1" compiler/prover_test -o "$out/prover" || ! "$out/prover" > /dev/null; then
		echo "FAIL prover"
		return 1
	fi
}
paired() {
	local file
	for file in "$1"/*."$2" "$1"/*."$3"; do
		[ -e "$file" ] || continue
		case $file in
		*."$2") [ -e "${file%.*}.$3" ] || { echo "FAIL $file: no ${file%.*}.$3 beside it"; failed=1; } ;;
		*) [ -e "${file%.*}.$2" ] || { echo "FAIL $file: no ${file%.*}.$2 beside it, so nothing runs it"; failed=1; } ;;
		esac
	done
}
paired tests evg out
paired tests/check evg out
paired tests/reject evg err
for flags in tests/reject/*/flags; do
	paired "$(dirname "$flags")" evg err
done
for source in tests/*.evg; do
	name=$(basename "$source" .evg)
	cached "tests/$name" "file tests/$name.out" -- program "$compiler" "$name" || failed=1
done
for source in tests/check/*.evg; do
	name=$(basename "$source" .evg)
	cached "tests/check/$name" "file tests/check/$name.out" -- checked "$compiler" "$name" || failed=1
done
for source in tests/reject/*.evg; do
	name=$(basename "$source" .evg)
	cached "tests/reject/$name" "file tests/reject/$name.err" -- refused "$compiler" "$name" || failed=1
done
for flags in tests/reject/*/flags; do
	target=$(basename "$(dirname "$flags")")
	for source in "tests/reject/$target"/*.evg; do
		name=$(basename "$source" .evg)
		cached "tests/reject/$target/$name" "file tests/reject/$target/$name.err" "file $flags" -- refused_on "$compiler" "$target" "$name" || failed=1
	done
done
cached tests/prover -- prover "$compiler" || failed=1
[ "$failed" = 0 ] && echo "all tests pass"
exit "$failed"

#!/usr/bin/env bash
# inputs: tests/folds.evg machines/**
set -u
cd "$(dirname "${BASH_SOURCE[0]}")/.."
compiler=${EVG:-build/stage2}
mkdir -p build/tests
failed=0

unfolded() {
	local machine=$1 platform=$2
	shift 2
	comm -23 \
		<(awk '/_op\(/ { op = FNR } /fold: / { print FILENAME ":" op }' "$@" | sort -u) \
		<("$compiler" tests/folds.evg --folds --machine "$machine" --platform "$platform" -o build/tests/folds.listed |
			sed 's/^.*machines\//machines\//' | cut -d: -f1,2 | sort -u)
}

narrowed() {
	local file
	for file in machines/x86_64/*.evg; do
		[ -e "machines/x86_64/v3/$(basename "$file")" ] || echo "$file"
	done
	ls machines/x86_64/v3/*.evg
}

report() {
	local machine=$1 line
	while read -r line; do
		echo "FAIL folds: no row of tests/folds.evg makes $machine fold $line"
		failed=1
	done
}

report x86_64 < <(unfolded x86_64 x86_64-linux machines/x86_64/*.evg)
report x86_64/v3 < <(unfolded x86_64/v3 x86_64-linux $(narrowed))
ciphered() {
	local file
	for file in $(narrowed); do
		[ -e "machines/x86_64/v3/aes/$(basename "$file")" ] || echo "$file"
	done
	ls machines/x86_64/v3/aes/*.evg
}
report x86_64/v3/aes < <(unfolded x86_64/v3/aes x86_64-linux $(ciphered))
report wasm32 < <(unfolded wasm32 wasm32-wasi machines/wasm32/*.evg)
[ "$failed" = 0 ] && echo "every fold has a row"
exit "$failed"

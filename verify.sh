#!/usr/bin/env bash
set -e
set -o pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"
all=
if [ "${1:-}" = --all ]; then
	all=1
fi
cargo build --release --quiet --manifest-path seed/Cargo.toml
mkdir -p build/wasm
commit=$(git diff --quiet 2>/dev/null && git diff --cached --quiet 2>/dev/null && git rev-parse HEAD 2>/dev/null | cut -c1-32 || true)
./seed/target/release/seed compiler/main.evg --stamp $commit -o build/stage1
rm -f build/*.proofs build/aarch64/*.proofs
./build/stage1 compiler/bundler -o build/bundler
./build/bundler . build/library.bundle
./build/stage1 compiler/main.evg --bundle build/library.bundle --stamp $commit -o build/stage2
source tests/cache.sh
cache_setup "$all" build/stage2
timed=(editor/test examples/async_http/check.sh examples/async_fetch/check.sh)
lanes=()
groups=()
needs=()
tail=()
lane() {
	local word each
	for word; do
		for each in "${timed[@]}"; do
			if [ "$word" = "$each" ]; then
				tail+=("$(printf '%q ' "$@")")
				return
			fi
		done
	done
	lanes+=("$(printf '%q ' "$@")")
	groups+=("${#lanes[@]}")
	needs+=("${needed:-}")
}
shards() {
	local count=$1 shard group=$((${#lanes[@]} + 1))
	shift
	for ((shard = 0; shard < count; shard++)); do
		lanes+=("EVG_TEST_SHARD=$shard/$count $(printf '%q ' "$@")")
		groups+=("$group")
		needs+=("${needed:-}")
	done
}
quell() {
	local kid kids
	kill -STOP "$1" 2> /dev/null || return 0
	kids=$(pgrep -P "$1" || true)
	for kid in $kids; do
		quell "$kid"
	done
	kill -TERM "$1" 2> /dev/null || true
	kill -CONT "$1" 2> /dev/null || true
}
ready() {
	local index each
	for ((index = 0; index < limit; index++)); do
		[ -z "${started[$index]+set}" ] || continue
		for ((each = 0; each < limit; each++)); do
			if [ -n "${needs[index]}" ] && [ "${groups[each]}" = "${needs[index]}" ] && [ -z "${status[each]+set}" ]; then
				continue 2
			fi
		done
		REPLY=$index
		return 0
	done
	return 1
}
drain() {
	local jobs=${VERIFY_JOBS:-4} shown=0 limit=${#lanes[@]} ended code index last failed=
	local -A running=() started=()
	local status=()
	rm -rf build/lanes
	mkdir -p build/lanes
	while :; do
		while [ "${#running[@]}" -lt "$jobs" ] && ready; do
			(eval "${lanes[REPLY]}") > "build/lanes/$REPLY" 2>&1 &
			running[$!]=$REPLY
			started[$REPLY]=1
		done
		[ "${#running[@]}" != 0 ] || break
		code=0
		wait -n -p ended "${!running[@]}" || code=$?
		index=${running[$ended]}
		unset "running[$ended]"
		status[index]=$code
		if [ "$code" != 0 ] && [ "$index" -lt "$limit" ]; then
			last=$index
			while [ "$((last + 1))" -lt "$limit" ] && [ "${groups[last + 1]}" = "${groups[index]}" ]; do
				last=$((last + 1))
			done
			limit=$((last + 1))
			for ended in "${!running[@]}"; do
				if [ "${running[$ended]}" -ge "$limit" ]; then
					quell "$ended"
				fi
			done
		fi
		while [ "$shown" -lt "$limit" ] && [ "${status[shown]:-}" = 0 ]; do
			cat "build/lanes/$shown"
			shown=$((shown + 1))
		done
	done
	for ((index = shown; index < limit; index++)); do
		cat "build/lanes/$index"
		if [ -z "$failed" ] && [ "${status[index]}" != 0 ]; then
			failed=$index
		fi
	done
	[ -z "$failed" ] || return "${status[failed]}"
}
trap 'for each in $(jobs -p); do quell "$each"; done' EXIT
trap 'exit 143' TERM INT
fixed() {
	./build/stage2 compiler/main.evg --bundle build/library.bundle --stamp $1 --check -o build/stage3
	cmp build/stage2 build/stage3
	echo "fixed point"
}
suite() {
	EVG=build/stage2 bash "$@"
}
lsp() {
	./build/stage2 compiler/lsp --bundle build/library.bundle --check -o build/evergreen-lsp.next
	mv build/evergreen-lsp.next build/evergreen-lsp
}
editor() {
	env -u EVG_INPUTS node editor/test/lsp.test.mjs build/evergreen-lsp &&
		env -u EVG_INPUTS node editor/test/roots.test.mjs build/evergreen-lsp &&
		env -u EVG_INPUTS node editor/test/resolution.test.mjs build/evergreen-lsp &&
		env -u EVG_INPUTS node editor/test/bounds.test.mjs build/evergreen-lsp
}
grammar() {
	if command -v tree-sitter > /dev/null; then
		cached_script editor/test/grammar.sh bash editor/test/grammar.sh
	else
		echo "editor grammar skipped: no tree-sitter"
	fi
}
bash tests/docs.sh
formatted() {
	git ls-files '*.evg' | grep -v 'tests/reject\|tests/fmt\|tests/teaching' | xargs ./build/stage2 fmt --check
	./build/stage2 compiler/fmt -o build/fmt-check
	cached_script tests/fmt/check.sh bash tests/fmt/check.sh "$PWD/build/stage2" "$PWD/build/fmt-check"
}
wasm() {
	./build/stage2 "tests/$1.evg" --machine wasm32 --platform wasm32-wasi --check -o "build/wasm/$1.wasm" &&
		node --no-warnings platforms/wasm32-wasi/run.mjs "build/wasm/$1.wasm" | cmp - "tests/$1.out"
}
wasm_tests() {
	local source name
	for source in tests/*.evg; do
		name=$(basename "$source" .evg)
		cached "wasm/$name" "file tests/$name.out" "glob platforms/wasm32-wasi/*.mjs" "tool node" -- wasm "$name"
	done
	echo "wasm tests pass"
}
wide() {
	./build/stage2 "tests/$1.evg" --machine x86_64/v3 --check -o "build/x86_64-v3/$1" &&
		"build/x86_64-v3/$1" | cmp - "tests/$1.out"
}
wide_tests() {
	local source name day
	mkdir -p build/x86_64-v3/v3
	for source in tests/*.evg; do
		name=$(basename "$source" .evg)
		cached "x86_64-v3/$name" "file tests/$name.out" -- wide "$name"
	done
	for source in tests/v3/*.evg; do
		name=v3/$(basename "$source" .evg)
		cached "x86_64-v3/$name" "file tests/$name.out" -- wide "$name"
	done
	for day in aoc/2025/day*/evg; do
		name=$(basename "$(dirname "$day")")
		cached "x86_64-v3/$name" -- ./build/stage2 "$day/main.evg" --machine x86_64/v3 --check -o "build/x86_64-v3/$name"
	done
	echo "x86_64/v3 tests pass"
}
cipher() {
	./build/stage2 "tests/$1.evg" --machine x86_64/v3/aes --check -o "build/x86_64-v3-aes/$1" &&
		"build/x86_64-v3-aes/$1" | cmp - "tests/$1.out"
}
cipher_tests() {
	local source name
	mkdir -p build/x86_64-v3-aes
	for source in tests/crypto_*.evg tests/tls_*.evg tests/folds.evg tests/byte_order.evg; do
		name=$(basename "$source" .evg)
		cached "x86_64-v3-aes/$name" "file tests/$name.out" -- cipher "$name"
	done
	echo "x86_64/v3/aes tests pass"
}
arm() {
	./build/stage2 "tests/$1.evg" --machine aarch64 --platform android/aarch64 --check -o "build/aarch64/$1" &&
		{ [ -z "$2" ] || "$2" "build/aarch64/$1" | cmp - "tests/$1.out"; }
}
arm_tests() {
	local source name day
	for source in tests/*.evg; do
		name=$(basename "$source" .evg)
		cached "aarch64/$name" "file tests/$name.out" "tool qemu-aarch64" "tool qemu-aarch64-static" -- arm "$name" "$1"
	done
	for day in aoc/2025/day[0-9][0-9]; do
		name=$(basename "$day")
		cached "aarch64/$name" -- ./build/stage2 "$day/evg/main.evg" --machine aarch64 --platform android/aarch64 --check -o "build/aarch64/$name"
	done
}
arm32() {
	./build/stage2 "tests/$1.evg" --machine arm32 --platform arm32-linux --check -o "build/arm32/$1" &&
		{ [ -z "$2" ] || "$2" "build/arm32/$1" | cmp - "tests/$1.out"; }
}
arm32_day() {
	local day=$1 name answers input
	name=$(basename "$day")
	./build/stage2 "$day/evg/main.evg" --machine arm32 --platform arm32-linux --check -o "build/arm32/$name" || return 1
	[ -n "$2" ] || return 0
	for answers in "$day"/*.answers; do
		input=${answers%.answers}.txt
		[ -f "$input" ] || continue
		"$2" "build/arm32/$name" "$input" | cmp - "$answers" || return 1
	done
}
arm32_tests() {
	local source name day
	mkdir -p build/arm32/check
	for source in tests/*.evg tests/check/*.evg; do
		name=${source#tests/}
		name=${name%.evg}
		cached "arm32/$name" "file tests/$name.out" "tool qemu-arm" "tool qemu-arm-static" -- arm32 "$name" "$1"
	done
	for day in aoc/2025/day[0-9][0-9]; do
		cached "arm32/$(basename "$day")" "glob $day/*.answers" "glob $day/*.txt" "tool qemu-arm" "tool qemu-arm-static" -- arm32_day "$day" "$1"
	done
}
compiler32() {
	./build/stage2 compiler/main.evg --machine arm32 --platform arm32-linux --check -o build/arm32/evergreen &&
		"$1" build/arm32/evergreen compiler/main.evg --root "$PWD" --bundle build/library.bundle --stamp $2 -o build/arm32/stage2 &&
		cmp build/arm32/stage2 build/stage2
}
arm32_compiler() {
	if [ -n "$1" ]; then
		cached arm32/compiler "file build/stage2" "tool qemu-arm" "tool qemu-arm-static" -- compiler32 "$1" "$2"
		echo "arm32 tests pass and the arm32 compiler builds the same x86_64 compiler"
	else
		./build/stage2 compiler/main.evg --machine arm32 --platform arm32-linux --check -o build/arm32/evergreen
		echo "arm32 tests compile; not run: no qemu-arm"
	fi
}
compiler() {
	./build/stage2 compiler/main.evg --machine aarch64 --platform android/aarch64 --check -o build/aarch64/evergreen &&
		"$1" build/aarch64/evergreen compiler/main.evg --root "$PWD" --bundle build/library.bundle --stamp $2 -o build/aarch64/stage2 &&
		cmp build/aarch64/stage2 build/stage2
}
arm_compiler() {
	if [ -n "$1" ]; then
		cached aarch64/compiler "file build/stage2" "tool qemu-aarch64" "tool qemu-aarch64-static" -- compiler "$1" "$2"
		echo "aarch64 tests pass and the aarch64 compiler builds the same x86_64 compiler"
	else
		./build/stage2 compiler/main.evg --machine aarch64 --platform android/aarch64 --check -o build/aarch64/evergreen
		echo "aarch64 tests compile; not run: no qemu-aarch64"
	fi
}
example() {
	CHECK=1 cached_script "$1" bash "$1" "$PWD/build/stage2"
}
scripted() {
	EVG=build/stage2 cached_script "$1" bash "$1"
}
encodings() {
	if command -v llvm-mc > /dev/null && command -v llvm-objcopy > /dev/null; then
		EVG=build/stage2 cached_script tests/aarch64/encodings.sh bash tests/aarch64/encodings.sh
		EVG=build/stage2 cached_script tests/arm32/encodings.sh bash tests/arm32/encodings.sh
	else
		echo "aarch64 and arm32 encodings skipped: no llvm-mc"
	fi
}
lacking=
for flag in avx2 bmi1 bmi2 fma movbe abm f16c; do
	grep -qw "$flag" /proc/cpuinfo || lacking=$flag
done
plain=$lacking
for flag in aes pclmulqdq; do
	grep -qw "$flag" /proc/cpuinfo || plain=$flag
done
mkdir -p build/aarch64 build/arm32
arm=$(command -v qemu-aarch64 || command -v qemu-aarch64-static || true)
arm32=$(command -v qemu-arm || command -v qemu-arm-static || true)
lane fixed "$commit"
shards 3 suite tests/run.sh
needed=${groups[-1]} shards 2 suite tests/proofs.sh
lane arm_tests "$arm"
lane arm32_tests "$arm32"
lane wasm_tests
if [ -z "$lacking" ]; then
	lane wide_tests
else
	echo "x86_64/v3 tests skipped: this processor has no $lacking"
fi
if [ -z "$plain" ]; then
	lane cipher_tests
else
	echo "x86_64/v3/aes tests skipped: this processor has no $plain"
fi
lane arm_compiler "$arm" "$commit"
lane arm32_compiler "$arm32" "$commit"
lane suite tests/library.sh
for example in examples/rattle/*/check.sh examples/*/check.sh; do
	lane example "$example"
done
for check in shared arm32/shared net mapping main root zone process fork twice ios windows returnof_std module_where trait_identity trait_home ml_dsa teaching symbols; do
	lane cached_script "tests/$check/check.sh" bash "tests/$check/check.sh" "$PWD/build/stage2"
done
lane lsp
lane formatted
lane grammar
lane scripted tests/folds.sh
lane scripted tests/deep.sh
lane scripted tests/trees.sh
lane env CHECK=1 EVG="$PWD/build/stage2" bash aoc/2025/check.sh
lane encodings
lane cached editor/test "file build/evergreen-lsp" "glob editor/test/*.mjs" "tracked *.evg" "tool node" -- editor
drain
for each in "${tail[@]}"; do
	eval "$each"
done
cache_tally
echo "VERIFIED"

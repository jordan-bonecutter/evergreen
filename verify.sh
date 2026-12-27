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
./build/stage1 compiler/bundler.evg -o build/bundler
./build/bundler . build/library.bundle
./build/stage1 compiler/main.evg --bundle build/library.bundle --stamp $commit -o build/stage2
./build/stage2 compiler/main.evg --bundle build/library.bundle --stamp $commit --check -o build/stage3
cmp build/stage2 build/stage3
echo "fixed point"
source tests/cache.sh
cache_setup "$all" build/stage2
./build/stage2 compiler/language_server.evg --bundle build/library.bundle --check -o build/evergreen-lsp.next
mv build/evergreen-lsp.next build/evergreen-lsp
editor() {
	env -u EVG_INPUTS node editor/test/lsp.test.mjs build/evergreen-lsp &&
		env -u EVG_INPUTS node editor/test/roots.test.mjs build/evergreen-lsp &&
		env -u EVG_INPUTS node editor/test/resolution.test.mjs build/evergreen-lsp
}
cached editor/test "file build/evergreen-lsp" "glob editor/test/*.mjs" "tracked *.evg" "tool node" -- editor
if command -v tree-sitter > /dev/null; then
	cached_script editor/test/grammar.sh bash editor/test/grammar.sh
else
	echo "editor grammar skipped: no tree-sitter"
fi
bash tests/docs.sh
./build/stage2 compiler/fmt_check.evg -o build/fmt-check
cached_script tests/fmt/check.sh bash tests/fmt/check.sh "$PWD/build/stage2" "$PWD/build/fmt-check"
EVG=build/stage2 bash tests/run.sh
EVG=build/stage2 bash tests/proofs.sh
EVG=build/stage2 bash tests/library.sh
EVG=build/stage2 cached_script tests/folds.sh bash tests/folds.sh
EVG=build/stage2 cached_script tests/deep.sh bash tests/deep.sh
EVG=build/stage2 cached_script tests/trees.sh bash tests/trees.sh
CHECK=1 EVG=$PWD/build/stage2 bash aoc/2025/check.sh
for example in examples/rattle/*/check.sh examples/*/check.sh; do
	CHECK=1 cached_script "$example" bash "$example" "$PWD/build/stage2"
done
wasm() {
	./build/stage2 "tests/$1.evg" --machine wasm32 --platform wasm32-wasi --check -o "build/wasm/$1.wasm" &&
		node --no-warnings platforms/wasm32-wasi/run.mjs "build/wasm/$1.wasm" | cmp - "tests/$1.out"
}
for source in tests/*.evg; do
	name=$(basename "$source" .evg)
	cached "wasm/$name" "file tests/$name.out" "glob platforms/wasm32-wasi/*.mjs" "tool node" -- wasm "$name"
done
echo "wasm tests pass"
for check in shared net main root zone process twice ios windows returnof_std module_where ml_dsa teaching; do
	cached_script "tests/$check/check.sh" bash "tests/$check/check.sh" "$PWD/build/stage2"
done
lacking=
for flag in avx2 bmi1 bmi2 fma movbe abm f16c; do
	grep -qw "$flag" /proc/cpuinfo || lacking=$flag
done
if [ -z "$lacking" ]; then
	mkdir -p build/x86_64-v3/v3
	wide() {
		./build/stage2 "tests/$1.evg" --machine x86_64/v3 --check -o "build/x86_64-v3/$1" &&
			"build/x86_64-v3/$1" | cmp - "tests/$1.out"
	}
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
else
	echo "x86_64/v3 tests skipped: this processor has no $lacking"
fi
mkdir -p build/aarch64
arm=$(command -v qemu-aarch64 || command -v qemu-aarch64-static || true)
arm() {
	./build/stage2 "tests/$1.evg" --machine aarch64 --platform android/aarch64 --check -o "build/aarch64/$1" &&
		{ [ -z "$2" ] || "$2" "build/aarch64/$1" | cmp - "tests/$1.out"; }
}
for source in tests/*.evg; do
	name=$(basename "$source" .evg)
	cached "aarch64/$name" "file tests/$name.out" "tool qemu-aarch64" "tool qemu-aarch64-static" -- arm "$name" "$arm"
done
for day in aoc/2025/day[0-9][0-9]; do
	name=$(basename "$day")
	cached "aarch64/$name" -- ./build/stage2 "$day/evg/main.evg" --machine aarch64 --platform android/aarch64 --check -o "build/aarch64/$name"
done
compiler() {
	./build/stage2 compiler/main.evg --machine aarch64 --platform android/aarch64 --check -o build/aarch64/evergreen &&
		"$1" build/aarch64/evergreen compiler/main.evg --root "$PWD" --bundle build/library.bundle --stamp $2 -o build/aarch64/stage2 &&
		cmp build/aarch64/stage2 build/stage2
}
if [ -n "$arm" ]; then
	cached aarch64/compiler "file build/stage2" "tool qemu-aarch64" "tool qemu-aarch64-static" -- compiler "$arm" "$commit"
	echo "aarch64 tests pass and the aarch64 compiler builds the same x86_64 compiler"
else
	./build/stage2 compiler/main.evg --machine aarch64 --platform android/aarch64 --check -o build/aarch64/evergreen
	echo "aarch64 tests compile; not run: no qemu-aarch64"
fi
if command -v llvm-mc > /dev/null && command -v llvm-objcopy > /dev/null; then
	EVG=build/stage2 cached_script tests/aarch64/encodings.sh bash tests/aarch64/encodings.sh
else
	echo "aarch64 encodings skipped: no llvm-mc"
fi
cache_tally
echo "VERIFIED"

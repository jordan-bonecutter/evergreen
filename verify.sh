#!/usr/bin/env bash
set -e
set -o pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"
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
./build/stage2 compiler/language_server.evg --bundle build/library.bundle --check -o build/evergreen-lsp.next
mv build/evergreen-lsp.next build/evergreen-lsp
node editor/test/lsp.test.mjs build/evergreen-lsp
node editor/test/roots.test.mjs build/evergreen-lsp
if command -v tree-sitter > /dev/null; then
	bash editor/test/grammar.sh
else
	echo "editor grammar skipped: no tree-sitter"
fi
./build/stage2 compiler/fmt_check.evg -o build/fmt-check
bash tests/fmt/check.sh "$PWD/build/stage2" "$PWD/build/fmt-check"
EVG=build/stage2 bash tests/run.sh
EVG=build/stage2 bash tests/proofs.sh
EVG=build/stage2 bash tests/library.sh
EVG=build/stage2 bash tests/folds.sh
EVG=build/stage2 bash tests/deep.sh
EVG=build/stage2 bash tests/trees.sh
CHECK=1 EVG=$PWD/build/stage2 bash aoc/2025/check.sh
for example in examples/rattle/*/check.sh examples/*/check.sh; do
	CHECK=1 bash "$example" "$PWD/build/stage2"
done
for source in tests/*.evg; do
	name=$(basename "$source" .evg)
	./build/stage2 "$source" --machine wasm32 --platform wasm32-wasi --check -o "build/wasm/$name.wasm"
	node --no-warnings platforms/wasm32-wasi/run.mjs "build/wasm/$name.wasm" | cmp - "tests/$name.out"
done
echo "wasm tests pass"
bash tests/shared/check.sh "$PWD/build/stage2"
bash tests/net/check.sh "$PWD/build/stage2"
bash tests/main/check.sh "$PWD/build/stage2"
bash tests/root/check.sh "$PWD/build/stage2"
bash tests/zone/check.sh "$PWD/build/stage2"
bash tests/process/check.sh "$PWD/build/stage2"
bash tests/twice/check.sh "$PWD/build/stage2"
bash tests/ios/check.sh "$PWD/build/stage2"
bash tests/returnof_std/check.sh "$PWD/build/stage2"
bash tests/module_where/check.sh "$PWD/build/stage2"
bash tests/ml_dsa/check.sh "$PWD/build/stage2"
lacking=
for flag in avx2 bmi1 bmi2 fma movbe abm f16c; do
	grep -qw "$flag" /proc/cpuinfo || lacking=$flag
done
if [ -z "$lacking" ]; then
	mkdir -p build/x86_64-v3
	for source in tests/*.evg; do
		name=$(basename "$source" .evg)
		./build/stage2 "$source" --machine x86_64/v3 --check -o "build/x86_64-v3/$name"
		"build/x86_64-v3/$name" | cmp - "tests/$name.out"
	done
	for day in aoc/2025/day*/evg; do
		./build/stage2 "$day/main.evg" --machine x86_64/v3 --check -o "build/x86_64-v3/$(basename "$(dirname "$day")")"
	done
	echo "x86_64/v3 tests pass"
else
	echo "x86_64/v3 tests skipped: this processor has no $lacking"
fi
mkdir -p build/aarch64
arm=$(command -v qemu-aarch64 || command -v qemu-aarch64-static || true)
for source in tests/*.evg; do
	name=$(basename "$source" .evg)
	./build/stage2 "$source" --machine aarch64 --platform android/aarch64 --check -o "build/aarch64/$name"
	if [ -n "$arm" ]; then
		"$arm" "build/aarch64/$name" | cmp - "tests/$name.out"
	fi
done
for day in aoc/2025/day[0-9][0-9]; do
	./build/stage2 "$day/evg/main.evg" --machine aarch64 --platform android/aarch64 --check -o "build/aarch64/$(basename "$day")"
done
./build/stage2 compiler/main.evg --machine aarch64 --platform android/aarch64 --check -o build/aarch64/evergreen
if [ -n "$arm" ]; then
	"$arm" build/aarch64/evergreen compiler/main.evg --root "$PWD" --bundle build/library.bundle --stamp $commit -o build/aarch64/stage2
	cmp build/aarch64/stage2 build/stage2
	echo "aarch64 tests pass and the aarch64 compiler builds the same x86_64 compiler"
else
	echo "aarch64 tests compile; not run: no qemu-aarch64"
fi
if command -v llvm-mc > /dev/null && command -v llvm-objcopy > /dev/null; then
	EVG=build/stage2 bash tests/aarch64/encodings.sh
else
	echo "aarch64 encodings skipped: no llvm-mc"
fi
echo "VERIFIED"

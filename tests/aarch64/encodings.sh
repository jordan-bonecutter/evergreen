#!/usr/bin/env bash
# inputs: tests/aarch64/** tool:llvm-mc tool:llvm-objcopy
set -u
cd "$(dirname "${BASH_SOURCE[0]}")/../.."
compiler=${EVG:-build/stage2}
out=build/aarch64
mkdir -p "$out"
"$compiler" tests/aarch64/encodings.evg --machine aarch64 --platform android/aarch64 -o "$out/encodings" || exit 1
start=$(grep -abo "encodings start" "$out/encodings" | head -1 | cut -d: -f1)
end=$(grep -abo "encodings end" "$out/encodings" | head -1 | cut -d: -f1)
tail -c +$((start + 17)) "$out/encodings" | head -c $((end - start - 16)) > "$out/encodings.bin"
od -An -v -tx1 -w4 "$out/encodings.bin" | sed 's/ \(..\)/0x\1 /g' > "$out/encodings.hex"
if [ "${1:-}" = "--show" ]; then
	llvm-mc --disassemble --triple=aarch64 -mattr=+neon < "$out/encodings.hex"
	exit
fi
llvm-mc --triple=aarch64 -mattr=+neon --filetype=obj -o "$out/wanted.o" tests/aarch64/encodings.s || exit 1
llvm-objcopy -O binary --only-section=.text "$out/wanted.o" "$out/wanted.bin" || exit 1
if ! cmp -s "$out/encodings.bin" "$out/wanted.bin"; then
	echo "FAIL aarch64 encodings: machines/aarch64 does not encode tests/aarch64/encodings.s"
	od -An -v -tx1 -w4 "$out/wanted.bin" | sed 's/ \(..\)/0x\1 /g' | diff - "$out/encodings.hex" | head -20
	exit 1
fi
echo "aarch64 encodings match"

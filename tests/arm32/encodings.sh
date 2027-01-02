#!/usr/bin/env bash
# inputs: tests/arm32/encodings.* tool:llvm-mc tool:llvm-objcopy
set -u
cd "$(dirname "${BASH_SOURCE[0]}")/../.."
compiler=${EVG:-build/stage2}
out=build/arm32
mkdir -p "$out"
"$compiler" tests/arm32/encodings.evg --machine arm32 --platform arm32-linux -o "$out/encodings" || exit 1
start=$(grep -abo "encodings start" "$out/encodings" | head -1 | cut -d: -f1)
end=$(grep -abo "encodings end" "$out/encodings" | head -1 | cut -d: -f1)
tail -c +$((start + 17)) "$out/encodings" | head -c $((end - start - 16)) > "$out/encodings.bin"
od -An -v -tx1 -w4 "$out/encodings.bin" | sed 's/ \(..\)/0x\1 /g' > "$out/encodings.hex"
if [ "${1:-}" = "--show" ]; then
	llvm-mc --disassemble --triple=armv7 -mattr=+neon,+vfp3 < "$out/encodings.hex"
	exit
fi
llvm-mc --triple=armv7 -mattr=+neon,+vfp3 --filetype=obj -o "$out/wanted.o" tests/arm32/encodings.s || exit 1
llvm-objcopy -O binary --only-section=.text "$out/wanted.o" "$out/wanted.bin" || exit 1
if ! cmp -s "$out/encodings.bin" "$out/wanted.bin"; then
	echo "FAIL arm32 encodings: machines/arm32 does not encode tests/arm32/encodings.s"
	od -An -v -tx1 -w4 "$out/wanted.bin" | sed 's/ \(..\)/0x\1 /g' | diff - "$out/encodings.hex" | head -20
	exit 1
fi
echo "arm32 encodings match"

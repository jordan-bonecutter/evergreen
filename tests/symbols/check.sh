#!/usr/bin/env bash
# inputs: tests/symbols/** tests/shared/** tool:readelf tool:qemu-aarch64
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
out=$root/build/symbols
mkdir -p "$out"
if ! command -v readelf > /dev/null; then
	echo "symbols not checked: no readelf"
	exit 0
fi
built() {
	local name=$1 source=$2
	shift 2
	"$compiler" "$source" --root "$root" "$@" --check -o "$out/$name.plain"
	"$compiler" "$source" --root "$root" "$@" --check --symbols -o "$out/$name"
}
named() {
	local file=$1 name=$2 text value
	text=$(readelf -SW "$file" | sed 's/^ *\[ *[0-9]*\]//' | awk '$1 == ".text" { print $3, $5 }')
	value=$(readelf -sW "$file" | awk -v name="$name" '$4 == "FUNC" && $8 == name && !found { print $2; found = 1 }')
	if [ -z "$text" ] || [ -z "$value" ]; then
		echo "FAIL symbols: $file has no function named $name"
		exit 1
	fi
	read -r start size <<< "$text"
	if ((0x$value < 0x$start || 0x$value >= 0x$start + 0x$size)); then
		echo "FAIL symbols: $name in $file is at 0x$value, outside .text"
		exit 1
	fi
}
same() {
	local file=$1 length moved
	length=$(stat -c %s "$file.plain")
	moved=$(cmp -l <(head -c "$length" "$file") "$file.plain" | awk '$1 < 41 || ($1 > 48 && $1 < 59) || $1 > 64' | wc -l)
	if [ "$moved" != 0 ] || [ "$(stat -c %s "$file")" -le "$length" ]; then
		echo "FAIL symbols: $file differs from a build without --symbols outside the section header fields"
		exit 1
	fi
}
built x86_64 "$here/main.evg"
named "$out/x86_64" main::Spot::climbed
named "$out/x86_64" main::walked
named "$out/x86_64" _start
same "$out/x86_64"
"$out/x86_64" | cmp - "$here/expected"
built aarch64 "$here/main.evg" --machine aarch64 --platform android/aarch64
named "$out/aarch64" main::Spot::climbed
same "$out/aarch64"
if command -v qemu-aarch64 > /dev/null; then
	qemu-aarch64 "$out/aarch64" | cmp - "$here/expected"
fi
built shared.arm64.so "$root/tests/shared/main.evg" --machine aarch64/shared --platform android/aarch64/shared
named "$out/shared.arm64.so" main::main
named "$out/shared.arm64.so" main::opened::c_entry
same "$out/shared.arm64.so"
built shared.so "$root/tests/shared/main.evg" --machine x86_64/shared --platform x86_64-linux/shared
named "$out/shared.so" main::main
named "$out/shared.so" main::opened::c_entry
same "$out/shared.so"
echo "symbols ok: executables and shared objects name their routines and C entries, and the loaded bytes are those of a build without --symbols"

#!/usr/bin/env bash
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
out=$root/build/os
mkdir -p "$out"
"$compiler" "$here/main.evg" --root "$root" --platform x86_64-pc ${CHECK:+--check} -o "$out/evergreen.img"
finished() {
	local status=$1 by=$2
	if [ "$status" -ne 1 ]; then
		echo "FAIL os: $by ended with status $status"
		exit 1
	fi
	cmp "$out/serial" "$here/expected"
	echo "os ok: $by boots evergreen.img and main prints over serial"
}
if command -v qemu-system-x86_64 > /dev/null; then
	rm -f "$out/serial"
	status=0
	timeout 60 qemu-system-x86_64 -nodefaults -display none -no-reboot -m 256M \
		-device isa-debug-exit,iobase=0xf4,iosize=0x04 -serial "file:$out/serial" \
		-kernel "$out/evergreen.img" || status=$?
	finished "$status" qemu-system-x86_64
elif [ "$(uname -m)" = x86_64 ] && [ -r /dev/kvm ] && [ -w /dev/kvm ] && command -v cc > /dev/null; then
	cc -O1 -o "$out/pc" "$here/pc.c"
	status=0
	timeout 60 "$out/pc" "$out/evergreen.img" > "$out/serial" || status=$?
	finished "$status" "a stand-in PC on KVM"
else
	echo "os compiles; not run: no qemu-system-x86_64 and no /dev/kvm"
fi

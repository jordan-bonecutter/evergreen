#!/usr/bin/env bash
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
out=$root/build/os
mkdir -p "$out"
for name in main overflow; do
	"$compiler" "$here/$name.evg" --root "$root" --platform x86_64-pc ${CHECK:+--check} -o "$out/$name.img"
done
if command -v qemu-system-x86_64 > /dev/null; then
	by=qemu-system-x86_64
	run() {
		rm -f "$out/serial"
		timeout 60 qemu-system-x86_64 -nodefaults -display none -no-reboot -m 256M \
			-device isa-debug-exit,iobase=0xf4,iosize=0x04 -serial "file:$out/serial" \
			-kernel "$1"
	}
elif [ "$(uname -m)" = x86_64 ] && [ -r /dev/kvm ] && [ -w /dev/kvm ] && command -v cc > /dev/null; then
	by="a stand-in PC on KVM"
	cc -O1 -o "$out/pc" "$here/pc.c"
	run() {
		timeout 60 "$out/pc" "$1" > "$out/serial"
	}
else
	echo "os compiles; not run: no qemu-system-x86_64 and no /dev/kvm"
	exit 0
fi
booted() {
	local name=$1 wanted=$2 expected=$3 status=0
	run "$out/$name.img" || status=$?
	if [ "$status" -ne "$wanted" ]; then
		echo "FAIL os: $name ended with status $status under $by"
		exit 1
	fi
	cmp "$out/serial" "$expected"
}
booted main 1 "$here/expected"
booted overflow 5 "$here/overflow.expected"
echo "os ok: $by boots evergreen, main prints over serial, and a stack overflow stops at the guard page"

#!/usr/bin/env bash
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
out=$root/build/os
mkdir -p "$out"
for name in main overflow screen keys flip gpu_blit paging; do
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
booted screen 1 "$here/screen.expected"
booted flip 1 "$here/flip.expected"
booted gpu_blit 1 "$here/gpu_blit.expected"
booted paging 1 "$here/paging.expected"
echo "os ok: $by boots evergreen, main prints over serial, and a stack overflow stops at the guard page"
if [ "$by" = qemu-system-x86_64 ]; then
	rm -f "$out/serial" "$out/monitor"
	timeout 90 qemu-system-x86_64 -nodefaults -display none -no-reboot -m 256M \
		-device isa-debug-exit,iobase=0xf4,iosize=0x04 -serial "file:$out/serial" \
		-monitor unix:"$out/monitor",server,nowait -kernel "$out/keys.img" &
	typist=$!
	for i in $(seq 1 30); do
		if [ -S "$out/monitor" ] && grep -q "type and enter" "$out/serial" 2> /dev/null; then
			break
		fi
		sleep 1
	done
	python3 -I -c '
import socket, sys, time
s = socket.socket(socket.AF_UNIX)
s.connect(sys.argv[1])
time.sleep(0.5)
for k in ["h", "e", "l", "l", "o", "ret"]:
	s.sendall(("sendkey %s\n" % k).encode())
	time.sleep(0.3)
s.close()
' "$out/monitor"
	status=0
	wait $typist || status=$?
	if [ "$status" -ne 1 ]; then
		echo "FAIL os: keys ended with status $status under $by"
		exit 1
	fi
	cmp "$out/serial" "$here/keys.expected"
	echo "os ok: the keyboard interrupt queues scancodes and typing reaches main"
fi
ovmf=
for firmware in /usr/share/edk2/x64/OVMF_CODE.4m.fd "$HOME/.cache/evgos-tools/root/usr/share/edk2/x64/OVMF_CODE.4m.fd"; do
	if [ -r "$firmware" ]; then
		ovmf=$firmware
		break
	fi
done
if [ -n "$ovmf" ] && command -v qemu-system-x86_64 > /dev/null; then
	for name in main overflow screen; do
		"$compiler" "$here/$name.evg" --root "$root" --platform x86_64-pc/uefi ${CHECK:+--check} -o "$out/$name.efi"
	done
	mkdir -p "$out/esp/EFI/BOOT"
	cp "$(dirname "$ovmf")/OVMF_VARS.4m.fd" "$out/vars.fd"
	through_firmware() {
		local name=$1 wanted=$2 marker=$3 expected=$4 status=0
		cp "$out/$name.efi" "$out/esp/EFI/BOOT/BOOTX64.EFI"
		rm -f "$out/serial"
		timeout 120 qemu-system-x86_64 -nodefaults -display none -no-reboot -m 256M \
			-device VGA -device isa-debug-exit,iobase=0xf4,iosize=0x04 -serial "file:$out/serial" \
			-drive if=pflash,format=raw,readonly=on,file="$ovmf" \
			-drive if=pflash,format=raw,file="$out/vars.fd" \
			-drive format=raw,file="fat:rw:$out/esp" || status=$?
		if [ "$status" -ne "$wanted" ]; then
			echo "FAIL os: $name ended with status $status under OVMF"
			exit 1
		fi
		sed -n "/$marker/,\$p" "$out/serial" | cmp - "$expected"
	}
	through_firmware main 1 'hello from evergreen' "$here/expected"
	through_firmware overflow 5 'going down' "$here/overflow.expected"
	through_firmware screen 1 'the screen is painted' "$here/painted.expected"
	echo "os ok: OVMF boots the UEFI image too, and paints the screen"
fi

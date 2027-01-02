#!/usr/bin/env bash
# inputs: tests/net/** tests/shared/** tool:readelf tool:clang tool:ld.lld tool:qemu-aarch64 tool:qemu-aarch64-static tool:qemu-arm env:ANDROID_HOME
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
out=$root/build/net
mkdir -p "$out"
source "$root/tests/shared/freestanding.sh"
"$compiler" "$here/net.evg" --check -o "$out/net"
"$compiler" "$here/net.evg" --platform android/x86_64 --check -o "$out/net.android"
"$compiler" "$here/net.evg" --machine aarch64 --platform android/aarch64 --check -o "$out/net.arm"
"$compiler" "$here/udp.evg" --check -o "$out/udp"
"$compiler" "$here/udp.evg" --platform android/x86_64 --check -o "$out/udp.android"
"$compiler" "$here/udp.evg" --machine aarch64 --platform android/aarch64 --check -o "$out/udp.arm"
"$compiler" "$here/unix.evg" --check -o "$out/unix"
"$compiler" "$here/unix.evg" --platform android/x86_64 --check -o "$out/unix.android"
"$compiler" "$here/unix.evg" --machine aarch64 --platform android/aarch64 --check -o "$out/unix.arm"
for program in net udp unix; do
	"$compiler" "$here/$program.evg" --machine arm32 --platform arm32-linux --check -o "$out/$program.arm32"
done
"$compiler" "$here/halves.evg" --check -o "$out/halves"
"$compiler" "$here/halves.evg" --platform android/x86_64 --check -o "$out/halves.android"
"$compiler" "$here/halves.evg" --machine aarch64 --platform android/aarch64 --check -o "$out/halves.arm"
"$compiler" "$here/child.evg" --check -o "$out/child"
"$compiler" "$here/child.evg" --platform android/x86_64 --check -o "$out/child.android"
"$compiler" "$here/child.evg" --machine aarch64 --platform android/aarch64 --check -o "$out/child.arm"
"$compiler" "$here/lookup.evg" --machine x86_64/shared --platform android/x86_64/shared --check -o "$out/liblookup.android.so"
"$compiler" "$here/lookup.evg" --machine aarch64/shared --platform android/aarch64/shared --check -o "$out/liblookup.arm64.so"
"$compiler" "$here/lookup.evg" --machine arm32/shared --platform android/arm32/shared --check -o "$out/liblookup.arm32.so"
fresh() {
	local expected=$1
	shift
	rm -rf "$out/work"
	mkdir "$out/work"
	(cd "$out/work" && "$@") | cmp - "$here/$expected"
}
fresh net.out "$out/net"
fresh net.out "$out/net.android"
fresh unix.out "$out/unix"
fresh unix.out "$out/unix.android"
"$out/halves" | cmp - "$here/halves.out"
"$out/child" | cmp - "$here/child.out"
"$out/halves.android" | cmp - "$here/halves.out"
"$out/child.android" | cmp - "$here/child.out"
"$out/udp" | cmp - "$here/udp.out"
"$out/udp.android" | cmp - "$here/udp.out"
arm=$(command -v qemu-aarch64 || command -v qemu-aarch64-static || true)
if [ -n "$arm" ]; then
	fresh net.out "$arm" "$out/net.arm"
	fresh unix.out "$arm" "$out/unix.arm"
	"$arm" "$out/udp.arm" | cmp - "$here/udp.out"
	"$arm" "$out/halves.arm" | cmp - "$here/halves.out"
	"$arm" "$out/child.arm" | cmp - "$here/child.out"
	echo "net ok: files, timeouts, headers, UDP, Unix sockets, the halves of a stream, the ends of a pipe and a child process on the reactor, on x86_64 and aarch64"
else
	echo "net ok: files, timeouts, headers, UDP and Unix sockets on x86_64; aarch64 compiles, not run: no qemu-aarch64"
fi
arm32=$(command -v qemu-arm || command -v qemu-arm-static || true)
if [ -n "$arm32" ]; then
	fresh net.out "$arm32" "$out/net.arm32"
	fresh unix.out "$arm32" "$out/unix.arm32"
	"$arm32" "$out/udp.arm32" | cmp - "$here/udp.out"
	echo "net ok: and on arm32"
else
	echo "net ok: arm32 compiles, not run: no qemu-arm"
fi
if command -v readelf > /dev/null; then
	for object in "$out/liblookup.android.so" "$out/liblookup.arm64.so" "$out/liblookup.arm32.so"; do
		for name in getaddrinfo freeaddrinfo; do
			readelf --dyn-syms -W "$object" | grep -Eq "WEAK +DEFAULT +UND $name\$" || { echo "FAIL net: $object imports $name strongly"; exit 1; }
		done
	done
	echo "net ok: Android shared objects import getaddrinfo weakly"
fi
if freestanding "$out/host.arm64" "$here/host.c" "$root/tests/shared/loader.c" "$root/tests/shared/libc.c"; then
	qemu-aarch64 "$out/host.arm64" "$out/liblookup.arm64.so" | cmp - "$here/lookup.out"
	echo "net ok: an arm64 shared object walks bionic's addrinfo list past an IPv6 entry and frees it"
else
	echo "net lookup not run: no clang, lld or qemu-aarch64"
fi
if freestanding32 "$out/host.arm32" "$here/host.c" "$root/tests/shared/loader.c" "$root/tests/shared/libc.c"; then
	qemu-arm "$out/host.arm32" "$out/liblookup.arm32.so" | cmp - "$here/lookup.out"
	echo "net ok: an armeabi-v7a shared object walks the same list, whose words are 4 bytes"
else
	echo "net lookup for arm32 not run: no clang, lld or qemu-arm"
fi

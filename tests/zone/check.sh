#!/usr/bin/env bash
# inputs: tests/zone/** tests/process/host.c /usr/share/zoneinfo/** /etc/localtime platforms/wasm32-web/*.mjs tool:node tool:qemu-aarch64 tool:qemu-aarch64-static tool:cc
set -eu
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
out=$root/build/zone
mkdir -p "$out"
"$compiler" "$here/system.evg" --check -o "$out/system"
"$compiler" "$here/system.evg" --machine aarch64 --platform android/aarch64 --check -o "$out/system.arm"
"$compiler" "$here/shared.evg" --machine x86_64/shared --platform x86_64-linux/shared --check -o "$out/libshared.so"
"$compiler" "$here/shared.evg" --machine x86_64/shared --platform android/x86_64/shared --check -o "$out/libshared.android.so"
"$compiler" "$here/shared.evg" --machine aarch64/shared --platform android/aarch64/shared --check -o "$out/libshared.arm64.so"
"$compiler" "$here/web.evg" --machine wasm32 --platform wasm32-web --check -o "$out/web.wasm"
mkdir -p "$out/zoneinfo/Europe"
cp /usr/share/zoneinfo/America/New_York "$out/zoneinfo/Europe/London"
printf 'TZif2 not a zone' > "$out/zoneinfo/Europe/Paris"
cases() {
	TZ='PST8PDT,M3.2.0,M11.1.0' "$@"
	TZ='<+0330>-3:30' "$@"
	TZ='America/New_York' "$@"
	TZ=':America/New_York' "$@"
	TZ=':PST8PDT,M3.2.0,M11.1.0' "$@"
	TZ='garbage' "$@"
	TZ='../../etc/passwd' "$@"
	TZ='' "$@"
	TZDIR=/nonexistent TZ='Europe/London' "$@"
	TZDIR="$out/zoneinfo" TZ='Europe/London' "$@"
	TZDIR="$out/zoneinfo" TZ='Europe/Paris' "$@"
}
{
	cases "$out/system"
	TZ=/usr/share/zoneinfo/Australia/Lord_Howe "$out/system"
	TZ=/nonexistent/zoneinfo/UTC "$out/system"
	env -u TZ "$out/system" | sed 's/^name [^,]*, fallback false, .*/a named \/etc\/localtime/'
} | cmp - "$here/system.out"
arm=$(command -v qemu-aarch64 || command -v qemu-aarch64-static || true)
if [ -n "$arm" ]; then
	cases "$arm" "$out/system.arm" | cmp - "$here/android.out"
	env -u TZ "$arm" "$out/system.arm" | cmp - "$here/android_unset.out"
fi
if [ "$(uname -m)" = x86_64 ] && command -v cc > /dev/null; then
	mkdir -p "$out/bionic"
	cc -O1 -o "$out/host" "$root/tests/process/host.c" -ldl
	cc -shared -fPIC -Wl,-soname,libc.so -o "$out/bionic/libc.so" "$here/bionic.c"
	cc -shared -fPIC -Wl,-soname,libm.so -o "$out/bionic/libm.so" "$here/bionic.c"
	TZ='<+0330>-3:30' "$out/host" "$out/libshared.so" | cmp - "$here/shared.out"
	TZ='<+0330>-3:30' LD_LIBRARY_PATH="$out/bionic" "$out/host" "$out/libshared.android.so" | cmp - "$here/shared.out"
fi
web() {
	timeout 60 node --no-warnings "$root/platforms/wasm32-web/run.mjs" "$out/web.wasm" 2>&1 || true
}
{
	FAKE_ZONE=Europe/London web
	FAKE_ZONE=Mars/Olympus_Mons FAKE_OFFSET=300 web
	FAKE_ZONE= FAKE_OFFSET=-330 web
	FAKE_ZONE=../etc/passwd FAKE_OFFSET=0 web
} | cmp - "$here/web.out"
echo "zone ok: TZ, TZDIR, /etc/localtime, Android and the browser's zone"

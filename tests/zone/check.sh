#!/usr/bin/env bash
# inputs: tests/zone/** /usr/share/zoneinfo/** /etc/localtime platforms/wasm32-web/*.mjs tool:node tool:qemu-aarch64 tool:qemu-aarch64-static
set -eu
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
out=$root/build/zone
mkdir -p "$out"
"$compiler" "$here/system.evg" --check -o "$out/system"
"$compiler" "$here/system.evg" --machine aarch64 --platform android/aarch64 --check -o "$out/system.arm"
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

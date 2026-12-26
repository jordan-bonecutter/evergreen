#!/usr/bin/env bash
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
out=$root/build/x11
mkdir -p "$out"
for program in main poke; do
	"$compiler" "$here/$program.evg" --root "$root" ${CHECK:+--check} -o "$out/$program"
done
"$compiler" "$here/bench.evg" --root "$root" ${CHECK:+--check} -o "$out/bench"
socket=$out/stand_in.sock
authority=$out/Xauthority
python3 -I - "$authority" <<'PY'
import struct, sys
host = open("/proc/sys/kernel/hostname", "rb").read().strip()
def field(value):
    return struct.pack(">H", len(value)) + value
def entry(number, data):
    return struct.pack(">H", 256) + field(host) + field(number) + field(b"MIT-MAGIC-COOKIE-1") + field(data)
open(sys.argv[1], "wb").write(entry(b"1", b"wrong display") + entry(b"0", bytes(range(16))))
PY
printf '\x01\x00\x00\x04none\x00\x00\x00\x00\x00\x12MIT-MAGIC-COOKIE-1\x00\x05wrong' > "$out/Xauthority.elsewhere"
stand_in() {
	rm -f "$socket"
	python3 -I "$here/stand_in.py" "$socket" "$1" > "$out/$2.server" &
	server=$!
	for try in $(seq 1 100); do
		[ -S "$socket" ] && break
		sleep 0.05
	done
	status=0
	DISPLAY="$socket:0" XAUTHORITY="$3" "$out/main" > "$out/$2.app" 2>&1 || status=$?
	wait "$server"
	echo "exit $status" >> "$out/$2.app"
	cat "$out/$2.server" "$out/$2.app" | sed 's/ colours [0-9a-f]*$//' | cmp - "$here/$2"
}
stand_in honest drawn "$authority"
stand_in honest refused "$out/Xauthority.elsewhere"
stand_in liar lied "$authority"
stand_in shared shared "$authority"
grep -o 'colours .*' "$out/drawn.server" | cmp - <(grep -o 'colours .*' "$out/shared.server")
echo "x11 ok: a stand-in X server sees the handshake with a cookie, the window, its title and protocols, PutImage frames, a click counted, a drag selecting the paragraph owning PRIMARY, control c owning CLIPBOARD and serving its UTF8_STRING and TARGETS and refusing STRING and a request after SelectionClear, escape clearing the selection, and control q; offering MIT-SHM it attaches the client's segment read only, reads each frame from it, the same colours as PutImage sent, and answers with completions until WM_DELETE_WINDOW closes the window; a server refusing a client with no cookie and a lying length end the program with an error"
if [ "${EVG_WINDOWS:-}" = 1 ] && [ -n "${DISPLAY:-}" ] && "$out/poke" 2> /dev/null; then
	"$out/main" > "$out/live.app" &
	app=$!
	"$out/poke" "Evergreen counter" click 12 70 click 12 70 click 12 16 close
	wait "$app"
	printf 'count 1\ncount 2\ncount 1\n' | cmp - "$out/live.app"
	"$out/bench" 3 "$root/examples/ui_native/LiberationSans-Regular.ttf" > /dev/null
	echo "x11 ok: on the X server at $DISPLAY a window opened, counted three clicks sent to it and closed when asked"
else
	echo "x11 windows skipped: set EVG_WINDOWS=1 with a display"
fi

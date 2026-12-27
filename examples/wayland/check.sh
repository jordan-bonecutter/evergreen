#!/usr/bin/env bash
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
for program in main wire probe pulse; do
	(cd "$here" && "$compiler" "$program.evg" --root "$root" ${CHECK:+--check} -o "$work/$program")
done
"$work/wire" | cmp - "$here/wire.out"
socket=$work/stand_in.sock
python3 -I "$here/stand_in.py" "$socket" > "$work/selected.server" &
server=$!
for try in $(seq 1 100); do
	[ -S "$socket" ] && break
	sleep 0.05
done
status=0
WAYLAND_DISPLAY="$socket" "$work/main" > "$work/selected.app" 2>&1 || status=$?
wait "$server"
echo "exit $status" >> "$work/selected.app"
cat "$work/selected.server" "$work/selected.app" | cmp - "$here/selected" || { cat "$work/selected.server" "$work/selected.app"; exit 1; }
echo "wayland ok: a stand-in compositor sees the paragraph dragged and highlighted, control with the keymap's c set the selection, its text pasted through a pipe, image/png refused, the source cancelled and destroyed, escape clearing the highlight and then closing"
paced() {
	local program=$1 mode=$2 socket=$work/paced.sock
	rm -f "$socket"
	python3 -I "$here/paced.py" "$socket" "$mode" &
	local server=$!
	for try in $(seq 1 100); do
		[ -S "$socket" ] && break
		sleep 0.05
	done
	WAYLAND_DISPLAY="$socket" "$work/$program" > "$work/paced.app" 2>&1 || { cat "$work/paced.app"; exit 1; }
	wait "$server"
}
paced main click
paced pulse pulse
display=${WAYLAND_DISPLAY:-wayland-0}
case "$display" in
/*) socket=$display ;;
*) socket=${XDG_RUNTIME_DIR:-/nonexistent}/$display ;;
esac
if [ "${EVG_WINDOWS:-}" = 1 ] && [ -S "$socket" ]; then
	"$work/probe" | cmp - <(echo "the compositor took a shared buffer passed over the socket")
	echo "wayland ok: the wire transcript, and a live compositor took a shared buffer"
else
	echo "wayland live probe skipped: set EVG_WINDOWS=1 with a compositor at $socket"
fi

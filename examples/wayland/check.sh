#!/usr/bin/env bash
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
for program in main wire probe; do
	(cd "$here" && "$compiler" "$program.evg" --root "$root" ${CHECK:+--check} -o "$work/$program")
done
"$work/wire" | cmp - "$here/wire.out"
display=${WAYLAND_DISPLAY:-wayland-0}
case "$display" in
/*) socket=$display ;;
*) socket=${XDG_RUNTIME_DIR:-/nonexistent}/$display ;;
esac
if [ -S "$socket" ]; then
	"$work/probe" | cmp - <(echo "the compositor took a shared buffer passed over the socket")
	echo "wayland ok: the wire transcript, and a live compositor took a shared buffer"
else
	echo "wayland ok: the wire transcript; live probe skipped: no compositor at $socket"
fi

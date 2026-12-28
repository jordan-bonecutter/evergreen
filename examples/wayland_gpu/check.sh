#!/usr/bin/env bash
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
work=$(mktemp -d)
trap 'kill "${compositor:-}" 2>/dev/null || true; rm -rf "$work"' EXIT
(cd "$here" && "$compiler" main.evg --root "$root" ${CHECK:+--check} -o "$work/main")
agreed=$("$work/main" agree "$root/examples/ui_native/LiberationSans-Regular.ttf")
case "$agreed" in
skipped*)
	echo "wayland_gpu skipped, no GPU here: $agreed"
	exit 0
	;;
esac
echo "$agreed" | cmp - "$here/agree.out" || { echo "$agreed"; exit 1; }
echo "wayland_gpu ok: GLES into a linear dmabuf and the CPU agree on the gallery, a 1080p video frame shown whole and the frame scaled over black"
"$work/main" time
if ! command -v sway > /dev/null; then
	echo "wayland_gpu compositor run skipped: no sway to run headless"
	exit 0
fi
mkdir -m 700 "$work/run"
printf 'output HEADLESS-1 resolution 1280x720\n' > "$work/sway.conf"
(
	unset DISPLAY WAYLAND_DISPLAY SWAYSOCK
	export XDG_RUNTIME_DIR=$work/run WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1
	exec sway -c "$work/sway.conf" > "$work/sway.log" 2>&1
) &
compositor=$!
for try in $(seq 1 100); do
	[ -S "$work/run/wayland-1" ] && break
	sleep 0.05
done
if [ ! -S "$work/run/wayland-1" ]; then
	echo "wayland_gpu compositor run skipped: headless sway did not start"
	exit 0
fi
played=$(XDG_RUNTIME_DIR=$work/run WAYLAND_DISPLAY=wayland-1 "$work/main" video 60 2>&1)
case "$played" in
"60 frames shown, "*) ;;
*)
	echo "$played"
	exit 1
	;;
esac
echo "wayland_gpu ok: a headless sway took 60 1080p frames drawn with GLES into dmabufs, $played"

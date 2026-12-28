#!/usr/bin/env bash
# inputs: examples/wayland_video/** examples/wayland/paced.py tool:ffmpeg tool:python3
set -eu
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
work=$root/build/wayland-video-check
rm -rf "$work"
mkdir -p "$work/runtime"
(cd "$here" && "$compiler" main.evg --root "$root" ${CHECK:+--check} -o "$work/wayland_video")
if ! command -v ffmpeg > /dev/null || ! ffmpeg -hide_banner -encoders 2> /dev/null | grep -q libx264; then
	echo "wayland video ok: built; no ffmpeg with libx264 here to make a movie"
	exit 0
fi
cd "$work"
ffmpeg -loglevel error -y -f lavfi -i testsrc2=size=320x180:rate=24 -f lavfi -i sine=duration=4 -t 4 \
	-c:v libx264 -profile:v baseline -pix_fmt yuv420p -c:a aac movie.mp4
python3 -I -c '
import sys, zipfile
zipfile.ZipFile("stored.zip", "w", zipfile.ZIP_STORED).write("movie.mp4")
zipfile.ZipFile("deflated.zip", "w", zipfile.ZIP_DEFLATED).write("movie.mp4")
'
refused=$(XDG_RUNTIME_DIR="$work/runtime" ./wayland_video deflated.zip 2>&1 || true)
[ "$refused" = "deflated.zip: this zip compresses its entry; the player reads stored ones" ] || {
	echo "$refused"
	exit 1
}
for movie in movie.mp4 stored.zip; do
	socket=$work/paced.sock
	rm -f "$socket"
	python3 -I "$root/examples/wayland/paced.py" "$socket" video > paced.out &
	server=$!
	for try in $(seq 1 100); do
		[ -S "$socket" ] && break
		sleep 0.05
	done
	WAYLAND_DISPLAY="$socket" XDG_RUNTIME_DIR="$work/runtime" PULSE_SERVER= ./wayland_video "$movie" > app.out 2>&1 || {
		cat app.out paced.out
		exit 1
	}
	wait "$server" || {
		cat app.out paced.out
		exit 1
	}
	grep -q "about 48 pictures" paced.out
done
echo "wayland video ok: a stand-in compositor saw a 24 frames a second movie, bare and inside a stored zip, show about 48 pictures over 2 seconds of 60 Hz frame callbacks, and a deflated zip was refused"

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
encoders=$(ffmpeg -hide_banner -encoders 2> /dev/null || true)
if [[ "$encoders" != *libx264* ]]; then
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
python3 -I "$here/ranges.py" "$work/stored.zip" "$work/port" &
ranges=$!
trap 'kill $ranges 2> /dev/null || true' EXIT
for try in $(seq 1 100); do
	[ -f "$work/port" ] && break
	sleep 0.05
done
link=http://127.0.0.1:$(cat "$work/port")/stored.zip
for movie in movie.mp4 stored.zip "$link"; do
	socket=$work/paced.sock
	rm -f "$socket"
	python3 -I "$root/examples/wayland/paced.py" "$socket" video > paced.out &
	server=$!
	for try in $(seq 1 100); do
		[ -S "$socket" ] && break
		sleep 0.05
	done
	WAYLAND_DISPLAY="$socket" XDG_RUNTIME_DIR="$work/runtime" XDG_CACHE_HOME="$work/cache" PULSE_SERVER= \
		./wayland_video "$movie" > app.out 2>&1 || {
		cat app.out paced.out
		exit 1
	}
	wait "$server" || {
		cat app.out paced.out
		exit 1
	}
	grep -q "about 48 pictures" paced.out
done
cmp "$work/cache/evergreen-video/stored" movie.mp4
echo "wayland video ok: a stand-in compositor saw a 24 frames a second movie, bare, inside a stored zip, and streamed with ranges from a local server into the cache, show about 48 pictures over 2 seconds of 60 Hz frame callbacks, and a deflated zip was refused"

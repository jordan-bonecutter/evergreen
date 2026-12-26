#!/usr/bin/env bash
# inputs: examples/video/** tool:ffmpeg
set -eu
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
work="$here/../../build/video-check"
rm -rf "$work"
mkdir -p "$work"
(cd "$here" && "$compiler" main.evg ${CHECK:+--check} -o "$work/video")
cd "$work"
./video encode box.m1v 160 96 30 4 12 > /dev/null
./video decode box.m1v box.yuv > /dev/null
read -r largest total < <(./video compare box.m1v.source.yuv box.yuv)
[ "$total" -lt $((160 * 96 * 3 / 2 * 30 * 40)) ]
if command -v ffmpeg > /dev/null; then
	ffmpeg -loglevel error -y -idct int -i box.m1v -f rawvideo -pix_fmt yuv420p ffmpeg.yuv
	read -r largest total < <(./video compare ffmpeg.yuv box.yuv)
	[ "$largest" -le 4 ]
	ffmpeg -loglevel error -y -f lavfi -i testsrc=size=176x112:rate=25 -frames:v 24 -c:v mpeg1video \
		-g 12 -bf 2 -qscale:v 5 -f mpeg1video reference.m1v
	ffmpeg -loglevel error -y -idct int -i reference.m1v -f rawvideo -pix_fmt yuv420p reference.yuv
	./video decode reference.m1v mine.yuv > /dev/null
	read -r largest total < <(./video compare reference.yuv mine.yuv)
	[ "$largest" -le 4 ]
	echo "video ok: ffmpeg plays our stream and we play ffmpeg's I, P and B pictures"
else
	echo "video ok: our own streams round trip; no ffmpeg here to compare with"
fi

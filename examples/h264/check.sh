#!/usr/bin/env bash
# inputs: examples/h264/** tool:ffmpeg
set -eu
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
work="$here/../../build/h264-check"
rm -rf "$work"
mkdir -p "$work"
(cd "$here" && "$compiler" main.evg ${CHECK:+--check} -o "$work/h264")
cd "$work"
if command -v ffmpeg > /dev/null && ffmpeg -hide_banner -encoders 2> /dev/null | grep -q libx264; then
	ffmpeg -loglevel error -y -f lavfi -i testsrc2=size=176x112:rate=25 -f lavfi -i sine=duration=1 -t 1 \
		-c:v libx264 -profile:v high -bf 3 -pix_fmt yuv420p -c:a aac high.mp4
	ffmpeg -loglevel error -y -f lavfi -i testsrc=size=160x96:rate=25 -t 1 \
		-c:v libx264 -profile:v baseline -pix_fmt yuv420p baseline.mp4
	ffmpeg -loglevel error -y -f lavfi -i testsrc2=size=96x64:rate=25 -t 1 \
		-c:v libx264 -profile:v main -x264opts slices=3 -bsf:v h264_metadata=aud=insert -f h264 stream.264
	for movie in high.mp4 baseline.mp4 stream.264; do
		./h264 "$movie" mine.yuv > /dev/null
		ffmpeg -loglevel error -y -i "$movie" -fps_mode passthrough -f rawvideo -pix_fmt yuv420p reference.yuv
		cmp mine.yuv reference.yuv
	done
	ffmpeg -loglevel error -y -f lavfi -i testsrc2=size=128x96:rate=25 -t 2 \
		-c:v libx264 -profile:v high -bf 3 -g 10 -pix_fmt yuv420p groups.mp4
	ffmpeg -loglevel error -y -i groups.mp4 -fps_mode passthrough -f rawvideo -pix_fmt yuv420p reference.yuv
	for threads in 1 2 3 4 8; do
		./h264 groups.mp4 - "$threads" > mine.yuv
		cmp mine.yuv reference.yuv
	done
	echo "h264 ok: a High profile movie with B pictures and audio, a Baseline one and an Annex B stream decode to ffmpeg's bytes, and a movie of many groups decodes to the same bytes on 1 to 8 threads"
else
	echo "h264 ok: no ffmpeg with libx264 here to make a movie"
fi

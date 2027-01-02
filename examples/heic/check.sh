#!/usr/bin/env bash
# inputs: examples/heic/** tool:ffmpeg tool:python3
set -eu
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
work="$here/../../build/heic-check"
rm -rf "$work"
mkdir -p "$work"
(cd "$here" && "$compiler" main.evg ${CHECK:+--check} -o "$work/heic")
cd "$work"
if ! command -v python3 > /dev/null || ! command -v ffmpeg > /dev/null ||
	! ffmpeg -hide_banner -encoders 2> /dev/null | grep -q libx265; then
	echo "heic ok: no ffmpeg with libx265 and python3 here to make a picture"
	exit 0
fi
coded() {
	local name=$1 source=$2 format=$3 options=$4
	ffmpeg -loglevel error -y -f lavfi -i "$source" -frames:v 1 -c:v libx265 -pix_fmt "$format" \
		-x265-params "log-level=error:info=0:$options" -f hevc "$name.hevc"
}
samples() {
	ffmpeg -loglevel error -y -i "$1" -f rawvideo -pix_fmt "$3" "$2"
}
same() {
	local name=$1
	shift
	"$work/heic" "$name.heic" "$name.raw" > /dev/null
	python3 "$here/expect.py" "$@"
	cmp "$name.raw" "$name.want"
}
coded whole testsrc2=size=200x120:rate=1 yuv420p crf=24
samples whole.hevc whole.yuv yuv420p
python3 "$here/mux.py" whole.heic whole.hevc
same whole whole.yuv 200 120 whole.want --narrow
for tile in 0 1 2 3 4 5; do
	coded "tile$tile" "testsrc2=size=384x256:rate=1,crop=128:128:$((tile % 3 * 128)):$((tile / 3 * 128))" yuv420p crf=26
done
python3 "$here/mux.py" grid.heic --grid 2x3 --size 370x250 tile0.hevc tile1.hevc tile2.hevc tile3.hevc tile4.hevc tile5.hevc
samples grid.heic grid.yuv yuv420p
same grid grid.yuv 370 250 grid.want --narrow
coded veil mandelbrot=size=200x120:rate=1 gray crf=20:range=full
samples veil.hevc veil.yuv gray
head -c 90 "$here/mux.py" > exif.bin
python3 "$here/mux.py" turned.heic --alpha veil.hevc --exif exif.bin --nclx 1,13,1,0 --clap 100,60,20,-10 --irot 1 --imir 1 \
	--thumb tile0.hevc --wide whole.hevc
same turned whole.yuv 200 120 turned.want --narrow --matrix 1 --alpha veil.yuv --do clap:100:60:20:-10,irot:1,imir:1
"$work/heic" turned.heic turned.raw | grep -q '^60x100, 4 channels, exif 90 bytes'
coded deep testsrc2=size=200x120:rate=1 yuv420p10le crf=20
samples deep.hevc deep.yuv yuv420p10le
python3 "$here/mux.py" deep.heic --nclx 9,16,9,1 deep.hevc
same deep deep.yuv 200 120 deep.want --depth 10 --matrix 9 --deep
"$work/heic" deep.heic deep8.raw --eight > /dev/null
python3 "$here/expect.py" deep.yuv 200 120 deep8.want --depth 10 --matrix 9
cmp deep8.raw deep8.want
coded deepveil mandelbrot=size=200x120:rate=1 gray10le crf=20:range=full
samples deepveil.hevc deepveil.yuv gray10le
python3 "$here/mux.py" deepturned.heic --alpha deepveil.hevc --nclx 9,16,9,1 --irot 3 deep.hevc
same deepturned deep.yuv 200 120 deepturned.want --depth 10 --matrix 9 --deep --alpha deepveil.yuv --do irot:3
python3 "$here/mux.py" gray.heic veil.hevc
same gray veil.yuv 200 120 gray.want --gray
head -c 400 whole.heic > short.heic
if "$work/heic" short.heic short.raw 2> short.err; then
	echo "heic: a file cut short gave an image"
	exit 1
fi
grep -q "lies outside the file\|ends early" short.err
echo "heic ok: a picture, a grid of six tiles cut to size, a 10 bit picture in 16 bits and in 8, one with a 10 bit alpha turned, and a gray one decode to the bytes worked out from ffmpeg's samples; alpha, Exif, a crop, a turn and a mirror are applied; a file cut short is an error"

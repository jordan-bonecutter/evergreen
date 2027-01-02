#!/usr/bin/env bash
# inputs: examples/h265/** std/video/h264/contexts.evg tool:ffmpeg tool:x265 tool:python3
set -eu
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
work="$here/../../build/h265-check"
rm -rf "$work"
mkdir -p "$work"
(cd "$here" && "$compiler" main.evg ${CHECK:+--check} -o "$work/h265")
cd "$work"
if ! command -v ffmpeg > /dev/null || ! ffmpeg -hide_banner -encoders 2> /dev/null | grep -q libx265; then
	echo "h265 ok: no ffmpeg with libx265 here to make a picture"
	exit 0
fi
same() {
	local size=$1 format=$2 options=$3 source=${4:-testsrc2}
	ffmpeg -loglevel error -y -f lavfi -i "$source=size=$size:rate=1" -frames:v 1 -c:v libx265 -pix_fmt "$format" \
		-x265-params "log-level=error:info=0:$options" -f hevc picture.hevc
	ffmpeg -loglevel error -y -i picture.hevc -f rawvideo reference.yuv
	./h265 picture.hevc mine.yuv
	if [ "$format" = gray ] || [ "$format" = gray10le ]; then
		cmp -n "$(stat -c %s reference.yuv)" mine.yuv reference.yuv
	else
		cmp mine.yuv reference.yuv
	fi
}
same 416x240 yuv420p wpp=0:sao=0:no-deblock=1
same 416x240 yuv420p wpp=0
same 416x240 yuv420p wpp=1:crf=12
same 200x120 yuv420p qp=10
same 72x40 yuv420p qp=51
same 640x360 yuv420p preset=veryslow:crf=24 mandelbrot
same 320x200 yuv420p crf=35:ctu=16:min-cu-size=8
same 320x200 yuv420p ctu=32:tu-intra-depth=4:max-tu-size=16
same 136x72 yuv420p lossless=1
same 256x256 yuv420p tskip=1:crf=20:rd=6
same 320x240 yuv420p scaling-list=default
same 320x240 yuv420p slices=3
same 320x240 yuv420p constrained-intra=1:no-strong-intra-smoothing=1
same 320x240 yuv420p cu-lossless=1:crf=30:sao=0
same 322x242 yuv420p10le crf=20
same 320x240 yuv420p12le crf=20
same 320x240 gray crf=20
same 322x242 gray10le crf=25
same 320x240 yuv420p cbqpoffs=5:crqpoffs=-7:crf=25
same 320x240 yuv420p deblock=3,-4:signhide=0:aq-mode=2:crf=30
same 320x240 yuv420p slices=4:wpp=1:crf=26
{
	for size in 4X4 8X8 16X16 32X32; do
		for kind in INTRA INTER; do
			for colour in LUMA CHROMAU CHROMAV; do
				if [ "$size" != 32X32 ] || [ "$colour" = LUMA ]; then
					echo "${kind}${size}_${colour} ="
					count=8
					extra=0
					[ "$size$kind" = 32X32INTER ] && extra=1
					[ "$size" = 4X4 ] && count=4
					for row in $(seq 1 "$count"); do
						line=""
						for column in $(seq 1 "$count"); do
							line="$line$((9 + row * 3 + column * 2 + ${#colour} + extra))"
							[ "$column" != "$count" ] && line="$line,"
						done
						[ "$row" != "$count" ] && line="$line,"
						echo "$line"
					done
					if [ "$size" = 16X16 ] || [ "$size" = 32X32 ]; then
						echo "${kind}${size}_${colour}_DC ="
						echo "$((11 + ${#colour}))"
					fi
				fi
			done
		done
	done
} > lists.txt
same 320x240 yuv420p scaling-list=lists.txt:crf=22
told="a picture with every filter on and off, wavefront rows, slices, lossless blocks, transform skip, default and sent scaling lists, 10 and 12 bits and grey decode to ffmpeg's bytes"
if command -v python3 > /dev/null; then
	raw() {
		python3 "$here/raw.py" picture.hevc "$@"
		ffmpeg -loglevel error -y -i picture.hevc -f rawvideo reference.yuv
		./h265 picture.hevc mine.yuv
		cmp mine.yuv reference.yuv
	}
	raw
	raw --unfiltered
	raw --depth 5
	raw --depth 7 --unfiltered
	raw --segments slice
	raw --segments dependent slice dependent dependent
	raw --depth 6 --segments slice slice dependent slice slice
	raw --segments dependent dependent dependent dependent dependent
	told="$told; so do raw samples of 5 to 8 bits, filtered or not, in slices and dependent segments"
fi
if command -v x265 > /dev/null; then
	ffmpeg -loglevel error -y -f lavfi -i testsrc2=size=320x240:rate=1 -frames:v 1 -pix_fmt yuv420p source.yuv
	x265 --log-level error --no-progress --input source.yuv --input-res 320x240 --fps 1 --frames 1 --cu-lossless --crf 30 \
		--recon rebuilt.yuv -o picture.hevc > /dev/null 2>&1
	./h265 picture.hevc mine.yuv
	cmp mine.yuv rebuilt.yuv
	told="$told; lossless blocks under sample adaptive offsets decode to x265's own reconstruction, where ffmpeg leaves some of their chroma filtered"
fi
ffmpeg -loglevel error -y -f lavfi -i testsrc2=size=128x96:rate=2 -frames:v 2 -c:v libx265 -pix_fmt yuv420p \
	-x265-params "log-level=error:info=0:keyint=1" -f hevc two.hevc
./h265 two.hevc mine.yuv
ffmpeg -loglevel error -y -i two.hevc -frames:v 1 -f rawvideo reference.yuv
cmp mine.yuv reference.yuv
ffmpeg -loglevel error -y -f lavfi -i testsrc2=size=128x96:rate=2 -frames:v 2 -c:v libx265 -pix_fmt yuv420p \
	-x265-params "log-level=error:info=0:keyint=2:bframes=0" -bsf:v filter_units=remove_types=19-21 -f hevc moving.hevc
if ./h265 moving.hevc mine.yuv 2> moving.err; then
	echo "h265: a predicted picture gave samples"
	exit 1
fi
grep -q "P or B slices" moving.err
echo "h265 ok: $told; a predicted picture is refused"

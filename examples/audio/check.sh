#!/usr/bin/env bash
set -eu
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
work="$here/../../build/audio-check"
rm -rf "$work"
mkdir -p "$work"
(cd "$here" && "$compiler" main.evg ${CHECK:+--check} -o "$work/audio")
cd "$work"
if ! command -v ffmpeg > /dev/null; then
	echo "audio ok: built; no ffmpeg here to make and compare files"
	exit 0
fi
source="sine=frequency=440:duration=2"
noise="anoisesrc=d=2:a=0.2:seed=3"
make() {
	ffmpeg -loglevel error -y -f lavfi -i "$source" -f lavfi -i "$noise" \
		-filter_complex "[0][1]amerge=inputs=2" "$@"
}
same() {
	local file=$1 bound=$2
	./audio decode "$file" "$file.s16" > /dev/null
	ffmpeg -loglevel error -y -i "$file" -f s16le "$file.ref.s16"
	read -r largest differing count mine theirs < <(./audio compare "$file.s16" "$file.ref.s16")
	if [ "$largest" -gt "$bound" ] || [ "$mine" -ne "$theirs" ]; then
		echo "audio: $file differs from ffmpeg by up to $largest in $differing of $count samples ($mine against $theirs)"
		exit 1
	fi
}
make -ac 2 -c:a pcm_s16le s16.wav
make -ac 1 -c:a pcm_s24le s24.wav
make -ac 2 -c:a pcm_u8 u8.wav
make -ac 2 -c:a pcm_f32le f32.wav
make -ac 6 -c:a pcm_s32le s32.wav
for file in s16.wav s24.wav u8.wav f32.wav s32.wav; do
	same "$file" 0
done
make -ac 2 -c:a flac -compression_level 12 ffmpeg12.flac
make -ac 2 -ar 96000 -c:a flac -sample_fmt s32 -compression_level 5 ffmpeg24.flac
make -ac 1 -c:a flac -compression_level 0 ffmpeg0.flac
for file in ffmpeg12.flac ffmpeg24.flac ffmpeg0.flac; do
	same "$file" 0
done
if command -v flac > /dev/null; then
	flac -s -f -0 -o fixed.flac s16.wav 2> /dev/null
	flac -s -f -8 -e -p -o lpc.flac s16.wav 2> /dev/null
	flac -s -f -8 -o deep.flac s24.wav 2> /dev/null
	flac -s -f --lax -l 32 -b 8192 -o wide.flac s32.wav 2> /dev/null
	for file in fixed.flac lpc.flac deep.flac wide.flac; do
		same "$file" 0
	done
fi
echo "audio ok: WAV and FLAC decode sample for sample like ffmpeg, and every FLAC's MD5 matches"

#!/usr/bin/env bash
set -eu
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
work="$here/../../build/audio-check"
rm -rf "$work"
mkdir -p "$work"
(cd "$here" && "$compiler" main.evg ${CHECK:+--check} -o "$work/audio")
cd "$work"
timeout 20 ./audio standin > standin.log
if ! diff "$here/standin.expected" standin.log; then
	echo "audio: the pulse clients talked to the stand-in server differently than expected"
	exit 1
fi
if [ "${EVG_AUDIO:-}" = 1 ] && [ -S "${XDG_RUNTIME_DIR:-/nonexistent}/pulse/native" ]; then
	timeout 20 ./audio quiet > quiet.log
	echo "audio: a muted second of tone went to the default sink: $(cat quiet.log)"
else
	echo "audio live sink skipped: set EVG_AUDIO=1 with a pulse socket"
fi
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
ffmpeg -loglevel error -y -f lavfi -i "aevalsrc='if(lt(mod(t,0.25),0.01),sin(2*PI*3000*t),0)+0.1*sin(2*PI*200*t)|0.3*random(0)*lt(mod(t,0.3),0.02)':s=44100:d=2" -c:a pcm_s16le clicks.wav
make -ac 2 -c:a libmp3lame -b:a 128k lame128.mp3
make -ac 1 -ar 22050 -c:a libmp3lame -b:a 48k lame22.mp3
make -ac 2 -ar 8000 -c:a libmp3lame -b:a 16k lame8.mp3
ffmpeg -loglevel error -y -i clicks.wav -c:a libmp3lame -q:a 0 clicks.mp3
for file in lame128.mp3 lame22.mp3 lame8.mp3 clicks.mp3; do
	same "$file" 1
done
if command -v lame > /dev/null; then
	lame --silent -p -b 160 clicks.wav protected.mp3
	lame --silent -m s --resample 24 -b 64 clicks.wav split24.mp3
	lame --silent -m j -b 320 s16.wav joint320.mp3
	lame --silent -V 2 s16.wav variable.mp3
	for file in protected.mp3 split24.mp3 joint320.mp3 variable.mp3; do
		same "$file" 1
	done
fi
ffmpeg -loglevel error -y -i s16.wav -c:a aac -b:a 128k -f adts plain.aac
ffmpeg -loglevel error -y -i clicks.wav -c:a aac -b:a 96k -aac_is 1 -aac_tns 1 -f adts tools.aac
ffmpeg -loglevel error -y -i s16.wav -ac 1 -ar 22050 -c:a aac -b:a 24k -aac_pns 1 -f adts noise.aac
ffmpeg -loglevel error -y -i s16.wav -ar 48000 -c:a aac -b:a 256k -aac_ms 0 -f adts split.aac
for file in plain.aac tools.aac noise.aac split.aac; do
	same "$file" 1
done
wide() {
	local file=$1
	./audio wide "$file" "$file.s32" > /dev/null
	ffmpeg -loglevel error -y -i "$file" -f s32le "$file.ref.s32"
	read -r differing mine theirs < <(./audio compare_wide "$file.s32" "$file.ref.s32")
	if [ "$differing" -ne 0 ] || [ "$mine" -ne "$theirs" ]; then
		echo "audio: $file differs from ffmpeg at full depth ($mine against $theirs samples)"
		exit 1
	fi
}
ffmpeg -loglevel error -y -i s16.wav -c:a aac -b:a 128k movie.m4a
same movie.m4a 1
make -ac 6 -c:a pcm_s24le six24.wav
ffmpeg -loglevel error -y -i s16.wav -c:a alac alac16.m4a
ffmpeg -loglevel error -y -i s24.wav -c:a alac alac24.m4a
ffmpeg -loglevel error -y -i six24.wav -c:a alac alac6.m4a
ffmpeg -loglevel error -y -i clicks.wav -c:a alac -frame_size 1024 -max_prediction_order 30 alac30.m4a
ffmpeg -loglevel error -y -i s16.wav -c:a alac -compression_level 0 alacraw.m4a
for file in alac16.m4a alac24.m4a alac6.m4a alac30.m4a alacraw.m4a; do
	wide "$file"
done
echo "audio ok: WAV and FLAC decode sample for sample like ffmpeg, every FLAC's MD5 matches, ALAC matches ffmpeg bit for bit at full depth, and MP3 and AAC (ADTS and MP4) are within 1 of ffmpeg's samples"

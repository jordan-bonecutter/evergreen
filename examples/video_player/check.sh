#!/usr/bin/env bash
# inputs: examples/video_player/** platforms/wasm32-web/*.mjs tool:node examples/ui_native/*.ttf
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
work=$root/build/ui
mkdir -p "$work"
cp "$root/examples/ui_native/LiberationSans-Regular.ttf" "$work/font.ttf"
cd "$here"
"$compiler" sample/main.evg --root "$root" ${CHECK:+--check} -o "$work/video_sample"
"$work/video_sample" "$work/sample.mpg"
for program in main.evg local; do
	"$compiler" $program --machine wasm32 --platform wasm32-web --root "$root" ${CHECK:+--check} -o "$work/video_player_${program%.evg}.wasm"
done
node --no-warnings "$root/platforms/wasm32-web/run.mjs" "$work/video_player_local.wasm" script | cmp - expected
echo "video player ok; to watch it, serve $root over http and open examples/video_player/index.html"

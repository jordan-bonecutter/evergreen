#!/usr/bin/env bash
# inputs: examples/ui/** platforms/wasm32-web/*.mjs tool:node examples/ui_native/*.ttf
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
mkdir -p "$root/build/ui"
cp "$root/examples/ui_native/LiberationSans-Regular.ttf" "$root/build/ui/font.ttf"
for example in dashboard swipe faces layers slide reach picture masks node_masks downloaded; do
	program=$root/build/ui/$example.wasm
	(cd "$here/$example" && "$compiler" main.evg --machine wasm32 --platform wasm32-web --root "$root" ${CHECK:+--check} -o "$program")
	node --no-warnings "$root/platforms/wasm32-web/run.mjs" "$program" "$here/$example/script" | cmp - "$here/$example/expected"
done
node --no-warnings "$here/masks/uniforms.mjs" "$here/masks/expected"
node --no-warnings "$here/node_masks/composite.mjs" "$here/node_masks/expected"
NO_WEBGL=1 node --no-warnings "$root/platforms/wasm32-web/run.mjs" "$root/build/ui/faces.wasm" | cmp - "$here/faces/unsupported"
NO_SHADERS=1 node --no-warnings "$root/platforms/wasm32-web/run.mjs" "$root/build/ui/faces.wasm" | cmp - "$here/faces/uncompiled"
NO_FILES=1 node --no-warnings "$root/platforms/wasm32-web/run.mjs" "$root/build/ui/faces.wasm" | cmp - "$here/faces/fontless"
echo "ui ok"

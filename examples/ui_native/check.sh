#!/usr/bin/env bash
# inputs: examples/ui_native/** tool:qemu-aarch64 tool:qemu-aarch64-static
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
for program in main.evg bench damage.evg atlas.evg layers frame pictures masks node_masks feeds strokes paths; do
	(cd "$here" && "$compiler" "$program" --root "$root" ${CHECK:+--check} -o "$work/${program%.evg}")
done
cd "$here"
for scene in counter dashboard text sharp; do
	"$work/main" "$scene" | cmp - "$here/$scene.png"
done
"$work/main" texels | cmp - "$here/texels.out"
"$work/main" seam | cmp - "$here/seam.out"
"$work/main" clip | cmp - "$here/clip.out"
"$work/main" hairline | cmp - "$here/hairline.out"
"$work/main" shaded | cmp - "$here/shaded.out"
"$work/main" tap | cmp - "$here/tap.out"
"$work/main" faces | cmp - "$here/faces.out"
"$work/bench" batch 2 | cmp - "$here/bench.out"
"$work/damage" | cmp - "$here/damage.out"
"$work/atlas" | cmp - "$here/atlas.out"
"$work/layers" | cmp - "$here/layers.out"
"$work/pictures" | cmp - "$here/pictures.out"
"$work/masks" | cmp - "$here/masks.out"
"$work/node_masks" | cmp - "$here/node_masks.out"
"$work/feeds" | cmp - "$here/feeds.out"
"$work/strokes" | cmp - "$here/strokes.out"
"$work/strokes" png | cmp - "$here/strokes.png"
"$work/paths" | cmp - "$here/paths.out"
"$work/paths" scene | cmp - "$here/paths.png"
"$work/paths" dashes | cmp - "$here/dashes.png"
"$work/frame" 3 > /dev/null
"$compiler" main.evg --root "$root" --machine aarch64 --platform android/aarch64 ${CHECK:+--check} -o "$work/arm64"
arm=$(command -v qemu-aarch64 || command -v qemu-aarch64-static || true)
if [ -n "$arm" ]; then
	for scene in counter dashboard text sharp; do
		"$arm" "$work/arm64" "$scene" | cmp - "$here/$scene.png"
	done
	"$arm" "$work/arm64" tap | cmp - "$here/tap.out"
	"$arm" "$work/arm64" faces | cmp - "$here/faces.out"
fi
echo "ui_native ok"

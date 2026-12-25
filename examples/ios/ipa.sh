#!/usr/bin/env bash
set -eu
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: ipa.sh path/to/evergreen-compiler [root]}
root=$(cd "$here/../.." && pwd)
app=${APP:-$here}
out=$root/build/$(basename "$app")/ipa
bundle=$out/Payload/Evergreen.app
rm -rf "$out"
mkdir -p "$bundle"
(cd "$app" && "$compiler" main.evg --root "${2:-$root}" --machine aarch64/shared --platform ios/aarch64 ${CHECK:+--check} -o "$bundle/Evergreen")
cp "$app/Info.plist" "$bundle/Info.plist"
cp "$root/examples/ui_native/LiberationSans-Regular.ttf" "$bundle/font.ttf"
cp "$root/examples/ui_native/LICENSE-LiberationSans" "$bundle/LICENSE-font"
printf 'APPL????' > "$bundle/PkgInfo"
(cd "$out" && python3 -I -m zipfile -c evergreen.ipa Payload)
echo "$out/evergreen.ipa"

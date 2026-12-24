#!/usr/bin/env bash
set -eu
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: apk.sh path/to/evergreen-compiler [abi machine platform root]}
abi=${2:-arm64-v8a}
machine=${3:-aarch64/shared}
platform=${4:-android/aarch64/shared/native_activity}
root=$(cd "$here/../.." && pwd)
app=${APP:-$here}
sdk=${ANDROID_HOME:-$HOME/Android/Sdk}
tools=$(ls -d "$sdk"/build-tools/* | tail -1)
out=$root/build/$(basename "$app")/apk
rm -rf "$out"
mkdir -p "$out/lib/$abi"
(cd "$app" && "$compiler" main.evg --root "${5:-$root}" --machine "$machine" --platform "$platform" -o "$out/lib/$abi/libmain.so")
"$tools/aapt2" link -o "$out/bare.apk" --manifest "$app/AndroidManifest.xml" -I "$(ls "$sdk"/platforms/android-*/android.jar | tail -1)"
(cd "$out" && "$tools/aapt" add bare.apk "lib/$abi/libmain.so" > /dev/null)
"$tools/zipalign" -f -P 16 4 "$out/bare.apk" "$out/evergreen.apk"
"$tools/apksigner" sign --ks "${KEYSTORE:-$HOME/.android/debug.keystore}" --ks-pass "pass:${KEYSTORE_PASSWORD:-android}" "$out/evergreen.apk"
echo "$out/evergreen.apk"

#!/usr/bin/env bash
set -eu
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: apk.sh path/to/evergreen-compiler [abi machine platform root]}
abi=${2:-arm64-v8a}
machine=${3:-aarch64}
platform=${4:-aarch64-android/shared/activity}
root=$(cd "$here/../.." && pwd)
sdk=${ANDROID_HOME:-$HOME/Android/Sdk}
tools=$(ls -d "$sdk"/build-tools/* | tail -1)
out=$root/build/android/apk
rm -rf "$out"
mkdir -p "$out/lib/$abi"
(cd "$here" && "$compiler" main.evg --root "${5:-$root}" --machine "$machine" --platform "$platform" -o "$out/lib/$abi/libmain.so")
"$tools/aapt2" link -o "$out/bare.apk" --manifest "$here/AndroidManifest.xml" -I "$(ls "$sdk"/platforms/android-*/android.jar | tail -1)"
(cd "$out" && "$tools/aapt" add bare.apk "lib/$abi/libmain.so" > /dev/null)
"$tools/zipalign" -f -P 16 4 "$out/bare.apk" "$out/evergreen.apk"
"$tools/apksigner" sign --ks "${KEYSTORE:-$HOME/.android/debug.keystore}" --ks-pass "pass:${KEYSTORE_PASSWORD:-android}" "$out/evergreen.apk"
echo "$out/evergreen.apk"

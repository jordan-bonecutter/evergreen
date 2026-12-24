#!/usr/bin/env bash
set -eu
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: emulator.sh path/to/evergreen-compiler [adb-serial]}
root=$(cd "$here/../.." && pwd)
app=${APP:-$here}
package=$(sed -n 's/.*package="\([^"]*\)".*/\1/p' "$app/AndroidManifest.xml")
adb=${ANDROID_HOME:-$HOME/Android/Sdk}/platform-tools/adb
variant=$root/build/$(basename "$app")/x86_64
rm -rf "$variant"
mkdir -p "$variant/platforms"
ln -s "$root/core" "$root/std" "$root/machines" "$variant/"
cp -r "$root/platforms/x86_64-linux" "$variant/platforms/x86_64-android"
sed -i 's/"libc.so.6", "libm.so.6"/"libc.so", "libm.so"/' "$variant/platforms/x86_64-android/shared/libc.evg"
cp -r "$root/platforms/aarch64-android/shared/activity" "$variant/platforms/x86_64-android/shared/activity"
apk=$(bash "$here/apk.sh" "$compiler" x86_64 x86_64/shared x86_64-android/shared/activity "$variant")
"$adb" ${2:+-s "$2"} install -r "$apk"
"$adb" ${2:+-s "$2"} logcat -c
"$adb" ${2:+-s "$2"} shell am start -n "$package/android.app.NativeActivity"
sleep 3
"$adb" ${2:+-s "$2"} logcat -d -s evergreen

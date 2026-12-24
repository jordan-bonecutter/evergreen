#!/usr/bin/env bash
set -eu
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: emulator.sh path/to/evergreen-compiler [adb-serial]}
root=$(cd "$here/../.." && pwd)
app=${APP:-$here}
package=$(sed -n 's/.*package="\([^"]*\)".*/\1/p' "$app/AndroidManifest.xml")
adb=${ANDROID_HOME:-$HOME/Android/Sdk}/platform-tools/adb
apk=$(bash "$here/apk.sh" "$compiler" x86_64 x86_64/shared android/x86_64/shared/native_activity)
"$adb" ${2:+-s "$2"} install -r "$apk"
"$adb" ${2:+-s "$2"} logcat -c
"$adb" ${2:+-s "$2"} shell am start -n "$package/android.app.NativeActivity"
sleep 3
"$adb" ${2:+-s "$2"} logcat -d -s evergreen

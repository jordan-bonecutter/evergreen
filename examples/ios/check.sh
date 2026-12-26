#!/usr/bin/env bash
# inputs: examples/ios/** tests/ios/** tests/shared/** tool:python3 tool:clang tool:ld.lld tool:qemu-aarch64 env:ANDROID_HOME
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
stand_in=$root/tests/ios
ipa=$(bash "$here/ipa.sh" "$compiler")
python3 -I -m zipfile -l "$ipa" | awk 'NR > 1 { print $1 }' | sort | cmp - "$here/layout"
echo "ios ok: an unsigned .ipa holds Payload/Evergreen.app with its Info.plist, font and Mach-O"
source "$root/tests/shared/freestanding.sh"
out=$root/build/ios/ipa
if freestanding "$out/uikit" "$stand_in/host.c" "$stand_in/dyld.c" "$stand_in/libsystem.c" "$stand_in/objc.c" "$stand_in/uikit.c" "$stand_in/gles.c"; then
	qemu-aarch64 "$out/uikit" run "$out/Payload/Evergreen.app/Evergreen" | cmp - "$here/expected"
	echo "ios ok: a stand-in for UIKit launches the app, which makes its window, view, EAGL context and display link, lays out, draws frames and counts a tap"
else
	echo "ios app compiles; not run: no clang, lld or qemu-aarch64"
fi

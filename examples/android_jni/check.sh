#!/usr/bin/env bash
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
out=$root/build/android_jni
mkdir -p "$out"
(cd "$here" && "$compiler" main.evg --root "$root" --machine aarch64/shared --platform android/aarch64/shared/native_activity ${CHECK:+--check} -o "$out/libmain.so")
if command -v llvm-readelf > /dev/null; then
	llvm-readelf -h -l -d -r --dyn-syms "$out/libmain.so" > "$out/libmain.txt"
	while read -r wanted; do
		grep -Eq -- "$wanted" "$out/libmain.txt" || { echo "FAIL android_jni: libmain.so has no line like: $wanted"; exit 1; }
	done < "$here/wanted"
	if grep -Eq 'RWE|TEXTREL' "$out/libmain.txt"; then
		echo "FAIL android_jni: libmain.so has memory that is writable and executable"
		exit 1
	fi
fi
if (cd "$here" && "$compiler" refused/escaped.evg --root "$root" --machine aarch64/shared --platform android/aarch64/shared/native_activity -o "$out/refused" 2>&1 || true) | grep -q 'returns a reference to `held`, which does not outlive the call'; then
	echo "android_jni ok: a local reference that leaves the scope of its thread is refused"
else
	echo "FAIL android_jni: a local reference left the scope of its thread"
	exit 1
fi
dexdump=$(ls "${ANDROID_HOME:-$HOME/Android/Sdk}"/build-tools/*/dexdump 2> /dev/null | tail -1 || true)
if [ -n "$dexdump" ]; then
	for class in door listener started; do
		(cd "$here" && "$compiler" "$class.evg" --root "$root" ${CHECK:+--check} -o "$out/$class")
		"$out/$class" > "$out/$class.dex"
		"$dexdump" "$out/$class.dex" | grep -E "^ +(Class descriptor|Superclass|#[0-9]|name|type|access) +:" | cmp - "$here/$class.txt"
	done
	echo "android_jni ok: the activity compiles for arm64 and dexdump reads the classes the compiler wrote"
else
	echo "android_jni compiles; the dex file is not read back: no dexdump"
fi

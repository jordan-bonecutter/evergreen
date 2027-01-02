#!/usr/bin/env bash
set -e
set -o pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
source tests/cache.sh
EVG=${EVG:-build/stage2}
links=$(find core std machines platforms -type l)
if [ -n "$links" ]; then
	echo "FAIL library/links: a platform or machine shares a file through its parents file, not a symbolic link:"
	echo "$links"
	exit 1
fi
WIDE='/std/jpeg/(colour32|packing|ycc32)\.evg$'
CIPHER='/std/crypto/rounds\.evg$'
JNI='/std/jni/(arguments|arrival|attachment|callbacks|env|field|frame|global|loader|local|method|returned|value|vm)\.evg$'
ACTIVITY='/platforms/(android|parts/gles)/[a-z_]+\.evg$'
LINUX='/std/(net|epoll|http|wayland|audio/pulse|process|ui/desktop_font)/|/std/tls/(connect|handshaking)\.evg$|/std/mem/shared_memory\.evg$|/std/web/serve\.evg$'
STATIC='/std/(sync/channel|region|kernel|async/threaded|http/threaded)/|/std/sync/mutex\.evg$|/std/thread/'
WEB='/std/(ui|html|download|event_field)/'
OBJC='/std/objc/'
LOADER='/platforms/x86_64-linux/(loader|library|egl|gbm)\.evg$|/platforms/parts/(gles|renderbuffer)/'
ZONEINFO='/std/time/tz/files\.evg$'
X11='/std/(ui/)?x11/'
METAL='/std/(env|fs)/|/std/tls/(connect|handshaking)\.evg$|/std/x509/system_roots\.evg$'
reached() {
	local top=$1 path=$2 parent
	find "$PWD/$top/$path" -maxdepth 1 -name '*.evg' | sort
	if [ -f "$PWD/$top/$path/parents" ]; then
		while read -r parent; do
			[ -n "$parent" ] && reached "$top" "$parent"
		done < "$PWD/$top/$path/parents"
	fi
}
chain() {
	local top=$1 path=$2
	while [ -d "$PWD/$top/$path" ]; do
		reached "$top" "$path"
		[ "$path" = "${path%/*}" ] && break
		path=${path%/*}
	done
}
verified() {
	local machine=$1 platform=$2
	shift 2
	printf '%s\n' "$@" | xargs "$EVG" --library --root "$PWD" --machine "$machine" --platform "$platform"
}
platforms=()
library() {
	local files
	platforms+=("$2")
	files=$({
		find "$PWD/core" "$PWD/std" -name '*.evg'
		chain platforms "$2" | awk -F/ '!seen[$NF]++'
		chain machines "$1"
	} | sort -u | grep -Ev "$3")
	cached "library/$1 on $2" -- verified "$1" "$2" $files
}
library x86_64 x86_64-linux "$WEB|$JNI|$WIDE|$OBJC|$CIPHER"
library x86_64/v3 x86_64-linux "$WEB|$JNI|$OBJC|$CIPHER"
library x86_64/v3/aes x86_64-linux "$WEB|$JNI|$OBJC"
library x86_64/shared x86_64-linux/shared "$WEB|$JNI|$WIDE|$STATIC|$OBJC|$LOADER|$CIPHER"
library aarch64 android/aarch64 "$X11|$WEB|$JNI|$ACTIVITY|$WIDE|$STATIC|$OBJC|$CIPHER"
library aarch64/shared android/aarch64/shared/native_activity "$X11|$WEB|$WIDE|$STATIC|$OBJC|$CIPHER"
library x86_64/shared android/x86_64/shared/native_activity "$X11|$WEB|$WIDE|$STATIC|$OBJC|$CIPHER"
library wasm32 wasm32-wasi "$X11|$WEB|$JNI|$LINUX|$WIDE|$STATIC|$OBJC|$ZONEINFO|$CIPHER"
library wasm32 wasm32-web "$X11|/std/(env|fs)/|/std/x509/system_roots\.evg$|/std/ui/(android|ios|wayland)/|$JNI|$LINUX|$WIDE|$STATIC|$OBJC|$ZONEINFO|$CIPHER"
library aarch64/shared ios/aarch64 "$X11|$WEB|$JNI|$LINUX|$WIDE|$STATIC|$CIPHER"
library x86_64 x86_64-windows "$X11|$WEB|$JNI|$LINUX|$WIDE|$STATIC|$OBJC|$CIPHER"
library arm32 arm32-linux "$WEB|$JNI|$WIDE|$OBJC|$CIPHER"
shadowed() {
	local platform
	for platform in $(printf '%s\n' "${platforms[@]}" | sort -u); do
		chain platforms "$platform" | sed "s|^$PWD/||" |
			awk -F/ -v p="$platform" 'seen[$NF] { print p ": " $0 " hidden by " seen[$NF]; next } { seen[$NF] = $0 }'
	done
}
hidden=$(shadowed)
while read -r platform file _ _ winner; do
	if [ -n "$file" ] && cmp -s "$file" "$winner"; then
		echo "FAIL library/shadowed: $file is the same as $winner, which hides it on ${platform%:}; delete it"
		exit 1
	fi
done <<< "$hidden"
if [ "$hidden" != "$(cat tests/library/shadowed)" ]; then
	echo "FAIL library/shadowed: the files a parents chain hides changed; if each is meant, tests/library/shadowed becomes:"
	echo "$hidden"
	exit 1
fi
contracts() {
	local files=("machines/$1/signed.evg" "machines/$1/unsigned.evg" "machines/$1/float.evg")
	[ -f "machines/$1/bits.evg" ] && files+=("machines/$1/bits.evg")
	awk -f tests/library/contracts.awk "${files[@]}"
}
clauses() {
	awk '{ print substr($0, match($0, / (where|ensures) /) + 1) }' | sort
}
for machine in aarch64 wasm32; do
	differing=$(awk -F'\t' 'NR == FNR { seen[$1] = $2; next } ($1 in seen) && seen[$1] != $2 { print $1 }' \
		<(contracts x86_64) <(contracts "$machine"))
	if [ -n "$differing" ] || ! diff <(contracts x86_64 | clauses) <(contracts "$machine" | clauses); then
		echo "FAIL library/contracts: the trusted number contracts of x86_64 and $machine differ${differing:+ at }$differing"
		exit 1
	fi
done
differing=$(awk -F'\t' 'NR == FNR { seen[$1] = $2; next } ($1 in seen) && seen[$1] != $2 { print $1 }' \
	<(contracts x86_64) <(contracts arm32))
if [ -n "$differing" ] || ! diff <(contracts x86_64 | clauses | uniq) <(contracts arm32 | clauses | uniq); then
	echo "FAIL library/contracts: the trusted number contracts of x86_64 and arm32 differ${differing:+ at }$differing"
	exit 1
fi
cached library/option_reference -- "$EVG" --library --root "$PWD" --machine x86_64 --platform x86_64-linux tests/library/option_reference.evg
untyped() {
	root=build/untyped
	rm -rf "$root" && mkdir -p "$root" && cp -r core std machines platforms "$root" || return 1
	sed -i 's/^\tlet filled: usize = 0;/\tlet filled = 0;/' "$root/std/random/random.evg" || return 1
	wanted="$root/std/random/random.evg:4:15: this number needs a type, as in \`let x: u64 = 1;\`, needed by \`fill_random\` called at tests/library/untyped.evg:5:13"
	if [ "$("$EVG" --root "$root" tests/library/untyped.evg -o build/untyped/out 2>&1)" != "$wanted" ]; then
		echo "FAIL library/untyped: a number without a type in the library is not reported where it stands"
		return 1
	fi
	cp tests/library/std/spill.evg "$root/std/spill.evg" || return 1
	"$EVG" --root "$root" tests/library/spilled_numbers.evg --check -o build/untyped/numbers || return 1
	[ "$(build/untyped/numbers)" = 2 ] || return 1
	wanted="tests/library/spilled_writers.evg:6:17: \`same\` moves values of \`T\` in a way a \`&mut\` cannot be, and here \`T\` is \`&mut usize\`: at $root/std/spill.evg:4:12 two references passed to this call reach \`items\`, and one of them can write to it"
	if [ "$("$EVG" --root "$root" tests/library/spilled_writers.evg -o build/untyped/out 2>&1)" != "$wanted" ]; then
		echo "FAIL library/spilled_writers: a type only the library asks for is not borrow-checked"
		return 1
	fi
}
cached library/untyped "glob core/**" "glob std/**" "glob machines/**" "glob platforms/**" "glob tests/library/**" -- untyped
echo "the library is verified"

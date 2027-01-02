freestanding() {
	local out=$1 linker objects=() source
	shift
	linker=$(command -v ld.lld || ls "${ANDROID_HOME:-$HOME/Android/Sdk}"/build-tools/*/lld-bin/lld 2> /dev/null | tail -1)
	command -v qemu-aarch64 > /dev/null && command -v clang > /dev/null && [ -n "$linker" ] || return 1
	for source in "$@"; do
		objects+=("$out.$(basename "$source" .c).o")
		clang --target=aarch64-linux-gnu -ffreestanding -fno-stack-protector -O1 -DFREESTANDING -c "$source" -o "${objects[-1]}" 2> /dev/null || return 1
	done
	"$linker" -flavor gnu -static -o "$out" "${objects[@]}"
}
freestanding32() {
	local out=$1 linker objects=() source mode
	shift
	linker=$(command -v ld.lld || ls "${ANDROID_HOME:-$HOME/Android/Sdk}"/build-tools/*/lld-bin/lld 2> /dev/null | tail -1)
	command -v qemu-arm > /dev/null && command -v clang > /dev/null && [ -n "$linker" ] || return 1
	for source in "$@"; do
		objects+=("$out.$(basename "$source" .c).o")
		mode=-mthumb
		[ "$(basename "$source")" = loader.c ] && mode=-marm
		clang --target=armv7a-linux-gnueabi -march=armv7ve -mfloat-abi=softfp -mfpu=neon $mode -ffreestanding -fno-stack-protector -O1 -DFREESTANDING -c "$source" -o "${objects[-1]}" 2> /dev/null || return 1
	done
	"$linker" -flavor gnu -static -o "$out" "${objects[@]}"
}

#!/usr/bin/env bash
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
for program in main wire probe pulse fonts dmabuf_probe; do
	(cd "$here" && "$compiler" "$program.evg" --root "$root" ${CHECK:+--check} -o "$work/$program")
done
"$work/wire" | cmp - "$here/wire.out"
fixture=$work/font_tree
font=$root/examples/ui_native/LiberationSans-Regular.ttf
mkdir -p "$fixture/conf" "$fixture/user" "$fixture/shared/noto" "$fixture/shared/truetype/liberation" "$fixture/plain"
printf '<fontconfig><alias><family>sans-serif</family><prefer><family>Broken' > "$fixture/conf/10-broken.conf"
cat > "$fixture/conf/60-prefer.conf" <<'CONF'
<fontconfig>
	<!-- <alias><family>sans-serif</family><prefer><family>Commented Sans</family></prefer></alias> -->
	<alias><family>serif</family><prefer><family>Some Serif</family></prefer></alias>
	<alias binding="same">
		<family> sans-serif </family>
		<prefer><family>Missing Sans</family><family>DejaVu Sans</family><family>Noto Sans</family></prefer>
	</alias>
</fontconfig>
CONF
printf '<alias><family>sans-serif</family><prefer><family>Noto Sans</family><family>Later Sans</family></prefer></alias>' > "$fixture/conf/65-later.conf"
echo "not a font" > "$fixture/user/DejaVuSans.ttf"
cp "$font" "$fixture/shared/noto/NotoSans-Regular.ttf"
cp "$font" "$fixture/shared/truetype/liberation/LiberationSans-Regular.ttf"
cp "$font" "$fixture/shared/DejaVuSansMono.ttf"
echo "readme" > "$fixture/shared/README"
cp "$font" "$fixture/plain/FooSans-Bold.ttf"
cp "$font" "$fixture/plain/FooSans.otf"
cp "$font" "$fixture/plain/BarSerif.ttf"
"$work/fonts" "$fixture" | cmp - "$here/fonts.out" || { "$work/fonts" "$fixture"; exit 1; }
stand_in() {
	local program=$1 mode=$2 socket=$work/stand_in.sock status=0
	rm -f "$socket"
	python3 -I "$here/stand_in.py" "$socket" "$mode" > "$work/$mode.server" &
	local server=$!
	for try in $(seq 1 100); do
		[ -S "$socket" ] && break
		sleep 0.05
	done
	WAYLAND_DISPLAY="$socket" "$work/$program" > "$work/$mode.app" 2>&1 || status=$?
	wait "$server"
	echo "exit $status" >> "$work/$mode.app"
	cat "$work/$mode.server" "$work/$mode.app"
}
stand_in main shm | cmp - "$here/selected" || { stand_in main shm; exit 1; }
echo "wayland ok: a stand-in compositor sees the paragraph dragged and highlighted, control with the keymap's c set the selection, its text pasted through a pipe, image/png refused, the source cancelled and destroyed, escape clearing the highlight and then closing"
paced() {
	local program=$1 mode=$2 socket=$work/paced.sock
	rm -f "$socket"
	python3 -I "$here/paced.py" "$socket" "$mode" &
	local server=$!
	for try in $(seq 1 100); do
		[ -S "$socket" ] && break
		sleep 0.05
	done
	WAYLAND_DISPLAY="$socket" "$work/$program" > "$work/paced.app" 2>&1 || { cat "$work/paced.app"; exit 1; }
	wait "$server"
}
paced main click
paced pulse pulse
interpreter() {
	python3 -I -c 'import struct, sys
data = open(sys.argv[1], "rb").read()
at, size, count = struct.unpack_from("<Q", data, 32)[0], *struct.unpack_from("<HH", data, 54)
print("dynamic" if any(struct.unpack_from("<I", data, at + i * size)[0] == 3 for i in range(count)) else "static")' "$1"
}
[ "$(interpreter "$work/pulse")" = static ] && [ "$(interpreter "$work/main")" = dynamic ]
echo "wayland ok: a window drawn on the CPU links static, one that may draw with the GPU for glibc's loader"
stand_in main dmabuf > "$work/dmabuf.seen"
if grep -E -q "drawing on the CPU into shared memory: (lib(EGL|gbm)\.so\.1 cannot be loaded|no render node)" "$work/dmabuf.seen"; then
	echo "wayland GPU paths skipped: $(grep 'std::ui::wayland:' "$work/dmabuf.seen")"
else
	cmp "$work/dmabuf.seen" "$here/selected.dmabuf" || { cat "$work/dmabuf.seen"; exit 1; }
	echo "wayland ok: GLES draws into a linear dmabuf and the stand-in reads every frame upright from it"
	stand_in main foreign | cmp - "$here/selected.foreign" || { stand_in main foreign; exit 1; }
	stand_in main refuse | cmp - "$here/selected.refused" || { stand_in main refuse; exit 1; }
	echo "wayland ok: the window draws in shared memory, saying why, when the compositor lists no layout the GPU draws into or refuses the dmabuf"
fi
display=${WAYLAND_DISPLAY:-wayland-0}
case "$display" in
/*) socket=$display ;;
*) socket=${XDG_RUNTIME_DIR:-/nonexistent}/$display ;;
esac
if [ "${EVG_WINDOWS:-}" = 1 ] && [ -S "$socket" ]; then
	"$work/probe" | cmp - <(echo "the compositor took a shared buffer passed over the socket")
	"$work/dmabuf_probe"
	echo "wayland ok: the wire transcript, and a live compositor took a shared buffer and a dmabuf"
else
	echo "wayland live probes skipped: set EVG_WINDOWS=1 with a compositor at $socket"
fi

#!/usr/bin/env bash
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
out=${XDG_CACHE_HOME:-$HOME/.cache}/evg/root-test.$$
trap 'rm -rf "$out"' EXIT
mkdir -p "$out/bin" "$out/app" "$out/library"
cp "$compiler" "$out/bin/evg"
"$compiler" "$root/compiler/main.evg" -o "$out/bin/bare"
cp -r "$root/core" "$root/std" "$root/machines" "$root/platforms" "$out/library"
cp "$here/marker.evg" "$out/library/std/marker.evg"
cp "$here/hello.evg" "$out/app/main.evg"
cp "$here/marked.evg" "$out/app/marked.evg"
mkdir -p "$out/overlay/std/twin" "$out/library/std/twin"
cp "$here/overlay_marker.evg" "$out/overlay/std/marker.evg"
cp "$here/lonely.evg" "$out/overlay/std/lonely.evg"
cp "$here/twin_a.evg" "$out/overlay/std/twin/a.evg"
cp "$here/based.evg" "$out/library/std/based.evg"
cp "$here/twin_b.evg" "$out/library/std/twin/b.evg"
cp "$here/layered.evg" "$out/app/layered.evg"
cp "$here/mixed.evg" "$out/app/mixed.evg"
mkdir -p "$out/overlay/platforms"
cp -r "$root/platforms/x86_64-linux" "$out/overlay/platforms/x86_64-linux"
cp "$here/stamp.evg" "$out/overlay/platforms/x86_64-linux/stamp.evg"
cp "$here/stamped.evg" "$out/app/stamped.evg"
cp "$here/configured.evg" "$here/overlaid_platform.evg" "$out/app"
mkdir -p "$out/overlay/platforms/plan9"
mkdir -p "$out/parted/platforms/parts"
cp -r "$root/platforms/parts/linux" "$out/parted/platforms/parts/linux"
cp "$here/shadow.evg" "$out/parted/platforms/parts/linux/shadow.evg"
cp "$here/shadowed.evg" "$out/app/shadowed.evg"
cd "$out/app"
transcript() {
	local status=0
	env -u EVG_ROOT "$@" > stdout 2> stderr || status=$?
	cat stdout
	echo "stderr:"
	cat stderr
	echo "status $status"
}
{
	echo "carried:"
	transcript "$out/bin/evg" . -o hello
	./hello
	echo "build:"
	transcript "$out/bin/evg" build . -o built
	./built
	echo "carried has no marker:"
	transcript "$out/bin/evg" marked.evg -o marked
	echo "--root wins:"
	transcript "$out/bin/evg" marked.evg --root "$out/library" -o marked
	./marked
	echo "EVG_ROOT wins:"
	transcript env EVG_ROOT="$out/library" "$out/bin/evg" marked.evg -o marked
	./marked
	echo "--root wins over EVG_ROOT:"
	transcript env EVG_ROOT=/nowhere "$out/bin/evg" marked.evg --root "$out/library" -o marked
	./marked
	echo "EVG_ROOT not a directory:"
	transcript env EVG_ROOT=/nowhere "$out/bin/evg" .
	echo "--root not a directory:"
	transcript "$out/bin/evg" . --root /nowhere
	echo "an overlay root ahead of the library, first root wins per module:"
	transcript "$out/bin/evg" layered.evg --root "$out/overlay" --root "$out/library" -o layered
	./layered
	echo "EVG_ROOT lists the same roots in the same order:"
	transcript env EVG_ROOT="$out/overlay:$out/library" "$out/bin/evg" layered.evg -o layered
	./layered
	echo "the library first hides the overlay:"
	transcript "$out/bin/evg" marked.evg --root "$out/library" --root "$out/overlay" -o marked
	./marked
	echo "--root overlays EVG_ROOT:"
	transcript env EVG_ROOT="$out/library" "$out/bin/evg" layered.evg --root "$out/overlay" -o layered
	./layered
	echo "an overlay alone stacks on the carried library:"
	transcript "$out/bin/evg" marked.evg --root "$out/overlay" -o marked
	./marked
	echo "the platform comes from the first root holding it:"
	transcript "$out/bin/evg" stamped.evg --root "$out/overlay" --root "$out/library" -o stamped
	./stamped
	echo "the base's platform has no stamp:"
	transcript "$out/bin/evg" stamped.evg --root "$out/library" -o stamped
	echo "a platform's parent comes from the first root holding it, the platform from its own:"
	transcript "$out/bin/evg" shadowed.evg --root "$out/parted" --root "$out/library" -o shadowed
	./shadowed
	echo "without that root the parent is the library's:"
	transcript "$out/bin/evg" shadowed.evg --root "$out/library" -o shadowed
	echo "a part is not a platform:"
	transcript "$out/bin/evg" . --root "$out/library" --platform parts/linux -o parted
	echo "a module directory comes whole from the first root holding it:"
	transcript "$out/bin/evg" mixed.evg --root "$out/overlay" --root "$out/library" -o mixed
	echo "cfg asks the carried library which platforms exist:"
	transcript "$out/bin/evg" configured.evg -o configured
	./configured
	echo "a platform only an overlay holds satisfies cfg:"
	transcript "$out/bin/evg" overlaid_platform.evg --root "$out/overlay" -o overlaid
	./overlaid
	echo "without the overlay that platform does not exist:"
	transcript "$out/bin/evg" overlaid_platform.evg -o overlaid
	echo "unknown command:"
	transcript "$out/bin/evg" biuld .
	echo "no library:"
	transcript "$out/bin/bare" . -o hello
} | sed "s#$out#OUT#g" | cmp - "$here/expected.out"
cd "$root"
relative=$(realpath --relative-to=. "$compiler")
for spelling in "$relative" "./$relative" "$(realpath "$compiler")" "$root/./$relative"; do
	env -u EVG_ROOT "$spelling" tests/reject/str_wrong_length.evg -o "$out/spelled" > "$out/spelled.err" 2>&1 || true
	cmp "$out/spelled.err" tests/reject/str_wrong_length.err
done
echo "root ok: the compiler carries its library, --root and EVG_ROOT win and stack as overlays, build is a verb, and errors spell the library the same however the compiler is invoked"

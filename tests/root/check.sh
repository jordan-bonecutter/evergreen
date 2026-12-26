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
	echo "EVG_ROOT not a library:"
	transcript env EVG_ROOT=/nowhere "$out/bin/evg" .
	echo "unknown command:"
	transcript "$out/bin/evg" biuld .
	echo "no library:"
	transcript "$out/bin/bare" . -o hello
} | sed "s#$out#OUT#g" | cmp - "$here/expected.out"
echo "root ok: the compiler carries its library, --root and EVG_ROOT win, build is a verb"

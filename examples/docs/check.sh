#!/usr/bin/env bash
set -eu
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
out=$root/build/docs
rm -rf "$out"
mkdir -p "$out/src"
"$compiler" "$here" --root "$root" ${CHECK:+--check} -o "$root/build/docs-generator"
"$root/build/docs-generator" "$root" "$out"
fail() {
	echo "FAIL docs: $1"
	exit 1
}
grep -q 'href="std.ui.html#Node"' "$out/std.ui.native.html" || fail "std::ui::native does not link std::ui's Node"
grep -q 'href="std.html#VecIter.Iterator"' "$out/std.html" || fail "Iterator does not list VecIter among its implementers"
grep -q 'href="std.ui.html"' "$out/index.html" || fail "the index does not list std::ui"
names=$(grep -c '^\["' "$out/search.js")
[ "$names" -gt 4000 ] || fail "the search index holds only $names names"
grep -q 'id="L1"' "$out/src/std.vec.evg.html" || fail "std/vec.evg has no source page"
echo "docs ok: $names names"

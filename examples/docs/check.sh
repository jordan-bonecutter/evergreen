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
grep -q '<p class="doc">An owned, growable run of <code>T</code>' "$out/std.html" || fail "Vec's doc comment is not under its heading"
grep -q '<span class="gist">An owned, growable run' "$out/std.html" || fail "the index does not summarise Vec by its doc comment"
grep -q 'id="Vec.push"' "$out/std.html" && grep -A3 'id="Vec.push"' "$out/std.html" | grep -q 'class="doc">Appends' || fail "a member's doc comment is not shown"
grep -q 'std.audio.wav.html">std::audio::wav</a></td><td>Decodes a WAVE file' "$out/index.html" || fail "a module without a BASICS row is not summarised by its namesake file's doc comment"
echo "docs ok: $names names"

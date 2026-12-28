#!/usr/bin/env bash
# inputs: examples/docs/** core/** std/** machines/** platforms/** doc/**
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
grep -q 'href="std.collections.html#VecIter.Iterator"' "$out/std.iter.html" || fail "Iterator does not list VecIter among its implementers"
grep -q 'href="std.ui.html"' "$out/index.html" || fail "the index does not list std::ui"
grep -q '<i>use</i> std::ui::native::[A-Za-z_]*;' "$out/std.ui.native.html" || fail "std::ui::native's use line is not Evergreen"
grep -q '^\["Vec::push",' "$out/search.js" || fail "the search index does not spell Vec::push"
grep -q '>Vec::push</a>' "$out/std.collections.html" || fail "std::collections's index does not spell Vec::push"
if sed 's/<[^>]*>//g' "$out/index.html" | grep -q 'std\.ui'; then
	fail "the index spells a module path with dots"
fi
names=$(grep -c '^\["' "$out/search.js")
[ "$names" -gt 4000 ] || fail "the search index holds only $names names"
grep -q '<p class="doc">An owned, growable run of <code>T</code>' "$out/std.collections.html" || fail "Vec's doc comment is not under its heading"
grep -q '<span class="gist">An owned, growable run' "$out/std.collections.html" || fail "the index does not summarise Vec by its doc comment"
grep -q 'id="Vec.push"' "$out/std.collections.html" && grep -A3 'id="Vec.push"' "$out/std.collections.html" | grep -q 'class="doc">Appends' || fail "a member's doc comment is not shown"
grep -q 'std.audio.wav.html">std::audio::wav</a></td><td>Decodes a WAVE file' "$out/index.html" || fail "a module without a BASICS row is not summarised by its namesake file's doc comment"
grep -q 'href="src/std.collections.html#vec.evg-L' "$out/std.collections.html" || fail "Vec's members do not link into std::collections's source page"
grep -q 'id="vec.evg-L1"' "$out/src/std.collections.html" || fail "std::collections's source page does not hold std/collections/vec.evg"
grep 'id="Vec.push"' "$out/std.collections.html" | grep -q '<b>push</b>(value: T)' || fail "Vec::push links its generic parameter T"
grep 'id="Vec.try_index"' "$out/std.collections.html" | grep -q '<b>try_index</b>(at: <a href="machine.html#usize">usize</a>)' || fail "Vec::try_index's usize does not link to the machine's usize"
grep -q '<i>trait</i> <b>App</b>&lt;M: <a href="std.ops.html#Clone">Clone</a>&gt;' "$out/std.ui.html" || fail "std::ui's App does not link std::ops's Clone, or links its parameter M"
grep -q '<b>decimal</b>(digits: <a href="core.html#Integer">Integer</a>' "$out/core.html" || fail "core::decimal's Integer does not link to the built-in type"
grep -q '^pre a { color: inherit; }' "$out/style.css" || fail "signature links do not keep the code colour"
read -r links signed missed < <(cd "$out" && find . -name '*.html' | sed 's|^\./||' | sort | xargs awk '
FNR == 1 { page = FILENAME; folder = page; sub(/[^\/]*$/, "", folder); known[page] = 1; inside = 0 }
{
	rest = $0
	while (match(rest, / id="[^"]*"/)) { known[page "#" substr(rest, RSTART + 5, RLENGTH - 6)] = 1; rest = substr(rest, RSTART + RLENGTH) }
	rest = $0
	while (match(rest, /<pre|<\/pre>|href="[^"]*"/)) {
		token = substr(rest, RSTART, RLENGTH); rest = substr(rest, RSTART + RLENGTH)
		if (token == "<pre") { inside = 1; continue }
		if (token == "</pre>") { inside = 0; continue }
		href = substr(token, 7, length(token) - 7)
		if (href ~ /^[a-z]+:/ || href !~ /(\.html|^)(#|$)/) continue
		cut = index(href, "#"); file = cut ? substr(href, 1, cut - 1) : href
		target = file == "" ? page : folder file
		while (target ~ /[^\/.][^\/]*\/\.\.\//) sub(/[^\/.][^\/]*\/\.\.\//, "", target)
		if (cut) target = target "#" substr(href, cut + 1)
		links++; if (inside) signed++
		wanted[links] = target; from[links] = page
	}
}
END {
	for (i = 1; i <= links; i++) if (!(wanted[i] in known)) { missed++; if (missed <= 10) print "missing " wanted[i] " from " from[i] > "/dev/stderr" }
	print links + 0, signed + 0, missed + 0
}')
[ "$missed" -eq 0 ] || fail "$missed of $links links reach no page or id"
[ "$signed" -gt 15000 ] || fail "only $signed links sit inside signatures"
files=$(find "$out" -type f | wc -l)
[ "$files" -lt 200 ] || fail "the site has $files files"
large=$(find "$out" -type f -size +1500k)
[ -z "$large" ] || fail "pages over 1.5 MB: $large"
echo "docs ok: $names names, $files files, $links links ($signed in signatures), every one reaching its id"

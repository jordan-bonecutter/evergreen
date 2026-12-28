#!/usr/bin/env bash
# inputs: tracked:*.evg editor/tree-sitter-evergreen/** tool:tree-sitter tool:make tool:cc
set -eu
set -o pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../tree-sitter-evergreen"
root=$(cd ../.. && pwd)
export TREE_SITTER_LIBDIR=$root/build/tree-sitter
mkdir -p "$TREE_SITTER_LIBDIR"
make --silent
tree-sitter test > /dev/null 2>&1
files=$root/build/grammar.files
git -C "$root" ls-files '*.evg' | grep -v '^tests/reject/\|^tests/fmt/\|/refused/' | sed "s|^|$root/|" > "$files"
if ! tree-sitter parse --quiet --paths "$files" > "$files.out" 2>&1; then
	grep 'ERROR\|MISSING' "$files.out" || cat "$files.out"
	echo "FAIL the editor grammar does not parse these files"
	exit 1
fi
tree-sitter query --quiet queries/evergreen/highlights.scm "$root/std/collections/vec.evg" > /dev/null 2>&1
if ! tree-sitter query queries/evergreen/highlights.scm "$root/examples/modules/shapes/perimeter/main.evg" 2> /dev/null | grep -q 'module, start: (0, 4), end: (0, 8), text: `main`'; then
	echo "FAIL the editor grammar does not highlight main:: in a use path as a module"
	exit 1
fi
echo "the editor grammar parses every file"

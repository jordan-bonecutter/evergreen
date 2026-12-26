#!/usr/bin/env bash
set -u
cd "$(dirname "${BASH_SOURCE[0]}")/.."
missing=0
for doc in doc/*.md README.md; do
	for path in $(grep -o '`\(aoc\|compiler\|core\|doc\|editor\|examples\|machines\|platforms\|seed\|std\|tests\|tools\)/[A-Za-z0-9_./-]*`' "$doc" | tr -d '`' | sort -u); do
		[ -e "$path" ] || [ -e "$path.evg" ] || { echo "FAIL $doc names $path, which is not in the tree"; missing=1; }
	done
done
[ "$missing" = 0 ] && echo "every path the docs name exists"
exit "$missing"

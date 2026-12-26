#!/usr/bin/env bash
# inputs: tracked:*.evg tests/fmt/** build/fmt-check
set -eu
cd "$(dirname "${BASH_SOURCE[0]}")/../.."
compiler=$1
checker=$2
for source in tests/fmt/*.evg; do
	expected="${source%.evg}.out"
	"$compiler" fmt < "$source" | cmp - "$expected"
	"$compiler" fmt --check "$expected" > /dev/null
done
sources=$(mktemp -p build)
git ls-files '*.evg' | grep -v '^tests/reject/' > "$sources"
for source in tests/reject/*.evg; do
	if [ -z "$("$compiler" fmt < "$source" 2>&1 > /dev/null)" ]; then
		echo "$source" >> "$sources"
	fi
done
xargs "$checker" < "$sources"
rm "$sources"
echo "fmt tests pass"

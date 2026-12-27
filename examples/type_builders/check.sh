#!/usr/bin/env bash
# inputs: examples/type_builders/**
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
out=$root/build/type_builders
mkdir -p "$out"
for probe in "$here"/probes/*.evg; do
	name=$(basename "$probe" .evg)
	if [ -f "$here/probes/$name.out" ]; then
		(cd "$here" && "$compiler" "probes/$name.evg" --root "$root" -o "$out/$name")
		"$out/$name" | cmp - "$here/probes/$name.out"
	else
		(cd "$here" && ! "$compiler" "probes/$name.evg" --root "$root" -o "$out/$name" 2>&1) | cmp - "$here/probes/$name.err"
	fi
done
echo "type_builders ok: what ideal fns can build today, and what still refuses"

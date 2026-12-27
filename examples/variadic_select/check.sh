#!/usr/bin/env bash
# inputs: examples/variadic_select/**
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
out=$root/build/variadic_select
mkdir -p "$out"
(cd "$here" && "$compiler" main.evg --root "$root" ${CHECK:+--check} -o "$out/main")
"$out/main" | cmp - "$here/expected"
for probe in "$here"/probes/*.evg; do
	name=$(basename "$probe" .evg)
	(cd "$here" && ! "$compiler" "probes/$name.evg" --root "$root" -o "$out/$name" 2>&1) | cmp - "$here/probes/$name.err"
done
(cd "$here/probes/where_in_generic" && ! "$compiler" main.evg --root "$root" -o "$out/where_in_generic" 2>&1) | cmp - "$here/probes/where_in_generic.err"
echo "variadic_select ok: one ideal fn makes the select of any number of futures, and the probes still refuse"

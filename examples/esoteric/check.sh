#!/usr/bin/env bash
# inputs: examples/esoteric/**
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
out=$root/build/esoteric
mkdir -p "$out"
(cd "$here" && "$compiler" main.evg --root "$root" ${CHECK:+--check} -o "$out/main")
"$out/main" | cmp - "$here/expected"
for probe in "$here"/probes/*.evg; do
	name=$(basename "$probe" .evg)
	(cd "$here" && ! "$compiler" "probes/$name.evg" --root "$root" -o "$out/$name" 2>&1) | cmp - "$here/probes/$name.err"
done
for probe in "$here"/probes/*/; do
	name=$(basename "$probe")
	(cd "$probe" && ! "$compiler" main.evg --root "$root" -o "$out/$name" 2>&1) | cmp - "$here/probes/$name.err"
done
echo "esoteric ok: primes, squares and friends are proven, busy beavers meet their definition, and the probes still refuse"

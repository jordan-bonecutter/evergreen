#!/usr/bin/env bash
# inputs: tests/trait_identity/**
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
out=$root/build/trait_identity
rm -rf "$out"
mkdir -p "$out"
cp "$here/main.evg" "$here/other_eq.evg" "$out"
cd "$out"
"$compiler" main.evg --root "$root" --check -o identity
[ "$(./identity)" = "$(printf 'true false\ntrue false\ntrue true false\n24')" ]
echo "trait_identity ok: a trait is asked by its value, so two traits named Eq or Hash stay apart"

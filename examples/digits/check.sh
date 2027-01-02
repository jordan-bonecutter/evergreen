#!/usr/bin/env bash
# inputs: examples/digits/** examples/ui_native/LiberationSans-Regular.ttf
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$here"
"$compiler" main.evg --root "$root" ${CHECK:+--check} -o "$work/digits"
"$work/digits" check | cmp - "$here/check.out" || { "$work/digits" check; exit 1; }
"$work/digits" picture | cmp - "$here/three.png"
echo "digits ok: ten digits written on the pad without a window, each read as itself"

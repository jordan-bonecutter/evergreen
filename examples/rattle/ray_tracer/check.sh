#!/usr/bin/env bash
set -eu
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
(cd "$here" && "$compiler" main.evg -o "$work/ray_tracer")
"$work/ray_tracer" 32 18 | cmp - "$here/stairs-32.ppm"
echo "ray_tracer ok"

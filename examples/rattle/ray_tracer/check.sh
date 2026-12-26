#!/usr/bin/env bash
# inputs: examples/rattle/ray_tracer/**
set -eu
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
(cd "$here" && "$compiler" main.evg ${CHECK:+--check} -o "$work/ray_tracer")
"$work/ray_tracer" 32 18 | cmp - "$here/stairs-32.ppm"
"$work/ray_tracer" png 32 18 | cmp - "$here/stairs-32.png"
echo "ray_tracer ok"

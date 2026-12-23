#!/usr/bin/env bash
set -eu
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
"$compiler" "$here/main.evg" -o "$work/allocators"
[ "$("$work/allocators" global)" = 3497007523 ]
[ "$("$work/allocators" bump)" = 3497007523 ]
echo "allocators ok"

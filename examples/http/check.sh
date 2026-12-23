#!/usr/bin/env bash
set -eu
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
(cd "$here" && "$compiler" loopback.evg -o "$work/loopback")
"$work/loopback" | cmp - "$here/loopback.out"
echo "http ok"

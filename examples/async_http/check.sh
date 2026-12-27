#!/usr/bin/env bash
# inputs: examples/async_http/** tool:python3
set -eu
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
(cd "$here" && "$compiler" . ${CHECK:+--check} -o "$work/server")
(cd "$here" && "$compiler" echo ${CHECK:+--check} -o "$work/echo")
python3 "$here/check.py" "$work"

#!/usr/bin/env bash
# inputs: examples/http/** tool:python3
set -eu
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
for program in loopback server fetch; do
	(cd "$here" && "$compiler" "$program.evg" ${CHECK:+--check} -o "$work/$program")
done
"$work/loopback" | cmp - "$here/loopback.out"
python3 "$here/check.py" "$work"

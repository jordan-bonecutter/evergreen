#!/bin/bash
set -euo pipefail

if [ $# -ne 1 ]; then
    echo "usage: bench.sh <compiler>" >&2
    exit 1
fi

compiler=$(realpath "$1")
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

(cd "$here" && "$compiler" compress.evg -o "$work/compress" && "$compiler" decompress.evg -o "$work/decompress")

python3 - "$work" "$repo" <<'PYTHON'
import glob, sys, zlib

work, repo = sys.argv[1], sys.argv[2]
sources = b"".join(open(path, "rb").read() for path in sorted(glob.glob(f"{repo}/compiler/*.evg") + glob.glob(f"{repo}/std/*.evg")))
data = (sources * ((10 << 20) // len(sources) + 1))[:10 << 20]
open(f"{work}/input", "wb").write(data)
open(f"{work}/python6.z", "wb").write(zlib.compress(data, 6))
PYTHON

best_of_5() {
    local TIMEFORMAT='%U user %R real'
    for turn in 1 2 3 4 5; do
        { time "$1" < "$2" > "$3"; } 2>&1
    done | sort -n | head -1
}

echo "compress            $(best_of_5 "$work/compress" "$work/input" "$work/stream")"
echo "decompress          $(best_of_5 "$work/decompress" "$work/stream" "$work/output")"
cmp "$work/input" "$work/output"
echo "decompress python6  $(best_of_5 "$work/decompress" "$work/python6.z" "$work/output")"
cmp "$work/input" "$work/output"
echo "input               $(stat -c %s "$work/input") bytes"
echo "compressed          $(stat -c %s "$work/stream") bytes"
echo "python zlib level 6 $(stat -c %s "$work/python6.z") bytes"

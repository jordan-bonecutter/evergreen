#!/usr/bin/env bash
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
out=$root/build/kernel
mkdir -p "$out"
(cd "$here" && "$compiler" main.evg --root "$root" ${CHECK:+--check} -o "$out/main")
"$out/main" | cmp - "$here/expected"
echo "kernel ok: one user makes and writes a file, seeks and reads it back, and a spawned child sees the same tree"

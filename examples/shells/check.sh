#!/usr/bin/env bash
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
out=$root/build/shells
mkdir -p "$out"
(cd "$here" && "$compiler" main.evg --root "$root" ${CHECK:+--check} -o "$out/main")
"$out/main" | cmp - "$here/expected"
echo "shells ok: a parent installs a driver on the child's net and the child cannot tell"

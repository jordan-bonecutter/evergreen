#!/usr/bin/env bash
# inputs: examples/threads/** tool:qemu-arm tool:qemu-arm-static
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
out=$root/build/threads
mkdir -p "$out"
(cd "$here" && "$compiler" main.evg --root "$root" ${CHECK:+--check} -o "$out/main")
"$out/main" | cmp - "$here/expected"
echo "threads ok: two threads count to 2000000 under one Mutex and each allocates"
(cd "$here" && "$compiler" main.evg --root "$root" --machine arm32 --platform arm32-linux ${CHECK:+--check} -o "$out/main.arm32")
arm32=$(command -v qemu-arm || command -v qemu-arm-static || true)
if [ -n "$arm32" ]; then
	"$arm32" "$out/main.arm32" | cmp - "$here/expected"
	echo "threads ok: and on arm32, where each atomic step is a loop of ldrex and strex"
else
	echo "threads ok: arm32 compiles, not run: no qemu-arm"
fi

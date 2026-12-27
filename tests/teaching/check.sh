#!/usr/bin/env bash
# inputs: tests/teaching/** tests/reject/*.err
set -eu
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
mkdir -p "$root/build"
"$compiler" "$here/check.evg" --check -o "$root/build/teaching-check"
"$root/build/teaching-check" "$root"/tests/reject/*.err
cd "$here"
for name in spelled_u32 spelled_usize; do
	if "$compiler" "$name.evg" --machine wasm32 --platform wasm32-wasi -o "$root/build/teaching-$name" 2> "$root/build/teaching-$name.err"; then
		echo "FAIL teaching/$name: compiled"
		exit 1
	fi
	cmp "$root/build/teaching-$name.err" "$name.err"
done
echo "teaching ok: every reject golden names its cause, and types print as written"

#!/usr/bin/env bash
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
(cd "$here" && "$compiler" main.evg --root "$root" ${CHECK:+--check} -o "$work/main")
if [ ! -e /lib64/ld-linux-x86-64.so.2 ]; then
	echo "loader skipped: no glibc loader at /lib64/ld-linux-x86-64.so.2"
	exit 0
fi
"$work/main" | cmp - "$here/main.out"
EVG_FS_SYSCALL=1 "$work/main" | cmp - "$here/main.out"
echo "loader ok: a program that calls dlopen is linked for glibc's loader, opens libc.so.6 and finds strlen, finds no missing symbol or library, with wrfsbase and with arch_prctl"

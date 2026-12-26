#!/usr/bin/env bash
# inputs: examples/out_of_memory/**
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
(cd "$here" && "$compiler" main.evg ${CHECK:+--check} -o "$work/main") || exit 1
for mode in limited global; do
	"$work/main" "$mode" > "$work/$mode.out" 2> "$work/$mode.err"
	status=$?
	if [ "$status" != 1 ] || ! cmp -s "$work/$mode.out" "$here/$mode.out" || [ "$(cat "$work/$mode.err")" != "out of memory" ]; then
		echo "FAIL out_of_memory $mode: status $status, $(cat "$work/$mode.err")"
		exit 1
	fi
done

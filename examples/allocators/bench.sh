#!/usr/bin/env bash
# Times 2,000,000 short vectors, 20,000 at a time, in `Global` and in one
# `Bump` per 20,000.
#
#   ./bench.sh path/to/evergreen-compiler   best of RUNS (default 5) wall times
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
runs=${RUNS:-5}
compiler=${1:?usage: bench.sh path/to/evergreen-compiler}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
"$compiler" "$here/main.evg" -o "$work/allocators"

best_ms() {
	local best=0 start end run
	for ((run = 0; run < runs; run++)); do
		start=${EPOCHREALTIME/[.,]/}
		"$@" >/dev/null
		end=${EPOCHREALTIME/[.,]/}
		if ((best == 0 || end - start < best)); then
			best=$((end - start))
		fi
	done
	printf '%d.%03d' $((best / 1000)) $((best % 1000))
}

echo "global: $(best_ms "$work/allocators" global) ms (best of $runs)"
echo "bump: $(best_ms "$work/allocators" bump) ms (best of $runs)"

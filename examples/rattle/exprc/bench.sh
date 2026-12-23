#!/usr/bin/env bash
# Times exprc on one expression of about 1,000,000 operators.
#
#   ./bench.sh path/to/evergreen-compiler   best of RUNS (default 5) wall times
#   ./bench.sh --expression                 prints the expression itself
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
runs=${RUNS:-5}

# The expression is 100,000 groups. A group pushes ten numbers, folds them
# from the right with nine operators and joins the running value with a
# tenth, so the tree is 100,000 groups deep on the left and ten on the right.
expression() {
	awk 'BEGIN {
		split("add sub mul xor or and", ops, " ")
		printf "1"
		for (group = 0; group < 100000; group++) {
			for (i = 0; i < 10; i++) {
				n = group * 10 + i
				printf " %d", n * 2654435761 % 1099511627776 - (n % 3 == 0) * 549755813888
			}
			for (i = 0; i < 9; i++) printf " %s", ops[(group + i) % 6 + 1]
			if (group % 4 == 0) printf " neg"
			if (group % 9 == 0) printf " not"
			printf " %s\n", ops[group % 3 + 1]
		}
	}'
}

if [ "${1:-}" = --expression ]; then
	expression
	exit
fi

compiler=${1:?usage: bench.sh path/to/evergreen-compiler | --expression}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
"$compiler" "$here/main.evg" -o "$work/exprc"
expression >"$work/expression"

# best_ms COMMAND... prints the least wall time of the command, reading the
# expression, in milliseconds.
best_ms() {
	local best=0 start end run
	for ((run = 0; run < runs; run++)); do
		start=${EPOCHREALTIME/[.,]/}
		"$@" <"$work/expression" >"$work/output"
		end=${EPOCHREALTIME/[.,]/}
		if ((best == 0 || end - start < best)); then
			best=$((end - start))
		fi
	done
	printf '%d.%03d' $((best / 1000)) $((best % 1000))
}

operators=$(tr -s ' \n' '\n\n' <"$work/expression" | grep -c '[a-z]')
echo "expression: $operators operators, $(wc -c <"$work/expression") bytes"
echo "compile: $(best_ms "$work/exprc") ms (best of $runs), executable $(wc -c <"$work/output") bytes"
echo "interpret: $(best_ms "$work/exprc" eval) ms (best of $runs), value $(cat "$work/output")"

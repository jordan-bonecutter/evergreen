#!/usr/bin/env bash
# Compile-time benchmark for the Advent of Code 2025 reference solutions.
#
# For every day this times a from-scratch build of
#
#   rust/main.rs  with `rustc -O`,
#   rust/main.rs  with plain `rustc` (a debug build), and
#   go/main.go    with `go build`,
#
# RUNS times each (default 5), and prints the median wall time of each in
# milliseconds as a Markdown table.
#
# rustc keeps nothing between runs. Go does: its build cache holds every
# compiled package, the program's own included. So the Go builds use a
# private cache that is first warmed with the standard library, and each
# timed build compiles a copy of the program that the cache has never seen:
# it lives in a fresh directory and ends in a unique comment.
#
# Usage: ./bench.sh [day ...]        e.g. ./bench.sh 01 10
#        RUNS=9 ./bench.sh
set -euo pipefail

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
runs=${RUNS:-5}

if (($# > 0)); then
	days=("$@")
else
	days=()
	for dir in "$here"/day[0-9][0-9]; do
		days+=("${dir##*/day}")
	done
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export GOCACHE=$work/gocache

# now_us prints the wall clock in microseconds.
now_us() {
	echo "${EPOCHREALTIME/[.,]/}"
}

# median_ms prints the median of its arguments (microseconds) in milliseconds.
median_ms() {
	local sorted
	sorted=($(printf '%s\n' "$@" | sort -n))
	echo $(((sorted[$# / 2] + 500) / 1000))
}

# time_build KIND SOURCE prints the median build time of SOURCE in
# milliseconds. KIND is rust-opt, rust-debug or go.
time_build() {
	local kind=$1 source=$2
	local times=() dir cmd start end
	for ((run = 0; run < runs; run++)); do
		dir=$(mktemp -d "$work/build.XXXXXX")
		case $kind in
		rust-opt) cmd=(rustc -O -o "$dir/main" "$source") ;;
		rust-debug) cmd=(rustc -o "$dir/main" "$source") ;;
		go)
			cp "$source" "$dir/main.go"
			echo "// bench: $dir" >>"$dir/main.go"
			cmd=(go build -o "$dir/main" "$dir/main.go")
			;;
		esac
		start=$(now_us)
		"${cmd[@]}"
		end=$(now_us)
		times+=($((end - start)))
		rm -rf "$dir"
	done
	median_ms "${times[@]}"
}

# Warm the Go cache: after this it holds every standard library package
# that any of the programs imports.
for day in "${days[@]}"; do
	go build -o "$work/warm" "$here/day$day/go/main.go"
done

echo "$(rustc --version), $(go version | cut -d' ' -f3-), median of $runs builds, in ms"
echo
echo "| Day | rustc -O | rustc (debug) | go build |"
echo "|-----|---------:|--------------:|---------:|"
total_opt=0 total_debug=0 total_go=0
for day in "${days[@]}"; do
	opt=$(time_build rust-opt "$here/day$day/rust/main.rs")
	debug=$(time_build rust-debug "$here/day$day/rust/main.rs")
	go=$(time_build go "$here/day$day/go/main.go")
	printf '| %s | %d | %d | %d |\n' "$day" "$opt" "$debug" "$go"
	total_opt=$((total_opt + opt))
	total_debug=$((total_debug + debug))
	total_go=$((total_go + go))
done
printf '| total | %d | %d | %d |\n' "$total_opt" "$total_debug" "$total_go"

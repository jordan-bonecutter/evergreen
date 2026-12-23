#!/usr/bin/env bash
set -eu
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: bench.sh path/to/evergreen-compiler [seconds]}
seconds=${2:-5}
work=$(mktemp -d)
trap 'kill $(jobs -p) 2>/dev/null; rm -rf "$work"' EXIT
(cd "$here/.." && "$compiler" server.evg -o "$work/async")
(cd "$here/../../http" && "$compiler" server.evg -o "$work/blocking")
go build -o "$work/load" "$here/load.go"
go build -o "$work/go" "$here/trivial.go"

measure() {
	name=$1
	shift
	"$@" > "$work/out" &
	server=$!
	sleep 0.5
	address=$(head -1 "$work/out" | sed 's/listening on //')
	for connections in $CONNECTIONS; do
		echo "$name, $("$work/load" "$address" "$connections" "$seconds")"
	done
	kill "$server"
	wait "$server" 2>/dev/null || true
}

CONNECTIONS="1 64 1000" measure "Evergreen async" "$work/async"
CONNECTIONS="1" measure "Evergreen blocking" "$work/blocking"
CONNECTIONS="1 64 1000" measure "Go net/http, one thread" env GOMAXPROCS=1 "$work/go"
CONNECTIONS="1 64 1000" measure "Go net/http, all threads" "$work/go"

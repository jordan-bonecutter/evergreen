#!/usr/bin/env bash
# inputs: examples/web/** tool:curl
set -eu
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
work=$(mktemp -d)
trap 'kill $(jobs -p) 2>/dev/null; rm -rf "$work"' EXIT
(cd "$here" && "$compiler" main.evg ${CHECK:+--check} -o "$work/web")
"$work/web" > "$work/log" &
for wait in $(seq 50); do
	[ -s "$work/log" ] && break
	sleep 0.1
done
address=$(head -1 "$work/log" | sed 's/listening on //')
ask() {
	curl -s --max-time 5 -o "$work/body" -w '%{http_code}' "$@" "http://$address$path"
	printf ' %s\n' "$(tr '\n' ' ' < "$work/body" | sed 's/ $//')"
}
{
	path=/ ask
	path=/ ask
	path=/hello/Ada%20Lovelace ask
	path=/api/notes ask
	path=/api/notes ask -X POST -H 'Content-Type: application/json' -d '{"text": "buy milk"}'
	path=/api/notes ask -X POST -H 'Content-Type: application/json' -d '{"text": "write \"tests\""}'
	path=/api/notes ask
	path='/api/notes?containing=milk' ask
	path=/api/notes/2 ask
	path=/api/notes/9 ask
	path=/api/notes/x ask
	path=/api/notes/1 ask -X DELETE
	path=/api/notes/1 ask -X DELETE
	path=/api/notes/1 ask -X PUT
	path=/api/notes ask -X POST -H 'Content-Type: application/json' -d '{"text": 5}'
	path=/api/notes ask -X POST -H 'Content-Type: application/json' -d '{"text": '
	path=/api/notes ask -X POST -d '{"text": "no type"}'
	path=/nowhere ask
	head -c 1100000 /dev/zero | tr '\0' 'a' > "$work/huge"
	path=/api/notes ask -X POST -H 'Content-Type: application/json' --data-binary @"$work/huge"
} > "$work/got"
timing=$(curl -s -o /dev/null -D - "http://$address/" | tr -d '\r' | grep -c '^Server-Timing: app;dur=')
logged=$(tail -n +2 "$work/log" | grep -c ' GET /api/notes/2 200 ')
if ! diff -u "$here/expected" "$work/got" || [ "$timing" != 1 ] || [ "$logged" != 1 ]; then
	echo "web FAILED (Server-Timing headers: $timing, logged lines: $logged)"
	exit 1
fi
echo "web ok: $(wc -l < "$here/expected") requests answered as expected, timed and logged"

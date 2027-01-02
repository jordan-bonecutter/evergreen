#!/usr/bin/env bash
# inputs: examples/http_arena/** tool:python3 tool:openssl
set -eu
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
(cd "$here" && "$compiler" . ${CHECK:+--check} -o "$work/arena")
certificates=
if command -v openssl > /dev/null; then
	certificates=$work/certs
	mkdir "$certificates"
	openssl req -x509 -newkey rsa:2048 -nodes -keyout "$certificates/server.key" -out "$certificates/server.crt" \
		-subj "/CN=localhost" -addext "subjectAltName=DNS:localhost" -days 2 2> /dev/null
fi
python3 "$here/check.py" "$work/arena" "$here/dataset.json" $certificates

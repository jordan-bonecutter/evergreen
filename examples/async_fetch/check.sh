#!/usr/bin/env bash
# inputs: examples/async_fetch/** tool:python3 tool:openssl
set -eu
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
(cd "$here" && "$compiler" fetcher.evg ${CHECK:+--check} -o "$work/fetcher")
if ! command -v openssl > /dev/null; then
	echo "async_fetch skipped: no openssl"
	exit 0
fi
cd "$work"
period=(-not_before 20250101000000Z -not_after 20450101000000Z)
openssl genpkey -algorithm EC -pkeyopt ec_paramgen_curve:P-384 -out ca.key 2> /dev/null
openssl req -new -x509 -key ca.key -subj "/CN=Fetch Root" "${period[@]}" -sha384 \
	-addext "basicConstraints=critical,CA:TRUE" -addext "keyUsage=critical,keyCertSign" -out ca.pem 2> /dev/null
openssl req -new -x509 -key ca.key -subj "/CN=Stranger Root" "${period[@]}" -sha384 -out stranger.pem 2> /dev/null
printf 'subjectAltName=DNS:localhost\nextendedKeyUsage=serverAuth\n' > leaf.ext
openssl genpkey -algorithm EC -pkeyopt ec_paramgen_curve:P-256 -out leaf.key 2> /dev/null
openssl req -new -key leaf.key -subj "/CN=localhost" -out leaf.csr 2> /dev/null
openssl x509 -req -in leaf.csr -CA ca.pem -CAkey ca.key -extfile leaf.ext "${period[@]}" \
	-sha384 -set_serial 7 -out leaf.pem 2> /dev/null
printf 'subjectAltName=IP:127.0.0.1\nextendedKeyUsage=serverAuth\n' > ip.ext
openssl req -new -key leaf.key -subj "/CN=Fetch By Address" -out ip.csr 2> /dev/null
openssl x509 -req -in ip.csr -CA ca.pem -CAkey ca.key -extfile ip.ext "${period[@]}" \
	-sha384 -set_serial 8 -out ip.pem 2> /dev/null
python3 "$here/check.py" "$work"

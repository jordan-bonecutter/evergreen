#!/usr/bin/env bash
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
if ! command -v openssl > /dev/null || [ "$(openssl list -signature-algorithms | grep -c ML-DSA-87)" = 0 ]; then
	echo "ML-DSA oracle skipped: no openssl with ML-DSA"
	exit 0
fi
out=$root/build/ml_dsa
rm -rf "$out"
mkdir -p "$out"
"$compiler" "$here/oracle.evg" --check -o "$out/oracle"
cd "$out"
: > empty
printf 'carui-update-v1\n%s\n%s\n%s\n' "$RANDOM$RANDOM" "$RANDOM" "$(openssl rand -hex 32)" > carui
openssl rand -out random $((RANDOM % 3000 + 1))
for level in 44 65 87; do
	openssl genpkey -algorithm "ML-DSA-$level" -out "$level.key" 2> /dev/null
	size=$(openssl pkey -in "$level.key" -pubout -outform DER | wc -c)
	openssl pkey -in "$level.key" -pubout -outform DER | tail -c $((size - 22)) > "$level.pub"
	for name in empty carui random; do
		openssl pkeyutl -sign -inkey "$level.key" -rawin -in "$name" -out "$level.$name.sig"
	done
done
./oracle | cmp - "$here/oracle.out"
echo "ML-DSA oracle ok: fresh OpenSSL signatures verify"

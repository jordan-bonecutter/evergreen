#!/usr/bin/env bash
set -eu
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
work=$(mktemp -d)
server=
trap '[ -n "$server" ] && kill "$server" 2>/dev/null; rm -rf "$work"' EXIT
for program in loopback stutter fetch serve; do
	(cd "$here" && "$compiler" "$program.evg" ${CHECK:+--check} -o "$work/$program")
done
failed=0
if command -v openssl > /dev/null; then
	cd "$work"
	period=(-not_before 20250101000000Z -not_after 20450101000000Z)
	openssl genpkey -algorithm EC -pkeyopt ec_paramgen_curve:P-384 -out ca.key 2> /dev/null
	openssl req -new -x509 -key ca.key -subj "/CN=Loopback Root" "${period[@]}" -sha384 \
		-addext "basicConstraints=critical,CA:TRUE" -addext "keyUsage=critical,keyCertSign" -out ca.pem 2> /dev/null
	openssl req -new -x509 -key ca.key -subj "/CN=Stranger Root" "${period[@]}" -sha384 -out stranger.pem 2> /dev/null
	printf 'subjectAltName=DNS:localhost\nextendedKeyUsage=serverAuth\n' > leaf.ext
	make_leaf() {
		openssl genpkey "$@" -out "$name.key" 2> /dev/null
		openssl req -new -key "$name.key" -subj "/CN=localhost" -out "$name.csr" 2> /dev/null
		openssl x509 -req -in "$name.csr" -CA ca.pem -CAkey ca.key -extfile leaf.ext "${period[@]}" \
			-sha384 -set_serial "$RANDOM" -out "$name.pem" 2> /dev/null
	}
	name=rsa make_leaf -algorithm RSA -pkeyopt rsa_keygen_bits:2048
	name=p256 make_leaf -algorithm EC -pkeyopt ec_paramgen_curve:P-256
	name=p384 make_leaf -algorithm EC -pkeyopt ec_paramgen_curve:P-384
	name=ed25519 make_leaf -algorithm ED25519
	attempt() {
		local wanted=$1 key=$2 roots=$3 host=$4
		shift 4
		local runner=${runner:-loopback}
		local port=$((20000 + RANDOM % 20000))
		openssl s_server -quiet -accept "127.0.0.1:$port" -cert "$key.pem" -key "$key.key" -www "$@" \
			> /dev/null 2>&1 &
		server=$!
		for wait in $(seq 50); do
			(exec 3<> "/dev/tcp/127.0.0.1/$port") 2> /dev/null && break
			sleep 0.1
		done
		local got
		got=$(timeout 20 "$work/$runner" "$port" "$roots" "$host" 2>&1 || true)
		kill "$server" 2> /dev/null || true
		wait "$server" 2> /dev/null || true
		server=
		if [ "$got" = "$wanted" ]; then
			echo "tls ok: $runner $key $*: $got"
		else
			echo "FAIL tls $key $*: wanted '$wanted', got '$got'"
			failed=1
		fi
	}
	ok="HTTP/1.0 200 ok with"
	attempt "$ok TLS_AES_128_GCM_SHA256" rsa ca.pem localhost -ciphersuites TLS_AES_128_GCM_SHA256
	attempt "$ok TLS_CHACHA20_POLY1305_SHA256" p256 ca.pem localhost -ciphersuites TLS_CHACHA20_POLY1305_SHA256
	attempt "$ok TLS_AES_128_GCM_SHA256" p384 ca.pem localhost
	attempt "$ok TLS_AES_128_GCM_SHA256" ed25519 ca.pem localhost
	attempt "$ok TLS_AES_128_GCM_SHA256" p256 ca.pem localhost -stateless
	attempt "$ok TLS_AES_128_GCM_SHA256" rsa ca.pem localhost -verify 1
	attempt "the other end sent an alert (40)" p256 ca.pem localhost -groups P-256
	attempt "the other end sent an alert (40)" p256 ca.pem localhost -ciphersuites TLS_AES_256_GCM_SHA384
	attempt "the certificate is not for this host name" p256 ca.pem otherhost
	attempt "the certificate chain does not lead to a trusted root" p256 stranger.pem localhost
	attempt "the other end sent an alert (70)" p256 ca.pem localhost -tls1_2
	stuttered=", stuttering, closed true"
	runner=stutter attempt "$ok TLS_AES_128_GCM_SHA256$stuttered" rsa ca.pem localhost
	runner=stutter attempt "$ok TLS_CHACHA20_POLY1305_SHA256$stuttered" ed25519 ca.pem localhost -ciphersuites TLS_CHACHA20_POLY1305_SHA256
	runner=stutter attempt "$ok TLS_AES_128_GCM_SHA256$stuttered" p256 ca.pem localhost -stateless
	runner=stutter attempt "$ok TLS_AES_128_GCM_SHA256$stuttered" rsa ca.pem localhost -verify 1
	runner=stutter attempt "the other end sent an alert (40)" p256 ca.pem localhost -groups P-256
	runner=stutter attempt "the certificate chain does not lead to a trusted root" p256 stranger.pem localhost
	served() {
		local wanted=$1 answer=$2 key=$3
		shift 3
		local port=$((20000 + RANDOM % 20000)) got reply
		"$work/serve" "$port" "$key.pem" "$key.key" 1 > served.txt 2>&1 &
		server=$!
		for wait in $(seq 50); do
			if [ "${runner:-}" = loopback ]; then
				reply=$(timeout 20 "$work/loopback" "$port" ca.pem localhost 2>&1 || true)
			else
				reply=$( (printf 'GET /asked HTTP/1.0\r\n\r\n'; sleep 0.3) | timeout 20 openssl s_client \
					-connect "127.0.0.1:$port" -CAfile ca.pem -verify_return_error -servername localhost "$@" 2>&1 || true)
			fi
			case $reply in *"onnection refused"*|connect:*) sleep 0.1 ;; *) break ;; esac
		done
		wait "$server" 2> /dev/null || true
		server=
		got=$(cat served.txt)
		if [ "$got" = "$wanted" ] && grep -qF -- "$answer" <<< "$reply"; then
			echo "tls ok: serve $key ${runner:-s_client} $*: $got"
		else
			echo "FAIL tls serve $key $*: wanted '$wanted' and a reply with '$answer', got '$got' and '$reply'"
			failed=1
		fi
	}
	asked="GET /asked HTTP/1.0 with"
	served "$asked TLS_AES_128_GCM_SHA256" "hello over TLS_AES_128_GCM_SHA256" rsa
	served "$asked TLS_AES_128_GCM_SHA256" "Verification: OK" rsa -alpn http/1.1
	served "$asked TLS_AES_128_GCM_SHA256" "ALPN protocol: http/1.1" rsa -alpn h2,http/1.1
	served "$asked TLS_AES_128_GCM_SHA256" "Peer signature type: rsa_pss_rsae_sha256" rsa
	served "$asked TLS_CHACHA20_POLY1305_SHA256" "hello over TLS_CHACHA20_POLY1305_SHA256" rsa -ciphersuites TLS_CHACHA20_POLY1305_SHA256
	served "$asked TLS_AES_128_GCM_SHA256" "hello over TLS_AES_128_GCM_SHA256" rsa -groups P-256:X25519
	served "the two ends share no cipher suite, group or signature scheme" "alert handshake failure" rsa -groups P-256
	served "the two ends share no cipher suite, group or signature scheme" "alert handshake failure" rsa -ciphersuites TLS_AES_256_GCM_SHA384
	served "the other end does not speak TLS 1.3" "alert protocol version" rsa -tls1_2
	served "the client offers none of the protocols this server speaks" "alert no application protocol" rsa -alpn h2
	runner=loopback served "GET / HTTP/1.0 with TLS_AES_128_GCM_SHA256" "HTTP/1.1 200 OK with TLS_AES_128_GCM_SHA256" rsa
	if "$work/serve" 1 p256.pem p256.key 1 2>&1 | grep -qF "the key is not an RSA key"; then
		echo "tls ok: serve refuses a key that is not RSA"
	else
		echo "FAIL tls serve: a P-256 key was not refused"
		failed=1
	fi
	cd "$here"
else
	echo "tls loopback skipped: no openssl"
fi
if [ "${EVG_ONLINE:-}" = 1 ] && timeout 5 bash -c 'exec 3<> /dev/tcp/example.com/443' 2> /dev/null; then
	for host in example.com www.google.com github.com; do
		if timeout 30 "$work/fetch" "$host"; then
			true
		else
			echo "FAIL tls online: $host"
			failed=1
		fi
	done
else
	echo "tls online skipped: set EVG_ONLINE=1 with a route to example.com"
fi
exit $failed

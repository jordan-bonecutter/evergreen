"""Runs the contest entry on loopback with two workers and asks of it what the contest's
validator asks of the HTTP/1.1 profiles, plain and over TLS."""
import gzip
import json
import random
import socket
import ssl
import subprocess
import sys
import time


def fail(message):
    print("http_arena FAILED: " + message)
    sys.exit(1)


def expect(what, got, wanted):
    if got != wanted:
        fail(f"{what}: got {got!r}, wanted {wanted!r}")


def free_port():
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        return probe.getsockname()[1]


TRUSTED = {}


def connect(port):
    for _ in range(100):
        try:
            peer = socket.create_connection(("127.0.0.1", port), timeout=10)
            if port in TRUSTED:
                return TRUSTED[port].wrap_socket(peer, server_hostname="localhost")
            return peer
        except ConnectionRefusedError:
            time.sleep(0.05)
    fail("the server did not start listening")


def read_response(peer, pending=b""):
    while b"\r\n\r\n" not in pending:
        chunk = peer.recv(65536)
        if not chunk:
            fail(f"the connection closed in a head: {pending!r}")
        pending += chunk
    head, rest = pending.split(b"\r\n\r\n", 1)
    lines = head.split(b"\r\n")
    headers = {}
    for line in lines[1:]:
        name, value = line.split(b":", 1)
        headers[name.strip().lower().decode()] = value.strip().decode()
    length = int(headers["content-length"])
    while len(rest) < length:
        chunk = peer.recv(65536)
        if not chunk:
            fail("the connection closed in a body")
        rest += chunk
    return int(lines[0].split()[1]), headers, rest[:length], rest[length:]


def ask(port, request, pieces=None):
    with connect(port) as peer:
        for piece in pieces or [request]:
            peer.sendall(piece)
            if pieces:
                time.sleep(0.001)
        return read_response(peer)[:3]


def get(path, extra=""):
    return f"GET {path} HTTP/1.1\r\nHost: localhost:8080\r\n{extra}\r\n".encode()


def baseline(port):
    expect("GET a + b", ask(port, get("/baseline11?a=13&b=42"))[::2], (200, b"55"))
    for a, b, body in ((7, 9, 20), (123456, 654321, 5), (0, 0, 0)):
        path = f"/baseline11?a={a}&b={b}"
        sized = f"POST {path} HTTP/1.1\r\nHost: localhost:8080\r\nContent-Type: text/plain\r\nContent-Length: {len(str(body))}\r\n\r\n{body}".encode()
        expect("POST with Content-Length", ask(port, sized)[::2], (200, str(a + b + body).encode()))
        text = str(body)
        one = f"{len(text):x}\r\n{text}\r\n0\r\n\r\n"
        two = f"1\r\n{text[:1]}\r\n{len(text) - 1:x}\r\n{text[1:]}\r\n0\r\n\r\n" if len(text) > 1 else one
        for chunks in (one, two):
            chunked = f"POST {path} HTTP/1.1\r\nhost: localhost:8080\r\ntransfer-encoding: chunked\r\n\r\n{chunks}".encode()
            expect("POST chunked, header names in lower case", ask(port, chunked)[::2], (200, str(a + b + body).encode()))
    request = b"POST /baseline11?a=13&b=42 HTTP/1.1\r\nHost: localhost:8080\r\nContent-Length: 2\r\n\r\n20"
    for cut in range(1, len(request)):
        expect(f"a request cut after byte {cut}", ask(port, request, [request[:cut], request[cut:]])[::2], (200, b"75"))
    with connect(port) as peer:
        peer.sendall(get("/baseline11?a=1&b=2") * 3)
        pending = b""
        for _ in range(3):
            status, headers, body, pending = read_response(peer, pending)
            expect("three requests in one write", (status, body), (200, b"3"))
        if "date" not in headers:
            fail("no Date header")
    expect("no such page", ask(port, get("/nowhere"))[0], 404)
    expect("a request that is none", ask(port, b"BOGUS\r\n\r\n")[0], 400)


def delay(port):
    began = time.monotonic()
    expect("/delay/30", ask(port, get("/delay/30"))[::2], (200, b"30"))
    took = time.monotonic() - began
    if not 0.030 <= took < 0.2:
        fail(f"/delay/30 took {took * 1000:.1f} ms")
    with connect(port) as slow, connect(port) as fast:
        slow.sendall(get("/delay/300"))
        began = time.monotonic()
        fast.sendall(get("/delay/0"))
        expect("/delay/0 while another waits", read_response(fast)[2], b"0")
        if time.monotonic() - began > 0.1:
            fail("a waiting request held another connection up")
        expect("/delay/300", read_response(slow)[2], b"300")


def listing(port, dataset):
    for count, m in ((1, 1), (2, 7), (len(dataset), 3)):
        status, headers, body = ask(port, get(f"/json/{count}?m={m}"))
        expect("the JSON route", (status, headers["content-type"], "content-encoding" in headers), (200, "application/json", False))
        wanted = {"items": [dict(item, total=item["price"] * item["quantity"] * m) for item in dataset[:count]], "count": count}
        expect(f"/json/{count}?m={m}", json.loads(body), wanted)
        status, headers, packed = ask(port, get(f"/json/{count}?m={m}", "Accept-Encoding: gzip, br\r\n"))
        expect("Content-Encoding", headers.get("content-encoding"), "gzip")
        expect("the gzipped body", json.loads(gzip.decompress(packed)), wanted)


def post(path, body, kind="application/json"):
    return f"POST {path} HTTP/1.1\r\nHost: localhost:8080\r\nContent-Type: {kind}\r\nContent-Length: {len(body)}\r\n\r\n".encode() + body


def document(rng, depth):
    kind = rng.randrange(9 if depth < 5 else 6)
    if kind == 0:
        return rng.choice([True, False, None])
    if kind == 1:
        return rng.randrange(-(2**53) + 1, 2**53)
    if kind == 2:
        return rng.randrange(-1000, 1000)
    if kind == 3:
        return rng.choice([0.5, -1.25, 3.141592653589793, 1e-7 + 1e-9, 123456.789, 5e-324, 1.7976931348623157e308, 0.1])
    if kind in (4, 5):
        return "".join(rng.choice(["a", "é", '"', "\\", "\n", "\x00", "\u2028", "😀", " ", "/", "\x1f"]) for _ in range(rng.randrange(12)))
    if kind == 6:
        return [document(rng, depth + 1) for _ in range(rng.randrange(7))]
    keys = ["", "0", "$ref", "Name", "name", "é", "a b", 'q"q', "lines", "id"]
    return {key: document(rng, depth + 1) for key in rng.sample(keys, rng.randrange(6))}


def reordered(value, k):
    if isinstance(value, dict):
        return {key: reordered(inner, k) for key, inner in value.items()}
    if isinstance(value, list):
        turned = [reordered(inner, k) for inner in reversed(value)]
        shift = k % len(turned) if turned else 0
        return turned[len(turned) - shift:] + turned[:len(turned) - shift]
    return value


def exact(value):
    return json.dumps(value, sort_keys=True)


def round_trip(port):
    sample = b'{"version":4,"tags":["a","b","c","d"],"orders":[{"uid":482913077,"lines":[1,2,3]},{"uid":731004512,"lines":[]}]}'
    wanted = '{"version":4,"tags":["b","a","d","c"],"orders":[{"uid":731004512,"lines":[]},{"uid":482913077,"lines":[2,1,3]}]}'
    status, headers, body = ask(port, post("/json?k=2", sample))
    expect("the contest's own example", (status, headers["content-type"], exact(json.loads(body))), (200, "application/json", exact(json.loads(wanted))))
    rng = random.Random(20270101)
    for turn in range(300):
        root = document(rng, 0)
        while not isinstance(root, (dict, list)):
            root = document(rng, 0)
        k = rng.choice([0, 1, 2, 7, 999999999, rng.randrange(10**9)])
        text = json.dumps(root, ensure_ascii=turn % 2 == 0, indent=turn % 3 or None).encode()
        status, headers, body = ask(port, post(f"/json?k={k}", text))
        expect(f"POST /json?k={k} of {text!r}", (status, exact(json.loads(body))), (200, exact(reordered(root, k))))
    deep = b"[" * 32 + b"1,2" + b"]" * 32
    expect("32 levels", ask(port, post("/json?k=2", deep))[::2], (200, b"[" * 32 + b"2,1" + b"]" * 32))
    large = json.dumps([{"id": index, "text": "x" * 90} for index in range(9000)]).encode()
    if not 900_000 < len(large) <= 1 << 20:
        fail(f"the large document is {len(large)} bytes")
    status, headers, body = ask(port, post("/json?k=3", large))
    expect("a document near 1 MiB", (status, exact(json.loads(body))), (200, exact(reordered(json.loads(large), 3))))
    for broken in (b"", b"{", b'{"a":1,}', b"[1 2]", b'{"a":tru}', b'["\x01"]', b"[1] x", b'{"a":"\\ud800"}'):
        status = ask(port, post("/json?k=1", broken))[0]
        if not 400 <= status < 500:
            fail(f"POST /json of {broken!r}: status {status}")


def echo(port):
    rng = random.Random(8)
    for size in (0, 1, 1024, 100_000, 1 << 20):
        body = rng.randbytes(size)
        expect(f"POST /echo of {size} bytes", ask(port, post("/echo", body, "application/octet-stream"))[::2], (200, body))
    body = rng.randbytes(70_000)
    chunked = b"POST /echo HTTP/1.1\r\nHost: localhost\r\nTransfer-Encoding: chunked\r\n\r\n"
    for start in range(0, len(body), 16_000):
        piece = body[start:start + 16_000]
        chunked += f"{len(piece):x}\r\n".encode() + piece + b"\r\n"
    expect("POST /echo chunked", ask(port, chunked + b"0\r\n\r\n")[::2], (200, body))


def main():
    binary, data = sys.argv[1], sys.argv[2]
    certificates = sys.argv[3] if len(sys.argv) > 3 else ""
    port, secure = free_port(), free_port()
    server = subprocess.Popen([binary, f"127.0.0.1:{port}", "2", data, f"127.0.0.1:{secure}", certificates or "/nowhere"])
    try:
        baseline(port)
        delay(port)
        listing(port, json.load(open(data)))
        round_trip(port)
        echo(port)
        if certificates:
            trusted = ssl.create_default_context(cafile=certificates + "/server.crt")
            trusted.minimum_version = ssl.TLSVersion.TLSv1_3
            trusted.set_alpn_protocols(["http/1.1"])
            TRUSTED[secure] = trusted
            with connect(secure) as peer:
                expect("ALPN", (peer.version(), peer.selected_alpn_protocol()), ("TLSv1.3", "http/1.1"))
            baseline(secure)
            listing(secure, json.load(open(data)))
            round_trip(secure)
            echo(secure)
    finally:
        server.kill()
        server.wait()
    over = "; all but delay again over TLS 1.3" if certificates else "; TLS skipped: no openssl"
    print("http_arena ok: baseline (GET, POST, chunked, cut at every byte, pipelined), delay, JSON, gzip, the JSON round trip and echo" + over)


main()

"""Runs the contest entry on loopback with two workers and asks of it what the contest's
validator asks of the plain HTTP/1.1 profiles."""
import gzip
import json
import socket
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


def connect(port):
    for _ in range(100):
        try:
            return socket.create_connection(("127.0.0.1", port), timeout=10)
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


def main():
    binary, data = sys.argv[1], sys.argv[2]
    port = free_port()
    server = subprocess.Popen([binary, f"127.0.0.1:{port}", "2", data])
    try:
        baseline(port)
        delay(port)
        listing(port, json.load(open(data)))
    finally:
        server.kill()
        server.wait()
    print("http_arena ok: baseline (GET, POST, chunked, cut at every byte, pipelined), delay, JSON and gzip")


main()

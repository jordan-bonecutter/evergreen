import http.client, socket, subprocess, sys, threading, time

work = sys.argv[1]
IDLE = 2.0
LARGE = "".join(f"line {line} of a body larger than any one read\n" for line in range(20000)).encode()


def fail(message):
    print(f"async_http FAILED: {message}")
    sys.exit(1)


def expect(what, got, wanted):
    if got != wanted:
        fail(f"{what}: got {got!r}, wanted {wanted!r}")


def started(program, *arguments):
    process = subprocess.Popen([f"{work}/{program}", *arguments], stdout=subprocess.PIPE)
    line = process.stdout.readline().decode()
    if not line.startswith("listening on 127.0.0.1:"):
        process.kill()
        fail(f"{program} said {line!r}")
    return process, int(line.rsplit(":", 1)[1])


def connect(port):
    return socket.create_connection(("127.0.0.1", port), timeout=20)


def raw(port, sent):
    with connect(port) as peer:
        peer.sendall(sent)
        peer.shutdown(socket.SHUT_WR)
        return read_to_end(peer)


def read_to_end(peer):
    got = b""
    while chunk := peer.recv(65536):
        got += chunk
    return got


def answer(peer):
    got = b""
    while b"\r\n\r\n" not in got:
        chunk = peer.recv(65536)
        if not chunk:
            fail(f"the connection closed after {got!r}")
        got += chunk
    head, body = got.split(b"\r\n\r\n", 1)
    length = int([line for line in head.split(b"\r\n") if line.lower().startswith(b"content-length:")][0].split(b":")[1])
    while len(body) < length:
        body += peer.recv(65536)
    return body


def timed_get(port):
    began = time.monotonic()
    link = http.client.HTTPConnection("127.0.0.1", port, timeout=20)
    link.request("GET", "/")
    expect("a request among many connections", link.getresponse().read(), b"an Evergreen server\n")
    link.close()
    return time.monotonic() - began


def one_connection(port):
    link = http.client.HTTPConnection("127.0.0.1", port, timeout=20)
    link.request("GET", "/count")
    first = int(link.getresponse().read())
    used = link.sock
    link.request("GET", "/count")
    expect("a second request on one connection", int(link.getresponse().read()), first + 1)
    link.request("HEAD", "/large")
    headed = link.getresponse()
    expect("HEAD", (headed.status, headed.getheader("Content-Length"), headed.read()), (200, str(len(LARGE)), b""))
    link.request("POST", "/echo", body=iter([b"sent ", b"in ", b"chunks"]))
    expect("a chunked post", link.getresponse().read(), b"sent in chunks")
    link.request("POST", "/echo", body=b"x" * 500000)
    expect("a long post", link.getresponse().read(), b"x" * 500000)
    link.request("GET", "/large")
    expect("a large page", link.getresponse().read(), LARGE)
    if link.sock is not used:
        fail("the connection was not kept alive")
    link.request("GET", "/", headers={"Connection": "close"})
    closing = link.getresponse()
    expect("Connection: close", (closing.getheader("Connection"), closing.read()), ("close", b"an Evergreen server\n"))
    link.close()


def refusals(port):
    expect("a malformed request", raw(port, b"BOGUS\r\n\r\n").split(b"\r\n")[0], b"HTTP/1.1 400 Bad Request")
    expect("a huge head", raw(port, b"GET / HTTP/1.1\r\nA: " + b"a" * 100000 + b"\r\n\r\n").split(b"\r\n")[0],
           b"HTTP/1.1 431 Request Header Fields Too Large")
    expect("a huge body", raw(port, b"POST /echo HTTP/1.1\r\nContent-Length: 99999999\r\n\r\n").split(b"\r\n")[0],
           b"HTTP/1.1 413 Content Too Large")
    expect("an old version", raw(port, b"GET / HTTP/0.9\r\n\r\n").split(b"\r\n")[0], b"HTTP/1.1 505 HTTP Version Not Supported")
    with connect(port) as peer:
        peer.sendall(b"GET / HTTP/1.1\r\nHost: half a he")
    piped = raw(port, b"GET /count HTTP/1.1\r\n\r\nPOST /echo HTTP/1.1\r\nContent-Length: 5\r\n\r\npipedGET / HTTP/1.1\r\n\r\n")
    expect("three requests in one write", (piped.count(b"HTTP/1.1 200 OK"), piped.endswith(b"an Evergreen server\n"), b"piped" in piped), (3, True, True))


def slow_reader(port):
    with connect(port) as peer:
        peer.sendall(b"GET /large HTTP/1.1\r\n\r\n" * 40)
        time.sleep(0.2)
        if timed_get(port) > 1:
            fail("a client that does not read its answers held the server up")
        peer.shutdown(socket.SHUT_WR)
        expect("forty large pages read late", read_to_end(peer).count(LARGE), 40)


def many_idle(port):
    idle = [connect(port) for _ in range(500)]
    for peer in idle:
        peer.sendall(b"GET /count HTTP/1.1\r\n\r\n")
    counts = sorted(int(answer(peer)) for peer in idle)
    expect("500 connections each counted once", counts, list(range(counts[0], counts[0] + 500)))
    slowest = max(timed_get(port) for _ in range(20))
    if slowest > 0.5:
        fail(f"a request took {slowest:.3f}s while 500 connections were open")
    for peer in idle:
        peer.sendall(b"GET / HTTP/1.1\r\n\r\n")
    for peer in idle:
        expect("an idle connection used again", answer(peer), b"an Evergreen server\n")
    return idle


def slow_writers(port):
    request = b"POST /echo HTTP/1.1\r\nContent-Length: 12\r\n\r\nbyte by byte"
    slow = [connect(port) for _ in range(40)]
    began = time.monotonic()
    for at in range(len(request)):
        for peer in slow:
            peer.sendall(request[at:at + 1])
        if at % 8 == 0 and timed_get(port) > 0.5:
            fail("a client sending a byte at a time held the server up")
        time.sleep(0.05)
    for peer in slow:
        expect("a request sent a byte at a time", answer(peer), b"byte by byte")
        peer.close()
    return time.monotonic() - began


def closed_when_idle(port, idle):
    began = time.monotonic()
    quiet = connect(port)
    half = connect(port)
    half.sendall(b"GET / HTTP/1.1\r\nHost: never finis")
    for peer in idle[:10] + [quiet, half]:
        expect("an idle connection", peer.recv(100), b"")
    waited = time.monotonic() - began
    if waited > IDLE + 2:
        fail(f"idle connections were closed only after {waited:.1f}s")
    for peer in idle:
        peer.close()


def against_server():
    server, port = started("server", str(int(IDLE * 1000)))
    try:
        one_connection(port)
        refusals(port)
        slow_reader(port)
        idle = many_idle(port)
        if slow_writers(port) < IDLE:
            fail("the slow clients were not slower than the idle timeout")
        closed_when_idle(port, idle)
        expect("the server after all that", timed_get(port) < 0.5, True)
    finally:
        server.kill()


def echoed(peer, sent, got):
    def send():
        peer.sendall(sent)
        peer.shutdown(socket.SHUT_WR)

    sender = threading.Thread(target=send)
    sender.start()
    got.append(read_to_end(peer))
    sender.join()


def against_echo():
    server, port = started("echo")
    try:
        peers = [connect(port) for _ in range(6)]
        for line in range(3):
            for which, peer in enumerate(peers):
                peer.sendall(b"%d:%d\n" % (which, line))
                expect("an echoed line", peer.recv(100), b"%d:%d\n" % (which, line))
        sent = [b"".join(b"%d says line %d\n" % (which, line) for line in range(100000)) for which in range(6)]
        got = [[] for _ in peers]
        readers = [threading.Thread(target=echoed, args=(peer, sent[which], got[which])) for which, peer in enumerate(peers)]
        for reader in readers:
            reader.start()
        for reader in readers:
            reader.join()
        for which in range(6):
            if got[which] != [sent[which]]:
                fail(f"connection {which} was not echoed whole")
    finally:
        server.kill()


against_server()
against_echo()
print("async_http ok")

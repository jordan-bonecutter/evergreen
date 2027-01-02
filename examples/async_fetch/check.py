import http.server, re, socket, socketserver, ssl, subprocess, sys, threading, time, zlib

work = sys.argv[1]
BODY = bytes((at * 131 + at // 509) % 256 for at in range(200000))
CHUNK = 65536


def fail(message):
    print(f"async_fetch FAILED: {message}")
    sys.exit(1)


class Ranged(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def do_HEAD(self):
        self.send_response(200)
        self.send_header("Content-Length", str(len(BODY)))
        self.end_headers()

    def do_POST(self):
        length = self.headers.get("Content-Length", "none")
        body = f"{self.command} {length} ".encode() + self.rfile.read(int(self.headers.get("Content-Length", "0")))
        self.send_response(200)
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Connection", "close")
        self.end_headers()
        self.wfile.write(body)

    do_PUT = do_POST

    def do_GET(self):
        if self.path == "/cut":
            self.send_response(200)
            self.send_header("Content-Length", str(len(BODY)))
            self.end_headers()
            self.wfile.write(BODY[:1000])
            self.wfile.flush()
            self.connection.shutdown(socket.SHUT_RDWR)
            self.close_connection = True
            return
        if self.path == "/endless":
            self.send_response(200)
            self.send_header("Connection", "close")
            self.end_headers()
            self.wfile.write(BODY[:100000])
            self.wfile.flush()
            time.sleep(20)
            return
        if self.path == "/huge":
            self.send_response(200)
            self.send_header("Content-Length", str(1 << 30))
            self.end_headers()
            return
        if self.path == "/chunked":
            self.send_response(200)
            self.send_header("Transfer-Encoding", "chunked")
            self.send_header("Connection", "close")
            self.end_headers()
            at = 0
            for size in (1, 700, 16384, 3, 40000):
                self.wfile.write(b"%x\r\n" % size + BODY[at : at + size] + b"\r\n")
                at += size
            self.wfile.write(b"0\r\n\r\n")
            return
        asked = re.fullmatch(r"bytes=(\d+)-(\d+)", self.headers.get("Range", ""))
        if asked:
            first, last = int(asked[1]), min(int(asked[2]), len(BODY) - 1)
            self.send_response(206)
            self.send_header("Content-Range", f"bytes {first}-{last}/{len(BODY)}")
            body = BODY[first : last + 1]
        else:
            self.send_response(200)
            body = BODY
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Connection", "close")
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *arguments):
        pass


class Server(socketserver.ThreadingMixIn, http.server.HTTPServer):
    daemon_threads = True


def serving(secure, leaf="leaf"):
    server = Server(("127.0.0.1", 0), Ranged)
    if secure:
        context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        context.load_cert_chain(f"{work}/{leaf}.pem", f"{work}/leaf.key")
        server.socket = context.wrap_socket(server.socket, server_side=True)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server.server_address[1]


def relay(source, sink):
    try:
        while piece := source.recv(64):
            sink.sendall(piece)
            time.sleep(0.003)
    except OSError:
        pass
    for end in (sink, source):
        try:
            end.shutdown(socket.SHUT_RDWR)
        except OSError:
            pass


def trickling(port):
    listener = socket.create_server(("127.0.0.1", 0))

    def accept():
        while True:
            near, _ = listener.accept()
            far = socket.create_connection(("127.0.0.1", port))
            for end in (near, far):
                end.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
            threading.Thread(target=relay, args=(near, far), daemon=True).start()
            threading.Thread(target=relay, args=(far, near), daemon=True).start()

    threading.Thread(target=accept, daemon=True).start()
    return listener.getsockname()[1]


def fetched(link, roots, span="", patience="30000", method="GET", body="", most="", head_most=""):
    done = subprocess.run(
        [f"{work}/fetcher", link, f"{work}/{roots}", span, patience, method, body, most, head_most], capture_output=True, timeout=60
    )
    return (done.stdout + done.stderr).decode().strip()


def flooded(updates):
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        port = probe.getsockname()[1]
    server = subprocess.Popen(
        ["openssl", "s_server", "-accept", f"127.0.0.1:{port}", "-cert", f"{work}/leaf.pem", "-key", f"{work}/leaf.key", "-ign_eof", "-crlf"],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
    )
    try:
        for wait in range(50):
            try:
                socket.create_connection(("127.0.0.1", port)).close()
                break
            except OSError:
                time.sleep(0.1)
        client = subprocess.Popen([f"{work}/fetcher", f"https://localhost:{port}/", f"{work}/ca.pem", "", "20000"], stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        seen = b""
        while b"GET" not in seen:
            piece = server.stdout.read1(4096)
            if not piece:
                fail(f"s_server ended before the request: {seen!r}")
            seen += piece
        for _ in range(updates):
            server.stdin.write(b"K\n")
            server.stdin.flush()
            time.sleep(0.03)
        server.stdin.write(b"HTTP/1.1 200 OK\nContent-Length: 5\n\nhello\n")
        server.stdin.flush()
        return client.communicate(timeout=30)[0].decode().strip()
    finally:
        server.kill()
        server.wait()


def summary(status, first, last):
    body = BODY[first : last + 1]
    span = f"bytes {first}-{last}/{len(BODY)}" if status == 206 else "none"
    return f"{status} {span} {len(body)} bytes crc {zlib.crc32(body)}"


def echoed(method, body):
    text = f"{method} {len(body)} {body}".encode()
    return f"200 none {len(text)} bytes crc {zlib.crc32(text)}"


def expect(name, got, wanted, ticks=0):
    seen = re.fullmatch(r"(.*) after (\d+) ticks", got)
    if not seen or seen[1] != wanted or int(seen[2]) < ticks:
        fail(f"{name}: got {got!r}, wanted {wanted!r} after at least {ticks} ticks")
    print(f"async_fetch ok: {name}: {got}")


plain = serving(False)
secure = serving(True)
slow_plain = trickling(plain)
slow_secure = trickling(secure)
last = len(BODY) - 1
expect("https range", fetched(f"https://localhost:{secure}/ota.bin", "ca.pem", "0-65535"), summary(206, 0, 65535))
expect(
    "https next range",
    fetched(f"https://localhost:{secure}/ota.bin", "ca.pem", "65536-131071"),
    summary(206, 65536, 131071),
)
expect("https whole", fetched(f"https://localhost:{secure}/ota.bin", "ca.pem"), summary(200, 0, last))
expect("http range", fetched(f"http://127.0.0.1:{plain}/ota.bin", "ca.pem", "131072-199999"), summary(206, 131072, last))
expect(
    "https trickled",
    fetched(f"https://localhost:{slow_secure}/ota.bin", "ca.pem", "131072-196607"),
    summary(206, 131072, 196607),
    100,
)
expect("http trickled", fetched(f"http://localhost:{slow_plain}/ota.bin", "ca.pem", "0-16383"), summary(206, 0, 16383), 20)
expect(
    "https untrusted",
    fetched(f"https://localhost:{secure}/ota.bin", "stranger.pem", "0-65535"),
    "the certificate chain does not lead to a trusted root",
)
closed = socket.create_server(("127.0.0.1", 0))
refused = closed.getsockname()[1]
closed.close()
expect("refused", fetched(f"http://127.0.0.1:{refused}/", "ca.pem"), "system error 111")
expect("https refused", fetched(f"https://localhost:{refused}/", "ca.pem"), "system error 111")
expect("https chunked", fetched(f"https://localhost:{secure}/chunked", "ca.pem"), summary(200, 0, 57087))
expect("http over the limit", fetched(f"http://127.0.0.1:{plain}/huge", "ca.pem"), "the body is larger than the limit")
expect("https key updates", flooded(5), f"200 none 5 bytes crc {zlib.crc32(b'hello')}")
expect("https key update flood", flooded(40), "the other end sent too many records without data")
silent = socket.create_server(("127.0.0.1", 0))
quiet = silent.getsockname()[1]
expect("https silent", fetched(f"https://localhost:{quiet}/", "ca.pem", "0-65535", "300"), "timed out", 20)
expect("http under a raised limit", fetched(f"http://127.0.0.1:{plain}/ota.bin", "ca.pem", most="200000"), summary(200, 0, last))
expect("http a length over the limit", fetched(f"http://127.0.0.1:{plain}/ota.bin", "ca.pem", most="199999"), "the body is larger than the limit")
expect("http endless over the limit", fetched(f"http://127.0.0.1:{plain}/endless", "ca.pem", patience="10000", most="65536"), "the body is larger than the limit")
expect("https endless over the limit", fetched(f"https://localhost:{secure}/endless", "ca.pem", patience="10000", most="65536"), "the body is larger than the limit")
expect("http POST", fetched(f"http://127.0.0.1:{plain}/form", "ca.pem", method="POST", body="name=value"), echoed("POST", "name=value"))
expect("https POST", fetched(f"https://localhost:{secure}/form", "ca.pem", method="POST", body="x" * 70000), echoed("POST", "x" * 70000))
expect("https empty PUT", fetched(f"https://localhost:{secure}/form", "ca.pem", method="PUT"), echoed("PUT", ""))
expect("https HEAD", fetched(f"https://localhost:{secure}/ota.bin", "ca.pem", method="HEAD"), "200 none 0 bytes crc 0")
expect("CONNECT", fetched(f"http://127.0.0.1:{plain}/", "ca.pem", method="CONNECT"), "CONNECT asks for a tunnel, which fetch does not open")
expect("a method with a space", fetched(f"http://127.0.0.1:{plain}/", "ca.pem", method="GET /x"), "the first line is not a request line or a status line")
expect("a header holding CR LF", fetched(f"http://127.0.0.1:{plain}/", "ca.pem", "0-1\r\nX-Injected: 1"), "a header line is not `name: value`")
by_address = serving(True, "ip")
expect("https to an IP address", fetched(f"https://127.0.0.1:{by_address}/ota.bin", "ca.pem", "0-65535"), summary(206, 0, 65535))
expect("https to a name the IP-only leaf lacks", fetched(f"https://localhost:{by_address}/ota.bin", "ca.pem", "0-65535"), "the certificate is not for this host name")
expect("https to an IP address the DNS leaf lacks", fetched(f"https://127.0.0.1:{secure}/ota.bin", "ca.pem", "0-65535"), "the certificate is not for this host name")
expect("https body cut without close_notify", fetched(f"https://localhost:{secure}/cut", "ca.pem"), "the other end closed the connection after the handshake without close_notify")
expect("https chunked over the limit", fetched(f"https://localhost:{secure}/chunked", "ca.pem", most="1000"), "the body is larger than the limit")
expect("http head over the limit", fetched(f"http://127.0.0.1:{plain}/ota.bin", "ca.pem", head_most="20"), "the head is larger than the limit")

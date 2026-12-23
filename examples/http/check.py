import http.client, http.server, socket, subprocess, sys, threading

work = sys.argv[1]


def fail(message):
    print(f"http FAILED: {message}")
    sys.exit(1)


def expect(what, got, wanted):
    if got != wanted:
        fail(f"{what}: got {got!r}, wanted {wanted!r}")


def fetch(*arguments):
    done = subprocess.run([f"{work}/fetch", *arguments], capture_output=True, timeout=20)
    return done.returncode, done.stdout, done.stderr


def raw(port, sent, close_early=False):
    with socket.create_connection(("127.0.0.1", port), timeout=20) as peer:
        peer.sendall(sent)
        if close_early:
            return b""
        peer.shutdown(socket.SHUT_WR)
        got = b""
        while chunk := peer.recv(65536):
            got += chunk
        return got


LARGE = "".join(f"line {line} of a body larger than any one read\n" for line in range(20000)).encode()


def against_our_server(port):
    base = f"http://127.0.0.1:{port}"
    expect("fetch /", fetch(base), (0, b"200 OK\ntext/plain; charset=utf-8\nan Evergreen server\n", b""))
    expect("fetch /hello", fetch(f"http://localhost:{port}/hello?name=Jordan+B%21")[1].splitlines()[-1], b"hello, Jordan B!")
    expect("fetch a post", fetch(f"{base}/echo", "posted body")[1].splitlines()[-1], b"posted body")
    expect("fetch a missing page", fetch(f"{base}/nowhere")[1], b"404 Not Found\ntext/plain; charset=utf-8\nno page at /nowhere\n")
    expect("fetch a large page", fetch(f"{base}/large")[1].split(b"\n", 2)[2], LARGE)
    expect("fetch an empty page", fetch(f"{base}/empty")[1], b"204 No Content\nno type\n")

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

    expect("a malformed request", raw(port, b"BOGUS\r\n\r\n").split(b"\r\n")[0], b"HTTP/1.1 400 Bad Request")
    expect("a huge head", raw(port, b"GET / HTTP/1.1\r\nA: " + b"a" * 100000 + b"\r\n\r\n").split(b"\r\n")[0],
           b"HTTP/1.1 431 Request Header Fields Too Large")
    expect("a huge body", raw(port, b"POST /echo HTTP/1.1\r\nContent-Length: 99999999\r\n\r\n").split(b"\r\n")[0],
           b"HTTP/1.1 413 Content Too Large")
    chunk = b"10000\r\n" + b"y" * 65536 + b"\r\n"
    expect("a broken chunk", raw(port, b"POST /echo HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n" + chunk + b"\r\n").split(b"\r\n")[0],
           b"HTTP/1.1 400 Bad Request")
    expect("chunks without end", raw(port, b"POST /echo HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n" + chunk * 17).split(b"\r\n")[0],
           b"HTTP/1.1 413 Content Too Large")
    expect("an old version", raw(port, b"GET / HTTP/0.9\r\n\r\n").split(b"\r\n")[0], b"HTTP/1.1 505 HTTP Version Not Supported")
    raw(port, b"GET / HTTP/1.1\r\nHost: half a he", close_early=True)
    piped = raw(port, b"GET /hello?name=a HTTP/1.1\r\n\r\nGET /hello?name=b HTTP/1.1\r\n\r\n")
    expect("two requests in one write", (piped.count(b"HTTP/1.1 200 OK"), piped.count(b"hello, a\n"), piped.count(b"hello, b\n")), (2, 1, 1))
    expect("the server after all that", fetch(base)[0], 0)


class Python(http.server.BaseHTTPRequestHandler):
    def log_message(self, *arguments):
        pass

    def do_GET(self):
        if self.path == "/plain":
            self.protocol_version = "HTTP/1.1"
            self.send_response(200)
            self.send_header("Content-Type", "text/python")
            self.send_header("Content-Length", "6")
            self.end_headers()
            self.wfile.write(b"plain\n")
        elif self.path == "/chunked":
            self.protocol_version = "HTTP/1.1"
            self.send_response(200)
            self.send_header("Transfer-Encoding", "chunked")
            self.end_headers()
            for piece in (b"in ", b"three ", b"chunks\n" * 3000):
                self.wfile.write(b"%x;note=1\r\n%s\r\n" % (len(piece), piece))
            self.wfile.write(b"0\r\nTrailing: yes\r\n\r\n")
        elif self.path == "/close":
            self.send_response(200)
            self.end_headers()
            self.wfile.write(b"until the close\n" * 5000)
        elif self.path == "/continue":
            self.protocol_version = "HTTP/1.1"
            self.wfile.write(b"HTTP/1.1 100 Continue\r\n\r\n")
            self.send_response(200)
            self.send_header("Content-Length", "5")
            self.end_headers()
            self.wfile.write(b"late\n")
        else:
            self.wfile.write(b"this is not HTTP\r\n\r\n")

    def do_POST(self):
        body = self.rfile.read(int(self.headers["Content-Length"]))
        self.send_response(201)
        self.send_header("Content-Length", str(len(body) + len(self.headers["Host"]) + 1))
        self.end_headers()
        self.wfile.write(body + b"@" + self.headers["Host"].encode())


def against_python():
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Python)
    port = server.server_address[1]
    threading.Thread(target=server.serve_forever, daemon=True).start()
    base = f"http://127.0.0.1:{port}"
    expect("a counted body", fetch(f"{base}/plain"), (0, b"200 OK\ntext/python\nplain\n", b""))
    expect("a chunked body", fetch(f"{base}/chunked")[1], b"200 OK\nno type\nin three " + b"chunks\n" * 3000)
    expect("a body read to the close", fetch(f"{base}/close")[1], b"200 OK\nno type\n" + b"until the close\n" * 5000)
    expect("a 100 Continue first", fetch(f"{base}/continue")[1], b"200 OK\nno type\nlate\n")
    expect("a post", fetch(f"{base}/echo", "to python")[1], f"201 Created\nno type\nto python@127.0.0.1:{port}".encode())
    expect("an answer that is not HTTP", fetch(f"{base}/nonsense")[::2], (1, b"fetch: the first line is not a request line or a status line\n"))
    server.shutdown()
    server.server_close()
    expect("a closed port", fetch(base)[::2], (1, b"fetch: system error 111\n"))
    expect("https", fetch("https://127.0.0.1/")[0], 1)
    expect("a host name", fetch("http://example.invalid/")[2], b"fetch: only http:// URLs to an IPv4 address or localhost can be fetched\n")
    expect("a bad URL", fetch("http://127.0.0.1:99999/")[2], b"fetch: the port is not a number below 65536\n")


ours = subprocess.Popen([f"{work}/server"], stdout=subprocess.PIPE)
try:
    line = ours.stdout.readline().decode()
    if not line.startswith("listening on 127.0.0.1:"):
        fail(f"the server said {line!r}")
    against_our_server(int(line.rsplit(":", 1)[1]))
    against_python()
finally:
    ours.kill()
print("http ok")

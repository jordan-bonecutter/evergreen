import array
import mmap
import os
import select
import socket
import struct
import sys
import time

path, mode = sys.argv[1], sys.argv[2]
WIDTH, HEIGHT, SCALE = 1920, 1080, 2
PERIOD = 1 / 60
CLICKS = 10
PULSES = 60
globals_offered = [(1, "wl_compositor", 4), (2, "wl_shm", 1), (3, "xdg_wm_base", 1), (4, "wl_seat", 5),
                   (5, "wl_output", 2)]


def word(value):
    return struct.pack("<I", value & 0xffffffff)


def string(text):
    data = text.encode() + b"\0"
    return word(len(data)) + data + b"\0" * (-len(data) % 4)


def fixed(value):
    return word(int(value * 256))


class Compositor:
    def __init__(self, conn):
        self.conn = conn
        self.buffer = b""
        self.fds = []
        self.objects = {1: "wl_display"}
        self.pools = {}
        self.buffers = {}
        self.attached = None
        self.shown = None
        self.asked = []
        self.due = []
        self.held = []
        self.configured = False
        self.commits = []
        self.ahead = 0

    def send(self, obj, opcode, body=b""):
        self.conn.sendall(word(obj) + word((8 + len(body)) << 16 | opcode) + body)

    def read(self):
        data, ancillary, _, _ = self.conn.recvmsg(65536, socket.CMSG_SPACE(16 * 4))
        for level, kind, payload in ancillary:
            if level == socket.SOL_SOCKET and kind == socket.SCM_RIGHTS:
                fds = array.array("i")
                fds.frombytes(payload[:len(payload) - len(payload) % fds.itemsize])
                self.fds.extend(fds)
        if not data:
            return False
        self.buffer += data
        while len(self.buffer) >= 8:
            obj, sized = struct.unpack("<II", self.buffer[:8])
            size, opcode = sized >> 16, sized & 0xffff
            if len(self.buffer) < size:
                break
            body, self.buffer = self.buffer[8:size], self.buffer[size:]
            self.request(obj, opcode, body)
        return True

    def pixels(self):
        pool, offset, width, height, stride = self.buffers[self.shown]
        return width, bytes(self.pools[pool][offset:offset + stride * height])

    def vblank(self):
        for callback in self.due:
            self.send(callback, 0, word(int(time.monotonic() * 1000)))
            self.send(1, 1, word(callback))
        done = len(self.due)
        self.due = []
        for buffer in self.held:
            self.send(buffer, 0)
        self.held = []
        return done

    def commit(self):
        if self.due:
            self.ahead += 1
        if self.attached is not None and self.attached != self.shown:
            if self.shown is not None:
                self.held.append(self.shown)
            self.shown = self.attached
        self.commits.append(time.monotonic())
        self.due.extend(self.asked)
        self.asked = []

    def request(self, obj, opcode, body):
        kind = self.objects.get(obj, "unknown")
        args = lambda n: struct.unpack("<%dI" % n, body[:4 * n])
        if kind == "wl_display" and opcode == 0:
            self.send(args(1)[0], 0, word(1))
        elif kind == "wl_display" and opcode == 1:
            registry = args(1)[0]
            self.objects[registry] = "wl_registry"
            for name, interface, version in globals_offered:
                self.send(registry, 0, word(name) + string(interface) + word(version))
        elif kind == "wl_registry" and opcode == 0:
            name, length = args(2)
            interface = body[8:8 + length - 1].decode()
            rest = body[8 + length + (-length % 4):]
            version, new = struct.unpack("<II", rest[:8])
            self.objects[new] = interface
            if interface == "wl_seat":
                self.send(new, 0, word(1))
            if interface == "wl_output":
                self.output = new
                self.send(new, 3, word(SCALE))
                self.send(new, 2)
        elif kind == "wl_compositor" and opcode == 0:
            self.surface = args(1)[0]
            self.objects[self.surface] = "wl_surface"
        elif kind == "wl_shm" and opcode == 0:
            new, size = args(2)
            fd = self.fds.pop(0)
            self.pools[new] = mmap.mmap(fd, size, mmap.MAP_SHARED, mmap.PROT_READ)
            os.close(fd)
            self.objects[new] = "wl_shm_pool"
        elif kind == "wl_shm_pool" and opcode == 0:
            new, offset, width, height, stride, _ = args(6)
            self.buffers[new] = (obj, offset, width, height, stride)
            self.objects[new] = "wl_buffer"
        elif kind == "xdg_wm_base" and opcode == 2:
            self.objects[args(1)[0]] = "xdg_surface"
        elif kind == "xdg_surface" and opcode == 1:
            self.objects[args(1)[0]] = "xdg_toplevel"
            self.toplevel = args(1)[0]
            self.xdg = obj
        elif kind == "wl_surface" and opcode == 1:
            self.attached = args(1)[0]
        elif kind == "wl_surface" and opcode == 3:
            self.objects[args(1)[0]] = "wl_callback"
            self.asked.append(args(1)[0])
        elif kind == "wl_surface" and opcode == 6:
            if self.configured:
                self.commit()
            else:
                self.configured = True
                self.configure(WIDTH, 1)
                if hasattr(self, "output"):
                    self.send(self.surface, 0, word(self.output))
        elif kind == "wl_seat" and opcode == 0:
            self.pointer = args(1)[0]
            self.objects[self.pointer] = "wl_pointer"

    def configure(self, width, serial):
        self.send(self.toplevel, 0, word(width) + word(HEIGHT) + word(0))
        self.send(self.xdg, 0, word(serial))


def plus_button(compositor):
    width, pixels = compositor.pixels()
    x, blocks, inside = 8 * SCALE + 4, [], False
    for y in range(len(pixels) // (4 * width)):
        at = 4 * (y * width + x)
        gray = pixels[at:at + 3] == b"\xe0\xe0\xe0"
        if gray and not inside:
            blocks.append([y, y])
        if gray:
            blocks[-1][1] = y
        inside = gray
    return blocks[-1][0] / SCALE + 4


listener = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
if os.path.exists(path):
    os.unlink(path)
listener.bind(path)
listener.listen(1)
ready, _, _ = select.select([listener], [], [], 20)
if not ready:
    print("no client")
    sys.exit(1)
conn, _ = listener.accept()
compositor = Compositor(conn)
started = time.monotonic()
vblank = started + PERIOD
step = "showing"
latencies = []
clicked = None
waking = None
pulses = 0
dones = 0
seen = 0
failed = False
while True:
    now = time.monotonic()
    wait = vblank - now if waking is None else min(vblank, waking) - now
    ready, _, _ = select.select([conn], [], [], max(0.0, wait))
    if ready:
        try:
            more = compositor.read()
        except ConnectionResetError:
            if step == "closing":
                break
            raise
        if not more:
            break
    now = time.monotonic()
    if clicked is not None and compositor.commits and compositor.commits[-1] > clicked:
        latencies.append((compositor.commits[-1] - clicked) * 1000)
        clicked = None
        waking = now + 0.05 + (len(latencies) % 7) * PERIOD / 7
    if now >= vblank:
        try:
            done = compositor.vblank()
        except BrokenPipeError:
            if step == "closing":
                break
            raise
        if step == "pulsing":
            pulses += 1
            dones += done
        while vblank <= now:
            vblank += PERIOD
    if now - started > 30:
        print("timed out while", step)
        failed = True
        break
    if step == "showing" and compositor.commits:
        if mode == "video":
            step = "playing"
            compositor.ahead = 0
            seen = len(compositor.commits)
            pictures = [compositor.pixels()[1]]
            playing_until = now + 2
        elif mode == "pulse":
            step = "pulsing"
            compositor.ahead = 0
            seen = len(compositor.commits)
        else:
            compositor.send(compositor.pointer, 0, word(1) + word(compositor.surface) + fixed(20)
                            + fixed(plus_button(compositor)))
            step = "clicking"
            waking = now + 0.2
    elif step == "playing" and len(compositor.commits) > seen:
        seen = len(compositor.commits)
        if compositor.pixels()[1] != pictures[-1]:
            pictures.append(compositor.pixels()[1])
        if now >= playing_until:
            if 40 <= len(pictures) <= 56 and compositor.ahead == 0:
                print("a 24 frames a second movie showed about 48 pictures in 2 seconds of frame callbacks")
            else:
                print("a 24 frames a second movie showed %d pictures in 2 seconds, %d commits ahead of their callbacks, %d commits"
                      % (len(pictures), compositor.ahead, len(compositor.commits)))
                failed = True
            compositor.send(compositor.toplevel, 1)
            step = "closing"
    elif step == "pulsing" and pulses >= PULSES:
        drawn = len(compositor.commits) - seen
        if compositor.ahead == 0 and dones - 2 <= drawn <= dones + 1:
            print("an animating page drew one frame for each frame callback")
        else:
            print("an animating page drew %d frames, %d ahead of their callbacks, for %d callbacks"
                  % (drawn, compositor.ahead, dones))
            failed = True
        compositor.send(compositor.toplevel, 1)
        step = "closing"
    elif step == "clicking" and waking is not None and now >= waking:
        waking = None
        if len(latencies) < CLICKS:
            compositor.send(compositor.pointer, 3, word(200) + word(1) + word(0x110) + word(1))
            compositor.send(compositor.pointer, 3, word(201) + word(2) + word(0x110) + word(0))
            clicked = time.monotonic()
        else:
            median = sorted(latencies)[len(latencies) // 2]
            if median < 5:
                print("an idle window committed a click's frame within 5 ms")
            else:
                print("an idle window took a median %.1f ms from click to commit" % median)
                failed = True
            incremental = compositor.pixels()[1]
            seen = len(compositor.commits)
            compositor.configure(WIDTH + 16, 2)
            step = "widening"
    elif step == "widening" and len(compositor.commits) > seen:
        seen = len(compositor.commits)
        compositor.configure(WIDTH, 3)
        step = "narrowing"
    elif step == "narrowing" and len(compositor.commits) > seen and compositor.pixels()[0] == WIDTH * SCALE:
        if compositor.pixels()[1] == incremental:
            print("the frames drawn from each click's damage match a full repaint")
        else:
            print("the frames drawn from each click's damage differ from a full repaint")
            failed = True
        compositor.send(compositor.toplevel, 1)
        step = "closing"
sys.exit(1 if failed else 0)

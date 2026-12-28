import array
import fcntl
import mmap
import os
import select
import socket
import struct
import sys

path = sys.argv[1]
mode = sys.argv[2] if len(sys.argv) > 2 else "shm"
globals_offered = [(1, "wl_compositor", 4), (2, "wl_shm", 1), (3, "xdg_wm_base", 1), (4, "wl_seat", 5),
                   (5, "wl_data_device_manager", 3)]
if mode != "shm":
    globals_offered.append((6, "zwp_linux_dmabuf_v1", 4))
XRGB8888, ARGB8888, LINEAR, IMPLICIT, FOREIGN = 0x34325258, 0x34325241, 0, (1 << 56) - 1, (0x7f << 56) | 1
DMA_BUF_SYNC = 0x40086200
keymap = b"""xkb_keymap {
xkb_keycodes "evdev+aliases(qwerty)" {
	minimum = 8;
	maximum = 255;
	<ESC> = 9;
	<AD08> = 31;
	<AB02> = 53;
	<AB03> = 54;
	alias <QUIT> = <AB02>;
	indicator 1 = "Caps Lock";
};
xkb_types "complete" {
	virtual_modifiers NumLock,Alt;
	type "TWO_LEVEL" { modifiers= Shift; map[Shift]= Level2; level_name[Level1]= "Base"; };
};
xkb_compatibility "complete" {
	interpret Escape+AnyOf(all) { action= NoAction(); };
};
xkb_symbols "pc+us(dvorak)" {
	name[group1]="English (Dvorak)";
	// c sits where qwerty has i, and qwerty's c key types j
	key <ESC> { [ Escape ] };
	key <AD08> { [ c, C ] };
	key <AB03> { [ j, J ] };
	key <QUIT> { type= "TWO_LEVEL", symbols[Group1]= [ q, Q ] };
	modifier_map Control { <LCTL> };
};
};
\0"""
CONTROL = 4
KEY_C_HERE, KEY_C_QWERTY, KEY_ESC = 23, 46, 1


def word(value):
    return struct.pack("<I", value & 0xffffffff)


def string(text):
    data = text.encode() + b"\0"
    return word(len(data)) + data + b"\0" * (-len(data) % 4)


def fixed(value):
    return word(int(value * 256))


class Peer:
    def __init__(self, conn):
        self.conn = conn
        self.buffer = b""
        self.fds = []
        self.objects = {1: "wl_display"}
        self.pools = {}
        self.buffers = {}
        self.attached = None
        self.callbacks = []
        self.serial = 100
        self.offers = {}
        self.sources = 0
        self.step = "configuring"
        self.surface = 0
        self.pointer = 0
        self.keyboard = 0
        self.device = 0
        self.selection = 0
        self.frames = 0
        self.params = {}
        self.made = 0
        self.transform = 0

    def next_serial(self):
        self.serial += 1
        return self.serial

    def send(self, obj, opcode, body=b"", fd=None):
        message = word(obj) + word((8 + len(body)) << 16 | opcode) + body
        if fd is None:
            self.conn.sendall(message)
        else:
            self.conn.sendmsg([message], [(socket.SOL_SOCKET, socket.SCM_RIGHTS, array.array("i", [fd]))])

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

    def frame(self):
        buffer = self.buffers.get(self.attached)
        if buffer is None:
            return
        pool, offset, width, height, stride = buffer
        if pool in self.pools:
            pixels = self.pools[pool][offset:offset + stride * height]
            source = "shared memory"
        else:
            fd, mapped = pool
            fcntl.ioctl(fd, DMA_BUF_SYNC, struct.pack("<Q", 1))
            rows = [mapped[offset + row * stride:offset + row * stride + width * 4] for row in range(height)]
            fcntl.ioctl(fd, DMA_BUF_SYNC, struct.pack("<Q", 5))
            if self.transform == 6:
                rows.reverse()
            pixels = b"".join(rows)
            source = "a dmabuf"
        tinted = 0
        for at in range(0, len(pixels), 4):
            blue, green, red = pixels[at], pixels[at + 1], pixels[at + 2]
            if blue > red + 16:
                tinted += 1
        self.frames += 1
        band = width * 4 * 40
        top = any(pixels[at + 1] < 160 for at in range(0, band, 4))
        bottom = any(pixels[at + 1] < 160 for at in range(len(pixels) - band, len(pixels), 4))
        print("frame", width, "x", height, "highlighted" if tinted else "not highlighted", "from", source,
              "upright" if top and not bottom else "upside down" if bottom and not top else "unreadable")
        if self.step == "drawing":
            self.step = "dragged"
            surface = self.surface
            self.send(self.device, 0, word(0xff000001))
            self.send(self.device, 0, word(surface))
            print("offered 0xff000001 and, lying, our surface's id as data offers")
            self.send(self.pointer, 0, word(self.next_serial()) + word(surface) + fixed(2) + fixed(100))
            self.send(self.pointer, 3, word(self.next_serial()) + word(1) + word(0x110) + word(1))
            self.send(self.pointer, 2, word(2) + fixed(300) + fixed(110))
            self.send(self.pointer, 2, word(3) + fixed(590) + fixed(125))
            self.send(self.pointer, 3, word(self.next_serial()) + word(4) + word(0x110) + word(0))
            print("dragged across the paragraph")
        elif self.step == "dragged":
            self.step = "copying"
            self.send(self.keyboard, 4, word(self.next_serial()) + word(CONTROL) + word(0) + word(0) + word(0))
            for key in (KEY_C_QWERTY, KEY_C_HERE):
                self.send(self.keyboard, 3, word(self.next_serial()) + word(5) + word(key) + word(1))
                self.send(self.keyboard, 3, word(self.next_serial()) + word(6) + word(key) + word(0))
            self.send(self.keyboard, 4, word(self.next_serial()) + word(0) + word(0) + word(0) + word(0))
            print("pressed control with the qwerty c key, then with the keymap's c key")
        elif self.step == "escaped":
            self.step = "closing"
            self.send(self.keyboard, 3, word(self.next_serial()) + word(8) + word(KEY_ESC) + word(1))
            print("pressed escape with nothing selected")
            return
        self.send(self.attached, 0)
        for callback in self.callbacks:
            self.send(callback, 0, word(self.frames))
        self.callbacks = []

    def poured(self, source, mime):
        reading, writing = os.pipe()
        self.send(source, 1, string(mime), writing)
        os.close(writing)
        got = b""
        while True:
            ready, _, _ = select.select([reading], [], [], 10)
            if not ready:
                print("timed out reading", mime)
                sys.exit(1)
            more = os.read(reading, 65536)
            if not more:
                break
            got += more
        os.close(reading)
        return got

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
            print("bound", interface, "version", version)
            if interface == "wl_seat":
                self.send(new, 0, word(3))
            if interface == "zwp_linux_dmabuf_v1":
                self.send(new, 0, word(ARGB8888))
                self.send(new, 1, word(ARGB8888) + word(FOREIGN >> 32) + word(FOREIGN & 0xffffffff))
                if mode != "foreign":
                    self.send(new, 0, word(XRGB8888))
                    self.send(new, 1, word(XRGB8888) + word(LINEAR >> 32) + word(LINEAR & 0xffffffff))
                self.send(new, 1, word(XRGB8888) + word(FOREIGN >> 32) + word(FOREIGN & 0xffffffff))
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
        elif kind == "wl_surface" and opcode == 0:
            print("the client destroyed its own surface")
        elif kind == "wl_surface" and opcode == 1:
            self.attached = args(1)[0]
        elif kind == "wl_surface" and opcode == 7:
            self.transform = args(1)[0]
            print("buffer transform", self.transform)
        elif kind == "zwp_linux_dmabuf_v1" and opcode == 1:
            self.objects[args(1)[0]] = "zwp_linux_buffer_params_v1"
            self.params[args(1)[0]] = []
        elif kind == "zwp_linux_buffer_params_v1" and opcode == 1:
            plane, offset, stride, high, low = args(5)
            self.params[obj].append((self.fds.pop(0), plane, offset, stride, high << 32 | low))
        elif kind == "zwp_linux_buffer_params_v1" and opcode == 2:
            width, height, form, flags = args(4)
            planes = self.params[obj]
            fd, plane, offset, stride, modifier = planes[0]
            print("dmabuf params: %d plane, %dx%d, %s, modifier %s, flags %d, stride %s" % (
                len(planes), width, height, "XRGB8888" if form == XRGB8888 else hex(form),
                "linear" if modifier == LINEAR else hex(modifier), flags,
                "fits" if stride >= width * 4 else stride))
            if mode == "refuse":
                self.send(obj, 1)
                print("refused the dmabuf")
                os.close(fd)
                return
            self.made += 1
            new = 0xff000100 + self.made
            mapped = mmap.mmap(fd, offset + stride * height, mmap.MAP_SHARED, mmap.PROT_READ)
            self.buffers[new] = ((fd, mapped), offset, width, height, stride)
            self.objects[new] = "wl_buffer"
            self.send(obj, 0, word(new))
        elif kind == "zwp_linux_buffer_params_v1" and opcode == 0:
            del self.params[obj]
        elif kind == "wl_surface" and opcode == 3:
            self.callbacks.append(args(1)[0])
        elif kind == "wl_surface" and opcode == 6:
            if self.step == "configuring":
                self.step = "drawing"
                self.send(self.toplevel, 0, word(600) + word(400) + word(0))
                self.send(self.xdg, 0, word(self.next_serial()))
            else:
                self.frame()
        elif kind == "wl_seat" and opcode == 0:
            self.pointer = args(1)[0]
            self.objects[self.pointer] = "wl_pointer"
        elif kind == "wl_seat" and opcode == 1:
            self.keyboard = args(1)[0]
            self.objects[self.keyboard] = "wl_keyboard"
            memory = os.memfd_create("keymap")
            os.write(memory, keymap)
            os.lseek(memory, 0, os.SEEK_SET)
            self.send(self.keyboard, 0, word(1) + word(len(keymap)), memory)
            os.close(memory)
        elif kind == "wl_data_device_manager" and opcode == 0:
            new = args(1)[0]
            self.objects[new] = "wl_data_source"
            self.offers[new] = []
            self.sources += 1
            print("data source", self.sources, "made")
        elif kind == "wl_data_device_manager" and opcode == 1:
            self.device = args(1)[0]
            self.objects[self.device] = "wl_data_device"
            print("data device made for the seat")
        elif kind == "wl_data_source" and opcode == 0:
            length = args(1)[0]
            self.offers[obj].append(body[4:4 + length - 1].decode())
        elif kind == "wl_data_source" and opcode == 1:
            print("data source destroyed")
            self.send(1, 1, word(obj))
            if self.step == "cancelled":
                self.step = "escaped"
                self.send(self.keyboard, 3, word(self.next_serial()) + word(7) + word(KEY_ESC) + word(1))
                print("pressed escape")
        elif kind == "wl_data_device" and opcode == 1:
            source, serial = args(2)
            print("selection set offering", " and ".join(self.offers.get(source, [])),
                  "with the serial of a key" if serial == self.serial - 2 else "with serial %d" % serial)
            reading, writing = os.pipe()
            os.close(reading)
            self.send(source, 1, string("text/plain"), writing)
            os.close(writing)
            print("asked for text/plain into a pipe already closed at the other end")
            got = self.poured(source, "text/plain;charset=utf-8")
            print("pasted %d bytes: %r" % (len(got), got.decode()))
            got = self.poured(source, "image/png")
            print("asked for image/png: %d bytes" % len(got))
            self.step = "cancelled"
            self.send(source, 2)
            print("cancelled the source")
        elif obj == 0xff000001 and opcode == 2:
            print("the client destroyed data offer 0xff000001")
        elif kind in ("wl_pointer", "wl_keyboard", "xdg_toplevel", "xdg_surface", "wl_surface", "wl_shm_pool",
                      "wl_buffer", "xdg_wm_base"):
            pass
        else:
            print("request", kind, obj, opcode)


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
peer = Peer(conn)
while True:
    ready, _, _ = select.select([conn], [], [], 20)
    if not ready:
        print("timed out at", peer.step)
        sys.exit(1)
    if not peer.read():
        print("closed at", peer.step)
        break

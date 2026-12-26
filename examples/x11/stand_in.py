import ctypes
import os
import select
import socket
import struct
import sys
import zlib

path, mode = sys.argv[1], sys.argv[2]
cookie = bytes(range(16))
names = {1: "CreateWindow", 8: "MapWindow", 16: "InternAtom", 18: "ChangeProperty", 55: "CreateGC",
         72: "PutImage", 78: "CreateColormap", 98: "QueryExtension", 101: "GetKeyboardMapping",
         22: "SetSelectionOwner", 25: "SendEvent"}
keysyms = {24: 0x71, 54: 0x63, 9: 0xff1b}
requestor = 0x400
SHM_OPCODE, SHM_EVENT, SHM_RDONLY = 130, 65, 0o10000
libc = ctypes.CDLL(None, use_errno=True)
libc.shmat.restype = ctypes.c_void_p
libc.shmat.argtypes = [ctypes.c_int, ctypes.c_void_p, ctypes.c_int]
libc.shmdt.argtypes = [ctypes.c_void_p]


def setup_reply():
    vendor = b"Stand"
    formats = struct.pack("<BBB5x", 24, 32, 32) + struct.pack("<BBB5x", 1, 1, 32)
    visual = struct.pack("<IBBHIII4x", 0x21, 4, 8, 256, 0xff0000, 0xff00, 0xff)
    depth = struct.pack("<BxH4x", 24, 1) + visual
    screen = struct.pack("<IIIIIHHHHHHIBBBB", 0x100, 0x20, 0xffffff, 0, 0, 1440, 900, 254, 159, 1, 1,
                         0x21, 0, 0, 24, 1) + depth
    body = struct.pack("<IIIIHHBBBBBBBB4x", 1, 0x200000, 0x1fffff, 0, len(vendor), 65535, 1, 2, 0, 0,
                       32, 32, 8, 255)
    body += vendor + b"\0" * (-len(vendor) % 4) + formats + screen
    return struct.pack("<BxHHH", 1, 11, 0, len(body) // 4) + body


def refusal(reason):
    padded = reason + b"\0" * (-len(reason) % 4)
    return struct.pack("<BBHHH", 0, len(reason), 11, 0, len(padded) // 4) + padded


def read_exactly(conn, count):
    data = b""
    while len(data) < count:
        more = conn.recv(count - len(data))
        if not more:
            return None
        data += more
    return data


def asking(time, owner, selection, target, prop):
    return struct.pack("<BxHIIIIII4x", 30, 0, time, owner, requestor, selection, target, prop)


def colours(pixels):
    shown = bytearray(pixels)
    shown[3::4] = bytes(len(shown) // 4)
    return "%08x" % zlib.crc32(shown)


def closing(window, protocols, delete):
    return struct.pack("<BBHIII16x", 33, 32, 0, window, protocols, delete)


def clearing(owner, selection):
    return struct.pack("<BxHIII16x", 29, 0, 9, owner, selection)


def pointer(kind, detail, window, x, y, state):
    return struct.pack("<BBHIIIIhhhhHBx", kind, detail, 0, 0, 0x100, window, 0, x, y, x, y, state, 1)


listener = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
if os.path.exists(path):
    os.unlink(path)
listener.bind(path)
listener.listen(1)
print("listening", flush=True)
ready, _, _ = select.select([listener], [], [], 20)
if not ready:
    print("no client")
    sys.exit(1)
conn, _ = listener.accept()
head = read_exactly(conn, 12)
order, major, name_len, data_len = struct.unpack("<BxHxxHHxx", head)
name = read_exactly(conn, name_len + (-name_len % 4))[:name_len]
data = read_exactly(conn, data_len + (-data_len % 4))[:data_len]
print("hello", chr(order), major, name.decode() or "no auth", len(data), "bytes")
if mode == "liar":
    conn.sendall(setup_reply())
elif name != b"MIT-MAGIC-COOKIE-1" or data != cookie:
    conn.sendall(refusal(b"Invalid MIT-MAGIC-COOKIE-1 key\x1b"))
    conn.close()
    sys.exit(0)
else:
    conn.sendall(setup_reply())


def advance():
    global step
    if step == "drawing":
        step = "clicked"
        conn.sendall(pointer(4, 1, window, 18, 105, 0) + pointer(5, 1, window, 18, 105, 0))
        print("clicked")
    elif step == "clicked":
        step = "dragged"
        conn.sendall(pointer(4, 1, window, 2, 150, 0) + pointer(6, 0, window, 590, 185, 0x100)
                     + pointer(5, 1, window, 590, 185, 0x100))
        print("dragged across the paragraph")
    elif step == "dragged":
        step = "copying"
        conn.sendall(pointer(2, 54, window, 200, 180, 4))
        print("pressed control c")
    elif step == "escaped" and mode == "shared":
        step = "quitting"
        conn.sendall(closing(window, atoms["WM_PROTOCOLS"], atoms["WM_DELETE_WINDOW"]))
        print("asked the window to close")
    elif step == "escaped":
        step = "quitting"
        conn.sendall(pointer(6, 0, window, 20, 20, 0) + pointer(4, 4, window, 20, 20, 0)
                     + pointer(2, 24, window, 20, 20, 4))
        print("scrolled and pressed control q")


sequence = 0
notified = 0
segment = None
atoms = {}
window = 0
height = 0
rows = 0
chunks = 0
step = "mapping"
buffer = b""
while True:
    ready, _, _ = select.select([conn], [], [], 20)
    if not ready:
        print("timed out at", step)
        sys.exit(1)
    more = conn.recv(1 << 20)
    if not more:
        print("closed at", step)
        break
    buffer += more
    while len(buffer) >= 4:
        opcode, detail, units = struct.unpack("<BBH", buffer[:4])
        if len(buffer) < units * 4:
            break
        request, buffer = buffer[:units * 4], buffer[units * 4:]
        sequence = (sequence + 1) & 0xffff
        shown = names.get(opcode, str(opcode))
        if opcode == 16:
            length = struct.unpack("<H", request[4:6])[0]
            text = request[8:8 + length].decode()
            atoms.setdefault(text, 100 + len(atoms))
            if mode == "liar":
                conn.sendall(struct.pack("<BxHI", 1, sequence, 0xffffffff) + b"\0" * 24)
            else:
                conn.sendall(struct.pack("<BxHII20x", 1, sequence, 0, atoms[text]))
            print(shown, text, atoms[text])
        elif opcode == 98 and mode == "shared":
            conn.sendall(struct.pack("<BxHIBBBB20x", 1, sequence, 0, 1, SHM_OPCODE, SHM_EVENT, 128))
            print(shown, request[8:15].decode(), "present")
        elif opcode == 98:
            conn.sendall(struct.pack("<BxHIB23x", 1, sequence, 0, 0))
            print(shown, request[8:15].decode(), "absent")
        elif opcode == SHM_OPCODE and detail == 1:
            shmseg, shmid, readonly = struct.unpack("<IIB", request[4:13])
            segment = libc.shmat(shmid, None, SHM_RDONLY)
            attached = segment is not None and segment != ctypes.c_void_p(-1).value
            print("ShmAttach", "read only" if readonly else "writable", "attached" if attached else "refused")
        elif opcode == SHM_OPCODE and detail == 0:
            conn.sendall(struct.pack("<BBHIHHHHB15x", 1, 1, sequence, 0, 1, 2, 0, 0, 2))
            print("ShmQueryVersion")
        elif opcode == SHM_OPCODE and detail == 3:
            fields = struct.unpack("<IIHHHHHHhhBBBxII", request[4:40])
            drawable, w, h, send_event, shmseg, offset = fields[0], fields[2], fields[3], fields[12], fields[13], fields[14]
            pixels = ctypes.string_at(segment + offset, w * h * 4)
            print("frame", w, "x", h, "through MIT-SHM, first pixel", pixels[:4].hex(), "colours", colours(pixels))
            if send_event:
                conn.sendall(struct.pack("<BxHIHBxII12x", SHM_EVENT, sequence, drawable, 3, SHM_OPCODE, shmseg, offset))
            advance()
        elif opcode == SHM_OPCODE and detail == 2:
            libc.shmdt(segment)
            segment = None
            print("ShmDetach")
        elif opcode == 101:
            first, count = request[4], request[5]
            symbols = b"".join(struct.pack("<I", keysyms.get(first + at, 0)) for at in range(count))
            conn.sendall(struct.pack("<BBHI24x", 1, 1, sequence, count) + symbols)
            print(shown, first, count)
        elif opcode == 1:
            window = struct.unpack("<I", request[4:8])[0]
            w, h = struct.unpack("<HH", request[16:20])
            visual, mask = struct.unpack("<II", request[24:32])
            print(shown, "depth", detail, w, "x", h, "visual", hex(visual), "values", hex(mask))
        elif opcode == 18:
            prop, kind, fmt = struct.unpack("<IIB", request[8:17])
            count = struct.unpack("<I", request[20:24])[0]
            value = request[24:24 + count * fmt // 8]
            on = struct.unpack("<I", request[4:8])[0]
            shown_value = value.decode() if fmt == 8 else " ".join(str(w) for w in struct.unpack("<%dI" % count, value))
            print(*([shown] + (["on requestor"] if on == requestor else []) + [prop, kind, fmt, shown_value]))
        elif opcode == 72:
            w, h, x, y = struct.unpack("<HHhh", request[12:20])
            if rows == 0:
                first_pixel = request[24:28].hex()
                pixels = b""
            pixels += request[24:24 + w * h * 4]
            rows += h
            chunks += 1
            if rows == height:
                print("frame", w, "x", height, "in", chunks, "PutImage requests, first pixel", first_pixel, "colours", colours(pixels))
                rows = 0
                chunks = 0
                advance()
        elif opcode == 22:
            owner, selection, time = struct.unpack("<III", request[4:16])
            named = {v: k for k, v in atoms.items()}.get(selection, "PRIMARY" if selection == 1 else str(selection))
            print(shown, named, "by our window" if owner == window else hex(owner))
            if named == "CLIPBOARD":
                notified = 0
                conn.sendall(asking(5, window, atoms["CLIPBOARD"], atoms["UTF8_STRING"], 300))
                print("asked for CLIPBOARD as UTF8_STRING into property 300")
        elif opcode == 25:
            to, code = struct.unpack("<I", request[4:8])[0], request[12]
            time, req, selection, target, prop = struct.unpack("<IIIII", request[16:36])
            print(shown, "SelectionNotify" if code == 31 else code, "to requestor" if to == requestor else hex(to),
                  "target", target, "property", prop)
            notified += 1
            if notified == 1:
                conn.sendall(asking(6, window, atoms["CLIPBOARD"], atoms["TARGETS"], 0))
                print("asked for TARGETS with no property")
            elif notified == 2:
                conn.sendall(asking(7, window, atoms["CLIPBOARD"], 31, 301))
                print("asked for STRING")
            elif notified == 3:
                conn.sendall(clearing(window, atoms["CLIPBOARD"]) + asking(8, window, atoms["CLIPBOARD"], atoms["UTF8_STRING"], 302))
                print("took CLIPBOARD away and asked again")
            elif notified == 4:
                step = "escaped"
                conn.sendall(pointer(2, 9, window, 200, 180, 0))
                print("pressed escape")
        else:
            print(shown)
        if opcode == 8:
            step = "drawing"
            height = 400
            conn.sendall(struct.pack("<BxHIIIhhHHHB5x", 22, 0, window, window, 0, 0, 0, 600, 400, 0, 0)
                         + struct.pack("<BxHIHHHHH14x", 12, 0, window, 0, 0, 600, 400, 0))
            print("configured 600 x 400 and exposed")

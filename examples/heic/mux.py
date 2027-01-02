#!/usr/bin/env python3
"""Wraps HEVC intra pictures in a HEIF file, for the checks of std::heic.

usage: mux.py OUT.heic [options] TILE.hevc...

Each TILE is an Annex B stream holding one intra picture. One tile alone is the
image; more are the tiles of a grid, row by row.

  --grid ROWSxCOLUMNS   the shape of the grid
  --size WIDTHxHEIGHT   the size the grid is cut to
  --alpha A.hevc        a picture whose luma is the alpha of the image (give one per tile)
  --thumb T.hevc        a thumbnail of the image
  --irot N              a turn of N quarter circles counterclockwise
  --imir AXIS           a mirroring
  --clap W,H,X,Y        a clean aperture of W by H whose center is X,Y halves from the center
  --first NAME          which of irot, imir, clap is listed first (then the others in that order)
  --exif FILE           TIFF bytes kept as an Exif item
  --icc FILE            a color profile
  --nclx P,T,M,FULL     color primaries, transfer, matrix and range
  --wide                32 bit item ids, 64 bit offsets and 16 bit property indexes
  --idat                keep the grid's description in an idat box
"""
import struct
import sys


def box(kind, body):
	return struct.pack(">I4s", 8 + len(body), kind) + body


def full(kind, version, flags, body):
	return box(kind, bytes([version]) + flags.to_bytes(3, "big") + body)


def units(stream):
	found = []
	at = 0
	starts = []
	while True:
		at = stream.find(b"\0\0\1", at)
		if at < 0:
			break
		starts.append(at)
		at += 3
	for index, start in enumerate(starts):
		end = starts[index + 1] if index + 1 < len(starts) else len(stream)
		unit = stream[start + 3:end]
		while unit.endswith(b"\0") and index + 1 < len(starts):
			unit = unit[:-1]
		found.append(unit)
	return found


def plain(unit):
	out = bytearray()
	zeros = 0
	for byte in unit:
		if zeros >= 2 and byte == 3:
			zeros = 0
			continue
		out.append(byte)
		zeros = zeros + 1 if byte == 0 else 0
	return bytes(out)


class Bits:
	def __init__(self, data):
		self.data = data
		self.at = 0

	def read(self, count):
		value = 0
		for _ in range(count):
			value = value << 1 | (self.data[self.at >> 3] >> (7 - (self.at & 7)) & 1)
			self.at += 1
		return value

	def ue(self):
		zeros = 0
		while self.read(1) == 0:
			zeros += 1
		return (1 << zeros) - 1 + self.read(zeros)


def shape(sps):
	bits = Bits(plain(sps)[2:])
	bits.read(4)
	layers = bits.read(3)
	bits.read(1)
	profile = bits.data[1:13]
	bits.read(96)
	if layers:
		raise SystemExit("mux.py reads one temporal layer")
	bits.ue()
	chroma = bits.ue()
	if chroma == 3:
		bits.read(1)
	width = bits.ue()
	height = bits.ue()
	if bits.read(1):
		unit_x = 2 if chroma in (1, 2) else 1
		unit_y = 2 if chroma == 1 else 1
		left, right, top, bottom = bits.ue(), bits.ue(), bits.ue(), bits.ue()
		width -= unit_x * (left + right)
		height -= unit_y * (top + bottom)
	depth = bits.ue() + 8
	chroma_depth = bits.ue() + 8
	return profile, chroma, width, height, depth, chroma_depth


class Picture:
	def __init__(self, path):
		sets = {32: [], 33: [], 34: []}
		slices = []
		for unit in units(open(path, "rb").read()):
			kind = unit[0] >> 1 & 63
			if kind in sets:
				sets[kind].append(unit)
			elif kind < 32:
				slices.append(unit)
		self.profile, self.chroma, self.width, self.height, self.depth, self.chroma_depth = shape(sets[33][0])
		record = bytes([1]) + self.profile
		record += struct.pack(">HBBBBHB", 0xF000, 0xFC, 0xFC | self.chroma, 0xF8 | self.depth - 8,
			0xF8 | self.chroma_depth - 8, 0, 0x0F)
		record += bytes([3])
		for kind in (32, 33, 34):
			record += bytes([0x80 | kind]) + struct.pack(">H", len(sets[kind]))
			for unit in sets[kind]:
				record += struct.pack(">H", len(unit)) + unit
		self.record = record
		self.data = b"".join(struct.pack(">I", len(unit)) + unit for unit in slices)


def main(words):
	options = {"alpha": [], "tiles": []}
	flags = set()
	at = 1
	out = words[0]
	while at < len(words):
		word = words[at]
		if word in ("--wide", "--idat"):
			flags.add(word[2:])
		elif word == "--alpha":
			at += 1
			options["alpha"].append(words[at])
		elif word.startswith("--"):
			at += 1
			options[word[2:]] = words[at]
		else:
			options["tiles"].append(word)
		at += 1
	wide = "wide" in flags
	properties = []
	items = []
	references = []
	idat = bytearray()

	def property_index(body):
		if body not in properties:
			properties.append(body)
		return properties.index(body) + 1

	def add(kind, data, props, hidden=False, inside=False, name=b""):
		item = {"id": len(items) + 1, "kind": kind, "data": data, "props": props, "hidden": hidden,
			"inside": inside, "name": name}
		items.append(item)
		return item["id"]

	def coded(path, hidden, extra):
		picture = Picture(path)
		props = [(property_index(box(b"hvcC", picture.record)), True),
			(property_index(full(b"ispe", 0, 0, struct.pack(">II", picture.width, picture.height))), False)]
		depths = [picture.depth] if picture.chroma == 0 else [picture.depth, picture.chroma_depth, picture.chroma_depth]
		props.append((property_index(full(b"pixi", 0, 0, bytes([len(depths)]) + bytes(depths))), False))
		return add(b"hvc1", picture.data, props + extra, hidden), picture

	def image(paths, extra, hidden):
		if len(paths) == 1:
			return coded(paths[0], hidden, extra)[0]
		rows, columns = (int(part) for part in options["grid"].split("x"))
		tiles = [coded(path, True, []) for path in paths]
		first = tiles[0][1]
		width, height = first.width * columns, first.height * rows
		if "size" in options:
			width, height = (int(part) for part in options["size"].split("x"))
		if wide:
			described = struct.pack(">BBBBII", 0, 1, rows - 1, columns - 1, width, height)
		else:
			described = struct.pack(">BBBBHH", 0, 0, rows - 1, columns - 1, width, height)
		props = [(property_index(full(b"ispe", 0, 0, struct.pack(">II", width, height))), False)]
		grid = add(b"grid", described, props + extra, hidden, "idat" in flags)
		references.append((b"dimg", grid, [tile[0] for tile in tiles]))
		return grid

	shared = []
	if "nclx" in options:
		primaries, transfer, matrix, whole = (int(part) for part in options["nclx"].split(","))
		shared.append((property_index(box(b"colr", b"nclx" + struct.pack(">HHHB", primaries, transfer, matrix, whole << 7))), False))
	if "icc" in options:
		shared.append((property_index(box(b"colr", b"prof" + open(options["icc"], "rb").read())), False))
	changes = {}
	if "clap" in options:
		w, h, x, y = (int(part) for part in options["clap"].split(","))
		changes["clap"] = box(b"clap", struct.pack(">IIIIiIiI", w, 1, h, 1, x, 2, y, 2))
	if "irot" in options:
		changes["irot"] = box(b"irot", bytes([int(options["irot"])]))
	if "imir" in options:
		changes["imir"] = box(b"imir", bytes([int(options["imir"])]))
	order = ["clap", "irot", "imir"]
	if "first" in options:
		order.remove(options["first"])
		order.insert(0, options["first"])
	turned = [(property_index(changes[name]), True) for name in order if name in changes]
	primary = image(options["tiles"], shared + turned, False)
	if options["alpha"]:
		urn = b"urn:mpeg:hevc:2015:auxid:1\0"
		alpha = image(options["alpha"], [(property_index(full(b"auxC", 0, 0, urn)), True)] + turned, True)
		references.append((b"auxl", alpha, [primary]))
	if "thumb" in options:
		thumb = coded(options["thumb"], False, [])[0]
		references.append((b"thmb", thumb, [primary]))
	if "exif" in options:
		exif = add(b"Exif", struct.pack(">I", 0) + open(options["exif"], "rb").read(), [], True)
		references.append((b"cdsc", exif, [primary]))

	def assemble(base):
		payload = bytearray()
		idat.clear()
		places = bytearray()
		for item in items:
			if item["inside"]:
				offset = len(idat)
				idat.extend(item["data"])
			else:
				offset = base + len(payload)
				payload.extend(item["data"])
			method = 1 if item["inside"] else 0
			if wide:
				places += struct.pack(">IHHH", item["id"], method, 0, 1) + struct.pack(">QQ", offset, len(item["data"]))
			else:
				places += struct.pack(">HHHH", item["id"], method, 0, 1) + struct.pack(">II", offset, len(item["data"]))
		if wide:
			iloc = full(b"iloc", 2, 0, bytes([0x88, 0x00]) + struct.pack(">I", len(items)) + places)
		else:
			iloc = full(b"iloc", 1, 0, bytes([0x44, 0x00]) + struct.pack(">H", len(items)) + places)
		infos = b""
		for item in items:
			ident = struct.pack(">I", item["id"]) if wide else struct.pack(">H", item["id"])
			infos += full(b"infe", 3 if wide else 2, 1 if item["hidden"] else 0,
				ident + struct.pack(">H", 0) + item["kind"] + item["name"] + b"\0")
		iinf = full(b"iinf", 0, 0, struct.pack(">H", len(items)) + infos)
		joined = b""
		for item in items:
			if not item["props"]:
				continue
			joined += struct.pack(">I", item["id"]) if wide else struct.pack(">H", item["id"])
			joined += bytes([len(item["props"])])
			for index, essential in item["props"]:
				if wide:
					joined += struct.pack(">H", (0x8000 if essential else 0) | index)
				else:
					joined += bytes([(0x80 if essential else 0) | index])
		count = sum(1 for item in items if item["props"])
		ipma = full(b"ipma", 1 if wide else 0, 1 if wide else 0, struct.pack(">I", count) + joined)
		iprp = box(b"iprp", box(b"ipco", b"".join(properties)) + ipma)
		links = b""
		for kind, source, targets in references:
			if wide:
				links += box(kind, struct.pack(">IH", source, len(targets)) + b"".join(struct.pack(">I", t) for t in targets))
			else:
				links += box(kind, struct.pack(">HH", source, len(targets)) + b"".join(struct.pack(">H", t) for t in targets))
		iref = full(b"iref", 1 if wide else 0, 0, links) if references else b""
		hdlr = full(b"hdlr", 0, 0, struct.pack(">I4s", 0, b"pict") + bytes(12) + b"\0")
		pitm = full(b"pitm", 1 if wide else 0, 0, struct.pack(">I", primary) if wide else struct.pack(">H", primary))
		inner = hdlr + pitm + iloc + iinf + iprp + iref
		if idat:
			inner += box(b"idat", bytes(idat))
		ftyp = box(b"ftyp", b"heic" + struct.pack(">I", 0) + b"mif1heic")
		return ftyp + full(b"meta", 0, 0, inner), bytes(payload)

	head, payload = assemble(0)
	head, payload = assemble(len(head) + 8)
	open(out, "wb").write(head + box(b"mdat", payload))


if __name__ == "__main__":
	if len(sys.argv) < 3:
		raise SystemExit(__doc__)
	main(sys.argv[1:])

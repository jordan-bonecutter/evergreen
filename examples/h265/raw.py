#!/usr/bin/env python3
"""Writes an HEVC intra picture whose every coding unit holds raw (PCM) samples.

usage: raw.py OUT.hevc [--depth N] [--unfiltered] [--segments KIND...]

The picture is 48 by 32 in coding tree blocks of 16; every other block is split
into four units of 8. --depth gives the bits of a raw sample (8). --unfiltered
sets pcm_loop_filter_disabled_flag. Each KIND after --segments starts a new
slice segment at the next block: `slice` a new slice, `dependent` a dependent
segment of the slice before.

No encoder on this machine writes raw samples or dependent segments, so the
checks of std::video::h265 make them here; ffmpeg decodes the result for the
bytes to compare.
"""
import re
import sys

WIDTH, HEIGHT, SIDE = 48, 32, 16


def table(name):
	text = open(sys.path[0] + "/../../std/video/h264/contexts.evg").read()
	body = re.search(r"const %s: array\(u8, \d+\) = \[(.*?)\];" % name, text, re.S).group(1)
	return [int(word) for word in re.findall(r"\d+", body)]


RANGES = table("RANGES")
FALLS = table("FALLS")


class Writer:
	def __init__(self):
		self.bits = []

	def put(self, value, count):
		for at in range(count - 1, -1, -1):
			self.bits.append(value >> at & 1)

	def ue(self, value):
		value += 1
		self.put(0, value.bit_length() - 1)
		self.put(value, value.bit_length())

	def se(self, value):
		self.ue(2 * value - 1 if value > 0 else -2 * value)

	def align(self, first):
		self.bits.append(first)
		while len(self.bits) % 8:
			self.bits.append(0)

	def bytes(self):
		return bytes(int("".join(map(str, self.bits[at:at + 8])), 2) for at in range(0, len(self.bits), 8))


def unit(kind, body):
	out = bytearray([kind << 1, 1])
	zeros = 0
	for byte in body:
		if zeros >= 2 and byte <= 3:
			out.append(3)
			zeros = 0
		out.append(byte)
		zeros = zeros + 1 if byte == 0 else 0
	return b"\0\0\0\1" + bytes(out)


def profile(w):
	w.put(0, 2)
	w.put(0, 1)
	w.put(1, 5)
	w.put(0x60000000, 32)
	w.put(0b1001, 4)
	w.put(0, 43)
	w.put(0, 1)
	w.put(93, 8)


class Coder:
	def __init__(self, w, qp):
		self.w = w
		self.states = {}
		for name, first in (("split0", 139), ("split1", 141), ("split2", 157), ("part", 184)):
			slope, offset = first >> 4, first & 15
			state = max(1, min(126, ((slope * 5 - 45) * max(0, min(51, qp)) >> 4) + (offset << 3) - 16))
			self.states[name] = [state - 64, 1] if state > 63 else [63 - state, 0]
		self.start()

	def start(self):
		self.low, self.range, self.waiting, self.first = 0, 510, 0, True

	def bit(self, value):
		if self.first:
			self.first = False
		else:
			self.w.bits.append(value)
		self.w.bits.extend([1 - value] * self.waiting)
		self.waiting = 0

	def renorm(self):
		while self.range < 256:
			if self.low < 256:
				self.bit(0)
			elif self.low >= 512:
				self.low -= 512
				self.bit(1)
			else:
				self.low -= 256
				self.waiting += 1
			self.range <<= 1
			self.low <<= 1

	def decision(self, name, value):
		state = self.states[name]
		lps = RANGES[state[0] * 4 + (self.range >> 6 & 3)]
		self.range -= lps
		if value != state[1]:
			self.low += self.range
			self.range = lps
			if state[0] == 0:
				state[1] = 1 - state[1]
			state[0] = FALLS[state[0]]
		else:
			state[0] = min(state[0] + 1, 62)
		self.renorm()

	def terminate(self, value):
		self.range -= 2
		if not value:
			self.renorm()
			return
		self.low += self.range
		self.range = 2
		self.renorm()
		self.bit(self.low >> 9 & 1)
		self.w.put((self.low >> 7 & 3) | 1, 2)
		while len(self.w.bits) % 8:
			self.w.bits.append(0)


def sample(x, y, plane, depth):
	value = (x * 37 + y * 91 + plane * 50 + (x // 5) * (y // 3) * 29 + (x ^ y) * 7) % 256
	return value >> (8 - depth)


def main(words):
	out = words[0]
	depth, unfiltered, kinds = 8, 0, []
	at = 1
	while at < len(words):
		if words[at] == "--depth":
			at += 1
			depth = int(words[at])
		elif words[at] == "--unfiltered":
			unfiltered = 1
		elif words[at] == "--segments":
			kinds = words[at + 1:]
			break
		at += 1
	w = Writer()
	w.put(0, 4)
	w.put(3, 2)
	w.put(0, 6)
	w.put(0, 3)
	w.put(1, 1)
	w.put(0xFFFF, 16)
	profile(w)
	w.put(1, 1)
	w.ue(0), w.ue(0), w.ue(0)
	w.put(0, 6)
	w.ue(0)
	w.put(0, 1)
	w.put(0, 1)
	w.align(1)
	stream = unit(32, w.bytes())
	w = Writer()
	w.put(0, 4)
	w.put(0, 3)
	w.put(1, 1)
	profile(w)
	w.ue(0), w.ue(1), w.ue(WIDTH), w.ue(HEIGHT)
	w.put(0, 1)
	w.ue(0), w.ue(0), w.ue(0)
	w.put(1, 1)
	w.ue(0), w.ue(0), w.ue(0)
	w.ue(0), w.ue(1), w.ue(0), w.ue(2), w.ue(0), w.ue(0)
	w.put(0, 1), w.put(0, 1), w.put(0, 1)
	w.put(1, 1)
	w.put(depth - 1, 4), w.put(depth - 1, 4)
	w.ue(0), w.ue(1)
	w.put(unfiltered, 1)
	w.ue(0)
	w.put(0, 1), w.put(0, 1), w.put(0, 1), w.put(0, 1), w.put(0, 1)
	w.align(1)
	stream += unit(33, w.bytes())
	dependent = 1 if "dependent" in kinds else 0
	w = Writer()
	w.ue(0), w.ue(0)
	w.put(dependent, 1), w.put(0, 1), w.put(0, 3), w.put(0, 1), w.put(0, 1)
	w.ue(0), w.ue(0), w.se(0)
	w.put(0, 1), w.put(0, 1), w.put(0, 1)
	w.se(0), w.se(0)
	w.put(0, 1), w.put(0, 1), w.put(0, 1), w.put(0, 1), w.put(0, 1), w.put(0, 1)
	w.put(1, 1), w.put(0, 1), w.put(0, 1), w.put(0, 1)
	w.ue(0)
	w.put(0, 1), w.put(0, 1)
	w.align(1)
	stream += unit(34, w.bytes())
	columns, rows = WIDTH // SIDE, HEIGHT // SIDE
	depths = {}
	qp = 26 + 12
	starts = {0: "slice"}
	for index, kind in enumerate(kinds):
		starts[index + 1] = kind
	coder = None
	w = None
	slice_first = 0
	for address in range(columns * rows):
		if address in starts:
			kind = starts[address]
			w = Writer()
			w.put(1 if address == 0 else 0, 1)
			w.put(0, 1)
			w.ue(0)
			if address:
				if dependent:
					w.put(1 if kind == "dependent" else 0, 1)
				w.put(address, (columns * rows - 1).bit_length())
			if kind == "slice":
				w.ue(2)
				w.se(12)
				w.put(1, 1)
				slice_first = address
				states = None
			else:
				states = coder.states
			w.align(1)
			coder = Coder(w, qp)
			if states:
				coder.states = states
		left, top = address % columns * SIDE, address // columns * SIDE

		def there(x, y):
			if x < 0 or y < 0:
				return None
			other = y // SIDE * columns + x // SIDE
			if other < slice_first:
				return None
			return depths.get((x // 8, y // 8))

		def raw(x, y, side):
			coder.terminate(1)
			for row in range(side):
				for column in range(side):
					w.put(sample(x + column, y + row, 0, depth), depth)
			for plane in (1, 2):
				for row in range(side // 2):
					for column in range(side // 2):
						w.put(sample(x // 2 + column, y // 2 + row, plane, depth), depth)
			coder.start()

		split = address % 2
		beside, above = there(left - 1, top), there(left, top - 1)
		coder.decision("split%d" % ((beside is not None and beside > 0) + (above is not None and above > 0)), split)
		if split:
			for part in range(4):
				x, y = left + part % 2 * 8, top + part // 2 * 8
				depths[(x // 8, y // 8)] = 1
				coder.decision("part", 1)
				raw(x, y, 8)
		else:
			for part in range(4):
				depths[(left // 8 + part % 2, top // 8 + part // 2)] = 0
			raw(left, top, 16)
		last = address + 1 == columns * rows or address + 1 in starts
		coder.terminate(1 if last else 0)
		if last:
			stream += unit(19, w.bytes())
	open(out, "wb").write(stream)


if __name__ == "__main__":
	if len(sys.argv) < 2:
		raise SystemExit(__doc__)
	main(sys.argv[1:])

#!/usr/bin/env python3
"""Works out the bytes std::heic gives for a picture, from its samples.

usage: expect.py IN.yuv WIDTH HEIGHT OUT.raw [options]

IN.yuv holds planar 4:2:0 samples as ffmpeg writes them (two bytes each, low
first, when deeper than 8 bits), or luma alone with --gray.

  --depth N          bits of a sample (8)
  --matrix N         matrix coefficients (6)
  --narrow           samples use the narrow range
  --gray             there is no chroma
  --deep             16 bit channels, two bytes each, low first, and not 8 bit ones
  --alpha A.yuv      the luma of this file is the alpha
  --do NAME[,NAME]   clap:W:H:X:Y, irot:N and imir:AXIS, in the order to do them

The arithmetic is the one doc/BASICS.md gives, done here with whole numbers of
any size, so it checks the decoder's own.
"""
import sys

KINDS = {1: (2126, 722), 2: (2990, 1140), 5: (2990, 1140), 6: (2990, 1140), 4: (3000, 1100),
	7: (2120, 870), 9: (2627, 593)}


def planes(path, width, height, depth, gray):
	data = open(path, "rb").read()
	size = 2 if depth > 8 else 1

	def plane(at, wide, high):
		if size == 1:
			flat = data[at:at + wide * high]
		else:
			flat = [data[at + 2 * i] | data[at + 2 * i + 1] << 8 for i in range(wide * high)]
		return [flat[row * wide:(row + 1) * wide] for row in range(high)]

	luma = plane(0, width, height)
	if gray:
		return luma, None, None
	wide, high = (width + 1) // 2, (height + 1) // 2
	cb = plane(width * height * size, wide, high)
	cr = plane(width * height * size + wide * high * size, wide, high)
	return luma, cb, cr


def nearest(top, bottom):
	return (top + bottom // 2) // bottom


def between(plane, x, near, far):
	left = x // 2
	right = min(left + x % 2, len(plane[0]) - 1)
	return 3 * plane[near][left] + plane[far][left] + 3 * plane[near][right] + plane[far][right]


def clamped(value, deep=False):
	if deep:
		return max(0, min(65535, value >> 21))
	return max(0, min(255, value >> 22))


def main(words):
	source, width, height, out = words[0], int(words[1]), int(words[2]), words[3]
	depth, matrix, full, gray, alpha, steps, deep = 8, 6, True, False, None, [], False
	at = 4
	while at < len(words):
		word = words[at]
		if word == "--narrow":
			full = False
		elif word == "--gray":
			gray = True
		elif word == "--deep":
			deep = True
		else:
			at += 1
			if word == "--depth":
				depth = int(words[at])
			elif word == "--matrix":
				matrix = int(words[at])
			elif word == "--alpha":
				alpha = words[at]
			elif word == "--do":
				steps = words[at].split(",")
		at += 1
	luma, cb, cr = planes(source, width, height, depth, gray)
	unit = 1 << depth - 8
	span = 256 * unit - 1 if full else 219 * unit
	chroma_span = 8 * (256 * unit - 1 if full else 224 * unit)
	red, blue = KINDS[matrix]
	green = 10000 - red - blue
	scale = 65535 << 21 if deep else 255 << 22
	weight = nearest(scale, span)
	floor = 0 if full else 16 * unit
	middle = 8 * 128 * unit
	red_cr = nearest(2 * scale * (10000 - red), 10000 * chroma_span)
	green_cb = nearest(2 * scale * blue * (10000 - blue), 10000 * green * chroma_span)
	green_cr = nearest(2 * scale * red * (10000 - red), 10000 * green * chroma_span)
	blue_cb = nearest(2 * scale * (10000 - blue), 10000 * chroma_span)
	veil = planes(alpha, width, height, depth, True)[0] if alpha else None
	most = (1 << depth) - 1
	rows = []
	for y in range(height):
		row = []
		if not gray:
			near = y // 2
			far = max(near, 1) - 1 if y % 2 == 0 else min(near + 1, len(cb) - 1)
		for x in range(width):
			base = weight * (luma[y][x] - floor) + (1 << 20 if deep else 1 << 21)
			if gray:
				pixel = [clamped(base, deep)]
			else:
				b = between(cb, x, near, far) - middle
				r = between(cr, x, near, far) - middle
				pixel = [clamped(base + red_cr * r, deep), clamped(base - green_cb * b - green_cr * r, deep),
					clamped(base + blue_cb * b, deep)]
			if veil:
				pixel.append((veil[y][x] * (131070 if deep else 510) + most) // (2 * most))
			row.append(b"".join(v.to_bytes(2, "little") for v in pixel) if deep else bytes(pixel))
		rows.append(row)
	for step in steps:
		parts = step.split(":")
		if parts[0] == "irot":
			for _ in range(int(parts[1]) & 3):
				rows = [[row[x] for row in rows] for x in range(len(rows[0]) - 1, -1, -1)]
		elif parts[0] == "imir":
			if int(parts[1]) & 1:
				rows = [row[::-1] for row in rows]
			else:
				rows = rows[::-1]
		elif parts[0] == "clap":
			w, h, x, y = (int(part) for part in parts[1:])
			left = (2 * x + (len(rows[0]) - w) * 2) // 4
			top = (2 * y + (len(rows) - h) * 2) // 4
			rows = [row[left:left + w] for row in rows[top:top + h]]
	open(out, "wb").write(b"".join(b"".join(row) for row in rows))


if __name__ == "__main__":
	if len(sys.argv) < 5:
		raise SystemExit(__doc__)
	main(sys.argv[1:])

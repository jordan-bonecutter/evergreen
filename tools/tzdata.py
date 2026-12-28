#!/usr/bin/env -S python3 -I
"""Packs the host's IANA zones into std/time/tz/bundled.evg.

Reads only the host's zoneinfo directory and never downloads. The packed bytes
follow Android's tzdata layout: a 12-byte "tzdataVERSION" magic, the index,
data and final offsets as big-endian u32s, then 52-byte index entries (a
zero-padded 40-byte name, the blob's offset from the data start, its length
and an unused word), then the TZif blobs. Identical blobs are stored once and
share an offset. TZDATA_FORM records whether zic wrote the host's files fat
(with 32-bit data) or slim.

The bytes are written as hex lines that the compiler decodes, so a program
holds them only when it calls tzdata().

Usage: python3 -I tools/tzdata.py [zoneinfo-directory]
"""

import os
import struct
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUTPUT = os.path.join(ROOT, "std", "time", "tz", "bundled.evg")
LINE = 92
DECODER = """
ideal fn nibble(digit: Byte) -> Integer {
	if digit >= 'a' { digit - 'a' + 10 } else { digit - '0' }
}

ideal fn line_bytes(text: list(Byte)) -> list(Byte) {
	let bytes: list(Byte) = [];
	for i in 0..text.len() / 2 {
		bytes = bytes ++ [Byte::from(nibble(text[2 * i]) * 16 + nibble(text[2 * i + 1]))];
	}
	bytes
}

ideal fn decoded(lines: list(list(Byte))) -> list(Byte) {
	let bytes: list(Byte) = [];
	for line in 0..lines.len() {
		bytes = bytes ++ line_bytes(lines[line]);
	}
	bytes
}

const TZDATA: list(Byte) = decoded(HEX);

fn tzdata() -> StaticStr {
	let bytes: str = TZDATA;
	StaticStr { data: bytes.data, len: bytes.len }
}
"""


def version(zoneinfo):
    with open(os.path.join(zoneinfo, "tzdata.zi"), encoding="ascii") as source:
        first = source.readline().split()
    if first[:2] != ["#", "version"] or len(first) != 3:
        sys.exit("tzdata.zi does not start with its version")
    return first[2]


def names(zoneinfo):
    found = []
    with open(os.path.join(zoneinfo, "tzdata.zi"), encoding="ascii") as source:
        for line in source:
            fields = line.split()
            if fields[:1] == ["Z"]:
                found.append(fields[1])
            elif fields[:1] == ["L"]:
                found.append(fields[2])
    return sorted(set(found))


def form(blob):
    first = struct.unpack(">6I", blob[20:44])
    return "slim" if blob[4:5] != b"\0" and first[3] == 0 and first[5] <= 1 else "fat"


def packed(zoneinfo):
    tag = ("tzdata" + version(zoneinfo)).encode("ascii")
    if len(tag) > 11:
        sys.exit("the version does not fit the 12-byte magic")
    entries = []
    blobs = bytearray()
    offsets = {}
    forms = set()
    for name in names(zoneinfo):
        encoded = name.encode("ascii")
        if len(encoded) > 40:
            sys.exit(f"{name} is longer than an index entry holds")
        with open(os.path.join(zoneinfo, name), "rb") as source:
            blob = source.read()
        if not blob.startswith(b"TZif"):
            sys.exit(f"{name} is not a TZif file")
        forms.add(form(blob))
        if blob not in offsets:
            offsets[blob] = len(blobs)
            blobs += blob
        entries.append(struct.pack(">40sIII", encoded, offsets[blob], len(blob), 0))
    index_at = 24
    data_at = index_at + 52 * len(entries)
    final_at = data_at + len(blobs)
    header = tag.ljust(12, b"\0") + struct.pack(">III", index_at, data_at, final_at)
    if len(forms) != 1:
        sys.exit("the host's zones mix fat and slim files")
    return header + b"".join(entries) + bytes(blobs), version(zoneinfo), forms.pop(), len(entries), len(offsets)


def evergreen(data, release, made):
    digits = data.hex()
    lines = [
        "use std::str::static_str::StaticStr;",
        "",
        f'const TZDATA_VERSION = "{release}";',
        f'const TZDATA_FORM = "{made}";',
        "",
        "const HEX: list(list(Byte)) = [",
    ]
    lines += [f'\t"{digits[at:at + LINE]}",' for at in range(0, len(digits), LINE)]
    lines.append("];")
    return "\n".join(lines) + "\n" + DECODER


def main():
    zoneinfo = sys.argv[1] if len(sys.argv) > 1 else "/usr/share/zoneinfo"
    data, release, made, count, unique = packed(zoneinfo)
    with open(OUTPUT, "w", encoding="ascii") as target:
        target.write(evergreen(data, release, made))
    print(f"tzdata{release} ({made} zic files): {count} names, {unique} distinct zones, {len(data)} bytes")


main()

#!/usr/bin/env -S python3 -I
"""Writes tests/tz_files/fixtures.evg from the host's zoneinfo directory.

Copies America/New_York, Europe/London, Australia/Lord_Howe, right/UTC (which
holds leap seconds) and Pacific/Apia (which skipped 2011-12-30) as they are,
and builds a version-1-only file from New_York's 32-bit block: the same header
with its version byte cleared, followed by that block and nothing else.
Reads only local files and never downloads.

Usage: python3 -I tools/tz_fixtures.py [zoneinfo-directory]
"""

import os
import struct
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUTPUT = os.path.join(ROOT, "tests", "tz_files", "fixtures.evg")
ZONES = [("NEW_YORK", "America/New_York"), ("LONDON", "Europe/London"), ("LORD_HOWE", "Australia/Lord_Howe"),
         ("RIGHT_UTC", "right/UTC"), ("APIA", "Pacific/Apia")]


def first_version(blob):
    counts = struct.unpack(">6I", blob[20:44])
    universal, standard, leaps, times, types, characters = counts
    size = times * 5 + types * 6 + characters + leaps * 8 + standard + universal
    return blob[:4] + b"\0" + blob[5:44 + size]


def constant(name, data):
    lines = [f"const {name}: list(Byte) = ["]
    line = "\t"
    for byte in data:
        piece = f"{byte},"
        if line != "\t" and 4 + len(line) - 1 + 1 + len(piece) > 100:
            lines.append(line)
            line = "\t"
        line += (" " if line != "\t" else "") + piece
    lines.append(line)
    lines.append("];")
    return "\n".join(lines) + "\n"


def main():
    zoneinfo = sys.argv[1] if len(sys.argv) > 1 else "/usr/share/zoneinfo"
    blobs = []
    for name, zone in ZONES:
        with open(os.path.join(zoneinfo, zone), "rb") as source:
            blobs.append((name, source.read()))
    blobs.append(("NEW_YORK_V1", first_version(blobs[0][1])))
    os.makedirs(os.path.dirname(OUTPUT), exist_ok=True)
    with open(OUTPUT, "w", encoding="ascii") as target:
        target.write("\n".join(constant(name, data) for name, data in blobs))
    for name, data in blobs:
        print(f"{name}: {len(data)} bytes")


main()

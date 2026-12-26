#!/bin/bash
# inputs: examples/rattle/zlib/** compiler/*.evg tool:python3
set -euo pipefail

if [ $# -ne 1 ]; then
    echo "usage: check.sh <compiler>" >&2
    exit 1
fi

compiler=$(realpath "$1")
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

(cd "$here" && "$compiler" compress.evg ${CHECK:+--check} -o "$work/compress" && "$compiler" decompress.evg ${CHECK:+--check} -o "$work/decompress")

python3 - "$work" "$repo" <<'PYTHON'
import glob, random, subprocess, sys, zlib

work, repo = sys.argv[1], sys.argv[2]
random.seed(7)

def run(program, data):
    return subprocess.run([f"{work}/{program}"], input=data, capture_output=True)

def fail(message):
    print(f"zlib FAILED: {message}")
    sys.exit(1)

def strategy(data, which):
    packer = zlib.compressobj(6, zlib.DEFLATED, 15, 8, which)
    return packer.compress(data) + packer.flush()

text = b"".join(open(path, "rb").read() for path in sorted(glob.glob(f"{repo}/compiler/*.evg")))
cases = {
    "empty": b"",
    "one byte": b"x",
    "small text": b"hello, hello, hello world of zlib streams\n",
    "large text": text,
    "random": random.randbytes(1 << 20),
    "repetitive": b"abcabcabd" * 100000 + b"\0" * 300000,
}

for name, data in cases.items():
    streams = {f"level {level}": zlib.compress(data, level) for level in (0, 1, 6, 9)}
    streams["fixed codes"] = strategy(data, zlib.Z_FIXED)
    streams["literals only"] = strategy(data, zlib.Z_HUFFMAN_ONLY)
    for kind, stream in streams.items():
        result = run("decompress", stream)
        if result.returncode != 0 or result.stdout != data:
            fail(f"decompress of {name}, {kind}")
    packed = run("compress", data)
    if packed.returncode != 0 or zlib.decompress(packed.stdout) != data:
        fail(f"compress of {name}")
    if len(packed.stdout) > 6 + len(data) + 5 * (len(data) // 65535 + 1):
        fail(f"compress of {name} is longer than stored blocks")
    back = run("decompress", packed.stdout)
    if back.returncode != 0 or back.stdout != data:
        fail(f"round trip of {name}")

def corrupted(stream, turn):
    broken = bytearray(stream)
    kind = turn % 4
    if kind == 0:
        broken[random.randrange(min(len(broken), 300))] ^= 1 << random.randrange(8)
    elif kind == 1:
        broken = broken[:random.randrange(len(broken))]
    elif kind == 2:
        broken[random.randrange(len(broken))] = random.randrange(256)
    else:
        broken.append(random.randrange(256))
    return bytes(broken)

def decodes(stream):
    unpacker = zlib.decompressobj()
    try:
        data = unpacker.decompress(stream)
    except zlib.error:
        return None
    return data if unpacker.eof and not unpacker.unused_data else None

sources = [zlib.compress(cases["small text"], 6), zlib.compress(text[:20000], 9), zlib.compress(text[:3000], 1),
           zlib.compress(cases["random"][:500], 0), run("compress", text[:50000]).stdout]
rejected = 0
for turn in range(400):
    stream = corrupted(sources[turn % len(sources)], turn)
    wanted = decodes(stream)
    result = run("decompress", stream)
    if wanted is None:
        rejected += 1
        if result.returncode != 2 or result.stdout or b"invalid" not in result.stderr:
            fail(f"corrupt stream {turn} gave status {result.returncode}: {result.stderr[:80]!r}")
    elif result.returncode != 0 or result.stdout != wanted:
        fail(f"changed but valid stream {turn}")
if rejected < 300:
    fail("too few corrupt streams")

print("zlib ok")
PYTHON

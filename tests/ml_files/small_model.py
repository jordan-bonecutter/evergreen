"""Writes small.onnx, the model tests/ml_model.evg compiles, and prints what it must give.

Run as `python3 -I tests/ml_files/small_model.py tests/ml_files/small.onnx`. It needs only the
standard library: the protobuf is written by hand, and the reference is computed here in plain
Python, so the expected numbers in the test do not come from the code under test.
"""
import math
import struct
import sys


def varint(n):
    out = bytearray()
    while True:
        low = n & 0x7F
        n >>= 7
        if n:
            out.append(low | 0x80)
        else:
            out.append(low)
            return bytes(out)


def key(number, wire):
    return varint(number << 3 | wire)


def text(number, data):
    data = data.encode() if isinstance(data, str) else data
    return key(number, 2) + varint(len(data)) + data


def whole(number, value):
    return key(number, 0) + varint(value & (2**64 - 1))


def floats(name, dims, values):
    body = b"".join(whole(1, d) for d in dims) + whole(2, 1) + text(8, name)
    return text(5, body + text(9, struct.pack("<%df" % len(values), *values)))


def wholes(name, values):
    body = whole(1, len(values)) + whole(2, 7) + text(8, name)
    return text(5, body + text(9, struct.pack("<%dq" % len(values), *values)))


def node(kind, inputs, outputs, **attributes):
    body = b"".join(text(1, i) for i in inputs) + b"".join(text(2, o) for o in outputs) + text(4, kind)
    for name, value in attributes.items():
        if isinstance(value, list):
            body += text(5, text(1, name) + b"".join(whole(8, v) for v in value) + whole(20, 7))
        else:
            body += text(5, text(1, name) + whole(3, value) + whole(20, 2))
    return text(1, body)


def value(number, name, dims):
    shape = b"".join(text(1, whole(1, d)) for d in dims)
    return text(number, text(1, name) + text(2, text(1, whole(1, 1) + text(2, shape))))


W = [((i * 7 + j * 3) % 11 - 5) / 4 for i in range(4) for j in range(6)]
BIAS = [0.5, -0.25, 0.125, 1.0]
B = [((i * 5 + j) % 7 - 3) / 2 for i in range(2) for j in range(3)]
SHIFT = [0.75, -1.5]

graph = b"".join([
    node("Gemm", ["x", "w", "bias"], ["h"], transB=1),
    node("Relu", ["h"], ["r"]),
    node("Reshape", ["r", "two_by_two"], ["m"]),
    node("Transpose", ["m"], ["t"], perm=[1, 0]),
    node("Concat", ["m", "t"], ["c"], axis=1),
    node("Slice", ["c", "from", "to", "along"], ["s"]),
    node("MatMul", ["s", "b"], ["mm"]),
    node("Sigmoid", ["mm"], ["sg"]),
    node("ReduceSum", ["sg", "along"], ["rs"], keepdims=0),
    node("Mul", ["rs", "double"], ["d"]),
    node("Add", ["d", "shift"], ["y"]),
    text(2, "small"),
    floats("w", [4, 6], W),
    floats("bias", [4], BIAS),
    floats("b", [2, 3], B),
    floats("double", [], [2.0]),
    floats("shift", [2], SHIFT),
    wholes("two_by_two", [2, 2]),
    wholes("from", [1]),
    wholes("to", [3]),
    wholes("along", [1]),
    value(11, "x", [1, 6]),
    value(12, "y", [2]),
])
model = whole(1, 8) + text(7, graph) + text(8, whole(2, 17))
open(sys.argv[1], "wb").write(model)

single = lambda v: struct.unpack("<f", struct.pack("<f", v))[0]
x = [1.0, -2.0, 0.5, 3.0, -1.5, 0.25]
h = [single(BIAS[i] + sum(W[6 * i + j] * x[j] for j in range(6))) for i in range(4)]
r = [max(v, 0.0) for v in h]
m = [[r[0], r[1]], [r[2], r[3]]]
t = [[m[0][0], m[1][0]], [m[0][1], m[1][1]]]
c = [m[i] + t[i] for i in range(2)]
s = [row[1:3] for row in c]
mm = [[sum(s[i][k] * B[3 * k + j] for k in range(2)) for j in range(3)] for i in range(2)]
sg = [[1 / (1 + math.exp(-v)) for v in row] for row in mm]
y = [2.0 * sum(row) + SHIFT[i] for i, row in enumerate(sg)]
print(x, y)

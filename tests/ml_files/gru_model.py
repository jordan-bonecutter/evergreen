"""Writes a model of one GRU whose second activation is the name given, for the reject test
tests/reject/ml_gru_activation.evg, which names one `std::ml` does not build.

Run as `python3 -I tests/ml_files/gru_model.py Elu tests/reject/ml_files/gru_elu.onnx`. It needs
only the standard library.
"""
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
    return key(number, 0) + varint(value)


def floats(name, dims, values):
    body = b"".join(whole(1, d) for d in dims) + whole(2, 1) + text(8, name)
    return text(5, body + text(9, struct.pack("<%df" % len(values), *values)))


def value(number, name, dims):
    shape = b"".join(text(1, whole(1, d)) for d in dims)
    return text(number, text(1, name) + text(2, text(1, whole(1, 1) + text(2, shape))))


gru = (
    text(1, "x") + text(1, "w") + text(1, "r") + text(2, "y") + text(4, "GRU")
    + text(5, text(1, "hidden_size") + whole(3, 2) + whole(20, 2))
    + text(5, text(1, "linear_before_reset") + whole(3, 1) + whole(20, 2))
    + text(5, text(1, "activations") + text(9, "Sigmoid") + text(9, sys.argv[1]) + whole(20, 8))
)
graph = b"".join([
    text(1, gru),
    text(2, "gru"),
    floats("w", [1, 6, 2], [0.25] * 12),
    floats("r", [1, 6, 2], [0.5] * 12),
    value(11, "x", [3, 1, 2]),
    value(12, "y", [3, 1, 1, 2]),
])
open(sys.argv[2], "wb").write(whole(1, 8) + text(7, graph) + text(8, whole(2, 17)))

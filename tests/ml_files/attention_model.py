"""Writes attention.onnx, the model tests/ml_transformer.evg compiles, and prints what it must
give; with a second path, also writes a model whose `Softmax` is along an axis that is not the
last, for tests/reject.

Run as `python3 -I tests/ml_files/attention_model.py tests/ml_files/attention.onnx
tests/reject/ml_files/softmax_axis.onnx`. It needs only the standard library: the protobuf is
written by hand, and the reference is computed here in plain Python over lists, so the expected
numbers in the test do not come from the code under test. The model is a speech encoder in
small: a signal of any length through two convolutions along it, the first normalized as one
instance, a `Gelu` written with `Erf`, a layer normalization written with means, places counted
from the shape and turned into angles, queries turned by them, and one head of attention.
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


def scalar(name, value):
    return text(5, whole(2, 7) + text(8, name) + text(9, struct.pack("<q", value)))


def value(number, name, dims):
    shape = b"".join(text(1, text(2, d) if isinstance(d, str) else whole(1, d)) for d in dims)
    return text(number, text(1, name) + text(2, text(1, whole(1, 1) + text(2, shape))))


def floating(kind, inputs, outputs, name, bits):
    body = b"".join(text(1, i) for i in inputs) + b"".join(text(2, o) for o in outputs) + text(4, kind)
    return text(1, body + text(5, text(1, name) + key(2, 5) + struct.pack("<f", bits) + whole(20, 1)))


FRAMES = 20
K1 = [((i * 5 + j * 3) % 13 - 6) / 8 for i in range(4) for j in range(5)]
K2 = [((i * 7 + j * 5 + t * 3) % 11 - 5) / 8 for i in range(4) for j in range(4) for t in range(2)]
B2 = [0.25, -0.5, 0.125, 0.0]
GAIN = [1.5, -0.5, 0.75, 2.0]
LIFT = [0.1, 0.2, -0.3, 0.0]
SCALE = [1.0, 0.5, -1.5, 2.0]
WQ = [((i * 3 + j * 7) % 9 - 4) / 4 for i in range(4) for j in range(4)]
WK = [((i * 5 + j * 2) % 7 - 3) / 4 for i in range(4) for j in range(4)]
RATES = [1.0, 0.25]
FAR = 9223372036854775807


def graph(softmax_axis):
    return b"".join([
        node("Unsqueeze", ["x", "one"], ["u"]),
        node("Conv", ["u", "k1"], ["c1"], strides=[3], kernel_shape=[5]),
        node("Tanh", ["c1"], ["t"]),
        node("Reshape", ["t", "flat"], ["r"]),
        node("Shape", ["t"], ["t_shape"]),
        floating("InstanceNormalization", ["r", "unit", "nothing"], ["n"], "epsilon", 1e-5),
        node("Reshape", ["n", "t_shape"], ["b"]),
        node("Mul", ["b", "gain"], ["bg"]),
        node("Add", ["bg", "lift"], ["g"]),
        node("Conv", ["g", "k2", "b2"], ["c2"], strides=[1], kernel_shape=[2]),
        node("Div", ["c2", "root_two"], ["c2d"]),
        node("Erf", ["c2d"], ["c2e"]),
        node("Add", ["c2e", "unit_scalar"], ["c2a"]),
        node("Mul", ["c2", "c2a"], ["c2m"]),
        node("Mul", ["c2m", "half"], ["e"]),
        node("Transpose", ["e"], ["h"], perm=[0, 2, 1]),
        node("ReduceMean", ["h"], ["mean"], axes=[-1]),
        node("Sub", ["h", "mean"], ["away"]),
        node("Pow", ["away", "two"], ["square"]),
        node("ReduceMean", ["square"], ["spread"], axes=[-1]),
        node("Add", ["spread", "epsilon"], ["spread_e"]),
        node("Sqrt", ["spread_e"], ["root"]),
        node("Div", ["away", "root"], ["normal"]),
        node("Mul", ["normal", "scale"], ["ln"]),
        node("Shape", ["h"], ["h_shape"]),
        node("Gather", ["h_shape", "one_scalar"], ["rows"], axis=0),
        node("Range", ["zero_scalar", "rows", "one_scalar"], ["places"]),
        node("Unsqueeze", ["places", "first_two"], ["places_3"]),
        node("Cast", ["places_3"], ["places_f"], to=1),
        node("MatMul", ["rates", "places_f"], ["angles_t"]),
        node("Transpose", ["angles_t"], ["angles"], perm=[0, 2, 1]),
        node("Unsqueeze", ["angles", "last"], ["angles_4"]),
        node("Concat", ["angles_4", "angles_4"], ["angles_pairs"], axis=-1),
        node("Reshape", ["angles_pairs", "by_four"], ["angles_row"]),
        node("Cos", ["angles_row"], ["cos"]),
        node("Sin", ["angles_row"], ["sin"]),
        node("MatMul", ["ln", "wq"], ["q"]),
        node("MatMul", ["ln", "wk"], ["k"]),
        node("Slice", ["q", "zero", "far", "two_axis", "two_step"], ["q_even"]),
        node("Slice", ["q", "one", "far", "two_axis", "two_step"], ["q_odd"]),
        node("Neg", ["q_odd"], ["q_odd_neg"]),
        node("Unsqueeze", ["q_odd_neg", "last"], ["q_a"]),
        node("Unsqueeze", ["q_even", "last"], ["q_b"]),
        node("Concat", ["q_a", "q_b"], ["q_pairs"], axis=-1),
        node("Shape", ["q_pairs"], ["q_pairs_shape"]),
        node("Slice", ["q_pairs_shape", "zero", "minus_two", "zero"], ["q_lead"]),
        node("Concat", ["q_lead", "last"], ["q_shape"], axis=0),
        node("Reshape", ["q_pairs", "q_shape"], ["q_turned"]),
        node("Mul", ["q", "cos"], ["q_cos"]),
        node("Mul", ["q_turned", "sin"], ["q_sin"]),
        node("Add", ["q_cos", "q_sin"], ["q_rotary"]),
        node("Transpose", ["k"], ["k_t"], perm=[0, 2, 1]),
        node("MatMul", ["q_rotary", "k_t"], ["scores"]),
        node("Softmax", ["scores"], ["weights"], axis=softmax_axis),
        node("MatMul", ["weights", "ln"], ["mixed"]),
        node("Add", ["h", "mixed"], ["y"]),
        text(2, "attention"),
        floats("k1", [4, 1, 5], K1),
        floats("k2", [4, 4, 2], K2),
        floats("b2", [4], B2),
        floats("gain", [4, 1], GAIN),
        floats("lift", [4, 1], LIFT),
        floats("scale", [4], SCALE),
        floats("wq", [4, 4], WQ),
        floats("wk", [4, 4], WK),
        floats("rates", [1, 2, 1], RATES),
        floats("unit", [1], [1.0]),
        floats("nothing", [1], [0.0]),
        floats("root_two", [], [math.sqrt(2.0)]),
        floats("unit_scalar", [], [1.0]),
        floats("half", [], [0.5]),
        floats("two", [], [2.0]),
        floats("epsilon", [], [1e-5]),
        wholes("one", [1]),
        wholes("zero", [0]),
        wholes("last", [-1]),
        wholes("far", [FAR]),
        wholes("two_axis", [2]),
        wholes("two_step", [2]),
        wholes("minus_two", [-2]),
        wholes("first_two", [0, 1]),
        wholes("flat", [0, 1, -1]),
        wholes("by_four", [1, -1, 4]),
        scalar("one_scalar", 1),
        scalar("zero_scalar", 0),
        value(11, "x", [1, "frames"]),
        value(12, "y", [1, "rows", 4]),
    ])


def model(softmax_axis):
    return whole(1, 8) + text(7, graph(softmax_axis)) + text(8, whole(2, 17))


def reference(x):
    """What the model gives for the signal `x`, each step written out over lists."""
    c1 = [[sum(K1[5 * m + t] * x[3 * p + t] for t in range(5)) for p in range((len(x) - 5) // 3 + 1)] for m in range(4)]
    t = [[math.tanh(v) for v in row] for row in c1]
    every = [v for row in t for v in row]
    mean = sum(every) / len(every)
    spread = math.sqrt(sum((v - mean) ** 2 for v in every) / len(every) + 1e-5)
    g = [[(v - mean) / spread * GAIN[m] + LIFT[m] for v in row] for m, row in enumerate(t)]
    places = len(g[0]) - 1
    c2 = [[B2[m] + sum(K2[(m * 4 + c) * 2 + tap] * g[c][p + tap] for c in range(4) for tap in range(2)) for p in range(places)] for m in range(4)]
    e = [[0.5 * v * (1.0 + math.erf(v / math.sqrt(2.0))) for v in row] for row in c2]
    h = [[e[m][p] for m in range(4)] for p in range(places)]
    ln = []
    for row in h:
        middle = sum(row) / 4
        wide = math.sqrt(sum((v - middle) ** 2 for v in row) / 4 + 1e-5)
        ln.append([(v - middle) / wide * SCALE[i] for i, v in enumerate(row)])
    q = [[sum(row[i] * WQ[4 * i + j] for i in range(4)) for j in range(4)] for row in ln]
    k = [[sum(row[i] * WK[4 * i + j] for i in range(4)) for j in range(4)] for row in ln]
    turned = []
    for p, row in enumerate(q):
        angles = [p * RATES[0], p * RATES[0], p * RATES[1], p * RATES[1]]
        swapped = [-row[1], row[0], -row[3], row[2]]
        turned.append([row[i] * math.cos(angles[i]) + swapped[i] * math.sin(angles[i]) for i in range(4)])
    y = []
    for p, row in enumerate(turned):
        scores = [sum(row[i] * other[i] for i in range(4)) for other in k]
        most = max(scores)
        powers = [math.exp(s - most) for s in scores]
        weights = [v / sum(powers) for v in powers]
        y.append([h[p][i] + sum(weights[o] * ln[o][i] for o in range(places)) for i in range(4)])
    return y


if __name__ == "__main__":
    open(sys.argv[1], "wb").write(model(-1))
    if len(sys.argv) > 2:
        open(sys.argv[2], "wb").write(model(1))
    x = [math.sin(0.7 * i) + 0.1 * (i % 3) for i in range(FRAMES)]
    print(" ".join("%.9g" % v for v in x))
    for row in reference(x):
        print(" ".join("%.9g" % v for v in row))

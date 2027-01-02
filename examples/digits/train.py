"""Trains the digit model of this example and writes it as digits.onnx.

Run as `python3 -I examples/digits/train.py examples/digits/digits.onnx`. It needs numpy and
nothing else, and downloads nothing: the digits it learns from are drawn here. Each digit has a
few ways of being written, as lines through points in a unit square; a sample is one of them
with its points shaken, turned, leaned and squeezed, then drawn with a round brush into 28 by 28
numbers the way examples/digits/digits.evg draws what the pointer wrote: scaled so the longer
side of what was written is 20, and centered. The model is two convolutions and two dense layers,
trained with Adam, and the file is written by hand as protobuf.
"""
import math
import struct
import sys

import numpy as np

SIDE = 28
BOX = 20.0
BRUSH = 1.2


def arc(cx, cy, rx, ry, start, end, count=14):
    return [
        (cx + rx * math.cos(math.radians(a)), cy + ry * math.sin(math.radians(a)))
        for a in np.linspace(start, end, count)
    ]


WAYS = {
    0: [[arc(0.5, 0.5, 0.36, 0.5, -90, 270, 20)], [arc(0.5, 0.5, 0.45, 0.5, -100, 250, 20)]],
    1: [
        [[(0.5, 0.0), (0.5, 1.0)]],
        [[(0.25, 0.3), (0.55, 0.0), (0.55, 1.0)]],
        [[(0.25, 0.3), (0.55, 0.0), (0.55, 1.0)], [(0.25, 1.0), (0.85, 1.0)]],
    ],
    2: [
        [arc(0.5, 0.28, 0.36, 0.28, -170, 40, 10) + [(0.1, 1.0), (0.9, 1.0)]],
        [arc(0.5, 0.28, 0.36, 0.28, -170, 50, 10) + [(0.3, 0.8), (0.1, 1.0), (0.45, 0.9), (0.9, 1.0)]],
    ],
    3: [
        [arc(0.45, 0.25, 0.38, 0.25, -150, 90, 10) + arc(0.45, 0.75, 0.42, 0.25, -90, 150, 10)],
        [[(0.15, 0.0), (0.8, 0.0), (0.45, 0.42)] + arc(0.45, 0.72, 0.42, 0.29, -90, 150, 10)],
    ],
    4: [
        [[(0.7, 1.0), (0.7, 0.0), (0.1, 0.65), (0.95, 0.65)]],
        [[(0.2, 0.0), (0.2, 0.55), (0.9, 0.55)], [(0.7, 0.0), (0.7, 1.0)]],
    ],
    5: [
        [[(0.85, 0.0), (0.22, 0.0), (0.2, 0.45)] + arc(0.45, 0.7, 0.42, 0.3, -125, 150, 12)],
        [[(0.2, 0.0), (0.2, 0.45)] + arc(0.45, 0.7, 0.42, 0.3, -125, 150, 12), [(0.2, 0.0), (0.85, 0.0)]],
    ],
    6: [
        [[(0.72, 0.0), (0.4, 0.25), (0.22, 0.55)] + arc(0.52, 0.72, 0.32, 0.28, 180, -180, 16)],
        [arc(0.62, 0.35, 0.45, 0.35, -80, -180, 8) + arc(0.5, 0.72, 0.33, 0.28, 180, -180, 16)],
    ],
    7: [
        [[(0.1, 0.0), (0.9, 0.0), (0.35, 1.0)]],
        [[(0.1, 0.0), (0.9, 0.0), (0.35, 1.0)], [(0.3, 0.5), (0.8, 0.5)]],
        [[(0.1, 0.12), (0.12, 0.0), (0.9, 0.0), (0.45, 1.0)]],
    ],
    8: [
        [arc(0.5, 0.25, 0.3, 0.25, 90, 450, 14) + arc(0.5, 0.75, 0.36, 0.25, 270, -90, 14)],
        [arc(0.5, 0.25, 0.3, 0.25, 0, -270, 12) + arc(0.5, 0.75, 0.36, 0.25, -90, 270, 14) + [(0.8, 0.25)]],
    ],
    9: [
        [arc(0.5, 0.28, 0.32, 0.28, 0, -360, 16) + [(0.82, 0.28), (0.72, 1.0)]],
        [arc(0.5, 0.28, 0.32, 0.28, 0, -360, 16) + [(0.82, 0.28)] + arc(0.42, 0.62, 0.4, 0.38, 0, 110, 8)],
    ],
}


def placed(strokes):
    """The strokes scaled so their longer side is BOX and centered in the picture."""
    points = np.concatenate(strokes)
    low, high = points.min(0), points.max(0)
    scale = BOX / max(float((high - low).max()), 1e-6)
    middle = (low + high) / 2
    return [(s - middle) * scale + SIDE / 2 for s in strokes]


GRID_Y, GRID_X = np.mgrid[0:SIDE, 0:SIDE].astype(np.float32) + 0.5


def drawn(strokes, brush):
    """Ink from 0 to 1 at each cell: how far inside the brush the cell's center is."""
    picture = np.zeros((SIDE, SIDE), np.float32)
    for stroke in strokes:
        for a, b in zip(stroke[:-1], stroke[1:]):
            along = b - a
            length = float(along @ along)
            t = 0.0 if length == 0 else np.clip(((GRID_X - a[0]) * along[0] + (GRID_Y - a[1]) * along[1]) / length, 0, 1)
            distance = np.hypot(GRID_X - a[0] - t * along[0], GRID_Y - a[1] - t * along[1])
            picture = np.maximum(picture, np.clip(brush + 0.5 - distance, 0, 1))
    return picture


def sample(rng, digit):
    ways = WAYS[digit]
    strokes = [np.array(s, np.float32) for s in ways[rng.integers(len(ways))]]
    turn = math.radians(rng.normal(0, 7))
    lean = rng.normal(0, 0.15)
    squeeze = rng.uniform(0.55, 1.15)
    across = np.array([[math.cos(turn), -math.sin(turn)], [math.sin(turn), math.cos(turn)]]) @ np.array([[squeeze, lean], [0, 1]])
    bend = rng.normal(0, 0.06, (2, 2))
    out = []
    for s in strokes:
        s = s + rng.normal(0, 0.025, s.shape) + np.sin(s[:, ::-1] * 3.0) * bend[0] + np.cos(s[:, ::-1] * 2.0) * bend[1]
        out.append((s @ across.T).astype(np.float32))
    out = placed(out)
    grow = rng.uniform(0.8, 1.05)
    shift = rng.normal(0, 0.8, 2)
    out = [(s - SIDE / 2) * grow + SIDE / 2 + shift for s in out]
    return drawn(out, rng.uniform(0.7, 1.8))


def windows(x, size, stride, pad):
    x = np.pad(x, ((0, 0), (0, 0), (pad, pad), (pad, pad)))
    w = np.lib.stride_tricks.sliding_window_view(x, (size, size), axis=(2, 3))
    return w[:, :, ::stride, ::stride]


class Conv:
    def __init__(self, rng, maps, channels, size, stride, pad):
        self.w = (rng.normal(0, math.sqrt(2 / (channels * size * size)), (maps, channels, size, size))).astype(np.float32)
        self.b = np.zeros(maps, np.float32)
        self.size, self.stride, self.pad = size, stride, pad

    def forward(self, x):
        self.x = x
        self.cols = windows(x, self.size, self.stride, self.pad)
        return np.einsum("nchwij,mcij->nmhw", self.cols, self.w, optimize=True) + self.b[None, :, None, None]

    def backward(self, g):
        self.gw = np.einsum("nchwij,nmhw->mcij", self.cols, g, optimize=True)
        self.gb = g.sum((0, 2, 3))
        n, c, h, w = self.x.shape
        back = np.zeros((n, c, h + 2 * self.pad, w + 2 * self.pad), np.float32)
        for i in range(self.size):
            for j in range(self.size):
                back[:, :, i : i + self.stride * g.shape[2] : self.stride, j : j + self.stride * g.shape[3] : self.stride] += np.einsum(
                    "nmhw,mc->nchw", g, self.w[:, :, i, j], optimize=True
                )
        return back[:, :, self.pad : self.pad + h, self.pad : self.pad + w]


class Dense:
    def __init__(self, rng, outputs, inputs):
        self.w = rng.normal(0, math.sqrt(2 / inputs), (outputs, inputs)).astype(np.float32)
        self.b = np.zeros(outputs, np.float32)

    def forward(self, x):
        self.x = x
        return x @ self.w.T + self.b

    def backward(self, g):
        self.gw = g.T @ self.x
        self.gb = g.sum(0)
        return g @ self.w


def scores(layers, x, masks=None):
    first, second, third, last = layers
    a = first.forward(x)
    m1 = a > 0
    b = second.forward(a * m1)
    m2 = b > 0
    c = third.forward((b * m2).reshape(len(x), -1))
    m3 = c > 0
    if masks is not None:
        masks[:] = [m1, m2, m3, b.shape]
    return last.forward(c * m3)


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


def floats(name, array):
    body = b"".join(whole(1, d) for d in array.shape) + whole(2, 1) + text(8, name)
    return text(5, body + text(9, array.astype("<f4").tobytes()))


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


def written(layers):
    first, second, third, last = layers
    graph = b"".join([
        node("Conv", ["picture", "w1", "b1"], ["c1"], kernel_shape=[5, 5], strides=[2, 2], pads=[2, 2, 2, 2]),
        node("Relu", ["c1"], ["r1"]),
        node("Conv", ["r1", "w2", "b2"], ["c2"], kernel_shape=[3, 3], strides=[2, 2], pads=[1, 1, 1, 1]),
        node("Relu", ["c2"], ["r2"]),
        node("Flatten", ["r2"], ["flat"], axis=1),
        node("Gemm", ["flat", "w3", "b3"], ["d3"], transB=1),
        node("Relu", ["d3"], ["r3"]),
        node("Gemm", ["r3", "w4", "b4"], ["scores"], transB=1),
        text(2, "digits"),
        floats("w1", first.w), floats("b1", first.b),
        floats("w2", second.w), floats("b2", second.b),
        floats("w3", third.w), floats("b3", third.b),
        floats("w4", last.w), floats("b4", last.b),
        value(11, "picture", [1, 1, SIDE, SIDE]),
        value(12, "scores", [1, 10]),
    ])
    return whole(1, 8) + text(7, graph) + text(8, whole(2, 17))


def main():
    rng = np.random.default_rng(20270101)
    count, held = 30000, 3000
    labels = rng.integers(0, 10, count + held)
    pictures = np.stack([sample(rng, int(d)) for d in labels])[:, None]
    layers = [Conv(rng, 8, 1, 5, 2, 2), Conv(rng, 16, 8, 3, 2, 1), Dense(rng, 32, 16 * 7 * 7), Dense(rng, 10, 32)]
    moments = [[np.zeros_like(p) for p in (l.w, l.b, l.w, l.b)] for l in layers]
    step = 0
    for epoch in range(6):
        order = rng.permutation(count)
        rate = 0.002 * (0.6 ** epoch)
        for at in range(0, count, 64):
            pick = order[at : at + 64]
            masks = []
            out = scores(layers, pictures[pick], masks)
            out = out - out.max(1, keepdims=True)
            p = np.exp(out)
            p /= p.sum(1, keepdims=True)
            p[np.arange(len(pick)), labels[pick]] -= 1
            g = layers[3].backward(p / len(pick))
            g = layers[2].backward(g * masks[2]).reshape(masks[3])
            g = layers[1].backward(g * masks[1])
            layers[0].backward(g * masks[0])
            step += 1
            for layer, (mw, mb, vw, vb) in zip(layers, moments):
                for name, grad, m, v in (("w", layer.gw, mw, vw), ("b", layer.gb, mb, vb)):
                    m *= 0.9
                    m += 0.1 * grad
                    v *= 0.999
                    v += 0.001 * grad * grad
                    setattr(layer, name, getattr(layer, name) - rate * (m / (1 - 0.9**step)) / (np.sqrt(v / (1 - 0.999**step)) + 1e-8))
        right = (scores(layers, pictures[count:]).argmax(1) == labels[count:]).mean()
        print("epoch", epoch, "right on", held, "drawn digits kept aside:", right)
    open(sys.argv[1], "wb").write(written(layers))


if __name__ == "__main__":
    main()

# Day 11: Reactor

## Input

One device per line: its name, a colon, and the space-separated names of the
devices its outputs lead to, e.g. `bbb: ddd eee`. Names are three lowercase
letters. A device that only receives data (such as `out`) has no line of its
own.

Real input: 576 lines, 1 to about 20 outputs per device. The connections are
directed and contain no cycles.

## Part 1

Count the distinct paths from the device `you` to the device `out`, following
outputs only.

## Part 2

Count the distinct paths from the device `svr` to `out` that pass through
both `dac` and `fft`, in either order.

Edge cases:

- Paths are counted, not enumerated: part 2 is about 3.6e14 for the real
  input (64 bits needed).
- Two paths are different if they differ in any device.
- The example for part 1 has no `svr` and the example for part 2 has no
  `you`; a start device that does not exist has 0 paths.

## Examples

`example.txt` (part 1):

```
aaa: you hhh
you: bbb ccc
bbb: ddd eee
ccc: ddd eee fff
ddd: ggg
eee: out
fff: out
ggg: out
hhh: ccc fff iii
iii: out
```

- Part 1: `5`.
- Part 2: `0` (there is no `svr`).

`example2.txt` (part 2), with answers in `example2.answers`:

```
svr: aaa bbb
aaa: fft
fft: ccc
bbb: tty
tty: ccc
ccc: ddd eee
ddd: hub
hub: fff
eee: dac
dac: fff
fff: ggg hhh
ggg: out
hhh: out
```

- Part 1: `0` (there is no `you`).
- Part 2: `2` (of the 8 paths from `svr` to `out`, two visit both).

## Reference approach

`paths(a, b)`, the number of paths from `a` to `b`, is 1 if `a = b` and
otherwise the sum of `paths(n, b)` over the outputs `n` of `a`, memoised per
device with a hash map. Part 1 is `paths(you, out)`. Part 2 is
`paths(svr, dac) * paths(dac, fft) * paths(fft, out) +
paths(svr, fft) * paths(fft, dac) * paths(dac, out)`; without cycles at most
one of the two terms is nonzero.

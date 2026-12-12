# Day 8: Playground

## Input

One junction box per line as `X,Y,Z`: three non-negative decimal integers.

Real input: 1,000 boxes, coordinates below 100,000.

## Rules

At first every box is a circuit of its own. Consider all pairs of boxes in
order of increasing straight-line distance. Connecting a pair joins the
circuits of its two boxes; if they already are in the same circuit, nothing
changes, but the pair still counts as a connection made.

## Part 1

Make the 1,000 shortest connections (the 10 shortest for the 20-box
example). Multiply the sizes of the three largest circuits.

## Part 2

Keep connecting in the same order until all boxes form a single circuit.
Multiply the X coordinates of the two boxes of the connection that completed
it.

Edge cases:

- The number of connections in part 1 is not in the input; it is 1,000 for
  the real input and 10 for the example. The reference solutions use 10
  exactly when the input has 20 boxes.
- Pairs that join nothing count toward the 1,000.
- Circuits of a single box count as circuits of size 1.
- Squared distances reach 3e10 and need 64 bits; comparing them needs no
  square root. Distances between pairs are assumed distinct; the reference
  solutions break ties by the boxes' positions in the input.

## Example

```
162,817,812
57,618,57
906,360,560
592,479,940
352,342,300
466,668,158
542,29,236
431,825,988
739,650,466
52,470,668
216,146,977
819,987,18
117,168,530
805,96,715
346,949,466
970,615,88
941,993,340
862,61,35
984,92,344
425,690,689
```

- Part 1: `40`. After the 10 shortest connections the circuits have sizes 5,
  4, 2, 2 and seven times 1; 5 \* 4 \* 2 = 40.
- Part 2: `25272`. The last connection needed is between `216,146,977` and
  `117,168,530`; 216 \* 117 = 25272.

## Reference approach

Kruskal's algorithm: list all n(n-1)/2 pairs (499,500) with their squared
distance, sort them, and join them through a union-find that tracks the size
of every set and the number of sets.

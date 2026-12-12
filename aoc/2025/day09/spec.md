# Day 9: Movie Theater

## Input

One red tile per line as `X,Y`: two non-negative decimal integers, the
column and the row of a tile on a large square grid.

Real input: 496 tiles, coordinates below 100,000.

## Part 1

Choose two red tiles as opposite corners of an axis-aligned rectangle of
tiles. Its area counts the tiles it covers, both corners included:
`(|x1 - x2| + 1) * (|y1 - y2| + 1)`. Find the largest area.

## Part 2

The red tiles, in input order, are the corners of a closed loop: each tile is
joined to the next one, and the last one to the first, by a straight line of
green tiles. Consecutive tiles always share a row or a column. All tiles
enclosed by the loop are green too.

Find the largest rectangle, again with two red tiles as opposite corners,
that consists only of red and green tiles, that is, lies entirely on or
inside the loop.

Edge cases:

- A rectangle may be a single row or column of tiles (the corners share a
  coordinate).
- Areas reach about 4.7e9 and need 64 bits.
- The loop is not convex, so it is not enough for all four corners of the
  rectangle to be on or inside it. The real input is roughly a circle with a
  long thin slot cut into it.
- The loop is assumed not to cross or touch itself.

## Example

```
7,1
11,1
11,7
9,7
9,5
2,5
2,3
7,3
```

- Part 1: `50` (corners `2,5` and `11,1`).
- Part 2: `24` (corners `9,5` and `2,3`).

## Reference approach

All pairs of red tiles are tried (about 123,000). For part 2 the floor is
compressed to a grid of at most about 500 x 500 cells: on each axis every
coordinate in use is a strip of its own, and so is each gap between two of
them and the space beyond the first and the last. The loop is drawn onto that
grid, the outside is flood-filled from a corner cell, and a 2D prefix sum of
the outside cells tells in constant time whether a rectangle contains any.

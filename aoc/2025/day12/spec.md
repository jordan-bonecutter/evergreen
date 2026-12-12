# Day 12: Christmas Tree Farm

This day has only one puzzle. Its second star is awarded for having all
other stars of the year, so there is no part 2 to solve: the reference
solutions print one line and the `.answers` files have one line.

## Input

Two sections; blank lines separate the shapes from each other and from the
regions.

1. Present shapes. Each starts with a line holding its index and a colon
   (`0:`, `1:`, ...), followed by the rows of its drawing, where `#` is part
   of the shape and `.` is not.
2. Regions, one per line: `WxH: c0 c1 c2 ...`, the width and height of a
   rectangle followed by one count per shape index, the number of presents of
   that shape to place.

Real input: 6 shapes, each drawn in 3 x 3 with 5 to 7 cells; 1,000 regions
between 35 and 50 units on a side, with a few hundred presents each.

## Part 1

Count the regions into which all their listed presents fit at the same time.

Presents lie on the unit grid inside the region. Each may be rotated by
multiples of 90 degrees and mirrored. No two presents may occupy the same
cell, but the `.` cells of a drawing are not part of the shape and may be
used by other presents. Cells of the region may stay empty.

Edge cases:

- Deciding this in general is an exact packing problem (NP-hard), and the
  example needs a real search: its third region has enough cells (49 of 60)
  but no arrangement.
- The real input is far from that hard. For every region either the cells of
  the presents outnumber the cells of the region (does not fit), or there
  are enough disjoint 3 x 3 squares to give each present one of its own
  (fits). No region falls in between; this held for both real inputs that
  were checked. A solution that only handles these two cases answers the real
  input but gets the example wrong (it has to say 2).

## Example

```
0:
###
##.
##.

1:
###
##.
.##

2:
.##
###
##.

3:
##.
###
##.

4:
###
#..
###

5:
###
.#.
###

4x4: 0 0 0 0 2 0
12x5: 1 0 1 0 2 2
12x5: 1 0 1 0 3 2
```

- Part 1: `2`. The first two regions can be packed, the third cannot.

## Reference approach

For each region:

1. if the presents have more cells than the region, it does not fit;
2. if the number of presents is at most `(W / 3) * (H / 3)` (integer
   division; 3 is the side of the largest shape), it fits;
3. otherwise search. Go through the cells in reading order. The first free
   cell is either the first cell (in reading order) of some orientation of a
   remaining present, or it stays empty; at most `W * H - cells needed` cells
   may stay empty. Backtrack over these choices.

Step 3 only ever runs on the example's regions, where it takes
milliseconds; it would not finish on a region of the real input's size.

# Day 7: Laboratories

## Input

A rectangular grid, one row per line: `S` marks where the beam starts (in the
first row), `^` is a splitter, `.` is empty.

Real input: 142 rows x 141 columns, about 1,700 splitters. Splitters never
touch the left or right edge and never sit next to each other in a row.

## Rules

A beam starts at `S` and moves straight down. When it would enter a cell with
a splitter it stops, and two new beams continue downward from the cells to
the immediate left and right of the splitter, on the splitter's row. Beams
leave the grid at the bottom.

## Part 1

Beams that reach the same cell merge into one. Count how many times a beam is
split, which is the number of distinct splitters that a beam reaches.

## Part 2

Send a single particle instead. At every splitter it goes either left or
right. Count the distinct complete journeys from `S` to the bottom of the
grid.

Edge cases:

- Part 1 counts a splitter once however many beams merge into it; a splitter
  that no beam reaches is not counted.
- Part 2 counts paths, not end columns: two journeys that end in the same
  column but took different turns are different. The count needs 64 bits.

## Example

```
.......S.......
...............
.......^.......
...............
......^.^......
...............
.....^.^.^.....
...............
....^.^...^....
...............
...^.^...^.^...
...............
..^...^.....^..
...............
.^.^.^.^.^...^.
...............
```

- Part 1: `21`.
- Part 2: `40`.

## Reference approach

Go down row by row, keeping for each column the number of ways to arrive
there. A splitter with a nonzero count is one split (part 1) and passes its
count on to both neighbouring columns. The counts of the last row add up to
part 2.

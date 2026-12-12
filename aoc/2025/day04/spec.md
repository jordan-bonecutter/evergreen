# Day 4: Printing Department

## Input

A rectangular grid of characters, one row per line: `@` is a roll of paper,
`.` is empty.

Real input: 135 x 135, roughly two thirds rolls.

## Part 1

A roll is accessible if fewer than four of its eight neighbours (horizontal,
vertical and diagonal) are rolls. Positions outside the grid count as empty.
Count the accessible rolls.

## Part 2

Remove all accessible rolls; this can make other rolls accessible. Repeat
until no roll is accessible. Count the rolls removed in total.

Edge cases:

- The total does not depend on the order of removal (removing a roll never
  makes another one less accessible), so removing a whole round at once or
  one roll at a time gives the same answer.
- Usually some rolls remain at the end.

## Example

```
..@@.@@@@.
@@@.@.@.@@
@@@@@.@.@@
@.@@@@..@.
@@.@@@@.@@
.@@@@@@@.@
.@.@.@.@@@
@.@@@.@@@@
.@@@@@@@@.
@.@.@@@.@.
```

- Part 1: `13`.
- Part 2: `43` (rounds of 13, 12, 7, 5, 2, 1, 1, 1, 1 rolls).

## Reference approach

Scan the grid for accessible rolls; for part 2 clear them and scan again
until a scan finds none.

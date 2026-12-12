# Day 1: Secret Entrance

## Input

One rotation per line: a letter `L` or `R` immediately followed by a positive
decimal distance, e.g. `L68`. No blank lines.

Real input: about 4,300 lines, distances from 1 to 3 digits (so a single
rotation can go round the dial several times).

## Rules

A dial carries the numbers 0 to 99 in a circle and starts at 50. `R n` moves
it `n` clicks toward higher numbers, `L n` moves it `n` clicks toward lower
numbers; 99 is followed by 0 and 0 is preceded by 99. Rotations are applied
in order, each from where the previous one stopped.

## Part 1

Count the rotations after which the dial rests on 0.

## Part 2

Count every single click that lands the dial on 0, whether it is the last
click of a rotation or one in the middle of it.

Edge cases:

- A rotation of 100 or more passes 0 more than once (`R1000` from 50 lands on
  0 ten times).
- A rotation that ends on 0 counts that click once; the next rotation, which
  starts on 0, does not count it again.
- `L n` starting from 0 first lands on 0 again after 100 clicks, not after 0.

## Example

```
L68
L30
R48
L5
R60
L55
L1
L99
R14
L82
```

The dial stops at 82, 52, 0, 95, 55, 0, 99, 0, 14, 32.

- Part 1: `3` (three stops on 0).
- Part 2: `6` (those three, plus one pass over 0 during each of `L68`, `R60`
  and `L82`).

## Reference approach

Keep the position. Measured in the direction of travel (`pos` for `R`,
`(100 - pos) % 100` for `L`) a rotation of `n` clicks lands on 0
`(measured + n) / 100` times. Everything fits in 32 bits.

# Day 10: Factory

## Input

One machine per line, as fields separated by single spaces:

- first, a light diagram in square brackets: one character per light, `.`
  for off and `#` for on, e.g. `[.##.]`;
- then one or more buttons in parentheses: a comma-separated list of
  zero-based indices, e.g. `(0,3,4)`;
- last, the joltage requirements in braces: a comma-separated list of
  non-negative integers, one per light position, e.g. `{3,5,4,7}`.

Real input: 189 machines, 4 to 10 lights/counters, up to 13 buttons, joltage
values up to 277.

## Part 1

All lights start off. Pressing a button toggles every light whose index it
lists. Find the fewest button presses after which the lights match the
diagram exactly. The joltage requirements are ignored. Sum the minimum over
all machines.

## Part 2

The diagram is ignored. Each machine has one counter per joltage requirement,
all starting at 0. Pressing a button adds 1 to every counter whose index it
lists. Find the fewest presses after which every counter equals its
requirement exactly. Sum the minimum over all machines.

Edge cases:

- Buttons may be pressed any number of times, including zero, in any order;
  only the number of presses of each button matters.
- In part 1 pressing a button twice undoes it, so each button is pressed
  either not at all or once.
- In part 2 counters only go up, so no counter may overshoot.
- Every machine in the example and in the real input has a solution.

## Example

```
[.##.] (3) (1,3) (2) (2,3) (0,2) (0,1) {3,5,4,7}
[...#.] (0,2,3,4) (2,3) (0,4) (0,1,2) (1,2,3,4) {7,5,12,7,2}
[.###.#] (0,1,2,3,4) (0,3,4) (0,1,2,4,5) (1,2) {10,11,11,5,10,5}
```

- Part 1: `7` = 2 + 3 + 2.
- Part 2: `33` = 10 + 12 + 11.

## Reference approach

A *combo* is a set of buttons pressed once each; there are at most 2^13 of
them per machine. For every combo compute how much it adds to each counter
and group the combos by the parity (odd/even) of those amounts. That parity
is exactly the set of lights the combo toggles.

- Part 1: the smallest combo in the group whose parity equals the diagram.
- Part 2: split a solution into the buttons pressed an odd number of times
  (a combo with the same parity as the target that does not overshoot it)
  and the rest, in which every button is pressed an even number of times.
  The rest is twice a solution for the halved remainder:
  `f(target) = min over combos c of |c| + 2 * f((target - added(c)) / 2)`,
  with `f(0) = 0`. This recursion is memoised on the target vector and is at
  most 9 levels deep for values below 512.

This is an integer linear program; solutions that call an LP/SMT solver are
common, but nothing beyond a hash map is needed this way.

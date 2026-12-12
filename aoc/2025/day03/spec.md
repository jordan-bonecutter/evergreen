# Day 3: Lobby

## Input

One bank of batteries per line: a string of digits `1` to `9` (no zeros).

Real input: 200 lines of 100 digits each.

## Part 1

In each bank pick exactly two digits. Read in their original order, they form
a two-digit number. Find the largest such number for each bank and sum these
over all banks.

## Part 2

The same, picking exactly twelve digits per bank, which gives a 12-digit
number.

Edge cases:

- The order of the digits cannot be changed: the pick is a subsequence.
- 12-digit numbers and their sum need 64 bits.

## Example

```
987654321111111
811111111111119
234234234234278
818181911112111
```

- Part 1: `357` = 98 + 89 + 78 + 92.
- Part 2: `3121910778619` = 987654321111 + 811111111119 + 434234234278 +
  888911112111.

## Reference approach

Greedy, one digit at a time: when `r` more digits are needed after this one,
take the largest digit between the previous pick and the `r`-th position from
the end, preferring the leftmost on ties.

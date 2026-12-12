# Day 2: Gift Shop

## Input

A single line of ID ranges separated by commas. Each range is `first-last`,
two positive decimal integers without leading zeros, both inclusive, with
`first <= last`.

Real input: 37 ranges, IDs of 1 to 10 digits (up to about 6.7e9, so they do
not fit in 32 bits), about 2.3 million IDs in total. The ranges do not
overlap.

## Part 1

An ID is invalid if its decimal digits are some block of digits written
exactly twice (`55`, `6464`, `123123`). Sum all invalid IDs that lie in any of
the ranges.

## Part 2

An ID is now invalid if its digits are some block written two or more times
(`12341234`, `123123123`, `1212121212`, `1111111`). Sum all invalid IDs in
the ranges under this rule.

Edge cases:

- IDs have no leading zeros, so a block never starts with `0`; `101` is
  valid.
- A single-digit ID is never invalid.
- An ID counts once even if several block lengths fit (`1111` = `11`x2 =
  `1`x4).
- Every part 1 invalid ID is also invalid in part 2.

## Example

```
11-22,95-115,998-1012,1188511880-1188511890,222220-222224,1698522-1698528,446443-446449,38593856-38593862,565653-565659,824824821-824824827,2121212118-2121212124
```

- Part 1: `1227775554`. The invalid IDs are 11, 22, 99, 1010, 1188511885,
  222222, 446446, 38593859.
- Part 2: `4174379265`. Additionally invalid: 111, 999, 565656, 824824824,
  2121212121.

## Reference approach

Brute force: visit every ID of every range, write it in decimal, and test for
each repeat count `k` that divides the length whether the digits have period
`length / k` (part 1 tests only `k = 2`). Sums need 64 bits.

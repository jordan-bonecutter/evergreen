# Day 5: Cafeteria

## Input

Two sections separated by one blank line:

1. ranges of fresh IDs, one per line as `first-last` (inclusive, non-negative
   decimal integers, `first <= last`);
2. available IDs, one per line.

Real input: 182 ranges and 1,000 IDs, values up to about 5.6e14 (64 bits
needed). Ranges overlap and are not sorted.

## Part 1

Count the available IDs that lie in at least one range.

## Part 2

Ignore the second section. Count the distinct integers covered by at least
one range.

Edge cases:

- Overlapping or nested ranges must not be counted twice in part 2.
- The same ID could be listed twice in the second section; each line counts.
- Ranges span up to about 1e12 IDs, so they cannot be enumerated.

## Example

```
3-5
10-14
16-20
12-18

1
5
8
11
17
32
```

- Part 1: `3` (5, 11 and 17 are fresh).
- Part 2: `14` (3 to 5 and 10 to 20).

## Reference approach

Sort the ranges by their first ID and merge overlapping ones into a disjoint
list. Part 1 tests each ID against that list; part 2 sums
`last - first + 1` over it.

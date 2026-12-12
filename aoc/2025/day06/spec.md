# Day 6: Trash Compactor

## Input

A sheet of text in which whitespace is significant. All lines have the same
width (they are padded with spaces at the end). The last line contains the
operators `+` and `*`; all lines above it contain digits and spaces.

The sheet is a row of problems side by side. A character column that is blank
in every line separates two problems. Within a problem's columns, each line
above the operator line holds one number, padded with spaces on the left or
on the right, and the operator sits in the problem's first column on the last
line.

Real input: 4 lines of numbers plus the operator line, 1,000 problems,
numbers of 1 to 4 digits, lines about 3,700 characters wide.

## Part 1

Each line of a problem is one number. Apply the problem's operator to all its
numbers (sum for `+`, product for `*`) and add up the results of all
problems.

## Part 2

Each character column of a problem is one number: its digits read from top to
bottom, most significant first, skipping spaces. Apply the operator to these
numbers and add up the results of all problems as before.

Edge cases:

- How a number is padded does not matter in part 1 but decides the result in
  part 2, so lines must not be trimmed, and a file whose trailing spaces were
  stripped must be padded again.
- Columns can be processed in either direction: both operators are
  commutative.
- Products of four 4-digit numbers need 64 bits.

## Example

Exact bytes are in `example.txt`; every line is 15 characters wide.

```
123 328  51 64 
 45 64  387 23 
  6 98  215 314
*   +   *   +  
```

- Part 1: `4277556` = 123\*45\*6 + 328+64+98 + 51\*387\*215 + 64+23+314.
- Part 2: `3263827` = 1\*24\*356 + 369+248+8 + 32\*581\*175 + 623+431+4.

## Reference approach

Pad the lines to equal width, find the runs of non-blank columns, and for
each run read the numbers both across (part 1) and down (part 2).

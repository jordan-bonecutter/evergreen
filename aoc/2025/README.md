# Advent of Code 2025: reference material

Twelve days, two parts each, except day 12, which has a single puzzle.

Each `dayNN/` holds:

| File | Content |
|------|---------|
| `spec.md` | Both parts restated: input format, what to compute, edge cases, the worked example, the approach of the reference solutions |
| `example.txt`, `example.answers` | The example input and its answers, part 1 then part 2, one per line |
| `input.txt`, `input.answers` | One real puzzle input and its answers (`input.txt` is ignored by git) |
| `rust/main.rs` | Reference solution, std only: `rustc -O main.rs && ./main ../input.txt` |
| `go/main.go` | Reference solution, standard library only: `go build main.go && ./main ../input.txt` |

Exceptions: day 11 has a second example for part 2 (`example2.txt`,
`example2.answers`), and day 12 prints one line, so its `.answers` files have
one line.

## Days

Every solution also needs: the command line arguments, reading a whole file
into a string, splitting it into lines, and printing integers. No day needs
big numbers, floating point or regular expressions; every value fits in a
signed 64-bit integer, but most days exceed 32 bits.

| Day | Title | Algorithmic core | A solution needs | Status |
|-----|-------|------------------|------------------|--------|
| 01 | Secret Entrance | Modular arithmetic on a circular dial; counting wrap-arounds with integer division | Split a line into its first byte and the rest; parse a decimal integer; `/` and `%` on non-negative integers. 32-bit is enough | Real input found, answers verified |
| 02 | Gift Shop | Brute-force scan of integer ranges (2.3 million IDs) with a "digits are a repeated block" test | Trim; split a string on `,` and on `-`; parse 64-bit integers (IDs up to 6.7e9); integer to decimal string, fast enough for millions of calls (or digit extraction with `/` and `%`); compare bytes within a string; 64-bit sum | Real input found, answers verified |
| 03 | Lobby | Greedy choice of the largest k-digit subsequence | Index the bytes of a line; ASCII digit to number; 64-bit accumulator (12-digit values, sum 1.7e14) | Real input found, answers verified |
| 04 | Printing Department | 2D grid, 8-neighbour counts, repeated removal until a fixed point | Mutable 2D byte grid (vector of vectors or flat array); neighbour offsets with signed arithmetic and bounds checks; growable list of (row, col) pairs | Real input found, answers verified |
| 05 | Cafeteria | Sort and merge intervals; point-in-interval test | Split the input at a blank line; split on `-`; parse 64-bit integers (up to 5.6e14); sort a vector of pairs by their first field; growable vector with mutable access to its last element; `max`; 64-bit sum | Real input found, answers verified |
| 06 | Trash Compactor | Column-oriented text parsing; sum and product | Lines with their spaces intact (no trimming); pad a line to a width; 2D byte access by row and by column; digit test; an optional value ("no digits here"); 64-bit sum and product (products up to 1e16) | Real input found, answers verified |
| 07 | Laboratories | Row-by-row dynamic programming over columns (path counting in a DAG) | Find a byte in a string; two arrays of 64-bit counters (current and next row); 64-bit sum (1.6e13) | Real input found, answers verified |
| 08 | Playground | All pairs of 1,000 points sorted by distance, union-find (Kruskal) | Split on `,`; parse integers; a vector of 499,500 (distance, a, b) records; sort by a 64-bit key with tie-breakers (tuple or custom comparison); union-find on two integer arrays (hand-written, with path compression and sizes); sort descending; 64-bit squares and products | Real input found, answers verified |
| 09 | Movie Theater | All pairs of 496 points; coordinate compression, flood fill and 2D prefix sums to test that a rectangle lies inside a rectilinear polygon | Split on `,`; sort and dedup a vector of integers; binary search; 2D arrays of booleans and of integers (about 500 x 500); a stack (push/pop on a vector); `abs`, `min`, `max`; 64-bit areas (4.7e9) | Real input found, answers verified |
| 10 | Factory | Part 1: subsets of buttons as bitmasks (XOR). Part 2: an integer linear program, solved by a parity-and-halving recursion with memoisation | Split on whitespace; strip the first and last character of a field; split on `,`; bit operations (shift, and, or, popcount); a loop over 2^13 bitmasks; vector of vectors of small records; hash map keyed by a vector (or fixed-size array) of integers; recursion; an optional result ("no solution"); `min` | Real input found, answers verified |
| 11 | Reactor | Counting paths in a DAG by depth-first search with memoisation | Split on `:` and on whitespace; hash map from string to list of strings; hash map from string to 64-bit integer; string equality; recursion as deep as the longest path; 64-bit products (3.6e14) | Real input found, answers verified |
| 12 | Christmas Tree Farm (one part) | Polyomino packing: two area bounds decide every real region, backtracking search decides the example | Split the input at blank lines; test a string's suffix; split on `:`, `x` and whitespace; lists of signed (row, col) pairs; rotate and mirror them; sort pairs; equality of lists and "contains" for dedup; a struct holding a mutable boolean grid; recursion with backtracking | Real input found, answer verified |

"Verified" means: the Rust and the Go solution both print the answers that
the source of the input publishes for it, and the answers of the puzzle text
for the example.

## Sources

- Part 1 texts and examples: adventofcode.com/2025 (public without a login).
- Part 2 texts: the puzzle texts kept in github.com/hemsoft-dev/advent-of-code-2025
  (days 1 to 11) and github.com/d2k/AdventOfCode2025 (day 12, which confirms
  that there is no second puzzle).
- Inputs: github.com/Jaxwood/aoc2025, `data/dayNN.txt`, unmodified. That
  repository's tests assert the answers for these inputs; they are what
  `input.answers` holds.
- The solutions were also run on the inputs of two more repositories
  (github.com/Julio-Rats/AoC-2025 and github.com/d4vidsha/advent-of-code-2025);
  Rust and Go agree on all of them.

The specs are written from scratch; no puzzle text is reproduced. Puzzle
inputs are not to be redistributed, hence `aoc/.gitignore`.

## Compile times

`./bench.sh` builds every solution from scratch five times and reports the
median wall time. The Go build cache is private to the run and warm for the
standard library only: each timed `go build` compiles a copy of the program
that the cache has not seen.

rustc 1.99.0, go 1.27.4, linux/amd64, Intel Core i7-1165G7 (4 cores, 8
threads). Times in milliseconds; "lines" counts all lines of the source file.

| Day | rustc -O | rustc (debug) | go build | Rust lines | Go lines |
|-----|---------:|--------------:|---------:|-----------:|---------:|
| 01 | 117 | 59 | 97 | 42 | 52 |
| 02 | 174 | 71 | 98 | 47 | 72 |
| 03 | 159 | 67 | 100 | 38 | 48 |
| 04 | 160 | 71 | 96 | 66 | 67 |
| 05 | 250 | 75 | 109 | 56 | 81 |
| 06 | 254 | 82 | 108 | 70 | 121 |
| 07 | 123 | 65 | 102 | 45 | 59 |
| 08 | 315 | 88 | 120 | 98 | 127 |
| 09 | 337 | 101 | 116 | 100 | 133 |
| 10 | 256 | 108 | 103 | 141 | 167 |
| 11 | 216 | 79 | 97 | 49 | 62 |
| 12 | 380 | 101 | 122 | 185 | 217 |
| total | 2741 | 967 | 1268 | 937 | 1206 |

## Checking a solution

A program is correct if, for every `*.txt` of its day, it prints exactly the
content of the `.answers` file next to it:

```sh
for day in day*/; do
	(cd "$day/rust" && rustc -O -o /tmp/aoc main.rs) || exit
	for input in "$day"*.txt; do
		/tmp/aoc "$input" | cmp -s - "${input%.txt}.answers" || echo "FAIL $input"
	done
done
```

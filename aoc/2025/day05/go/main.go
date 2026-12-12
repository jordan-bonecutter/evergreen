// Advent of Code 2025, day 5: inclusive ID ranges, then a list of IDs.
package main

import (
	"cmp"
	"fmt"
	"log"
	"os"
	"slices"
	"strconv"
	"strings"
)

type idRange struct{ first, last int }

func atoi(text string) int {
	n, err := strconv.Atoi(text)
	if err != nil {
		log.Fatal(err)
	}
	return n
}

func parse(input string) (ranges []idRange, ids []int) {
	rangeLines, idLines, ok := strings.Cut(input, "\n\n")
	if !ok {
		log.Fatal("no blank line between the sections")
	}
	for _, line := range strings.Fields(rangeLines) {
		first, last, ok := strings.Cut(line, "-")
		if !ok {
			log.Fatalf("bad range %q", line)
		}
		ranges = append(ranges, idRange{atoi(first), atoi(last)})
	}
	for _, line := range strings.Fields(idLines) {
		ids = append(ids, atoi(line))
	}
	return ranges, ids
}

// merge sorts the ranges and joins the ones that overlap, so that no ID is
// covered twice.
func merge(ranges []idRange) []idRange {
	slices.SortFunc(ranges, func(a, b idRange) int { return cmp.Compare(a.first, b.first) })
	var merged []idRange
	for _, r := range ranges {
		if n := len(merged); n > 0 && r.first <= merged[n-1].last {
			merged[n-1].last = max(merged[n-1].last, r.last)
		} else {
			merged = append(merged, r)
		}
	}
	return merged
}

func main() {
	if len(os.Args) != 2 {
		log.Fatal("usage: main <input-file>")
	}
	input, err := os.ReadFile(os.Args[1])
	if err != nil {
		log.Fatal(err)
	}

	ranges, ids := parse(string(input))
	fresh := merge(ranges)

	part1 := 0
	for _, id := range ids {
		if slices.ContainsFunc(fresh, func(r idRange) bool { return r.first <= id && id <= r.last }) {
			part1++
		}
	}
	part2 := 0
	for _, r := range fresh {
		part2 += r.last - r.first + 1
	}
	fmt.Println(part1)
	fmt.Println(part2)
}

// Advent of Code 2025, day 7: a beam falls from `S`; every splitter (`^`) it
// reaches stops it and continues it in the columns to the left and right.
package main

import (
	"fmt"
	"log"
	"os"
	"strings"
)

func main() {
	if len(os.Args) != 2 {
		log.Fatal("usage: main <input-file>")
	}
	input, err := os.ReadFile(os.Args[1])
	if err != nil {
		log.Fatal(err)
	}
	rows := strings.Fields(string(input))
	if len(rows) == 0 {
		log.Fatal("empty diagram")
	}
	start := strings.IndexByte(rows[0], 'S')
	if start < 0 {
		log.Fatal("no S in the first row")
	}

	// paths[col] is the number of distinct ways to arrive in that column of
	// the current row; zero means that no beam is there.
	paths := make([]int, len(rows[0]))
	paths[start] = 1

	splits := 0
	for _, row := range rows[1:] {
		next := make([]int, len(paths))
		for col, count := range paths {
			if count == 0 {
				continue
			}
			if row[col] == '^' {
				// Splitters never sit in the outermost columns.
				splits++
				next[col-1] += count
				next[col+1] += count
			} else {
				next[col] += count
			}
		}
		paths = next
	}

	timelines := 0
	for _, count := range paths {
		timelines += count
	}
	fmt.Println(splits)
	fmt.Println(timelines)
}

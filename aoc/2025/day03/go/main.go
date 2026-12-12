// Advent of Code 2025, day 3: the largest number made of `count` digits of a
// line, kept in their original order.
package main

import (
	"fmt"
	"log"
	"os"
	"strings"
)

func maxJoltage(bank string, count int) int {
	joltage := 0
	start := 0
	for remaining := count - 1; remaining >= 0; remaining-- {
		// Take the largest digit that still leaves `remaining` digits after
		// it; among equals the earliest one keeps the most options open.
		end := len(bank) - remaining
		best := start
		for i := start + 1; i < end; i++ {
			if bank[i] > bank[best] {
				best = i
			}
		}
		joltage = joltage*10 + int(bank[best]-'0')
		start = best + 1
	}
	return joltage
}

func main() {
	if len(os.Args) != 2 {
		log.Fatal("usage: main <input-file>")
	}
	input, err := os.ReadFile(os.Args[1])
	if err != nil {
		log.Fatal(err)
	}

	part1 := 0
	part2 := 0
	for _, bank := range strings.Fields(string(input)) {
		part1 += maxJoltage(bank, 2)
		part2 += maxJoltage(bank, 12)
	}
	fmt.Println(part1)
	fmt.Println(part2)
}

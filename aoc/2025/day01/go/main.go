// Advent of Code 2025, day 1: a dial numbered 0..99 that starts at 50.
package main

import (
	"fmt"
	"log"
	"os"
	"strconv"
	"strings"
)

const dial = 100

func main() {
	if len(os.Args) != 2 {
		log.Fatal("usage: main <input-file>")
	}
	input, err := os.ReadFile(os.Args[1])
	if err != nil {
		log.Fatal(err)
	}

	pos := 50
	stopsOnZero := 0
	clicksOnZero := 0
	for _, line := range strings.Fields(string(input)) {
		left := line[0] == 'L'
		dist, err := strconv.Atoi(line[1:])
		if err != nil {
			log.Fatal(err)
		}

		// Measure the position in the direction of travel, so that either
		// direction counts upward and lands on 0 at every multiple of dial.
		start := pos
		if left {
			start = (dial - pos) % dial
		}
		end := start + dist
		clicksOnZero += end / dial

		pos = end % dial
		if left {
			pos = (dial - pos) % dial
		}
		if pos == 0 {
			stopsOnZero++
		}
	}
	fmt.Println(stopsOnZero)
	fmt.Println(clicksOnZero)
}

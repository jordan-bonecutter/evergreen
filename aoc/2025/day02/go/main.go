// Advent of Code 2025, day 2: sum the IDs whose digits are one block repeated.
package main

import (
	"fmt"
	"log"
	"os"
	"strconv"
	"strings"
)

// isRepeated reports whether digits is exactly `times` copies of one block.
func isRepeated(digits string, times int) bool {
	if len(digits)%times != 0 {
		return false
	}
	block := len(digits) / times
	for i := block; i < len(digits); i++ {
		if digits[i] != digits[i-block] {
			return false
		}
	}
	return true
}

func isRepeatedAtLeastTwice(digits string) bool {
	for times := 2; times <= len(digits); times++ {
		if isRepeated(digits, times) {
			return true
		}
	}
	return false
}

func main() {
	if len(os.Args) != 2 {
		log.Fatal("usage: main <input-file>")
	}
	input, err := os.ReadFile(os.Args[1])
	if err != nil {
		log.Fatal(err)
	}

	twice := 0
	atLeastTwice := 0
	for _, idRange := range strings.Split(strings.TrimSpace(string(input)), ",") {
		first, last, ok := strings.Cut(strings.TrimSpace(idRange), "-")
		if !ok {
			log.Fatalf("bad range %q", idRange)
		}
		lo, err := strconv.Atoi(first)
		if err != nil {
			log.Fatal(err)
		}
		hi, err := strconv.Atoi(last)
		if err != nil {
			log.Fatal(err)
		}

		for id := lo; id <= hi; id++ {
			digits := strconv.Itoa(id)
			if isRepeated(digits, 2) {
				twice += id
			}
			if isRepeatedAtLeastTwice(digits) {
				atLeastTwice += id
			}
		}
	}
	fmt.Println(twice)
	fmt.Println(atLeastTwice)
}

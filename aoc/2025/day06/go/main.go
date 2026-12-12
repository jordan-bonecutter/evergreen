// Advent of Code 2025, day 6: a sheet of column-aligned problems. Blank
// character columns separate the problems; the last row holds each
// problem's operator.
package main

import (
	"fmt"
	"log"
	"os"
	"strings"
)

// number parses the digits among cells, ignoring spaces; ok is false if
// there are none.
func number(cells []byte) (value int, ok bool) {
	for _, cell := range cells {
		if cell >= '0' && cell <= '9' {
			value = value*10 + int(cell-'0')
			ok = true
		}
	}
	return value, ok
}

func apply(operator byte, numbers []int) int {
	switch operator {
	case '+':
		sum := 0
		for _, n := range numbers {
			sum += n
		}
		return sum
	case '*':
		product := 1
		for _, n := range numbers {
			product *= n
		}
		return product
	}
	log.Fatalf("unknown operator %q", operator)
	return 0
}

func main() {
	if len(os.Args) != 2 {
		log.Fatal("usage: main <input-file>")
	}
	input, err := os.ReadFile(os.Args[1])
	if err != nil {
		log.Fatal(err)
	}

	// Pad every row to the same width: editors like to strip trailing spaces.
	var lines []string
	width := 0
	for _, line := range strings.Split(string(input), "\n") {
		if strings.TrimSpace(line) != "" {
			lines = append(lines, line)
			width = max(width, len(line))
		}
	}
	if len(lines) < 2 {
		log.Fatal("empty sheet")
	}
	rows := make([][]byte, len(lines))
	for i, line := range lines {
		rows[i] = []byte(line + strings.Repeat(" ", width-len(line)))
	}
	operators := rows[len(rows)-1]
	rows = rows[:len(rows)-1]

	isBlank := func(col int) bool {
		for _, row := range rows {
			if row[col] != ' ' {
				return false
			}
		}
		return operators[col] == ' '
	}

	part1 := 0
	part2 := 0
	for start := 0; start < width; {
		if isBlank(start) {
			start++
			continue
		}
		// One problem spans the columns start..end.
		end := start
		for end < width && !isBlank(end) {
			end++
		}
		operator := operators[start]

		// Part 1: each row of the problem is a number.
		var across []int
		for _, row := range rows {
			if n, ok := number(row[start:end]); ok {
				across = append(across, n)
			}
		}
		part1 += apply(operator, across)

		// Part 2: each column is a number, most significant digit on top.
		var down []int
		for col := start; col < end; col++ {
			column := make([]byte, len(rows))
			for i, row := range rows {
				column[i] = row[col]
			}
			if n, ok := number(column); ok {
				down = append(down, n)
			}
		}
		part2 += apply(operator, down)

		start = end
	}
	fmt.Println(part1)
	fmt.Println(part2)
}

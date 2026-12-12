// Advent of Code 2025, day 4: rolls of paper (`@`) on a grid; a roll is
// accessible when fewer than four of its eight neighbours are rolls.
package main

import (
	"bytes"
	"fmt"
	"log"
	"os"
)

type point struct{ row, col int }

func isRoll(grid [][]byte, row, col int) bool {
	return row >= 0 && row < len(grid) && col >= 0 && col < len(grid[row]) && grid[row][col] == '@'
}

func neighbours(grid [][]byte, row, col int) int {
	count := 0
	for dr := -1; dr <= 1; dr++ {
		for dc := -1; dc <= 1; dc++ {
			if (dr != 0 || dc != 0) && isRoll(grid, row+dr, col+dc) {
				count++
			}
		}
	}
	return count
}

func accessible(grid [][]byte) []point {
	var found []point
	for row, line := range grid {
		for col, cell := range line {
			if cell == '@' && neighbours(grid, row, col) < 4 {
				found = append(found, point{row, col})
			}
		}
	}
	return found
}

func main() {
	if len(os.Args) != 2 {
		log.Fatal("usage: main <input-file>")
	}
	input, err := os.ReadFile(os.Args[1])
	if err != nil {
		log.Fatal(err)
	}
	grid := bytes.Fields(input)

	fmt.Println(len(accessible(grid)))

	// Remove every accessible roll, which may free more, until none is left.
	removed := 0
	for {
		rolls := accessible(grid)
		if len(rolls) == 0 {
			break
		}
		removed += len(rolls)
		for _, p := range rolls {
			grid[p.row][p.col] = '.'
		}
	}
	fmt.Println(removed)
}

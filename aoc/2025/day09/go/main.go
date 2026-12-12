// Advent of Code 2025, day 9: the largest rectangle with two red tiles as
// opposite corners; in part 2 it must also lie within the loop that the red
// tiles trace out.
package main

import (
	"fmt"
	"log"
	"math"
	"os"
	"slices"
	"strings"
)

type point struct{ x, y int }

// strips splits one axis into strips so that every coordinate in use is a
// strip of its own, as is the gap between two of them and the space on
// either side. It returns the first coordinate of each strip.
func strips(coords []int) []int {
	starts := []int{math.MinInt}
	for _, c := range coords {
		starts = append(starts, c, c+1)
	}
	slices.Sort(starts)
	return slices.Compact(starts)
}

func abs(n int) int {
	if n < 0 {
		return -n
	}
	return n
}

func main() {
	if len(os.Args) != 2 {
		log.Fatal("usage: main <input-file>")
	}
	input, err := os.ReadFile(os.Args[1])
	if err != nil {
		log.Fatal(err)
	}

	var red []point
	var allX, allY []int
	for _, line := range strings.Fields(string(input)) {
		var p point
		if _, err := fmt.Sscanf(line, "%d,%d", &p.x, &p.y); err != nil {
			log.Fatalf("bad tile %q: %v", line, err)
		}
		red = append(red, p)
		allX = append(allX, p.x)
		allY = append(allY, p.y)
	}

	// Work on a small grid of strips instead of the full floor. A cell of
	// that grid is either entirely inside the loop or entirely outside.
	xs := strips(allX)
	ys := strips(allY)
	cells := make([]point, len(red))
	for i, p := range red {
		cells[i].x, _ = slices.BinarySearch(xs, p.x)
		cells[i].y, _ = slices.BinarySearch(ys, p.y)
	}

	// Draw the loop: consecutive red tiles share a row or a column.
	wall := make([][]bool, len(ys))
	outside := make([][]bool, len(ys))
	for y := range ys {
		wall[y] = make([]bool, len(xs))
		outside[y] = make([]bool, len(xs))
	}
	for i, a := range cells {
		b := cells[(i+1)%len(cells)]
		for y := min(a.y, b.y); y <= max(a.y, b.y); y++ {
			for x := min(a.x, b.x); x <= max(a.x, b.x); x++ {
				wall[y][x] = true
			}
		}
	}

	// Flood the outside, starting from the corner cell, which lies beyond
	// every red tile.
	stack := []point{{0, 0}}
	outside[0][0] = true
	for len(stack) > 0 {
		p := stack[len(stack)-1]
		stack = stack[:len(stack)-1]
		for _, n := range []point{{p.x - 1, p.y}, {p.x + 1, p.y}, {p.x, p.y - 1}, {p.x, p.y + 1}} {
			if n.x < 0 || n.x >= len(xs) || n.y < 0 || n.y >= len(ys) {
				continue
			}
			if !wall[n.y][n.x] && !outside[n.y][n.x] {
				outside[n.y][n.x] = true
				stack = append(stack, n)
			}
		}
	}

	// before[y][x] counts the outside cells above and to the left of (x, y),
	// which gives the number of outside cells in any rectangle in O(1).
	before := make([][]int, len(ys)+1)
	before[0] = make([]int, len(xs)+1)
	for y := range ys {
		before[y+1] = make([]int, len(xs)+1)
		for x := range xs {
			before[y+1][x+1] = before[y][x+1] + before[y+1][x] - before[y][x]
			if outside[y][x] {
				before[y+1][x+1]++
			}
		}
	}

	part1 := 0
	part2 := 0
	for a := range red {
		for b := a + 1; b < len(red); b++ {
			area := (abs(red[a].x-red[b].x) + 1) * (abs(red[a].y-red[b].y) + 1)
			part1 = max(part1, area)
			if area <= part2 {
				continue
			}
			x1, x2 := min(cells[a].x, cells[b].x), max(cells[a].x, cells[b].x)+1
			y1, y2 := min(cells[a].y, cells[b].y), max(cells[a].y, cells[b].y)+1
			if before[y2][x2]-before[y1][x2]-before[y2][x1]+before[y1][x1] == 0 {
				part2 = area
			}
		}
	}
	fmt.Println(part1)
	fmt.Println(part2)
}

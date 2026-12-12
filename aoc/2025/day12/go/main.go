// Advent of Code 2025, day 12: can a set of small shapes be packed into a
// rectangle? Shapes may be rotated and flipped but must not overlap.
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

type offset struct{ row, col int }

// A shape is its cells as offsets from its first cell in reading order,
// which itself comes first, as {0, 0}.
type shape []offset

type region struct {
	width, height int
	counts        []int // how many presents of each kind have to fit
}

// orientations returns all distinct rotations and mirror images of a shape
// drawn with `#`.
func orientations(drawing []string) []shape {
	var cells shape
	for row, line := range drawing {
		for col, cell := range line {
			if cell == '#' {
				cells = append(cells, offset{row, col})
			}
		}
	}

	var found []shape
	for range 2 {
		for range 4 {
			s := slices.Clone(cells)
			slices.SortFunc(s, func(a, b offset) int {
				return cmp.Or(cmp.Compare(a.row, b.row), cmp.Compare(a.col, b.col))
			})
			first := s[0]
			for i := range s {
				s[i] = offset{s[i].row - first.row, s[i].col - first.col}
			}
			if !slices.ContainsFunc(found, func(other shape) bool { return slices.Equal(other, s) }) {
				found = append(found, s)
			}
			for i, c := range cells {
				cells[i] = offset{c.col, -c.row} // quarter turn
			}
		}
		for i, c := range cells {
			cells[i] = offset{c.row, -c.col} // mirror
		}
	}
	return found
}

func atoi(text string) int {
	n, err := strconv.Atoi(text)
	if err != nil {
		log.Fatal(err)
	}
	return n
}

func parse(input string) (kinds [][]shape, regions []region) {
	for _, block := range strings.Split(input, "\n\n") {
		lines := strings.Split(strings.TrimSpace(block), "\n")
		if strings.HasSuffix(lines[0], ":") {
			kinds = append(kinds, orientations(lines[1:]))
			continue
		}
		for _, line := range lines {
			if line == "" {
				continue
			}
			size, counts, ok := strings.Cut(line, ":")
			width, height, ok2 := strings.Cut(size, "x")
			if !ok || !ok2 {
				log.Fatalf("bad region %q", line)
			}
			r := region{width: atoi(width), height: atoi(height)}
			for _, count := range strings.Fields(counts) {
				r.counts = append(r.counts, atoi(count))
			}
			regions = append(regions, r)
		}
	}
	return kinds, regions
}

type packing struct {
	kinds         [][]shape
	width, height int
	used          []bool
	left          []int // presents of each kind that are not placed yet
}

// cells returns the grid index of every cell of s when its first cell is at
// origin; ok is false if one of them is off the grid or taken.
func (p *packing) cells(s shape, origin int) (cells []int, ok bool) {
	row, col := origin/p.width, origin%p.width
	for _, d := range s {
		r, c := row+d.row, col+d.col
		if r < 0 || r >= p.height || c < 0 || c >= p.width || p.used[r*p.width+c] {
			return nil, false
		}
		cells = append(cells, r*p.width+c)
	}
	return cells, true
}

func (p *packing) mark(cells []int, used bool) {
	for _, cell := range cells {
		p.used[cell] = used
	}
}

// place fills the grid in reading order. Every cell from `from` on is either
// the first cell of some present or stays empty, and at most `spare` cells
// may stay empty in total.
func (p *packing) place(from, spare int) bool {
	if !slices.ContainsFunc(p.left, func(n int) bool { return n > 0 }) {
		return true
	}
	cell := from
	for cell < len(p.used) && p.used[cell] {
		cell++
	}
	if cell == len(p.used) {
		return false
	}
	for kind, shapes := range p.kinds {
		if p.left[kind] == 0 {
			continue
		}
		p.left[kind]--
		for _, s := range shapes {
			cells, ok := p.cells(s, cell)
			if !ok {
				continue
			}
			p.mark(cells, true)
			if p.place(cell+1, spare) {
				return true
			}
			p.mark(cells, false)
		}
		p.left[kind]++
	}
	// Later presents start further on, so they cannot cover this cell.
	return spare > 0 && p.place(cell+1, spare-1)
}

// boundingSide returns the side of the smallest square that holds the shape
// any way round.
func boundingSide(s shape) int {
	lo, hi := s[0], s[0]
	for _, c := range s {
		lo = offset{min(lo.row, c.row), min(lo.col, c.col)}
		hi = offset{max(hi.row, c.row), max(hi.col, c.col)}
	}
	return max(hi.row-lo.row, hi.col-lo.col) + 1
}

func fits(r region, kinds [][]shape) bool {
	area := r.width * r.height
	needed := 0
	presents := 0
	side := 1
	for kind, count := range r.counts {
		needed += count * len(kinds[kind][0])
		presents += count
		side = max(side, boundingSide(kinds[kind][0]))
	}
	if needed > area {
		return false
	}

	// If every present can have a square of its own, there is nothing to pack.
	if presents <= (r.width/side)*(r.height/side) {
		return true
	}

	p := packing{
		kinds:  kinds,
		width:  r.width,
		height: r.height,
		used:   make([]bool, area),
		left:   slices.Clone(r.counts),
	}
	return p.place(0, area-needed)
}

func main() {
	if len(os.Args) != 2 {
		log.Fatal("usage: main <input-file>")
	}
	input, err := os.ReadFile(os.Args[1])
	if err != nil {
		log.Fatal(err)
	}

	kinds, regions := parse(string(input))
	fitting := 0
	for _, r := range regions {
		if fits(r, kinds) {
			fitting++
		}
	}
	fmt.Println(fitting)
}

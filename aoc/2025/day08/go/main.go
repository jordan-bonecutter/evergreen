// Advent of Code 2025, day 8: join points in 3D into circuits, closest pair
// first (Kruskal's algorithm with a union-find).
package main

import (
	"cmp"
	"fmt"
	"log"
	"os"
	"slices"
	"strings"
)

type circuits struct {
	parent []int
	size   []int
	count  int
}

func newCircuits(n int) *circuits {
	c := &circuits{parent: make([]int, n), size: make([]int, n), count: n}
	for i := range n {
		c.parent[i] = i
		c.size[i] = 1
	}
	return c
}

func (c *circuits) find(x int) int {
	for c.parent[x] != x {
		c.parent[x] = c.parent[c.parent[x]]
		x = c.parent[x]
	}
	return x
}

// union joins the circuits of a and b; false if they already were one.
func (c *circuits) union(a, b int) bool {
	a, b = c.find(a), c.find(b)
	if a == b {
		return false
	}
	if c.size[a] < c.size[b] {
		a, b = b, a
	}
	c.parent[b] = a
	c.size[a] += c.size[b]
	c.count--
	return true
}

// sizes returns the sizes of all circuits, largest first.
func (c *circuits) sizes() []int {
	var sizes []int
	for x, parent := range c.parent {
		if parent == x {
			sizes = append(sizes, c.size[x])
		}
	}
	slices.SortFunc(sizes, func(a, b int) int { return cmp.Compare(b, a) })
	return sizes
}

type pair struct {
	dist2 int
	a, b  int
}

func main() {
	if len(os.Args) != 2 {
		log.Fatal("usage: main <input-file>")
	}
	input, err := os.ReadFile(os.Args[1])
	if err != nil {
		log.Fatal(err)
	}

	var boxes [][3]int
	for _, line := range strings.Fields(string(input)) {
		var box [3]int
		if _, err := fmt.Sscanf(line, "%d,%d,%d", &box[0], &box[1], &box[2]); err != nil {
			log.Fatalf("bad position %q: %v", line, err)
		}
		boxes = append(boxes, box)
	}

	// All pairs, closest first. Squared distances order the same as distances.
	var pairs []pair
	for a := range boxes {
		for b := a + 1; b < len(boxes); b++ {
			dist2 := 0
			for k := range 3 {
				d := boxes[a][k] - boxes[b][k]
				dist2 += d * d
			}
			pairs = append(pairs, pair{dist2, a, b})
		}
	}
	slices.SortFunc(pairs, func(p, q pair) int {
		return cmp.Or(cmp.Compare(p.dist2, q.dist2), cmp.Compare(p.a, q.a), cmp.Compare(p.b, q.b))
	})

	// The puzzle asks about the first 1000 pairs, but its 20-box example
	// about the first 10.
	limit := 1000
	if len(boxes) == 20 {
		limit = 10
	}

	joined := newCircuits(len(boxes))
	part1 := 0
	part2 := 0
	for done, p := range pairs {
		if done == limit {
			part1 = 1
			for _, size := range joined.sizes()[:3] {
				part1 *= size
			}
		}
		if joined.union(p.a, p.b) && joined.count == 1 {
			part2 = boxes[p.a][0] * boxes[p.b][0]
			break
		}
	}
	fmt.Println(part1)
	fmt.Println(part2)
}

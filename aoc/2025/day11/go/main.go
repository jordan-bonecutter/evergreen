// Advent of Code 2025, day 11: count the paths through a directed graph
// without cycles.
package main

import (
	"fmt"
	"log"
	"os"
	"strings"
)

type graph map[string][]string

func (g graph) count(from, to string, memo map[string]int) int {
	if from == to {
		return 1
	}
	if known, ok := memo[from]; ok {
		return known
	}
	paths := 0
	for _, next := range g[from] {
		paths += g.count(next, to, memo)
	}
	memo[from] = paths
	return paths
}

// paths returns the number of distinct paths from one device to another.
func (g graph) paths(from, to string) int {
	return g.count(from, to, map[string]int{})
}

func main() {
	if len(os.Args) != 2 {
		log.Fatal("usage: main <input-file>")
	}
	input, err := os.ReadFile(os.Args[1])
	if err != nil {
		log.Fatal(err)
	}

	g := graph{}
	for _, line := range strings.Split(string(input), "\n") {
		if line == "" {
			continue
		}
		device, outputs, ok := strings.Cut(line, ":")
		if !ok {
			log.Fatalf("bad line %q", line)
		}
		g[device] = strings.Fields(outputs)
	}

	fmt.Println(g.paths("you", "out"))

	// A path through both `dac` and `fft` visits them in one of two orders,
	// and each leg of it can be chosen independently of the others.
	dacFirst := g.paths("svr", "dac") * g.paths("dac", "fft") * g.paths("fft", "out")
	fftFirst := g.paths("svr", "fft") * g.paths("fft", "dac") * g.paths("dac", "out")
	fmt.Println(dacFirst + fftFirst)
}

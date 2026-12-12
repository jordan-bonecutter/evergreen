// Advent of Code 2025, day 10: machines with buttons. In part 1 a button
// toggles the lights it is wired to, in part 2 it adds one to the counters
// it is wired to. Find the fewest presses that reach each machine's target.
package main

import (
	"fmt"
	"log"
	"math/bits"
	"os"
	"strconv"
	"strings"
)

// A fixed-size array, unlike a slice, can be a map key.
const maxCounters = 16

type counters [maxCounters]int

type machine struct {
	lights   int     // bit i is set if light i has to end up on
	buttons  [][]int // for each button, the lights/counters it is wired to
	joltage  counters
	counters int // how many entries of joltage are in use
}

// combo is one way of pressing every button at most once.
type combo struct {
	presses int
	added   counters // how much each counter goes up
}

func numbers(list string) []int {
	var result []int
	for _, field := range strings.Split(list, ",") {
		n, err := strconv.Atoi(field)
		if err != nil {
			log.Fatal(err)
		}
		result = append(result, n)
	}
	return result
}

func parse(line string) machine {
	var m machine
	for _, word := range strings.Fields(line) {
		inner := word[1 : len(word)-1]
		switch word[0] {
		case '[':
			for i, light := range inner {
				if light == '#' {
					m.lights |= 1 << i
				}
			}
		case '(':
			m.buttons = append(m.buttons, numbers(inner))
		case '{':
			levels := numbers(inner)
			if len(levels) > maxCounters {
				log.Fatalf("more than %d counters: %s", maxCounters, line)
			}
			m.counters = copy(m.joltage[:], levels)
		default:
			log.Fatalf("unexpected %q", word)
		}
	}
	return m
}

// parity sets bit i if counter i is odd.
func parity(c counters) int {
	mask := 0
	for i, n := range c {
		mask |= (n & 1) << i
	}
	return mask
}

// combosByParity returns all 2^buttons combos, grouped by the parity of what
// they add. That parity is also the set of lights the combo toggles.
func combosByParity(m machine) [][]combo {
	groups := make([][]combo, 1<<m.counters)
	for pressed := range 1 << len(m.buttons) {
		c := combo{presses: bits.OnesCount(uint(pressed))}
		for i, wires := range m.buttons {
			if pressed&(1<<i) != 0 {
				for _, wire := range wires {
					c.added[wire]++
				}
			}
		}
		groups[parity(c.added)] = append(groups[parity(c.added)], c)
	}
	return groups
}

// fewestPresses returns the fewest presses that raise the counters from zero
// to exactly target; ok is false if no number of presses does.
//
// Split any solution into the buttons pressed an odd number of times, once
// each, and the rest. The odd part is a combo with the parity of target, and
// the rest is some solution for half of what remains, pressed twice.
func fewestPresses(target counters, combos [][]combo, memo map[counters]int) (presses int, ok bool) {
	if target == (counters{}) {
		return 0, true
	}
	if known, seen := memo[target]; seen {
		return known, known >= 0
	}
	best := -1
next:
	for _, c := range combos[parity(target)] {
		var half counters
		for i, want := range target {
			if c.added[i] > want {
				continue next
			}
			half[i] = (want - c.added[i]) / 2
		}
		if rest, ok := fewestPresses(half, combos, memo); ok {
			if total := c.presses + 2*rest; best < 0 || total < best {
				best = total
			}
		}
	}
	memo[target] = best
	return best, best >= 0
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
	for _, line := range strings.Split(string(input), "\n") {
		if line == "" {
			continue
		}
		m := parse(line)
		combos := combosByParity(m)

		// Pressing a button twice toggles nothing, so some combo is optimal.
		if len(combos[m.lights]) == 0 {
			log.Fatalf("lights cannot be configured: %s", line)
		}
		fewest := combos[m.lights][0].presses
		for _, c := range combos[m.lights] {
			fewest = min(fewest, c.presses)
		}
		part1 += fewest

		presses, ok := fewestPresses(m.joltage, combos, map[counters]int{})
		if !ok {
			log.Fatalf("joltage cannot be configured: %s", line)
		}
		part2 += presses
	}
	fmt.Println(part1)
	fmt.Println(part2)
}

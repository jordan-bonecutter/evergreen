// Advent of Code 2025, day 10: machines with buttons. In part 1 a button
// toggles the lights it is wired to, in part 2 it adds one to the counters
// it is wired to. Find the fewest presses that reach each machine's target.
use std::collections::HashMap;
use std::{env, fs};

struct Machine {
    /// Bit i is set if light i has to end up on.
    lights: usize,
    /// For each button, the lights/counters it is wired to.
    buttons: Vec<Vec<usize>>,
    joltage: Vec<u32>,
}

/// One way of pressing every button at most once.
struct Combo {
    presses: u32,
    /// How much each counter goes up.
    added: Vec<u32>,
}

fn parse(line: &str) -> Machine {
    let mut machine = Machine {
        lights: 0,
        buttons: Vec::new(),
        joltage: Vec::new(),
    };
    for word in line.split_whitespace() {
        let inner = &word[1..word.len() - 1];
        match word.as_bytes()[0] {
            b'[' => {
                for (i, light) in inner.bytes().enumerate() {
                    if light == b'#' {
                        machine.lights |= 1 << i;
                    }
                }
            }
            b'(' => {
                let wires = inner.split(',').map(|n| n.parse().expect("wire"));
                machine.buttons.push(wires.collect());
            }
            b'{' => {
                let levels = inner.split(',').map(|n| n.parse().expect("joltage"));
                machine.joltage = levels.collect();
            }
            _ => panic!("unexpected {:?}", word),
        }
    }
    machine
}

/// Bit i is set if counter i is odd.
fn parity(counters: &[u32]) -> usize {
    counters
        .iter()
        .enumerate()
        .fold(0, |bits, (i, &n)| bits | ((n as usize & 1) << i))
}

/// All 2^buttons combos, grouped by the parity of what they add. That parity
/// is also the set of lights the combo toggles.
fn combos_by_parity(machine: &Machine) -> Vec<Vec<Combo>> {
    let counters = machine.joltage.len();
    let mut groups: Vec<Vec<Combo>> = (0..1 << counters).map(|_| Vec::new()).collect();
    for pressed in 0u32..1 << machine.buttons.len() {
        let mut added = vec![0; counters];
        for (i, wires) in machine.buttons.iter().enumerate() {
            if pressed & (1 << i) != 0 {
                for &wire in wires {
                    added[wire] += 1;
                }
            }
        }
        groups[parity(&added)].push(Combo {
            presses: pressed.count_ones(),
            added,
        });
    }
    groups
}

/// The fewest presses that raise the counters from zero to exactly `target`.
///
/// Split any solution into the buttons pressed an odd number of times, once
/// each, and the rest. The odd part is a combo with the parity of `target`,
/// and the rest is some solution for half of what remains, pressed twice.
fn fewest_presses(
    target: &[u32],
    combos: &[Vec<Combo>],
    memo: &mut HashMap<Vec<u32>, Option<u32>>,
) -> Option<u32> {
    if target.iter().all(|&n| n == 0) {
        return Some(0);
    }
    if let Some(&known) = memo.get(target) {
        return known;
    }
    let mut best: Option<u32> = None;
    for combo in &combos[parity(target)] {
        if combo.added.iter().zip(target).any(|(add, want)| add > want) {
            continue;
        }
        let half: Vec<u32> = target
            .iter()
            .zip(&combo.added)
            .map(|(want, add)| (want - add) / 2)
            .collect();
        if let Some(rest) = fewest_presses(&half, combos, memo) {
            let presses = combo.presses + 2 * rest;
            if best.is_none_or(|b| presses < b) {
                best = Some(presses);
            }
        }
    }
    memo.insert(target.to_vec(), best);
    best
}

fn main() {
    let path = env::args().nth(1).expect("usage: main <input-file>");
    let input = fs::read_to_string(path).expect("cannot read input");

    let mut part1 = 0;
    let mut part2 = 0;
    for line in input.lines().filter(|line| !line.is_empty()) {
        let machine = parse(line);
        let combos = combos_by_parity(&machine);

        // Pressing a button twice toggles nothing, so some combo is optimal.
        let lights = combos[machine.lights]
            .iter()
            .map(|combo| combo.presses)
            .min();
        part1 += lights.expect("lights cannot be configured");

        let joltage = fewest_presses(&machine.joltage, &combos, &mut HashMap::new());
        part2 += joltage.expect("joltage cannot be configured");
    }
    println!("{part1}");
    println!("{part2}");
}

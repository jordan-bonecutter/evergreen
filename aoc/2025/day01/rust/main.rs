// Advent of Code 2025, day 1: a dial numbered 0..=99 that starts at 50.
use std::{env, fs};

const DIAL: u32 = 100;

/// Returns (rotations that end on 0, clicks that land on 0).
fn solve(input: &str) -> (u32, u32) {
    let mut pos = 50;
    let mut stops_on_zero = 0;
    let mut clicks_on_zero = 0;

    for line in input.lines().filter(|line| !line.is_empty()) {
        let (dir, dist) = line.split_at(1);
        let left = dir == "L";
        let dist: u32 = dist.parse().expect("rotation distance");

        // Measure the position in the direction of travel, so that either
        // direction counts upward and lands on 0 at every multiple of DIAL.
        let start = if left { (DIAL - pos) % DIAL } else { pos };
        let end = start + dist;
        clicks_on_zero += end / DIAL;

        pos = if left {
            (DIAL - end % DIAL) % DIAL
        } else {
            end % DIAL
        };
        if pos == 0 {
            stops_on_zero += 1;
        }
    }
    (stops_on_zero, clicks_on_zero)
}

fn main() {
    let path = env::args().nth(1).expect("usage: main <input-file>");
    let input = fs::read_to_string(path).expect("cannot read input");

    let (part1, part2) = solve(&input);
    println!("{part1}");
    println!("{part2}");
}

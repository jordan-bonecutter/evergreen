// Advent of Code 2025, day 3: the largest number made of `count` digits of a
// line, kept in their original order.
use std::{env, fs};

fn max_joltage(bank: &[u8], count: usize) -> u64 {
    let mut joltage = 0;
    let mut start = 0;
    for remaining in (0..count).rev() {
        // Take the largest digit that still leaves `remaining` digits after
        // it; among equals the earliest one keeps the most options open.
        let end = bank.len() - remaining;
        let mut best = start;
        for i in start + 1..end {
            if bank[i] > bank[best] {
                best = i;
            }
        }
        joltage = joltage * 10 + u64::from(bank[best] - b'0');
        start = best + 1;
    }
    joltage
}

fn main() {
    let path = env::args().nth(1).expect("usage: main <input-file>");
    let input = fs::read_to_string(path).expect("cannot read input");

    let banks: Vec<&[u8]> = input
        .lines()
        .filter(|line| !line.is_empty())
        .map(str::as_bytes)
        .collect();

    let part1: u64 = banks.iter().map(|bank| max_joltage(bank, 2)).sum();
    let part2: u64 = banks.iter().map(|bank| max_joltage(bank, 12)).sum();
    println!("{part1}");
    println!("{part2}");
}

// Advent of Code 2025, day 2: sum the IDs whose digits are one block repeated.
use std::{env, fs};

/// Is `digits` exactly `times` copies of the same block?
fn is_repeated(digits: &[u8], times: usize) -> bool {
    if digits.len() % times != 0 {
        return false;
    }
    let block = &digits[..digits.len() / times];
    digits.chunks(block.len()).all(|chunk| chunk == block)
}

fn parse(input: &str) -> Vec<(u64, u64)> {
    input
        .trim()
        .split(',')
        .map(|range| {
            let (first, last) = range.trim().split_once('-').expect("first-last");
            (
                first.parse().expect("first ID"),
                last.parse().expect("last ID"),
            )
        })
        .collect()
}

fn main() {
    let path = env::args().nth(1).expect("usage: main <input-file>");
    let input = fs::read_to_string(path).expect("cannot read input");

    let mut twice = 0;
    let mut at_least_twice = 0;
    for (first, last) in parse(&input) {
        for id in first..=last {
            let text = id.to_string();
            let digits = text.as_bytes();
            if is_repeated(digits, 2) {
                twice += id;
            }
            if (2..=digits.len()).any(|times| is_repeated(digits, times)) {
                at_least_twice += id;
            }
        }
    }
    println!("{twice}");
    println!("{at_least_twice}");
}

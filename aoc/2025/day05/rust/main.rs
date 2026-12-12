// Advent of Code 2025, day 5: inclusive ID ranges, then a list of IDs.
use std::{env, fs};

type Range = (u64, u64);

fn parse(input: &str) -> (Vec<Range>, Vec<u64>) {
    let (ranges, ids) = input
        .split_once("\n\n")
        .expect("blank line between sections");
    let ranges = ranges
        .lines()
        .map(|line| {
            let (first, last) = line.split_once('-').expect("first-last");
            (
                first.parse().expect("first ID"),
                last.parse().expect("last ID"),
            )
        })
        .collect();
    let ids = ids
        .lines()
        .filter(|line| !line.is_empty())
        .map(|line| line.parse().expect("ID"))
        .collect();
    (ranges, ids)
}

/// Sorts the ranges and joins the ones that overlap, so that no ID is
/// covered twice.
fn merge(mut ranges: Vec<Range>) -> Vec<Range> {
    ranges.sort_unstable();
    let mut merged: Vec<Range> = Vec::new();
    for (first, last) in ranges {
        match merged.last_mut() {
            Some(prev) if first <= prev.1 => prev.1 = prev.1.max(last),
            _ => merged.push((first, last)),
        }
    }
    merged
}

fn main() {
    let path = env::args().nth(1).expect("usage: main <input-file>");
    let input = fs::read_to_string(path).expect("cannot read input");

    let (ranges, ids) = parse(&input);
    let fresh = merge(ranges);

    let part1 = ids
        .iter()
        .filter(|&&id| fresh.iter().any(|&(first, last)| first <= id && id <= last))
        .count();
    let part2: u64 = fresh.iter().map(|&(first, last)| last - first + 1).sum();
    println!("{part1}");
    println!("{part2}");
}

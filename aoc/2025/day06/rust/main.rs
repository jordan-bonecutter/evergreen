// Advent of Code 2025, day 6: a sheet of column-aligned problems. Blank
// character columns separate the problems; the last row holds each
// problem's operator.
use std::{env, fs};

/// Parses the digits among `cells`, ignoring spaces; None if there are none.
fn number(cells: impl Iterator<Item = u8>) -> Option<u64> {
    let mut value = None;
    for cell in cells.filter(u8::is_ascii_digit) {
        value = Some(value.unwrap_or(0) * 10 + u64::from(cell - b'0'));
    }
    value
}

fn apply(operator: u8, numbers: impl Iterator<Item = u64>) -> u64 {
    match operator {
        b'+' => numbers.sum(),
        b'*' => numbers.product(),
        other => panic!("unknown operator {:?}", other as char),
    }
}

fn main() {
    let path = env::args().nth(1).expect("usage: main <input-file>");
    let input = fs::read_to_string(path).expect("cannot read input");

    // Pad every row to the same width: editors like to strip trailing spaces.
    let mut rows: Vec<Vec<u8>> = input
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.as_bytes().to_vec())
        .collect();
    let width = rows.iter().map(Vec::len).max().expect("empty sheet");
    for row in &mut rows {
        row.resize(width, b' ');
    }
    let operators = rows.pop().expect("operator row");

    let is_blank = |col: usize| operators[col] == b' ' && rows.iter().all(|row| row[col] == b' ');

    let mut part1 = 0;
    let mut part2 = 0;
    let mut start = 0;
    while start < width {
        if is_blank(start) {
            start += 1;
            continue;
        }
        // One problem spans the columns start..end.
        let mut end = start;
        while end < width && !is_blank(end) {
            end += 1;
        }
        let operator = operators[start];

        // Part 1: each row of the problem is a number.
        let across = rows
            .iter()
            .filter_map(|row| number(row[start..end].iter().copied()));
        part1 += apply(operator, across);

        // Part 2: each column is a number, most significant digit on top.
        let down = (start..end).filter_map(|col| number(rows.iter().map(|row| row[col])));
        part2 += apply(operator, down);

        start = end;
    }
    println!("{part1}");
    println!("{part2}");
}

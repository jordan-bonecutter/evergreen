// Advent of Code 2025, day 7: a beam falls from `S`; every splitter (`^`) it
// reaches stops it and continues it in the columns to the left and right.
use std::{env, fs};

fn main() {
    let path = env::args().nth(1).expect("usage: main <input-file>");
    let input = fs::read_to_string(path).expect("cannot read input");

    let mut rows = input
        .lines()
        .filter(|line| !line.is_empty())
        .map(str::as_bytes);
    let first = rows.next().expect("empty diagram");
    let start = first
        .iter()
        .position(|&cell| cell == b'S')
        .expect("no S in the first row");

    // paths[col] is the number of distinct ways to arrive in that column of
    // the current row; zero means that no beam is there.
    let mut paths = vec![0u64; first.len()];
    paths[start] = 1;

    let mut splits = 0;
    for row in rows {
        let mut next = vec![0; paths.len()];
        for (col, &count) in paths.iter().enumerate() {
            if count == 0 {
                continue;
            }
            if row[col] == b'^' {
                // Splitters never sit in the outermost columns.
                splits += 1;
                next[col - 1] += count;
                next[col + 1] += count;
            } else {
                next[col] += count;
            }
        }
        paths = next;
    }

    println!("{splits}");
    println!("{}", paths.iter().sum::<u64>());
}

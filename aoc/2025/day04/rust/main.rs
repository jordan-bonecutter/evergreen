// Advent of Code 2025, day 4: rolls of paper (`@`) on a grid; a roll is
// accessible when fewer than four of its eight neighbours are rolls.
use std::{env, fs};

type Grid = Vec<Vec<u8>>;

fn is_roll(grid: &Grid, row: isize, col: isize) -> bool {
    row >= 0
        && col >= 0
        && grid
            .get(row as usize)
            .and_then(|line| line.get(col as usize))
            .is_some_and(|&cell| cell == b'@')
}

fn neighbours(grid: &Grid, row: usize, col: usize) -> usize {
    let (row, col) = (row as isize, col as isize);
    let mut count = 0;
    for dr in -1..=1 {
        for dc in -1..=1 {
            if (dr, dc) != (0, 0) && is_roll(grid, row + dr, col + dc) {
                count += 1;
            }
        }
    }
    count
}

fn accessible(grid: &Grid) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    for (row, line) in grid.iter().enumerate() {
        for (col, &cell) in line.iter().enumerate() {
            if cell == b'@' && neighbours(grid, row, col) < 4 {
                found.push((row, col));
            }
        }
    }
    found
}

fn main() {
    let path = env::args().nth(1).expect("usage: main <input-file>");
    let input = fs::read_to_string(path).expect("cannot read input");

    let mut grid: Grid = input
        .lines()
        .filter(|line| !line.is_empty())
        .map(|line| line.as_bytes().to_vec())
        .collect();

    println!("{}", accessible(&grid).len());

    // Remove every accessible roll, which may free more, until none is left.
    let mut removed = 0;
    loop {
        let rolls = accessible(&grid);
        if rolls.is_empty() {
            break;
        }
        removed += rolls.len();
        for (row, col) in rolls {
            grid[row][col] = b'.';
        }
    }
    println!("{removed}");
}

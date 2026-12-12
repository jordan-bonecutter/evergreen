// Advent of Code 2025, day 9: the largest rectangle with two red tiles as
// opposite corners; in part 2 it must also lie within the loop that the red
// tiles trace out.
use std::{env, fs};

/// Splits one axis into strips so that every coordinate in use is a strip of
/// its own, as is the gap between two of them and the space on either side.
/// Returns the first coordinate of each strip.
fn strips(coords: impl Iterator<Item = i64>) -> Vec<i64> {
    let mut starts: Vec<i64> = coords.flat_map(|c| [c, c + 1]).collect();
    starts.push(i64::MIN);
    starts.sort_unstable();
    starts.dedup();
    starts
}

fn main() {
    let path = env::args().nth(1).expect("usage: main <input-file>");
    let input = fs::read_to_string(path).expect("cannot read input");

    let red: Vec<(i64, i64)> = input
        .lines()
        .filter(|line| !line.is_empty())
        .map(|line| {
            let (x, y) = line.split_once(',').expect("x,y");
            (x.parse().expect("x"), y.parse().expect("y"))
        })
        .collect();

    // Work on a small grid of strips instead of the full floor. A cell of
    // that grid is either entirely inside the loop or entirely outside.
    let xs = strips(red.iter().map(|&(x, _)| x));
    let ys = strips(red.iter().map(|&(_, y)| y));
    let cells: Vec<(usize, usize)> = red
        .iter()
        .map(|(x, y)| (xs.binary_search(x).unwrap(), ys.binary_search(y).unwrap()))
        .collect();

    // Draw the loop: consecutive red tiles share a row or a column.
    let mut wall = vec![vec![false; xs.len()]; ys.len()];
    for (i, &(x1, y1)) in cells.iter().enumerate() {
        let (x2, y2) = cells[(i + 1) % cells.len()];
        for y in y1.min(y2)..=y1.max(y2) {
            for x in x1.min(x2)..=x1.max(x2) {
                wall[y][x] = true;
            }
        }
    }

    // Flood the outside, starting from the corner cell, which lies beyond
    // every red tile.
    let mut outside = vec![vec![false; xs.len()]; ys.len()];
    let mut stack: Vec<(usize, usize)> = vec![(0, 0)];
    outside[0][0] = true;
    while let Some((x, y)) = stack.pop() {
        // Stepping left of or above cell 0 wraps around to a huge index,
        // which the bounds check below rejects like any other.
        let around = [
            (x.wrapping_sub(1), y),
            (x + 1, y),
            (x, y.wrapping_sub(1)),
            (x, y + 1),
        ];
        for (nx, ny) in around {
            if nx < xs.len() && ny < ys.len() && !wall[ny][nx] && !outside[ny][nx] {
                outside[ny][nx] = true;
                stack.push((nx, ny));
            }
        }
    }

    // before[y][x] counts the outside cells above and to the left of (x, y),
    // which gives the number of outside cells in any rectangle in O(1).
    let mut before = vec![vec![0i32; xs.len() + 1]; ys.len() + 1];
    for y in 0..ys.len() {
        for x in 0..xs.len() {
            before[y + 1][x + 1] =
                i32::from(outside[y][x]) + before[y][x + 1] + before[y + 1][x] - before[y][x];
        }
    }

    let mut part1 = 0;
    let mut part2 = 0;
    for a in 0..red.len() {
        for b in a + 1..red.len() {
            let area = ((red[a].0 - red[b].0).abs() + 1) * ((red[a].1 - red[b].1).abs() + 1);
            part1 = part1.max(area);
            if area <= part2 {
                continue;
            }
            let (x1, x2) = (cells[a].0.min(cells[b].0), cells[a].0.max(cells[b].0) + 1);
            let (y1, y2) = (cells[a].1.min(cells[b].1), cells[a].1.max(cells[b].1) + 1);
            if before[y2][x2] - before[y1][x2] - before[y2][x1] + before[y1][x1] == 0 {
                part2 = area;
            }
        }
    }
    println!("{part1}");
    println!("{part2}");
}

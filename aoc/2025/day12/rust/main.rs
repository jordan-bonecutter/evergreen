// Advent of Code 2025, day 12: can a set of small shapes be packed into a
// rectangle? Shapes may be rotated and flipped but must not overlap.
use std::{env, fs};

/// The cells of a shape as (row, col) offsets from its first cell in reading
/// order, which itself comes first, as (0, 0).
type Shape = Vec<(i32, i32)>;

struct Region {
    width: usize,
    height: usize,
    /// How many presents of each kind have to fit.
    counts: Vec<usize>,
}

/// All distinct rotations and mirror images of a shape drawn with `#`.
fn orientations(drawing: &[&str]) -> Vec<Shape> {
    let mut cells: Shape = Vec::new();
    for (row, line) in drawing.iter().enumerate() {
        for (col, cell) in line.bytes().enumerate() {
            if cell == b'#' {
                cells.push((row as i32, col as i32));
            }
        }
    }

    let mut found: Vec<Shape> = Vec::new();
    for _mirror in 0..2 {
        for _turn in 0..4 {
            let mut shape = cells.clone();
            shape.sort_unstable();
            let (row0, col0) = shape[0];
            for cell in &mut shape {
                *cell = (cell.0 - row0, cell.1 - col0);
            }
            if !found.contains(&shape) {
                found.push(shape);
            }
            cells = cells.iter().map(|&(row, col)| (col, -row)).collect();
        }
        cells = cells.iter().map(|&(row, col)| (row, -col)).collect();
    }
    found
}

fn parse(input: &str) -> (Vec<Vec<Shape>>, Vec<Region>) {
    let mut kinds = Vec::new();
    let mut regions = Vec::new();
    for block in input.split("\n\n") {
        let lines: Vec<&str> = block.lines().collect();
        if lines.is_empty() {
            continue;
        }
        if lines[0].ends_with(':') {
            kinds.push(orientations(&lines[1..]));
            continue;
        }
        for line in lines {
            let (size, counts) = line.split_once(':').expect("WxH: counts");
            let (width, height) = size.split_once('x').expect("WxH");
            regions.push(Region {
                width: width.parse().expect("width"),
                height: height.parse().expect("height"),
                counts: counts
                    .split_whitespace()
                    .map(|n| n.parse().expect("count"))
                    .collect(),
            });
        }
    }
    (kinds, regions)
}

struct Packing<'a> {
    kinds: &'a [Vec<Shape>],
    width: usize,
    height: usize,
    used: Vec<bool>,
    /// Presents of each kind that are not placed yet.
    left: Vec<usize>,
}

impl Packing<'_> {
    /// The grid index of every cell of `shape` when its first cell is at
    /// `origin`, or None if one of them is off the grid or taken.
    fn cells(&self, shape: &Shape, origin: usize) -> Option<Vec<usize>> {
        let (row, col) = ((origin / self.width) as i32, (origin % self.width) as i32);
        let mut cells = Vec::with_capacity(shape.len());
        for &(dr, dc) in shape {
            let (r, c) = (row + dr, col + dc);
            if r < 0 || r >= self.height as i32 || c < 0 || c >= self.width as i32 {
                return None;
            }
            let cell = r as usize * self.width + c as usize;
            if self.used[cell] {
                return None;
            }
            cells.push(cell);
        }
        Some(cells)
    }

    /// Fills the grid in reading order. Every cell from `from` on is either
    /// the first cell of some present or stays empty, and at most `spare`
    /// cells may stay empty in total.
    fn place(&mut self, from: usize, spare: usize) -> bool {
        if self.left.iter().all(|&n| n == 0) {
            return true;
        }
        let Some(cell) = (from..self.used.len()).find(|&i| !self.used[i]) else {
            return false;
        };
        let kinds = self.kinds;
        for kind in 0..kinds.len() {
            if self.left[kind] == 0 {
                continue;
            }
            self.left[kind] -= 1;
            for shape in &kinds[kind] {
                let Some(cells) = self.cells(shape, cell) else {
                    continue;
                };
                cells.iter().for_each(|&c| self.used[c] = true);
                if self.place(cell + 1, spare) {
                    return true;
                }
                cells.iter().for_each(|&c| self.used[c] = false);
            }
            self.left[kind] += 1;
        }
        // Later presents start further on, so they cannot cover this cell.
        spare > 0 && self.place(cell + 1, spare - 1)
    }
}

/// The side of the smallest square that holds the shape any way round.
fn bounding_side(shape: &Shape) -> usize {
    let rows = shape.iter().map(|&(row, _)| row);
    let cols = shape.iter().map(|&(_, col)| col);
    let height = rows.clone().max().unwrap() - rows.min().unwrap() + 1;
    let width = cols.clone().max().unwrap() - cols.min().unwrap() + 1;
    height.max(width) as usize
}

fn fits(region: &Region, kinds: &[Vec<Shape>]) -> bool {
    let area = region.width * region.height;
    let needed: usize = region
        .counts
        .iter()
        .zip(kinds)
        .map(|(n, kind)| n * kind[0].len())
        .sum();
    if needed > area {
        return false;
    }

    // If every present can have a square of its own, there is nothing to pack.
    let side = kinds
        .iter()
        .map(|kind| bounding_side(&kind[0]))
        .max()
        .unwrap_or(1);
    let presents: usize = region.counts.iter().sum();
    if presents <= (region.width / side) * (region.height / side) {
        return true;
    }

    let mut packing = Packing {
        kinds,
        width: region.width,
        height: region.height,
        used: vec![false; area],
        left: region.counts.clone(),
    };
    packing.place(0, area - needed)
}

fn main() {
    let path = env::args().nth(1).expect("usage: main <input-file>");
    let input = fs::read_to_string(path).expect("cannot read input");

    let (kinds, regions) = parse(&input);
    let fitting = regions.iter().filter(|region| fits(region, &kinds)).count();
    println!("{fitting}");
}

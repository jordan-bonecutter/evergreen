// Advent of Code 2025, day 8: join points in 3D into circuits, closest pair
// first (Kruskal's algorithm with a union-find).
use std::{env, fs};

struct Circuits {
    parent: Vec<usize>,
    size: Vec<usize>,
    count: usize,
}

impl Circuits {
    fn new(n: usize) -> Self {
        Circuits {
            parent: (0..n).collect(),
            size: vec![1; n],
            count: n,
        }
    }

    fn find(&mut self, mut x: usize) -> usize {
        while self.parent[x] != x {
            self.parent[x] = self.parent[self.parent[x]];
            x = self.parent[x];
        }
        x
    }

    /// Joins the circuits of `a` and `b`; false if they already were one.
    fn union(&mut self, a: usize, b: usize) -> bool {
        let (mut a, mut b) = (self.find(a), self.find(b));
        if a == b {
            return false;
        }
        if self.size[a] < self.size[b] {
            (a, b) = (b, a);
        }
        self.parent[b] = a;
        self.size[a] += self.size[b];
        self.count -= 1;
        true
    }

    /// The sizes of all circuits, largest first.
    fn sizes(&self) -> Vec<usize> {
        let mut sizes: Vec<usize> = (0..self.parent.len())
            .filter(|&x| self.parent[x] == x)
            .map(|x| self.size[x])
            .collect();
        sizes.sort_unstable_by(|a, b| b.cmp(a));
        sizes
    }
}

fn main() {
    let path = env::args().nth(1).expect("usage: main <input-file>");
    let input = fs::read_to_string(path).expect("cannot read input");

    let boxes: Vec<[i64; 3]> = input
        .lines()
        .filter(|line| !line.is_empty())
        .map(|line| {
            let coords: Vec<i64> = line
                .split(',')
                .map(|n| n.parse().expect("coordinate"))
                .collect();
            [coords[0], coords[1], coords[2]]
        })
        .collect();

    // All pairs, closest first. Squared distances order the same as distances.
    let mut pairs = Vec::new();
    for a in 0..boxes.len() {
        for b in a + 1..boxes.len() {
            let dist2: i64 = (0..3).map(|k| (boxes[a][k] - boxes[b][k]).pow(2)).sum();
            pairs.push((dist2, a, b));
        }
    }
    pairs.sort_unstable();

    // The puzzle asks about the first 1000 pairs, but its 20-box example
    // about the first 10.
    let limit = if boxes.len() == 20 { 10 } else { 1000 };

    let mut circuits = Circuits::new(boxes.len());
    let mut part1 = 0;
    let mut part2 = 0;
    for (done, &(_, a, b)) in pairs.iter().enumerate() {
        if done == limit {
            part1 = circuits.sizes().iter().take(3).product();
        }
        if circuits.union(a, b) && circuits.count == 1 {
            part2 = boxes[a][0] * boxes[b][0];
            break;
        }
    }
    println!("{part1}");
    println!("{part2}");
}

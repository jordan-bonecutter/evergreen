// Advent of Code 2025, day 11: count the paths through a directed graph
// without cycles.
use std::collections::HashMap;
use std::{env, fs};

type Graph<'a> = HashMap<&'a str, Vec<&'a str>>;

fn count<'a>(graph: &Graph<'a>, from: &'a str, to: &str, memo: &mut HashMap<&'a str, u64>) -> u64 {
    if from == to {
        return 1;
    }
    if let Some(&known) = memo.get(from) {
        return known;
    }
    let mut paths = 0;
    if let Some(outputs) = graph.get(from) {
        for &next in outputs {
            paths += count(graph, next, to, memo);
        }
    }
    memo.insert(from, paths);
    paths
}

/// The number of distinct paths from `from` to `to`.
fn paths<'a>(graph: &Graph<'a>, from: &'a str, to: &str) -> u64 {
    count(graph, from, to, &mut HashMap::new())
}

fn main() {
    let path = env::args().nth(1).expect("usage: main <input-file>");
    let input = fs::read_to_string(path).expect("cannot read input");

    let mut graph = Graph::new();
    for line in input.lines().filter(|line| !line.is_empty()) {
        let (device, outputs) = line.split_once(':').expect("device: outputs");
        graph.insert(device, outputs.split_whitespace().collect());
    }

    println!("{}", paths(&graph, "you", "out"));

    // A path through both `dac` and `fft` visits them in one of two orders,
    // and each leg of it can be chosen independently of the others.
    let dac_first =
        paths(&graph, "svr", "dac") * paths(&graph, "dac", "fft") * paths(&graph, "fft", "out");
    let fft_first =
        paths(&graph, "svr", "fft") * paths(&graph, "fft", "dac") * paths(&graph, "dac", "out");
    println!("{}", dac_first + fft_first);
}

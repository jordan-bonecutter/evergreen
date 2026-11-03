use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use evergreen::model::resolve::resolve;
use evergreen::program::loader::Module;
use evergreen::source::FileId;
use evergreen::syntax::parse_module;

fn shape(text: &str) -> String {
    let module = parse_module(FileId(0), text).expect("source parses");
    let dump = format!("{module:?}");
    let mut out = String::new();
    let mut rest = dump.as_str();
    while let Some(start) = rest.find("Span {") {
        out.push_str(&rest[..start]);
        let end = rest[start..].find('}').expect("span closes") + start + 1;
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

fn selfhost_output(source: &str, flag: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut child = Command::new(env!("CARGO_BIN_EXE_evg"))
        .arg("run")
        .arg(root.join("selfhost"))
        .arg("--target")
        .arg(root.join("targets/x86_64.evg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("evg runs");
    child.stdin.take().expect("stdin").write_all(format!("{flag}\n{source}").as_bytes()).expect("write source");
    let output = child.wait_with_output().expect("selfhost runs");
    assert!(output.status.success(), "selfhost failed: {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).expect("printed source is UTF-8")
}

#[test]
fn selfhost_parser_round_trips_std_and_examples() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for file in ["std/vec/vec.evg", "std/map/map.evg", "std/str/str.evg", "std/alloc/alloc.evg", "examples/tokens.evg", "examples/utf8.evg", "selfhost/parser.evg"] {
        let source = std::fs::read_to_string(root.join(file)).expect("source file");
        let printed = selfhost_output(&source, "print");
        assert_eq!(shape(&printed), shape(&source), "{file} changed shape through the self-hosted parser and printer:\n{printed}");
    }
}

const PROGRAM: &str = "
tag Marker;

trait Measure {
    method& size() -> usize;
}

type Pair<T, U = usize> = struct {
    first: T;
    second: U;
} where {
    fact ordered = self.second >= 0;
}

type Shape = pattern {
    Dot,
    Line(usize),
};

impl<T> Pair<T, usize> {
    const LIMIT: usize = 3;

    pub fn make(first: T) -> Self {
        Self {first: first, second: 1}
    }
}

impl Measure for Shape {
    method& size() -> usize {
        if *self is Line { 1 } else { 0 }
    }
}

prop small(x, bound) = x < bound;

const START: usize = 7;

fn main() -> usize
    where small(START, 10)
{
    START
}
";

#[test]
fn selfhost_resolver_agrees_with_the_rust_resolver() {
    let source = format!("{}\n{}", include_str!("../targets/x86_64.evg"), PROGRAM);
    let module = parse_module(FileId(0), &source).expect("program parses");
    let program = resolve(vec![Module { path: vec!["main".to_owned()], items: module.items, span: None }]).expect("program resolves");
    let expected = format!("types: {}, functions: {}, traits: {}, impls: {}\n", program.types.len(), program.fns.len(), program.traits.len(), program.impls.len());
    assert_eq!(selfhost_output(&source, "resolve"), expected);
}

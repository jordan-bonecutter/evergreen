use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;

use evergreen::driver::{load, Options};
use evergreen::source::FileId;
use evergreen::syntax::parse_module;

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn scratch(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("evg-selfhost-{}-{name}", std::process::id()))
}

fn text(path: &Path) -> String {
    path.to_str().expect("path is UTF-8").to_owned()
}

fn stage1() -> &'static Path {
    static STAGE1: OnceLock<PathBuf> = OnceLock::new();
    STAGE1.get_or_init(|| {
        let output = scratch("stage1");
        let status = Command::new(env!("CARGO_BIN_EXE_evg")).current_dir(root()).args(["build", "selfhost", "--target", "targets/x86_64.evg", "-o"]).arg(&output).status().expect("evg runs");
        assert!(status.success(), "the Rust compiler builds the self-hosted compiler");
        output
    })
}

fn run(compiler: &Path, args: &[&str]) -> Output {
    Command::new(compiler).current_dir(root()).args(args).output().expect("the self-hosted compiler runs")
}

fn succeed(compiler: &Path, args: &[&str]) -> String {
    let output = run(compiler, args);
    assert!(output.status.success(), "{} {args:?} failed: {}", compiler.display(), String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stderr), "", "{args:?} reported something");
    String::from_utf8(output.stdout).expect("output is UTF-8")
}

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

#[test]
fn selfhost_parser_round_trips_std_and_examples() {
    for file in ["std/vec/vec.evg", "std/map/map.evg", "std/str/str.evg", "std/alloc/alloc.evg", "examples/tokens.evg", "examples/utf8.evg", "selfhost/parser.evg"] {
        let source = std::fs::read_to_string(root().join(file)).expect("source file");
        let printed = succeed(stage1(), &["print", file]);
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
    let program = scratch("program.evg");
    std::fs::write(&program, PROGRAM).expect("write program");
    let options = Options { root: program.clone(), std: root().join("std"), target: root().join("targets/x86_64.evg") };
    let (_, resolved) = load(&options);
    let resolved = resolved.expect("program resolves");
    let expected = format!("types: {}, functions: {}, traits: {}, impls: {}\n", resolved.types.len(), resolved.fns.len(), resolved.traits.len(), resolved.impls.len());
    let reported = succeed(stage1(), &["resolve", &text(&program)]);
    let _ = std::fs::remove_file(&program);
    assert_eq!(reported, expected);
}

#[test]
fn selfhost_compiler_builds_examples_that_run() {
    for (file, code, expected) in [("examples/hello.evg", 0, "Hello, Evergreen\n"), ("examples/vec.evg", 5, ""), ("examples/map.evg", 0, ""), ("examples/threads.evg", 0, "seen: 100\n"), ("examples/volatile.evg", 0, "five\n")] {
        let output = scratch(&file.replace('/', "-"));
        succeed(stage1(), &["build", file, "-o", &text(&output)]);
        let run = Command::new(&output).output().expect("built program runs");
        let _ = std::fs::remove_file(&output);
        assert_eq!(run.status.code(), Some(code), "{file} exited with {:?}", run.status);
        assert_eq!(String::from_utf8_lossy(&run.stdout), expected, "{file} printed something else");
    }
}

#[test]
fn selfhost_compiler_reaches_a_fixed_point() {
    let stage2 = scratch("stage2");
    succeed(stage1(), &["build", "selfhost", "-o", &text(&stage2)]);
    let hello = scratch("hello");
    succeed(&stage2, &["build", "examples/hello.evg", "-o", &text(&hello)]);
    let run = Command::new(&hello).output().expect("hello runs");
    assert_eq!(String::from_utf8_lossy(&run.stdout), "Hello, Evergreen\n");
    let stage3 = scratch("stage3");
    succeed(&stage2, &["build", "selfhost", "-o", &text(&stage3)]);
    assert_eq!(std::fs::read(&stage2).expect("stage2"), std::fs::read(&stage3).expect("stage3"), "stage 2 and stage 3 differ");
    for file in [stage2, hello, stage3] {
        let _ = std::fs::remove_file(file);
    }
}

#[test]
fn selfhost_prover_agrees_with_the_rust_prover() {
    let dump = scratch("obligations");
    let _ = std::fs::remove_file(&dump);
    let status = Command::new(env!("CARGO_BIN_EXE_evg"))
        .current_dir(root())
        .args(["check", "examples/vec.evg", "--target", "targets/x86_64.evg"])
        .env("EVG_NO_CACHE", "1")
        .env("EVG_OBLIGATIONS", &dump)
        .status()
        .expect("evg runs");
    assert!(status.success(), "the Rust checker accepts the vec example");
    let obligations = std::fs::read_to_string(&dump).expect("obligation dump");
    let expected: Vec<bool> = obligations.lines().filter_map(|l| l.strip_prefix("result ")).map(|r| r == "proved").collect();
    assert!(expected.len() > 100, "the dump has obligations");
    let replay = succeed(stage1(), &["proofs", &text(&dump)]);
    let _ = std::fs::remove_file(&dump);
    let got: Vec<bool> = replay.lines().map(|l| l == "proved").collect();
    assert_eq!(got.len(), expected.len(), "one verdict per obligation");
    let disagreements: Vec<usize> = (0..expected.len()).filter(|k| expected[*k] != got[*k]).collect();
    assert!(disagreements.is_empty(), "verdicts differ at obligations {disagreements:?}");
}

fn without_symbol_numbers(message: &str) -> String {
    let mut out = String::new();
    let mut skipping = false;
    for c in message.chars() {
        skipping = (skipping && c.is_ascii_digit()) || c == '#';
        if !skipping {
            out.push(c);
        }
    }
    out
}

fn rust_report(file: &str) -> (Vec<(String, u32)>, usize) {
    let options = Options { root: root().join(file), std: root().join("std"), target: root().join("targets/x86_64.evg") };
    let (_, program) = load(&options);
    let report = evergreen::check::check_program(&program.expect("program resolves"));
    let diagnostics = report.diagnostics.iter().map(|d| (without_symbol_numbers(&d.message), d.span.map_or(0, |s| s.start))).collect();
    (diagnostics, report.obligations)
}

fn reported_diagnostics(stderr: &str) -> Vec<(String, u32)> {
    stderr
        .lines()
        .map(|line| {
            let line = line.strip_prefix("evg: ").expect("diagnostic line");
            line.rsplit_once(" at byte ").map_or((without_symbol_numbers(line), 0), |(message, at)| (without_symbol_numbers(message), at.parse().expect("byte offset")))
        })
        .collect()
}

#[test]
fn selfhost_checker_agrees_with_the_rust_checker() {
    for file in ["examples/vec.evg", "examples/map.evg", "examples/contracts.evg", "examples/bad/precondition.evg", "examples/bad/bounds.evg", "examples/bad/frame.evg", "examples/bad/conformance.evg", "examples/bad/spec_call.evg"] {
        let (expected, obligations) = rust_report(file);
        let output = run(stage1(), &["check", file, "--target", "targets/x86_64.evg"]);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(reported_diagnostics(&stderr), expected, "{file} diagnostics differ");
        assert_eq!(String::from_utf8_lossy(&output.stdout), format!("obligations: {obligations}\n"), "{file} obligation count differs");
        assert_eq!(output.status.success(), expected.is_empty(), "{file} exit status");
    }
}

#[test]
fn selfhost_checker_forgets_volatile_values() {
    let output = run(stage1(), &["check", "examples/bad/volatile_fact.evg", "--target", "targets/x86_64.evg"]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("cannot prove fact"), "{stderr}");
}

#[test]
fn selfhost_compiler_reports_bad_invocations() {
    let missing = run(stage1(), &["resolve", "nope.evg"]);
    assert_eq!(missing.status.code(), Some(1));
    assert_eq!(String::from_utf8_lossy(&missing.stderr), "evg: cannot read nope.evg\n");
    let usage = run(stage1(), &[]);
    assert_eq!(usage.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&usage.stderr).starts_with("usage: evg "));
}

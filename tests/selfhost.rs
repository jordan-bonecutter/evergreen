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

fn embedded_sections(target: &str) -> String {
    let mut modules: Vec<(Vec<String>, String)> = Vec::new();
    for (name, text) in evergreen::driver::embedded::FILES {
        let parts: Vec<&str> = name.trim_end_matches(".evg").split('/').collect();
        let path: Vec<String> = match parts.as_slice() {
            ["targets", stem] if *stem == target => vec!["target".to_owned()],
            ["targets", _] => continue,
            ["std", "sys", stem] if *stem != target => continue,
            [directories @ .., _] => directories.iter().map(|d| (*d).to_owned()).collect(),
            [] => continue,
        };
        match modules.iter_mut().find(|(p, _)| *p == path) {
            Some((_, source)) => {
                source.push('\n');
                source.push_str(text);
            }
            None => modules.push((path, (*text).to_owned())),
        }
    }
    let mut paths: Vec<Vec<String>> = Vec::new();
    for (path, _) in &modules {
        for end in 1..=path.len() {
            if !paths.contains(&path[..end].to_vec()) {
                paths.push(path[..end].to_vec());
            }
        }
    }
    paths.sort();
    let mut out = String::new();
    for path in paths {
        let source = modules.iter().find(|(p, _)| *p == path).map(|(_, s)| s.as_str()).unwrap_or("");
        out.push_str(&format!("== {}\n{source}\n", path.join("::")));
    }
    out
}

#[test]
fn selfhost_resolver_agrees_on_the_standard_library() {
    let (_, program) = evergreen::driver::load_embedded(PROGRAM, "x86_64");
    let program = program.expect("program resolves");
    let expected = format!("types: {}, functions: {}, traits: {}, impls: {}\n", program.types.len(), program.fns.len(), program.traits.len(), program.impls.len());
    let input = format!("{}== main\n{PROGRAM}", embedded_sections("x86_64"));
    assert_eq!(selfhost_output(&input, "resolve"), expected);
}

#[test]
fn selfhost_assembler_emits_a_runnable_program() {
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
    child.stdin.take().expect("stdin").write_all(b"assemble\n").expect("write command");
    let output = child.wait_with_output().expect("selfhost runs");
    assert!(output.status.success(), "selfhost failed: {}", String::from_utf8_lossy(&output.stderr));
    let path = std::env::temp_dir().join(format!("evg-selfhost-assemble-{}", std::process::id()));
    std::fs::write(&path, &output.stdout).expect("write image");
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    let status = Command::new(&path).status().expect("image runs");
    let _ = std::fs::remove_file(&path);
    assert_eq!(status.code(), Some(42));
}

#[test]
fn selfhost_compiler_builds_examples_that_run() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for (file, code, expected) in [("examples/hello.evg", 0, "Hello, Evergreen\n"), ("examples/vec.evg", 5, ""), ("examples/map.evg", 0, "")] {
        let source = std::fs::read_to_string(root.join(file)).expect("example");
        let output = std::env::temp_dir().join(format!("evg-selfhost-build-{}-{}", std::process::id(), file.replace('/', "-")));
        let input = format!("{}== main\n{source}", embedded_sections("x86_64"));
        let stderr = selfhost_output(&input, &format!("build {}", output.display()));
        assert_eq!(stderr, "", "self-hosted compiler reported: {stderr}");
        let run = Command::new(&output).output().expect("built program runs");
        let _ = std::fs::remove_file(&output);
        assert_eq!(run.status.code(), Some(code), "{file} exited with {:?}", run.status);
        assert_eq!(String::from_utf8_lossy(&run.stdout), expected, "{file} printed something else");
    }
}

fn selfhost_sources() -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files: Vec<_> = std::fs::read_dir(root.join("selfhost")).expect("selfhost dir").flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "evg")).collect();
    files.sort();
    files.iter().map(|f| std::fs::read_to_string(f).expect("source")).collect::<Vec<_>>().join("\n")
}

fn build_with(compiler: &Path, output: &Path, source: &str) {
    let mut child = Command::new(compiler).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().expect("compiler runs");
    let input = format!("build {}\n{}== main\n{source}", output.display(), embedded_sections("x86_64"));
    child.stdin.take().expect("stdin").write_all(input.as_bytes()).expect("write source");
    let result = child.wait_with_output().expect("compiler finishes");
    assert!(result.status.success(), "{} failed: {}", compiler.display(), String::from_utf8_lossy(&result.stderr));
}

#[test]
fn selfhost_compiler_reaches_a_fixed_point() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = std::env::temp_dir().join(format!("evg-bootstrap-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let stage1 = dir.join("stage1");
    let status = Command::new(env!("CARGO_BIN_EXE_evg")).arg("build").arg(root.join("selfhost")).arg("--target").arg(root.join("targets/x86_64.evg")).arg("-o").arg(&stage1).status().expect("evg runs");
    assert!(status.success(), "the Rust compiler builds the self-hosted compiler");
    let sources = selfhost_sources();
    let stage2 = dir.join("stage2");
    build_with(&stage1, &stage2, &sources);
    let hello = dir.join("hello");
    build_with(&stage2, &hello, &std::fs::read_to_string(root.join("examples/hello.evg")).expect("hello"));
    let run = Command::new(&hello).output().expect("hello runs");
    assert_eq!(String::from_utf8_lossy(&run.stdout), "Hello, Evergreen\n");
    let stage3 = dir.join("stage3");
    build_with(&stage2, &stage3, &sources);
    assert_eq!(std::fs::read(&stage2).expect("stage2"), std::fs::read(&stage3).expect("stage3"), "stage 2 and stage 3 differ");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn selfhost_prover_agrees_with_the_rust_prover() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dump = std::env::temp_dir().join(format!("evg-obligations-{}", std::process::id()));
    let _ = std::fs::remove_file(&dump);
    let status = Command::new(env!("CARGO_BIN_EXE_evg"))
        .arg("check")
        .arg(root.join("examples/vec.evg"))
        .arg("--target")
        .arg(root.join("targets/x86_64.evg"))
        .env("EVG_NO_CACHE", "1")
        .env("EVG_OBLIGATIONS", &dump)
        .status()
        .expect("evg runs");
    assert!(status.success(), "the Rust checker accepts the vec example");
    let obligations = std::fs::read_to_string(&dump).expect("obligation dump");
    let _ = std::fs::remove_file(&dump);
    let expected: Vec<bool> = obligations.lines().filter_map(|l| l.strip_prefix("result ")).map(|r| r == "proved").collect();
    assert!(expected.len() > 100, "the dump has obligations");
    let replay = selfhost_output(&obligations, "proofs");
    let got: Vec<bool> = replay.lines().map(|l| l == "proved").collect();
    assert_eq!(got.len(), expected.len(), "one verdict per obligation");
    let disagreements: Vec<usize> = (0..expected.len()).filter(|k| expected[*k] != got[*k]).collect();
    assert!(disagreements.is_empty(), "verdicts differ at obligations {disagreements:?}");
}

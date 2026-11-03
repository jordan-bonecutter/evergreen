use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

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

fn printed_by_selfhost(source: &str) -> String {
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
    child.stdin.take().expect("stdin").write_all(source.as_bytes()).expect("write source");
    let output = child.wait_with_output().expect("selfhost runs");
    assert!(output.status.success(), "selfhost failed: {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).expect("printed source is UTF-8")
}

#[test]
fn selfhost_parser_round_trips_std_and_examples() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for file in ["std/vec/vec.evg", "std/map/map.evg", "std/str/str.evg", "std/alloc/alloc.evg", "examples/tokens.evg", "examples/utf8.evg", "selfhost/parser.evg"] {
        let source = std::fs::read_to_string(root.join(file)).expect("source file");
        let printed = printed_by_selfhost(&source);
        assert_eq!(shape(&printed), shape(&source), "{file} changed shape through the self-hosted parser and printer:\n{printed}");
    }
}

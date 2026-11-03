use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use evergreen::syntax::ast::ItemKind;
use evergreen::syntax::parse_module;

#[test]
fn selfhost_parser_agrees_with_the_rust_parser() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let source = std::fs::read_to_string(root.join("std/vec/vec.evg")).expect("vec.evg");
    let module = parse_module(evergreen::source::FileId(0), &source).expect("vec.evg parses");
    let count = |pred: fn(&ItemKind) -> bool| module.items.iter().filter(|i| pred(&i.kind)).count();
    let expected = format!(
        "items: {}, functions: {}, types: {}, impls: {}\n",
        module.items.len(),
        count(|k| matches!(k, ItemKind::Fn(_))),
        count(|k| matches!(k, ItemKind::Type(_))),
        count(|k| matches!(k, ItemKind::Impl(_)))
    );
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
    assert_eq!(String::from_utf8_lossy(&output.stdout), expected);
}

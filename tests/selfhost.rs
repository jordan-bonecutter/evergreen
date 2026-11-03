use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use evergreen::syntax::lexer::{lex, Token};

#[test]
fn selfhost_lexer_agrees_with_the_rust_lexer() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let source = std::fs::read_to_string(root.join("std/vec/vec.evg")).expect("vec.evg");
    let tokens = lex(evergreen::source::FileId(0), &source).expect("vec.evg lexes");
    let count = |pred: fn(&Token) -> bool| tokens.iter().filter(|t| pred(&t.token)).count();
    let expected = format!(
        "tokens: {}, identifiers: {}, integers: {}, strings: {}\n",
        tokens.len(),
        count(|t| matches!(t, Token::Ident(_))),
        count(|t| matches!(t, Token::Integer(_))),
        count(|t| matches!(t, Token::Str(_)))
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

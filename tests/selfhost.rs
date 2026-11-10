use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use evergreen::source::FileId;
use evergreen::syntax::parse_module;

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn native() -> bool {
    root().join("platforms").join(std::env::consts::OS).join(std::env::consts::ARCH).is_dir()
}

fn stage1() -> &'static Path {
    static STAGE1: OnceLock<PathBuf> = OnceLock::new();
    STAGE1.get_or_init(|| {
        let output = std::env::temp_dir().join(format!("evg-selfhost-{}-stage1", std::process::id()));
        let target = format!("{}-{}", std::env::consts::ARCH, std::env::consts::OS);
        let status = Command::new(env!("CARGO_BIN_EXE_evg")).current_dir(root()).args(["build", "selfhost", "--target", &target, "-o"]).arg(&output).status().expect("evg runs");
        assert!(status.success(), "the Rust compiler builds the self-hosted compiler");
        output
    })
}

fn sources(directory: &Path, found: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(directory).expect("a source directory").flatten().map(|entry| entry.path()).collect();
    entries.sort();
    for entry in entries {
        if entry.is_dir() {
            sources(&entry, found);
        } else if entry.extension().is_some_and(|extension| extension == "evg") {
            found.push(entry);
        }
    }
}

fn shape(text: &str) -> Result<String, String> {
    let module = parse_module(FileId(0), text).map_err(|diagnostic| diagnostic.message)?;
    let dump = format!("{module:?}");
    let mut out = String::new();
    let mut rest = dump.as_str();
    while let Some(start) = rest.find("Span {") {
        out.push_str(&rest[..start]);
        let end = rest[start..].find('}').expect("span closes") + start + 1;
        rest = &rest[end..];
    }
    out.push_str(rest);
    Ok(out)
}

#[test]
fn the_self_hosted_parser_agrees_with_the_rust_parser_on_every_source_file() {
    if !native() {
        return;
    }
    let mut files = Vec::new();
    for directory in ["core", "machines", "platforms", "std", "examples", "selfhost"] {
        sources(&root().join(directory), &mut files);
    }
    let mut failures = Vec::new();
    for file in &files {
        let source = std::fs::read_to_string(file).expect("a source file");
        let output = Command::new(stage1()).arg("print").arg(file).output().expect("the self-hosted compiler runs");
        let printed = String::from_utf8_lossy(&output.stdout).into_owned();
        let name = file.strip_prefix(root()).expect("a file in the repository").display().to_string();
        if !output.status.success() {
            failures.push(format!("{name}: {}", String::from_utf8_lossy(&output.stderr).trim()));
        } else if shape(&printed) != shape(&source) {
            failures.push(format!("{name}: printed back differently"));
        }
    }
    assert!(failures.is_empty(), "{} of {} files disagree:\n{}", failures.len(), files.len(), failures.join("\n"));
}

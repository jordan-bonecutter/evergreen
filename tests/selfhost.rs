use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use evergreen::driver::{Options, load};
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

fn resolved_by_rust(program: &str, machine: &str, platform: &str) -> Vec<String> {
    let options = Options { root: root().join(program), std: root().join("std"), machine: root().join("machines").join(machine), platform: root().join("platforms").join(platform) };
    let (_, resolved) = load(&options);
    let program = resolved.unwrap_or_else(|diagnostic| panic!("the Rust resolver accepts the program: {}", diagnostic.message));
    let world = &program.world;
    let counts = [
        format!("types: {}, functions: {}, traits: {}, impls: {}", program.types.len(), program.fns.len(), program.traits.len(), program.impls.len()),
        format!("ideal functions: {}, constants: {}, traits: {}, impls: {}, types: {}, made: {}", world.functions.len(), world.constants.len(), world.traits.len(), world.impls.len(), world.types.len(), world.made.len()),
        format!("pointer: {}", program.pointer),
    ];
    let signatures = program.fns.iter().map(|decl| {
        let params: Vec<String> = decl.params.iter().map(|param| program.type_name(&param.ty)).collect();
        format!("{}::{}({}) -> {}", program.module_path(decl.module), decl.name, params.join(", "), program.type_name(&decl.ret))
    });
    let mut lines: Vec<String> = counts.into_iter().chain(signatures).collect();
    lines.sort();
    lines
}

fn resolved_by_stage1(program: &str, machine: &str, platform: &str) -> Vec<String> {
    let target = format!("{machine}-{platform}");
    let output = Command::new(stage1()).current_dir(root()).args(["resolve", program, "--target", &target]).output().expect("the self-hosted compiler runs");
    assert!(output.status.success(), "stage1 resolve {program} for {target} failed: {}", String::from_utf8_lossy(&output.stderr));
    let mut lines: Vec<String> = String::from_utf8_lossy(&output.stdout).lines().map(str::to_owned).collect();
    lines.sort();
    lines
}

#[test]
fn the_self_hosted_resolver_agrees_with_the_rust_resolver() {
    if !native() {
        return;
    }
    for (program, machine, platform) in [("examples/vec.evg", "x86_64", "linux"), ("examples/map.evg", "aarch64", "linux"), ("examples/files.evg", "x86_64", "windows"), ("examples/floats.evg", "wasm32", "web"), ("examples/ideal_names.evg", "cil", "dotnet"), ("selfhost", "x86_64", "linux")] {
        let (rust, stage1) = (resolved_by_rust(program, machine, platform), resolved_by_stage1(program, machine, platform));
        let missing: Vec<&String> = rust.iter().filter(|line| !stage1.contains(line)).take(12).collect();
        let extra: Vec<&String> = stage1.iter().filter(|line| !rust.contains(line)).take(12).collect();
        assert!(rust == stage1, "{program} for {machine}-{platform}: {} lines from Rust, {} from stage1\nonly Rust: {missing:#?}\nonly stage1: {extra:#?}", rust.len(), stage1.len());
    }
}

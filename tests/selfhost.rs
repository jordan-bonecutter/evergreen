use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use evergreen::diagnostics::Diagnostic;
use evergreen::driver::{Options, load};
use evergreen::ideal::eval::Evaluator;
use evergreen::ideal::value::Value;
use evergreen::ideal::world::functions;
use evergreen::source::{FileId, Span};
use evergreen::syntax::ast::FnBody;
use num_bigint::BigInt;
use num_rational::BigRational;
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

const WHOLE: [&str; 20] = [
    "1", "127", "128", "129", "255", "256", "32768", "65535", "65536", "2147483647", "2147483648", "2147483649", "4294967295", "4294967296", "9223372036854775807", "9223372036854775808",
    "9223372036854775809", "18446744073709551615", "18446744073709551616", "81985529216486895",
];

const FRACTIONS: [(&str, u32, u32); 13] = [
    ("5", 0, 1),
    ("1", 0, 1),
    ("15", 0, 1),
    ("3", 0, 0),
    ("16777217", 0, 0),
    ("9007199254740993", 0, 0),
    ("34028235", 31, 0),
    ("1", 39, 0),
    ("1", 0, 46),
    ("17976931348623157", 292, 0),
    ("5", 0, 324),
    ("2", 0, 324),
    ("1", 400, 0),
];

fn whole(digits: &str) -> BigInt {
    digits.parse().expect("a whole number")
}

fn samples(kind: &str) -> Vec<Value> {
    let ten = || BigInt::from(10);
    match kind {
        "Boolean" => vec![Value::Boolean(false), Value::Boolean(true)],
        "Char" => ['a', 'é', '€', '😀'].into_iter().map(Value::Char).collect(),
        "Integer" => std::iter::once(Value::integer(0)).chain(WHOLE.iter().flat_map(|digits| [Value::Integer(whole(digits)), Value::Integer(-whole(digits))])).collect(),
        _ => [BigRational::from_integer(BigInt::from(0)), BigRational::new(BigInt::from(1), BigInt::from(3))]
            .into_iter()
            .chain(FRACTIONS.iter().flat_map(|(digits, up, down)| {
                let value = BigRational::new(whole(digits) * ten().pow(*up), ten().pow(*down));
                [value.clone(), -value]
            }))
            .map(Value::Rational)
            .collect(),
    }
}

fn outcome(line: String, result: Result<Value, Diagnostic>) -> String {
    match result {
        Ok(value) => format!("{line} = {}", value.show()),
        Err(diagnostic) => format!("{line} ! {}", diagnostic.message),
    }
}

fn evaluated_by_rust(program: &str, machine: &str, platform: &str) -> Vec<String> {
    let options = Options { root: root().join(program), std: root().join("std"), machine: root().join("machines").join(machine), platform: root().join("platforms").join(platform) };
    let (_, resolved) = load(&options);
    let program = resolved.unwrap_or_else(|diagnostic| panic!("the Rust resolver accepts the program: {}", diagnostic.message));
    let world = &program.world;
    let evaluator = Evaluator::new(world);
    let span = Span::new(FileId(0), 0, 0);
    let mut lines = Vec::new();
    for name in world.made.keys() {
        lines.push(match evaluator.layout(name, span) {
            Ok(layout) => format!("made {name}: size {}, alignment {} = ()", layout.size, layout.alignment),
            Err(diagnostic) => format!("made {name}: size 0, alignment 0 ! {}", diagnostic.message),
        });
        let kinds: &[&str] = match world.literal_kind(name) {
            Some("Rational") => &["Rational", "Integer"],
            Some("Boolean") => &["Boolean"],
            Some("Integer") => &["Integer"],
            Some("Char") => &["Char"],
            _ => &[],
        };
        for kind in kinds {
            for sample in samples(kind) {
                let written = evaluator.literal(name, &sample, span);
                lines.push(outcome(format!("literal {name} {}", sample.show()), written.clone().map(|bytes| Value::bytes(&bytes))));
                if let Ok(bytes) = written {
                    lines.push(outcome(format!("read {name} {}", Value::bytes(&bytes).show()), evaluator.ideal(name, &bytes, kind, span)));
                }
            }
        }
    }
    lines.extend(world.constants.keys().map(|name| outcome(format!("constant {name}"), evaluator.constant(name, span))));
    lines.extend(world.associated.keys().map(|(owner, name)| outcome(format!("written {owner}::{name}"), evaluator.written(owner, name, span).map(|value| value.unwrap_or(Value::Unit)))));
    for decl in world.inhabited() {
        for function in functions(decl).filter(|function| function.params.is_empty() && matches!(function.body, FnBody::Block(_))) {
            lines.push(outcome(format!("machine {}", function.name.name), evaluator.call(function, Some(decl), Vec::new(), span)));
        }
    }
    let registers = match evaluator.machine("registers", Vec::new()) {
        Ok(Value::List(registers)) => (*registers).clone(),
        _ => Vec::new(),
    };
    let made: Vec<&String> = world.made.keys().collect();
    for (decl, registration) in program.fns.iter().filter_map(|decl| decl.op.as_ref().map(|registration| (decl, registration))) {
        let emitter = registration.emitter.segments.last().expect("a path has a segment");
        let Some(function) = world.functions.get(&emitter.name.name) else { continue };
        let choices: Vec<Vec<String>> = match function.generics.params.len() {
            0 => vec![Vec::new()],
            1 => made.iter().map(|a| vec![(*a).clone()]).collect(),
            2 => made.iter().flat_map(|a| made.iter().map(|b| vec![(*a).clone(), (*b).clone()])).collect(),
            _ => Vec::new(),
        };
        for types in choices {
            let places = (0..function.params.len()).filter(|_| !registers.is_empty()).map(|place| registers[place % registers.len()].clone()).collect();
            let label = format!("op {} {}{}", decl.name, function.name.name, types.iter().map(|ty| format!(" {ty}")).collect::<String>());
            lines.push(outcome(label, evaluator.call_with(function, None, types, places, span)));
        }
    }
    lines.sort();
    lines
}

fn evaluated_by_stage1(program: &str, machine: &str, platform: &str) -> Vec<String> {
    let target = format!("{machine}-{platform}");
    let output = Command::new(stage1()).current_dir(root()).args(["evaluate", program, "--target", &target]).output().expect("the self-hosted compiler runs");
    assert!(output.status.success(), "stage1 evaluate {program} for {target} failed: {}", String::from_utf8_lossy(&output.stderr));
    let mut lines: Vec<String> = String::from_utf8_lossy(&output.stdout).lines().map(str::to_owned).collect();
    lines.sort();
    lines
}

#[test]
fn the_self_hosted_evaluator_agrees_with_the_rust_evaluator() {
    if !native() {
        return;
    }
    for (program, machine, platform) in [("examples/vec.evg", "x86_64", "linux"), ("examples/map.evg", "aarch64", "linux"), ("examples/files.evg", "x86_64", "windows"), ("examples/floats.evg", "wasm32", "web"), ("examples/ideal_names.evg", "cil", "dotnet")] {
        let (rust, stage1) = (evaluated_by_rust(program, machine, platform), evaluated_by_stage1(program, machine, platform));
        let missing: Vec<&String> = rust.iter().filter(|line| !stage1.contains(line)).take(12).collect();
        let extra: Vec<&String> = stage1.iter().filter(|line| !rust.contains(line)).take(12).collect();
        assert!(rust == stage1, "{program} for {machine}-{platform}: {} lines from Rust, {} from stage1\nonly Rust: {missing:#?}\nonly stage1: {extra:#?}", rust.len(), stage1.len());
    }
}

fn obligations(program: &str) -> Vec<(String, bool)> {
    let dump = std::env::temp_dir().join(format!("evg-selfhost-{}-obligations", std::process::id()));
    let _ = std::fs::remove_file(&dump);
    let status = Command::new(env!("CARGO_BIN_EXE_evg")).current_dir(root()).args(["check", program]).env("EVG_NO_CACHE", "1").env("EVG_OBLIGATIONS", &dump).status().expect("evg runs");
    assert!(status.success(), "the Rust checker accepts {program}");
    let text = std::fs::read_to_string(&dump).expect("an obligation dump");
    let _ = std::fs::remove_file(&dump);
    let mut found = Vec::new();
    let mut pending = String::new();
    for line in text.lines() {
        match line.strip_prefix("result ") {
            Some(result) => found.push((std::mem::take(&mut pending), result == "proved")),
            None => {
                pending.push_str(line);
                pending.push('\n');
            }
        }
    }
    found
}

#[test]
fn the_self_hosted_prover_agrees_with_the_rust_prover() {
    if !native() {
        return;
    }
    for program in ["examples/vec.evg", "examples/map.evg", "examples/floats.evg"] {
        let expected = obligations(program);
        assert!(expected.len() > 100, "{program} has obligations");
        let replayed = std::env::temp_dir().join(format!("evg-selfhost-{}-replayed", std::process::id()));
        std::fs::write(&replayed, expected.iter().map(|(text, _)| text.as_str()).collect::<String>()).expect("a scratch file");
        let output = Command::new(stage1()).arg("proofs").arg(&replayed).output().expect("the self-hosted compiler runs");
        let _ = std::fs::remove_file(&replayed);
        assert!(output.status.success(), "stage1 proofs failed on {program}: {}", String::from_utf8_lossy(&output.stderr));
        let verdicts: Vec<bool> = String::from_utf8_lossy(&output.stdout).lines().map(|line| line == "proved").collect();
        assert_eq!(verdicts.len(), expected.len(), "one verdict for each obligation of {program}");
        let disagreements: Vec<usize> = (0..expected.len()).filter(|index| expected[*index].1 != verdicts[*index]).collect();
        assert!(disagreements.is_empty(), "{program}: {} of {} verdicts differ, first at obligations {:?}", disagreements.len(), expected.len(), &disagreements[..disagreements.len().min(8)]);
    }
}

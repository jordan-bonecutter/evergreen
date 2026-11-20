use std::path::Path;
use std::process::Command;

fn check(path: &str) -> (bool, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_evg")).arg("check").arg(Path::new(env!("CARGO_MANIFEST_DIR")).join(path)).output().expect("evg runs");
    (output.status.success(), String::from_utf8_lossy(&output.stderr).into_owned())
}

fn launch(target: &str, program: &Path) -> Command {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut command = match target {
        "aarch64-linux" if std::env::consts::ARCH != "aarch64" => Command::new("qemu-aarch64"),
        "x86_64-windows" if std::env::consts::OS != "windows" => Command::new("wine"),
        "wasm32-web" => Command::new("node"),
        "cil-dotnet" => Command::new("dotnet"),
        _ => return Command::new(program),
    };
    if target == "wasm32-web" {
        command.arg(root.join("platforms/web/run.mjs"));
    }
    if target == "cil-dotnet" {
        command.arg("exec").arg("--runtimeconfig").arg(root.join("platforms/dotnet/runtimeconfig.json"));
    }
    command.arg(program);
    command
}

fn run_on(path: &str, target: &str) -> (i32, String, String) {
    let (precomputed, at_run_time) = (run_built(path, target, true), run_built(path, target, false));
    assert_eq!((precomputed.0, &precomputed.1), (at_run_time.0, &at_run_time.1), "{path} on {target}: what the compiler computes ahead of time must match what the machine computes");
    precomputed
}

fn run_built(path: &str, target: &str, folding: bool) -> (i32, String, String) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let extension = if target == "cil-dotnet" { ".dll" } else { "" };
    let name = format!("evg-test-{}-{target}-{folding}-{}{extension}", std::process::id(), path.replace('/', "-"));
    let output = std::env::temp_dir().join(name);
    let mut build = Command::new(env!("CARGO_BIN_EXE_evg"));
    build.arg("build").arg(root.join(path)).arg("--target").arg(target).arg("-o").arg(&output);
    if !folding {
        build.env("EVG_NO_FOLD", "1");
    }
    let built = build.output().expect("evg runs");
    if !built.status.success() {
        return (-1, String::new(), String::from_utf8_lossy(&built.stderr).into_owned());
    }
    let ran = launch(target, &output).output().expect("the program starts");
    let _ = std::fs::remove_file(&output);
    (ran.status.code().unwrap_or(-1), String::from_utf8_lossy(&ran.stdout).into_owned(), String::from_utf8_lossy(&ran.stderr).into_owned())
}

#[test]
fn good_examples_verify() {
    for example in ["examples/ideal.evg", "examples/ideal_names.evg", "examples/ops.evg", "examples/floats.evg", "examples/float_table.evg", "examples/hello.evg", "examples/contracts.evg", "examples/vec.evg", "examples/rc.evg", "examples/churn.evg", "examples/nopanic.evg", "examples/strings.evg", "examples/files.evg", "examples/matching.evg", "examples/map.evg", "examples/bits.evg", "examples/search.evg", "examples/tokens.evg", "examples/destructure.evg", "examples/pop.evg", "examples/is_cast.evg", "examples/partial_move.evg", "examples/else_return.evg", "examples/merge_is.evg", "examples/loop_assign.evg", "examples/bigint.evg", "examples/rational.evg", "examples/is_ref.evg", "examples/frame.evg", "examples/writes.evg", "examples/retype.evg", "examples/array_moves.evg"] {
        let (ok, stderr) = check(example);
        assert!(ok, "{example} should verify:\n{stderr}");
    }
}

const NATIVE: &[(&str, i32, &str)] = &[("examples/ideal.evg", 44, ""), ("examples/ideal_names.evg", 0, ""), ("examples/ops.evg", 0, ""), ("examples/floats.evg", 0, ""), ("examples/float_table.evg", 0, ""), ("examples/hello.evg", 0, "Hello, Evergreen\n"), ("examples/contracts.evg", 0, ""), ("examples/vec.evg", 5, ""), ("examples/rc.evg", 7, ""), ("examples/churn.evg", 0, ""), ("examples/nopanic.evg", 4, ""), ("examples/strings.evg", 0, "answer = 42\n"), ("examples/files.evg", 0, "written by evergreen\n"), ("examples/matching.evg", 0, ""), ("examples/map.evg", 0, ""), ("examples/bits.evg", 0, ""), ("examples/search.evg", 0, ""), ("examples/tokens.evg", 0, "tokens: 9, numbers: 49, letters: 6\n"), ("examples/destructure.evg", 0, ""), ("examples/pop.evg", 0, "ok\n"), ("examples/is_cast.evg", 0, ""), ("examples/partial_move.evg", 0, ""), ("examples/else_return.evg", 0, ""), ("examples/merge_is.evg", 0, ""), ("examples/loop_assign.evg", 0, ""), ("examples/bigint.evg", 0, ""), ("examples/rational.evg", 0, ""), ("examples/is_ref.evg", 0, ""), ("examples/frame.evg", 0, ""), ("examples/writes.evg", 0, ""), ("examples/retype.evg", 0, ""), ("examples/array_moves.evg", 0, "")];

fn expect_native(target: &str) {
    for (example, exit_code, stdout) in NATIVE {
        let (code, out, err) = run_on(example, target);
        assert_eq!(code, *exit_code, "{example} exit code on {target}; stderr:\n{err}");
        assert_eq!(out, *stdout, "{example} stdout on {target}");
    }
}

fn installed(command: &str) -> bool {
    Command::new(command).arg("--version").output().is_ok_and(|output| output.status.success())
}

fn can_run(machine: &str) -> bool {
    std::env::consts::ARCH == machine || installed(&format!("qemu-{machine}"))
}

#[test]
fn examples_run_on_x86_64() {
    if can_run("x86_64") && std::env::consts::OS == "linux" {
        expect_native("x86_64-linux");
    }
}

#[test]
fn run_refuses_another_computer() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let foreign = if std::env::consts::ARCH == "aarch64" { "x86_64-linux" } else { "aarch64-linux" };
    let output = Command::new(env!("CARGO_BIN_EXE_evg")).arg("run").arg(root.join("examples/hello.evg")).arg("--target").arg(foreign).output().expect("evg runs");
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("only runs programs for this computer"));
}

#[test]
fn run_runs_this_computer() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let host = format!("{}-{}", std::env::consts::ARCH, std::env::consts::OS);
    if !root.join("platforms").join(std::env::consts::OS).join(std::env::consts::ARCH).is_dir() {
        return;
    }
    let output = Command::new(env!("CARGO_BIN_EXE_evg")).arg("run").arg(root.join("examples/vec.evg")).arg("--target").arg(host).output().expect("evg runs");
    assert_eq!(output.status.code(), Some(5));
}

#[test]
fn examples_run_on_windows() {
    if can_run("x86_64") && (std::env::consts::OS == "windows" || installed("wine")) {
        expect_native("x86_64-windows");
    }
}

#[test]
fn examples_run_on_dotnet() {
    if Command::new("dotnet").arg("--list-runtimes").output().is_ok_and(|output| output.status.success()) {
        expect_native("cil-dotnet");
    }
}

#[test]
fn examples_run_on_aarch64() {
    if can_run("aarch64") {
        expect_native("aarch64-linux");
    }
}

#[test]
fn examples_run_on_wasm32() {
    let expectations = [("examples/ideal.evg", 44, ""), ("examples/ideal_names.evg", 0, ""), ("examples/ops.evg", 0, ""), ("examples/floats.evg", 0, ""), ("examples/float_table.evg", 0, ""), ("examples/hello.evg", 0, "Hello, Evergreen\n"), ("examples/vec.evg", 5, ""), ("examples/rc.evg", 7, ""), ("examples/churn.evg", 0, ""), ("examples/strings.evg", 0, "answer = 42\n"), ("examples/matching.evg", 0, ""), ("examples/map.evg", 0, ""), ("examples/bits.evg", 0, ""), ("examples/search.evg", 0, ""), ("examples/tokens.evg", 0, "tokens: 9, numbers: 49, letters: 6\n"), ("examples/destructure.evg", 0, ""), ("examples/pop.evg", 0, "ok\n"), ("examples/is_cast.evg", 0, ""), ("examples/partial_move.evg", 0, ""), ("examples/else_return.evg", 0, ""), ("examples/merge_is.evg", 0, ""), ("examples/loop_assign.evg", 0, ""), ("examples/bigint.evg", 0, ""), ("examples/rational.evg", 0, ""), ("examples/is_ref.evg", 0, ""), ("examples/frame.evg", 0, ""), ("examples/writes.evg", 0, ""), ("examples/retype.evg", 0, ""), ("examples/array_moves.evg", 0, "")];
    for (example, exit_code, stdout) in expectations {
        let (code, out, err) = run_on(example, "wasm32-web");
        assert_eq!(code, exit_code, "{example} exit code on wasm32; stderr:\n{err}");
        assert_eq!(out, stdout, "{example} stdout on wasm32");
    }
}

#[test]
fn bad_examples_are_rejected_for_the_right_reason() {
    let expectations = [
        ("examples/bad/precondition.evg", "precondition of `increment`"),
        ("examples/bad/overflow.evg", "postcondition"),
        ("examples/bad/invariant.evg", "constructor establishes invariant"),
        ("examples/bad/use_after_move.evg", "holds a `"),
        ("examples/bad/fungible.evg", "tagged Fungible but has more than one value"),
        ("examples/bad/leak.evg", "must be consumed before it goes out of scope"),
        ("examples/bad/bounds.evg", "the index is within bounds"),
        ("examples/bad/move_out_of_reference.evg", "behind a reference and cannot be moved out"),
        ("examples/bad/unrestored.evg", "moved out and not restored before returning"),
        ("examples/bad/frame.evg", "`modifies` does not declare"),
        ("examples/bad/writes.evg", "cannot prove fact: board.y == 0"),
        ("examples/bad/writes_when.evg", "the write stays within the declared `modifies`"),
        ("examples/bad/dangling.evg", "reallocated or freed"),
        ("examples/bad/escape.evg", "whose storage has been moved"),
        ("examples/bad/panics.evg", "may panic here, but this function's `ensures` does not allow a panic"),
        ("examples/bad/transmute.evg", "expected `NonZero`, found `usize`"),
        ("examples/bad/spec_call.evg", "a proposition cannot call `forever`"),
        ("examples/bad/conformance.evg", "the postcondition declared for `value`"),
        ("examples/bad/perfect_write.evg", "is not writable here"),
        ("examples/bad/literal.evg", "u8 values must be <= 255"),
        ("examples/bad/ideal_where.evg", "the `where` of `main::fibonacci` does not hold here"),
        ("examples/bad/ideal_fit.evg", "u8 values must be <= 255"),
        ("examples/bad/ideal_byte.evg", "expected `Byte`, found `Integer`"),
        ("examples/bad/ideal_byte_literal.evg", "325 does not fit in a `Byte`"),
        ("examples/bad/ideal_byte_math.evg", "this operator does not apply to `Byte` and `Integer`"),
        ("examples/bad/signed_division.evg", "cannot prove fact"),
        ("examples/bad/float_sum.evg", "cannot prove fact"),
        ("examples/bad/float_order.evg", "cannot prove postcondition"),
        ("examples/bad/float_literal.evg", "this is too large for a 32 bit float"),
        ("examples/bad/float_decimal.evg", "cannot prove fact"),
        ("examples/bad/float_nan.evg", "cannot prove fact"),
        ("examples/bad/float_fields.evg", "`==` is not defined on a value that holds floats"),
        ("examples/bad/cast_requirement.evg", "cast establishes invariant"),
        ("examples/bad/cast_shape.evg", "they do not have the same shape"),
        ("examples/bad/cast_uninit.evg", "every element is a `u8`"),
        ("examples/bad/implicit_narrow.evg", "expected `unique(array_head(type: u8, n: ideal len), allocator: ideal alloc)`"),
        ("examples/bad/element_move.evg", "every element of `*a` is a `Vec<u8, Global>`"),
        ("examples/bad/reference_postcondition.evg", "cannot prove fact"),
    ];
    for (example, expected) in expectations {
        let (ok, stderr) = check(example);
        assert!(!ok, "{example} should be rejected");
        assert!(stderr.contains(expected), "{example} should fail with `{expected}`, got:\n{stderr}");
    }
}

#[test]
fn a_lossy_literal_impl_is_rejected() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let machines = std::env::temp_dir().join(format!("evg-lossy-{}", std::process::id()));
    let machine = machines.join("x86_64");
    std::fs::create_dir_all(&machine).expect("temp machine");
    for entry in std::fs::read_dir(root.join("machines/x86_64")).expect("machine files").flatten() {
        let text = std::fs::read_to_string(entry.path()).expect("machine source");
        std::fs::write(machine.join(entry.file_name()), text.replace("unsigned(x)", "unsigned(x) + 1")).expect("mutated machine");
    }
    let output = Command::new(env!("CARGO_BIN_EXE_evg")).arg("check").arg(root.join("examples/hello.evg")).arg("--machines").arg(&machines).output().expect("evg runs");
    let stderr = String::from_utf8_lossy(&output.stderr);
    std::fs::remove_dir_all(&machines).expect("cleanup");
    assert!(!output.status.success(), "a target whose literals lose bits should be rejected");
    assert!(stderr.contains("cannot prove this fact for every value"), "got:\n{stderr}");
}

#[test]
fn caches_from_another_build_are_retired() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let home = std::env::temp_dir().join(format!("evg-cache-{}", std::process::id()));
    let caches = home.join("evergreen");
    std::fs::create_dir_all(caches.join("another-build")).expect("temp cache");
    std::fs::write(caches.join("another-build/ideal"), "0000000000000001\n").expect("a stale cache");
    std::fs::write(caches.join("ideal"), "0000000000000001\n").expect("a stale cache");
    let output = Command::new(env!("CARGO_BIN_EXE_evg")).arg("check").arg(root.join("examples/hello.evg")).env("XDG_CACHE_HOME", &home).env_remove("EVG_CACHE").env_remove("EVG_NO_CACHE").output().expect("evg runs");
    let kept: Vec<_> = std::fs::read_dir(&caches).expect("the cache exists").flatten().map(|entry| entry.path()).collect();
    let fresh = matches!(kept.as_slice(), [build] if build.join("ideal").is_file() && !build.ends_with("another-build"));
    std::fs::remove_dir_all(&home).expect("cleanup");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert!(fresh, "only this build's cache should remain, found {kept:?}");
}

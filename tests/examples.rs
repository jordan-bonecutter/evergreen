use std::path::Path;
use std::process::Command;

fn check(path: &str) -> (bool, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_evg")).arg("check").arg(Path::new(env!("CARGO_MANIFEST_DIR")).join(path)).output().expect("evg runs");
    (output.status.success(), String::from_utf8_lossy(&output.stderr).into_owned())
}

fn run(path: &str) -> (i32, String, String) {
    run_on(path, "targets/x86_64")
}

fn run_on(path: &str, target: &str) -> (i32, String, String) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let output = Command::new(env!("CARGO_BIN_EXE_evg")).arg("run").arg(root.join(path)).arg("--target").arg(root.join(target)).output().expect("evg runs");
    (output.status.code().unwrap_or(-1), String::from_utf8_lossy(&output.stdout).into_owned(), String::from_utf8_lossy(&output.stderr).into_owned())
}

#[test]
fn good_examples_verify() {
    for example in ["examples/ideal.evg", "examples/ops.evg", "examples/hello.evg", "examples/contracts.evg", "examples/vec.evg", "examples/rc.evg", "examples/churn.evg", "examples/nopanic.evg", "examples/strings.evg", "examples/files.evg", "examples/matching.evg", "examples/map.evg", "examples/bits.evg", "examples/search.evg", "examples/tokens.evg", "examples/destructure.evg", "examples/pop.evg", "examples/is_cast.evg", "examples/partial_move.evg", "examples/else_return.evg", "examples/merge_is.evg", "examples/loop_assign.evg", "examples/bigint.evg", "examples/rational.evg", "examples/is_ref.evg", "examples/frame.evg"] {
        let (ok, stderr) = check(example);
        assert!(ok, "{example} should verify:\n{stderr}");
    }
}

#[test]
fn examples_run_natively() {
    let expectations = [("examples/ideal.evg", 44, ""), ("examples/ops.evg", 0, ""), ("examples/hello.evg", 0, "Hello, Evergreen\n"), ("examples/contracts.evg", 0, ""), ("examples/vec.evg", 5, ""), ("examples/rc.evg", 7, ""), ("examples/churn.evg", 0, ""), ("examples/nopanic.evg", 4, ""), ("examples/strings.evg", 0, "answer = 42\n"), ("examples/files.evg", 0, "written by evergreen\n"), ("examples/matching.evg", 0, ""), ("examples/map.evg", 0, ""), ("examples/bits.evg", 0, ""), ("examples/search.evg", 0, ""), ("examples/tokens.evg", 0, "tokens: 9, numbers: 49, letters: 6\n"), ("examples/destructure.evg", 0, ""), ("examples/pop.evg", 0, "ok\n"), ("examples/is_cast.evg", 0, ""), ("examples/partial_move.evg", 0, ""), ("examples/else_return.evg", 0, ""), ("examples/merge_is.evg", 0, ""), ("examples/loop_assign.evg", 0, ""), ("examples/bigint.evg", 0, ""), ("examples/rational.evg", 0, ""), ("examples/is_ref.evg", 0, ""), ("examples/frame.evg", 0, "")];
    for (example, exit_code, stdout) in expectations {
        let (code, out, err) = run(example);
        assert_eq!(code, exit_code, "{example} exit code; stderr:\n{err}");
        assert_eq!(out, stdout, "{example} stdout");
    }
}

#[test]
fn examples_run_on_wasm32() {
    let expectations = [("examples/ideal.evg", 44, ""), ("examples/ops.evg", 0, ""), ("examples/hello.evg", 0, "Hello, Evergreen\n"), ("examples/vec.evg", 5, ""), ("examples/rc.evg", 7, ""), ("examples/churn.evg", 0, ""), ("examples/strings.evg", 0, "answer = 42\n"), ("examples/matching.evg", 0, ""), ("examples/map.evg", 0, ""), ("examples/bits.evg", 0, ""), ("examples/search.evg", 0, ""), ("examples/tokens.evg", 0, "tokens: 9, numbers: 49, letters: 6\n"), ("examples/destructure.evg", 0, ""), ("examples/pop.evg", 0, "ok\n"), ("examples/is_cast.evg", 0, ""), ("examples/partial_move.evg", 0, ""), ("examples/else_return.evg", 0, ""), ("examples/merge_is.evg", 0, ""), ("examples/loop_assign.evg", 0, ""), ("examples/bigint.evg", 0, ""), ("examples/rational.evg", 0, ""), ("examples/is_ref.evg", 0, ""), ("examples/frame.evg", 0, "")];
    for (example, exit_code, stdout) in expectations {
        let (code, out, err) = run_on(example, "targets/wasm32");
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
        ("examples/bad/dangling.evg", "reallocated or freed"),
        ("examples/bad/escape.evg", "whose storage has been moved"),
        ("examples/bad/panics.evg", "may panic here, but this function's `ensures` does not allow a panic"),
        ("examples/bad/transmute.evg", "expected `NonZero`, found `usize`"),
        ("examples/bad/spec_call.evg", "a proposition cannot call `forever`"),
        ("examples/bad/conformance.evg", "the postcondition declared for `value`"),
        ("examples/bad/perfect_write.evg", "is not writable here"),
        ("examples/bad/literal.evg", "u8 values must be <= 255"),
        ("examples/bad/ideal_where.evg", "the `where` of `fibonacci` does not hold here"),
        ("examples/bad/ideal_fit.evg", "u8 values must be <= 255"),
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
    let target = std::env::temp_dir().join(format!("evg-lossy-{}", std::process::id())).join("x86_64");
    std::fs::create_dir_all(&target).expect("temp target");
    for entry in std::fs::read_dir(root.join("targets/x86_64")).expect("target files").flatten() {
        let text = std::fs::read_to_string(entry.path()).expect("target source");
        std::fs::write(target.join(entry.file_name()), text.replace("little_endian(x >> 8, size - 1)", "little_endian(x >> 7, size - 1)")).expect("mutated target");
    }
    let output = Command::new(env!("CARGO_BIN_EXE_evg")).arg("check").arg(root.join("examples/hello.evg")).arg("--target").arg(&target).output().expect("evg runs");
    let stderr = String::from_utf8_lossy(&output.stderr);
    std::fs::remove_dir_all(target.parent().expect("temp parent")).expect("cleanup");
    assert!(!output.status.success(), "a target whose literals lose bits should be rejected");
    assert!(stderr.contains("cannot prove this fact for every value"), "got:\n{stderr}");
}

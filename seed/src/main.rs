mod ast;
mod eval;
mod fault;
mod ir;
mod lex;
mod lower;
mod parse;
mod register;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use eval::{Eval, Kind, Roots, Value};
use fault::{Res, Span, fail, locate};

struct Options {
    input: PathBuf,
    output: PathBuf,
    machine: String,
    platform: String,
    home: PathBuf,
    stamp: Option<(u64, u64)>,
}

fn default_home() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.ancestors().find(|dir| dir.join("core").join("prelude.evg").is_file()).map(Path::to_owned))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn options() -> Result<Options, String> {
    let mut options = Options { input: PathBuf::new(), output: PathBuf::from("a.out"), machine: "x86_64".to_owned(), platform: "x86_64-linux".to_owned(), home: default_home(), stamp: None };
    let mut arguments = std::env::args().skip(1).peekable();
    while let Some(argument) = arguments.next() {
        let mut value = || arguments.next().ok_or_else(|| format!("`{argument}` needs a value"));
        match argument.as_str() {
            "-o" => options.output = value()?.into(),
            "--machine" => options.machine = value()?,
            "--platform" => options.platform = value()?,
            "--root" => options.home = value()?.into(),
            "--stamp" => {
                if let Some(commit) = arguments.peek().filter(|c| c.len() == 32 && c.bytes().all(|b| b.is_ascii_hexdigit())) {
                    options.stamp = Some((u64::from_str_radix(&commit[..16], 16).unwrap(), u64::from_str_radix(&commit[16..], 16).unwrap()));
                    arguments.next();
                }
            }
            _ => options.input = argument.into(),
        }
    }
    if options.input.is_dir() {
        options.input = options.input.join("main.evg");
    }
    match options.input.as_os_str().is_empty() {
        true => Err("usage: seed <file.evg> [-o out] [--machine m] [--platform p] [--root dir]".to_owned()),
        false => Ok(options),
    }
}

fn compile(eval: &mut Eval, input: &Path) -> Res<Vec<u8>> {
    let nowhere = Span { file: 0, at: 0 };
    let module = eval.load(input.to_owned(), nowhere)?;
    if let Some(dir) = eval.home(module) {
        eval.package(&dir, nowhere)?;
    }
    let Some(Value::Fn(main)) = eval.member(module, "main", nowhere)? else { return fail(nowhere, "the program has no `fn main`") };
    let result = eval.signature(main)?.result;
    let entry = if matches!(eval.kind(result), Kind::Unit | Kind::Never) {
        main
    } else {
        let item = eval.intern(Kind::Item(main));
        let Value::Fn(finish) = eval.resolve(&["std", "process", "finish", "finish"], nowhere)? else { return fail(nowhere, "std::process::finish has no `fn finish`") };
        let Value::Fn(entry) = eval.call(finish, vec![Value::Type(item)], nowhere)? else { return fail(nowhere, "`finish` cannot enter `main`") };
        entry
    };
    let program = lower::lower(eval, entry)?;
    register::emit(eval, &program)
}

fn run() -> Result<(), String> {
    let options = options()?;
    let program = options.input.parent().map_or_else(|| PathBuf::from("."), Path::to_owned);
    let mut eval = Eval::new(Roots { home: options.home, machine: options.machine, platform: options.platform, program });
    let image = compile(&mut eval, &options.input).map_err(|fault| match eval.files.get(fault.span.file as usize) {
        Some((path, text)) => format!("{}: {}", locate(path, text, fault.span.at), fault.message),
        None => fault.message,
    })?;
    let mut image = image;
    if let Some((low, high)) = options.stamp {
        image.extend_from_slice(&low.to_le_bytes());
        image.extend_from_slice(&high.to_le_bytes());
        image.extend_from_slice(&0x54494D4D4F435645u64.to_le_bytes());
    }
    std::fs::write(&options.output, image).map_err(|error| format!("cannot write {}: {error}", options.output.display()))?;
    std::fs::set_permissions(&options.output, std::fs::Permissions::from_mode(0o755)).map_err(|error| error.to_string())
}

fn main() {
    let worker = std::thread::Builder::new().stack_size(1 << 30).spawn(run).expect("a thread");
    let outcome = worker.join().unwrap_or_else(|_| Err("the seed compiler crashed".to_owned()));
    if let Err(message) = outcome {
        eprintln!("{message}");
        std::process::exit(1);
    }
}

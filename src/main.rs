use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use evergreen::driver::{Options, load};
use evergreen::source::SourceMap;
use evergreen::syntax::parse_module;

#[derive(Parser)]
#[command(name = "evg", about = "Evergreen compiler")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    Parse { files: Vec<PathBuf> },
    Check {
        root: PathBuf,
        #[command(flatten)]
        paths: Paths,
    },
    Build {
        root: PathBuf,
        #[arg(short, long)]
        output: Option<PathBuf>,
        #[command(flatten)]
        paths: Paths,
    },
    Run {
        root: PathBuf,
        #[command(flatten)]
        paths: Paths,
    },
}

#[derive(clap::Args)]
struct Paths {
    #[arg(long, default_value_os_t = Options::default_std())]
    std: PathBuf,
    #[arg(long, default_value_os_t = Options::default_target())]
    target: PathBuf,
}

impl Paths {
    fn options(self, root: PathBuf) -> Options {
        Options { root, std: self.std, target: self.target }
    }
}

fn main() -> ExitCode {
    match Cli::parse().command {
        Command::Parse { files } => parse_files(&files),
        Command::Check { root, paths } => check(paths.options(root)).map_or(ExitCode::FAILURE, |_| ExitCode::SUCCESS),
        Command::Build { root, output, paths } => {
            let output = output.unwrap_or_else(|| root.with_extension(""));
            build(paths.options(root), &output).map_or(ExitCode::FAILURE, |_| ExitCode::SUCCESS)
        }
        Command::Run { root, paths } => run(paths.options(root)),
    }
}

fn check(options: Options) -> Option<(SourceMap, evergreen::model::decls::Program)> {
    let (sources, program) = load(&options);
    match program {
        Ok(program) => {
            let report = evergreen::check::check_program(&program);
            for diagnostic in &report.diagnostics {
                eprint!("{}", diagnostic.render(&sources));
            }
            if report.diagnostics.is_empty() {
                Some((sources, program))
            } else {
                None
            }
        }
        Err(diagnostic) => {
            eprint!("{}", diagnostic.render(&sources));
            None
        }
    }
}

fn build(options: Options, output: &PathBuf) -> Option<&'static str> {
    let (sources, program) = check(options)?;
    let compiled = evergreen::codegen::compile(&program).map_err(|diagnostic| eprint!("{}", diagnostic.render(&sources))).ok()?;
    write_executable(output, &compiled.image).map_err(|error| eprintln!("error: cannot write {}: {error}", output.display())).ok()?;
    Some(compiled.extension)
}

fn write_executable(path: &PathBuf, image: &[u8]) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::write(path, image)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
}

fn run(options: Options) -> ExitCode {
    let output = std::env::temp_dir().join(format!("evg-run-{}", std::process::id()));
    let Some(extension) = build(options, &output) else {
        return ExitCode::FAILURE;
    };
    let status = match extension {
        "wasm" => std::process::Command::new("node").arg("--input-type=module").arg("-e").arg(WASM_RUNNER).arg("--").arg(&output).status(),
        _ => std::process::Command::new(&output).status(),
    };
    let _ = std::fs::remove_file(&output);
    match status {
        Ok(status) => ExitCode::from(status.code().unwrap_or(1).clamp(0, 255) as u8),
        Err(error) => {
            eprintln!("error: cannot run program: {error}");
            ExitCode::FAILURE
        }
    }
}

fn parse_files(files: &[PathBuf]) -> ExitCode {
    let mut sources = SourceMap::default();
    let mut failures = 0;
    for path in files {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) => {
                eprintln!("error: cannot read {}: {error}", path.display());
                failures += 1;
                continue;
            }
        };
        let file = sources.add(path.clone(), text);
        match parse_module(file, &sources.file(file).text) {
            Ok(module) => println!("{}: {} items", path.display(), module.items.len()),
            Err(diagnostic) => {
                eprint!("{}", diagnostic.render(&sources));
                failures += 1;
            }
        }
    }
    if failures == 0 { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

const WASM_RUNNER: &str = r#"
import { readFileSync, writeSync } from 'node:fs';
const bytes = readFileSync(process.argv.at(-1));
let instance;
const imports = { evergreen: { console_write(fd, pointer, count) {
  const view = new Uint8Array(instance.exports.memory.buffer, Number(pointer), Number(count));
  writeSync(Number(fd), view);
  return 0n;
} } };
({ instance } = await WebAssembly.instantiate(bytes, imports));
try {
  const value = instance.exports.main();
  process.exit(Number(BigInt.asIntN(32, value)) & 255);
} catch (error) {
  process.stderr.write(`evergreen: ${error.message}\n`);
  process.exit(101);
}
"#;

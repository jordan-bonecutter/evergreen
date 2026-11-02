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
            let diagnostics = evergreen::check::check_program(&program);
            for diagnostic in &diagnostics {
                eprint!("{}", diagnostic.render(&sources));
            }
            if diagnostics.is_empty() {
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

fn build(options: Options, output: &PathBuf) -> Option<()> {
    let (sources, program) = check(options)?;
    match evergreen::codegen::compile(&program) {
        Ok(image) => {
            if let Err(error) = write_executable(output, &image) {
                eprintln!("error: cannot write {}: {error}", output.display());
                return None;
            }
            Some(())
        }
        Err(diagnostic) => {
            eprint!("{}", diagnostic.render(&sources));
            None
        }
    }
}

fn write_executable(path: &PathBuf, image: &[u8]) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::write(path, image)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
}

fn run(options: Options) -> ExitCode {
    let output = std::env::temp_dir().join(format!("evg-run-{}", std::process::id()));
    if build(options, &output).is_none() {
        return ExitCode::FAILURE;
    }
    let status = std::process::Command::new(&output).status();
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

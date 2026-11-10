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
    #[arg(long, default_value = "x86_64-linux")]
    target: String,
    #[arg(long, default_value_os_t = Options::default_machines())]
    machines: PathBuf,
    #[arg(long, default_value_os_t = Options::default_platforms())]
    platforms: PathBuf,
}

impl Paths {
    fn options(self, root: PathBuf) -> Option<Options> {
        let Some((machine, platform)) = self.target.split_once('-') else {
            eprintln!("error: a target is `<machine>-<platform>`, like `x86_64-linux`; found `{}`", self.target);
            return None;
        };
        Some(Options { root, std: self.std, machine: self.machines.join(machine), platform: self.platforms.join(platform) })
    }
}

fn main() -> ExitCode {
    match Cli::parse().command {
        Command::Parse { files } => parse_files(&files),
        Command::Check { root, paths } => paths.options(root).and_then(check).map_or(ExitCode::FAILURE, |_| ExitCode::SUCCESS),
        Command::Build { root, output, paths } => {
            let output = output.unwrap_or_else(|| root.with_extension(""));
            paths.options(root).and_then(|options| build(options, &output)).map_or(ExitCode::FAILURE, |_| ExitCode::SUCCESS)
        }
        Command::Run { root, paths } => paths.options(root).map_or(ExitCode::FAILURE, run),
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

fn build(options: Options, output: &PathBuf) -> Option<()> {
    let (sources, program) = check(options)?;
    let image = evergreen::codegen::compile(&program).map_err(|diagnostic| eprint!("{}", diagnostic.render(&sources))).ok()?;
    write_executable(output, &image).map_err(|error| eprintln!("error: cannot write {}: {error}", output.display())).ok()
}

fn write_executable(path: &PathBuf, image: &[u8]) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::write(path, image)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
}

fn runner(options: &Options, output: &PathBuf) -> std::process::Command {
    let hosted = options.platform.join("run.mjs");
    let machine = options.machine_name();
    let foreign = options.platform.file_name().is_none_or(|platform| platform != std::env::consts::OS);
    let emulator = std::fs::read_to_string(options.platform.join("emulator")).ok().filter(|_| foreign);
    if hosted.is_file() {
        let mut node = std::process::Command::new("node");
        node.arg(hosted).arg(output);
        node
    } else if let Some(emulator) = emulator {
        let mut emulated = std::process::Command::new(emulator.trim());
        emulated.arg(output);
        emulated
    } else if machine != std::env::consts::ARCH {
        let mut emulator = std::process::Command::new(format!("qemu-{machine}"));
        emulator.arg(output);
        emulator
    } else {
        std::process::Command::new(output)
    }
}

fn run(options: Options) -> ExitCode {
    let output = std::env::temp_dir().join(format!("evg-run-{}", std::process::id()));
    let mut command = runner(&options, &output);
    if build(options, &output).is_none() {
        return ExitCode::FAILURE;
    }
    let status = command.status();
    let _ = std::fs::remove_file(&output);
    match status {
        Ok(status) => ExitCode::from(status.code().unwrap_or(1).clamp(0, 255) as u8),
        Err(error) => {
            eprintln!("error: cannot run {:?}: {error}", command.get_program());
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

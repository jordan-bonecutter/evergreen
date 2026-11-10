use std::path::{Path, PathBuf};

use crate::diagnostics::Result;
use crate::model::decls::Program;
use crate::model::resolve::resolve;
use crate::program::loader::Loaded;
use crate::source::SourceMap;

pub struct Options {
    pub root: PathBuf,
    pub std: PathBuf,
    pub machine: PathBuf,
    pub platform: PathBuf,
}

impl Options {
    pub fn default_std() -> PathBuf {
        installed_path("std")
    }

    pub fn default_machines() -> PathBuf {
        installed_path("machines")
    }

    pub fn default_platforms() -> PathBuf {
        installed_path("platforms")
    }

    pub fn machine_name(&self) -> String {
        self.machine.file_name().map_or_else(String::new, |name| name.to_string_lossy().into_owned())
    }
}

fn installed_path(relative: &str) -> PathBuf {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    repo.join(relative)
}

const CORE: [(&str, &str); 4] = [
    ("core/core.evg", include_str!("../core/core.evg")),
    ("core/bytes.evg", include_str!("../core/bytes.evg")),
    ("core/floats.evg", include_str!("../core/floats.evg")),
    ("core/ops.evg", include_str!("../core/ops.evg")),
];

pub fn load(options: &Options) -> (SourceMap, Result<Program>) {
    let mut loaded = Loaded::default();
    let parsed = load_modules(&mut loaded, options);
    let Loaded { sources, modules, .. } = loaded;
    (sources, parsed.and_then(|()| resolve(modules)))
}

fn load_modules(loaded: &mut Loaded, options: &Options) -> Result<()> {
    loaded.load_texts(&CORE, vec!["core".to_owned()])?;
    loaded.load_tree(&options.machine, vec!["machine".to_owned()])?;
    loaded.load_tree(&options.std, vec!["std".to_owned()])?;
    let supported = options.platform.join(options.machine_name());
    if !supported.is_dir() {
        let platform = options.platform.file_name().map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        return Err(crate::diagnostics::Diagnostic::unlocated(format!("platform `{platform}` does not support machine `{}`: there is no {}", options.machine_name(), supported.display())));
    }
    loaded.load_directories(&[&options.platform, &supported], vec!["std".to_owned(), "sys".to_owned()])?;
    let same = |a: &std::path::Path, b: &std::path::Path| a.canonicalize().ok() == b.canonicalize().ok();
    if same(&options.root, &options.std) {
        return Ok(());
    }
    if options.root.is_dir() {
        loaded.load_tree(&options.root, vec!["main".to_owned()])?;
    } else {
        loaded.load_single(&options.root, vec!["main".to_owned()])?;
    }
    Ok(())
}

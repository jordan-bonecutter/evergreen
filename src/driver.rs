use std::path::{Path, PathBuf};

use crate::diagnostics::Result;
use crate::model::decls::Program;
use crate::model::resolve::resolve;
use crate::program::loader::Loaded;
use crate::source::SourceMap;

pub struct Options {
    pub root: PathBuf,
    pub std: PathBuf,
    pub target: PathBuf,
}

impl Options {
    pub fn default_std() -> PathBuf {
        installed_path("std")
    }

    pub fn default_target() -> PathBuf {
        installed_path("targets/x86_64.evg")
    }
}

fn installed_path(relative: &str) -> PathBuf {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    repo.join(relative)
}

pub fn load(options: &Options) -> (SourceMap, Result<Program>) {
    let mut loaded = Loaded { sys_variant: options.target.file_stem().map(|stem| stem.to_string_lossy().into_owned()), ..Loaded::default() };
    let parsed = load_modules(&mut loaded, options);
    let Loaded { sources, modules, .. } = loaded;
    (sources, parsed.and_then(|()| resolve(modules)))
}

fn load_modules(loaded: &mut Loaded, options: &Options) -> Result<()> {
    loaded.load_single(&options.target, vec!["target".to_owned()])?;
    loaded.load_tree(&options.std, vec!["std".to_owned()])?;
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

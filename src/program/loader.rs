use std::path::{Path, PathBuf};

use crate::diagnostics::{Diagnostic, Result};
use crate::source::{SourceMap, Span};
use crate::syntax::ast;
use crate::syntax::parse_module;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ModuleId(pub u32);

pub struct Module {
    pub path: Vec<String>,
    pub items: Vec<ast::Item>,
    pub span: Option<Span>,
}

#[derive(Default)]
pub struct Loaded {
    pub sources: SourceMap,
    pub modules: Vec<Module>,
}

impl Loaded {
    pub fn load_tree(&mut self, directory: &Path, path: Vec<String>) -> Result<ModuleId> {
        let id = self.load_directories(&[directory], path.clone())?;
        for entry in entries(directory)?.iter().filter(|entry| entry.is_dir()) {
            let name = entry.file_name().and_then(|name| name.to_str()).unwrap_or_default().to_owned();
            if !name.starts_with('.') {
                self.load_tree(entry, path.iter().cloned().chain([name]).collect())?;
            }
        }
        Ok(id)
    }

    pub fn load_directories(&mut self, directories: &[&Path], path: Vec<String>) -> Result<ModuleId> {
        let mut files = Vec::new();
        for directory in directories {
            files.extend(entries(directory)?.into_iter().filter(|entry| entry.extension().is_some_and(|extension| extension == "evg")));
        }
        let modules = files.iter().map(|file| self.load_file(file)).collect::<Result<Vec<_>>>()?;
        Ok(self.merge(modules, path))
    }

    pub fn load_single(&mut self, file: &Path, path: Vec<String>) -> Result<ModuleId> {
        let module = self.load_file(file)?;
        Ok(self.merge(vec![module], path))
    }

    pub fn load_texts(&mut self, texts: &[(&str, &str)], path: Vec<String>) -> Result<ModuleId> {
        let modules = texts.iter().map(|(name, text)| self.parse(PathBuf::from(name), (*text).to_owned())).collect::<Result<Vec<_>>>()?;
        Ok(self.merge(modules, path))
    }

    fn merge(&mut self, modules: Vec<Module>, path: Vec<String>) -> ModuleId {
        let span = modules.iter().filter_map(|module| module.span).reduce(|a, b| a.to(b));
        let items = modules.into_iter().flat_map(|module| module.items).collect();
        self.modules.push(Module { path, items, span });
        ModuleId(self.modules.len() as u32 - 1)
    }

    fn load_file(&mut self, file: &Path) -> Result<Module> {
        let text = std::fs::read_to_string(file).map_err(|error| io_error(file, &error))?;
        self.parse(file.to_path_buf(), text)
    }

    fn parse(&mut self, name: PathBuf, text: String) -> Result<Module> {
        let id = self.sources.add(name, text);
        let text = &self.sources.file(id).text;
        let module = parse_module(id, text)?;
        Ok(Module { path: Vec::new(), items: module.items, span: Some(Span::new(id, 0, text.len() as u32)) })
    }
}

fn entries(directory: &Path) -> Result<Vec<PathBuf>> {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(directory).map_err(|error| io_error(directory, &error))?.filter_map(|entry| entry.ok().map(|entry| entry.path())).collect();
    entries.sort();
    Ok(entries)
}

fn io_error(path: &Path, error: &std::io::Error) -> Diagnostic {
    Diagnostic::unlocated(format!("cannot read {}: {error}", path.display()))
}

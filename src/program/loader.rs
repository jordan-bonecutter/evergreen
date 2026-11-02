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
    pub sys_variant: Option<String>,
}

impl Loaded {
    pub fn load_tree(&mut self, directory: &Path, path: Vec<String>) -> Result<ModuleId> {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(directory)
            .map_err(|error| io_error(directory, &error))?
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .collect();
        entries.sort();
        let variant = (path == ["std", "sys"]).then(|| self.sys_variant.clone()).flatten();
        let mut items = Vec::new();
        let mut span: Option<Span> = None;
        for entry in entries.iter().filter(|entry| entry.extension().is_some_and(|ext| ext == "evg")).filter(|entry| variant.as_ref().is_none_or(|v| entry.file_stem().is_some_and(|stem| stem == v.as_str()))) {
            let module = self.load_file(entry)?;
            span = match (span, module.span) {
                (Some(a), Some(b)) => Some(a.to(b)),
                (a, b) => a.or(b),
            };
            items.extend(module.items);
        }
        let id = ModuleId(self.modules.len() as u32);
        self.modules.push(Module { path: path.clone(), items, span });
        for entry in entries.iter().filter(|entry| entry.is_dir()) {
            let name = entry.file_name().and_then(|name| name.to_str()).unwrap_or_default().to_owned();
            if name.starts_with('.') {
                continue;
            }
            let mut child_path = path.clone();
            child_path.push(name);
            self.load_tree(entry, child_path)?;
        }
        Ok(id)
    }

    pub fn load_single(&mut self, file: &Path, path: Vec<String>) -> Result<ModuleId> {
        let module = self.load_file(file)?;
        let id = ModuleId(self.modules.len() as u32);
        self.modules.push(Module { path, items: module.items, span: module.span });
        Ok(id)
    }

    pub fn load_text(&mut self, name: &str, text: String, path: Vec<String>) -> Result<ModuleId> {
        let module = self.parse(PathBuf::from(name), text)?;
        let id = ModuleId(self.modules.len() as u32);
        self.modules.push(Module { path, items: module.items, span: module.span });
        Ok(id)
    }

    pub fn load_embedded(&mut self, files: &[(&str, &str)], target: &str) -> Result<()> {
        let mut modules: Vec<(Vec<String>, Vec<ast::Item>, Option<Span>)> = Vec::new();
        for (name, text) in files {
            let parts: Vec<&str> = name.trim_end_matches(".evg").split('/').collect();
            let path: Vec<String> = match parts.as_slice() {
                ["targets", stem] if *stem == target => vec!["target".to_owned()],
                ["targets", _] => continue,
                ["std", "sys", stem] if *stem != target => continue,
                [directories @ .., _] => directories.iter().map(|d| (*d).to_owned()).collect(),
                [] => continue,
            };
            let module = self.parse(PathBuf::from(name), (*text).to_owned())?;
            match modules.iter_mut().find(|(p, _, _)| *p == path) {
                Some((_, items, span)) => {
                    items.extend(module.items);
                    *span = match (*span, module.span) {
                        (Some(a), Some(b)) => Some(a.to(b)),
                        (a, b) => a.or(b),
                    };
                }
                None => modules.push((path, module.items, module.span)),
            }
        }
        let mut paths: Vec<Vec<String>> = Vec::new();
        for (path, _, _) in &modules {
            for end in 1..=path.len() {
                if !paths.contains(&path[..end].to_vec()) {
                    paths.push(path[..end].to_vec());
                }
            }
        }
        paths.sort();
        for path in paths {
            let found = modules.iter().position(|(p, _, _)| *p == path);
            let (items, span) = match found {
                Some(index) => {
                    let (_, items, span) = modules.remove(index);
                    (items, span)
                }
                None => (Vec::new(), None),
            };
            self.modules.push(Module { path, items, span });
        }
        Ok(())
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

fn io_error(path: &Path, error: &std::io::Error) -> Diagnostic {
    Diagnostic::unlocated(format!("cannot read {}: {error}", path.display()))
}

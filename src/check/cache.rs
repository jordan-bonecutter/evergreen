use std::collections::HashSet;
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

const BUILD: &str = env!("EVG_BUILD");

#[derive(Default)]
pub struct Cache {
    proved: HashSet<u64>,
    file: Option<File>,
}

impl Cache {
    pub fn open() -> Cache {
        Cache::named("proofs")
    }

    pub fn named(name: &str) -> Cache {
        let Some(path) = location(name) else { return Cache::default() };
        let _ = path.parent().map(std::fs::create_dir_all);
        let proved = File::open(&path).map(|f| BufReader::new(f).lines().map_while(Result::ok).filter_map(|l| u64::from_str_radix(&l, 16).ok()).collect()).unwrap_or_default();
        let file = OpenOptions::new().append(true).create(true).open(&path).ok();
        Cache { proved, file }
    }

    pub fn contains(&self, key: u64) -> bool {
        self.proved.contains(&key)
    }

    pub fn record(&mut self, key: u64) {
        if self.proved.insert(key) {
            if let Some(file) = &mut self.file {
                let _ = writeln!(file, "{key:016x}");
            }
        }
    }
}

fn location(name: &str) -> Option<PathBuf> {
    if std::env::var_os("EVG_NO_CACHE").is_some() {
        return None;
    }
    match std::env::var_os("EVG_CACHE") {
        Some(path) => Some(PathBuf::from(path).with_extension(name)),
        None => own(name),
    }
}

fn own(name: &str) -> Option<PathBuf> {
    let home = std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))?;
    let caches = home.join("evergreen");
    let build = caches.join(BUILD);
    if !build.exists() {
        retire(&caches);
    }
    Some(build.join(name))
}

fn retire(caches: &Path) {
    std::fs::read_dir(caches).into_iter().flatten().flatten().map(|entry| entry.path()).for_each(|path| {
        let _ = if path.is_dir() { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };
    });
}

pub fn fingerprint(text: &str) -> u64 {
    fnv(fnv(0xcbf29ce484222325, BUILD.as_bytes()), text.as_bytes())
}

pub fn key(hypotheses: &[String], goal: &str) -> u64 {
    let mut names: Vec<String> = Vec::new();
    let mut hash = fnv(0xcbf29ce484222325, BUILD.as_bytes());
    for text in hypotheses.iter().map(String::as_str).chain([goal, "\n"]) {
        hash = fnv(hash, canonical(text, &mut names).as_bytes());
        hash = fnv(hash, b"\n");
    }
    hash
}

fn canonical(text: &str, names: &mut Vec<String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(k) = rest.find(['#', '?']) {
        out.push_str(&rest[..k]);
        let digits = rest[k + 1..].chars().take_while(char::is_ascii_digit).count();
        if digits == 0 {
            out.push_str(&rest[k..k + 1]);
            rest = &rest[k + 1..];
            continue;
        }
        let symbol = &rest[k..k + 1 + digits];
        let index = match names.iter().position(|n| n == symbol) {
            Some(index) => index,
            None => {
                names.push(symbol.to_owned());
                names.len() - 1
            }
        };
        out.push_str(&rest[k..k + 1]);
        out.push_str(&index.to_string());
        rest = &rest[k + 1 + digits..];
    }
    out.push_str(rest);
    out
}

fn fnv(mut hash: u64, bytes: &[u8]) -> u64 {
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

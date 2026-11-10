use std::path::{Path, PathBuf};

fn sources(directory: &Path) -> Vec<PathBuf> {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(directory).expect("the compiler's sources can be listed").map(|entry| entry.expect("a source entry can be read").path()).collect();
    entries.sort();
    entries.into_iter().flat_map(|path| if path.is_dir() { sources(&path) } else { vec![path] }).collect()
}

fn fnv(hash: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(hash, |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3))
}

fn main() {
    let inputs = sources(Path::new("src")).into_iter().chain(sources(Path::new("core"))).chain([PathBuf::from("Cargo.lock")]);
    let build = inputs.fold(0xcbf29ce484222325, |hash, path| {
        let contents = std::fs::read(&path).expect("a compiler source can be read");
        fnv(fnv(hash, path.to_string_lossy().as_bytes()), &contents)
    });
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=core");
    println!("cargo:rerun-if-changed=Cargo.lock");
    println!("cargo:rustc-env=EVG_BUILD={build:016x}");
}

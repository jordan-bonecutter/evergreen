use std::fs;
use std::path::Path;

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    collect(&root.join("std"), root, &mut files);
    collect(&root.join("targets"), root, &mut files);
    files.sort();
    let mut out = String::from("pub const FILES: &[(&str, &str)] = &[\n");
    for file in &files {
        out.push_str(&format!("    ({:?}, include_str!({:?})),\n", file, root.join(file).display().to_string()));
        println!("cargo:rerun-if-changed={}", root.join(file).display());
    }
    out.push_str("];\n");
    println!("cargo:rerun-if-changed=std");
    println!("cargo:rerun-if-changed=targets");
    fs::write(Path::new(&std::env::var("OUT_DIR").unwrap()).join("embedded.rs"), out).unwrap();
}

fn collect(directory: &Path, root: &Path, files: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(directory) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, root, files);
        } else if path.extension().is_some_and(|ext| ext == "evg") {
            files.push(path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"));
        }
    }
}

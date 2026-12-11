//! Embeds every `content/<subject>/*.toml` chapter file into the binary, so the question bank
//! ships inside `etudier` with no runtime file lookup. Generates `$OUT_DIR/embedded.rs`, a
//! `&[(&str, &str)]` of `(relative path, file contents)` pairs, sorted for a stable order.

use std::fs;
use std::path::Path;

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
    println!("cargo:rerun-if-changed={}", root.display());

    let mut files = Vec::new();
    if let Ok(subjects) = fs::read_dir(&root) {
        for subject in subjects.flatten() {
            let path = subject.path();
            if !path.is_dir() {
                continue;
            }
            println!("cargo:rerun-if-changed={}", path.display());
            for entry in fs::read_dir(&path).into_iter().flatten().flatten() {
                let file = entry.path();
                if file.extension().is_some_and(|e| e == "toml") {
                    println!("cargo:rerun-if-changed={}", file.display());
                    files.push(file);
                }
            }
        }
    }
    files.sort();

    let mut out = String::from("pub static EMBEDDED: &[(&str, &str)] = &[\n");
    for file in &files {
        let rel = file
            .strip_prefix(&root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        out.push_str(&format!(
            "    ({rel:?}, include_str!({:?})),\n",
            file.to_string_lossy()
        ));
    }
    out.push_str("];\n");

    let dest = Path::new(&std::env::var("OUT_DIR").unwrap()).join("embedded.rs");
    fs::write(dest, out).unwrap();
}

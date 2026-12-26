//! Embed every `themes/*.json` into the binary so adding a theme = adding a JSON file.
//! Generates `$OUT_DIR/themes_index.rs` with a `THEME_FILES` slice.

use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let themes_dir = manifest.join("themes");
    println!("cargo:rerun-if-changed={}", themes_dir.display());

    let mut files: Vec<PathBuf> = fs::read_dir(&themes_dir)
        .expect("crates/apilogue-app/themes must exist")
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("json"))
        .collect();
    files.sort();

    let mut out = String::from("pub const THEME_FILES: &[&str] = &[\n");
    for file in files {
        println!("cargo:rerun-if-changed={}", file.display());
        let path = file.display().to_string().replace('\\', "/");
        out.push_str(&format!("    include_str!(\"{path}\"),\n"));
    }
    out.push_str("];\n");

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    fs::write(out_dir.join("themes_index.rs"), out).expect("write themes_index.rs");
}

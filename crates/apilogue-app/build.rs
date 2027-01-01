//! Embed every `themes/*.json` into the binary so adding a theme = adding a JSON file.
//! Generates `$OUT_DIR/themes_index.rs` with a `THEME_FILES` slice.

use std::env;
use std::fs;
use std::path::PathBuf;

fn git_output(repo: &PathBuf, args: &[&str]) -> Option<String> {
    let output = std::process::Command::new("git")
        .current_dir(repo)
        .args(args)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let value = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let repo = manifest
        .parent()
        .and_then(|p| p.parent())
        .map(|p| p.to_path_buf());
    if let Some(repo) = &repo {
        let git_dir = repo.join(".git");
        if git_dir.exists() {
            println!("cargo:rerun-if-changed={}", git_dir.join("HEAD").display());
            println!("cargo:rerun-if-changed={}", git_dir.join("refs").display());
        }
        let commit = git_output(repo, &["rev-parse", "--short", "HEAD"])
            .unwrap_or_else(|| "unknown".into());
        let branch = git_output(repo, &["rev-parse", "--abbrev-ref", "HEAD"])
            .unwrap_or_else(|| "unknown".into());
        let number = git_output(repo, &["rev-list", "--count", "HEAD"])
            .unwrap_or_else(|| "0".into());
        let built_at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        println!("cargo:rustc-env=APILOGUE_GIT_COMMIT={commit}");
        println!("cargo:rustc-env=APILOGUE_GIT_BRANCH={branch}");
        println!("cargo:rustc-env=APILOGUE_BUILD_NUMBER={number}");
        println!("cargo:rustc-env=APILOGUE_BUILT_AT={built_at}");
    }
    let themes_dir = manifest.join("themes");
    println!("cargo:rerun-if-changed={}", themes_dir.display());
    let locales_dir = manifest.join("locales");
    println!("cargo:rerun-if-changed={}", locales_dir.display());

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

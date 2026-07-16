//! Turn the user's path arguments into the concrete set of files to analyze.
//!
//! Shared by `vcl lint` (`.vcl` files) and `vcl test` (`.vtc` files) — same
//! walk/ignore machinery, parameterized by extension, so the two subcommands
//! don't drift in how they interpret paths. A path may be a single file
//! (analyzed regardless of extension — the user asked for it explicitly) or
//! a directory (walked for matching extensions).

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use globset::{Glob, GlobSet, GlobSetBuilder};
use walkdir::WalkDir;

/// Build a matcher from config ignore globs. An empty set matches nothing.
pub fn build_ignore(patterns: &[String]) -> Result<GlobSet> {
    let mut builder = GlobSetBuilder::new();
    for pattern in patterns {
        builder.add(Glob::new(pattern).with_context(|| format!("invalid ignore glob: {pattern}"))?);
    }
    builder.build().context("failed to compile ignore globs")
}

fn has_extension(path: &Path, extensions: &[&str]) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| extensions.iter().any(|k| k.eq_ignore_ascii_case(e)))
        .unwrap_or(false)
}

/// Expand `inputs` into the ordered, de-duplicated list of files to analyze,
/// walking directories for files matching `extensions`.
pub fn collect_files(
    inputs: &[PathBuf],
    extensions: &[&str],
    ignore: &GlobSet,
) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();

    for input in inputs {
        if input.is_file() {
            if !ignore.is_match(input) {
                files.push(input.clone());
            }
            continue;
        }

        for entry in WalkDir::new(input).into_iter().filter_map(|e| e.ok()) {
            let path = entry.path();
            if entry.file_type().is_file()
                && has_extension(path, extensions)
                && !ignore.is_match(path)
            {
                files.push(path.to_path_buf());
            }
        }
    }

    files.sort();
    files.dedup();
    Ok(files)
}

//! `vcl lint` — direct port of nasm-lint's CLI shape onto `vcl-core`.
//! Responsibilities are deliberately thin: parse arguments, load config,
//! discover files, feed each to `vcl_core::analyze`, render, choose an exit
//! code. All analysis logic lives in the core crate.

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, Result};
use vcl_core::{analyze, Config, Severity, SourceFile};

use crate::discover;
use crate::render::lint::{self, FileResult};

pub const VCL_EXTENSIONS: &[&str] = &["vcl"];

pub struct LintOptions {
    pub paths: Vec<PathBuf>,
    pub format: LintFormat,
    pub config: Config,
    pub max_severity: Severity,
}

#[derive(Debug, Clone, Copy)]
pub enum LintFormat {
    Human,
    Json,
    Sarif,
}

pub fn run(opts: LintOptions) -> Result<ExitCode> {
    let ignore = discover::build_ignore(&opts.config.ignore)?;
    let files = discover::collect_files(&opts.paths, VCL_EXTENSIONS, &ignore)?;

    let mut results = Vec::with_capacity(files.len());
    for path in &files {
        let text =
            std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        let source = SourceFile::new(path.clone(), text);
        let diagnostics = analyze(&source, &opts.config);
        results.push(FileResult { path, diagnostics });
    }

    let output = match opts.format {
        LintFormat::Human => lint::human(&results),
        LintFormat::Json => lint::json(&results),
        LintFormat::Sarif => lint::sarif(&results),
    };
    print!("{output}");

    let failed = lint::max_severity(&results).is_some_and(|worst| worst.meets(opts.max_severity));
    Ok(if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

//! `vcl test` — wraps the real `varnishtest`/`varnishd` binaries. See
//! `CLAUDE.md` for why this doesn't (and shouldn't) simulate VCL execution
//! itself.

pub mod prevalidate;
pub mod runner;

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, Result};
use vcl_core::{Config, Severity};

use crate::discover;
use crate::render;
use runner::VtcStatus;

#[derive(Debug, Clone, Copy)]
pub enum TestFormat {
    Human,
    Json,
    Junit,
}

pub struct TestOptions {
    pub paths: Vec<PathBuf>,
    pub format: TestFormat,
    pub config: Config,
    /// Gates prevalidation findings only — a real `.vtc` pass/fail is
    /// binary and always fails the run regardless of this threshold.
    pub max_severity: Severity,
    pub varnishtest_bin: String,
    pub prevalidate: bool,
}

pub fn run(opts: TestOptions) -> Result<ExitCode> {
    let ignore = discover::build_ignore(&opts.config.ignore)?;
    let files = discover::collect_files(&opts.paths, &["vtc"], &ignore)?;

    let varnishtest_bin = runner::resolve_varnishtest_bin(&opts.varnishtest_bin)?;

    let mut results = Vec::with_capacity(files.len());
    for path in &files {
        let text =
            std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;

        if opts.prevalidate {
            let findings = prevalidate::prevalidate(&text, &opts.config);
            if let Some(gating) = findings
                .iter()
                .find(|d| d.severity.meets(opts.max_severity))
            {
                let reason = format!("prevalidation failed: [{}] {}", gating.code, gating.message);
                results.push(runner::skipped(path, reason));
                continue;
            }
        }

        results.push(runner::run_vtc(path, &varnishtest_bin)?);
    }

    let output = match opts.format {
        TestFormat::Human => render::test::human(&results),
        TestFormat::Json => render::test::json(&results),
        TestFormat::Junit => render::test::junit(&results),
    };
    print!("{output}");

    let failed = render::test::any_failed(&results)
        || results.iter().any(|r| r.status == VtcStatus::Skipped);
    Ok(if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

//! Subprocess wrapper around the real `varnishtest` binary.
//!
//! `vcl test` has zero VCL-execution capability of its own — actually
//! running VCL requires Varnish's real request-processing engine, so this
//! module's only job is invoking that engine correctly and capturing its
//! result, never simulating it. `Command`'s argument-list form is used
//! throughout, never a shell string, so there is no injection surface even
//! though the file path comes from directory-walk input.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VtcStatus {
    Pass,
    Fail,
    /// Not run at all — a `MustFix` prevalidation finding short-circuited it
    /// (see `prevalidate.rs`), or `varnishtest` itself could not be resolved.
    Skipped,
}

pub struct VtcResult {
    pub path: PathBuf,
    pub status: VtcStatus,
    pub duration: Duration,
    pub stdout: String,
    pub stderr: String,
    pub exit_code: Option<i32>,
    /// Non-empty only when `status == Skipped` because of a prevalidation
    /// finding — the human/JSON/JUnit renderers surface these directly
    /// rather than the (never-produced) varnishtest output.
    pub skip_reason: Option<String>,
}

/// Resolve `configured` (a bare name or an explicit path) to an invocable
/// `varnishtest` binary once, before processing any file — fail fast with an
/// actionable message if it can't be found, rather than failing bewilderingly
/// partway through a batch.
pub fn resolve_varnishtest_bin(configured: &str) -> Result<PathBuf> {
    if configured.contains(std::path::MAIN_SEPARATOR) {
        let path = PathBuf::from(configured);
        if path.is_file() {
            return Ok(path);
        }
        anyhow::bail!("varnishtest binary not found at '{}'", path.display());
    }
    which::which(configured).with_context(|| {
        format!(
            "'{configured}' not found on PATH — install Varnish (e.g. `brew install varnish` or \
             `apt install varnish`) or pass --varnishtest-bin <path>"
        )
    })
}

/// Run one `.vtc` file through the real `varnishtest` binary.
pub fn run_vtc(path: &Path, varnishtest_bin: &Path) -> Result<VtcResult> {
    let start = Instant::now();
    let output = Command::new(varnishtest_bin)
        .arg("-v")
        .arg(path)
        .output()
        .with_context(|| format!("invoking {}", varnishtest_bin.display()))?;

    Ok(VtcResult {
        path: path.to_owned(),
        status: if output.status.success() {
            VtcStatus::Pass
        } else {
            VtcStatus::Fail
        },
        duration: start.elapsed(),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        exit_code: output.status.code(),
        skip_reason: None,
    })
}

pub fn skipped(path: &Path, reason: impl Into<String>) -> VtcResult {
    VtcResult {
        path: path.to_owned(),
        status: VtcStatus::Skipped,
        duration: Duration::ZERO,
        stdout: String::new(),
        stderr: String::new(),
        exit_code: None,
        skip_reason: Some(reason.into()),
    }
}

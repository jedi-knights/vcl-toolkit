//! `vcl lsp` — reserved for M8. Not implemented yet.
//!
//! When built, this becomes a `tower-lsp` server wrapping `vcl_core::analyze`
//! verbatim for `.vcl` files, plus (stretch) hover/diagnostics for `.vtc`
//! files via the shared `vcl_core::vtc` parser. It stays a subcommand of the
//! one `vcl` binary rather than a separate binary (unlike nasm-lint's
//! `nasmlint-lsp`) — see `CLAUDE.md`'s "non-obvious decisions".

use std::process::ExitCode;

use anyhow::Result;

pub fn run() -> Result<ExitCode> {
    eprintln!("vcl lsp: not implemented yet (planned for M8) — see TODO.md");
    Ok(ExitCode::FAILURE)
}

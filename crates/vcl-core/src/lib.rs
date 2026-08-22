//! `vcl-core` — the analysis engine behind vcl-toolkit.
//!
//! This crate is pure: it does no filesystem or network I/O and knows
//! nothing about CLIs, SARIF, JUnit, or subprocesses. Callers load a
//! [`SourceFile`], hand it and a [`Config`] to [`analyze`], and render the
//! returned [`Diagnostic`]s however they like. That separation is what lets
//! `vcl lint` and `vcl test`'s inline-VCL prevalidation step share one
//! implementation of every rule — and what a future `vcl lsp` would reuse
//! too. It is deliberately not named `vcllint-core`: its scope (including
//! `vtc.rs`) already outgrows "lint only" — see `CLAUDE.md`.
//!
//! Pipeline: source -> lex -> parse -> resolve symbols -> resolve version ->
//! run rules -> diagnostics. See `engine::analyze`.

pub mod analysis;
pub mod ast;
pub mod builtins;
pub mod config;
pub mod diagnostics;
pub mod dialect;
pub mod engine;
pub mod lexer;
pub mod parser;
pub mod rules;
pub mod source;
pub mod symbols;
pub mod version;
pub mod vtc;

pub use analysis::{Analysis, Model};
pub use config::Config;
pub use diagnostics::{Diagnostic, Severity, Span};
pub use dialect::Dialect;
pub use engine::analyze;
pub use source::SourceFile;
pub use version::VclVersion;

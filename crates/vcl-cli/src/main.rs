//! `vcl` — the one binary. Subcommands (`lint`, `test`, `lsp`) replace what
//! would otherwise be separate binaries (as in nasm-lint's `nasmlint` +
//! `nasmlint-lsp`) — see `CLAUDE.md` for why. Each subcommand's own module
//! is thin: parse arguments, load config, discover files, delegate to
//! `vcl-core`, render, choose an exit code.

mod discover;
mod harness;
mod lint;
mod lsp;
mod render;

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, Result};
use clap::{Args, Parser, Subcommand, ValueEnum};
use vcl_core::{Config, Severity};

/// Default config filename searched for in the current directory. Named
/// after the repo (`vcl-toolkit`), not the shorter binary (`vcl`).
const CONFIG_FILENAME: &str = ".vcltoolkit.toml";

#[derive(Debug, Parser)]
#[command(
    name = "vcl",
    version,
    about = "Static analysis and test harness for VCL"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Static analysis of .vcl files.
    Lint(LintArgs),
    /// Run .vtc test files through the real varnishtest binary.
    Test(TestArgs),
    /// Language server (reserved — not implemented yet, see TODO.md).
    Lsp,
}

#[derive(Debug, Args)]
struct LintArgs {
    /// Files or directories to analyze (directories are walked for .vcl).
    #[arg(default_value = ".")]
    paths: Vec<PathBuf>,

    #[arg(long, value_enum, default_value = "human")]
    format: LintFormatArg,

    /// Path to a config file (defaults to ./.vcltoolkit.toml if present).
    #[arg(long)]
    config: Option<PathBuf>,

    /// Exit non-zero when any finding is at least this severe.
    #[arg(long, value_enum, default_value = "must-fix")]
    max_severity: SeverityArg,
}

#[derive(Debug, Args)]
struct TestArgs {
    /// Files or directories to run (directories are walked for .vtc).
    #[arg(default_value = ".")]
    paths: Vec<PathBuf>,

    #[arg(long, value_enum, default_value = "human")]
    format: TestFormatArg,

    /// Path to a config file (defaults to ./.vcltoolkit.toml if present).
    #[arg(long)]
    config: Option<PathBuf>,

    /// Gates prevalidation findings only — a real .vtc pass/fail always
    /// fails the run regardless of this threshold.
    #[arg(long, value_enum, default_value = "must-fix")]
    max_severity: SeverityArg,

    /// Override the varnishtest binary (defaults to config, then PATH).
    #[arg(long)]
    varnishtest_bin: Option<String>,

    /// Skip running inline VCL through the lint core before shelling out.
    #[arg(long)]
    no_prevalidate: bool,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum LintFormatArg {
    Human,
    Json,
    Sarif,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum TestFormatArg {
    Human,
    Json,
    Junit,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum SeverityArg {
    MustFix,
    ShouldFix,
    Consider,
}

impl From<SeverityArg> for Severity {
    fn from(s: SeverityArg) -> Self {
        match s {
            SeverityArg::MustFix => Severity::MustFix,
            SeverityArg::ShouldFix => Severity::ShouldFix,
            SeverityArg::Consider => Severity::Consider,
        }
    }
}

impl From<LintFormatArg> for lint::LintFormat {
    fn from(f: LintFormatArg) -> Self {
        match f {
            LintFormatArg::Human => lint::LintFormat::Human,
            LintFormatArg::Json => lint::LintFormat::Json,
            LintFormatArg::Sarif => lint::LintFormat::Sarif,
        }
    }
}

impl From<TestFormatArg> for harness::TestFormat {
    fn from(f: TestFormatArg) -> Self {
        match f {
            TestFormatArg::Human => harness::TestFormat::Human,
            TestFormatArg::Json => harness::TestFormat::Json,
            TestFormatArg::Junit => harness::TestFormat::Junit,
        }
    }
}

fn load_config(explicit: Option<&PathBuf>) -> Result<Config> {
    let path = match explicit {
        Some(p) => Some(p.clone()),
        None => {
            let default = PathBuf::from(CONFIG_FILENAME);
            default.is_file().then_some(default)
        }
    };
    match path {
        Some(p) => {
            let text = std::fs::read_to_string(&p)
                .with_context(|| format!("reading config {}", p.display()))?;
            Config::from_toml(&text).with_context(|| format!("parsing config {}", p.display()))
        }
        None => Ok(Config::default()),
    }
}

fn run(cli: Cli) -> Result<ExitCode> {
    match cli.command {
        Command::Lint(args) => {
            let config = load_config(args.config.as_ref())?;
            lint::run(lint::LintOptions {
                paths: args.paths,
                format: args.format.into(),
                config,
                max_severity: args.max_severity.into(),
            })
        }
        Command::Test(args) => {
            let config = load_config(args.config.as_ref())?;
            let varnishtest_bin = args
                .varnishtest_bin
                .unwrap_or_else(|| config.harness.varnishtest_bin.clone());
            let prevalidate = !args.no_prevalidate && config.harness.prevalidate;
            harness::run(harness::TestOptions {
                paths: args.paths,
                format: args.format.into(),
                max_severity: args.max_severity.into(),
                config,
                varnishtest_bin,
                prevalidate,
            })
        }
        Command::Lsp => lsp::run(),
    }
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(code) => code,
        Err(err) => {
            eprintln!("vcl: {err:#}");
            ExitCode::FAILURE
        }
    }
}

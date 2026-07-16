//! The analysis model handed to rules.
//!
//! [`Model`] owns the results of the front end (parsed program, symbol table,
//! resolved VCL version); [`Analysis`] is the borrowed view a
//! [`Rule`](crate::rules::Rule) sees. Splitting ownership from the view means
//! the model is built once per file and every rule shares it.
//!
//! `version: ResolvedVersion` is present from the very first milestone that
//! has anything to resolve — not bolted on later — because the variable-scope
//! table (`builtins::vars`) needs it from day one and nothing else in this
//! struct should ever need version-specific branching to accommodate it
//! being added late.

use crate::ast::Program;
use crate::config::Config;
use crate::parser::parse;
use crate::source::SourceFile;
use crate::symbols::{resolve, SymbolTable};
use crate::version::{ResolvedVersion, VclVersion, VersionSource};

/// Everything the front end derives from one source file.
pub struct Model {
    pub program: Program,
    pub symbols: SymbolTable,
    pub version: ResolvedVersion,
}

impl Model {
    /// Run the front end over a file: parse → resolve symbols → resolve
    /// version. Takes `config` (unlike nasm-lint's `Model::build(file)`,
    /// which needs no config at this stage) because the fleet-wide
    /// `vcl_version` override, when set, must win over each file's own
    /// pragma — that decision has to be made once, here, not re-derived by
    /// every version-aware rule.
    pub fn build(file: &SourceFile, config: &Config) -> Model {
        let program = parse(&file.text);
        let symbols = resolve(&program);
        let version = resolve_version(&program, config);
        Model {
            program,
            symbols,
            version,
        }
    }
}

fn resolve_version(program: &Program, config: &Config) -> ResolvedVersion {
    let pragma_version = program
        .version
        .as_ref()
        .and_then(|p| VclVersion::from_parts(p.major, p.minor));

    match config.vcl_version {
        Some(override_version) => ResolvedVersion {
            version: override_version,
            source: VersionSource::ConfigOverride,
            pragma_version,
        },
        None => ResolvedVersion {
            version: pragma_version.unwrap_or_else(VclVersion::latest),
            source: VersionSource::Pragma,
            pragma_version,
        },
    }
}

/// Read-only view of everything a rule may inspect for one file.
pub struct Analysis<'a> {
    pub file: &'a SourceFile,
    pub program: &'a Program,
    pub symbols: &'a SymbolTable,
    pub version: ResolvedVersion,
}

impl<'a> Analysis<'a> {
    /// Borrow a view over `file` backed by `model`.
    pub fn new(file: &'a SourceFile, model: &'a Model) -> Self {
        Analysis {
            file,
            program: &model.program,
            symbols: &model.symbols,
            version: model.version,
        }
    }
}

//! `VL0xx` — syntax and version-pragma rules.

use crate::analysis::Analysis;
use crate::ast::{walk_stmts, Expr, Stmt, TopLevel};
use crate::diagnostics::{Diagnostic, Severity, Span};
use crate::rules::Rule;
use crate::version::{VclVersion, VersionSource};

/// `VL001` — every VCL file must start with a `vcl X.Y;` pragma.
pub struct MissingVersionPragma;

impl Rule for MissingVersionPragma {
    fn run(&self, analysis: &Analysis, out: &mut Vec<Diagnostic>) {
        if analysis.program.version.is_none() {
            out.push(Diagnostic::new(
                "VL001",
                Severity::MustFix,
                Span::point(1, 1),
                "missing `vcl X.Y;` version pragma — every VCL file must declare its version as the first statement",
            ));
        }
    }
}

/// `VL002` — a pragma is present but declares a version that doesn't exist
/// (only `4.0` and `4.1` do, as of this writing).
pub struct UnsupportedVersion;

impl Rule for UnsupportedVersion {
    fn run(&self, analysis: &Analysis, out: &mut Vec<Diagnostic>) {
        if let Some(pragma) = &analysis.program.version {
            if VclVersion::from_parts(pragma.major, pragma.minor).is_none() {
                out.push(Diagnostic::new(
                    "VL002",
                    Severity::MustFix,
                    pragma.span,
                    format!(
                        "`vcl {}.{};` is not a supported VCL version — only 4.0 and 4.1 exist",
                        pragma.major, pragma.minor
                    ),
                ));
            }
        }
    }
}

/// `VL003` — the parser recovered from a malformed construct somewhere.
/// Surfaces every `Error` node in the tree so a syntax mistake is never
/// silently swallowed by recovery.
pub struct SyntaxError;

impl Rule for SyntaxError {
    fn run(&self, analysis: &Analysis, out: &mut Vec<Diagnostic>) {
        for item in &analysis.program.items {
            if let TopLevel::Error(span) = item {
                out.push(Diagnostic::new(
                    "VL003",
                    Severity::MustFix,
                    *span,
                    "syntax error — could not parse this top-level declaration",
                ));
            }
            if let TopLevel::Sub(sub) = item {
                walk_stmts(&sub.body, &mut |stmt| report_stmt_errors(stmt, out));
            }
        }
    }
}

fn report_stmt_errors(stmt: &Stmt, out: &mut Vec<Diagnostic>) {
    match stmt {
        Stmt::Error(span) => out.push(Diagnostic::new(
            "VL003",
            Severity::MustFix,
            *span,
            "syntax error — could not parse this statement",
        )),
        Stmt::Set { lhs, rhs, .. } => {
            report_expr_errors(lhs, out);
            report_expr_errors(rhs, out);
        }
        Stmt::Unset { var, .. } => report_expr_errors(var, out),
        Stmt::If { branches, .. } => {
            for (cond, _) in branches {
                report_expr_errors(cond, out);
            }
        }
        Stmt::Return {
            action: Some(action),
            ..
        } => {
            for arg in &action.args {
                report_expr_errors(arg, out);
            }
        }
        Stmt::New { ctor, .. } => report_expr_errors(ctor, out),
        Stmt::Expr(e) => report_expr_errors(e, out),
        Stmt::Call { .. } | Stmt::Return { action: None, .. } => {}
    }
}

fn report_expr_errors(expr: &Expr, out: &mut Vec<Diagnostic>) {
    if let Some(span) = find_error_span(expr) {
        out.push(Diagnostic::new(
            "VL003",
            Severity::MustFix,
            span,
            "syntax error in expression",
        ));
    }
}

fn find_error_span(expr: &Expr) -> Option<Span> {
    match expr {
        Expr::Error(span) => Some(*span),
        Expr::Call(_, args, _) => args.iter().find_map(find_error_span),
        Expr::BinOp(l, _, r, _) => find_error_span(l).or_else(|| find_error_span(r)),
        Expr::Not(inner, _) | Expr::Neg(inner, _) => find_error_span(inner),
        Expr::Ident(_, _)
        | Expr::Str(_, _)
        | Expr::Number(_, _)
        | Expr::Duration(_, _)
        | Expr::Bool(_, _) => None,
    }
}

/// `VL005` — a fleet-wide `vcl_version` override (`.vcltoolkit.toml`) is set
/// and disagrees with this file's own pragma. The override still wins for
/// every other version-aware rule (see `analysis::resolve_version`); this
/// rule exists so that disagreement is visible rather than silent.
pub struct VersionOverrideMismatch;

impl Rule for VersionOverrideMismatch {
    fn run(&self, analysis: &Analysis, out: &mut Vec<Diagnostic>) {
        if analysis.version.source != VersionSource::ConfigOverride {
            return;
        }
        let Some(pragma_version) = analysis.version.pragma_version else {
            return; // no valid pragma to disagree with — VL001/VL002 already cover that
        };
        if pragma_version != analysis.version.version {
            let span = analysis
                .program
                .version
                .as_ref()
                .map(|p| p.span)
                .unwrap_or(Span::point(1, 1));
            out.push(Diagnostic::new(
                "VL005",
                Severity::ShouldFix,
                span,
                format!(
                    "file declares `vcl {pragma_version};` but the configured `vcl_version` override is `{}` — the override is what rules apply",
                    analysis.version.version
                ),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Model;
    use crate::config::Config;
    use crate::source::SourceFile;

    fn run_rule(rule: &dyn Rule, text: &str, config: &Config) -> Vec<Diagnostic> {
        let file = SourceFile::new("test.vcl", text);
        let model = Model::build(&file, config);
        let analysis = Analysis::new(&file, &model);
        let mut out = Vec::new();
        rule.run(&analysis, &mut out);
        out
    }

    #[test]
    fn flags_missing_pragma() {
        let diags = run_rule(
            &MissingVersionPragma,
            "sub vcl_recv { return (pass); }",
            &Config::default(),
        );
        assert_eq!(diags[0].code, "VL001");
    }

    #[test]
    fn pragma_present_is_silent() {
        assert!(run_rule(&MissingVersionPragma, "vcl 4.1;\n", &Config::default()).is_empty());
    }

    #[test]
    fn flags_unsupported_version() {
        let diags = run_rule(&UnsupportedVersion, "vcl 5.0;\n", &Config::default());
        assert_eq!(diags[0].code, "VL002");
    }

    #[test]
    fn flags_recovered_syntax_error() {
        let diags = run_rule(&SyntaxError, "this is garbage;\n", &Config::default());
        assert_eq!(diags[0].code, "VL003");
    }

    #[test]
    fn flags_pragma_override_mismatch() {
        let config = Config::from_toml("vcl_version = \"4.0\"\n").unwrap();
        let diags = run_rule(
            &VersionOverrideMismatch,
            "vcl 4.1;\nsub vcl_recv { return (pass); }\n",
            &config,
        );
        assert_eq!(diags[0].code, "VL005");
    }

    #[test]
    fn no_mismatch_when_override_matches_pragma() {
        let config = Config::from_toml("vcl_version = \"4.1\"\n").unwrap();
        assert!(run_rule(&VersionOverrideMismatch, "vcl 4.1;\n", &config).is_empty());
    }
}

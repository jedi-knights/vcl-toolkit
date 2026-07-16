//! `VL4xx` — VMOD/import hygiene. Deliberately minimal for now: validating
//! that an `import` name is a real, bundled VMOD would require a bundled
//! VMOD registry this project doesn't have a trustworthy source for yet
//! (unlike the two flagship tables, which come from Varnish's own published
//! reference docs) — flagging an unrecognized *third-party* VMOD as an error
//! would be worse than not checking at all. See `CLAUDE.md`.

use crate::analysis::Analysis;
use crate::ast::{walk_stmts, Expr, Stmt, TopLevel};
use crate::diagnostics::{Diagnostic, Severity};
use crate::rules::Rule;

/// `VL400` — `ban()` is a deprecated built-in; `std.ban()` (via `import std;`)
/// is the supported replacement.
pub struct DeprecatedBan;

impl Rule for DeprecatedBan {
    fn run(&self, analysis: &Analysis, out: &mut Vec<Diagnostic>) {
        for item in &analysis.program.items {
            let TopLevel::Sub(sub) = item else { continue };
            walk_stmts(&sub.body, &mut |stmt| check_stmt(stmt, out));
        }
    }
}

fn check_stmt(stmt: &Stmt, out: &mut Vec<Diagnostic>) {
    match stmt {
        Stmt::Set { rhs, .. } | Stmt::Expr(rhs) => check_expr(rhs, out),
        Stmt::New { ctor, .. } => check_expr(ctor, out),
        Stmt::Return {
            action: Some(action),
            ..
        } => {
            for arg in &action.args {
                check_expr(arg, out);
            }
        }
        Stmt::Unset { .. }
        | Stmt::If { .. }
        | Stmt::Call { .. }
        | Stmt::Return { action: None, .. }
        | Stmt::Error(_) => {}
    }
}

fn check_expr(expr: &Expr, out: &mut Vec<Diagnostic>) {
    if let Expr::Call(name, args, span) = expr {
        if name == "ban" {
            out.push(Diagnostic::new(
                "VL400",
                Severity::ShouldFix,
                *span,
                "`ban()` is deprecated — use `std.ban()` (`import std;`) instead",
            ));
        }
        for arg in args {
            check_expr(arg, out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Model;
    use crate::config::Config;
    use crate::source::SourceFile;

    fn run_rule(text: &str) -> Vec<Diagnostic> {
        let file = SourceFile::new("test.vcl", text);
        let config = Config::default();
        let model = Model::build(&file, &config);
        let analysis = Analysis::new(&file, &model);
        let mut out = Vec::new();
        DeprecatedBan.run(&analysis, &mut out);
        out
    }

    #[test]
    fn flags_bare_ban_call() {
        let diags = run_rule("sub vcl_recv {\n ban(\"req.url ~ /foo\");\n return (pass);\n}\n");
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].code, "VL400");
    }

    #[test]
    fn std_ban_is_not_flagged() {
        let diags = run_rule(
            "import std;\nsub vcl_recv {\n std.ban(\"req.url ~ /foo\");\n return (pass);\n}\n",
        );
        assert!(diags.is_empty());
    }
}

//! `VL3xx` — flagship check 2: built-in variable read/write scope, per
//! built-in subroutine *and* per VCL version. Data-driven against
//! `builtins::vars` — no branch here ever tests `if version == ...`
//! directly; version-dependence lives entirely in each variable's
//! [`crate::version::VersionRange`] grants.
//!
//! An unknown variable name (no entry in `builtins::vars::VCL_VARS`, even
//! after wildcard resolution) is silently ignored by this rule — it might be
//! a VMOD-provided field, a user header, or a genuinely undefined name, and
//! deciding which is a different rule's job (`VL1xx`), not this one's.

use crate::analysis::Analysis;
use crate::ast::{walk_expr_idents, walk_stmts, Expr, Stmt, TopLevel};
use crate::builtins::subs::BuiltinSub;
use crate::builtins::vars::is_granted;
use crate::diagnostics::{Diagnostic, Severity, Span};
use crate::rules::Rule;
use crate::version::VclVersion;

pub struct VarScopeViolation;

impl Rule for VarScopeViolation {
    fn run(&self, analysis: &Analysis, out: &mut Vec<Diagnostic>) {
        let version = analysis.version.version;
        for item in &analysis.program.items {
            let TopLevel::Sub(sub) = item else { continue };
            let Some(builtin) = BuiltinSub::from_name(&sub.name) else {
                continue;
            };
            walk_stmts(&sub.body, &mut |stmt| {
                check_stmt(stmt, builtin, version, out)
            });
        }
    }
}

fn check_stmt(stmt: &Stmt, sub: BuiltinSub, version: VclVersion, out: &mut Vec<Diagnostic>) {
    match stmt {
        Stmt::Set { lhs, rhs, .. } => {
            check_write(lhs, sub, version, out);
            walk_expr_idents(rhs, &mut |name, span| {
                check_read(name, span, sub, version, out)
            });
        }
        Stmt::Unset { var, .. } => check_write(var, sub, version, out),
        Stmt::If { branches, .. } => {
            for (cond, _) in branches {
                walk_expr_idents(cond, &mut |name, span| {
                    check_read(name, span, sub, version, out)
                });
            }
        }
        Stmt::Return {
            action: Some(action),
            ..
        } => {
            for arg in &action.args {
                walk_expr_idents(arg, &mut |name, span| {
                    check_read(name, span, sub, version, out)
                });
            }
        }
        Stmt::New { ctor, .. } => {
            walk_expr_idents(ctor, &mut |name, span| {
                check_read(name, span, sub, version, out)
            });
        }
        Stmt::Expr(e) => {
            walk_expr_idents(e, &mut |name, span| {
                check_read(name, span, sub, version, out)
            });
        }
        Stmt::Call { .. } | Stmt::Return { action: None, .. } | Stmt::Error(_) => {}
    }
}

fn check_read(
    name: &str,
    span: Span,
    sub: BuiltinSub,
    version: VclVersion,
    out: &mut Vec<Diagnostic>,
) {
    if is_granted(name, sub, version, false).is_denied() {
        out.push(Diagnostic::new(
            "VL301",
            Severity::MustFix,
            span,
            format!(
                "`{name}` is not readable in `{}` under VCL {version}",
                sub.name()
            ),
        ));
    }
}

fn check_write(target: &Expr, sub: BuiltinSub, version: VclVersion, out: &mut Vec<Diagnostic>) {
    // `parse_lvalue` only ever produces `Expr::Ident` or `Expr::Error` — a
    // malformed target is already reported by `rules::syntax::SyntaxError`.
    let Expr::Ident(name, span) = target else {
        return;
    };
    if is_granted(name, sub, version, true).is_denied() {
        out.push(Diagnostic::new(
            "VL300",
            Severity::MustFix,
            *span,
            format!(
                "`{name}` is not writable in `{}` under VCL {version}",
                sub.name()
            ),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Model;
    use crate::config::Config;
    use crate::source::SourceFile;

    fn run_rule(text: &str, config: &Config) -> Vec<Diagnostic> {
        let file = SourceFile::new("test.vcl", text);
        let model = Model::build(&file, config);
        let analysis = Analysis::new(&file, &model);
        let mut out = Vec::new();
        VarScopeViolation.run(&analysis, &mut out);
        out
    }

    #[test]
    fn flags_beresp_read_in_vcl_recv() {
        let diags = run_rule(
            "vcl 4.1;\nsub vcl_recv {\n if (beresp.status == 200) {\n return (pass);\n }\n}\n",
            &Config::default(),
        );
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].code, "VL301");
    }

    #[test]
    fn allows_req_http_write_in_vcl_recv() {
        let diags = run_rule(
            "vcl 4.1;\nsub vcl_recv {\n set req.http.X-Foo = \"bar\";\n return (pass);\n}\n",
            &Config::default(),
        );
        assert!(diags.is_empty());
    }

    #[test]
    fn version_aware_req_proto_write() {
        let src = "vcl 4.1;\nsub vcl_recv {\n set req.proto = \"HTTP/1.1\";\n return (pass);\n}\n";
        let diags = run_rule(src, &Config::default());
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].code, "VL300");

        // Same source, but declared as VCL 4.0 — writable there.
        let src_4_0 =
            "vcl 4.0;\nsub vcl_recv {\n set req.proto = \"HTTP/1.1\";\n return (pass);\n}\n";
        assert!(run_rule(src_4_0, &Config::default()).is_empty());
    }

    #[test]
    fn config_override_wins_over_pragma() {
        let config = Config::from_toml("vcl_version = \"4.0\"\n").unwrap();
        // Pragma says 4.1 (where req.proto isn't writable), but the config
        // override forces 4.0 (where it is) — override must win.
        let src = "vcl 4.1;\nsub vcl_recv {\n set req.proto = \"HTTP/1.1\";\n return (pass);\n}\n";
        assert!(run_rule(src, &config).is_empty());
    }

    #[test]
    fn unknown_variable_is_not_flagged_by_this_rule() {
        let diags = run_rule(
            "vcl 4.1;\nsub vcl_recv {\n set req.http.X-Foo = my_vmod.some_field;\n return (pass);\n}\n",
            &Config::default(),
        );
        assert!(diags.is_empty());
    }

    #[test]
    fn user_subs_are_not_checked() {
        let diags = run_rule(
            "vcl 4.1;\nsub helper {\n set beresp.status = 200;\n}\n",
            &Config::default(),
        );
        assert!(diags.is_empty());
    }
}

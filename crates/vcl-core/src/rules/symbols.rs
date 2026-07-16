//! `VL1xx` — symbol/declaration rules: duplicates, unused declarations, and
//! undefined references.
//!
//! **Pragmatic subset** for undefined-reference detection: rather than
//! trying to guess whether every bare identifier "looks like" it should be a
//! backend/probe/acl name (a heuristic with real false-positive risk — bare
//! identifiers are also how built-in functions like `hash_data`/`ban` and
//! any bare top-level variable get referenced), this rule only checks the
//! two patterns real VCL actually uses to reference a declared ACL or
//! backend by name:
//!
//! - `<ip-or-string-expr> ~ name` / `!~ name` — an ACL match.
//! - `set req.backend_hint = name;` / `set bereq.backend = name;` — a
//!   backend selection.
//!
//! Extending this to probes (`.probe = name;` inside a `backend` body) is a
//! documented follow-up, not yet implemented — see `CLAUDE.md`.

use std::collections::HashMap;

use crate::analysis::Analysis;
use crate::ast::{walk_stmts, BinOpKind, Expr, Stmt, TopLevel};
use crate::diagnostics::{Diagnostic, Severity, Span};
use crate::rules::Rule;

/// `VL100` — an ACL match or backend-hint assignment names something that
/// isn't declared anywhere in the file.
pub struct UndefinedReference;

impl Rule for UndefinedReference {
    fn run(&self, analysis: &Analysis, out: &mut Vec<Diagnostic>) {
        let acl_names: std::collections::HashSet<&str> = analysis
            .symbols
            .acls
            .iter()
            .map(|d| d.name.as_str())
            .collect();
        let backend_names: std::collections::HashSet<&str> = analysis
            .symbols
            .backends
            .iter()
            .map(|d| d.name.as_str())
            .collect();

        for item in &analysis.program.items {
            let TopLevel::Sub(sub) = item else { continue };
            walk_stmts(&sub.body, &mut |stmt| {
                check_stmt_for_undefined(stmt, &acl_names, &backend_names, out)
            });
        }
    }
}

fn check_stmt_for_undefined(
    stmt: &Stmt,
    acls: &std::collections::HashSet<&str>,
    backends: &std::collections::HashSet<&str>,
    out: &mut Vec<Diagnostic>,
) {
    match stmt {
        Stmt::Set {
            lhs: Expr::Ident(name, _),
            rhs,
            ..
        } => {
            if (name == "req.backend_hint" || name == "bereq.backend") && backends.is_empty() {
                // No backends declared at all in this file — could be an
                // include-provided backend; do not flag (see module doc:
                // avoid false positives over completeness).
                return;
            }
            if let Expr::Ident(target, span) = rhs {
                if !target.contains('.')
                    && (name == "req.backend_hint" || name == "bereq.backend")
                    && !backends.contains(target.as_str())
                {
                    out.push(undefined("backend", target, *span));
                }
            }
        }
        Stmt::If { branches, .. } => {
            for (cond, _) in branches {
                check_expr_for_undefined_acl(cond, acls, out);
            }
        }
        _ => {}
    }
}

fn check_expr_for_undefined_acl(
    expr: &Expr,
    acls: &std::collections::HashSet<&str>,
    out: &mut Vec<Diagnostic>,
) {
    if let Expr::BinOp(l, op, r, _) = expr {
        if matches!(op, BinOpKind::Match | BinOpKind::NotMatch) {
            if let Expr::Ident(name, span) = r.as_ref() {
                if !name.contains('.') && !acls.contains(name.as_str()) {
                    out.push(undefined("ACL", name, *span));
                }
            }
        }
        check_expr_for_undefined_acl(l, acls, out);
        check_expr_for_undefined_acl(r, acls, out);
    }
}

fn undefined(kind: &str, name: &str, span: Span) -> Diagnostic {
    Diagnostic::new(
        "VL100",
        Severity::MustFix,
        span,
        format!("`{name}` is not a declared {kind} in this file"),
    )
}

/// `VL101` — a `backend`/`probe`/`acl`/`sub`/`import` name declared more than
/// once. Checked within each category separately (a backend and a probe
/// sharing a name is not checked here — unconfirmed whether VCL's own
/// compiler treats top-level names as one shared namespace or per-kind
/// namespaces, so this rule stays conservative rather than guess).
pub struct DuplicateDeclaration;

impl Rule for DuplicateDeclaration {
    fn run(&self, analysis: &Analysis, out: &mut Vec<Diagnostic>) {
        report_duplicates(
            "backend",
            analysis
                .symbols
                .backends
                .iter()
                .map(|d| (&d.name, d.name_span)),
            out,
        );
        report_duplicates(
            "probe",
            analysis
                .symbols
                .probes
                .iter()
                .map(|d| (&d.name, d.name_span)),
            out,
        );
        report_duplicates(
            "acl",
            analysis.symbols.acls.iter().map(|d| (&d.name, d.name_span)),
            out,
        );
        report_duplicates(
            "sub",
            analysis.symbols.subs.iter().map(|d| (&d.name, d.name_span)),
            out,
        );
        report_duplicates(
            "import",
            analysis
                .symbols
                .imports
                .iter()
                .map(|d| (&d.name, d.name_span)),
            out,
        );
    }
}

fn report_duplicates<'a>(
    kind: &str,
    decls: impl Iterator<Item = (&'a String, Span)>,
    out: &mut Vec<Diagnostic>,
) {
    let mut seen: HashMap<&str, Span> = HashMap::new();
    for (name, span) in decls {
        if name.is_empty() {
            continue; // recovery-produced empty name — already a VL003
        }
        if seen.contains_key(name.as_str()) {
            out.push(Diagnostic::new(
                "VL101",
                Severity::MustFix,
                span,
                format!("duplicate {kind} declaration `{name}`"),
            ));
        } else {
            seen.insert(name.as_str(), span);
        }
    }
}

/// `VL102` — a `probe`/`acl` is declared but never referenced, and not
/// covered by an `unused name;` suppression. Real Varnish's own compiler
/// rejects an unreferenced probe/acl by default (`unused` exists
/// specifically to suppress that) — so this is a correctness signal, not a
/// style one: unsuppressed, it will fail a real `varnishd` load. Confirmed
/// empirically against `varnishtest` (real Varnish 9.0.3): a lone,
/// unreferenced `acl` fails compilation with "Unused acl ..." — same
/// treatment applies to `probe`.
///
/// **Backends are handled separately, by [`UnusedBackend`]** — a *sole*
/// declared backend is never flagged, confirmed empirically the same way: a
/// single `backend default { ... }` with no `req.backend_hint`/`bereq.backend`
/// assignment anywhere compiles and runs fine (Varnish silently treats the
/// one declared backend as the implicit default), while a *second*,
/// genuinely unreferenced backend alongside it does fail compilation with
/// "Unused backend ...". Don't merge backends back into this loop without
/// re-adding that count check — the naive "unreferenced ⇒ unused" rule this
/// module started with was flat wrong for the single-backend case.
pub struct UnusedDeclaration;

impl Rule for UnusedDeclaration {
    fn run(&self, analysis: &Analysis, out: &mut Vec<Diagnostic>) {
        let refs = &analysis.symbols.ident_refs;
        let suppressed = &analysis.symbols.unused_suppressed;
        for (kind, decls) in [
            ("probe", &analysis.symbols.probes),
            ("acl", &analysis.symbols.acls),
        ] {
            for decl in decls {
                if decl.name.is_empty()
                    || suppressed.contains(&decl.name)
                    || refs.contains(&decl.name)
                {
                    continue;
                }
                out.push(Diagnostic::new(
                    "VL102",
                    Severity::MustFix,
                    decl.name_span,
                    format!(
                        "{kind} `{}` is declared but never referenced — add `unused {};` if this is intentional",
                        decl.name, decl.name
                    ),
                ));
            }
        }
    }
}

/// `VL102` (backends) — see [`UnusedDeclaration`]'s doc comment for the
/// empirical basis: a backend is only flagged unused when 2+ backends are
/// declared and this one is unreferenced by any of them. A sole backend is
/// always Varnish's implicit default and must never be flagged.
pub struct UnusedBackend;

impl Rule for UnusedBackend {
    fn run(&self, analysis: &Analysis, out: &mut Vec<Diagnostic>) {
        if analysis.symbols.backends.len() < 2 {
            return;
        }
        let refs = &analysis.symbols.ident_refs;
        let suppressed = &analysis.symbols.unused_suppressed;
        for decl in &analysis.symbols.backends {
            if decl.name.is_empty() || suppressed.contains(&decl.name) || refs.contains(&decl.name)
            {
                continue;
            }
            out.push(Diagnostic::new(
                "VL102",
                Severity::MustFix,
                decl.name_span,
                format!(
                    "backend `{}` is declared but never referenced — add `unused {};` if this is intentional",
                    decl.name, decl.name
                ),
            ));
        }
    }
}

/// `VL103` — `call target;` where `target` is not a declared subroutine.
pub struct UndefinedCallTarget;

impl Rule for UndefinedCallTarget {
    fn run(&self, analysis: &Analysis, out: &mut Vec<Diagnostic>) {
        for (target, span) in &analysis.symbols.call_targets {
            if analysis.symbols.find_sub(target).is_none() {
                out.push(Diagnostic::new(
                    "VL103",
                    Severity::MustFix,
                    *span,
                    format!(
                        "`call {target};` targets a subroutine that is not declared in this file"
                    ),
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Model;
    use crate::config::Config;
    use crate::source::SourceFile;

    fn run_rule(rule: &dyn Rule, text: &str) -> Vec<Diagnostic> {
        let file = SourceFile::new("test.vcl", text);
        let config = Config::default();
        let model = Model::build(&file, &config);
        let analysis = Analysis::new(&file, &model);
        let mut out = Vec::new();
        rule.run(&analysis, &mut out);
        out
    }

    #[test]
    fn flags_undefined_acl_match() {
        let diags = run_rule(
            &UndefinedReference,
            "sub vcl_recv {\n if (client.ip ~ nosuchacl) {\n return (pipe);\n }\n}\n",
        );
        assert_eq!(diags[0].code, "VL100");
    }

    #[test]
    fn declared_acl_is_not_flagged() {
        let diags = run_rule(
            &UndefinedReference,
            "acl local { \"localhost\"; }\nsub vcl_recv {\n if (client.ip ~ local) {\n return (pipe);\n }\n}\n",
        );
        assert!(diags.is_empty());
    }

    #[test]
    fn flags_undefined_backend_hint() {
        let diags = run_rule(
            &UndefinedReference,
            "backend default { .host = \"x\"; }\nsub vcl_recv {\n set req.backend_hint = nosuchbackend;\n return (pass);\n}\n",
        );
        assert_eq!(diags[0].code, "VL100");
    }

    #[test]
    fn flags_duplicate_backend() {
        let diags = run_rule(
            &DuplicateDeclaration,
            "backend b1 { .host = \"a\"; }\nbackend b1 { .host = \"b\"; }\n",
        );
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].code, "VL101");
    }

    #[test]
    fn sole_backend_is_never_flagged_even_if_unreferenced() {
        // Empirically confirmed against real Varnish (varnishtest 9.0.3): a
        // lone declared backend with no explicit req.backend_hint anywhere
        // compiles and runs fine — it's the implicit default. Flagging it
        // would be a false positive on one of the most common VCL patterns.
        let diags = run_rule(&UnusedBackend, "backend b1 { .host = \"a\"; }\n");
        assert!(diags.is_empty());
    }

    #[test]
    fn flags_unused_backend_among_two_without_suppression() {
        // Also empirically confirmed: with a second backend declared, an
        // unreferenced one among them does fail real compilation.
        let diags = run_rule(
            &UnusedBackend,
            "backend b1 { .host = \"a\"; }\nbackend b2 { .host = \"b\"; }\nsub vcl_recv {\n set req.backend_hint = b1;\n return (pass);\n}\n",
        );
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].code, "VL102");
    }

    #[test]
    fn unused_suppression_silences_it_even_among_two() {
        let diags = run_rule(
            &UnusedBackend,
            "backend b1 { .host = \"a\"; }\nbackend b2 { .host = \"b\"; }\nunused b2;\nsub vcl_recv {\n set req.backend_hint = b1;\n return (pass);\n}\n",
        );
        assert!(diags.is_empty());
    }

    #[test]
    fn referenced_backend_is_not_unused() {
        let diags = run_rule(
            &UnusedBackend,
            "backend b1 { .host = \"a\"; }\nbackend b2 { .host = \"b\"; }\nsub vcl_recv {\n set req.backend_hint = b1;\n if (true) {\n set req.backend_hint = b2;\n }\n return (pass);\n}\n",
        );
        assert!(diags.is_empty());
    }

    #[test]
    fn flags_undefined_call_target() {
        let diags = run_rule(
            &UndefinedCallTarget,
            "sub vcl_recv {\n call nosuchsub;\n return (pass);\n}\n",
        );
        assert_eq!(diags[0].code, "VL103");
    }

    #[test]
    fn declared_call_target_is_fine() {
        let diags = run_rule(
            &UndefinedCallTarget,
            "sub helper { return; }\nsub vcl_recv {\n call helper;\n return (pass);\n}\n",
        );
        assert!(diags.is_empty());
    }
}

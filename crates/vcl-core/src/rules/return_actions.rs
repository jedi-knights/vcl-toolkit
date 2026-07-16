//! `VL2xx` — flagship check 1: `return(action)` validity per built-in
//! subroutine. Purely data-driven against `builtins::subs::SUB_RETURN_TABLE`
//! — this rule never branches on which subroutine it's looking at; it only
//! looks the subroutine up and checks the action against the table.

use crate::analysis::Analysis;
use crate::ast::{walk_stmts, Stmt, TopLevel};
use crate::builtins::subs::{is_valid_action, BuiltinSub};
use crate::diagnostics::{Diagnostic, Severity};
use crate::rules::Rule;

/// `VL200` — a `return(action)` naming something not permitted in the
/// enclosing built-in subroutine (e.g. `return (pipe);` inside `vcl_deliver`).
pub struct InvalidReturnAction;

impl Rule for InvalidReturnAction {
    fn run(&self, analysis: &Analysis, out: &mut Vec<Diagnostic>) {
        for item in &analysis.program.items {
            let TopLevel::Sub(sub) = item else { continue };
            let Some(builtin) = BuiltinSub::from_name(&sub.name) else {
                continue;
            };
            walk_stmts(&sub.body, &mut |stmt| {
                if let Stmt::Return {
                    action: Some(action),
                    ..
                } = stmt
                {
                    if !is_valid_action(builtin, &action.name) {
                        out.push(Diagnostic::new(
                            "VL200",
                            Severity::MustFix,
                            action.name_span,
                            format!(
                                "`{}` is not a valid return action in `{}`",
                                action.name, sub.name
                            ),
                        ));
                    }
                }
            });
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
        InvalidReturnAction.run(&analysis, &mut out);
        out
    }

    #[test]
    fn flags_pipe_in_vcl_deliver() {
        let diags = run_rule("vcl 4.1;\nsub vcl_deliver {\n return (pipe);\n}\n");
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].code, "VL200");
        assert_eq!(diags[0].span.line, 3);
    }

    #[test]
    fn allows_deliver_in_vcl_deliver() {
        assert!(run_rule("vcl 4.1;\nsub vcl_deliver {\n return (deliver);\n}\n").is_empty());
    }

    #[test]
    fn allows_hash_and_pass_in_vcl_recv() {
        let src = "vcl 4.1;\nsub vcl_recv {\n if (req.method == \"PURGE\") {\n return (purge);\n }\n return (hash);\n}\n";
        assert!(run_rule(src).is_empty());
    }

    #[test]
    fn flags_lookup_in_vcl_recv() {
        // `lookup` belongs to vcl_hash, not vcl_recv.
        let diags = run_rule("vcl 4.1;\nsub vcl_recv {\n return (lookup);\n}\n");
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].code, "VL200");
    }

    #[test]
    fn user_subs_have_no_return_restriction() {
        assert!(run_rule("vcl 4.1;\nsub my_helper {\n return (anything_at_all);\n}\n").is_empty());
    }

    #[test]
    fn catches_invalid_action_nested_inside_if() {
        let src = "vcl 4.1;\nsub vcl_hash {\n if (req.url) {\n return (deliver);\n }\n return (lookup);\n}\n";
        let diags = run_rule(src);
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].span.line, 4);
    }
}

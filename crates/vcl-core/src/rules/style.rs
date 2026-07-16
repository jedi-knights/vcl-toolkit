//! Style rules (`VL5xx`). These operate purely on line text and need no
//! parsing, exactly like nasm-lint's own style rules — ported from there with
//! codes renumbered into the `VL` namespace.

use crate::analysis::Analysis;
use crate::diagnostics::{Diagnostic, Severity, Span};
use crate::rules::Rule;

/// `VL500` — trailing whitespace at the end of a line.
pub struct TrailingWhitespace;

impl Rule for TrailingWhitespace {
    fn run(&self, analysis: &Analysis, out: &mut Vec<Diagnostic>) {
        for (idx, line) in analysis.file.lines().iter().enumerate() {
            let trimmed = line.trim_end();
            if trimmed.len() == line.len() {
                continue;
            }
            let start = trimmed.chars().count() + 1;
            let end = line.chars().count() + 1;
            out.push(Diagnostic::new(
                "VL500",
                Severity::Consider,
                Span::range(idx + 1, start, end),
                "trailing whitespace",
            ));
        }
    }
}

/// `VL501` — indentation that mixes tabs and spaces on the same line.
pub struct MixedIndentation;

impl Rule for MixedIndentation {
    fn run(&self, analysis: &Analysis, out: &mut Vec<Diagnostic>) {
        for (idx, line) in analysis.file.lines().iter().enumerate() {
            let indent: &str = &line[..line.len() - line.trim_start().len()];
            if indent.contains(' ') && indent.contains('\t') {
                let end = indent.chars().count() + 1;
                out.push(Diagnostic::new(
                    "VL501",
                    Severity::ShouldFix,
                    Span::range(idx + 1, 1, end),
                    "indentation mixes tabs and spaces",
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
    fn flags_trailing_space() {
        let diags = run_rule(&TrailingWhitespace, "sub s { }  \n");
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].code, "VL500");
    }

    #[test]
    fn clean_source_is_silent() {
        assert!(run_rule(&TrailingWhitespace, "sub s { }\n").is_empty());
    }

    #[test]
    fn flags_space_then_tab_indent() {
        let diags = run_rule(&MixedIndentation, " \tset x = 1;\n");
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].code, "VL501");
    }

    #[test]
    fn consistent_indent_is_silent() {
        assert!(run_rule(&MixedIndentation, "\tset x = 1;\n    set y = 2;\n").is_empty());
    }
}

//! Rule engine — the Strategy pattern.
//!
//! Every check implements [`Rule`]. A rule is a pure function of the analysis
//! model to diagnostics: it inspects [`Analysis`] and pushes findings, never
//! doing I/O and never mutating shared state. New checks are added by
//! implementing the trait and registering the type in [`builtin_rules`].
//!
//! ## Codes are the unit of configuration, not rules
//!
//! Each [`Diagnostic`] carries its own `VL0xx` code and default severity. The
//! engine enables/disables and re-grades findings by **code**, because that
//! is how users think (`VL500 = "off"`), and because one rule may
//! legitimately emit several codes. Rule structs therefore carry no code of
//! their own; the [`catalog`] maps every code to its metadata for SARIF
//! descriptors and docs.

use crate::analysis::Analysis;
use crate::diagnostics::{Diagnostic, Severity};

mod return_actions;
mod style;
mod symbols;
mod syntax;
mod var_scope;
mod vmod;

/// A single static-analysis pass. Implementors set each diagnostic's code and
/// default severity as they emit it; the engine applies config afterwards.
pub trait Rule: Send + Sync {
    /// Inspect `analysis` and push any findings onto `out`.
    fn run(&self, analysis: &Analysis, out: &mut Vec<Diagnostic>);
}

/// The built-in rule set. This is the single registration point.
pub fn builtin_rules() -> Vec<Box<dyn Rule>> {
    vec![
        Box::new(syntax::MissingVersionPragma),
        Box::new(syntax::UnsupportedVersion),
        Box::new(syntax::SyntaxError),
        Box::new(syntax::VersionOverrideMismatch),
        Box::new(symbols::UndefinedReference),
        Box::new(symbols::DuplicateDeclaration),
        Box::new(symbols::UnusedDeclaration),
        Box::new(symbols::UnusedBackend),
        Box::new(symbols::UndefinedCallTarget),
        Box::new(return_actions::InvalidReturnAction),
        Box::new(var_scope::VarScopeViolation),
        Box::new(vmod::DeprecatedBan),
        Box::new(style::MixedIndentation),
        Box::new(style::TrailingWhitespace),
    ]
}

/// Static metadata for one rule code, used for SARIF rule descriptors and
/// documentation. The default severity lives at each rule's emit site (the
/// rule is the source of truth); this table describes the code.
pub struct RuleInfo {
    pub code: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub default_severity: Severity,
}

/// Every diagnostic code the toolkit can emit, in code order.
pub fn catalog() -> &'static [RuleInfo] {
    use Severity::*;
    &[
        RuleInfo {
            code: "VL001",
            name: "missing-version-pragma",
            description: "File does not start with a `vcl X.Y;` version pragma.",
            default_severity: MustFix,
        },
        RuleInfo {
            code: "VL002",
            name: "unsupported-version",
            description: "The declared VCL version is not 4.0 or 4.1.",
            default_severity: MustFix,
        },
        RuleInfo {
            code: "VL003",
            name: "syntax-error",
            description: "The parser recovered from a malformed construct.",
            default_severity: MustFix,
        },
        RuleInfo {
            code: "VL005",
            name: "version-override-mismatch",
            description: "A configured `vcl_version` override disagrees with this file's own pragma.",
            default_severity: ShouldFix,
        },
        RuleInfo {
            code: "VL100",
            name: "undefined-reference",
            description: "An ACL match or backend-hint assignment names an undeclared ACL/backend.",
            default_severity: MustFix,
        },
        RuleInfo {
            code: "VL101",
            name: "duplicate-declaration",
            description: "A backend/probe/acl/sub/import name is declared more than once.",
            default_severity: MustFix,
        },
        RuleInfo {
            code: "VL102",
            name: "unused-declaration",
            description: "A probe/acl (or a non-sole backend) is declared but never referenced and not suppressed with `unused`.",
            default_severity: MustFix,
        },
        RuleInfo {
            code: "VL103",
            name: "undefined-call-target",
            description: "`call target;` targets a subroutine that is not declared in this file.",
            default_severity: MustFix,
        },
        RuleInfo {
            code: "VL200",
            name: "invalid-return-action",
            description: "`return(action)` names something not permitted in the enclosing built-in subroutine.",
            default_severity: MustFix,
        },
        RuleInfo {
            code: "VL300",
            name: "variable-not-writable",
            description: "A built-in variable is written outside its valid subroutine/VCL-version scope.",
            default_severity: MustFix,
        },
        RuleInfo {
            code: "VL301",
            name: "variable-not-readable",
            description: "A built-in variable is read outside its valid subroutine/VCL-version scope.",
            default_severity: MustFix,
        },
        RuleInfo {
            code: "VL400",
            name: "deprecated-ban",
            description: "Bare `ban()` is deprecated; use `std.ban()`.",
            default_severity: ShouldFix,
        },
        RuleInfo {
            code: "VL500",
            name: "trailing-whitespace",
            description: "Line has trailing whitespace.",
            default_severity: Consider,
        },
        RuleInfo {
            code: "VL501",
            name: "mixed-indentation",
            description: "Leading indentation mixes tabs and spaces.",
            default_severity: ShouldFix,
        },
    ]
}

/// Look up a code's metadata, if it is a known rule.
pub fn lookup(code: &str) -> Option<&'static RuleInfo> {
    catalog().iter().find(|r| r.code == code)
}

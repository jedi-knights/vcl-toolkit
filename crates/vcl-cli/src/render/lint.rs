//! Output renderers for `vcl lint`. Each takes the full set of
//! `(file, diagnostics)` results and writes one representation:
//!
//! - `human`  — clickable `path:line:col` lines for terminals.
//! - `json`   — a flat array, easy to post-process in scripts.
//! - `sarif`  — SARIF 2.1.0 for GitHub code scanning / PR annotations.

use std::path::Path;

use serde_json::{json, Value};
use vcl_core::{Diagnostic, Severity};

/// One analyzed file and its findings.
pub struct FileResult<'a> {
    pub path: &'a Path,
    pub diagnostics: Vec<Diagnostic>,
}

/// Human-readable, one finding per line: `path:line:col: severity[CODE] message`.
pub fn human(results: &[FileResult<'_>]) -> String {
    let mut out = String::new();
    let mut total = 0usize;
    for result in results {
        for d in &result.diagnostics {
            total += 1;
            out.push_str(&format!(
                "{}:{}:{}: {} [{}] {}\n",
                result.path.display(),
                d.span.line,
                d.span.column,
                d.severity.label(),
                d.code,
                d.message,
            ));
        }
    }
    if total == 0 {
        out.push_str("No issues found.\n");
    } else {
        out.push_str(&format!("\n{total} issue(s) found.\n"));
    }
    out
}

/// Flat JSON array of findings, each tagged with its file path.
pub fn json(results: &[FileResult<'_>]) -> String {
    let items: Vec<Value> = results
        .iter()
        .flat_map(|r| {
            r.diagnostics.iter().map(move |d| {
                json!({
                    "file": r.path.display().to_string(),
                    "code": d.code,
                    "severity": d.severity,
                    "line": d.span.line,
                    "column": d.span.column,
                    "endColumn": d.span.end_column,
                    "message": d.message,
                })
            })
        })
        .collect();
    serde_json::to_string_pretty(&items).expect("serializable")
}

/// SARIF 2.1.0 log. Rule metadata is emitted for every code that appears in
/// the results so consumers can render descriptions alongside findings. The
/// shape is hand-built (rather than pulling a SARIF crate) to keep the
/// dependency surface small — same call nasm-lint's own renderer makes.
pub fn sarif(results: &[FileResult<'_>]) -> String {
    use std::collections::BTreeSet;

    let mut codes: BTreeSet<&str> = BTreeSet::new();
    let mut sarif_results = Vec::new();

    for file in results {
        for d in &file.diagnostics {
            codes.insert(d.code);
            sarif_results.push(json!({
                "ruleId": d.code,
                "level": d.severity.sarif_level(),
                "message": { "text": d.message },
                "locations": [{
                    "physicalLocation": {
                        "artifactLocation": { "uri": file.path.display().to_string() },
                        "region": {
                            "startLine": d.span.line,
                            "startColumn": d.span.column,
                            "endColumn": d.span.end_column,
                        }
                    }
                }],
            }));
        }
    }

    let rule_descriptors: Vec<Value> = codes
        .iter()
        .map(|code| match vcl_core::rules::lookup(code) {
            Some(info) => json!({
                "id": info.code,
                "name": info.name,
                "shortDescription": { "text": info.description },
            }),
            None => json!({ "id": code }),
        })
        .collect();

    let log = json!({
        "$schema": "https://raw.githubusercontent.com/oasis-tcs/sarif-spec/master/Schemata/sarif-schema-2.1.0.json",
        "version": "2.1.0",
        "runs": [{
            "tool": {
                "driver": {
                    "name": "vcl-toolkit",
                    "informationUri": "https://github.com/jedi-knights/vcl-toolkit",
                    "version": env!("CARGO_PKG_VERSION"),
                    "rules": rule_descriptors,
                }
            },
            "results": sarif_results,
        }],
    });
    serde_json::to_string_pretty(&log).expect("serializable")
}

/// The most severe finding across all results, if any (drives the exit code).
pub fn max_severity(results: &[FileResult<'_>]) -> Option<Severity> {
    results
        .iter()
        .flat_map(|r| r.diagnostics.iter())
        .map(|d| d.severity)
        .min() // Severity ordering is reversed: MustFix is the minimum.
}

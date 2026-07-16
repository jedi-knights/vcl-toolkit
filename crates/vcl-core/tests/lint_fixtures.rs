//! Fixture-driven tests for the full lint pipeline.
//!
//! Each `tests/fixtures/*.vcl` file is annotated inline: `// EXPECT: VL200`
//! on a line means `analyze()` must report that code at that exact line.
//! Fixtures with no annotations (e.g. `clean.vcl`) must produce zero
//! diagnostics. This is the annotation-based half of the testing strategy;
//! [`return_actions_snapshot`] below is the `insta`-snapshot half — adopted
//! from day one rather than left as a TODO the way nasm-lint left it.

use std::collections::BTreeSet;
use std::path::Path;

use vcl_core::{analyze, Config, SourceFile};

fn expectations(text: &str) -> BTreeSet<(usize, String)> {
    text.lines()
        .enumerate()
        .filter_map(|(idx, line)| {
            let marker = "// EXPECT: ";
            let pos = line.find(marker)?;
            let rest = &line[pos + marker.len()..];
            // Take the leading `VLxxx` token; anything after it (a comment
            // explaining why) is documentation for the reader, not parsed.
            let code = rest.split_whitespace().next()?.trim_end_matches(['.', ',']);
            Some((idx + 1, code.to_string()))
        })
        .collect()
}

fn actual_codes(text: &str) -> BTreeSet<(usize, String)> {
    let file = SourceFile::new("fixture.vcl", text);
    analyze(&file, &Config::default())
        .into_iter()
        .map(|d| (d.span.line, d.code.to_string()))
        .collect()
}

fn check_fixture(path: &Path) {
    let text =
        std::fs::read_to_string(path).unwrap_or_else(|e| panic!("reading {}: {e}", path.display()));
    let expected = expectations(&text);
    let actual = actual_codes(&text);
    assert_eq!(
        expected,
        actual,
        "fixture {} — expected vs. actual diagnostics (line, code) differ",
        path.display()
    );
}

#[test]
fn return_actions_fixture_matches_annotations() {
    check_fixture(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/return_actions.vcl")
            .as_path(),
    );
}

#[test]
fn var_scope_fixture_matches_annotations() {
    check_fixture(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/var_scope.vcl")
            .as_path(),
    );
}

#[test]
fn symbols_fixture_matches_annotations() {
    check_fixture(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/symbols.vcl")
            .as_path(),
    );
}

#[test]
fn clean_fixture_has_zero_diagnostics() {
    check_fixture(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/clean.vcl")
            .as_path(),
    );
}

/// Snapshot half of the strategy: catches *any* diff in the full rendered
/// diagnostic set, including ones an annotation author didn't think to
/// write down (e.g. a message-text change, or a severity re-grade).
#[test]
fn return_actions_snapshot() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/return_actions.vcl");
    let text = std::fs::read_to_string(&path).unwrap();
    let file = SourceFile::new("return_actions.vcl", text);
    let diagnostics = analyze(&file, &Config::default());
    insta::assert_yaml_snapshot!(diagnostics);
}

//! Integration tier for `vcl test` — invokes the actual compiled binary
//! against real `.vtc` fixtures through the real `varnishtest` engine.
//!
//! `#[ignore]`-gated: these need `varnishtest`/`varnishd` on `PATH`, unlike
//! everything else in this workspace's test suite. Run explicitly with:
//!
//! ```text
//! cargo test -p vcl-cli -- --ignored
//! ```
//!
//! in an environment with Varnish installed (`brew install varnish` /
//! `apt install varnish`). The pure tier — no Varnish needed, runs on every
//! `cargo test` — lives as `#[cfg(test)]` unit tests in
//! `src/harness/prevalidate.rs`.
//!
//! These specific assertions were derived from empirically running the real
//! `varnishtest` 9.0.3 binary against hand-written `.vtc` files during
//! development — see `CLAUDE.md` / `rules::symbols` doc comments for what
//! that verification overturned (a sole unreferenced backend is *not* a
//! compile error; a second, genuinely unreferenced one is).

use std::process::Command;

fn run_vcl_test(fixture: &str) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_vcl"))
        .args(["test", &format!("tests/fixtures/{fixture}")])
        .output()
        .expect("failed to invoke the vcl binary")
}

#[test]
#[ignore]
fn passes_a_real_self_contained_vtc() {
    let output = run_vcl_test("basic_pass.vtc");
    assert!(
        output.status.success(),
        "expected pass\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("1 passed, 0 failed, 0 skipped"));
}

#[test]
#[ignore]
fn prevalidation_catches_invalid_return_action_before_running_varnishtest() {
    let output = run_vcl_test("broken_inline_vcl.vtc");
    assert!(!output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("VL200"),
        "expected a VL200 finding in output: {stdout}"
    );
    assert!(
        stdout.contains("SKIPPED"),
        "expected the real varnishtest run to be skipped: {stdout}"
    );
}

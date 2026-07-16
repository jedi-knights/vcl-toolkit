//! Output renderers for `vcl test` — human, JSON, and JUnit (the CI-oriented
//! format here, mirroring the role SARIF plays for `lint`: JUnit is a
//! test-result format, not a static-analysis one, so it's the right target
//! for `.vtc` pass/fail/skip rather than SARIF).

use serde_json::{json, Value};

use crate::harness::runner::{VtcResult, VtcStatus};

pub fn human(results: &[VtcResult]) -> String {
    let mut out = String::new();
    let (mut passed, mut failed, mut skipped) = (0, 0, 0);
    for r in results {
        match r.status {
            VtcStatus::Pass => {
                passed += 1;
                out.push_str(&format!(
                    "{}: pass ({:.2?})\n",
                    r.path.display(),
                    r.duration
                ));
            }
            VtcStatus::Fail => {
                failed += 1;
                out.push_str(&format!(
                    "{}: FAIL ({:.2?})\n",
                    r.path.display(),
                    r.duration
                ));
                if !r.stdout.trim().is_empty() {
                    out.push_str(&indent(&r.stdout));
                }
                if !r.stderr.trim().is_empty() {
                    out.push_str(&indent(&r.stderr));
                }
            }
            VtcStatus::Skipped => {
                skipped += 1;
                let reason = r.skip_reason.as_deref().unwrap_or("unknown reason");
                out.push_str(&format!("{}: SKIPPED — {reason}\n", r.path.display()));
            }
        }
    }
    out.push_str(&format!(
        "\n{passed} passed, {failed} failed, {skipped} skipped.\n"
    ));
    out
}

fn indent(text: &str) -> String {
    text.lines().map(|l| format!("    {l}\n")).collect()
}

pub fn json(results: &[VtcResult]) -> String {
    let items: Vec<Value> = results
        .iter()
        .map(|r| {
            json!({
                "file": r.path.display().to_string(),
                "status": match r.status {
                    VtcStatus::Pass => "pass",
                    VtcStatus::Fail => "fail",
                    VtcStatus::Skipped => "skipped",
                },
                "durationMs": r.duration.as_millis(),
                "exitCode": r.exit_code,
                "stdout": r.stdout,
                "stderr": r.stderr,
                "skipReason": r.skip_reason,
            })
        })
        .collect();
    serde_json::to_string_pretty(&items).expect("serializable")
}

/// Minimal, hand-built JUnit XML — same "keep the dependency surface small"
/// call nasm-lint's own SARIF renderer makes.
pub fn junit(results: &[VtcResult]) -> String {
    let failures = results
        .iter()
        .filter(|r| r.status == VtcStatus::Fail)
        .count();
    let skipped = results
        .iter()
        .filter(|r| r.status == VtcStatus::Skipped)
        .count();
    let total_secs: f64 = results.iter().map(|r| r.duration.as_secs_f64()).sum();

    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str(&format!(
        "<testsuites>\n  <testsuite name=\"vcl-toolkit\" tests=\"{}\" failures=\"{failures}\" skipped=\"{skipped}\" time=\"{total_secs:.3}\">\n",
        results.len()
    ));
    for r in results {
        out.push_str(&format!(
            "    <testcase name=\"{}\" time=\"{:.3}\">\n",
            escape_xml(&r.path.display().to_string()),
            r.duration.as_secs_f64()
        ));
        match r.status {
            VtcStatus::Pass => {}
            VtcStatus::Fail => {
                out.push_str(&format!(
                    "      <failure message=\"varnishtest exited with {}\">{}</failure>\n",
                    r.exit_code
                        .map(|c| c.to_string())
                        .unwrap_or_else(|| "unknown".into()),
                    escape_xml(&format!("{}\n{}", r.stdout, r.stderr)),
                ));
            }
            VtcStatus::Skipped => {
                out.push_str(&format!(
                    "      <skipped message=\"{}\" />\n",
                    escape_xml(r.skip_reason.as_deref().unwrap_or(""))
                ));
            }
        }
        out.push_str("    </testcase>\n");
    }
    out.push_str("  </testsuite>\n</testsuites>\n");
    out
}

fn escape_xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// The exit-code gate for `vcl test`: a real `.vtc` pass/fail is binary and
/// always fails the run regardless of `--max-severity` (that flag only
/// gates prevalidation findings — see `harness::mod`); a skip does not, on
/// its own, fail the run (the prevalidation finding that caused it already
/// would have, at `lint`'s own severity gate, if run through `vcl lint`).
pub fn any_failed(results: &[VtcResult]) -> bool {
    results.iter().any(|r| r.status == VtcStatus::Fail)
}

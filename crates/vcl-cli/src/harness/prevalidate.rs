//! Runs the exact same lint core `vcl lint` uses over the inline VCL blocks
//! embedded in a `.vtc` file's `varnish vNAME -vcl{...}`/`-vcl+backend{...}`
//! clauses, before `vcl test` spends time invoking the real `varnishtest`
//! binary. This is the concrete payoff of sharing one core between the two
//! subcommands: a `VL200`/`VL300`-class bug in the inline VCL surfaces
//! immediately, in-process, instead of via however `varnishd` happens to
//! fail on it.

use vcl_core::{analyze, Config, Diagnostic, SourceFile};

/// Analyze every inline VCL block found in `vtc_text`, tagging each block's
/// diagnostics with a synthetic path so renderers have something readable
/// to show even though the source isn't a real file on disk.
pub fn prevalidate(vtc_text: &str, config: &Config) -> Vec<Diagnostic> {
    vcl_core::vtc::extract_inline_vcl(vtc_text)
        .into_iter()
        .enumerate()
        .flat_map(|(i, block)| {
            let source = SourceFile::new(format!("<inline vcl block {}>", i + 1), block.source);
            analyze(&source, config)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use vcl_core::Severity;

    #[test]
    fn finds_invalid_return_action_in_inline_vcl() {
        let vtc = r#"
varnish v1 -vcl {
    vcl 4.1;
    sub vcl_deliver {
        return (pipe);
    }
} -start
"#;
        let findings = prevalidate(vtc, &Config::default());
        assert!(findings
            .iter()
            .any(|d| d.code == "VL200" && d.severity == Severity::MustFix));
    }

    #[test]
    fn clean_inline_vcl_has_no_must_fix() {
        let vtc = r#"
varnish v1 -vcl {
    vcl 4.1;
    sub vcl_deliver {
        return (deliver);
    }
} -start
"#;
        let findings = prevalidate(vtc, &Config::default());
        assert!(!findings.iter().any(|d| d.severity == Severity::MustFix));
    }

    #[test]
    fn no_vcl_block_yields_no_findings() {
        assert!(
            prevalidate("client c1 { txreq -url \"/\" } -run\n", &Config::default()).is_empty()
        );
    }
}

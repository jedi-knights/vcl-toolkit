//! Pure `.vtc` (varnishtest) parser — extracts inline VCL blocks from a
//! `.vtc` file's `varnish vNAME -vcl { ... }` / `-vcl+backend { ... }`
//! clauses, so `vcl test`'s prevalidation step (see `CLAUDE.md`) can run the
//! exact same lint core over them before shelling out to the real
//! `varnishtest` binary.
//!
//! This module does no I/O and knows nothing about subprocesses — it only
//! parses text handed to it. It lives in `vcl-core`, not the CLI, because
//! it's reusable by a future `vcl lsp` working on `.vtc` files directly, not
//! just by the harness.
//!
//! **Pragmatic subset**: brace-matching is quote-aware (a `{`/`}` inside a
//! `"..."` string doesn't affect depth) but does not otherwise understand
//! VTC's own string forms (multi-line strings are matched by their embedded
//! `"` markers same as everywhere else). This covers the vast majority of
//! real `.vtc` files' `-vcl{...}` clauses; VTC syntax more exotic than that
//! is a known, documented gap rather than a silent miss — extraction simply
//! stops at the first clause it can't balance rather than misparsing.

/// One inline VCL block found inside a `.vtc` file, plus its byte offset in
/// the original text (kept for a future diagnostic-position-mapping need —
/// no rule uses it yet).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineVclBlock {
    pub source: String,
    pub offset: usize,
}

/// Find every `-vcl`/`-vcl+backend` clause's balanced `{ ... }` body.
pub fn extract_inline_vcl(vtc_text: &str) -> Vec<InlineVclBlock> {
    let mut out = Vec::new();
    let mut search_from = 0usize;

    while let Some(rel) = find_vcl_flag(&vtc_text[search_from..]) {
        let flag_pos = search_from + rel;
        let flag_end = flag_pos + 4; // just past "-vcl" itself
        let after_flag = &vtc_text[flag_end..];
        let Some(brace_rel) = after_flag.find('{') else {
            break;
        };
        let between = &after_flag[..brace_rel];
        // Only whitespace and a possible `+backend` suffix may sit between
        // the flag and its opening brace — otherwise this "-vcl" was part of
        // something else (e.g. a flag name containing it) and isn't a real
        // clause; skip past it and keep scanning.
        if !between
            .trim()
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '+')
        {
            search_from = flag_end;
            continue;
        }
        let brace_start = flag_end + brace_rel;
        match find_matching_brace(vtc_text, brace_start) {
            Some(end) => {
                let inner = &vtc_text[brace_start + 1..end];
                out.push(InlineVclBlock {
                    source: inner.to_string(),
                    offset: brace_start + 1,
                });
                search_from = end + 1;
            }
            None => break, // unbalanced — stop rather than guess
        }
    }

    out
}

fn find_vcl_flag(text: &str) -> Option<usize> {
    let mut idx = 0;
    while let Some(rel) = text[idx..].find("-vcl") {
        let pos = idx + rel;
        let after = &text[pos + 4..];
        let boundary = after
            .chars()
            .next()
            .is_none_or(|c| !c.is_alphanumeric() && c != '_');
        if boundary {
            return Some(pos);
        }
        idx = pos + 4;
    }
    None
}

/// Byte offset (into `text`) of the `}` matching the `{` at `open_pos`.
/// Quote-aware: a brace inside a `"..."` region doesn't change depth.
fn find_matching_brace(text: &str, open_pos: usize) -> Option<usize> {
    let mut depth = 0i32;
    let mut in_string = false;
    for (i, c) in text[open_pos..].char_indices() {
        match c {
            '"' => in_string = !in_string,
            '{' if !in_string => depth += 1,
            '}' if !in_string => {
                depth -= 1;
                if depth == 0 {
                    return Some(open_pos + i);
                }
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_a_single_vcl_backend_block() {
        let vtc = r#"
varnish v1 -vcl+backend {
    backend default {
        .host = "${s1_addr}";
        .port = "${s1_port}";
    }
} -start
"#;
        let blocks = extract_inline_vcl(vtc);
        assert_eq!(blocks.len(), 1);
        assert!(blocks[0].source.contains("backend default"));
    }

    #[test]
    fn handles_deeply_nested_braces() {
        let vtc = r#"
varnish v1 -vcl {
    vcl 4.1;
    sub vcl_recv {
        if (req.url == "/") {
            return (pass);
        }
    }
} -start
"#;
        let blocks = extract_inline_vcl(vtc);
        assert_eq!(blocks.len(), 1);
        assert!(blocks[0].source.contains("sub vcl_recv"));
    }

    #[test]
    fn extracts_multiple_clauses() {
        let vtc = r#"
varnish v1 -vcl { vcl 4.1; sub vcl_recv { return (pass); } } -start
varnish v2 -vcl { vcl 4.1; sub vcl_recv { return (pipe); } } -start
"#;
        let blocks = extract_inline_vcl(vtc);
        assert_eq!(blocks.len(), 2);
    }

    #[test]
    fn no_vcl_clause_yields_empty() {
        let vtc = "client c1 {\n txreq -url \"/\"\n rxresp\n} -run\n";
        assert!(extract_inline_vcl(vtc).is_empty());
    }

    #[test]
    fn unbalanced_braces_stop_without_panicking() {
        let vtc = "varnish v1 -vcl { vcl 4.1; sub vcl_recv { return (pass);\n";
        assert!(extract_inline_vcl(vtc).is_empty());
    }
}

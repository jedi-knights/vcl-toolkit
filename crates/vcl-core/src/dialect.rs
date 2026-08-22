//! VCL dialects.
//!
//! Open-source Varnish is the default dialect this toolkit was built for; a
//! Fastly variant (derived from Varnish 2.1.5, with its own subroutine set,
//! return-action table, and variable namespace) is a **separate language**
//! per Fastly's own documentation and is added as a second dialect rather
//! than folded into the Varnish tables. See `README.md` and `CLAUDE.md` for
//! the initiative's full plan.
//!
//! **Pure VCL is not going anywhere.** [`Dialect::Varnish`] is the default in
//! every code path — [`Default`] impl, `Config` field absence, [`Analysis`]
//! construction. A user who never touches the `dialect` config key gets
//! exactly the behavior they had before this module existed.
//!
//! ## Invariant: rules do not branch on dialect
//!
//! Dialect-awareness is threaded through the pipeline as a first-class field
//! on [`crate::analysis::Analysis`], the same way [`crate::version::VclVersion`]
//! is. A rule reads `analysis.dialect` and hands it to a table lookup; no
//! rule contains `if dialect == Fastly` — if one needs to, the table it
//! consults is missing a row. This mirrors the invariant already spelled out
//! in `version.rs` and is the whole reason the axis lives here, not inside
//! individual rules.

use serde::{Deserialize, Serialize};

/// The VCL dialect a file is analyzed under. Add a variant additively when a
/// new dialect (e.g. a future Fastly successor) needs to be modeled; nothing
/// else in the pipeline needs to change shape.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Dialect {
    /// Open-source Varnish (4.0 / 4.1). The default — chosen when neither
    /// the config nor a future per-file directive says otherwise.
    #[default]
    Varnish,
    /// Fastly VCL — a derivative Fastly explicitly describes as "a separate
    /// language" from open-source Varnish. Support is being added
    /// incrementally; see the roadmap. This variant exists on the type today
    /// so downstream PRs can add tables/rules without churning the enum.
    Fastly,
}

impl std::fmt::Display for Dialect {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Dialect::Varnish => "varnish",
            Dialect::Fastly => "fastly",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_varnish() {
        assert_eq!(Dialect::default(), Dialect::Varnish);
    }

    #[test]
    fn display_matches_config_spelling() {
        // The `Display` output must match the TOML spelling so error
        // messages that echo a dialect can be pasted straight into a config
        // file. If this ever drifts, `Deserialize` and `Display` are the two
        // sides that have to move together.
        assert_eq!(Dialect::Varnish.to_string(), "varnish");
        assert_eq!(Dialect::Fastly.to_string(), "fastly");
    }

    #[test]
    fn deserializes_from_lowercase_string() {
        // TOML: `dialect = "varnish"` / `dialect = "fastly"`.
        let v: Dialect = toml::from_str("d = \"varnish\"\n")
            .map(|w: Wrap| w.d)
            .unwrap();
        assert_eq!(v, Dialect::Varnish);

        let f: Dialect = toml::from_str("d = \"fastly\"\n")
            .map(|w: Wrap| w.d)
            .unwrap();
        assert_eq!(f, Dialect::Fastly);

        assert!(toml::from_str::<Wrap>("d = \"nginx\"\n").is_err());
    }

    #[derive(Deserialize)]
    struct Wrap {
        d: Dialect,
    }
}

//! `.vcltoolkit.toml` — per-rule enable/disable, severity overrides, ignore
//! globs, a fleet-wide VCL version override, and harness settings. Modeled
//! after ruff/clippy (and nasm-lint's own `.nasmlint.toml`): rules are on by
//! default and the config selectively silences or re-grades them.
//!
//! Example:
//! ```toml
//! [rules]
//! VL500 = "off"        # stop flagging trailing whitespace
//! VL501 = "consider"   # mixed indentation is only advisory in this repo
//!
//! ignore = ["vendor/**"]
//!
//! # Overrides every file's own `vcl X.Y;` pragma for version-aware rules.
//! # Omitted (default): each file's own pragma governs.
//! vcl_version = "4.1"
//!
//! [harness]
//! varnishtest_bin = "varnishtest"
//! prevalidate = true
//! ```

use std::collections::HashMap;

use serde::Deserialize;

use crate::diagnostics::Severity;
use crate::dialect::Dialect;
use crate::version::VclVersion;

/// How a single rule is configured. `Off` disables it; the others pin its
/// severity, overriding the rule's built-in default.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum RuleSetting {
    Off,
    #[serde(rename = "must-fix", alias = "error")]
    MustFix,
    #[serde(rename = "should-fix", alias = "warning")]
    ShouldFix,
    #[serde(rename = "consider", alias = "note")]
    Consider,
}

impl RuleSetting {
    fn as_severity(self) -> Option<Severity> {
        match self {
            RuleSetting::Off => None,
            RuleSetting::MustFix => Some(Severity::MustFix),
            RuleSetting::ShouldFix => Some(Severity::ShouldFix),
            RuleSetting::Consider => Some(Severity::Consider),
        }
    }
}

/// `vcl test`-specific settings. `vcl-core` owns this schema (rather than
/// `vcl-cli` parsing a second config file) even though nothing in the pure
/// core reads it itself — one config file, one parser, for both subcommands.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct HarnessConfig {
    pub varnishtest_bin: String,
    pub prevalidate: bool,
}

impl Default for HarnessConfig {
    fn default() -> Self {
        HarnessConfig {
            varnishtest_bin: "varnishtest".to_string(),
            prevalidate: true,
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// Per-rule overrides keyed by `VL0xx` code. Absent codes use their default.
    pub rules: HashMap<String, RuleSetting>,
    /// Glob patterns for files to skip entirely.
    pub ignore: Vec<String>,
    /// Fleet-wide VCL version override. When set, it governs every file's
    /// version-aware rules regardless of that file's own `vcl X.Y;` pragma —
    /// and a file whose pragma disagrees is itself flagged (`VL005`).
    pub vcl_version: Option<VclVersion>,
    /// VCL dialect the toolkit should analyze under. `None` means "the
    /// default", which is [`Dialect::Varnish`] — pure open-source Varnish
    /// (the shape the toolkit was originally built for). Set to `"fastly"`
    /// to opt into Fastly VCL analysis. See the "Dialects" section of
    /// `README.md` for what each dialect currently supports and the
    /// per-`VL0xx` rule catalog for which codes fire in which dialect.
    pub dialect: Option<Dialect>,
    pub harness: HarnessConfig,
}

impl Config {
    /// Parse a config from TOML text.
    pub fn from_toml(text: &str) -> Result<Self, toml::de::Error> {
        toml::from_str(text)
    }

    /// Whether a rule should run. Rules are enabled unless explicitly `off`.
    pub fn is_enabled(&self, code: &str) -> bool {
        self.rules.get(code) != Some(&RuleSetting::Off)
    }

    /// Effective severity for a rule's findings: the configured override if any,
    /// otherwise the rule's built-in `default`.
    pub fn severity_for(&self, code: &str, default: Severity) -> Severity {
        self.rules
            .get(code)
            .and_then(|s| s.as_severity())
            .unwrap_or(default)
    }

    /// Effective dialect for analysis. Absence of the `dialect` config key
    /// resolves to [`Dialect::Varnish`] — pure VCL remains the default so
    /// existing users see no behavior change.
    pub fn effective_dialect(&self) -> Dialect {
        self.dialect.unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_permissive() {
        let config = Config::default();
        assert!(config.is_enabled("VL500"));
        assert_eq!(config.vcl_version, None);
        assert_eq!(config.harness.varnishtest_bin, "varnishtest");
        assert!(config.harness.prevalidate);
        // Pure VCL is and must remain the default — an omitted `dialect`
        // key resolves to Varnish, so no existing config file gains
        // meaning by upgrading to a toolkit version that added the field.
        assert_eq!(config.dialect, None);
        assert_eq!(config.effective_dialect(), Dialect::Varnish);
    }

    #[test]
    fn parses_dialect() {
        let varnish = Config::from_toml("dialect = \"varnish\"\n").unwrap();
        assert_eq!(varnish.effective_dialect(), Dialect::Varnish);

        let fastly = Config::from_toml("dialect = \"fastly\"\n").unwrap();
        assert_eq!(fastly.effective_dialect(), Dialect::Fastly);
    }

    #[test]
    fn parses_vcl_version_override() {
        let config = Config::from_toml("vcl_version = \"4.0\"\n").unwrap();
        assert_eq!(config.vcl_version, Some(VclVersion::V4_0));
    }

    #[test]
    fn parses_harness_section() {
        let config = Config::from_toml(
            "[harness]\nvarnishtest_bin = \"/opt/varnish/bin/varnishtest\"\nprevalidate = false\n",
        )
        .unwrap();
        assert_eq!(
            config.harness.varnishtest_bin,
            "/opt/varnish/bin/varnishtest"
        );
        assert!(!config.harness.prevalidate);
    }

    #[test]
    fn rejects_unknown_fields() {
        assert!(Config::from_toml("bogus = true\n").is_err());
    }
}

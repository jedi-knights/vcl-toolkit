//! VCL language versions.
//!
//! Only two versions exist (confirmed against varnish.org's own reference docs,
//! which explicitly enumerate 4.0 and 4.1 and mention no others): every VCL file
//! declares its version with a mandatory `vcl X.Y;` pragma as its first
//! statement. That version governs which built-in variables are readable/
//! writable in which built-in subroutine — see `builtins::vars`.
//!
//! Version-awareness is threaded through the pipeline from [`crate::analysis`]
//! onward as a first-class field, not bolted onto individual rules: a rule
//! reads `analysis.version.version` and looks it up against a table's
//! [`VersionRange`] grants. No rule should ever branch on `if version == ...`
//! directly — if one needs to, the table it consults is missing a grant.

use serde::{Deserialize, Serialize};

/// A VCL language version. Add a variant here, additively, if Varnish ever
/// ships a new one — nothing else in the pipeline needs to change shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum VclVersion {
    #[serde(rename = "4.0")]
    V4_0,
    #[serde(rename = "4.1")]
    V4_1,
}

impl VclVersion {
    /// Parse a `major.minor` pair from a `vcl X.Y;` pragma into a supported
    /// version, if it is one of the versions that exist.
    pub fn from_parts(major: u32, minor: u32) -> Option<Self> {
        match (major, minor) {
            (4, 0) => Some(VclVersion::V4_0),
            (4, 1) => Some(VclVersion::V4_1),
            _ => None,
        }
    }

    /// The version new VCL should be written in when none is specified.
    pub fn latest() -> Self {
        VclVersion::V4_1
    }

    pub fn major(self) -> u32 {
        4
    }

    pub fn minor(self) -> u32 {
        match self {
            VclVersion::V4_0 => 0,
            VclVersion::V4_1 => 1,
        }
    }
}

impl std::fmt::Display for VclVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}", self.major(), self.minor())
    }
}

/// An inclusive version range used to qualify a scope grant (e.g. "`req.proto`
/// is writable in `vcl_recv` only `until: V4_0`"). `None` on either end means
/// unbounded in that direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VersionRange {
    pub since: Option<VclVersion>,
    pub until: Option<VclVersion>,
}

impl VersionRange {
    /// Valid in every VCL version that exists.
    pub const ALWAYS: Self = VersionRange {
        since: None,
        until: None,
    };

    pub const fn since(version: VclVersion) -> Self {
        VersionRange {
            since: Some(version),
            until: None,
        }
    }

    pub const fn until(version: VclVersion) -> Self {
        VersionRange {
            since: None,
            until: Some(version),
        }
    }

    pub fn contains(&self, v: VclVersion) -> bool {
        self.since.is_none_or(|s| v >= s) && self.until.is_none_or(|u| v <= u)
    }
}

/// Where a file's effective VCL version came from — its own pragma, or a
/// fleet-wide config override. Both are recorded so a rule can flag a
/// disagreement between the two (see `rules::syntax`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VersionSource {
    Pragma,
    ConfigOverride,
}

/// The version a file is analyzed under, plus where that decision came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolvedVersion {
    pub version: VclVersion,
    pub source: VersionSource,
    /// The version the file's own pragma declared, if it parsed successfully —
    /// present even when `source` is `ConfigOverride`, so a mismatch can still
    /// be detected and flagged.
    pub pragma_version: Option<VclVersion>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_4_0_and_4_1_parse() {
        assert_eq!(VclVersion::from_parts(4, 0), Some(VclVersion::V4_0));
        assert_eq!(VclVersion::from_parts(4, 1), Some(VclVersion::V4_1));
        assert_eq!(VclVersion::from_parts(4, 2), None);
        assert_eq!(VclVersion::from_parts(5, 0), None);
    }

    #[test]
    fn version_range_bounds() {
        let until_4_0 = VersionRange::until(VclVersion::V4_0);
        assert!(until_4_0.contains(VclVersion::V4_0));
        assert!(!until_4_0.contains(VclVersion::V4_1));

        let since_4_1 = VersionRange::since(VclVersion::V4_1);
        assert!(!since_4_1.contains(VclVersion::V4_0));
        assert!(since_4_1.contains(VclVersion::V4_1));

        assert!(VersionRange::ALWAYS.contains(VclVersion::V4_0));
        assert!(VersionRange::ALWAYS.contains(VclVersion::V4_1));
    }

    #[test]
    fn ordering_is_by_version_number() {
        assert!(VclVersion::V4_0 < VclVersion::V4_1);
    }
}

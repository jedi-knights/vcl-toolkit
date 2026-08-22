//! Hand-encoded tables describing VCL's built-in surface: subroutines and
//! their valid `return(action)` set, plus per-subroutine, per-version
//! variable read/write scope. These two tables are what the two flagship
//! rules (`VL2xx`, `VL3xx`) are data-driven from — see `CLAUDE.md` for why
//! this is hand-encoded rather than vendored.
//!
//! ## Layout
//!
//! The tables live under one subdirectory per VCL dialect:
//!
//! - [`varnish`] — open-source Varnish 4.0 / 4.1 (the default dialect, the
//!   shape the toolkit was originally built for).
//! - A `fastly/` sibling lands in a follow-up PR (M9) once its own tables
//!   are transcribed from Fastly's reference docs.
//!
//! ## Path-stability shim
//!
//! The two Varnish modules are re-exported at the historical top-level
//! paths — [`subs`] resolves to [`varnish::subs`], [`vars`] to
//! [`varnish::vars`] — so every existing `crate::builtins::subs::...` and
//! `crate::builtins::vars::...` import site continues to compile without
//! change. This is deliberate: this PR is a pure code move and must not
//! churn callers. The dispatch that selects between dialects (and retires
//! this shim) belongs in the same PR that introduces `builtins::fastly`,
//! not here.

pub mod varnish;

pub use varnish::subs;
pub use varnish::vars;

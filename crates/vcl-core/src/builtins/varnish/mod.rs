//! Open-source Varnish 4.0 / 4.1 built-in tables.
//!
//! The two hand-encoded tables — [`subs`] (per-subroutine `return(action)`
//! grants) and [`vars`] (per-subroutine, per-version variable read/write
//! grants) — live here rather than at `builtins/` root because a second
//! dialect (Fastly, which is Varnish-2.1.5-derived and diverges enough that
//! Fastly itself calls it "a separate language") will sit alongside as
//! `builtins/fastly/`.
//!
//! Both dialects expose the same public shape: a `BuiltinSub` enum, an
//! `allowed_actions` / `is_valid_action` pair on the subroutine table, and
//! an `is_granted` on the variable table. The dispatch layer that picks
//! between them lands in a later PR (M9) — for now, `builtins/mod.rs`
//! re-exports these two modules at the old top-level paths so every
//! existing `crate::builtins::subs::...` and `crate::builtins::vars::...`
//! import continues to compile unchanged. See `CLAUDE.md` for the
//! initiative rationale and `README.md`'s Dialects section for the user-
//! facing surface.

pub mod subs;
pub mod vars;

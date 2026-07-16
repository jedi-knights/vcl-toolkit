//! Hand-encoded tables describing VCL's built-in surface: subroutines and
//! their valid `return(action)` set ([`subs`]), and built-in variables' per-
//! subroutine, per-version read/write scope ([`vars`]). These two tables are
//! what the two flagship rules (`VL2xx`, `VL3xx`) are data-driven from — see
//! `CLAUDE.md` for why this is hand-encoded rather than vendored.

pub mod subs;
pub mod vars;

//! `BuiltinSub` and the per-subroutine valid `return(action)` table —
//! flagship check 1 (`VL2xx`, `rules::return_actions`).
//!
//! Hand-encoded from <https://www.varnish.org/docs/reference/vcl-step/>. No
//! machine-readable spec file exists for VCL the way NASM's `insns.dat` does
//! for nasm-lint — see `CLAUDE.md`'s "non-obvious decisions" for the ongoing
//! maintenance-cost tradeoff this implies. [`transcription_smoke_test`]
//! (below, in `#[cfg(test)]`) is the cheap mitigation: it asserts every
//! variant has at least one entry, so a future edit can't silently drop a
//! subroutine's whole row.
//!
//! **Known uncertainty, flagged rather than guessed past:** the reference
//! material for `vcl_backend_refresh` mentions "merge", "obj_stale", and
//! "beresp" alongside its return actions, but these read like *concepts*
//! discussed near that subroutine (the 304-revalidation merge algorithm),
//! not actual `return(...)` verbs — unlike every other row, where the verb
//! list is unambiguous. Only the actions this table is confident about
//! (`fail`, `abandon`, `retry`, `error`) are included for
//! [`BuiltinSub::VclBackendRefresh`]; if that's ever confirmed wrong, extend
//! this one row rather than treat the omission as settled.

/// The 15 built-in VCL subroutines. A `sub` declaration in source whose name
/// doesn't match one of these (via [`BuiltinSub::from_name`]) is a plain user
/// subroutine — no `return(action)` restriction applies to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BuiltinSub {
    VclRecv,
    VclPipe,
    VclPass,
    VclHash,
    VclPurge,
    VclMiss,
    VclHit,
    VclDeliver,
    VclSynth,
    VclBackendFetch,
    VclBackendRefresh,
    VclBackendResponse,
    VclBackendError,
    VclInit,
    VclFini,
}

impl BuiltinSub {
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "vcl_recv" => BuiltinSub::VclRecv,
            "vcl_pipe" => BuiltinSub::VclPipe,
            "vcl_pass" => BuiltinSub::VclPass,
            "vcl_hash" => BuiltinSub::VclHash,
            "vcl_purge" => BuiltinSub::VclPurge,
            "vcl_miss" => BuiltinSub::VclMiss,
            "vcl_hit" => BuiltinSub::VclHit,
            "vcl_deliver" => BuiltinSub::VclDeliver,
            "vcl_synth" => BuiltinSub::VclSynth,
            "vcl_backend_fetch" => BuiltinSub::VclBackendFetch,
            "vcl_backend_refresh" => BuiltinSub::VclBackendRefresh,
            "vcl_backend_response" => BuiltinSub::VclBackendResponse,
            "vcl_backend_error" => BuiltinSub::VclBackendError,
            "vcl_init" => BuiltinSub::VclInit,
            "vcl_fini" => BuiltinSub::VclFini,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            BuiltinSub::VclRecv => "vcl_recv",
            BuiltinSub::VclPipe => "vcl_pipe",
            BuiltinSub::VclPass => "vcl_pass",
            BuiltinSub::VclHash => "vcl_hash",
            BuiltinSub::VclPurge => "vcl_purge",
            BuiltinSub::VclMiss => "vcl_miss",
            BuiltinSub::VclHit => "vcl_hit",
            BuiltinSub::VclDeliver => "vcl_deliver",
            BuiltinSub::VclSynth => "vcl_synth",
            BuiltinSub::VclBackendFetch => "vcl_backend_fetch",
            BuiltinSub::VclBackendRefresh => "vcl_backend_refresh",
            BuiltinSub::VclBackendResponse => "vcl_backend_response",
            BuiltinSub::VclBackendError => "vcl_backend_error",
            BuiltinSub::VclInit => "vcl_init",
            BuiltinSub::VclFini => "vcl_fini",
        }
    }

    /// All 15 built-in subroutines, for exhaustive iteration (the
    /// transcription smoke test walks this).
    pub const ALL: [BuiltinSub; 15] = [
        BuiltinSub::VclRecv,
        BuiltinSub::VclPipe,
        BuiltinSub::VclPass,
        BuiltinSub::VclHash,
        BuiltinSub::VclPurge,
        BuiltinSub::VclMiss,
        BuiltinSub::VclHit,
        BuiltinSub::VclDeliver,
        BuiltinSub::VclSynth,
        BuiltinSub::VclBackendFetch,
        BuiltinSub::VclBackendRefresh,
        BuiltinSub::VclBackendResponse,
        BuiltinSub::VclBackendError,
        BuiltinSub::VclInit,
        BuiltinSub::VclFini,
    ];
}

/// One permitted `return(...)` action for one built-in subroutine.
#[derive(Debug, Clone, Copy)]
pub struct ReturnActionSpec {
    pub action: &'static str,
    /// Whether this action is normally written with `(...)` arguments (e.g.
    /// `fail(err)`, `synth(200, "ok")`) vs. bare (e.g. `deliver`, `pipe`).
    /// Not currently enforced by any rule (arity/argument-count checking is
    /// a documented follow-up, `VL201`) — kept as data because the shape is
    /// already known and cheap to record now.
    pub takes_args: bool,
}

const fn bare(action: &'static str) -> ReturnActionSpec {
    ReturnActionSpec {
        action,
        takes_args: false,
    }
}

const fn with_args(action: &'static str) -> ReturnActionSpec {
    ReturnActionSpec {
        action,
        takes_args: true,
    }
}

struct SubReturnSpec {
    sub: BuiltinSub,
    actions: &'static [ReturnActionSpec],
}

const SUB_RETURN_TABLE: &[SubReturnSpec] = &[
    SubReturnSpec {
        sub: BuiltinSub::VclRecv,
        actions: &[
            with_args("fail"),
            with_args("synth"),
            bare("restart"),
            bare("pass"),
            bare("pipe"),
            bare("hash"),
            bare("purge"),
            with_args("vcl"),
        ],
    },
    SubReturnSpec {
        sub: BuiltinSub::VclPipe,
        actions: &[with_args("fail"), with_args("synth"), bare("pipe")],
    },
    SubReturnSpec {
        sub: BuiltinSub::VclPass,
        actions: &[
            with_args("fail"),
            with_args("synth"),
            bare("restart"),
            bare("fetch"),
        ],
    },
    SubReturnSpec {
        sub: BuiltinSub::VclHash,
        actions: &[with_args("fail"), bare("lookup")],
    },
    SubReturnSpec {
        sub: BuiltinSub::VclPurge,
        actions: &[with_args("fail"), with_args("synth"), bare("restart")],
    },
    SubReturnSpec {
        sub: BuiltinSub::VclMiss,
        actions: &[
            with_args("fail"),
            with_args("synth"),
            bare("restart"),
            bare("pass"),
            bare("fetch"),
        ],
    },
    SubReturnSpec {
        sub: BuiltinSub::VclHit,
        actions: &[
            with_args("fail"),
            with_args("synth"),
            bare("restart"),
            bare("pass"),
            bare("deliver"),
        ],
    },
    SubReturnSpec {
        sub: BuiltinSub::VclDeliver,
        actions: &[
            with_args("fail"),
            with_args("synth"),
            bare("restart"),
            bare("deliver"),
        ],
    },
    SubReturnSpec {
        sub: BuiltinSub::VclSynth,
        actions: &[with_args("fail"), bare("restart"), bare("deliver")],
    },
    SubReturnSpec {
        sub: BuiltinSub::VclBackendFetch,
        actions: &[
            with_args("fail"),
            bare("abandon"),
            bare("fetch"),
            with_args("error"),
        ],
    },
    SubReturnSpec {
        // See module doc: "merge"/"obj_stale"/"beresp" deliberately omitted —
        // unconfirmed whether those are real return actions here or just
        // concepts mentioned in the same section of the reference material.
        sub: BuiltinSub::VclBackendRefresh,
        actions: &[
            with_args("fail"),
            bare("abandon"),
            bare("retry"),
            with_args("error"),
        ],
    },
    SubReturnSpec {
        sub: BuiltinSub::VclBackendResponse,
        actions: &[
            with_args("fail"),
            bare("abandon"),
            bare("deliver"),
            bare("retry"),
            with_args("pass"),
            with_args("error"),
        ],
    },
    SubReturnSpec {
        sub: BuiltinSub::VclBackendError,
        actions: &[
            with_args("fail"),
            bare("abandon"),
            bare("deliver"),
            bare("retry"),
        ],
    },
    SubReturnSpec {
        sub: BuiltinSub::VclInit,
        actions: &[bare("ok"), with_args("fail")],
    },
    SubReturnSpec {
        sub: BuiltinSub::VclFini,
        actions: &[bare("ok")],
    },
];

/// The set of valid `return(action)` names for `sub`. Empty only if the
/// table is missing a row — which the transcription smoke test below would
/// catch, since every [`BuiltinSub::ALL`] entry is asserted to have at least
/// one action.
pub fn allowed_actions(sub: BuiltinSub) -> &'static [ReturnActionSpec] {
    SUB_RETURN_TABLE
        .iter()
        .find(|s| s.sub == sub)
        .map(|s| s.actions)
        .unwrap_or(&[])
}

pub fn is_valid_action(sub: BuiltinSub, action: &str) -> bool {
    allowed_actions(sub).iter().any(|a| a.action == action)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transcription_smoke_test_every_builtin_has_actions() {
        for sub in BuiltinSub::ALL {
            assert!(
                !allowed_actions(sub).is_empty(),
                "{} has no return-action table entry — table row dropped?",
                sub.name()
            );
        }
    }

    #[test]
    fn from_name_round_trips_with_name() {
        for sub in BuiltinSub::ALL {
            assert_eq!(BuiltinSub::from_name(sub.name()), Some(sub));
        }
    }

    #[test]
    fn vcl_deliver_rejects_pipe() {
        assert!(!is_valid_action(BuiltinSub::VclDeliver, "pipe"));
        assert!(is_valid_action(BuiltinSub::VclDeliver, "deliver"));
    }

    #[test]
    fn vcl_hash_only_allows_lookup_and_fail() {
        assert!(is_valid_action(BuiltinSub::VclHash, "lookup"));
        assert!(is_valid_action(BuiltinSub::VclHash, "fail"));
        assert!(!is_valid_action(BuiltinSub::VclHash, "deliver"));
        assert!(!is_valid_action(BuiltinSub::VclHash, "pipe"));
    }

    #[test]
    fn unknown_name_is_not_builtin() {
        assert_eq!(BuiltinSub::from_name("my_custom_sub"), None);
    }
}

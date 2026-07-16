//! Built-in VCL variable table — per-subroutine, per-VCL-version read/write
//! scope. Flagship check 2 (`VL3xx`, `rules::var_scope`).
//!
//! Hand-encoded from <https://www.varnish.org/docs/reference/vcl-var/>. This
//! is a **pragmatic subset**, not the exhaustive variable list — the same
//! posture nasm-lint takes with `keywords.rs` ("not `insns.dat`"). It covers
//! the variable groups that matter most (`req.*`, `bereq.*`, `beresp.*`,
//! `resp.*`, `obj.*`, `obj_stale.*`, top-level scalars, `param.*`/`storage.*`
//! wildcards) and is meant to grow — see `CLAUDE.md`.
//!
//! Version-dependence is expressed once, as data (a [`VersionRange`] per
//! grant), never as a branch inside a rule — e.g. `req.proto` is writable in
//! `vcl_recv` only `until: V4_0`; `resp.do_esi` is writable in `vcl_deliver`/
//! `vcl_synth` only `since: V4_1`.

use crate::builtins::subs::BuiltinSub;
use crate::version::{VclVersion, VersionRange};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VclType {
    String,
    Int,
    Real,
    Bool,
    Duration,
    Ip,
    Time,
    Blob,
    Bytes,
    Header,
    Backend,
    Stevedore,
}

/// One access grant: a subroutine, qualified by the version range in which
/// the grant holds.
#[derive(Debug, Clone, Copy)]
pub struct ScopeGrant {
    pub sub: BuiltinSub,
    pub range: VersionRange,
}

const fn grant(sub: BuiltinSub) -> ScopeGrant {
    ScopeGrant {
        sub,
        range: VersionRange::ALWAYS,
    }
}

#[derive(Debug, Clone, Copy)]
pub struct VclVar {
    pub name: &'static str,
    pub ty: VclType,
    pub readable_in: &'static [ScopeGrant],
    pub writable_in: &'static [ScopeGrant],
}

// ---- reusable scope-grant groups, referenced by many variables below -----

/// The 9 "client"-thread built-ins: everything from `vcl_recv` through
/// `vcl_synth`. `req`/`sess`/`client`/`server` variables live here.
const CLIENT: &[ScopeGrant] = &[
    grant(BuiltinSub::VclRecv),
    grant(BuiltinSub::VclPipe),
    grant(BuiltinSub::VclPass),
    grant(BuiltinSub::VclHash),
    grant(BuiltinSub::VclPurge),
    grant(BuiltinSub::VclMiss),
    grant(BuiltinSub::VclHit),
    grant(BuiltinSub::VclDeliver),
    grant(BuiltinSub::VclSynth),
];

/// The 4 "backend"-thread built-ins.
const BACKEND: &[ScopeGrant] = &[
    grant(BuiltinSub::VclBackendFetch),
    grant(BuiltinSub::VclBackendResponse),
    grant(BuiltinSub::VclBackendError),
    grant(BuiltinSub::VclBackendRefresh),
];

/// `vcl_pipe` plus every backend-thread built-in — `bereq.*` is readable
/// wherever a backend request exists, which includes the client-side pipe
/// path.
const PIPE_AND_BACKEND: &[ScopeGrant] = &[
    grant(BuiltinSub::VclPipe),
    grant(BuiltinSub::VclBackendFetch),
    grant(BuiltinSub::VclBackendResponse),
    grant(BuiltinSub::VclBackendError),
    grant(BuiltinSub::VclBackendRefresh),
];

const PIPE_AND_BACKEND_UNTIL_4_0: &[ScopeGrant] = &[
    ScopeGrant {
        sub: BuiltinSub::VclPipe,
        range: VersionRange::until(VclVersion::V4_0),
    },
    ScopeGrant {
        sub: BuiltinSub::VclBackendFetch,
        range: VersionRange::until(VclVersion::V4_0),
    },
    ScopeGrant {
        sub: BuiltinSub::VclBackendResponse,
        range: VersionRange::until(VclVersion::V4_0),
    },
    ScopeGrant {
        sub: BuiltinSub::VclBackendError,
        range: VersionRange::until(VclVersion::V4_0),
    },
    ScopeGrant {
        sub: BuiltinSub::VclBackendRefresh,
        range: VersionRange::until(VclVersion::V4_0),
    },
];

/// `beresp.*` exists from `vcl_backend_response` onward — not in
/// `vcl_backend_fetch`, where the response hasn't arrived yet.
const BACKEND_RESPONSE_GROUP: &[ScopeGrant] = &[
    grant(BuiltinSub::VclBackendResponse),
    grant(BuiltinSub::VclBackendError),
    grant(BuiltinSub::VclBackendRefresh),
];

const BACKEND_RESPONSE_GROUP_UNTIL_4_0: &[ScopeGrant] = &[
    ScopeGrant {
        sub: BuiltinSub::VclBackendResponse,
        range: VersionRange::until(VclVersion::V4_0),
    },
    ScopeGrant {
        sub: BuiltinSub::VclBackendError,
        range: VersionRange::until(VclVersion::V4_0),
    },
    ScopeGrant {
        sub: BuiltinSub::VclBackendRefresh,
        range: VersionRange::until(VclVersion::V4_0),
    },
];

const VCL_BACKEND_RESPONSE_ONLY: &[ScopeGrant] = &[grant(BuiltinSub::VclBackendResponse)];
const VCL_BACKEND_ERROR_ONLY: &[ScopeGrant] = &[grant(BuiltinSub::VclBackendError)];
const VCL_BACKEND_REFRESH_ONLY: &[ScopeGrant] = &[grant(BuiltinSub::VclBackendRefresh)];
const VCL_RECV_ONLY: &[ScopeGrant] = &[grant(BuiltinSub::VclRecv)];
const VCL_RECV_ONLY_UNTIL_4_0: &[ScopeGrant] = &[ScopeGrant {
    sub: BuiltinSub::VclRecv,
    range: VersionRange::until(VclVersion::V4_0),
}];
const VCL_HIT_ONLY: &[ScopeGrant] = &[grant(BuiltinSub::VclHit)];
const VCL_SYNTH_ONLY: &[ScopeGrant] = &[grant(BuiltinSub::VclSynth)];
const VCL_PIPE_ONLY: &[ScopeGrant] = &[grant(BuiltinSub::VclPipe)];

const OBJ_GROUP: &[ScopeGrant] = &[grant(BuiltinSub::VclHit), grant(BuiltinSub::VclDeliver)];
const RESP_GROUP: &[ScopeGrant] = &[grant(BuiltinSub::VclDeliver), grant(BuiltinSub::VclSynth)];
const RESP_GROUP_UNTIL_4_0: &[ScopeGrant] = &[
    ScopeGrant {
        sub: BuiltinSub::VclDeliver,
        range: VersionRange::until(VclVersion::V4_0),
    },
    ScopeGrant {
        sub: BuiltinSub::VclSynth,
        range: VersionRange::until(VclVersion::V4_0),
    },
];
const RESP_GROUP_SINCE_4_1: &[ScopeGrant] = &[
    ScopeGrant {
        sub: BuiltinSub::VclDeliver,
        range: VersionRange::since(VclVersion::V4_1),
    },
    ScopeGrant {
        sub: BuiltinSub::VclSynth,
        range: VersionRange::since(VclVersion::V4_1),
    },
];

/// `req.hash` exists once `vcl_hash` has run — every client-side sub after
/// it, but not `vcl_recv`/`vcl_hash` themselves.
const REQ_HASH_READABLE: &[ScopeGrant] = &[
    grant(BuiltinSub::VclHit),
    grant(BuiltinSub::VclMiss),
    grant(BuiltinSub::VclPass),
    grant(BuiltinSub::VclPurge),
    grant(BuiltinSub::VclDeliver),
    grant(BuiltinSub::VclSynth),
    grant(BuiltinSub::VclPipe),
];

/// Every built-in except `vcl_init`/`vcl_fini` — client- and backend-thread.
const CLIENT_AND_BACKEND: &[ScopeGrant] = &[
    grant(BuiltinSub::VclRecv),
    grant(BuiltinSub::VclPipe),
    grant(BuiltinSub::VclPass),
    grant(BuiltinSub::VclHash),
    grant(BuiltinSub::VclPurge),
    grant(BuiltinSub::VclMiss),
    grant(BuiltinSub::VclHit),
    grant(BuiltinSub::VclDeliver),
    grant(BuiltinSub::VclSynth),
    grant(BuiltinSub::VclBackendFetch),
    grant(BuiltinSub::VclBackendResponse),
    grant(BuiltinSub::VclBackendError),
    grant(BuiltinSub::VclBackendRefresh),
];

/// All 15 built-ins, e.g. `now`/`param.*` (readable everywhere).
const ALL_SUBS: &[ScopeGrant] = &[
    grant(BuiltinSub::VclRecv),
    grant(BuiltinSub::VclPipe),
    grant(BuiltinSub::VclPass),
    grant(BuiltinSub::VclHash),
    grant(BuiltinSub::VclPurge),
    grant(BuiltinSub::VclMiss),
    grant(BuiltinSub::VclHit),
    grant(BuiltinSub::VclDeliver),
    grant(BuiltinSub::VclSynth),
    grant(BuiltinSub::VclBackendFetch),
    grant(BuiltinSub::VclBackendResponse),
    grant(BuiltinSub::VclBackendError),
    grant(BuiltinSub::VclBackendRefresh),
    grant(BuiltinSub::VclInit),
    grant(BuiltinSub::VclFini),
];

const NONE: &[ScopeGrant] = &[];

// ---- the table -------------------------------------------------------

pub const VCL_VARS: &[VclVar] = &[
    // -- req / req_top -------------------------------------------------
    VclVar {
        name: "req.method",
        ty: VclType::String,
        readable_in: CLIENT,
        writable_in: CLIENT,
    },
    VclVar {
        name: "req.url",
        ty: VclType::String,
        readable_in: CLIENT,
        writable_in: CLIENT,
    },
    VclVar {
        name: "req.proto",
        ty: VclType::String,
        readable_in: CLIENT,
        writable_in: VCL_RECV_ONLY_UNTIL_4_0,
    },
    VclVar {
        name: "req.http.*",
        ty: VclType::Header,
        readable_in: CLIENT,
        writable_in: CLIENT,
    },
    VclVar {
        name: "req.can_gzip",
        ty: VclType::Bool,
        readable_in: CLIENT,
        writable_in: NONE,
    },
    VclVar {
        name: "req.esi",
        ty: VclType::Bool,
        readable_in: CLIENT,
        writable_in: VCL_RECV_ONLY_UNTIL_4_0,
    },
    VclVar {
        name: "req.esi_level",
        ty: VclType::Int,
        readable_in: CLIENT,
        writable_in: NONE,
    },
    VclVar {
        name: "req.filters",
        ty: VclType::String,
        readable_in: VCL_RECV_ONLY,
        writable_in: VCL_RECV_ONLY,
    },
    VclVar {
        name: "req.grace",
        ty: VclType::Duration,
        readable_in: CLIENT,
        writable_in: CLIENT,
    },
    VclVar {
        name: "req.hash",
        ty: VclType::Blob,
        readable_in: REQ_HASH_READABLE,
        writable_in: NONE,
    },
    VclVar {
        name: "req.hash_always_miss",
        ty: VclType::Bool,
        readable_in: CLIENT,
        writable_in: CLIENT,
    },
    VclVar {
        name: "req.hash_ignore_busy",
        ty: VclType::Bool,
        readable_in: CLIENT,
        writable_in: CLIENT,
    },
    VclVar {
        name: "req.hash_ignore_vary",
        ty: VclType::Bool,
        readable_in: CLIENT,
        writable_in: CLIENT,
    },
    VclVar {
        name: "req.max_age",
        ty: VclType::Duration,
        readable_in: CLIENT,
        writable_in: CLIENT,
    },
    VclVar {
        name: "req.ttl",
        ty: VclType::Duration,
        readable_in: CLIENT,
        writable_in: CLIENT,
    },
    VclVar {
        name: "req.restarts",
        ty: VclType::Int,
        readable_in: CLIENT,
        writable_in: NONE,
    },
    VclVar {
        name: "req.storage",
        ty: VclType::Stevedore,
        readable_in: CLIENT,
        writable_in: CLIENT,
    },
    VclVar {
        name: "req.time",
        ty: VclType::Time,
        readable_in: CLIENT,
        writable_in: NONE,
    },
    VclVar {
        name: "req.trace",
        ty: VclType::Bool,
        readable_in: CLIENT,
        writable_in: CLIENT,
    },
    VclVar {
        name: "req.transport",
        ty: VclType::String,
        readable_in: CLIENT,
        writable_in: NONE,
    },
    VclVar {
        name: "req.xid",
        ty: VclType::Int,
        readable_in: CLIENT,
        writable_in: NONE,
    },
    VclVar {
        name: "req_top.http.*",
        ty: VclType::Header,
        readable_in: CLIENT,
        writable_in: NONE,
    },
    VclVar {
        name: "req_top.method",
        ty: VclType::String,
        readable_in: CLIENT,
        writable_in: NONE,
    },
    VclVar {
        name: "req_top.proto",
        ty: VclType::String,
        readable_in: CLIENT,
        writable_in: NONE,
    },
    VclVar {
        name: "req_top.url",
        ty: VclType::String,
        readable_in: CLIENT,
        writable_in: NONE,
    },
    VclVar {
        name: "req_top.time",
        ty: VclType::Time,
        readable_in: CLIENT,
        writable_in: NONE,
    },
    // -- bereq ----------------------------------------------------------
    VclVar {
        name: "bereq.method",
        ty: VclType::String,
        readable_in: PIPE_AND_BACKEND,
        writable_in: PIPE_AND_BACKEND,
    },
    VclVar {
        name: "bereq.url",
        ty: VclType::String,
        readable_in: PIPE_AND_BACKEND,
        writable_in: PIPE_AND_BACKEND,
    },
    VclVar {
        name: "bereq.proto",
        ty: VclType::String,
        readable_in: PIPE_AND_BACKEND,
        writable_in: PIPE_AND_BACKEND_UNTIL_4_0,
    },
    VclVar {
        name: "bereq.http.*",
        ty: VclType::Header,
        readable_in: PIPE_AND_BACKEND,
        writable_in: PIPE_AND_BACKEND,
    },
    VclVar {
        name: "bereq.backend",
        ty: VclType::Backend,
        readable_in: PIPE_AND_BACKEND,
        writable_in: VCL_PIPE_ONLY,
    },
    VclVar {
        name: "bereq.body",
        ty: VclType::String,
        readable_in: NONE,
        writable_in: &[grant(BuiltinSub::VclBackendFetch)],
    },
    VclVar {
        name: "bereq.filters",
        ty: VclType::String,
        readable_in: &[grant(BuiltinSub::VclBackendFetch)],
        writable_in: &[grant(BuiltinSub::VclBackendFetch)],
    },
    VclVar {
        name: "bereq.connect_timeout",
        ty: VclType::Duration,
        readable_in: PIPE_AND_BACKEND,
        writable_in: PIPE_AND_BACKEND,
    },
    VclVar {
        name: "bereq.first_byte_timeout",
        ty: VclType::Duration,
        readable_in: BACKEND,
        writable_in: BACKEND,
    },
    VclVar {
        name: "bereq.between_bytes_timeout",
        ty: VclType::Duration,
        readable_in: BACKEND,
        writable_in: BACKEND,
    },
    VclVar {
        name: "bereq.hash",
        ty: VclType::Blob,
        readable_in: PIPE_AND_BACKEND,
        writable_in: NONE,
    },
    VclVar {
        name: "bereq.is_bgfetch",
        ty: VclType::Bool,
        readable_in: BACKEND,
        writable_in: NONE,
    },
    VclVar {
        name: "bereq.is_hitmiss",
        ty: VclType::Bool,
        readable_in: BACKEND,
        writable_in: NONE,
    },
    VclVar {
        name: "bereq.is_hitpass",
        ty: VclType::Bool,
        readable_in: BACKEND,
        writable_in: NONE,
    },
    VclVar {
        name: "bereq.retries",
        ty: VclType::Int,
        readable_in: BACKEND,
        writable_in: NONE,
    },
    VclVar {
        name: "bereq.retry_connect",
        ty: VclType::Bool,
        readable_in: BACKEND,
        writable_in: BACKEND,
    },
    VclVar {
        name: "bereq.task_deadline",
        ty: VclType::Duration,
        readable_in: VCL_PIPE_ONLY,
        writable_in: VCL_PIPE_ONLY,
    },
    VclVar {
        name: "bereq.trace",
        ty: VclType::Bool,
        readable_in: BACKEND,
        writable_in: BACKEND,
    },
    VclVar {
        name: "bereq.uncacheable",
        ty: VclType::Bool,
        readable_in: BACKEND,
        writable_in: NONE,
    },
    VclVar {
        name: "bereq.xid",
        ty: VclType::Int,
        readable_in: PIPE_AND_BACKEND,
        writable_in: NONE,
    },
    // -- beresp -----------------------------------------------------------
    VclVar {
        name: "beresp.status",
        ty: VclType::Int,
        readable_in: BACKEND_RESPONSE_GROUP,
        writable_in: BACKEND_RESPONSE_GROUP,
    },
    VclVar {
        name: "beresp.reason",
        ty: VclType::String,
        readable_in: BACKEND_RESPONSE_GROUP,
        writable_in: BACKEND_RESPONSE_GROUP,
    },
    VclVar {
        name: "beresp.proto",
        ty: VclType::String,
        readable_in: BACKEND_RESPONSE_GROUP,
        writable_in: BACKEND_RESPONSE_GROUP_UNTIL_4_0,
    },
    VclVar {
        name: "beresp.http.*",
        ty: VclType::Header,
        readable_in: BACKEND_RESPONSE_GROUP,
        writable_in: BACKEND_RESPONSE_GROUP,
    },
    VclVar {
        name: "beresp.body",
        ty: VclType::String,
        readable_in: NONE,
        writable_in: VCL_BACKEND_ERROR_ONLY,
    },
    VclVar {
        name: "beresp.age",
        ty: VclType::Duration,
        readable_in: BACKEND_RESPONSE_GROUP,
        writable_in: NONE,
    },
    VclVar {
        name: "beresp.backend",
        ty: VclType::Backend,
        readable_in: BACKEND_RESPONSE_GROUP,
        writable_in: NONE,
    },
    VclVar {
        name: "beresp.backend.name",
        ty: VclType::String,
        readable_in: BACKEND_RESPONSE_GROUP,
        writable_in: NONE,
    },
    VclVar {
        name: "beresp.do_esi",
        ty: VclType::Bool,
        readable_in: BACKEND_RESPONSE_GROUP,
        writable_in: BACKEND_RESPONSE_GROUP,
    },
    VclVar {
        name: "beresp.do_gzip",
        ty: VclType::Bool,
        readable_in: BACKEND_RESPONSE_GROUP,
        writable_in: BACKEND_RESPONSE_GROUP,
    },
    VclVar {
        name: "beresp.do_gunzip",
        ty: VclType::Bool,
        readable_in: BACKEND_RESPONSE_GROUP,
        writable_in: BACKEND_RESPONSE_GROUP,
    },
    VclVar {
        name: "beresp.do_stream",
        ty: VclType::Bool,
        readable_in: BACKEND_RESPONSE_GROUP,
        writable_in: BACKEND_RESPONSE_GROUP,
    },
    VclVar {
        name: "beresp.filters",
        ty: VclType::String,
        readable_in: VCL_BACKEND_RESPONSE_ONLY,
        writable_in: VCL_BACKEND_RESPONSE_ONLY,
    },
    VclVar {
        name: "beresp.grace",
        ty: VclType::Duration,
        readable_in: BACKEND_RESPONSE_GROUP,
        writable_in: BACKEND_RESPONSE_GROUP,
    },
    VclVar {
        name: "beresp.keep",
        ty: VclType::Duration,
        readable_in: BACKEND_RESPONSE_GROUP,
        writable_in: BACKEND_RESPONSE_GROUP,
    },
    VclVar {
        name: "beresp.storage",
        ty: VclType::Stevedore,
        readable_in: BACKEND_RESPONSE_GROUP,
        writable_in: BACKEND_RESPONSE_GROUP,
    },
    VclVar {
        name: "beresp.time",
        ty: VclType::Time,
        readable_in: BACKEND_RESPONSE_GROUP,
        writable_in: NONE,
    },
    VclVar {
        name: "beresp.transit_buffer",
        ty: VclType::Bytes,
        readable_in: VCL_BACKEND_RESPONSE_ONLY,
        writable_in: VCL_BACKEND_RESPONSE_ONLY,
    },
    VclVar {
        name: "beresp.ttl",
        ty: VclType::Duration,
        readable_in: BACKEND_RESPONSE_GROUP,
        writable_in: BACKEND_RESPONSE_GROUP,
    },
    VclVar {
        name: "beresp.uncacheable",
        ty: VclType::Bool,
        readable_in: BACKEND_RESPONSE_GROUP,
        writable_in: BACKEND_RESPONSE_GROUP,
    },
    VclVar {
        name: "beresp.was_304",
        ty: VclType::Bool,
        readable_in: BACKEND_RESPONSE_GROUP,
        writable_in: NONE,
    },
    // -- obj_stale --------------------------------------------------------
    VclVar {
        name: "obj_stale.age",
        ty: VclType::Duration,
        readable_in: VCL_BACKEND_REFRESH_ONLY,
        writable_in: NONE,
    },
    VclVar {
        name: "obj_stale.can_esi",
        ty: VclType::Bool,
        readable_in: VCL_BACKEND_REFRESH_ONLY,
        writable_in: NONE,
    },
    VclVar {
        name: "obj_stale.grace",
        ty: VclType::Duration,
        readable_in: VCL_BACKEND_REFRESH_ONLY,
        writable_in: NONE,
    },
    VclVar {
        name: "obj_stale.hits",
        ty: VclType::Int,
        readable_in: VCL_BACKEND_REFRESH_ONLY,
        writable_in: NONE,
    },
    VclVar {
        name: "obj_stale.http.*",
        ty: VclType::Header,
        readable_in: VCL_BACKEND_REFRESH_ONLY,
        writable_in: NONE,
    },
    VclVar {
        name: "obj_stale.keep",
        ty: VclType::Duration,
        readable_in: VCL_BACKEND_REFRESH_ONLY,
        writable_in: NONE,
    },
    VclVar {
        name: "obj_stale.proto",
        ty: VclType::String,
        readable_in: VCL_BACKEND_REFRESH_ONLY,
        writable_in: NONE,
    },
    VclVar {
        name: "obj_stale.reason",
        ty: VclType::String,
        readable_in: VCL_BACKEND_REFRESH_ONLY,
        writable_in: NONE,
    },
    VclVar {
        name: "obj_stale.status",
        ty: VclType::Int,
        readable_in: VCL_BACKEND_REFRESH_ONLY,
        writable_in: NONE,
    },
    VclVar {
        name: "obj_stale.storage",
        ty: VclType::Stevedore,
        readable_in: VCL_BACKEND_REFRESH_ONLY,
        writable_in: NONE,
    },
    VclVar {
        name: "obj_stale.time",
        ty: VclType::Time,
        readable_in: VCL_BACKEND_REFRESH_ONLY,
        writable_in: NONE,
    },
    VclVar {
        name: "obj_stale.ttl",
        ty: VclType::Duration,
        readable_in: VCL_BACKEND_REFRESH_ONLY,
        writable_in: NONE,
    },
    VclVar {
        name: "obj_stale.uncacheable",
        ty: VclType::Bool,
        readable_in: VCL_BACKEND_REFRESH_ONLY,
        writable_in: NONE,
    },
    VclVar {
        name: "obj_stale.is_valid",
        ty: VclType::Bool,
        readable_in: VCL_BACKEND_REFRESH_ONLY,
        writable_in: NONE,
    },
    // -- obj (cached object) ----------------------------------------------
    VclVar {
        name: "obj.age",
        ty: VclType::Duration,
        readable_in: OBJ_GROUP,
        writable_in: NONE,
    },
    VclVar {
        name: "obj.can_esi",
        ty: VclType::Bool,
        readable_in: OBJ_GROUP,
        writable_in: NONE,
    },
    VclVar {
        name: "obj.grace",
        ty: VclType::Duration,
        readable_in: OBJ_GROUP,
        writable_in: NONE,
    },
    VclVar {
        name: "obj.hits",
        ty: VclType::Int,
        readable_in: OBJ_GROUP,
        writable_in: NONE,
    },
    VclVar {
        name: "obj.http.*",
        ty: VclType::Header,
        readable_in: VCL_HIT_ONLY,
        writable_in: NONE,
    },
    VclVar {
        name: "obj.keep",
        ty: VclType::Duration,
        readable_in: OBJ_GROUP,
        writable_in: NONE,
    },
    VclVar {
        name: "obj.proto",
        ty: VclType::String,
        readable_in: VCL_HIT_ONLY,
        writable_in: NONE,
    },
    VclVar {
        name: "obj.reason",
        ty: VclType::String,
        readable_in: VCL_HIT_ONLY,
        writable_in: NONE,
    },
    VclVar {
        name: "obj.status",
        ty: VclType::Int,
        readable_in: VCL_HIT_ONLY,
        writable_in: NONE,
    },
    VclVar {
        name: "obj.storage",
        ty: VclType::Stevedore,
        readable_in: OBJ_GROUP,
        writable_in: NONE,
    },
    VclVar {
        name: "obj.time",
        ty: VclType::Time,
        readable_in: OBJ_GROUP,
        writable_in: NONE,
    },
    VclVar {
        name: "obj.ttl",
        ty: VclType::Duration,
        readable_in: OBJ_GROUP,
        writable_in: NONE,
    },
    VclVar {
        name: "obj.uncacheable",
        ty: VclType::Bool,
        readable_in: &[grant(BuiltinSub::VclDeliver)],
        writable_in: NONE,
    },
    // -- resp ---------------------------------------------------------------
    VclVar {
        name: "resp.status",
        ty: VclType::Int,
        readable_in: RESP_GROUP,
        writable_in: RESP_GROUP,
    },
    VclVar {
        name: "resp.reason",
        ty: VclType::String,
        readable_in: RESP_GROUP,
        writable_in: RESP_GROUP,
    },
    VclVar {
        name: "resp.proto",
        ty: VclType::String,
        readable_in: RESP_GROUP,
        writable_in: RESP_GROUP_UNTIL_4_0,
    },
    VclVar {
        name: "resp.http.*",
        ty: VclType::Header,
        readable_in: RESP_GROUP,
        writable_in: RESP_GROUP,
    },
    VclVar {
        name: "resp.body",
        ty: VclType::String,
        readable_in: NONE,
        writable_in: VCL_SYNTH_ONLY,
    },
    VclVar {
        name: "resp.do_esi",
        ty: VclType::Bool,
        readable_in: RESP_GROUP,
        writable_in: RESP_GROUP_SINCE_4_1,
    },
    VclVar {
        name: "resp.filters",
        ty: VclType::String,
        readable_in: RESP_GROUP,
        writable_in: RESP_GROUP,
    },
    VclVar {
        name: "resp.is_streaming",
        ty: VclType::Bool,
        readable_in: RESP_GROUP,
        writable_in: NONE,
    },
    VclVar {
        name: "resp.time",
        ty: VclType::Time,
        readable_in: RESP_GROUP,
        writable_in: NONE,
    },
    // -- sess -----------------------------------------------------------
    VclVar {
        name: "sess.idle_send_timeout",
        ty: VclType::Duration,
        readable_in: CLIENT,
        writable_in: CLIENT,
    },
    VclVar {
        name: "sess.send_timeout",
        ty: VclType::Duration,
        readable_in: CLIENT,
        writable_in: CLIENT,
    },
    VclVar {
        name: "sess.timeout_idle",
        ty: VclType::Duration,
        readable_in: CLIENT,
        writable_in: CLIENT,
    },
    VclVar {
        name: "sess.timeout_linger",
        ty: VclType::Duration,
        readable_in: CLIENT,
        writable_in: CLIENT,
    },
    VclVar {
        name: "sess.xid",
        ty: VclType::Int,
        readable_in: CLIENT_AND_BACKEND,
        writable_in: NONE,
    },
    // -- network / identity -------------------------------------------------
    VclVar {
        name: "client.identity",
        ty: VclType::String,
        readable_in: CLIENT_AND_BACKEND,
        writable_in: CLIENT,
    },
    VclVar {
        name: "client.ip",
        ty: VclType::Ip,
        readable_in: CLIENT_AND_BACKEND,
        writable_in: NONE,
    },
    VclVar {
        name: "server.hostname",
        ty: VclType::String,
        readable_in: ALL_SUBS,
        writable_in: NONE,
    },
    VclVar {
        name: "server.identity",
        ty: VclType::String,
        readable_in: ALL_SUBS,
        writable_in: NONE,
    },
    VclVar {
        name: "server.ip",
        ty: VclType::Ip,
        readable_in: CLIENT_AND_BACKEND,
        writable_in: NONE,
    },
    VclVar {
        name: "remote.ip",
        ty: VclType::Ip,
        readable_in: CLIENT_AND_BACKEND,
        writable_in: NONE,
    },
    VclVar {
        name: "local.ip",
        ty: VclType::Ip,
        readable_in: CLIENT_AND_BACKEND,
        writable_in: NONE,
    },
    VclVar {
        name: "local.endpoint",
        ty: VclType::String,
        readable_in: CLIENT_AND_BACKEND,
        writable_in: NONE,
    },
    VclVar {
        name: "local.socket",
        ty: VclType::String,
        readable_in: CLIENT_AND_BACKEND,
        writable_in: NONE,
    },
    // -- storage / special --------------------------------------------------
    VclVar {
        name: "storage.<name>.free_space",
        ty: VclType::Bytes,
        readable_in: CLIENT_AND_BACKEND,
        writable_in: NONE,
    },
    VclVar {
        name: "storage.<name>.happy",
        ty: VclType::Bool,
        readable_in: CLIENT_AND_BACKEND,
        writable_in: NONE,
    },
    VclVar {
        name: "storage.<name>.used_space",
        ty: VclType::Bytes,
        readable_in: CLIENT_AND_BACKEND,
        writable_in: NONE,
    },
    VclVar {
        name: "now",
        ty: VclType::Time,
        readable_in: ALL_SUBS,
        writable_in: NONE,
    },
    VclVar {
        name: "param.*",
        ty: VclType::String,
        readable_in: ALL_SUBS,
        writable_in: NONE,
    },
];

/// Look up a variable by its exact or wildcard-matched name (`req.http.Foo`
/// resolves against the `req.http.*` entry; `storage.mem.happy` against
/// `storage.<name>.happy`; any `param.x` against `param.*`).
pub fn lookup(name: &str) -> Option<&'static VclVar> {
    if let Some(exact) = VCL_VARS.iter().find(|v| v.name == name) {
        return Some(exact);
    }
    for base in [
        "req",
        "req_top",
        "bereq",
        "beresp",
        "obj",
        "obj_stale",
        "resp",
    ] {
        let prefix = format!("{base}.http.");
        if name.starts_with(&prefix) {
            let pattern = format!("{base}.http.*");
            return VCL_VARS.iter().find(|v| v.name == pattern);
        }
    }
    if let Some(rest) = name.strip_prefix("storage.") {
        if let Some(suffix) = rest.split('.').nth(1) {
            let pattern = format!("storage.<name>.{suffix}");
            return VCL_VARS.iter().find(|v| v.name == pattern);
        }
    }
    if name.starts_with("param.") {
        return VCL_VARS.iter().find(|v| v.name == "param.*");
    }
    None
}

/// The result of a scope check: whether `name` is known at all, and if so,
/// whether the requested access is granted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScopeCheck {
    /// Not in `VCL_VARS` (even after wildcard resolution) — a different
    /// rule's concern (`VL1xx`), not this table's.
    Unknown,
    Granted,
    Denied,
}

impl ScopeCheck {
    pub fn is_denied(self) -> bool {
        self == ScopeCheck::Denied
    }
}

/// Whether `name` is granted for read/write access in `sub` under `version`.
pub fn is_granted(name: &str, sub: BuiltinSub, version: VclVersion, write: bool) -> ScopeCheck {
    let Some(var) = lookup(name) else {
        return ScopeCheck::Unknown;
    };
    let grants = if write {
        var.writable_in
    } else {
        var.readable_in
    };
    if grants
        .iter()
        .any(|g| g.sub == sub && g.range.contains(version))
    {
        ScopeCheck::Granted
    } else {
        ScopeCheck::Denied
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_wildcard_resolves() {
        let v = lookup("req.http.X-Forwarded-For").expect("should resolve via req.http.* wildcard");
        assert_eq!(v.name, "req.http.*");
    }

    #[test]
    fn storage_wildcard_resolves() {
        let v =
            lookup("storage.mem.happy").expect("should resolve via storage.<name>.happy wildcard");
        assert_eq!(v.ty, VclType::Bool);
    }

    #[test]
    fn param_wildcard_resolves_and_is_globally_readable() {
        assert_eq!(
            is_granted(
                "param.default_ttl",
                BuiltinSub::VclRecv,
                VclVersion::V4_1,
                false
            ),
            ScopeCheck::Granted
        );
        assert_eq!(
            is_granted(
                "param.default_ttl",
                BuiltinSub::VclBackendFetch,
                VclVersion::V4_0,
                false
            ),
            ScopeCheck::Granted
        );
    }

    #[test]
    fn beresp_not_readable_in_vcl_recv() {
        assert_eq!(
            is_granted(
                "beresp.status",
                BuiltinSub::VclRecv,
                VclVersion::V4_1,
                false
            ),
            ScopeCheck::Denied
        );
        assert_eq!(
            is_granted(
                "beresp.status",
                BuiltinSub::VclBackendResponse,
                VclVersion::V4_1,
                false
            ),
            ScopeCheck::Granted
        );
    }

    #[test]
    fn req_proto_write_is_version_gated() {
        assert_eq!(
            is_granted("req.proto", BuiltinSub::VclRecv, VclVersion::V4_0, true),
            ScopeCheck::Granted
        );
        assert_eq!(
            is_granted("req.proto", BuiltinSub::VclRecv, VclVersion::V4_1, true),
            ScopeCheck::Denied
        );
        // Readable regardless of version.
        assert_eq!(
            is_granted("req.proto", BuiltinSub::VclRecv, VclVersion::V4_1, false),
            ScopeCheck::Granted
        );
    }

    #[test]
    fn resp_do_esi_write_requires_4_1_or_later() {
        assert_eq!(
            is_granted(
                "resp.do_esi",
                BuiltinSub::VclDeliver,
                VclVersion::V4_0,
                true
            ),
            ScopeCheck::Denied
        );
        assert_eq!(
            is_granted(
                "resp.do_esi",
                BuiltinSub::VclDeliver,
                VclVersion::V4_1,
                true
            ),
            ScopeCheck::Granted
        );
    }

    #[test]
    fn unknown_variable_is_unknown_not_denied() {
        assert_eq!(
            is_granted(
                "totally.made.up",
                BuiltinSub::VclRecv,
                VclVersion::V4_1,
                false
            ),
            ScopeCheck::Unknown
        );
    }
}

# CLAUDE.md — vcl-toolkit

Project-specific guidance for Claude Code working in this repository. Read this
before making changes; it captures the *why* behind the structure so you don't
have to re-derive it.

## What this is

A static analyzer **and** a test-harness wrapper for **VCL** (Varnish
Configuration Language) — the block-structured DSL Varnish Cache compiles to
native code to drive HTTP caching decisions. It ships as one binary, `vcl`:

- `vcl lint` — static analysis of `.vcl` files.
- `vcl test` — runs `.vtc` test files through the real `varnishtest`/`varnishd`
  binaries and reports structured results.
- `vcl lsp` — editor language server (reserved, not built yet).

**Who it's for (ICP):** developers and CI pipelines maintaining VCL configs who
want the kind of automated, reviewable feedback clippy/ruff give Rust/Python —
plus a saner way to run Varnish's own `.vtc` tests in CI than hand-parsing
`varnishtest -v` output.

**Direct precedent:** `nasm-lint` (sibling jedi-knights repo, same author, same
shape of problem — a linter for a DSL with no existing tooling). This repo
mirrors its architecture closely, with two deliberate departures:

1. **One binary, not several.** nasm-lint ships `nasmlint` + `nasmlint-lsp` as
   separate binaries. Long, separate, hyphenated binary names were judged
   cumbersome to type — `vcl` collapses every front end into subcommands of one
   binary instead.
2. **A real execution capability.** nasm-lint is purely static; it has no
   analog for "run this and see what happens." VCL execution requires
   Varnish's actual request-processing engine — reimplementing that would mean
   re-competing with Varnish Software's own C codebase, so `vcl test` **wraps**
   the real `varnishtest`/`varnishd` binaries rather than simulating them.

## Architecture

Cargo **workspace**, two crates (not three — the harness has no second
consumer yet, so it's a module inside the CLI crate, not its own crate):

```
crates/
  vcl-core/   pure library — NO filesystem/network I/O, knows nothing of CLI/
              SARIF/JUnit/subprocesses. Core for lint AND test AND (later) lsp —
              not a lint-only library, hence "vcl-core" not "vcltoolkit-core".
  vcl-cli/    the ONE binary (`[[bin]] name = "vcl"`). clap subcommands: Lint,
              Test, Lsp. File discovery, renderers, and the harness (subprocess
              invocation of varnishtest) all live here — none of it belongs in
              the pure core.
```

**Core pipeline** (`vcl-core`), grows one stage per milestone:

```
source → lex (lexer.rs) → parse (parser.rs) → resolve (symbols.rs) → run rules → diagnostics
         └──────────────── Model::build (analysis.rs) ────────────────┘     └ engine.rs ┘
```

- `diagnostics.rs` — `Severity` (three buckets), `Span`, `Diagnostic`. Ported
  verbatim from nasm-lint. The authoritative severity vocabulary; renderers map
  onto it, never around it.
- `source.rs` — `SourceFile` (text + pre-split lines). Callers do the I/O.
- `config.rs` — `.vcltoolkit.toml`: rule on/off, severity override, ignore
  globs, `vcl_version` fleet-wide override, `[harness]` settings.
- `version.rs` — `VclVersion` (`V4_0`, `V4_1` — the only two that exist) and
  `VersionRange` (`since`/`until`), used by the variable-scope table to express
  version-dependent read/write grants **without any rule branching on version**.
- `lexer.rs` — `logos` tokenizer. VCL is block-structured, not line-oriented
  like NASM, so (unlike nasm-lint) newlines are insignificant and brace
  balance is the parser's concern, not the lexer's.
- `ast.rs` — block-structured model (`Program`/`TopLevel`/`SubDecl`/`Block`/
  `Stmt`/`Expr`). The four spellings of "else if" (`elseif`/`elsif`/`elif`/
  `else if`) normalize into one `Stmt::If` shape at parse time.
- `parser.rs` — hand-rolled recursive descent. Brace depth is the panic-mode
  recovery anchor (the VCL analogue of nasm-lint's per-line recovery): a
  malformed statement becomes `Stmt::Error`, and parsing resumes at the next
  `;` or matching `}` rather than aborting the whole file.
- `symbols.rs` — single-pass table of backends/probes/acls/subs/imports.
- `builtins/varnish/subs.rs` — `BuiltinSub` + the per-subroutine
  `return(action)` table (flagship check 1). Hand-encoded from
  <https://www.varnish.org/docs/reference/vcl-step/> — no machine-readable
  spec file exists to vendor the way nasm-lint vendors NASM's `insns.dat`.
- `builtins/varnish/vars.rs` — `VclVar` + per-subroutine, per-version
  read/write scope table (flagship check 2). Hand-encoded from
  <https://www.varnish.org/docs/reference/vcl-var/>. **This table is a
  pragmatic subset, not exhaustive** — it covers the variable groups that
  matter most (`req.*`, `bereq.*`, `beresp.*`, `resp.*`, `obj.*`, a handful of
  top-level scalars) and is meant to grow. Treat it the way nasm-lint treats
  `keywords.rs`: "not `insns.dat`" — don't assume completeness, extend it as
  gaps are found.
- `builtins/mod.rs` — re-exports `varnish::subs` and `varnish::vars` at the
  historical top-level paths (`crate::builtins::subs` / `::vars`) so callers
  compile unchanged after the move. The shim retires when a `fastly/`
  sibling and its dispatch land (M9).
- `vtc.rs` — pure parser that extracts inline VCL blocks from a `.vtc` file's
  `varnish vNAME -vcl{...}` / `-vcl+backend{...}` clauses. Lives in the core
  (not the CLI) because it's reusable by a future `vcl lsp` on `.vtc` files,
  not just by the harness.
- `rules/` — the **Strategy pattern**: one `Rule` impl per check, registered in
  `builtin_rules()`. Codes are the unit of configuration (`VL0xx`), not rules —
  a rule may emit several codes.
- `engine.rs` — orchestrates build → run rules → grade severity → sort.

## Conventions

- **Rust edition 2021**, `rust-version` pinned in the workspace manifest.
- **Rule codes are `VL0xx`**, grouped: `VL0xx` syntax/pragma, `VL1xx` symbols,
  `VL2xx` return-action validity (flagship), `VL3xx` variable scope
  (flagship, version-aware), `VL4xx` VMOD/import, `VL5xx` style. A code is a
  permanent identifier (config key + SARIF `ruleId`) — **never reuse a code
  for a different check.**
- **Three severity buckets only** — `MustFix` / `ShouldFix` / `Consider` —
  mapped to SARIF `error` / `warning` / `note`. Do not introduce other
  severity names. This is mandated project-wide, not just here.
- **`Analysis` grows additively.** Add fields; never change existing ones out
  from under rules. A rule reads only what it needs.
- **No rule ever hardcodes a VCL-version check.** Version-dependence lives
  once, in the `VersionRange::contains` lookup inside
  `builtins/varnish/vars.rs` — if a rule needs `if version == ...`, the
  table shape is wrong, fix the table.
- **`vcl test` requires real Varnish installed; `vcl lint` does not.** Unlike
  nasm-lint (which needs no NASM toolchain at all), there is no
  degraded/simulated mode for `vcl test` — VCL execution requires the real
  engine, full stop. Fail fast with an actionable message if `varnishtest`
  isn't on `PATH`.
- **Subprocess safety.** The harness invokes `varnishtest` via the
  argument-list form of `std::process::Command`, never a shell string. Never
  interpolate a path into a shell command line.
- **Complexity:** front-end passes are single-pass, hash-map/table-lookup
  backed (O(n) in file size, O(1) per table lookup). Don't turn the hand-coded
  tables in `builtins/` into anything that requires scanning per rule
  invocation — lookups are indexed by `BuiltinSub`/name.

## Adding a rule

1. Implement `Rule` in the matching `rules/<category>.rs` (create the file if
   the category is new); pick the next free `VL0xx` code.
2. Register it in `builtin_rules()` (`rules/mod.rs`).
3. Add unit tests in the rule module and, once fixtures exist, a
   `tests/fixtures/*.vcl` case.
4. Document the code + default severity in the README rule catalog and in
   `rules/mod.rs`'s `catalog()`.

## Testing & pre-flight

```
cargo test --workspace --all-targets
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
```

All three must be clean before committing (CI runs them as parallel jobs).
`insta` snapshot tests over `tests/fixtures/*.vcl` are used from day one (this
is a deliberate improvement over nasm-lint, which flagged `insta` as a gap it
never closed).

Harness tests are split into two tiers: a pure/unit tier (no Varnish needed,
runs always) and an `#[ignore]`-gated integration tier that needs a real
`varnishtest` on `PATH` — run the latter with `cargo test --workspace --
--ignored`, and only in an environment with Varnish installed.

## Git & PR discipline

- **Conventional Commits**: `type(scope): description` (lowercase, imperative).
- **One PR = one `type(scope)`.** If describing the change needs "and", split
  it.
- Branch names mirror the commit: `feat/…`, `ci/…`, `docs/…`.
- `main` is protected — land changes via PR, not direct commits.

## Roadmap (see `TODO.md` for live status)

M0 scaffold · M1 front end · M2 syntax/symbol rules · M3 flagship 1
(return-actions) · M4 flagship 2 (variable scope, version-aware) · M5
VMOD/style + renderers · M6 harness (`vcl test`) · M7 CI/CD · M8 `vcl lsp`.

## Non-obvious decisions

- **Repo is named `vcl-toolkit`, not `vcl-lint`**, even though the other
  jedi-knights linter repos (`nasm-lint`, `python-commitlint`) follow a
  `<subject>-lint` convention. That convention presumes the tool is *only* a
  linter; this one ships lint, test, and eventually lsp under one binary, so a
  `-lint` name would mislead about scope.
- **`vcl-core` is not named `vcllint-core`** for the same reason — its scope
  includes `vtc.rs` and harness-shared logic, not just lint rules.
- **The two hand-encoded tables in `builtins/` are the ongoing maintenance
  cost of this design**, in exchange for not reimplementing Varnish's request
  engine. There is no machine-readable spec to vendor and diff against (unlike
  nasm-lint's `insns.dat`) — a table-completeness smoke test (one assertion per
  `BuiltinSub` that it has at least one return-action entry) is the cheap
  mitigation, not a substitute for periodically re-checking against
  <https://www.varnish.org/docs/reference/>.
- **`vcl lsp` stays inside the one `vcl-cli` binary** rather than becoming a
  separate binary the way `nasmlint-lsp` is. The cost is that `tower-lsp`/
  `tokio` become permanent dependencies of `vcl-cli` even for lint-only users —
  accepted deliberately in exchange for "one binary to type."

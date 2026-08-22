# vcl-toolkit

A static analysis and test-harness toolkit for **VCL** (Varnish Configuration
Language) — CLI, one binary, two front ends (`lint`, `test`), an editor
language server planned.

[![CI](https://github.com/jedi-knights/vcl-toolkit/actions/workflows/ci.yml/badge.svg)](https://github.com/jedi-knights/vcl-toolkit/actions/workflows/ci.yml)
[![Release](https://github.com/jedi-knights/vcl-toolkit/actions/workflows/release.yml/badge.svg)](https://github.com/jedi-knights/vcl-toolkit/actions/workflows/release.yml)
[![Badge](https://github.com/jedi-knights/vcl-toolkit/actions/workflows/badge.yaml/badge.svg)](https://github.com/jedi-knights/vcl-toolkit/actions/workflows/badge.yaml)
![Coverage](https://img.shields.io/badge/Coverage-pending-lightgrey)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-2021-orange.svg)](https://www.rust-lang.org/)

## Table of Contents

- [Overview](#overview)
- [Features](#features)
- [Status](#status)
- [Requirements](#requirements)
- [Installation](#installation)
- [Usage](#usage)
- [Configuration](#configuration)
- [Dialects](#dialects)
- [Severity model](#severity-model)
- [Rule catalog](#rule-catalog)
- [How it works](#how-it-works)
- [Development](#development)
- [Roadmap](#roadmap)
- [Contributing](#contributing)
- [License](#license)

## Overview

VCL has a well-defined enough structure — a fixed set of built-in subroutines
(`vcl_recv`, `vcl_deliver`, `vcl_backend_fetch`, ...), each permitting only a
specific set of `return(action)` values, and a large table of built-in
variables each readable/writable only in specific subroutines and, in a few
cases, only in specific VCL versions — to make static analysis genuinely
useful, yet there is no widely-used linter for it. `vcl-toolkit` fills that
gap: catch an invalid `return()` for the enclosing subroutine, a variable
accessed outside its valid scope or VCL version, undefined backend/ACL/sub
references, and style drift, before they reach a `varnishd` reload or a code
review.

It also wraps Varnish's own test tooling. Executing VCL for real requires
Varnish's actual request-processing engine — there is no safe way to simulate
that without re-competing with Varnish Software's own C codebase — so `vcl
test` runs `.vtc` files through the real `varnishtest`/`varnishd` binaries and
reports structured, CI-friendly results instead of reimplementing them.

## Features

- **One binary (`vcl`), two front ends today** — `vcl lint` (static analysis)
  and `vcl test` (wraps real `varnishtest`), an editor LSP planned.
- **Version-aware** — VCL 4.0 and 4.1 (the only two that exist) are both
  understood; variable read/write scope rules differ correctly by version,
  resolved from each file's own `vcl X.Y;` pragma or a fleet-wide config
  override.
- **Dialect-aware (in progress)** — open-source Varnish is the default; a
  Fastly VCL dialect is being added incrementally (see
  [Dialects](#dialects) and the [Roadmap](#roadmap)). Pure VCL usage is
  unchanged and stays that way — Fastly support is fully opt-in, keyed on
  `dialect = "fastly"` in `.vcltoolkit.toml`.
- **Shared core** — the exact same analysis engine backs `vcl lint` and the
  inline-VCL prevalidation `vcl test` runs before shelling out to the real
  binary, so a lint error surfaces instantly instead of via a slower
  `varnishd` failure.
- **CI-native output** — human, JSON, and SARIF 2.1.0 for `lint`; human, JSON,
  and JUnit for `test`.
- **Configurable** — enable/disable rules and override severities via
  `.vcltoolkit.toml`.

## Status

Early development. The analysis engine, front end (lexer/parser/symbols), the
two flagship rule families, and the harness are in place; the rule catalog,
renderers, and CI/CD are being built out milestone by milestone (see
[Roadmap](#roadmap) and `TODO.md`).

## Requirements

- **Rust** 1.85 or newer (2021 edition) and Cargo — to build or install from
  source.
- **Varnish** (`varnishd` + `varnishtest` on `PATH`) — required for `vcl test`
  only. `vcl lint` needs no Varnish installation at all.

## Installation

```bash
git clone https://github.com/jedi-knights/vcl-toolkit
cd vcl-toolkit
cargo build --release
# binary at ./target/release/vcl
```

## Usage

```bash
vcl lint path/to/file.vcl      # lint one file
vcl lint src/                  # walk a directory for .vcl files
vcl lint                       # lint the current directory

vcl lint [PATHS]... \
  --format human|json|sarif \
  --config ./.vcltoolkit.toml \
  --max-severity must-fix|should-fix|consider

vcl test tests/vtc/            # run .vtc files through the real varnishtest

vcl test [PATHS]... \
  --format human|json|junit \
  --config ./.vcltoolkit.toml \
  --max-severity must-fix|should-fix|consider \
  --varnishtest-bin varnishtest \
  --no-prevalidate
```

Example `lint` output:

```text
src/default.vcl:12:5: must-fix [VL200] `pipe` is not a valid return action in vcl_deliver
src/default.vcl:40:1: must-fix [VL300] `req.proto` is not writable in `vcl_recv` under VCL 4.1
src/default.vcl:7:15: consider [VL500] trailing whitespace

3 issue(s) found.
```

## Configuration

Drop a `.vcltoolkit.toml` in your project root (or point at one with
`--config`):

```toml
[rules]
VL500 = "off"        # stop flagging trailing whitespace
VL501 = "consider"   # downgrade mixed indentation to advisory

ignore = ["vendor/**"]

# Overrides every file's own `vcl X.Y;` pragma for version-aware rules.
# Omitted (default): each file's own pragma governs.
vcl_version = "4.1"

# VCL dialect. Omitted (default): "varnish" — pure open-source Varnish,
# unchanged behavior. Set to "fastly" to opt into Fastly VCL analysis;
# see the Dialects section below for what that currently covers.
dialect = "varnish"

[harness]
varnishtest_bin = "varnishtest"
prevalidate = true
```

Valid rule settings are `off`, `must-fix`, `should-fix`, and `consider`; the
aliases `error`, `warning`, and `note` are also accepted.

## Dialects

`vcl-toolkit` supports more than one VCL dialect. The dialect selects which
subroutine names, `return()` actions, and built-in variables the analyzer
considers valid. Rules never branch on the dialect; the dialect selects
which table a rule consults, so a rule's *behavior* is identical across
dialects — only the data it looks up changes.

| Dialect   | Config value | Status | Notes |
|-----------|--------------|--------|-------|
| Varnish   | `"varnish"` *(default)* | Supported | Open-source Varnish 4.0 and 4.1. The shape the toolkit was originally built for. |
| Fastly    | `"fastly"`   | Incremental (see [Roadmap](#roadmap) M9) | Fastly VCL — a derivative Fastly itself describes as "a separate language" from open-source Varnish (Varnish 2.1.5-based, with its own subroutine set, return actions, `#FASTLY` macros, and variable namespace). |

**Pure VCL remains fully viable.** Omitting the `dialect` key — or setting
it to `"varnish"` — leaves every existing rule and fixture unchanged. The
Fastly initiative is additive: new tables under `builtins/fastly/`, new
`VL6xx` codes, opt-in via config. No behavior changes for anyone who does
not set `dialect = "fastly"`.

**Selecting a dialect**: set `dialect` in `.vcltoolkit.toml` (see
[Configuration](#configuration)). Fleet-wide, per-project scope. A future
milestone may add a per-file directive for repos that mix dialects.

## Severity model

Three buckets, used consistently across every output format:

| Bucket        | Meaning                                        | SARIF level |
|---------------|------------------------------------------------|-------------|
| `must-fix`    | Correctness failure — breaks under real input  | `error`     |
| `should-fix`  | Drift — fragile or inconsistent over time      | `warning`   |
| `consider`    | Non-blocking improvement                       | `note`      |

## Rule catalog

| Code range | Category      | Examples |
|------------|---------------|----------|
| `VL0xx`    | Syntax/pragma  | missing/malformed `vcl X.Y;`, unsupported version, unbalanced braces |
| `VL1xx`    | Symbols        | undefined backend/probe/acl/sub reference, duplicate declaration, unused probe/acl/non-sole-backend |
| `VL2xx`    | Return actions (**flagship**) | `return(action)` not valid for the enclosing built-in subroutine |
| `VL3xx`    | Variable scope (**flagship**) | variable read/written outside its valid subroutine/VCL-version scope |
| `VL4xx`    | VMOD/import    | deprecated `ban()`, unrecognized import |
| `VL5xx`    | Style          | trailing whitespace, mixed indentation |
| `VL6xx`    | Fastly dialect *(reserved, see M9)* | unknown Fastly subroutine, missing `#FASTLY` macro placeholder, Fastly-specific variable scope |

The authoritative list of implemented codes lives in
`crates/vcl-core/src/rules/`.

## How it works

`vcl-toolkit` is a Cargo workspace. All analysis lives in one pure library
crate (`vcl-core`) that does no I/O, so `vcl lint` and `vcl test`'s
prevalidation step share every rule. Pipeline:

```text
source -> lex -> parse -> resolve symbols -> run rules -> diagnostics
```

Each check is an independent `Rule` (the Strategy pattern), registered in one
place. The two flagship rule families are driven by hand-encoded tables
(`builtins/varnish/subs.rs` for valid `return()` actions per subroutine,
`builtins/varnish/vars.rs` for valid read/write scope per subroutine and VCL
version) rather than any per-rule branching — see `CLAUDE.md` for the full
rationale, including why these tables are hand-encoded rather than vendored
from a machine-readable spec. Tables are organized under `builtins/<dialect>/`
so a second dialect (Fastly) can slot in as a sibling without churning the
existing one.

`vcl test` wraps the real `varnishtest`/`varnishd` binaries rather than
simulating VCL execution — see `CLAUDE.md`'s "Non-obvious decisions" section.

## Development

```bash
cargo build --workspace                                  # build
cargo test  --workspace --all-targets                     # test
cargo clippy --workspace --all-targets -- -D warnings     # lint
cargo fmt --all --check                                   # format check
```

## Roadmap

| Milestone | Scope |
|-----------|-------|
| **M0** | Workspace scaffold, rule engine, config, one trivial rule |
| **M1** | Lexer, parser, symbol table, version resolution |
| **M2** | Syntax + symbol rule catalog |
| **M3** | Flagship 1: return-action validity |
| **M4** | Flagship 2: variable scope, version-aware |
| **M5** | VMOD/style rules, human/JSON/SARIF renderers |
| **M6** | Test harness (`vcl test`), wraps real `varnishtest` |
| **M7** | CI/CD, GitHub Action |
| **M8** | Editor language server (`vcl lsp`) |
| **M9** | Fastly dialect support: `Dialect` plumbing, `#FASTLY` macro recognition, `builtins/fastly/` tables, `VL6xx` rules, and an opt-in `--fastly-validate` mode that shells out to Fastly's `/vcl_lint` API |

Live task status lives in the `TODO.md` file.

## Contributing

1. Keep each pull request to a single concern — one Conventional Commit
   `type(scope)` (e.g. `feat(core):`, `fix(cli):`, `docs:`).
2. Add tests for new behavior; keep `fmt`, `clippy -D warnings`, and `test`
   clean.
3. When adding a rule, follow the checklist in `CLAUDE.md`.

## License

Licensed under the MIT License; see the [LICENSE](LICENSE) file.

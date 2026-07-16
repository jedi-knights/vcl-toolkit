//! Block-structured AST for VCL.
//!
//! Unlike nasm-lint's line-oriented `Program`/`Line`/`LineBody`, VCL nests —
//! subroutines contain statement lists, `if` contains blocks, blocks contain
//! more statements. The four spellings of "else if" (`elseif`/`elsif`/`elif`/
//! `else if`) all normalize into one [`Stmt::If`] shape here, at parse time —
//! rules never see which spelling was used.
//!
//! Every node that a diagnostic might point at carries a [`Span`]. A malformed
//! construct becomes [`Stmt::Error`] / [`TopLevel::Error`] rather than
//! aborting the parse — see `parser.rs` for the brace-depth recovery anchor.

use crate::diagnostics::Span;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VersionPragma {
    pub major: u32,
    pub minor: u32,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct Program {
    /// `vcl X.Y;` — the mandatory first statement. `None` if missing or
    /// malformed (itself a `VL0xx` finding — see `rules::syntax`).
    pub version: Option<VersionPragma>,
    pub items: Vec<TopLevel>,
}

#[derive(Debug, Clone)]
pub enum TopLevel {
    Import(ImportDecl),
    Include(IncludeDecl),
    Backend(BackendDecl),
    Probe(ProbeDecl),
    Acl(AclDecl),
    Sub(SubDecl),
    Unused(UnusedDecl),
    /// Recovered top-level garbage — parsing resumed at the next `;`/`}`.
    Error(Span),
}

#[derive(Debug, Clone)]
pub struct ImportDecl {
    pub name: String,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct IncludeDecl {
    pub path: String,
    pub is_glob: bool,
    pub span: Span,
}

/// A `.field = value;` entry inside a `backend`/`probe` body.
#[derive(Debug, Clone)]
pub struct FieldAssign {
    pub name: String,
    pub name_span: Span,
    pub value: Expr,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct BackendDecl {
    pub name: String,
    pub name_span: Span,
    pub fields: Vec<FieldAssign>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct ProbeDecl {
    pub name: String,
    pub name_span: Span,
    pub fields: Vec<FieldAssign>,
    pub span: Span,
}

/// One entry in an `acl` body: an optional `!` negation and a `"host/cidr"`
/// literal (the CIDR suffix, if any, is left embedded in `value`/parsed
/// separately by a future rule — not needed by any check that exists yet).
#[derive(Debug, Clone)]
pub struct AclEntry {
    pub negated: bool,
    pub value: String,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct AclDecl {
    pub name: String,
    pub name_span: Span,
    pub entries: Vec<AclEntry>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct UnusedDecl {
    pub name: String,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct SubDecl {
    pub name: String,
    pub name_span: Span,
    pub body: Block,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssignOp {
    Assign,
    AddAssign,
    SubAssign,
    MulAssign,
    DivAssign,
}

#[derive(Debug, Clone)]
pub struct ReturnAction {
    pub name: String,
    pub name_span: Span,
    pub args: Vec<Expr>,
}

#[derive(Debug, Clone)]
pub enum Stmt {
    Set {
        lhs: Expr,
        op: AssignOp,
        rhs: Expr,
        span: Span,
    },
    Unset {
        var: Expr,
        span: Span,
    },
    If {
        /// `(condition, body)` pairs — the leading `if` and every
        /// `elseif`/`elsif`/`elif`/`else if` branch, in source order.
        branches: Vec<(Expr, Block)>,
        else_: Option<Block>,
        span: Span,
    },
    Call {
        sub: String,
        sub_span: Span,
        span: Span,
    },
    Return {
        action: Option<ReturnAction>,
        span: Span,
    },
    /// `new name = ctor(...);` — VCL objects are only constructible inside
    /// `vcl_init`; that constraint is a rule (`VL2xx`), not a parser rule.
    New {
        name: String,
        name_span: Span,
        ctor: Expr,
        span: Span,
    },
    /// A bare expression statement — rare, e.g. a VMOD call for side effect.
    Expr(Expr),
    /// Recovered malformed statement — parsing resumed at the next `;` or the
    /// enclosing block's `}`.
    Error(Span),
}

impl Stmt {
    pub fn span(&self) -> Span {
        match self {
            Stmt::Set { span, .. }
            | Stmt::Unset { span, .. }
            | Stmt::If { span, .. }
            | Stmt::Call { span, .. }
            | Stmt::Return { span, .. }
            | Stmt::New { span, .. }
            | Stmt::Error(span) => *span,
            Stmt::Expr(e) => e.span(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOpKind {
    Or,
    And,
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
    Match,
    NotMatch,
    Add,
    Sub,
    Mul,
    Div,
    Mod,
}

#[derive(Debug, Clone)]
pub enum Expr {
    /// A bare identifier or dotted variable path, e.g. `req.http.X-Foo`,
    /// joined into one string. Whether this is a read or a write is
    /// determined by the statement it appears in, not by the AST node —
    /// see `rules::var_scope`.
    Ident(String, Span),
    Str(String, Span),
    Number(f64, Span),
    /// Raw text of a duration literal (e.g. `"1.5s"`); no rule needs the
    /// parsed numeric value yet.
    Duration(String, Span),
    Bool(bool, Span),
    /// A call to a built-in function or VMOD method, e.g. `hash_data(...)`,
    /// `directors.round_robin()`. `name` is the full dotted callee path.
    Call(String, Vec<Expr>, Span),
    BinOp(Box<Expr>, BinOpKind, Box<Expr>, Span),
    Not(Box<Expr>, Span),
    Neg(Box<Expr>, Span),
    /// Recovered malformed expression.
    Error(Span),
}

/// Visit every statement in `block`, including those nested inside `if`/
/// `elseif`/`else` branches. A small utility shared by rules that need to
/// find something (a `return`, a variable access) regardless of nesting —
/// see `rules::return_actions` and `rules::var_scope`.
pub fn walk_stmts<'a>(block: &'a Block, f: &mut impl FnMut(&'a Stmt)) {
    for stmt in &block.stmts {
        f(stmt);
        if let Stmt::If {
            branches, else_, ..
        } = stmt
        {
            for (_, body) in branches {
                walk_stmts(body, f);
            }
            if let Some(body) = else_ {
                walk_stmts(body, f);
            }
        }
    }
}

/// Visit every `Expr::Ident` in `expr`'s tree, however deeply nested inside
/// calls/operators. Does *not* visit `Expr::Call`'s own callee name — a
/// function/VMOD-method name is not a variable access.
pub fn walk_expr_idents<'a>(expr: &'a Expr, f: &mut impl FnMut(&'a str, Span)) {
    match expr {
        Expr::Ident(name, span) => f(name, *span),
        Expr::Call(_, args, _) => {
            for a in args {
                walk_expr_idents(a, f);
            }
        }
        Expr::BinOp(l, _, r, _) => {
            walk_expr_idents(l, f);
            walk_expr_idents(r, f);
        }
        Expr::Not(inner, _) | Expr::Neg(inner, _) => walk_expr_idents(inner, f),
        Expr::Str(_, _)
        | Expr::Number(_, _)
        | Expr::Duration(_, _)
        | Expr::Bool(_, _)
        | Expr::Error(_) => {}
    }
}

impl Expr {
    pub fn span(&self) -> Span {
        match self {
            Expr::Ident(_, s)
            | Expr::Str(_, s)
            | Expr::Number(_, s)
            | Expr::Duration(_, s)
            | Expr::Bool(_, s)
            | Expr::Call(_, _, s)
            | Expr::BinOp(_, _, _, s)
            | Expr::Not(_, s)
            | Expr::Neg(_, s)
            | Expr::Error(s) => *s,
        }
    }
}

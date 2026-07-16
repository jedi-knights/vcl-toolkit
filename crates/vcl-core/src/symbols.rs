//! Single-pass symbol table: every `backend`/`probe`/`acl`/`sub`/`import`
//! declaration, plus enough reference information (which names are read as
//! bare identifiers anywhere, and every `call` target) for the `VL1xx` rules
//! to detect undefined references, duplicates, and unused declarations
//! without re-walking the AST themselves.
//!
//! This module only *collects* — it makes no severity or correctness
//! judgment. That judgment lives in `rules::symbols`, mirroring nasm-lint's
//! own split between `symbols.rs` (the table) and `rules/labels.rs` (the
//! checks that consume it).

use std::collections::HashSet;

use crate::ast::{Block, Expr, Program, Stmt, TopLevel};
use crate::builtins::subs::BuiltinSub;
use crate::diagnostics::Span;

#[derive(Debug, Clone)]
pub struct Decl {
    pub name: String,
    pub name_span: Span,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct SubSymbol {
    pub name: String,
    pub name_span: Span,
    pub span: Span,
    pub is_builtin: bool,
}

#[derive(Debug, Clone, Default)]
pub struct SymbolTable {
    pub backends: Vec<Decl>,
    pub probes: Vec<Decl>,
    pub acls: Vec<Decl>,
    pub subs: Vec<SubSymbol>,
    pub imports: Vec<Decl>,
    /// Names covered by an `unused name;` suppression statement.
    pub unused_suppressed: HashSet<String>,
    /// Every distinct identifier text seen as a bare `Expr::Ident` anywhere
    /// in the program (statement bodies and backend/probe field values).
    /// Used to decide whether a backend/probe/acl declaration is referenced.
    pub ident_refs: HashSet<String>,
    /// Every `call target;` target name, with the span of the call site.
    pub call_targets: Vec<(String, Span)>,
}

impl SymbolTable {
    pub fn find_sub(&self, name: &str) -> Option<&SubSymbol> {
        self.subs.iter().find(|s| s.name == name)
    }
}

pub fn resolve(program: &Program) -> SymbolTable {
    let mut table = SymbolTable::default();

    for item in &program.items {
        match item {
            TopLevel::Backend(b) => table.backends.push(Decl {
                name: b.name.clone(),
                name_span: b.name_span,
                span: b.span,
            }),
            TopLevel::Probe(p) => table.probes.push(Decl {
                name: p.name.clone(),
                name_span: p.name_span,
                span: p.span,
            }),
            TopLevel::Acl(a) => table.acls.push(Decl {
                name: a.name.clone(),
                name_span: a.name_span,
                span: a.span,
            }),
            TopLevel::Sub(s) => table.subs.push(SubSymbol {
                name: s.name.clone(),
                name_span: s.name_span,
                span: s.span,
                is_builtin: BuiltinSub::from_name(&s.name).is_some(),
            }),
            TopLevel::Import(i) => table.imports.push(Decl {
                name: i.name.clone(),
                name_span: i.span,
                span: i.span,
            }),
            TopLevel::Unused(u) => {
                table.unused_suppressed.insert(u.name.clone());
            }
            TopLevel::Include(_) | TopLevel::Error(_) => {}
        }
    }

    for item in &program.items {
        match item {
            TopLevel::Backend(b) => {
                for f in &b.fields {
                    collect_expr_refs(&f.value, &mut table.ident_refs);
                }
            }
            TopLevel::Probe(p) => {
                for f in &p.fields {
                    collect_expr_refs(&f.value, &mut table.ident_refs);
                }
            }
            TopLevel::Sub(s) => {
                collect_block_refs(&s.body, &mut table.ident_refs, &mut table.call_targets);
            }
            _ => {}
        }
    }

    table
}

fn collect_block_refs(block: &Block, refs: &mut HashSet<String>, calls: &mut Vec<(String, Span)>) {
    for stmt in &block.stmts {
        collect_stmt_refs(stmt, refs, calls);
    }
}

fn collect_stmt_refs(stmt: &Stmt, refs: &mut HashSet<String>, calls: &mut Vec<(String, Span)>) {
    match stmt {
        Stmt::Set { lhs, rhs, .. } => {
            collect_expr_refs(lhs, refs);
            collect_expr_refs(rhs, refs);
        }
        Stmt::Unset { var, .. } => collect_expr_refs(var, refs),
        Stmt::If {
            branches, else_, ..
        } => {
            for (cond, body) in branches {
                collect_expr_refs(cond, refs);
                collect_block_refs(body, refs, calls);
            }
            if let Some(body) = else_ {
                collect_block_refs(body, refs, calls);
            }
        }
        Stmt::Call { sub, sub_span, .. } => calls.push((sub.clone(), *sub_span)),
        Stmt::Return { action, .. } => {
            if let Some(action) = action {
                for arg in &action.args {
                    collect_expr_refs(arg, refs);
                }
            }
        }
        Stmt::New { ctor, .. } => collect_expr_refs(ctor, refs),
        Stmt::Expr(e) => collect_expr_refs(e, refs),
        Stmt::Error(_) => {}
    }
}

fn collect_expr_refs(expr: &Expr, refs: &mut HashSet<String>) {
    match expr {
        Expr::Ident(name, _) => {
            refs.insert(name.clone());
        }
        Expr::Call(name, args, _) => {
            refs.insert(name.clone());
            for arg in args {
                collect_expr_refs(arg, refs);
            }
        }
        Expr::BinOp(l, _, r, _) => {
            collect_expr_refs(l, refs);
            collect_expr_refs(r, refs);
        }
        Expr::Not(inner, _) | Expr::Neg(inner, _) => collect_expr_refs(inner, refs),
        Expr::Str(_, _)
        | Expr::Number(_, _)
        | Expr::Duration(_, _)
        | Expr::Bool(_, _)
        | Expr::Error(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse;

    #[test]
    fn collects_declarations() {
        let program = parse(
            "backend default { .host = \"127.0.0.1\"; }\nacl local { \"localhost\"; }\nsub vcl_recv { return (pass); }\n",
        );
        let table = resolve(&program);
        assert_eq!(table.backends.len(), 1);
        assert_eq!(table.acls.len(), 1);
        assert_eq!(table.subs.len(), 1);
        assert!(table.subs[0].is_builtin);
    }

    #[test]
    fn tracks_references_and_call_targets() {
        let program = parse(
            "acl local { \"localhost\"; }\nsub helper { return; }\nsub vcl_recv {\n if (client.ip ~ local) {\n call helper;\n }\n return (pass);\n}\n",
        );
        let table = resolve(&program);
        assert!(table.ident_refs.contains("local"));
        assert_eq!(table.call_targets.len(), 1);
        assert_eq!(table.call_targets[0].0, "helper");
    }

    #[test]
    fn unused_statement_is_recorded() {
        let program = parse("backend b1 { .host = \"x\"; }\nunused b1;\n");
        let table = resolve(&program);
        assert!(table.unused_suppressed.contains("b1"));
    }
}

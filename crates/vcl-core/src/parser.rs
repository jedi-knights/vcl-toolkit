//! Hand-rolled recursive-descent parser for VCL.
//!
//! VCL is block-structured, not line-oriented, so the recovery unit nasm-lint
//! uses (a malformed *line* becomes `LineBody::Error`) doesn't apply here.
//! Instead, **brace depth is the panic-mode recovery anchor**: when a
//! statement or top-level item doesn't parse, [`Parser::skip_to_recovery_point`]
//! skips forward — tracking `{`/`}` balance — until it has consumed a
//! semicolon at the current depth or a matching closing brace, then parsing
//! resumes. A malformed construct becomes an `Error` node with a span rather
//! than aborting the rest of the file.
//!
//! Every recovery path is guaranteed to consume at least one token, which is
//! what keeps every parsing loop in this module terminating even on
//! pathological input — see the module tests for adversarial cases (a lone
//! `}`, an unterminated `sub`, garbage at top level).

use crate::ast::*;
use crate::diagnostics::Span;
use crate::lexer::{tokenize, Token, TokenKind};

/// Parse `source` into a [`Program`]. Never panics and never aborts early —
/// malformed input degrades to `Error` nodes so the rest of the file is still
/// analyzed.
pub fn parse(source: &str) -> Program {
    let tokens: Vec<Token> = tokenize(source)
        .into_iter()
        .filter(|t| !t.is_trivia())
        .collect();
    let mut parser = Parser { tokens, pos: 0 };
    parser.parse_program()
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn is_at_end(&self) -> bool {
        self.pos >= self.tokens.len()
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn peek_kind(&self) -> Option<TokenKind> {
        self.peek().map(|t| t.kind)
    }

    fn at_kind(&self, kind: TokenKind) -> bool {
        self.peek_kind() == Some(kind)
    }

    fn is_ident(&self, text: &str) -> bool {
        matches!(self.peek(), Some(t) if t.kind == TokenKind::Ident && t.text == text)
    }

    fn is_operator(&self, text: &str) -> bool {
        matches!(self.peek(), Some(t) if t.kind == TokenKind::Operator && t.text == text)
    }

    /// Consume and return the current token. Safe at end of input: returns a
    /// synthetic, zero-width token without advancing past the token list, so
    /// callers never need to guard every call with `is_at_end`.
    fn bump(&mut self) -> Token {
        if let Some(t) = self.tokens.get(self.pos).cloned() {
            self.pos += 1;
            t
        } else {
            let span = self
                .tokens
                .last()
                .map(|t| Span::point(t.span.line, t.span.end_column))
                .unwrap_or_else(|| Span::point(1, 1));
            Token {
                kind: TokenKind::Unknown,
                text: String::new(),
                span,
            }
        }
    }

    fn eat(&mut self, kind: TokenKind) -> bool {
        if self.at_kind(kind) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn cur_span(&self) -> Span {
        self.peek().map(|t| t.span).unwrap_or_else(|| {
            self.tokens
                .last()
                .map(|t| t.span)
                .unwrap_or(Span::point(1, 1))
        })
    }

    /// Panic-mode recovery: skip forward, tracking brace depth, until a `;`
    /// at depth 0 is consumed or a matching `}` is consumed. Stops (without
    /// consuming) if the very next token is a `}` at depth 0 — that brace
    /// belongs to the *enclosing* block/loop, which must see it to terminate
    /// normally. Always consumes at least one token unless the caller is
    /// already sitting on that enclosing `}` or at end of input.
    fn skip_to_recovery_point(&mut self) -> Span {
        let start = self.cur_span();
        let mut end = start;
        let mut depth: i32 = 0;
        loop {
            if self.is_at_end() {
                break;
            }
            match self.peek_kind() {
                Some(TokenKind::RBrace) if depth == 0 => break,
                Some(TokenKind::LBrace) => {
                    depth += 1;
                    end = self.bump().span;
                }
                Some(TokenKind::RBrace) => {
                    depth -= 1;
                    end = self.bump().span;
                    if depth == 0 {
                        break;
                    }
                }
                Some(TokenKind::Semi) if depth == 0 => {
                    end = self.bump().span;
                    break;
                }
                _ => {
                    end = self.bump().span;
                }
            }
        }
        Span::range(start.line, start.column, end.end_column)
    }

    fn skip_flags_until(&mut self, kind: TokenKind) {
        while !self.is_at_end() && !self.at_kind(kind) {
            self.bump();
        }
    }

    // ---- top level -----------------------------------------------------

    fn parse_program(&mut self) -> Program {
        let version = self.parse_version_pragma();
        let mut items = Vec::new();
        while !self.is_at_end() {
            items.push(self.parse_top_level());
        }
        Program { version, items }
    }

    /// `vcl X.Y;` — the mandatory first statement. Both `major` and `minor`
    /// come from one `Number` token (`"4.1"` lexes as a single token), so
    /// this either parses cleanly or the pragma is absent/malformed —
    /// there's no partial-credit case to recover from token-by-token.
    fn parse_version_pragma(&mut self) -> Option<VersionPragma> {
        if !self.is_ident("vcl") {
            return None;
        }
        let start = self.cur_span();
        self.bump(); // "vcl"
        let num_tok = self.at_kind(TokenKind::Number).then(|| self.bump());
        self.eat(TokenKind::Semi);
        let num_tok = num_tok?;
        let mut parts = num_tok.text.splitn(2, '.');
        let major: u32 = parts.next()?.parse().ok()?;
        let minor: u32 = parts.next().unwrap_or("0").parse().ok()?;
        Some(VersionPragma {
            major,
            minor,
            span: Span::range(start.line, start.column, num_tok.span.end_column),
        })
    }

    fn parse_top_level(&mut self) -> TopLevel {
        if self.at_kind(TokenKind::RBrace) {
            // A stray closing brace with no enclosing top-level construct.
            // `skip_to_recovery_point`'s "leave the enclosing `}` for the
            // caller" rule assumes a caller (a `parse_block` loop) is
            // waiting for it — at the true top level nothing is, so that
            // rule would stall here forever. Just consume it as garbage.
            let t = self.bump();
            return TopLevel::Error(t.span);
        }
        if let Some(t) = self.peek() {
            if t.kind == TokenKind::Ident {
                return match t.text.as_str() {
                    "import" => self.parse_import(),
                    "include" => self.parse_include(),
                    "backend" => self.parse_backend(),
                    "probe" => self.parse_probe(),
                    "acl" => self.parse_acl(),
                    "sub" => self.parse_sub(),
                    "unused" => self.parse_unused(),
                    _ => TopLevel::Error(self.skip_to_recovery_point()),
                };
            }
        }
        TopLevel::Error(self.skip_to_recovery_point())
    }

    fn parse_import(&mut self) -> TopLevel {
        let start = self.cur_span();
        self.bump(); // "import"
        if !self.at_kind(TokenKind::Ident) {
            return TopLevel::Error(Span::range(
                start.line,
                start.column,
                self.skip_to_recovery_point().end_column,
            ));
        }
        let name_tok = self.bump();
        self.skip_flags_until(TokenKind::Semi);
        let end = self.cur_span();
        self.eat(TokenKind::Semi);
        TopLevel::Import(ImportDecl {
            name: name_tok.text,
            span: Span::range(start.line, start.column, end.end_column),
        })
    }

    fn parse_include(&mut self) -> TopLevel {
        let start = self.cur_span();
        self.bump(); // "include"
        let is_glob = if self.is_operator("+") {
            self.bump();
            self.is_ident("glob") && {
                self.bump();
                true
            }
        } else {
            false
        };
        if !self.at_kind(TokenKind::Str) {
            return TopLevel::Error(Span::range(
                start.line,
                start.column,
                self.skip_to_recovery_point().end_column,
            ));
        }
        let path_tok = self.bump();
        let end = self.cur_span();
        self.eat(TokenKind::Semi);
        TopLevel::Include(IncludeDecl {
            path: strip_quotes(&path_tok.text),
            is_glob,
            span: Span::range(start.line, start.column, end.end_column),
        })
    }

    fn parse_backend(&mut self) -> TopLevel {
        let start = self.cur_span();
        self.bump(); // "backend"
        let (name, name_span) = self.expect_name();
        let (fields, body_span) = self.parse_field_body();
        TopLevel::Backend(BackendDecl {
            name,
            name_span,
            fields,
            span: Span::range(start.line, start.column, body_span.end_column),
        })
    }

    fn parse_probe(&mut self) -> TopLevel {
        let start = self.cur_span();
        self.bump(); // "probe"
        let (name, name_span) = self.expect_name();
        let (fields, body_span) = self.parse_field_body();
        TopLevel::Probe(ProbeDecl {
            name,
            name_span,
            fields,
            span: Span::range(start.line, start.column, body_span.end_column),
        })
    }

    fn parse_acl(&mut self) -> TopLevel {
        let start = self.cur_span();
        self.bump(); // "acl"
        let (name, name_span) = self.expect_name();
        // Feature flags (`+log`, `-pedantic`, `+fold(+report)`, ...) between
        // the name and the body are skipped wholesale — no rule inspects them
        // yet, and skipping keeps the parser correct without a full grammar
        // for the flag mini-language.
        self.skip_flags_until(TokenKind::LBrace);
        let (entries, body_span) = self.parse_acl_body();
        TopLevel::Acl(AclDecl {
            name,
            name_span,
            entries,
            span: Span::range(start.line, start.column, body_span.end_column),
        })
    }

    fn parse_sub(&mut self) -> TopLevel {
        let start = self.cur_span();
        self.bump(); // "sub"
        let (name, name_span) = self.expect_name();
        let body = self.parse_block();
        TopLevel::Sub(SubDecl {
            name,
            name_span,
            span: Span::range(start.line, start.column, body.span.end_column),
            body,
        })
    }

    fn parse_unused(&mut self) -> TopLevel {
        let start = self.cur_span();
        self.bump(); // "unused"
        let (name, _) = self.expect_name();
        let end = self.cur_span();
        self.eat(TokenKind::Semi);
        TopLevel::Unused(UnusedDecl {
            name,
            span: Span::range(start.line, start.column, end.end_column),
        })
    }

    /// A declaration name: an `Ident`, or a recovery-produced empty string
    /// with the current span if one isn't there.
    fn expect_name(&mut self) -> (String, Span) {
        if self.at_kind(TokenKind::Ident) {
            let t = self.bump();
            (t.text, t.span)
        } else {
            (String::new(), self.cur_span())
        }
    }

    fn parse_field_body(&mut self) -> (Vec<FieldAssign>, Span) {
        let start = self.cur_span();
        self.eat(TokenKind::LBrace);
        let mut fields = Vec::new();
        while !self.is_at_end() && !self.at_kind(TokenKind::RBrace) {
            if self.at_kind(TokenKind::Dot) {
                let dot_span = self.cur_span();
                self.bump(); // '.'
                if self.at_kind(TokenKind::Ident) {
                    let name_tok = self.bump();
                    if self.is_operator("=") {
                        self.bump();
                        let value = self.parse_expr();
                        let end = self.cur_span();
                        self.eat(TokenKind::Semi);
                        fields.push(FieldAssign {
                            name: name_tok.text,
                            name_span: name_tok.span,
                            value,
                            span: Span::range(dot_span.line, dot_span.column, end.end_column),
                        });
                        continue;
                    }
                }
            }
            self.skip_to_recovery_point();
        }
        let end = self.cur_span();
        self.eat(TokenKind::RBrace);
        (
            fields,
            Span::range(start.line, start.column, end.end_column),
        )
    }

    fn parse_acl_body(&mut self) -> (Vec<AclEntry>, Span) {
        let start = self.cur_span();
        self.eat(TokenKind::LBrace);
        let mut entries = Vec::new();
        while !self.is_at_end() && !self.at_kind(TokenKind::RBrace) {
            let entry_start = self.cur_span();
            let negated = if self.is_operator("!") {
                self.bump();
                true
            } else {
                false
            };
            if self.at_kind(TokenKind::Str) {
                let str_tok = self.bump();
                if self.is_operator("/") {
                    self.bump();
                    self.eat(TokenKind::Number);
                }
                let end = self.cur_span();
                self.eat(TokenKind::Semi);
                entries.push(AclEntry {
                    negated,
                    value: strip_quotes(&str_tok.text),
                    span: Span::range(entry_start.line, entry_start.column, end.end_column),
                });
            } else {
                self.skip_to_recovery_point();
            }
        }
        let end = self.cur_span();
        self.eat(TokenKind::RBrace);
        (
            entries,
            Span::range(start.line, start.column, end.end_column),
        )
    }

    // ---- statements ------------------------------------------------------

    fn parse_block(&mut self) -> Block {
        let start = self.cur_span();
        self.eat(TokenKind::LBrace);
        let mut stmts = Vec::new();
        while !self.is_at_end() && !self.at_kind(TokenKind::RBrace) {
            stmts.push(self.parse_stmt());
        }
        let end = self.cur_span();
        self.eat(TokenKind::RBrace);
        Block {
            stmts,
            span: Span::range(start.line, start.column, end.end_column),
        }
    }

    fn parse_stmt(&mut self) -> Stmt {
        if let Some(t) = self.peek() {
            if t.kind == TokenKind::Ident {
                return match t.text.as_str() {
                    "set" => self.parse_set(),
                    "unset" => self.parse_unset(),
                    "if" => self.parse_if(),
                    "call" => self.parse_call(),
                    "return" => self.parse_return(),
                    "new" => self.parse_new(),
                    _ => self.parse_expr_stmt(),
                };
            }
        }
        self.parse_expr_stmt()
    }

    fn parse_lvalue(&mut self) -> Expr {
        if self.at_kind(TokenKind::Ident) {
            let (name, span) = self.parse_dotted_path();
            Expr::Ident(name, span)
        } else {
            Expr::Error(self.skip_to_recovery_point())
        }
    }

    fn parse_set(&mut self) -> Stmt {
        let start = self.cur_span();
        self.bump(); // "set"
        let lhs = self.parse_lvalue();
        let op = self.peek().and_then(|t| {
            if t.kind != TokenKind::Operator {
                return None;
            }
            match t.text.as_str() {
                "=" => Some(AssignOp::Assign),
                "+=" => Some(AssignOp::AddAssign),
                "-=" => Some(AssignOp::SubAssign),
                "*=" => Some(AssignOp::MulAssign),
                "/=" => Some(AssignOp::DivAssign),
                _ => None,
            }
        });
        let Some(op) = op else {
            let span = self.skip_to_recovery_point();
            return Stmt::Error(Span::range(start.line, start.column, span.end_column));
        };
        self.bump(); // the assignment operator
        let rhs = self.parse_expr();
        let end = self.cur_span();
        self.eat(TokenKind::Semi);
        Stmt::Set {
            lhs,
            op,
            rhs,
            span: Span::range(start.line, start.column, end.end_column),
        }
    }

    fn parse_unset(&mut self) -> Stmt {
        let start = self.cur_span();
        self.bump(); // "unset"
        let var = self.parse_lvalue();
        let end = self.cur_span();
        self.eat(TokenKind::Semi);
        Stmt::Unset {
            var,
            span: Span::range(start.line, start.column, end.end_column),
        }
    }

    /// `elseif`/`elsif`/`elif` are single identifiers; `else if` is two.
    fn at_else_if(&self) -> bool {
        if matches!(self.peek(), Some(t) if t.kind == TokenKind::Ident && matches!(t.text.as_str(), "elseif" | "elsif" | "elif"))
        {
            return true;
        }
        if self.is_ident("else") {
            return matches!(self.tokens.get(self.pos + 1), Some(t) if t.kind == TokenKind::Ident && t.text == "if");
        }
        false
    }

    fn parse_if(&mut self) -> Stmt {
        let start = self.cur_span();
        self.bump(); // "if"
        let mut branches = vec![self.parse_if_head()];
        while self.at_else_if() {
            if self.is_ident("else") {
                self.bump(); // "else"
            }
            self.bump(); // "elseif" | "elsif" | "elif" | "if"
            branches.push(self.parse_if_head());
        }
        let else_ = if self.is_ident("else") {
            self.bump();
            Some(self.parse_block())
        } else {
            None
        };
        let end = else_
            .as_ref()
            .map(|b| b.span)
            .or_else(|| branches.last().map(|(_, b)| b.span))
            .unwrap_or(start);
        Stmt::If {
            branches,
            else_,
            span: Span::range(start.line, start.column, end.end_column),
        }
    }

    /// Parses `( condition ) { block }` — shared by `if` and every
    /// `elseif`/`elsif`/`elif`/`else if` branch.
    fn parse_if_head(&mut self) -> (Expr, Block) {
        self.eat(TokenKind::LParen);
        let cond = self.parse_expr();
        self.eat(TokenKind::RParen);
        let block = self.parse_block();
        (cond, block)
    }

    fn parse_call(&mut self) -> Stmt {
        let start = self.cur_span();
        self.bump(); // "call"
        let (sub, sub_span) = self.expect_name();
        let end = self.cur_span();
        self.eat(TokenKind::Semi);
        Stmt::Call {
            sub,
            sub_span,
            span: Span::range(start.line, start.column, end.end_column),
        }
    }

    fn parse_return(&mut self) -> Stmt {
        let start = self.cur_span();
        self.bump(); // "return"
        if !self.eat(TokenKind::LParen) {
            let end = self.cur_span();
            self.eat(TokenKind::Semi);
            return Stmt::Return {
                action: None,
                span: Span::range(start.line, start.column, end.end_column),
            };
        }
        let action = if self.at_kind(TokenKind::RParen) {
            None
        } else {
            let (name, name_span) = self.expect_name();
            let args = if self.eat(TokenKind::LParen) {
                let args = self.parse_expr_list(TokenKind::RParen);
                self.eat(TokenKind::RParen);
                args
            } else {
                Vec::new()
            };
            Some(ReturnAction {
                name,
                name_span,
                args,
            })
        };
        self.eat(TokenKind::RParen);
        let end = self.cur_span();
        self.eat(TokenKind::Semi);
        Stmt::Return {
            action,
            span: Span::range(start.line, start.column, end.end_column),
        }
    }

    fn parse_new(&mut self) -> Stmt {
        let start = self.cur_span();
        self.bump(); // "new"
        let (name, name_span) = self.expect_name();
        if !self.is_operator("=") {
            let span = self.skip_to_recovery_point();
            return Stmt::Error(Span::range(start.line, start.column, span.end_column));
        }
        self.bump(); // "="
        let ctor = self.parse_expr();
        let end = self.cur_span();
        self.eat(TokenKind::Semi);
        Stmt::New {
            name,
            name_span,
            ctor,
            span: Span::range(start.line, start.column, end.end_column),
        }
    }

    fn parse_expr_stmt(&mut self) -> Stmt {
        let expr = self.parse_expr();
        if matches!(expr, Expr::Error(_)) {
            return Stmt::Error(expr.span());
        }
        self.eat(TokenKind::Semi);
        Stmt::Expr(expr)
    }

    // ---- expressions (precedence climbing) -------------------------------

    fn parse_expr(&mut self) -> Expr {
        self.parse_or()
    }

    fn parse_or(&mut self) -> Expr {
        let mut left = self.parse_and();
        while self.is_operator("||") {
            self.bump();
            let right = self.parse_and();
            let span = Span::range(
                left.span().line,
                left.span().column,
                right.span().end_column,
            );
            left = Expr::BinOp(Box::new(left), BinOpKind::Or, Box::new(right), span);
        }
        left
    }

    fn parse_and(&mut self) -> Expr {
        let mut left = self.parse_equality();
        while self.is_operator("&&") {
            self.bump();
            let right = self.parse_equality();
            let span = Span::range(
                left.span().line,
                left.span().column,
                right.span().end_column,
            );
            left = Expr::BinOp(Box::new(left), BinOpKind::And, Box::new(right), span);
        }
        left
    }

    fn parse_equality(&mut self) -> Expr {
        let mut left = self.parse_additive();
        loop {
            let kind = match self.peek() {
                Some(t) if t.kind == TokenKind::Operator => match t.text.as_str() {
                    "==" => Some(BinOpKind::Eq),
                    "!=" => Some(BinOpKind::Ne),
                    "<=" => Some(BinOpKind::Le),
                    ">=" => Some(BinOpKind::Ge),
                    "<" => Some(BinOpKind::Lt),
                    ">" => Some(BinOpKind::Gt),
                    "~" => Some(BinOpKind::Match),
                    "!~" => Some(BinOpKind::NotMatch),
                    _ => None,
                },
                _ => None,
            };
            let Some(kind) = kind else { break };
            self.bump();
            let right = self.parse_additive();
            let span = Span::range(
                left.span().line,
                left.span().column,
                right.span().end_column,
            );
            left = Expr::BinOp(Box::new(left), kind, Box::new(right), span);
        }
        left
    }

    fn parse_additive(&mut self) -> Expr {
        let mut left = self.parse_multiplicative();
        loop {
            let kind = match self.peek() {
                Some(t) if t.kind == TokenKind::Operator && t.text == "+" => Some(BinOpKind::Add),
                Some(t) if t.kind == TokenKind::Operator && t.text == "-" => Some(BinOpKind::Sub),
                _ => None,
            };
            let Some(kind) = kind else { break };
            self.bump();
            let right = self.parse_multiplicative();
            let span = Span::range(
                left.span().line,
                left.span().column,
                right.span().end_column,
            );
            left = Expr::BinOp(Box::new(left), kind, Box::new(right), span);
        }
        left
    }

    fn parse_multiplicative(&mut self) -> Expr {
        let mut left = self.parse_unary();
        loop {
            let kind = match self.peek() {
                Some(t) if t.kind == TokenKind::Operator && t.text == "*" => Some(BinOpKind::Mul),
                Some(t) if t.kind == TokenKind::Operator && t.text == "/" => Some(BinOpKind::Div),
                Some(t) if t.kind == TokenKind::Operator && t.text == "%" => Some(BinOpKind::Mod),
                _ => None,
            };
            let Some(kind) = kind else { break };
            self.bump();
            let right = self.parse_unary();
            let span = Span::range(
                left.span().line,
                left.span().column,
                right.span().end_column,
            );
            left = Expr::BinOp(Box::new(left), kind, Box::new(right), span);
        }
        left
    }

    fn parse_unary(&mut self) -> Expr {
        if self.is_operator("!") {
            let start = self.cur_span();
            self.bump();
            let operand = self.parse_unary();
            let span = Span::range(start.line, start.column, operand.span().end_column);
            return Expr::Not(Box::new(operand), span);
        }
        if self.is_operator("-") {
            let start = self.cur_span();
            self.bump();
            let operand = self.parse_unary();
            let span = Span::range(start.line, start.column, operand.span().end_column);
            return Expr::Neg(Box::new(operand), span);
        }
        self.parse_primary()
    }

    fn parse_primary(&mut self) -> Expr {
        match self.peek_kind() {
            Some(TokenKind::LParen) => {
                self.bump();
                let inner = self.parse_expr();
                self.eat(TokenKind::RParen);
                inner
            }
            Some(TokenKind::Str) => {
                let t = self.bump();
                Expr::Str(strip_quotes(&t.text), t.span)
            }
            Some(TokenKind::Number) => {
                let t = self.bump();
                let value = t.text.parse().unwrap_or(0.0);
                Expr::Number(value, t.span)
            }
            Some(TokenKind::Duration) => {
                let t = self.bump();
                Expr::Duration(t.text, t.span)
            }
            Some(TokenKind::Ident) => {
                let text = self.peek().unwrap().text.clone();
                if text == "true" || text == "false" {
                    let t = self.bump();
                    return Expr::Bool(text == "true", t.span);
                }
                let (name, span) = self.parse_dotted_path();
                if self.eat(TokenKind::LParen) {
                    let args = self.parse_expr_list(TokenKind::RParen);
                    let close = self.cur_span();
                    self.eat(TokenKind::RParen);
                    Expr::Call(
                        name,
                        args,
                        Span::range(span.line, span.column, close.end_column),
                    )
                } else {
                    Expr::Ident(name, span)
                }
            }
            _ => Expr::Error(self.skip_to_recovery_point()),
        }
    }

    fn parse_expr_list(&mut self, terminator: TokenKind) -> Vec<Expr> {
        let mut args = Vec::new();
        if self.at_kind(terminator) || self.is_at_end() {
            return args;
        }
        loop {
            args.push(self.parse_expr());
            if self.at_kind(TokenKind::Comma) {
                self.bump();
                continue;
            }
            break;
        }
        args
    }

    /// A dotted identifier path (`req.http.X-Forwarded-For`, `directors.round_robin`),
    /// joined into one string. The lexer tokenizes `.` separately from
    /// `Ident`, so this is the one place that reassembles a path — used by
    /// both lvalues and primary expressions so the two never drift apart.
    fn parse_dotted_path(&mut self) -> (String, Span) {
        let first = self.bump();
        let mut text = first.text;
        let mut end_span = first.span;
        while self.at_kind(TokenKind::Dot) {
            let is_ident_after =
                matches!(self.tokens.get(self.pos + 1), Some(t) if t.kind == TokenKind::Ident);
            if !is_ident_after {
                break;
            }
            self.bump(); // '.'
            let seg = self.bump();
            text.push('.');
            text.push_str(&seg.text);
            end_span = seg.span;
        }
        (
            text,
            Span::range(first.span.line, first.span.column, end_span.end_column),
        )
    }
}

fn strip_quotes(text: &str) -> String {
    if let Some(inner) = text.strip_prefix("{\"").and_then(|s| s.strip_suffix("\"}")) {
        inner.to_string()
    } else if let Some(inner) = text.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        inner.to_string()
    } else {
        text.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_version_pragma() {
        let program = parse("vcl 4.1;\n");
        let v = program.version.expect("pragma");
        assert_eq!((v.major, v.minor), (4, 1));
    }

    #[test]
    fn missing_pragma_is_none_not_a_panic() {
        let program = parse("sub vcl_recv { return (pass); }\n");
        assert!(program.version.is_none());
        assert_eq!(program.items.len(), 1);
    }

    #[test]
    fn parses_sub_with_return_action_and_arg() {
        let program = parse("vcl 4.1;\nsub vcl_recv {\n return (synth(200, \"ok\"));\n}\n");
        let TopLevel::Sub(sub) = &program.items[0] else {
            panic!("expected sub")
        };
        assert_eq!(sub.name, "vcl_recv");
        let Stmt::Return {
            action: Some(action),
            ..
        } = &sub.body.stmts[0]
        else {
            panic!("expected return with action")
        };
        assert_eq!(action.name, "synth");
        assert_eq!(action.args.len(), 2);
    }

    #[test]
    fn normalizes_all_else_if_spellings() {
        for spelling in ["elseif", "elsif", "elif"] {
            let src = format!(
                "sub s {{ if (a) {{ set x = 1; }} {} (b) {{ set x = 2; }} else {{ set x = 3; }} }}",
                spelling
            );
            let program = parse(&src);
            let TopLevel::Sub(sub) = &program.items[0] else {
                panic!()
            };
            let Stmt::If {
                branches, else_, ..
            } = &sub.body.stmts[0]
            else {
                panic!()
            };
            assert_eq!(
                branches.len(),
                2,
                "spelling {spelling} should produce 2 branches"
            );
            assert!(else_.is_some());
        }
        // Two-word "else if" form.
        let program = parse("sub s { if (a) { set x = 1; } else if (b) { set x = 2; } }");
        let TopLevel::Sub(sub) = &program.items[0] else {
            panic!()
        };
        let Stmt::If { branches, .. } = &sub.body.stmts[0] else {
            panic!()
        };
        assert_eq!(branches.len(), 2);
    }

    #[test]
    fn parses_dotted_variable_set() {
        let program = parse("sub s { set req.http.X-Forwarded-For = client.ip; }");
        let TopLevel::Sub(sub) = &program.items[0] else {
            panic!()
        };
        let Stmt::Set { lhs, rhs, .. } = &sub.body.stmts[0] else {
            panic!()
        };
        assert!(matches!(lhs, Expr::Ident(name, _) if name == "req.http.X-Forwarded-For"));
        assert!(matches!(rhs, Expr::Ident(name, _) if name == "client.ip"));
    }

    #[test]
    fn parses_backend_and_probe_fields() {
        let program = parse(
            "backend default {\n .host = \"127.0.0.1\";\n .port = \"8080\";\n}\nprobe healthy {\n .url = \"/health\";\n .interval = 5s;\n}\n",
        );
        let TopLevel::Backend(b) = &program.items[0] else {
            panic!()
        };
        assert_eq!(b.name, "default");
        assert_eq!(b.fields.len(), 2);
        assert_eq!(b.fields[0].name, "host");
        let TopLevel::Probe(p) = &program.items[1] else {
            panic!()
        };
        assert_eq!(p.fields.len(), 2);
    }

    #[test]
    fn parses_acl_with_negation_and_cidr() {
        let program = parse(
            "acl localnetwork {\n \"localhost\";\n \"192.0.2.0\"/24;\n ! \"192.0.2.23\";\n}\n",
        );
        let TopLevel::Acl(acl) = &program.items[0] else {
            panic!()
        };
        assert_eq!(acl.entries.len(), 3);
        assert!(!acl.entries[0].negated);
        assert_eq!(acl.entries[1].value, "192.0.2.0");
        assert!(acl.entries[2].negated);
    }

    #[test]
    fn parses_call_new_unset_and_import_include() {
        let program = parse(
            "import std;\ninclude \"other.vcl\";\nsub vcl_init {\n new b = directors.round_robin();\n}\nsub vcl_recv {\n unset req.http.Cookie;\n call custom_sub;\n}\n",
        );
        assert!(matches!(&program.items[0], TopLevel::Import(i) if i.name == "std"));
        assert!(
            matches!(&program.items[1], TopLevel::Include(i) if i.path == "other.vcl" && !i.is_glob)
        );
        let TopLevel::Sub(init) = &program.items[2] else {
            panic!()
        };
        assert!(matches!(&init.body.stmts[0], Stmt::New { name, .. } if name == "b"));
        let TopLevel::Sub(recv) = &program.items[3] else {
            panic!()
        };
        assert!(matches!(&recv.body.stmts[0], Stmt::Unset { .. }));
        assert!(matches!(&recv.body.stmts[1], Stmt::Call { sub, .. } if sub == "custom_sub"));
    }

    #[test]
    fn malformed_top_level_recovers_and_keeps_parsing() {
        let program = parse("this is garbage;\nsub vcl_recv { return (pass); }\n");
        assert!(matches!(program.items[0], TopLevel::Error(_)));
        assert!(matches!(&program.items[1], TopLevel::Sub(s) if s.name == "vcl_recv"));
    }

    #[test]
    fn lone_closing_brace_does_not_hang_the_parser() {
        // Pathological input: an unmatched '}' at top level. Recovery must
        // terminate (this test itself times out the whole suite if it loops).
        let program = parse("}\nsub vcl_recv { return (pass); }\n");
        assert!(matches!(&program.items[1], TopLevel::Sub(s) if s.name == "vcl_recv"));
    }

    #[test]
    fn unterminated_sub_does_not_hang_the_parser() {
        let program = parse("sub vcl_recv { set x = 1;");
        assert!(matches!(&program.items[0], TopLevel::Sub(_)));
    }

    #[test]
    fn parses_binary_operator_precedence() {
        let program = parse("sub s { if (a == 1 && b ~ c || !d) { return (pass); } }");
        let TopLevel::Sub(sub) = &program.items[0] else {
            panic!()
        };
        let Stmt::If { branches, .. } = &sub.body.stmts[0] else {
            panic!()
        };
        // Top-level operator must be Or (lowest precedence binds last/outermost).
        assert!(matches!(
            &branches[0].0,
            Expr::BinOp(_, BinOpKind::Or, _, _)
        ));
    }
}

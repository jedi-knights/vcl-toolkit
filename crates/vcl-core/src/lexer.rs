//! Tokenizer for VCL source.
//!
//! Unlike NASM (line-oriented, where newlines are significant tokens), VCL is
//! block-structured — statements and blocks span lines freely, and the
//! recovery boundary the parser cares about is brace balance, not line
//! breaks. So here, whitespace *including* newlines is insignificant and
//! skipped by the lexer; brace tracking is entirely the parser's job (see
//! `parser.rs`).
//!
//! A catch-all [`TokenKind::Unknown`] (lowest priority) means the lexer never
//! fails: every byte becomes a token, so a stray character degrades one token
//! rather than aborting the whole file — same totality guarantee nasm-lint's
//! lexer makes.
//!
//! Known pragmatic gap: triple-quoted strings (`"""..."""`) are not specially
//! lexed. Longest-match DFA tokenizers (logos) can't express "match up to the
//! *next* occurrence of `"""`" without lookahead, and VCL's own docs describe
//! triple-quoted strings as a rarely-used third string form (double-quoted and
//! the `{"..."}` long-string form, both handled below, cover the vast
//! majority of real VCL). A `"""`-delimited string degrades to several
//! `Unknown`/`Str` tokens rather than one clean token — noisy, not fatal.

use logos::Logos;

use crate::diagnostics::Span;

/// Lexical category of a token. Keywords (`sub`, `if`, `return`, built-in
/// subroutine names, etc.) are *all* [`TokenKind::Ident`]; disambiguating them
/// is the parser's job, exactly as nasm-lint treats mnemonics vs. labels.
#[derive(Logos, Debug, Clone, Copy, PartialEq, Eq)]
#[logos(skip r"[ \t\r\n\f]+")]
pub enum TokenKind {
    #[regex(r"//[^\n]*")]
    #[regex(r"#[^\n]*")]
    #[regex(r"/\*([^*]|\*[^/])*\*/")]
    Comment,

    #[token("{")]
    LBrace,
    #[token("}")]
    RBrace,
    #[token("(")]
    LParen,
    #[token(")")]
    RParen,
    #[token(";")]
    Semi,
    #[token(".")]
    Dot,
    #[token(",")]
    Comma,

    /// `req.http.X-Forwarded-For`, `sub-name`, `vcl_recv`, `true` — the parser
    /// tells identifiers, keywords, and dotted variable-path segments apart.
    #[regex(r"[A-Za-z][A-Za-z0-9_-]*")]
    Ident,

    /// Basic single-line double-quoted string, with backslash escapes.
    #[regex(r#""([^"\\\n]|\\.)*""#)]
    /// VCL's alternate "long string" form: `{"...multi-line..."}`. Same
    /// "careful alternation" idiom as the block-comment regex above — a
    /// content unit is a non-quote char, or a quote *not* immediately
    /// followed by `}` — so the closing `"}` is found correctly rather than
    /// a naive `[^}]*` overconsuming through it.
    #[regex(r#"\{"([^"]|"[^}])*"\}"#)]
    Str,

    /// A duration literal: a number followed immediately by a unit suffix.
    #[regex(r"[0-9]+(\.[0-9]+)?(ms|s|m|h|d|w|y)")]
    Duration,

    #[regex(r"==|!=|<=|>=|&&|\|\||\+=|-=|\*=|/=|!~|[=+\-*/%<>!~]")]
    Operator,

    #[regex(r"[0-9]+(\.[0-9]+)?")]
    Number,

    /// Any single character not matched above. Lowest priority so it only
    /// fires as a last resort; keeps lexing total.
    #[regex(r".", priority = 0)]
    Unknown,
}

/// A lexed token: its category, the exact source slice, and its 1-based span.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub text: String,
    pub span: Span,
}

impl Token {
    /// True for tokens that carry no syntactic meaning to the parser.
    pub fn is_trivia(&self) -> bool {
        matches!(self.kind, TokenKind::Comment)
    }
}

/// Advance a 1-based `(line, column)` position past `text`, which may itself
/// contain embedded newlines (a skipped whitespace gap, or a multi-line
/// comment/long-string token). Each character is visited exactly once across
/// the whole `tokenize` call — this function never rescans from a line start,
/// keeping the overall pass O(n) in source length.
fn advance(mut line: usize, mut col: usize, text: &str) -> (usize, usize) {
    for ch in text.chars() {
        if ch == '\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    (line, col)
}

/// Tokenize `source` into a flat token stream (comments included as trivia;
/// whitespace, including newlines, is not present as tokens at all).
pub fn tokenize(source: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut lexer = TokenKind::lexer(source);

    let mut line = 1usize;
    let mut col = 1usize;
    let mut last_end = 0usize; // byte offset just past the previous token

    while let Some(result) = lexer.next() {
        let kind = result.unwrap_or(TokenKind::Unknown);
        let bytes = lexer.span();
        let slice = lexer.slice();

        // Advance past whatever was skipped since the last token (whitespace,
        // possibly containing newlines) before measuring this token's start.
        let (gap_line, gap_col) = advance(line, col, &source[last_end..bytes.start]);
        let start_line = gap_line;
        let start_col = gap_col;
        let (end_line, end_col) = advance(start_line, start_col, slice);

        out.push(Token {
            kind,
            text: slice.to_owned(),
            span: Span::range(
                start_line,
                start_col,
                if end_line == start_line {
                    end_col
                } else {
                    // A token spans multiple lines (e.g. a block comment or long
                    // string) — end_column has no meaning on a different line, so
                    // report a point span at the start line's end instead of a
                    // bogus range.
                    start_col
                },
            ),
        });

        line = end_line;
        col = end_col;
        last_end = bytes.end;
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(source: &str) -> Vec<TokenKind> {
        tokenize(source)
            .into_iter()
            .filter(|t| !t.is_trivia())
            .map(|t| t.kind)
            .collect()
    }

    #[test]
    fn lexes_a_sub_declaration() {
        use TokenKind::*;
        assert_eq!(
            kinds("sub vcl_recv {\n return (pass);\n}\n"),
            [Ident, Ident, LBrace, Ident, LParen, Ident, RParen, Semi, RBrace]
        );
    }

    #[test]
    fn dotted_variable_access() {
        use TokenKind::*;
        assert_eq!(
            kinds("set req.http.X-Forwarded-For = client.ip;"),
            [Ident, Ident, Dot, Ident, Dot, Ident, Operator, Ident, Dot, Ident, Semi]
        );
    }

    #[test]
    fn strings_and_durations() {
        use TokenKind::*;
        assert_eq!(
            kinds(r#"set req.ttl = 1.5s;"#),
            [Ident, Ident, Dot, Ident, Operator, Duration, Semi]
        );
        assert_eq!(kinds(r#""hello""#), [Str]);
        assert_eq!(
            kinds(
                r#"{"multi
line"}"#
            ),
            [Str]
        );
    }

    #[test]
    fn comments_are_trivia_not_tokens() {
        let toks = tokenize("// comment\nset x = 1;\n# also a comment\n");
        assert!(toks.iter().any(|t| t.kind == TokenKind::Comment));
        assert_eq!(kinds("// comment\nset x = 1;\n# also a comment\n").len(), 5);
    }

    #[test]
    fn block_comment_spans_multiple_lines_without_aborting() {
        let toks = tokenize("/* one\ntwo\nthree */\nset x = 1;\n");
        let set_tok = toks.iter().find(|t| t.text == "set").unwrap();
        assert_eq!(set_tok.span.line, 4);
    }

    #[test]
    fn tracks_line_and_column() {
        let toks = tokenize("sub s {\n  set x = 1;\n}\n");
        let set_tok = toks.iter().find(|t| t.text == "set").unwrap();
        assert_eq!(set_tok.span.line, 2);
        assert_eq!(set_tok.span.column, 3);
    }

    #[test]
    fn operators_include_multi_char_forms() {
        use TokenKind::*;
        assert_eq!(kinds("a == b"), [Ident, Operator, Ident]);
        assert_eq!(kinds("a !~ b"), [Ident, Operator, Ident]);
        assert_eq!(
            kinds("a && b || c"),
            [Ident, Operator, Ident, Operator, Ident]
        );
    }

    #[test]
    fn stray_byte_is_unknown_not_fatal() {
        use TokenKind::*;
        assert_eq!(kinds("a $ b"), [Ident, Unknown, Ident]);
    }
}

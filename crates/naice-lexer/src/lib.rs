//! Lexical analyzer for nAIce.
//!
//! Maps language synonyms (e.g. `def`/`func` → `Fn`) to a single internal token.
//! Supports `//` and `/* */` comments, and interpolated strings: `"Olá: {nome}"`.

pub mod fmt;

pub use fmt::{canonical_form, format_source};

/// Internal tokens produced after synonym normalization.
#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    // Keywords (canonical forms)
    Fn,
    Extern,
    Let,
    Const,
    Use,
    As,
    Return,
    If,
    Else,
    For,
    In,
    While,
    True,
    False,
    None,
    And,
    Or,
    Not,
    Print,

    // Type names (canonical)
    TypeString,
    TypeInt,
    TypeFloat,
    TypeBool,
    TypeList,
    TypeVoid,

    // Literals & identifiers
    Ident(String),
    IntLit(i64),
    FloatLit(f64),
    /// Plain string without `{…}` holes.
    StringLit(String),

    // Interpolated string markers:
    // "Olá: {nome}" → StringInterpStart, StringChunk("Olá: "), LBrace, Ident("nome"),
    //                 RBrace, StringInterpEnd
    StringInterpStart,
    StringChunk(String),
    StringInterpEnd,

    // Punctuation / operators
    LBrace,
    RBrace,
    LParen,
    RParen,
    LBracket,
    RBracket,
    Comma,
    Colon,
    Arrow,
    Dot,
    /// Range operator `..` (as in `0..10`).
    DotDot,
    Assign,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,

    Eof,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LexError {
    pub message: String,
    pub offset: usize,
}

impl std::fmt::Display for LexError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "erro léxico na posição {}: {}",
            self.offset, self.message
        )
    }
}

impl std::error::Error for LexError {}

/// Normalize a keyword/synonym into its canonical [`TokenKind`].
pub fn resolve_alias(word: &str) -> Option<TokenKind> {
    match word {
        // Function
        "fn" | "def" | "func" | "function" => Some(TokenKind::Fn),
        // Foreign ABI declaration
        "extern" => Some(TokenKind::Extern),
        // Variables
        "let" | "var" | "mut" => Some(TokenKind::Let),
        "const" => Some(TokenKind::Const),
        // Import
        "use" | "import" | "include" => Some(TokenKind::Use),
        "as" => Some(TokenKind::As),
        // Control
        "return" => Some(TokenKind::Return),
        "if" => Some(TokenKind::If),
        "else" => Some(TokenKind::Else),
        "for" => Some(TokenKind::For),
        "in" => Some(TokenKind::In),
        "while" => Some(TokenKind::While),
        // Booleans
        "true" | "True" => Some(TokenKind::True),
        "false" | "False" => Some(TokenKind::False),
        // Null / none (None also listed under void in SPEC; value form wins at lexer)
        "none" | "None" | "null" | "nil" => Some(TokenKind::None),
        // Logic (word form; symbol form handled in scan)
        "and" => Some(TokenKind::And),
        "or" => Some(TokenKind::Or),
        "not" => Some(TokenKind::Not),
        // Builtin output
        "print" | "println" | "printf" => Some(TokenKind::Print),
        // Types
        "String" | "str" | "string" => Some(TokenKind::TypeString),
        "Int" | "int" | "i32" | "i64" => Some(TokenKind::TypeInt),
        "Float" | "float" | "double" | "f64" => Some(TokenKind::TypeFloat),
        "Bool" | "bool" => Some(TokenKind::TypeBool),
        "List" | "list" | "Vec" | "vector" => Some(TokenKind::TypeList),
        "void" => Some(TokenKind::TypeVoid),
        _ => None,
    }
}

struct Lexer<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Lexer<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: 0,
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<u8> {
        self.bytes.get(self.pos + offset).copied()
    }

    fn bump(&mut self) -> Option<u8> {
        let c = self.peek()?;
        self.pos += 1;
        Some(c)
    }

    fn eat(&mut self, expected: u8) -> bool {
        if self.peek() == Some(expected) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn err(&self, message: impl Into<String>) -> LexError {
        LexError {
            message: message.into(),
            offset: self.pos,
        }
    }

    fn skip_whitespace_and_comments(&mut self) -> Result<(), LexError> {
        loop {
            match self.peek() {
                Some(b' ' | b'\t' | b'\n' | b'\r') => {
                    self.pos += 1;
                }
                Some(b'/') if self.peek_at(1) == Some(b'/') => {
                    self.pos += 2;
                    while let Some(c) = self.peek() {
                        self.pos += 1;
                        if c == b'\n' {
                            break;
                        }
                    }
                }
                Some(b'/') if self.peek_at(1) == Some(b'*') => {
                    let start = self.pos;
                    self.pos += 2;
                    loop {
                        match self.peek() {
                            None => {
                                return Err(LexError {
                                    message: "comentário de bloco não terminado".into(),
                                    offset: start,
                                });
                            }
                            Some(b'*') if self.peek_at(1) == Some(b'/') => {
                                self.pos += 2;
                                break;
                            }
                            _ => self.pos += 1,
                        }
                    }
                }
                _ => break,
            }
        }
        Ok(())
    }

    fn tokenize(mut self) -> Result<Vec<Token>, LexError> {
        let mut tokens = Vec::new();
        loop {
            self.skip_whitespace_and_comments()?;
            let start = self.pos;
            let Some(c) = self.peek() else {
                tokens.push(Token {
                    kind: TokenKind::Eof,
                    start,
                    end: start,
                });
                break;
            };

            let kind = match c {
                b'"' => {
                    tokens.extend(self.lex_string()?);
                    continue;
                }
                b'0'..=b'9' => self.lex_number()?,
                b'A'..=b'Z' | b'a'..=b'z' | b'_' => self.lex_ident_or_keyword()?,
                b'(' => {
                    self.bump();
                    TokenKind::LParen
                }
                b')' => {
                    self.bump();
                    TokenKind::RParen
                }
                b'{' => {
                    self.bump();
                    TokenKind::LBrace
                }
                b'}' => {
                    self.bump();
                    TokenKind::RBrace
                }
                b'[' => {
                    self.bump();
                    TokenKind::LBracket
                }
                b']' => {
                    self.bump();
                    TokenKind::RBracket
                }
                b',' => {
                    self.bump();
                    TokenKind::Comma
                }
                b':' => {
                    self.bump();
                    TokenKind::Colon
                }
                b'.' => {
                    self.bump();
                    if self.eat(b'.') {
                        TokenKind::DotDot
                    } else {
                        TokenKind::Dot
                    }
                }
                b'+' => {
                    self.bump();
                    TokenKind::Plus
                }
                b'-' => {
                    self.bump();
                    if self.eat(b'>') {
                        TokenKind::Arrow
                    } else {
                        TokenKind::Minus
                    }
                }
                b'*' => {
                    self.bump();
                    TokenKind::Star
                }
                b'/' => {
                    self.bump();
                    TokenKind::Slash
                }
                b'%' => {
                    self.bump();
                    TokenKind::Percent
                }
                b'=' => {
                    self.bump();
                    if self.eat(b'=') {
                        TokenKind::Eq
                    } else {
                        TokenKind::Assign
                    }
                }
                b'!' => {
                    self.bump();
                    if self.eat(b'=') {
                        TokenKind::Ne
                    } else {
                        TokenKind::Not
                    }
                }
                b'<' => {
                    self.bump();
                    if self.eat(b'=') {
                        TokenKind::Le
                    } else {
                        TokenKind::Lt
                    }
                }
                b'>' => {
                    self.bump();
                    if self.eat(b'=') {
                        TokenKind::Ge
                    } else {
                        TokenKind::Gt
                    }
                }
                b'&' => {
                    self.bump();
                    if self.eat(b'&') {
                        TokenKind::And
                    } else {
                        return Err(self.err("esperado '&&'"));
                    }
                }
                b'|' => {
                    self.bump();
                    if self.eat(b'|') {
                        TokenKind::Or
                    } else {
                        return Err(self.err("esperado '||'"));
                    }
                }
                b'#' => {
                    return Err(self.lex_hash_directive());
                }
                _ => {
                    return Err(self.err(format!("caractere inesperado: {:?}", c as char)));
                }
            };

            tokens.push(Token {
                kind,
                start,
                end: self.pos,
            });
        }
        Ok(tokens)
    }

    /// `#include <stdio.h>` → tip to `use c.stdio`. Leaves `#naice…` alone.
    fn lex_hash_directive(&mut self) -> LexError {
        let start = self.pos;
        let rest = &self.bytes[self.pos..];

        // Internal/future directives — do not rewrite as include tips.
        if rest.starts_with(b"#naice") {
            self.bump();
            return self.err("caractere inesperado: '#'");
        }

        if rest.starts_with(b"#include") {
            self.pos += b"#include".len();
            while matches!(self.peek(), Some(b' ' | b'\t')) {
                self.bump();
            }
            if self.peek() == Some(b'<') {
                self.bump();
                let hstart = self.pos;
                while let Some(c) = self.peek() {
                    if c == b'>' || c == b'\n' {
                        break;
                    }
                    self.bump();
                }
                let header = std::str::from_utf8(&self.bytes[hstart..self.pos]).unwrap_or("");
                let closed = self.peek() == Some(b'>');
                if closed {
                    self.bump();
                }
                let module = header
                    .strip_suffix(".h")
                    .unwrap_or(header)
                    .trim()
                    .to_string();
                if !module.is_empty() && closed {
                    return LexError {
                        message: format!(
                            "no nAIce, use `use c.{module}` em vez de `#include <{header}>`"
                        ),
                        offset: start,
                    };
                }
            }
            return LexError {
                message: "no nAIce, use `use c.<modulo>` em vez de `#include`".into(),
                offset: start,
            };
        }

        self.bump();
        self.err("caractere inesperado: '#'")
    }

    fn lex_ident_or_keyword(&mut self) -> Result<TokenKind, LexError> {
        let start = self.pos;
        while matches!(
            self.peek(),
            Some(b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'_')
        ) {
            self.pos += 1;
        }
        let word = &self.src[start..self.pos];
        Ok(resolve_alias(word).unwrap_or_else(|| TokenKind::Ident(word.to_string())))
    }

    fn lex_number(&mut self) -> Result<TokenKind, LexError> {
        let start = self.pos;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.pos += 1;
        }

        if self.peek() == Some(b'.') && matches!(self.peek_at(1), Some(b'0'..=b'9')) {
            self.pos += 1;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
            let text = &self.src[start..self.pos];
            let value: f64 = text.parse().map_err(|_| LexError {
                message: format!("float inválido: {text}"),
                offset: start,
            })?;
            return Ok(TokenKind::FloatLit(value));
        }

        let text = &self.src[start..self.pos];
        let value: i64 = text.parse().map_err(|_| LexError {
            message: format!("inteiro inválido: {text}"),
            offset: start,
        })?;
        Ok(TokenKind::IntLit(value))
    }

    /// Lex a double-quoted string, possibly with `{expr}` interpolations.
    fn lex_string(&mut self) -> Result<Vec<Token>, LexError> {
        let start = self.pos;
        self.bump(); // opening "

        let mut chunk = String::new();
        let mut parts: Vec<Token> = Vec::new();
        let mut has_interp = false;
        let mut chunk_start = self.pos;

        loop {
            match self.peek() {
                None => {
                    return Err(LexError {
                        message: "string não terminada".into(),
                        offset: start,
                    });
                }
                Some(b'"') => {
                    let end = self.pos + 1;
                    self.bump();
                    if !has_interp {
                        parts.push(Token {
                            kind: TokenKind::StringLit(chunk),
                            start,
                            end,
                        });
                    } else {
                        parts.push(Token {
                            kind: TokenKind::StringChunk(chunk),
                            start: chunk_start,
                            end: end - 1,
                        });
                        parts.push(Token {
                            kind: TokenKind::StringInterpEnd,
                            start: end - 1,
                            end,
                        });
                    }
                    return Ok(parts);
                }
                Some(b'\\') => {
                    self.bump();
                    match self.bump() {
                        Some(b'"') => chunk.push('"'),
                        Some(b'\\') => chunk.push('\\'),
                        Some(b'n') => chunk.push('\n'),
                        Some(b't') => chunk.push('\t'),
                        Some(b'r') => chunk.push('\r'),
                        Some(b'{') => chunk.push('{'),
                        Some(b'}') => chunk.push('}'),
                        Some(c) => {
                            return Err(LexError {
                                message: format!("escape inválido: \\{}", c as char),
                                offset: self.pos - 2,
                            });
                        }
                        None => {
                            return Err(LexError {
                                message: "escape incompleto".into(),
                                offset: self.pos,
                            });
                        }
                    }
                }
                Some(b'{') => {
                    // Flush chunk and enter interpolation expression mode.
                    if !has_interp {
                        has_interp = true;
                        parts.push(Token {
                            kind: TokenKind::StringInterpStart,
                            start,
                            end: start + 1,
                        });
                    }
                    parts.push(Token {
                        kind: TokenKind::StringChunk(std::mem::take(&mut chunk)),
                        start: chunk_start,
                        end: self.pos,
                    });

                    let brace_start = self.pos;
                    self.bump(); // '{'
                    parts.push(Token {
                        kind: TokenKind::LBrace,
                        start: brace_start,
                        end: self.pos,
                    });

                    // Tokenize expression until matching '}' (brace depth).
                    let mut depth = 1usize;
                    while depth > 0 {
                        self.skip_whitespace_and_comments()?;
                        let expr_start = self.pos;
                        let Some(c) = self.peek() else {
                            return Err(LexError {
                                message: "interpolação não terminada em string".into(),
                                offset: brace_start,
                            });
                        };

                        if c == b'}' {
                            self.bump();
                            depth -= 1;
                            parts.push(Token {
                                kind: TokenKind::RBrace,
                                start: expr_start,
                                end: self.pos,
                            });
                            if depth == 0 {
                                break;
                            }
                            continue;
                        }
                        if c == b'{' {
                            self.bump();
                            depth += 1;
                            parts.push(Token {
                                kind: TokenKind::LBrace,
                                start: expr_start,
                                end: self.pos,
                            });
                            continue;
                        }
                        if c == b'"' {
                            // Nested string inside interpolation — recurse.
                            parts.extend(self.lex_string()?);
                            continue;
                        }

                        // Reuse single-token path for the next expression atom/op.
                        let kind = self.lex_one_expr_token()?;
                        parts.push(Token {
                            kind,
                            start: expr_start,
                            end: self.pos,
                        });
                    }
                    chunk_start = self.pos;
                }
                Some(b) => {
                    // Safe: strings are validated as UTF-8 source; advance by char.
                    let ch = self.src[self.pos..].chars().next().unwrap_or(b as char);
                    chunk.push(ch);
                    self.pos += ch.len_utf8();
                }
            }
        }
    }

    /// Lex one non-brace token while inside an interpolation expression.
    fn lex_one_expr_token(&mut self) -> Result<TokenKind, LexError> {
        let c = self.peek().ok_or_else(|| self.err("EOF inesperado"))?;
        match c {
            b'0'..=b'9' => self.lex_number(),
            b'A'..=b'Z' | b'a'..=b'z' | b'_' => self.lex_ident_or_keyword(),
            b'(' => {
                self.bump();
                Ok(TokenKind::LParen)
            }
            b')' => {
                self.bump();
                Ok(TokenKind::RParen)
            }
            b'[' => {
                self.bump();
                Ok(TokenKind::LBracket)
            }
            b']' => {
                self.bump();
                Ok(TokenKind::RBracket)
            }
            b',' => {
                self.bump();
                Ok(TokenKind::Comma)
            }
            b':' => {
                self.bump();
                Ok(TokenKind::Colon)
            }
            b'.' => {
                self.bump();
                if self.eat(b'.') {
                    Ok(TokenKind::DotDot)
                } else {
                    Ok(TokenKind::Dot)
                }
            }
            b'+' => {
                self.bump();
                Ok(TokenKind::Plus)
            }
            b'-' => {
                self.bump();
                if self.eat(b'>') {
                    Ok(TokenKind::Arrow)
                } else {
                    Ok(TokenKind::Minus)
                }
            }
            b'*' => {
                self.bump();
                Ok(TokenKind::Star)
            }
            b'/' => {
                self.bump();
                Ok(TokenKind::Slash)
            }
            b'%' => {
                self.bump();
                Ok(TokenKind::Percent)
            }
            b'=' => {
                self.bump();
                if self.eat(b'=') {
                    Ok(TokenKind::Eq)
                } else {
                    Ok(TokenKind::Assign)
                }
            }
            b'!' => {
                self.bump();
                if self.eat(b'=') {
                    Ok(TokenKind::Ne)
                } else {
                    Ok(TokenKind::Not)
                }
            }
            b'<' => {
                self.bump();
                if self.eat(b'=') {
                    Ok(TokenKind::Le)
                } else {
                    Ok(TokenKind::Lt)
                }
            }
            b'>' => {
                self.bump();
                if self.eat(b'=') {
                    Ok(TokenKind::Ge)
                } else {
                    Ok(TokenKind::Gt)
                }
            }
            b'&' => {
                self.bump();
                if self.eat(b'&') {
                    Ok(TokenKind::And)
                } else {
                    Err(self.err("esperado '&&'"))
                }
            }
            b'|' => {
                self.bump();
                if self.eat(b'|') {
                    Ok(TokenKind::Or)
                } else {
                    Err(self.err("esperado '||'"))
                }
            }
            _ => Err(self.err(format!(
                "caractere inesperado na interpolação: {:?}",
                c as char
            ))),
        }
    }
}

/// Tokenize full nAIce source into a token stream ending with [`TokenKind::Eof`].
pub fn tokenize(source: &str) -> Result<Vec<Token>, LexError> {
    Lexer::new(source).tokenize()
}

/// Helper: kinds only (handy in tests).
pub fn tokenize_kinds(source: &str) -> Result<Vec<TokenKind>, LexError> {
    Ok(tokenize(source)?.into_iter().map(|t| t.kind).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(src: &str) -> Vec<TokenKind> {
        tokenize_kinds(src).expect("lex ok")
    }

    fn without_eof(src: &str) -> Vec<TokenKind> {
        let mut k = kinds(src);
        assert_eq!(k.pop(), Some(TokenKind::Eof));
        k
    }

    // --- Alias table: every synonym from SPEC.md ---

    #[test]
    fn alias_fn() {
        for w in ["fn", "def", "func", "function"] {
            assert_eq!(resolve_alias(w), Some(TokenKind::Fn), "{w}");
            assert_eq!(without_eof(w), vec![TokenKind::Fn]);
        }
    }

    #[test]
    fn alias_void() {
        assert_eq!(resolve_alias("void"), Some(TokenKind::TypeVoid));
        assert_eq!(without_eof("void"), vec![TokenKind::TypeVoid]);
    }

    #[test]
    fn alias_string_type() {
        for w in ["String", "str", "string"] {
            assert_eq!(resolve_alias(w), Some(TokenKind::TypeString), "{w}");
            assert_eq!(without_eof(w), vec![TokenKind::TypeString]);
        }
    }

    #[test]
    fn alias_int_type() {
        for w in ["Int", "int", "i32", "i64"] {
            assert_eq!(resolve_alias(w), Some(TokenKind::TypeInt), "{w}");
            assert_eq!(without_eof(w), vec![TokenKind::TypeInt]);
        }
    }

    #[test]
    fn alias_float_type() {
        for w in ["Float", "float", "double", "f64"] {
            assert_eq!(resolve_alias(w), Some(TokenKind::TypeFloat), "{w}");
            assert_eq!(without_eof(w), vec![TokenKind::TypeFloat]);
        }
    }

    #[test]
    fn alias_bool_type() {
        for w in ["Bool", "bool"] {
            assert_eq!(resolve_alias(w), Some(TokenKind::TypeBool), "{w}");
            assert_eq!(without_eof(w), vec![TokenKind::TypeBool]);
        }
    }

    #[test]
    fn alias_list_type() {
        for w in ["List", "list", "Vec", "vector"] {
            assert_eq!(resolve_alias(w), Some(TokenKind::TypeList), "{w}");
            assert_eq!(without_eof(w), vec![TokenKind::TypeList]);
        }
    }

    #[test]
    fn alias_bool_literals() {
        assert_eq!(without_eof("true"), vec![TokenKind::True]);
        assert_eq!(without_eof("True"), vec![TokenKind::True]);
        assert_eq!(without_eof("false"), vec![TokenKind::False]);
        assert_eq!(without_eof("False"), vec![TokenKind::False]);
    }

    #[test]
    fn alias_none() {
        for w in ["none", "None", "null", "nil"] {
            assert_eq!(resolve_alias(w), Some(TokenKind::None), "{w}");
            assert_eq!(without_eof(w), vec![TokenKind::None]);
        }
    }

    #[test]
    fn alias_use() {
        for w in ["use", "import", "include"] {
            assert_eq!(resolve_alias(w), Some(TokenKind::Use), "{w}");
            assert_eq!(without_eof(w), vec![TokenKind::Use]);
        }
    }

    #[test]
    fn alias_let_const() {
        for w in ["let", "var", "mut"] {
            assert_eq!(resolve_alias(w), Some(TokenKind::Let), "{w}");
            assert_eq!(without_eof(w), vec![TokenKind::Let]);
        }
        assert_eq!(resolve_alias("const"), Some(TokenKind::Const));
        assert_eq!(without_eof("const"), vec![TokenKind::Const]);
    }

    #[test]
    fn alias_logic_words_and_symbols() {
        assert_eq!(without_eof("and"), vec![TokenKind::And]);
        assert_eq!(without_eof("or"), vec![TokenKind::Or]);
        assert_eq!(without_eof("not"), vec![TokenKind::Not]);
        assert_eq!(without_eof("&&"), vec![TokenKind::And]);
        assert_eq!(without_eof("||"), vec![TokenKind::Or]);
        assert_eq!(without_eof("!"), vec![TokenKind::Not]);
    }

    #[test]
    fn alias_print() {
        for w in ["print", "println", "printf"] {
            assert_eq!(resolve_alias(w), Some(TokenKind::Print), "{w}");
            assert_eq!(without_eof(w), vec![TokenKind::Print]);
        }
    }

    // --- Comments, strings, interpolation, smoke ---

    #[test]
    fn line_comment_ignored() {
        assert_eq!(
            without_eof("fn // comment\n main"),
            vec![TokenKind::Fn, TokenKind::Ident("main".into())]
        );
    }

    #[test]
    fn block_comment_ignored() {
        assert_eq!(
            without_eof("let /* x = 1 */ y"),
            vec![TokenKind::Let, TokenKind::Ident("y".into())]
        );
    }

    #[test]
    fn plain_string() {
        assert_eq!(
            without_eof(r#""Hello, nAIce!""#),
            vec![TokenKind::StringLit("Hello, nAIce!".into())]
        );
    }

    #[test]
    fn interpolated_string() {
        let k = without_eof(r#""Olá: {nome}""#);
        assert_eq!(
            k,
            vec![
                TokenKind::StringInterpStart,
                TokenKind::StringChunk("Olá: ".into()),
                TokenKind::LBrace,
                TokenKind::Ident("nome".into()),
                TokenKind::RBrace,
                TokenKind::StringChunk("".into()),
                TokenKind::StringInterpEnd,
            ]
        );
    }

    #[test]
    fn hello_program_tokens() {
        let src = r#"
            fn main() {
                print("Hello, nAIce!")
            }
        "#;
        let k = without_eof(src);
        assert_eq!(
            k,
            vec![
                TokenKind::Fn,
                TokenKind::Ident("main".into()),
                TokenKind::LParen,
                TokenKind::RParen,
                TokenKind::LBrace,
                TokenKind::Print,
                TokenKind::LParen,
                TokenKind::StringLit("Hello, nAIce!".into()),
                TokenKind::RParen,
                TokenKind::RBrace,
            ]
        );
    }

    #[test]
    fn operators_and_numbers() {
        assert_eq!(
            without_eof("1 + 2.5 != 3"),
            vec![
                TokenKind::IntLit(1),
                TokenKind::Plus,
                TokenKind::FloatLit(2.5),
                TokenKind::Ne,
                TokenKind::IntLit(3),
            ]
        );
    }

    #[test]
    fn range_operator() {
        assert_eq!(
            without_eof("0..10"),
            vec![
                TokenKind::IntLit(0),
                TokenKind::DotDot,
                TokenKind::IntLit(10),
            ]
        );
    }

    #[test]
    fn include_stdio_suggests_use_c_stdio() {
        let err = tokenize("#include <stdio.h>\n").expect_err("include");
        assert!(
            err.message.contains("use c.stdio") && err.message.contains("#include"),
            "{}",
            err.message
        );
    }

    #[test]
    fn include_math_suggests_use_c_math() {
        let err = tokenize("#include <math.h>\n").expect_err("include");
        assert!(err.message.contains("use c.math"), "{}", err.message);
    }

    #[test]
    fn hash_naice_is_not_include_tip() {
        let err = tokenize("#naice something\n").expect_err("hash");
        assert!(
            !err.message.contains("use c."),
            "não deve sugerir use c para #naice: {}",
            err.message
        );
        assert!(err.message.contains('#'), "{}", err.message);
    }
}

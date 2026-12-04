//! Recursive-descent parser for nAIce.
//!
//! Recognizes: `fn`, blocks `{ }`, `print()`, `if`, `for`, `let`, `return`
//! (and supporting expressions). No mandatory semicolons.

use naice_ast::{
    BinaryOp, Block, Diagnostic, Expr, ExternCDecl, FnDecl, Item, Param, Program, Span, Stmt,
    StringPart, TypeExpr, UnaryOp, UseDecl,
};
use naice_lexer::{Token, TokenKind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub message: String,
    pub offset: usize,
    pub len: usize,
}

impl ParseError {
    /// Convert into a colored, location-aware [`Diagnostic`].
    pub fn to_diagnostic(&self, file: &str, source: &str) -> Diagnostic {
        Diagnostic::at_offset(
            "E001",
            "unexpected token",
            file,
            source,
            self.offset,
            self.len.max(1),
            &self.message,
        )
    }
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "erro de sintaxe na posição {}: {}",
            self.offset, self.message
        )
    }
}

impl std::error::Error for ParseError {}

pub fn parse(tokens: &[Token]) -> Result<Program, ParseError> {
    Parser::new(tokens).parse_program()
}

/// Tokenize and parse source in one step.
pub fn parse_source(source: &str) -> Result<Program, Box<dyn std::error::Error>> {
    let tokens = naice_lexer::tokenize(source)?;
    Ok(parse(&tokens)?)
}

/// Tokenize and parse, returning a structured [`ParseError`] (for CLI diagnostics).
pub fn parse_source_detailed(source: &str) -> Result<Program, ParseError> {
    let tokens = naice_lexer::tokenize(source).map_err(|e| ParseError {
        message: e.message,
        offset: e.offset,
        len: 1,
    })?;
    parse(&tokens)
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(tokens: &'a [Token]) -> Self {
        Self { tokens, pos: 0 }
    }

    fn current(&self) -> &Token {
        self.tokens
            .get(self.pos)
            .unwrap_or_else(|| self.tokens.last().expect("token stream must include Eof"))
    }

    fn kind(&self) -> &TokenKind {
        &self.current().kind
    }

    fn at(&self, kind: &TokenKind) -> bool {
        std::mem::discriminant(self.kind()) == std::mem::discriminant(kind)
    }

    fn is_eof(&self) -> bool {
        matches!(self.kind(), TokenKind::Eof)
    }

    fn bump(&mut self) -> Token {
        let tok = self.current().clone();
        if !matches!(tok.kind, TokenKind::Eof) {
            self.pos += 1;
        }
        tok
    }

    fn err(&self, message: impl Into<String>) -> ParseError {
        let tok = self.current();
        let len = tok.end.saturating_sub(tok.start).max(1);
        ParseError {
            message: message.into(),
            offset: tok.start,
            len,
        }
    }

    fn expect(&mut self, expected: TokenKind, label: &str) -> Result<Token, ParseError> {
        if std::mem::discriminant(self.kind()) == std::mem::discriminant(&expected) {
            Ok(self.bump().clone())
        } else {
            Err(self.err(format!("esperado {label}, encontrado {:?}", self.kind())))
        }
    }

    fn parse_program(&mut self) -> Result<Program, ParseError> {
        let mut items = Vec::new();
        while !self.is_eof() {
            items.push(self.parse_item()?);
        }
        Ok(Program { items })
    }

    fn parse_item(&mut self) -> Result<Item, ParseError> {
        match self.kind() {
            TokenKind::Use => Ok(Item::Use(self.parse_use()?)),
            TokenKind::Fn => Ok(Item::Fn(self.parse_fn()?)),
            TokenKind::Extern => Ok(Item::ExternC(self.parse_extern_c()?)),
            _ => Err(self.err(format!(
                "esperado 'use', 'fn' ou 'extern', encontrado {:?}",
                self.kind()
            ))),
        }
    }

    fn parse_use(&mut self) -> Result<UseDecl, ParseError> {
        let start = self.current().start;
        self.expect(TokenKind::Use, "use")?;
        let mut path = vec![self.expect_ident()?];
        while self.at(&TokenKind::Dot) {
            self.bump();
            path.push(self.expect_ident()?);
        }
        let alias = if self.at(&TokenKind::As) {
            self.bump();
            Some(self.expect_ident()?)
        } else {
            None
        };
        let end = self.tokens[self.pos.saturating_sub(1)].end;
        Ok(UseDecl {
            path,
            alias,
            span: Span { start, end },
        })
    }

    fn parse_fn(&mut self) -> Result<FnDecl, ParseError> {
        let start = self.current().start;
        self.expect(TokenKind::Fn, "fn")?;
        let name = self.expect_ident()?;
        self.expect(TokenKind::LParen, "(")?;
        let params = self.parse_param_list()?;
        self.expect(TokenKind::RParen, ")")?;
        let return_type = if self.at(&TokenKind::Arrow) {
            self.bump();
            Some(self.parse_type()?)
        } else {
            None
        };
        let body = self.parse_block()?;
        let end = self.tokens[self.pos.saturating_sub(1)].end;
        Ok(FnDecl {
            name,
            params,
            return_type,
            body,
            span: Span { start, end },
        })
    }

    /// `extern c fn name(params) [-> Type]` — no body.
    fn parse_extern_c(&mut self) -> Result<ExternCDecl, ParseError> {
        let start = self.current().start;
        self.expect(TokenKind::Extern, "extern")?;

        // Require explicit ABI: `c`
        let abi = match self.kind() {
            TokenKind::Ident(n) => {
                let n = n.clone();
                self.bump();
                n
            }
            _ => {
                return Err(self.err(
                    "esperado ABI após 'extern' (ex.: `extern c fn …`)",
                ));
            }
        };
        if abi != "c" {
            return Err(self.err(format!(
                "ABI '{abi}' não suportada — use `extern c fn …`"
            )));
        }

        self.expect(TokenKind::Fn, "fn")?;
        let name = self.expect_ident()?;
        self.expect(TokenKind::LParen, "(")?;
        let params = self.parse_param_list()?;
        self.expect(TokenKind::RParen, ")")?;
        let return_type = if self.at(&TokenKind::Arrow) {
            self.bump();
            Some(self.parse_type()?)
        } else {
            None
        };

        if self.at(&TokenKind::LBrace) {
            return Err(self.err(
                "extern c fn não pode ter corpo — remova o bloco `{ … }`",
            ));
        }

        let end = self.tokens[self.pos.saturating_sub(1)].end;
        Ok(ExternCDecl {
            name,
            params,
            return_type,
            span: Span { start, end },
        })
    }

    fn parse_param_list(&mut self) -> Result<Vec<Param>, ParseError> {
        let mut params = Vec::new();
        if self.at(&TokenKind::RParen) {
            return Ok(params);
        }
        // Variadic `...` → DotDot then Dot (lexer has no `...` token).
        if self.at(&TokenKind::DotDot) {
            return Err(self.err(
                "funções variádicas (`...`) não são suportadas em nAIce — declare aridade fixa",
            ));
        }
        loop {
            if self.at(&TokenKind::DotDot) {
                return Err(self.err(
                    "funções variádicas (`...`) não são suportadas em nAIce — declare aridade fixa",
                ));
            }
            params.push(self.parse_param()?);
            if self.at(&TokenKind::Comma) {
                self.bump();
                if self.at(&TokenKind::RParen) {
                    break;
                }
                continue;
            }
            break;
        }
        Ok(params)
    }

    fn parse_param(&mut self) -> Result<Param, ParseError> {
        let name = self.expect_ident()?;
        self.expect(TokenKind::Colon, ":")?;
        let ty = self.parse_type()?;
        Ok(Param { name, ty })
    }

    fn parse_type(&mut self) -> Result<TypeExpr, ParseError> {
        let name = match self.kind() {
            TokenKind::TypeString => {
                self.bump();
                "String".into()
            }
            TokenKind::TypeInt => {
                self.bump();
                "Int".into()
            }
            TokenKind::TypeFloat => {
                self.bump();
                "Float".into()
            }
            TokenKind::TypeBool => {
                self.bump();
                "Bool".into()
            }
            TokenKind::TypeList => {
                self.bump();
                "List".into()
            }
            TokenKind::TypeVoid => {
                self.bump();
                "void".into()
            }
            TokenKind::None => {
                // SPEC: None as explicit empty return synonym
                self.bump();
                "void".into()
            }
            TokenKind::Ident(name) => {
                let n = name.clone();
                self.bump();
                n
            }
            _ => return Err(self.err(format!("tipo esperado, encontrado {:?}", self.kind()))),
        };

        if self.at(&TokenKind::LBracket) {
            self.bump();
            let mut args = Vec::new();
            if !self.at(&TokenKind::RBracket) {
                loop {
                    args.push(self.parse_type()?);
                    if self.at(&TokenKind::Comma) {
                        self.bump();
                        if self.at(&TokenKind::RBracket) {
                            break;
                        }
                        continue;
                    }
                    break;
                }
            }
            self.expect(TokenKind::RBracket, "]")?;
            Ok(TypeExpr::Generic { name, args })
        } else {
            Ok(TypeExpr::Named(name))
        }
    }

    fn parse_block(&mut self) -> Result<Block, ParseError> {
        self.expect(TokenKind::LBrace, "{")?;
        let mut stmts = Vec::new();
        while !self.at(&TokenKind::RBrace) && !self.is_eof() {
            stmts.push(self.parse_statement()?);
        }
        self.expect(TokenKind::RBrace, "}")?;
        Ok(Block { stmts })
    }

    fn parse_statement(&mut self) -> Result<Stmt, ParseError> {
        match self.kind() {
            TokenKind::Let => self.parse_let(),
            TokenKind::Const => self.parse_const(),
            TokenKind::Return => {
                self.bump();
                if self.at(&TokenKind::RBrace) || self.is_eof() {
                    Ok(Stmt::Return(None))
                } else {
                    Ok(Stmt::Return(Some(self.parse_expression()?)))
                }
            }
            TokenKind::If => self.parse_if(),
            TokenKind::For => self.parse_for(),
            TokenKind::While => self.parse_while(),
            TokenKind::Ident(_) if self.peek_is_assign() => {
                let name = self.expect_ident()?;
                self.expect(TokenKind::Assign, "=")?;
                let value = self.parse_expression()?;
                Ok(Stmt::Assign { name, value })
            }
            _ => Ok(Stmt::Expr(self.parse_expression()?)),
        }
    }

    fn peek_is_assign(&self) -> bool {
        matches!(
            self.tokens.get(self.pos + 1).map(|t| &t.kind),
            Some(TokenKind::Assign)
        )
    }

    fn parse_let(&mut self) -> Result<Stmt, ParseError> {
        self.expect(TokenKind::Let, "let")?;
        let name = self.expect_ident()?;
        let ty = if self.at(&TokenKind::Colon) {
            self.bump();
            Some(self.parse_type()?)
        } else {
            None
        };
        self.expect(TokenKind::Assign, "=")?;
        let value = self.parse_expression()?;
        Ok(Stmt::Let {
            name,
            mutable: true,
            ty,
            value,
        })
    }

    fn parse_const(&mut self) -> Result<Stmt, ParseError> {
        self.expect(TokenKind::Const, "const")?;
        let name = self.expect_ident()?;
        let ty = if self.at(&TokenKind::Colon) {
            self.bump();
            Some(self.parse_type()?)
        } else {
            None
        };
        self.expect(TokenKind::Assign, "=")?;
        let value = self.parse_expression()?;
        Ok(Stmt::Const { name, ty, value })
    }

    fn parse_if(&mut self) -> Result<Stmt, ParseError> {
        self.expect(TokenKind::If, "if")?;
        let condition = self.parse_expression()?;
        let then_block = self.parse_block()?;
        let else_block = if self.at(&TokenKind::Else) {
            self.bump();
            if self.at(&TokenKind::If) {
                // else if → wrap as a single-statement block
                let nested = self.parse_if()?;
                Some(Block {
                    stmts: vec![nested],
                })
            } else {
                Some(self.parse_block()?)
            }
        } else {
            None
        };
        Ok(Stmt::If {
            condition,
            then_block,
            else_block,
        })
    }

    fn parse_for(&mut self) -> Result<Stmt, ParseError> {
        self.expect(TokenKind::For, "for")?;
        let binding = self.expect_ident()?;
        self.expect(TokenKind::In, "in")?;
        let iterable = self.parse_expression()?;
        let body = self.parse_block()?;
        Ok(Stmt::For {
            binding,
            iterable,
            body,
        })
    }

    fn parse_while(&mut self) -> Result<Stmt, ParseError> {
        self.expect(TokenKind::While, "while")?;
        let condition = self.parse_expression()?;
        let body = self.parse_block()?;
        Ok(Stmt::While { condition, body })
    }

    // --- Expressions (Pratt / precedence climbing) ---

    fn parse_expression(&mut self) -> Result<Expr, ParseError> {
        self.parse_range()
    }

    /// `start..end` — exclusive end, like Rust ranges.
    fn parse_range(&mut self) -> Result<Expr, ParseError> {
        let start = self.parse_logic_or()?;
        if self.at(&TokenKind::DotDot) {
            self.bump();
            let end = self.parse_logic_or()?;
            Ok(Expr::Range {
                start: Box::new(start),
                end: Box::new(end),
            })
        } else {
            Ok(start)
        }
    }

    fn parse_logic_or(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_logic_and()?;
        while self.at(&TokenKind::Or) {
            self.bump();
            let right = self.parse_logic_and()?;
            left = Expr::Binary {
                left: Box::new(left),
                op: BinaryOp::Or,
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_logic_and(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_equality()?;
        while self.at(&TokenKind::And) {
            self.bump();
            let right = self.parse_equality()?;
            left = Expr::Binary {
                left: Box::new(left),
                op: BinaryOp::And,
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_equality(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_comparison()?;
        loop {
            let op = match self.kind() {
                TokenKind::Eq => BinaryOp::Eq,
                TokenKind::Ne => BinaryOp::Ne,
                _ => break,
            };
            self.bump();
            let right = self.parse_comparison()?;
            left = Expr::Binary {
                left: Box::new(left),
                op,
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_comparison(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_term()?;
        loop {
            let op = match self.kind() {
                TokenKind::Lt => BinaryOp::Lt,
                TokenKind::Le => BinaryOp::Le,
                TokenKind::Gt => BinaryOp::Gt,
                TokenKind::Ge => BinaryOp::Ge,
                _ => break,
            };
            self.bump();
            let right = self.parse_term()?;
            left = Expr::Binary {
                left: Box::new(left),
                op,
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_term(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_factor()?;
        loop {
            let op = match self.kind() {
                TokenKind::Plus => BinaryOp::Add,
                TokenKind::Minus => BinaryOp::Sub,
                _ => break,
            };
            self.bump();
            let right = self.parse_factor()?;
            left = Expr::Binary {
                left: Box::new(left),
                op,
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_factor(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_unary()?;
        loop {
            let op = match self.kind() {
                TokenKind::Star => BinaryOp::Mul,
                TokenKind::Slash => BinaryOp::Div,
                TokenKind::Percent => BinaryOp::Mod,
                _ => break,
            };
            self.bump();
            let right = self.parse_unary()?;
            left = Expr::Binary {
                left: Box::new(left),
                op,
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Expr, ParseError> {
        match self.kind() {
            TokenKind::Minus => {
                self.bump();
                Ok(Expr::Unary {
                    op: UnaryOp::Neg,
                    expr: Box::new(self.parse_unary()?),
                })
            }
            TokenKind::Not => {
                self.bump();
                Ok(Expr::Unary {
                    op: UnaryOp::Not,
                    expr: Box::new(self.parse_unary()?),
                })
            }
            _ => self.parse_postfix(),
        }
    }

    fn parse_postfix(&mut self) -> Result<Expr, ParseError> {
        let mut expr = self.parse_primary()?;
        loop {
            match self.kind() {
                TokenKind::LParen => {
                    self.bump();
                    let args = self.parse_arg_list(TokenKind::RParen)?;
                    self.expect(TokenKind::RParen, ")")?;
                    expr = Expr::Call {
                        callee: Box::new(expr),
                        args,
                    };
                }
                TokenKind::Dot => {
                    self.bump();
                    let field = self.expect_ident()?;
                    expr = Expr::Field {
                        object: Box::new(expr),
                        field,
                    };
                }
                TokenKind::LBracket => {
                    self.bump();
                    let index = self.parse_expression()?;
                    self.expect(TokenKind::RBracket, "]")?;
                    expr = Expr::Index {
                        object: Box::new(expr),
                        index: Box::new(index),
                    };
                }
                _ => break,
            }
        }
        Ok(expr)
    }

    fn parse_arg_list(&mut self, until: TokenKind) -> Result<Vec<Expr>, ParseError> {
        let mut args = Vec::new();
        if std::mem::discriminant(self.kind()) == std::mem::discriminant(&until) {
            return Ok(args);
        }
        loop {
            args.push(self.parse_expression()?);
            if self.at(&TokenKind::Comma) {
                self.bump();
                if std::mem::discriminant(self.kind()) == std::mem::discriminant(&until) {
                    break;
                }
                continue;
            }
            break;
        }
        Ok(args)
    }

    fn parse_primary(&mut self) -> Result<Expr, ParseError> {
        match self.kind().clone() {
            TokenKind::IntLit(v) => {
                self.bump();
                Ok(Expr::Int(v))
            }
            TokenKind::FloatLit(v) => {
                self.bump();
                Ok(Expr::Float(v))
            }
            TokenKind::True => {
                self.bump();
                Ok(Expr::Bool(true))
            }
            TokenKind::False => {
                self.bump();
                Ok(Expr::Bool(false))
            }
            TokenKind::None => {
                self.bump();
                Ok(Expr::None)
            }
            TokenKind::StringLit(s) => {
                self.bump();
                Ok(Expr::String(s))
            }
            TokenKind::StringInterpStart => self.parse_interpolated_string(),
            TokenKind::Ident(name) => {
                self.bump();
                Ok(Expr::Ident(name))
            }
            TokenKind::Print => {
                self.bump();
                Ok(Expr::Ident("print".into()))
            }
            TokenKind::LParen => {
                self.bump();
                let expr = self.parse_expression()?;
                self.expect(TokenKind::RParen, ")")?;
                Ok(expr)
            }
            TokenKind::LBracket => {
                self.bump();
                let items = self.parse_arg_list(TokenKind::RBracket)?;
                self.expect(TokenKind::RBracket, "]")?;
                Ok(Expr::List(items))
            }
            other => Err(self.err(format!("expressão esperada, encontrado {other:?}"))),
        }
    }

    fn parse_interpolated_string(&mut self) -> Result<Expr, ParseError> {
        self.expect(TokenKind::StringInterpStart, "início de string interpolada")?;
        let mut parts = Vec::new();
        loop {
            match self.kind().clone() {
                TokenKind::StringChunk(text) => {
                    self.bump();
                    if !text.is_empty() {
                        parts.push(StringPart::Text(text));
                    }
                }
                TokenKind::LBrace => {
                    self.bump();
                    let expr = self.parse_expression()?;
                    self.expect(TokenKind::RBrace, "}")?;
                    parts.push(StringPart::Expr(expr));
                }
                TokenKind::StringInterpEnd => {
                    self.bump();
                    break;
                }
                other => {
                    return Err(
                        self.err(format!("token inesperado em string interpolada: {other:?}"))
                    );
                }
            }
        }
        Ok(Expr::InterpolatedString(parts))
    }

    fn expect_ident(&mut self) -> Result<String, ParseError> {
        match self.kind().clone() {
            TokenKind::Ident(name) => {
                self.bump();
                Ok(name)
            }
            // Allow type keywords as path segments / names when needed
            TokenKind::Print => {
                self.bump();
                Ok("print".into())
            }
            _ => Err(self.err(format!(
                "identificador esperado, encontrado {:?}",
                self.kind()
            ))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use naice_ast::{Expr, Item, Stmt};

    fn parse_ok(src: &str) -> Program {
        parse_source(src).unwrap_or_else(|e| panic!("parse failed: {e}"))
    }

    #[test]
    fn parse_hello() {
        let src = include_str!("../../../examples/hello.naice");
        let prog = parse_ok(src);
        assert_eq!(prog.items.len(), 1);
        let Item::Fn(f) = &prog.items[0] else {
            panic!("expected fn");
        };
        assert_eq!(f.name, "main");
        assert_eq!(f.params.len(), 0);
        assert_eq!(f.body.stmts.len(), 1);
        match &f.body.stmts[0] {
            Stmt::Expr(Expr::Call { callee, args }) => {
                assert_eq!(**callee, Expr::Ident("print".into()));
                assert_eq!(args, &vec![Expr::String("Hello, nAIce!".into())]);
            }
            other => panic!("expected print call, got {other:?}"),
        }
    }

    #[test]
    fn parse_let_if_for_return() {
        let src = r#"
            fn demo(xs: List[Int]) -> Int {
                let n = 0
                for x in xs {
                    if x != 0 {
                        n = n + x
                    }
                }
                return n
            }
        "#;
        let prog = parse_ok(src);
        let Item::Fn(f) = &prog.items[0] else {
            panic!("expected fn");
        };
        assert_eq!(f.name, "demo");
        assert!(f.return_type.is_some());
        assert!(matches!(f.body.stmts[0], Stmt::Let { .. }));
        assert!(matches!(f.body.stmts[1], Stmt::For { .. }));
        assert!(matches!(f.body.stmts[2], Stmt::Return(Some(_))));
    }

    #[test]
    fn parse_print_and_aliases() {
        let src = r#"
            def main() {
                println("hi")
            }
        "#;
        let prog = parse_ok(src);
        let Item::Fn(f) = &prog.items[0] else {
            panic!("expected fn");
        };
        assert_eq!(f.name, "main");
    }

    #[test]
    fn parse_interpolated_print() {
        let src = r#"
            fn main() {
                print("Olá: {nome}")
            }
        "#;
        let prog = parse_ok(src);
        let Item::Fn(f) = &prog.items[0] else {
            panic!("expected fn");
        };
        match &f.body.stmts[0] {
            Stmt::Expr(Expr::Call { args, .. }) => match &args[0] {
                Expr::InterpolatedString(parts) => {
                    assert!(matches!(&parts[0], StringPart::Text(t) if t == "Olá: "));
                    assert!(matches!(&parts[1], StringPart::Expr(Expr::Ident(n)) if n == "nome"));
                }
                other => panic!("expected interpolated string, got {other:?}"),
            },
            other => panic!("expected call, got {other:?}"),
        }
    }

    #[test]
    fn parse_extern_c_fn() {
        let src = r#"
            extern c fn strlen(s: String) -> Int
            extern c fn abs(x: CInt) -> CInt
            fn main() {}
        "#;
        let prog = parse_ok(src);
        assert_eq!(prog.items.len(), 3);
        let Item::ExternC(e) = &prog.items[0] else {
            panic!("expected ExternC");
        };
        assert_eq!(e.name, "strlen");
        assert_eq!(e.params.len(), 1);
        assert!(e.return_type.is_some());
        let Item::ExternC(e2) = &prog.items[1] else {
            panic!("expected ExternC abs");
        };
        assert_eq!(e2.name, "abs");
        assert!(matches!(
            &e2.params[0].ty,
            TypeExpr::Named(n) if n == "CInt"
        ));
    }

    #[test]
    fn parse_extern_rejects_body() {
        let src = r#"
            extern c fn strlen(s: String) -> Int {
                return 0
            }
        "#;
        let err = parse_source_detailed(src).expect_err("body should fail");
        assert!(
            err.message.contains("corpo") || err.message.contains("bloco"),
            "got: {}",
            err.message
        );
    }

    #[test]
    fn parse_extern_rejects_without_c() {
        let src = "extern fn strlen(s: String) -> Int\n";
        let err = parse_source_detailed(src).expect_err("missing c");
        assert!(
            err.message.contains("ABI") || err.message.contains("extern c"),
            "got: {}",
            err.message
        );
    }

    #[test]
    fn parse_extern_rejects_variadic() {
        let src = "extern c fn printf(fmt: String, ..)\n";
        let err = parse_source_detailed(src).expect_err("variadic");
        assert!(
            err.message.contains("variádic") || err.message.contains("..."),
            "got: {}",
            err.message
        );
    }

    #[test]
    fn parse_range_for() {
        let src = r#"
            fn main() {
                for i in 0..10 {
                    print("{i}")
                }
            }
        "#;
        let prog = parse_ok(src);
        let Item::Fn(f) = &prog.items[0] else {
            panic!("expected fn");
        };
        match &f.body.stmts[0] {
            Stmt::For {
                binding, iterable, ..
            } => {
                assert_eq!(binding, "i");
                assert!(matches!(
                    iterable,
                    Expr::Range { start, end }
                        if matches!(start.as_ref(), Expr::Int(0))
                            && matches!(end.as_ref(), Expr::Int(10))
                ));
            }
            other => panic!("expected for, got {other:?}"),
        }
    }
}

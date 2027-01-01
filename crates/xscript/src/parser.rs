//! Recursive-descent parser for `XScript`.

use std::collections::BTreeMap;

use crate::ast::{BinOp, ConfigValue, Expr, Program, Stmt};
use crate::lexer::{Token, TokenKind, tokenize};
use crate::{Result, XScriptError};

/// Parses an `XScript` source string into a [`Program`] AST.
pub fn parse(source: &str) -> Result<Program> {
    let tokens = tokenize(source)?;
    let mut parser = Parser { tokens, pos: 0 };
    parser.parse_program()
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> &Token {
        &self.tokens[self.pos.min(self.tokens.len() - 1)]
    }

    fn advance(&mut self) -> Token {
        let tok = self.peek().clone();
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
        }
        tok
    }

    fn expect(&mut self, expected: &TokenKind) -> Result<Token> {
        let tok = self.peek().clone();
        if &tok.kind == expected {
            Ok(self.advance())
        } else {
            Err(XScriptError::Parse {
                line: tok.line,
                message: format!("expected {expected:?}, found {:?}", tok.kind),
            })
        }
    }

    fn expect_ident(&mut self) -> Result<String> {
        let tok = self.advance();
        match tok.kind {
            TokenKind::Ident(s) => Ok(s),
            other => Err(XScriptError::Parse {
                line: tok.line,
                message: format!("expected identifier, found {other:?}"),
            }),
        }
    }

    fn skip_semicolons(&mut self) {
        while matches!(self.peek().kind, TokenKind::Semicolon) {
            self.advance();
        }
    }

    fn parse_program(&mut self) -> Result<Program> {
        let mut statements = Vec::new();
        self.skip_semicolons();
        while !matches!(self.peek().kind, TokenKind::Eof) {
            statements.push(self.parse_stmt()?);
            self.skip_semicolons();
        }
        Ok(Program { statements })
    }

    fn parse_block(&mut self) -> Result<Vec<Stmt>> {
        self.expect(&TokenKind::LBrace)?;
        let mut body = Vec::new();
        self.skip_semicolons();
        while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
            body.push(self.parse_stmt()?);
            self.skip_semicolons();
        }
        self.expect(&TokenKind::RBrace)?;
        Ok(body)
    }

    fn parse_stmt(&mut self) -> Result<Stmt> {
        match &self.peek().kind {
            TokenKind::Project => self.parse_project_decl(),
            TokenKind::On => self.parse_event_handler(),
            TokenKind::Let => {
                self.advance();
                let name = self.expect_ident()?;
                self.expect(&TokenKind::Eq)?;
                let value = self.parse_expr()?;
                Ok(Stmt::Let { name, value })
            }
            TokenKind::Fn => self.parse_fn_decl(),
            TokenKind::If => self.parse_if(),
            TokenKind::While => {
                self.advance();
                let cond = self.parse_expr()?;
                let body = self.parse_block()?;
                Ok(Stmt::While { cond, body })
            }
            TokenKind::Return => {
                self.advance();
                if matches!(
                    self.peek().kind,
                    TokenKind::RBrace | TokenKind::Semicolon | TokenKind::Eof
                ) {
                    Ok(Stmt::Return(None))
                } else {
                    Ok(Stmt::Return(Some(self.parse_expr()?)))
                }
            }
            TokenKind::Ident(_) => {
                // Check for assignment `ident = expr`
                if self
                    .tokens
                    .get(self.pos + 1)
                    .is_some_and(|t| t.kind == TokenKind::Eq)
                {
                    let name = self.expect_ident()?;
                    self.expect(&TokenKind::Eq)?;
                    let value = self.parse_expr()?;
                    return Ok(Stmt::Assign { name, value });
                }
                Ok(Stmt::ExprStmt(self.parse_expr()?))
            }
            _ => Ok(Stmt::ExprStmt(self.parse_expr()?)),
        }
    }

    fn parse_project_decl(&mut self) -> Result<Stmt> {
        self.expect(&TokenKind::Project)?;
        let tok = self.advance();
        let name = match tok.kind {
            TokenKind::Str(s) => s,
            other => {
                return Err(XScriptError::Parse {
                    line: tok.line,
                    message: format!("expected project name string, found {other:?}"),
                });
            }
        };
        let fields = self.parse_config_block()?;
        Ok(Stmt::ProjectDecl { name, fields })
    }

    fn parse_config_block(&mut self) -> Result<BTreeMap<String, ConfigValue>> {
        self.expect(&TokenKind::LBrace)?;
        let mut fields = BTreeMap::new();
        while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
            let key = self.expect_ident()?;
            let val = if self.peek().kind == TokenKind::Colon {
                self.advance();
                let tok = self.advance();
                match tok.kind {
                    TokenKind::Str(s) => ConfigValue::Str(s),
                    TokenKind::Number(n) => ConfigValue::Number(n),
                    TokenKind::Bool(b) => ConfigValue::Bool(b),
                    other => {
                        return Err(XScriptError::Parse {
                            line: tok.line,
                            message: format!("expected config literal, found {other:?}"),
                        });
                    }
                }
            } else if self.peek().kind == TokenKind::LBrace {
                ConfigValue::Block(self.parse_config_block()?)
            } else {
                let tok = self.peek();
                return Err(XScriptError::Parse {
                    line: tok.line,
                    message: format!("expected ':' or '{{' after '{key}'"),
                });
            };
            fields.insert(key, val);
            if matches!(self.peek().kind, TokenKind::Comma | TokenKind::Semicolon) {
                self.advance();
            }
        }
        self.expect(&TokenKind::RBrace)?;
        Ok(fields)
    }

    fn parse_event_handler(&mut self) -> Result<Stmt> {
        self.expect(&TokenKind::On)?;
        let event = self.expect_ident()?;
        let body = self.parse_block()?;
        Ok(Stmt::EventHandler { event, body })
    }

    fn parse_fn_decl(&mut self) -> Result<Stmt> {
        self.expect(&TokenKind::Fn)?;
        let name = self.expect_ident()?;
        self.expect(&TokenKind::LParen)?;
        let mut params = Vec::new();
        while !matches!(self.peek().kind, TokenKind::RParen | TokenKind::Eof) {
            params.push(self.expect_ident()?);
            if self.peek().kind == TokenKind::Comma {
                self.advance();
            }
        }
        self.expect(&TokenKind::RParen)?;
        let body = self.parse_block()?;
        Ok(Stmt::FnDecl { name, params, body })
    }

    fn parse_if(&mut self) -> Result<Stmt> {
        self.expect(&TokenKind::If)?;
        let cond = self.parse_expr()?;
        let then_body = self.parse_block()?;
        let else_body = if self.peek().kind == TokenKind::Else {
            self.advance();
            self.parse_block()?
        } else {
            Vec::new()
        };
        Ok(Stmt::If {
            cond,
            then_body,
            else_body,
        })
    }

    fn parse_expr(&mut self) -> Result<Expr> {
        self.parse_comparison()
    }

    fn parse_comparison(&mut self) -> Result<Expr> {
        let mut left = self.parse_additive()?;
        loop {
            let op = match self.peek().kind {
                TokenKind::EqEq => BinOp::Eq,
                TokenKind::BangEq => BinOp::Neq,
                TokenKind::Lt => BinOp::Lt,
                TokenKind::LtEq => BinOp::Lte,
                TokenKind::Gt => BinOp::Gt,
                TokenKind::GtEq => BinOp::Gte,
                _ => break,
            };
            self.advance();
            let right = self.parse_additive()?;
            left = Expr::Binary {
                left: Box::new(left),
                op,
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_additive(&mut self) -> Result<Expr> {
        let mut left = self.parse_multiplicative()?;
        loop {
            let op = match self.peek().kind {
                TokenKind::Plus => BinOp::Add,
                TokenKind::Minus => BinOp::Sub,
                _ => break,
            };
            self.advance();
            let right = self.parse_multiplicative()?;
            left = Expr::Binary {
                left: Box::new(left),
                op,
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_multiplicative(&mut self) -> Result<Expr> {
        let mut left = self.parse_primary()?;
        loop {
            let op = match self.peek().kind {
                TokenKind::Star => BinOp::Mul,
                TokenKind::Slash => BinOp::Div,
                _ => break,
            };
            self.advance();
            let right = self.parse_primary()?;
            left = Expr::Binary {
                left: Box::new(left),
                op,
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_primary(&mut self) -> Result<Expr> {
        let tok = self.advance();
        match tok.kind {
            TokenKind::Str(s) => Ok(Expr::Str(s)),
            TokenKind::Number(n) => Ok(Expr::Number(n)),
            TokenKind::Bool(b) => Ok(Expr::Bool(b)),
            TokenKind::Ident(name) => {
                if self.peek().kind == TokenKind::LParen {
                    self.advance();
                    let mut args = Vec::new();
                    while !matches!(self.peek().kind, TokenKind::RParen | TokenKind::Eof) {
                        args.push(self.parse_expr()?);
                        if self.peek().kind == TokenKind::Comma {
                            self.advance();
                        }
                    }
                    self.expect(&TokenKind::RParen)?;
                    Ok(Expr::Call { callee: name, args })
                } else {
                    Ok(Expr::Ident(name))
                }
            }
            TokenKind::LParen => {
                let expr = self.parse_expr()?;
                self.expect(&TokenKind::RParen)?;
                Ok(expr)
            }
            other => Err(XScriptError::Parse {
                line: tok.line,
                message: format!("unexpected token {other:?} in expression"),
            }),
        }
    }
}

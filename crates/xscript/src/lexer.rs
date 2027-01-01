//! Lexer (tokenizer) for the `XScript` language.

use crate::{Result, XScriptError};

/// Token kinds recognized by the `XScript` lexer.
#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    // Keywords
    /// `project`
    Project,
    /// `on`
    On,
    /// `let`
    Let,
    /// `fn`
    Fn,
    /// `if`
    If,
    /// `else`
    Else,
    /// `while`
    While,
    /// `return`
    Return,
    /// `true` / `false`
    Bool(bool),
    // Literals & identifiers
    /// Identifier (`deploy`, `runtime`, `my_var`).
    Ident(String),
    /// String literal (`"my-application"`).
    Str(String),
    /// Numeric literal (`3`, `75`, `1.5`).
    Number(f64),
    // Punctuation & operators
    /// `{`
    LBrace,
    /// `}`
    RBrace,
    /// `(`
    LParen,
    /// `)`
    RParen,
    /// `:`
    Colon,
    /// `,`
    Comma,
    /// `;`
    Semicolon,
    /// `=`
    Eq,
    /// `==`
    EqEq,
    /// `!=`
    BangEq,
    /// `<`
    Lt,
    /// `<=`
    LtEq,
    /// `>`
    Gt,
    /// `>=`
    GtEq,
    /// `+`
    Plus,
    /// `-`
    Minus,
    /// `*`
    Star,
    /// `/`
    Slash,
    /// End of input.
    Eof,
}

/// Token with source line metadata.
#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    /// Token category and payload.
    pub kind: TokenKind,
    /// 1-indexed line number.
    pub line: usize,
}

/// Tokenizes `source` into a [`Vec<Token>`] terminated by [`TokenKind::Eof`].
#[allow(clippy::too_many_lines)]
pub fn tokenize(source: &str) -> Result<Vec<Token>> {
    let chars: Vec<char> = source.chars().collect();
    let mut i = 0;
    let mut line = 1_usize;
    let mut tokens = Vec::new();

    while i < chars.len() {
        let c = chars[i];
        if c == '\n' {
            line += 1;
            i += 1;
            continue;
        }
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        // Line comments: `// ...` or `# ...`
        if (c == '/' && i + 1 < chars.len() && chars[i + 1] == '/') || c == '#' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }

        // String literal
        if c == '"' {
            i += 1;
            let mut s = String::new();
            let mut closed = false;
            while i < chars.len() {
                if chars[i] == '"' {
                    i += 1;
                    closed = true;
                    break;
                }
                if chars[i] == '\\' && i + 1 < chars.len() {
                    i += 1;
                    match chars[i] {
                        'n' => s.push('\n'),
                        't' => s.push('\t'),
                        '"' => s.push('"'),
                        '\\' => s.push('\\'),
                        other => s.push(other),
                    }
                    i += 1;
                } else {
                    if chars[i] == '\n' {
                        line += 1;
                    }
                    s.push(chars[i]);
                    i += 1;
                }
            }
            if !closed {
                return Err(XScriptError::Lex {
                    line,
                    message: "unterminated string literal".to_owned(),
                });
            }
            tokens.push(Token {
                kind: TokenKind::Str(s),
                line,
            });
            continue;
        }

        // Number literal
        if c.is_ascii_digit() {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            let slice: String = chars[start..i].iter().collect();
            let num = slice.parse::<f64>().map_err(|_| XScriptError::Lex {
                line,
                message: format!("invalid number literal '{slice}'"),
            })?;
            tokens.push(Token {
                kind: TokenKind::Number(num),
                line,
            });
            continue;
        }

        // Identifier or keyword
        if c.is_ascii_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let ident: String = chars[start..i].iter().collect();
            let kind = match ident.as_str() {
                "project" => TokenKind::Project,
                "on" => TokenKind::On,
                "let" => TokenKind::Let,
                "fn" => TokenKind::Fn,
                "if" => TokenKind::If,
                "else" => TokenKind::Else,
                "while" => TokenKind::While,
                "return" => TokenKind::Return,
                "true" => TokenKind::Bool(true),
                "false" => TokenKind::Bool(false),
                _ => TokenKind::Ident(ident),
            };
            tokens.push(Token { kind, line });
            continue;
        }

        // Two-char operators
        let next = chars.get(i + 1).copied();
        let kind = match (c, next) {
            ('=', Some('=')) => {
                i += 2;
                TokenKind::EqEq
            }
            ('!', Some('=')) => {
                i += 2;
                TokenKind::BangEq
            }
            ('<', Some('=')) => {
                i += 2;
                TokenKind::LtEq
            }
            ('>', Some('=')) => {
                i += 2;
                TokenKind::GtEq
            }
            ('{', _) => {
                i += 1;
                TokenKind::LBrace
            }
            ('}', _) => {
                i += 1;
                TokenKind::RBrace
            }
            ('(', _) => {
                i += 1;
                TokenKind::LParen
            }
            (')', _) => {
                i += 1;
                TokenKind::RParen
            }
            (':', _) => {
                i += 1;
                TokenKind::Colon
            }
            (',', _) => {
                i += 1;
                TokenKind::Comma
            }
            (';', _) => {
                i += 1;
                TokenKind::Semicolon
            }
            ('=', _) => {
                i += 1;
                TokenKind::Eq
            }
            ('<', _) => {
                i += 1;
                TokenKind::Lt
            }
            ('>', _) => {
                i += 1;
                TokenKind::Gt
            }
            ('+', _) => {
                i += 1;
                TokenKind::Plus
            }
            ('-', _) => {
                i += 1;
                TokenKind::Minus
            }
            ('*', _) => {
                i += 1;
                TokenKind::Star
            }
            ('/', _) => {
                i += 1;
                TokenKind::Slash
            }
            _ => {
                return Err(XScriptError::Lex {
                    line,
                    message: format!("unexpected character '{c}'"),
                });
            }
        };
        tokens.push(Token { kind, line });
    }

    tokens.push(Token {
        kind: TokenKind::Eof,
        line,
    });
    Ok(tokens)
}

use logos::Logos;

use crate::source::{FileId, Span};

#[derive(Logos, Debug, Clone, PartialEq, Eq)]
#[logos(skip r"[ \t\r\n]+")]
#[logos(skip r"//[^\n]*")]
pub enum Token {
    #[regex(r"[A-Za-z_][A-Za-z0-9_]*", |lex| lex.slice().to_owned())]
    Ident(String),
    #[regex(r"[0-9][0-9_]*", |lex| lex.slice().replace('_', ""))]
    #[regex(r"0x[0-9a-fA-F_]+", |lex| radix(lex.slice(), 16))]
    #[regex(r"0b[01_]+", |lex| radix(lex.slice(), 2))]
    Integer(String),
    #[regex(r"[0-9][0-9_]*\.[0-9][0-9_]*", |lex| lex.slice().replace('_', ""))]
    #[regex(r"[0-9][0-9_]*(\.[0-9][0-9_]*)?[eE][+-]?[0-9]+", |lex| lex.slice().replace('_', ""))]
    Decimal(String),
    #[regex(r#""([^"\\]|\\.)*""#, |lex| unescape(&lex.slice()[1..lex.slice().len() - 1]))]
    Str(String),
    #[regex(r#"\$"([^"\\]|\\.)*""#, |lex| lex.slice()[2..lex.slice().len() - 1].to_owned())]
    Interpolated(String),
    #[regex(r"'([^'\\]|\\.)'", |lex| unescape(&lex.slice()[1..lex.slice().len() - 1]).chars().next())]
    Char(char),

    #[token("(")] LParen,
    #[token(")")] RParen,
    #[token("{")] LBrace,
    #[token("}")] RBrace,
    #[token("[")] LBracket,
    #[token("]")] RBracket,
    #[token("<")] Lt,
    #[token(">")] Gt,
    #[token("<=")] Le,
    #[token(">=")] Ge,
    #[token("==")] EqEq,
    #[token("!=")] Ne,
    #[token("=")] Eq,
    #[token("<=>")] Iff,
    #[token("=>")] Implies,
    #[token("->")] Arrow,
    #[token("&&")] AndAnd,
    #[token("||")] OrOr,
    #[token("&")] Amp,
    #[token("|")] Pipe,
    #[token("^")] Caret,
    #[token("!")] Bang,
    #[token("+")] Plus,
    #[token("++")] PlusPlus,
    #[token("-")] Minus,
    #[token("*")] Star,
    #[token("/")] Slash,
    #[token("%")] Percent,
    #[token(".")] Dot,
    #[token("..")] DotDot,
    #[token(",")] Comma,
    #[token(";")] Semi,
    #[token(":")] Colon,
    #[token("::")] ColonColon,
}

fn radix(literal: &str, radix: u32) -> Option<String> {
    num_bigint::BigInt::parse_bytes(literal[2..].replace('_', "").as_bytes(), radix).map(|value| value.to_string())
}

pub fn unescape(inner: &str) -> String {
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        let unescaped = match c {
            '\\' => match chars.next() {
                Some('n') => '\n',
                Some('t') => '\t',
                Some('0') => '\0',
                Some(other) => other,
                None => break,
            },
            other => other,
        };
        out.push(unescaped);
    }
    out
}

#[derive(Debug, Clone)]
pub struct Lexed {
    pub token: Token,
    pub span: Span,
}

pub fn lex(file: FileId, text: &str) -> Result<Vec<Lexed>, Span> {
    lex_from(file, text, 0)
}

pub fn lex_from(file: FileId, text: &str, offset: u32) -> Result<Vec<Lexed>, Span> {
    Token::lexer(text)
        .spanned()
        .map(|(token, range)| {
            let span = Span::new(file, offset + range.start as u32, offset + range.end as u32);
            token.map(|token| Lexed { token, span }).map_err(|_| span)
        })
        .collect()
}

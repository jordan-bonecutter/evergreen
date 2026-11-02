use logos::Logos;

use crate::source::{FileId, Span};

#[derive(Logos, Debug, Clone, PartialEq, Eq)]
#[logos(skip r"[ \t\r\n]+")]
#[logos(skip r"//[^\n]*")]
pub enum Token {
    #[regex(r"[A-Za-z_][A-Za-z0-9_]*", |lex| lex.slice().to_owned())]
    Ident(String),
    #[regex(r"[0-9][0-9_]*", |lex| lex.slice().replace('_', ""))]
    Integer(String),
    #[regex(r#""([^"\\]|\\.)*""#, |lex| unescape(lex.slice()))]
    Str(String),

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

fn unescape(quoted: &str) -> String {
    let inner = &quoted[1..quoted.len() - 1];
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
    Token::lexer(text)
        .spanned()
        .map(|(token, range)| {
            let span = Span::new(file, range.start as u32, range.end as u32);
            token.map(|token| Lexed { token, span }).map_err(|_| span)
        })
        .collect()
}

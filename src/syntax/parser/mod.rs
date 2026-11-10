mod exprs;
mod items;
mod stmts;
mod types;

use crate::diagnostics::{Diagnostic, Result};
use crate::source::{FileId, Span};
use crate::syntax::ast::{Ident, Module};
use crate::syntax::lexer::{Lexed, Token, lex};

pub fn parse_module(file: FileId, text: &str) -> Result<Module> {
    let tokens = lex(file, text).map_err(|span| Diagnostic::new(span, "unrecognized character"))?;
    let end = Span::new(file, text.len() as u32, text.len() as u32);
    Parser { tokens, position: 0, end, struct_literals_allowed: true, file }.module()
}

struct Parser {
    tokens: Vec<Lexed>,
    position: usize,
    end: Span,
    struct_literals_allowed: bool,
    file: FileId,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.position).map(|lexed| &lexed.token)
    }

    fn peek_at(&self, offset: usize) -> Option<&Token> {
        self.tokens.get(self.position + offset).map(|lexed| &lexed.token)
    }

    fn adjacent(&self) -> bool {
        match (self.tokens.get(self.position), self.tokens.get(self.position + 1)) {
            (Some(a), Some(b)) => a.span.end == b.span.start,
            _ => false,
        }
    }

    fn at(&self, token: &Token) -> bool {
        self.peek() == Some(token)
    }

    fn at_keyword(&self, keyword: &str) -> bool {
        matches!(self.peek(), Some(Token::Ident(name)) if name == keyword)
    }

    fn keyword_at(&self, offset: usize, keyword: &str) -> bool {
        matches!(self.peek_at(offset), Some(Token::Ident(name)) if name == keyword)
    }

    fn span(&self) -> Span {
        self.tokens.get(self.position).map_or(self.end, |lexed| lexed.span)
    }

    fn previous_span(&self) -> Span {
        self.tokens.get(self.position.wrapping_sub(1)).map_or(self.end, |lexed| lexed.span)
    }

    fn advance(&mut self) -> Option<Lexed> {
        let lexed = self.tokens.get(self.position).cloned();
        self.position += 1;
        lexed
    }

    fn eat(&mut self, token: &Token) -> bool {
        let matched = self.at(token);
        if matched {
            self.position += 1;
        }
        matched
    }

    fn eat_keyword(&mut self, keyword: &str) -> bool {
        let matched = self.at_keyword(keyword);
        if matched {
            self.position += 1;
        }
        matched
    }

    fn expect(&mut self, token: &Token, description: &str) -> Result<Span> {
        if self.at(token) {
            Ok(self.advance().map(|lexed| lexed.span).unwrap_or(self.end))
        } else {
            Err(self.error(format!("expected {description}")))
        }
    }

    fn expect_keyword(&mut self, keyword: &str) -> Result<Span> {
        if self.at_keyword(keyword) {
            Ok(self.advance().map(|lexed| lexed.span).unwrap_or(self.end))
        } else {
            Err(self.error(format!("expected `{keyword}`")))
        }
    }

    fn ident(&mut self) -> Result<Ident> {
        match self.peek() {
            Some(Token::Ident(name)) if !is_reserved(name) => {
                let name = name.clone();
                let span = self.advance().map(|lexed| lexed.span).unwrap_or(self.end);
                Ok(Ident { name, span })
            }
            _ => Err(self.error("expected identifier")),
        }
    }

    fn error(&self, message: impl Into<String>) -> Diagnostic {
        let found = match self.peek() {
            Some(Token::Ident(name)) => format!("`{name}`"),
            Some(Token::Integer(digits)) => format!("`{digits}`"),
            Some(Token::Decimal(digits)) => format!("`{digits}`"),
            Some(Token::Str(_) | Token::Interpolated(_)) => "string literal".to_owned(),
            Some(Token::Char(_)) => "character literal".to_owned(),
            Some(token) => format!("`{}`", punctuation(token)),
            None => "end of file".to_owned(),
        };
        Diagnostic::new(self.span(), format!("{}, found {found}", message.into()))
    }

    fn with_struct_literals<T>(&mut self, allowed: bool, parse: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        let previous = std::mem::replace(&mut self.struct_literals_allowed, allowed);
        let result = parse(self);
        self.struct_literals_allowed = previous;
        result
    }

    fn comma_separated<T>(&mut self, close: &Token, mut parse: impl FnMut(&mut Self) -> Result<T>) -> Result<Vec<T>> {
        let mut items = Vec::new();
        while !self.at(close) {
            items.push(parse(self)?);
            if !self.eat(&Token::Comma) {
                break;
            }
        }
        self.expect(close, &format!("`{}`", punctuation(close)))?;
        Ok(items)
    }
}

const RESERVED: &[&str] = &[
    "fn", "method", "mut", "const", "pub", "type", "opaque", "tag", "trait", "impl", "for", "where", "ensures", "modifies", "match", "let",
    "ideal", "fact", "prop", "by", "update", "with", "if", "else", "while", "return", "break", "continue", "use", "as", "is",
    "forall", "old", "typeof", "plane", "shape", "extern", "true", "false", "self", "struct", "pattern", "never",
];

fn is_reserved(name: &str) -> bool {
    RESERVED.contains(&name)
}

fn punctuation(token: &Token) -> &'static str {
    match token {
        Token::LParen => "(",
        Token::RParen => ")",
        Token::LBrace => "{",
        Token::RBrace => "}",
        Token::LBracket => "[",
        Token::RBracket => "]",
        Token::Lt => "<",
        Token::Gt => ">",
        Token::Le => "<=",
        Token::Ge => ">=",
        Token::EqEq => "==",
        Token::Ne => "!=",
        Token::Eq => "=",
        Token::Iff => "<=>",
        Token::Implies => "=>",
        Token::Arrow => "->",
        Token::AndAnd => "&&",
        Token::OrOr => "||",
        Token::Amp => "&",
        Token::Pipe => "|",
        Token::Bang => "!",
        Token::Plus => "+",
        Token::PlusPlus => "++",
        Token::Minus => "-",
        Token::Star => "*",
        Token::Slash => "/",
        Token::Percent => "%",
        Token::Caret => "^",
        Token::Dot => ".",
        Token::DotDot => "..",
        Token::Comma => ",",
        Token::Semi => ";",
        Token::Colon => ":",
        Token::ColonColon => "::",
        Token::Ident(_) | Token::Integer(_) | Token::Decimal(_) | Token::Str(_) | Token::Interpolated(_) | Token::Char(_) => "",
    }
}

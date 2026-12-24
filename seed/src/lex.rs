use crate::fault::{Fault, Res, Span};

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    Ident(String),
    Int(i128),
    Str(Vec<u8>),
    Format(Vec<Part>),
    Punct(&'static str),
    End,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Part {
    Text(Vec<u8>),
    Hole(Vec<Token>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub tok: Tok,
    pub span: Span,
}

const PUNCTS: [&str; 46] = [
    "<=>", "=>", "==", "!=", "<=", ">=", "&&", "||", "<<", ">>", "++", "->", "::", "..", "+=", "-=", "*=", "/=", "%=", "+", "-", "*", "/", "%", "&", "|", "^", "!", "<", ">", "=", ".", ",", ";", ":", "(", ")", "[", "]", "{", "}", "@", "$", "?", "#", "~",
];

pub fn lex(file: u32, text: &str) -> Res<Vec<Token>> {
    lex_range(file, text, 0, text.len())
}

fn lex_range(file: u32, text: &str, from: usize, to: usize) -> Res<Vec<Token>> {
    let bytes = &text.as_bytes()[..to];
    let mut tokens = Vec::new();
    let mut at = from;
    while at < bytes.len() {
        let span = Span { file, at: at as u32 };
        let byte = bytes[at];
        if byte.is_ascii_whitespace() {
            at += 1;
        } else if bytes[at..].starts_with(b"//") {
            at += bytes[at..].iter().position(|byte| *byte == b'\n').unwrap_or(bytes.len() - at);
        } else if byte.is_ascii_alphabetic() || byte == b'_' {
            let length = bytes[at..].iter().position(|byte| !byte.is_ascii_alphanumeric() && *byte != b'_').unwrap_or(bytes.len() - at);
            tokens.push(Token { tok: Tok::Ident(text[at..at + length].to_owned()), span });
            at += length;
        } else if byte.is_ascii_digit() {
            let length = bytes[at..].iter().position(|byte| !byte.is_ascii_alphanumeric() && *byte != b'_').unwrap_or(bytes.len() - at);
            tokens.push(Token { tok: Tok::Int(number(&text[at..at + length], span)?), span });
            at += length;
            if bytes.get(at) == Some(&b'.') && bytes.get(at + 1).is_some_and(u8::is_ascii_digit) {
                at += 1 + bytes[at + 1..].iter().position(|byte| !byte.is_ascii_digit()).unwrap_or(bytes.len() - at - 1);
            }
        } else if byte == b'"' {
            let (tok, end) = string(file, text, at, to)?;
            tokens.push(Token { tok, span });
            at = end;
        } else if byte == b'\'' {
            let (value, length) = character(&bytes[at..], span)?;
            tokens.push(Token { tok: Tok::Int(value), span });
            at += length;
        } else {
            let punct = PUNCTS.iter().find(|punct| bytes[at..].starts_with(punct.as_bytes())).ok_or_else(|| Fault::new(span, format!("unexpected character `{}`", byte as char)))?;
            tokens.push(Token { tok: Tok::Punct(punct), span });
            at += punct.len();
        }
    }
    tokens.push(Token { tok: Tok::End, span: Span { file, at: bytes.len() as u32 } });
    Ok(tokens)
}

fn number(text: &str, span: Span) -> Res<i128> {
    let digits = text.replace('_', "");
    let parsed = match digits.get(..2) {
        Some("0x") => i128::from_str_radix(&digits[2..], 16),
        Some("0b") => i128::from_str_radix(&digits[2..], 2),
        _ => digits.parse(),
    };
    parsed.map_err(|_| Fault::new(span, format!("`{text}` is not a number")))
}

fn escape(bytes: &[u8], span: Span) -> Res<(u8, usize)> {
    match bytes {
        [b'\\', b'n', ..] => Ok((b'\n', 2)),
        [b'\\', b't', ..] => Ok((b'\t', 2)),
        [b'\\', b'r', ..] => Ok((b'\r', 2)),
        [b'\\', b'0', ..] => Ok((0, 2)),
        [b'\\', b'\\', ..] => Ok((b'\\', 2)),
        [b'\\', b'"', ..] => Ok((b'"', 2)),
        [b'\\', b'\'', ..] => Ok((b'\'', 2)),
        [b'\\', b'{', ..] => Ok((b'{', 2)),
        [b'\\', b'}', ..] => Ok((b'}', 2)),
        [b'\\', ..] => Err(Fault::new(span, "unknown escape".to_owned())),
        [byte, ..] => Ok((*byte, 1)),
        [] => Err(Fault::new(span, "the file ends inside a literal".to_owned())),
    }
}

fn hole_end(bytes: &[u8], open: usize, span: Span) -> Res<usize> {
    let mut depth = 0;
    for (at, byte) in bytes.iter().enumerate().skip(open) {
        depth += (*byte == b'{') as i32 - (*byte == b'}') as i32;
        if depth == 0 {
            return Ok(at);
        }
    }
    Err(Fault::new(span, "this `{` is never closed; write `\\{` for a brace".to_owned()))
}

fn string(file: u32, text: &str, start: usize, to: usize) -> Res<(Tok, usize)> {
    let bytes = &text.as_bytes()[..to];
    let span = Span { file, at: start as u32 };
    let mut parts = Vec::new();
    let mut piece = Vec::new();
    let mut at = start + 1;
    while bytes.get(at) != Some(&b'"') {
        if bytes.get(at) == Some(&b'{') {
            let close = hole_end(bytes, at, span)?;
            parts.push(Part::Text(std::mem::take(&mut piece)));
            parts.push(Part::Hole(lex_range(file, text, at + 1, close)?));
            at = close + 1;
        } else {
            let (byte, length) = escape(&bytes[at.min(bytes.len())..], span)?;
            piece.push(byte);
            at += length;
        }
    }
    if parts.is_empty() {
        return Ok((Tok::Str(piece), at + 1));
    }
    parts.push(Part::Text(piece));
    Ok((Tok::Format(parts), at + 1))
}

fn character(bytes: &[u8], span: Span) -> Res<(i128, usize)> {
    let (byte, length) = escape(&bytes[1..], span)?;
    match bytes.get(1 + length) {
        Some(b'\'') => Ok((byte as i128, length + 2)),
        _ => Err(Fault::new(span, "a character literal holds one byte".to_owned())),
    }
}

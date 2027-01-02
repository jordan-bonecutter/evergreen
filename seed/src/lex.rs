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
        } else if byte == b'"' || byte == b'`' {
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

fn delimiter_width(bytes: &[u8], open: usize) -> usize {
    if bytes.get(open + 1) == Some(&bytes[open]) && bytes.get(open + 2) == Some(&bytes[open]) { 3 } else { 1 }
}

fn line_end_length(bytes: &[u8], at: usize) -> usize {
    match bytes.get(at..) {
        Some([b'\n', ..]) => 1,
        Some([b'\r', b'\n', ..]) => 2,
        _ => 0,
    }
}

fn unclosed(file: u32, bytes: &[u8], open: usize) -> Fault {
    let span = Span { file, at: open as u32 };
    if bytes[open] == b'{' {
        return Fault::new(span, "this `{` opens a hole that no `}` closes; write `\\{` for a brace that is text".to_owned());
    }
    let delimiter = String::from_utf8_lossy(&bytes[open..open + delimiter_width(bytes, open)]).into_owned();
    Fault::new(span, format!("this literal opens with `{delimiter}` and is never closed; it runs to the next `{delimiter}`"))
}

fn literal_close(file: u32, bytes: &[u8], open: usize) -> Res<usize> {
    let quote = bytes[open];
    let width = delimiter_width(bytes, open);
    let mut at = open + width;
    while at + width <= bytes.len() {
        if bytes[at] == quote && delimiter_width(bytes, at) >= width {
            return Ok(at);
        }
        if quote == b'"' && bytes[at] == b'\\' {
            at += 2;
        } else if quote == b'"' && bytes[at] == b'{' {
            at = hole_end(file, bytes, at)? + 1;
        } else {
            at += 1;
        }
    }
    Err(unclosed(file, bytes, open))
}

fn hole_end(file: u32, bytes: &[u8], open: usize) -> Res<usize> {
    let mut depth = 0;
    let mut at = open;
    while at < bytes.len() {
        let byte = bytes[at];
        if byte == b'"' || byte == b'`' {
            at = literal_close(file, bytes, at).map_err(|_| unclosed(file, bytes, open))? + delimiter_width(bytes, at);
        } else if byte == b'\'' {
            at += if bytes.get(at + 1) == Some(&b'\\') { 4 } else { 3 };
        } else {
            depth += (byte == b'{') as i32 - (byte == b'}') as i32;
            if depth == 0 {
                return Ok(at);
            }
            at += 1;
        }
    }
    Err(unclosed(file, bytes, open))
}

struct TextBlock<'a> {
    from: usize,
    end: usize,
    margin: &'a [u8],
}

fn block(file: u32, bytes: &[u8], open: usize, width: usize, close: usize) -> Res<TextBlock<'_>> {
    let from = open + width + line_end_length(&bytes[..close], open + width);
    if width != 3 || from == open + width {
        return Ok(TextBlock { from: open + width, end: close, margin: &[] });
    }
    let mut margin = close;
    while margin > from && (bytes[margin - 1] == b' ' || bytes[margin - 1] == b'\t') {
        margin -= 1;
    }
    if bytes[margin - 1] != b'\n' {
        return Err(Fault::new(Span { file, at: close as u32 }, "a literal that starts on the line after its opening delimiter ends with its closing delimiter on a line of its own".to_owned()));
    }
    let end = if margin == from {
        from
    } else if margin >= from + 2 && bytes[margin - 2] == b'\r' {
        margin - 2
    } else {
        margin - 1
    };
    Ok(TextBlock { from, end, margin: &bytes[margin..close] })
}

fn line(file: u32, bytes: &[u8], block: &TextBlock, at: usize) -> Res<usize> {
    if at >= block.end {
        return Ok(at);
    }
    if bytes[at..block.end].starts_with(block.margin) {
        return Ok(at + block.margin.len());
    }
    let mut blank = at;
    while blank < block.end && (bytes[blank] == b' ' || bytes[blank] == b'\t') {
        blank += 1;
    }
    if blank < block.end && line_end_length(&bytes[..block.end], blank) == 0 {
        return Err(Fault::new(Span { file, at: at as u32 }, "this line starts left of the closing delimiter of its literal, and the tabs before that delimiter come off every line".to_owned()));
    }
    Ok(blank)
}

fn string(file: u32, text: &str, open: usize, to: usize) -> Res<(Tok, usize)> {
    let bytes = &text.as_bytes()[..to];
    let span = Span { file, at: open as u32 };
    let raw = bytes[open] == b'`';
    let width = delimiter_width(bytes, open);
    let close = literal_close(file, bytes, open)?;
    let block = block(file, bytes, open, width, close)?;
    let mut parts = Vec::new();
    let mut piece = Vec::new();
    let mut at = line(file, bytes, &block, block.from)?;
    while at < block.end {
        if bytes[at] == b'{' && !raw {
            let end = hole_end(file, &bytes[..block.end], at)?;
            parts.push(Part::Text(std::mem::take(&mut piece)));
            parts.push(Part::Hole(lex_range(file, text, at + 1, end)?));
            at = end + 1;
        } else {
            let (byte, length) = if raw { (bytes[at], 1) } else { escape(&bytes[at..], span)? };
            piece.push(byte);
            at += length;
            if bytes[at - 1] == b'\n' {
                at = line(file, bytes, &block, at)?;
            }
        }
    }
    if parts.is_empty() {
        return Ok((Tok::Str(piece), close + width));
    }
    parts.push(Part::Text(piece));
    Ok((Tok::Format(parts), close + width))
}

fn character(bytes: &[u8], span: Span) -> Res<(i128, usize)> {
    let (byte, length) = escape(&bytes[1..], span)?;
    match bytes.get(1 + length) {
        Some(b'\'') => Ok((byte as i128, length + 2)),
        _ => Err(Fault::new(span, "a character literal holds one byte".to_owned())),
    }
}

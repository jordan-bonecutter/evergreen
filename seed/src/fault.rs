#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Span {
    pub file: u32,
    pub at: u32,
}

#[derive(Debug)]
pub struct Fault {
    pub span: Span,
    pub message: String,
    pub actual: bool,
}

pub type Res<T> = Result<T, Fault>;

impl Fault {
    pub fn new(span: Span, message: String) -> Fault {
        Fault { span, message, actual: false }
    }

    pub fn actual(span: Span) -> Fault {
        Fault { span, message: "this runs at runtime, so it cannot be used at compile time".to_owned(), actual: true }
    }
}

pub fn fail<T>(span: Span, message: impl Into<String>) -> Res<T> {
    Err(Fault::new(span, message.into()))
}

pub fn locate(path: &str, text: &str, at: u32) -> String {
    let before = &text[..(at as usize).min(text.len())];
    let line = before.matches('\n').count() + 1;
    let column = before.len() - before.rfind('\n').map_or(0, |newline| newline + 1) + 1;
    format!("{path}:{line}:{column}")
}

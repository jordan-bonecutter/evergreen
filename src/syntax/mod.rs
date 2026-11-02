pub mod ast;
pub mod desugar;
pub mod lexer;
mod parser;

pub use parser::parse_module;

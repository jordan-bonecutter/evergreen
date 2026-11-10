use crate::codegen::core::{DataRef, FnRef, OpRef};

#[derive(Debug, Clone)]
pub enum Code {
    Constant(i64),
    Literal(Vec<u8>),
    Data(DataRef),
    Frame,
    Stack,
    Result,
    Address,
    Load(u32),
    Store(u32),
    Narrow(u32),
    Add,
    Multiply,
    Equal,
    Unequal,
    Copy,
    Op { op: OpRef, operands: u32, produces: bool },
    Reserve(u32),
    Release(u32),
    Call(FnRef),
    Panic,
    If { then: Vec<Code>, otherwise: Vec<Code> },
    Switch { arms: Vec<Vec<Code>>, targets: Vec<usize>, otherwise: Vec<Code> },
    Loop { test: Vec<Code>, body: Vec<Code> },
    Break,
    Continue,
    Return,
}

pub struct Routine {
    pub frame: u32,
    pub depth: u32,
    pub body: Vec<Code>,
}

pub fn deepest(code: &[Code], start: i64) -> i64 {
    let mut depth = start;
    let mut deepest = start;
    for step in code {
        let within = match step {
            Code::If { then, otherwise } => deepest_of([then, otherwise], depth - 1),
            Code::Switch { arms, otherwise, .. } => deepest_of(arms.iter().chain([otherwise]), depth - 1),
            Code::Loop { test, body } => deepest_of([test, body], depth),
            _ => depth,
        };
        depth += match step {
            Code::Constant(_) | Code::Literal(_) | Code::Data(_) | Code::Frame | Code::Stack | Code::Result => 1,
            Code::Address | Code::Load(_) | Code::Narrow(_) | Code::Reserve(_) | Code::Release(_) | Code::Panic | Code::Loop { .. } | Code::Break | Code::Continue | Code::Return => 0,
            Code::Add | Code::Multiply | Code::Equal | Code::Unequal | Code::Call(_) | Code::If { .. } | Code::Switch { .. } => -1,
            Code::Store(_) => -2,
            Code::Copy => -3,
            Code::Op { operands, produces, .. } => i64::from(*produces) - i64::from(*operands),
        };
        deepest = deepest.max(depth).max(within);
    }
    deepest
}

fn deepest_of<'a>(blocks: impl IntoIterator<Item = &'a Vec<Code>>, start: i64) -> i64 {
    blocks.into_iter().map(|block| deepest(block, start)).max().unwrap_or(start)
}

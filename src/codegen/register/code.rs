use crate::codegen::core::{DataRef, FnRef, OpRef};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Label(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Virtual(pub u32);

#[derive(Debug, Clone)]
pub enum Code<R> {
    Constant { to: R, value: i64 },
    Literal { to: R, bytes: Vec<u8> },
    Data { to: R, blob: DataRef },
    FrameAddress { to: R, offset: i32 },
    StackAddress { to: R, offset: i32 },
    Move { to: R, from: R },
    Load { to: R, base: R, size: u32 },
    LoadFrame { to: R, offset: i32, size: u32 },
    Store { base: R, from: R, size: u32 },
    StoreFrame { offset: i32, from: R, size: u32 },
    Narrow { to: R, size: u32 },
    AddConstant { to: R, value: i64 },
    Add { to: R, from: R },
    Multiply { to: R, from: R },
    Equal { to: R, from: R },
    Unequal { to: R, from: R },
    Copy { to: R, from: R, count: R },
    Op { op: OpRef, result: Option<R>, operands: Vec<R> },
    Reserve(u32),
    Release(u32),
    Call { callee: FnRef, result: R },
    Panic,
    Label(Label),
    Jump(Label),
    JumpIfZero { condition: R, to: Label },
    Return,
}

impl<R: Copy> Code<R> {
    pub fn reads(&self) -> Vec<R> {
        match self {
            Code::Move { from, .. } | Code::StoreFrame { from, .. } => vec![*from],
            Code::Load { base, .. } => vec![*base],
            Code::Store { base, from, .. } => vec![*base, *from],
            Code::Narrow { to, .. } | Code::AddConstant { to, .. } => vec![*to],
            Code::Add { to, from } | Code::Multiply { to, from } | Code::Equal { to, from } | Code::Unequal { to, from } => vec![*to, *from],
            Code::Copy { to, from, count } => vec![*to, *from, *count],
            Code::Op { operands, .. } => operands.clone(),
            Code::Call { result, .. } => vec![*result],
            Code::JumpIfZero { condition, .. } => vec![*condition],
            _ => Vec::new(),
        }
    }

    pub fn makes(&self) -> Option<R> {
        match self {
            Code::Constant { to, .. } | Code::Literal { to, .. } | Code::Data { to, .. } | Code::FrameAddress { to, .. } | Code::StackAddress { to, .. } | Code::Move { to, .. } | Code::Load { to, .. } | Code::LoadFrame { to, .. } => Some(*to),
            Code::Op { result, .. } => *result,
            _ => None,
        }
    }

    pub fn placed<S>(self, at: &mut impl FnMut(R) -> S) -> Code<S> {
        match self {
            Code::Constant { to, value } => Code::Constant { to: at(to), value },
            Code::Literal { to, bytes } => Code::Literal { to: at(to), bytes },
            Code::Data { to, blob } => Code::Data { to: at(to), blob },
            Code::FrameAddress { to, offset } => Code::FrameAddress { to: at(to), offset },
            Code::StackAddress { to, offset } => Code::StackAddress { to: at(to), offset },
            Code::Move { to, from } => Code::Move { to: at(to), from: at(from) },
            Code::Load { to, base, size } => Code::Load { to: at(to), base: at(base), size },
            Code::LoadFrame { to, offset, size } => Code::LoadFrame { to: at(to), offset, size },
            Code::Store { base, from, size } => Code::Store { base: at(base), from: at(from), size },
            Code::StoreFrame { offset, from, size } => Code::StoreFrame { offset, from: at(from), size },
            Code::Narrow { to, size } => Code::Narrow { to: at(to), size },
            Code::AddConstant { to, value } => Code::AddConstant { to: at(to), value },
            Code::Add { to, from } => Code::Add { to: at(to), from: at(from) },
            Code::Multiply { to, from } => Code::Multiply { to: at(to), from: at(from) },
            Code::Equal { to, from } => Code::Equal { to: at(to), from: at(from) },
            Code::Unequal { to, from } => Code::Unequal { to: at(to), from: at(from) },
            Code::Copy { to, from, count } => Code::Copy { to: at(to), from: at(from), count: at(count) },
            Code::Op { op, result, operands } => Code::Op { op, result: result.map(&mut *at), operands: operands.into_iter().map(&mut *at).collect() },
            Code::Reserve(size) => Code::Reserve(size),
            Code::Release(size) => Code::Release(size),
            Code::Call { callee, result } => Code::Call { callee, result: at(result) },
            Code::Panic => Code::Panic,
            Code::Label(label) => Code::Label(label),
            Code::Jump(label) => Code::Jump(label),
            Code::JumpIfZero { condition, to } => Code::JumpIfZero { condition: at(condition), to },
            Code::Return => Code::Return,
        }
    }
}

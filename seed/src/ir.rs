use std::rc::Rc;

use crate::eval::OpId;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub slot: u32,
    pub offset: u32,
}

pub struct Slot {
    pub size: u32,
    pub alignment: u32,
    pub incoming: Option<u32>,
}

pub type Sized = (Place, u32);

pub enum Inst {
    Literal { to: Place, bytes: Rc<Vec<u8>> },
    Copy { to: Place, from: Place, size: u32 },
    Address { to: Place, of: Place },
    DataAddress { to: Place, data: u32 },
    Load { to: Place, pointer: Place, offset: u32, size: u32 },
    Store { pointer: Place, offset: u32, from: Place, size: u32 },
    Element { to: Place, pointer: Place, index: Sized, stride: u32 },
    Offset { to: Place, pointer: Place, by: u32 },
    Op { op: OpId, arguments: Vec<Sized>, result: Sized },
    Call { function: u32, arguments: Vec<Sized>, result: Sized },
    Block,
    Loop,
    If(Sized),
    Else,
    End,
    Branch(u32),
    Return(Sized),
}

pub struct Function {
    pub slots: Vec<Slot>,
    pub insts: Vec<Inst>,
}

pub struct Program {
    pub functions: Vec<Function>,
    pub data: Vec<Rc<Vec<u8>>>,
}

pub fn call_layout(result: u32, arguments: impl Iterator<Item = u32>) -> (Vec<u32>, u32) {
    let mut total = result.div_ceil(8) * 8;
    let offsets = arguments
        .map(|size| {
            let offset = total;
            total += size.div_ceil(8) * 8;
            offset
        })
        .collect();
    (offsets, total)
}

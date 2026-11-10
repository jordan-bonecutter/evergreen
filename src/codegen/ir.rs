#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Width {
    B1,
    B2,
    B4,
    B8,
}

impl Width {
    pub fn of_size(size: u32) -> Option<Width> {
        match size {
            1 => Some(Width::B1),
            2 => Some(Width::B2),
            4 => Some(Width::B4),
            8 => Some(Width::B8),
            _ => None,
        }
    }

    pub fn bytes(self) -> u32 {
        match self {
            Width::B1 => 1,
            Width::B2 => 2,
            Width::B4 => 4,
            Width::B8 => 8,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FnRef(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DataRef(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpRef(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Operand {
    pub offset: i32,
    pub size: u32,
}

pub const RETURN_SLOT: i32 = -8;
pub const SELF_SLOT: i32 = 16;

#[derive(Debug, Clone)]
pub enum Inst {
    Const(i64),
    Literal(Vec<u8>),
    Data(DataRef),
    Frame(i32),
    Outgoing(i32),
    AddConst(i64),
    Load { offset: i32, width: Width },
    LoadFrame { offset: i32, width: Width },
    StoreFrame { offset: i32, width: Width },
    Store { width: Width },
    ToB,
    Swap,
    Push,
    Pop,
    PopA,
    Add,
    Multiply,
    Equal,
    Unequal,
    Copy(u32),
    CopyN,
    CopyToFrame { offset: i32, size: u32 },
    CopyFromFrame { offset: i32, size: u32 },
    CopyToOutgoing { offset: i32, size: u32 },
    Reserve(i32),
    Release(i32),
    Call(FnRef),
    Op { op: OpRef, operands: Vec<Operand>, produces: bool },
    Panic,
    If { then: Vec<Inst>, otherwise: Vec<Inst> },
    Loop { condition: Vec<Inst>, body: Vec<Inst> },
    Break,
    Continue,
    Return,
}

pub struct Function {
    pub body: Vec<Inst>,
    pub frame_size: u32,
}

use super::Generator;
use super::ir::{Cond, FnRef, Function, HostOp, Inst, Op, RETURN_SLOT, Width};
use super::layout::align_up;
use crate::diagnostics::{Diagnostic, Result};

const RUNTIME_END: u32 = 1024 + 4096;
const STACK_SIZE: u32 = 1 << 20;
const PAGE: u32 = 65536;
const FP: u32 = 1;
const A: u32 = 2;
const B: u32 = 3;
const FIRST_SLOT: u32 = 4;

pub struct ResultKind {
    pub width: Option<Width>,
    pub signed: bool,
}

#[derive(Default)]
struct Code {
    bytes: Vec<u8>,
}

impl Code {
    fn op(&mut self, byte: u8) {
        self.bytes.push(byte);
    }

    fn uleb(&mut self, mut value: u64) {
        loop {
            let byte = (value & 0x7F) as u8;
            value >>= 7;
            if value == 0 {
                self.bytes.push(byte);
                return;
            }
            self.bytes.push(byte | 0x80);
        }
    }

    fn sleb(&mut self, mut value: i64) {
        loop {
            let byte = (value & 0x7F) as u8;
            value >>= 7;
            let done = (value == 0 && byte & 0x40 == 0) || (value == -1 && byte & 0x40 != 0);
            if done {
                self.bytes.push(byte);
                return;
            }
            self.bytes.push(byte | 0x80);
        }
    }

    fn local_get(&mut self, index: u32) {
        self.op(0x20);
        self.uleb(index as u64);
    }

    fn local_set(&mut self, index: u32) {
        self.op(0x21);
        self.uleb(index as u64);
    }

    fn global_get(&mut self, index: u32) {
        self.op(0x23);
        self.uleb(index as u64);
    }

    fn global_set(&mut self, index: u32) {
        self.op(0x24);
        self.uleb(index as u64);
    }

    fn i64_const(&mut self, value: i64) {
        self.op(0x42);
        self.sleb(value);
    }

    fn i32_const(&mut self, value: i32) {
        self.op(0x41);
        self.sleb(value as i64);
    }

    fn wrap(&mut self) {
        self.op(0xA7);
    }

    fn memarg(&mut self) {
        self.op(0x00);
        self.op(0x00);
    }

    fn load(&mut self, width: Width, signed: bool) {
        self.op(match (width, signed) {
            (Width::B8, _) => 0x29,
            (Width::B1, true) => 0x30,
            (Width::B1, false) => 0x31,
            (Width::B2, true) => 0x32,
            (Width::B2, false) => 0x33,
            (Width::B4, true) => 0x34,
            (Width::B4, false) => 0x35,
        });
        self.memarg();
    }

    fn store(&mut self, width: Width) {
        self.op(match width {
            Width::B8 => 0x37,
            Width::B1 => 0x3C,
            Width::B2 => 0x3D,
            Width::B4 => 0x3E,
        });
        self.memarg();
    }

    fn memory_copy(&mut self) {
        self.bytes.extend_from_slice(&[0xFC, 0x0A, 0x00, 0x00]);
    }

    fn call(&mut self, index: u32) {
        self.op(0x10);
        self.uleb(index as u64);
    }

    fn br(&mut self, depth: u32) {
        self.op(0x0C);
        self.uleb(depth as u64);
    }

    fn br_if(&mut self, depth: u32) {
        self.op(0x0D);
        self.uleb(depth as u64);
    }

    fn section(&mut self, id: u8, payload: &[u8]) {
        self.op(id);
        self.uleb(payload.len() as u64);
        self.bytes.extend_from_slice(payload);
    }
}

struct Emitter {
    data_addresses: Vec<u32>,
    arena_base: u32,
    stack_bottom: u32,
    code: Code,
    depth: u32,
    labels: u32,
    loops: Vec<u32>,
}

pub fn emit(generator: &Generator, main: FnRef, result: ResultKind) -> Result<Vec<u8>> {
    let mut data_addresses = Vec::new();
    let mut cursor = RUNTIME_END;
    for blob in &generator.data {
        cursor = align_up(cursor, 8);
        data_addresses.push(cursor);
        cursor += blob.len() as u32;
    }
    let stack_bottom = align_up(cursor, 16);
    let stack_top = stack_bottom + STACK_SIZE;
    let arena_base = align_up(stack_top, PAGE);
    let mut emitter = Emitter { data_addresses, arena_base, stack_bottom, code: Code::default(), depth: 0, labels: 0, loops: Vec::new() };
    let function_count = generator.functions.len() as u32;
    let mut bodies: Vec<Vec<u8>> = Vec::new();
    for function in &generator.functions {
        bodies.push(emitter.function(function)?);
    }
    bodies.push(emitter.entry(main, &result));
    let mut module = Code::default();
    module.bytes.extend_from_slice(&[0x00, b'a', b's', b'm', 1, 0, 0, 0]);
    let mut types = Code::default();
    types.uleb(3);
    types.bytes.extend_from_slice(&[0x60, 1, 0x7E, 0]);
    types.bytes.extend_from_slice(&[0x60, 2, 0x7E, 0x7E, 1, 0x7E]);
    types.bytes.extend_from_slice(&[0x60, 0, 1, 0x7E]);
    module.section(1, &types.bytes);
    let mut imports = Code::default();
    imports.uleb(1);
    name(&mut imports, "evergreen");
    name(&mut imports, "console_write");
    imports.bytes.extend_from_slice(&[0x00, 1]);
    module.section(2, &imports.bytes);
    let mut functions = Code::default();
    functions.uleb(function_count as u64 + 1);
    for _ in 0..function_count {
        functions.uleb(0);
    }
    functions.uleb(2);
    module.section(3, &functions.bytes);
    let mut memory = Code::default();
    memory.uleb(1);
    memory.op(0x00);
    memory.uleb((arena_base / PAGE) as u64);
    module.section(5, &memory.bytes);
    let mut globals = Code::default();
    globals.uleb(1);
    globals.bytes.extend_from_slice(&[0x7E, 0x01]);
    globals.i64_const(stack_top as i64);
    globals.op(0x0B);
    module.section(6, &globals.bytes);
    let mut exports = Code::default();
    exports.uleb(2);
    name(&mut exports, "memory");
    exports.bytes.extend_from_slice(&[0x02, 0]);
    name(&mut exports, "main");
    exports.op(0x00);
    exports.uleb(function_count as u64 + 1);
    module.section(7, &exports.bytes);
    let mut code = Code::default();
    code.uleb(bodies.len() as u64);
    for body in &bodies {
        code.uleb(body.len() as u64);
        code.bytes.extend_from_slice(body);
    }
    module.section(10, &code.bytes);
    if !generator.data.is_empty() {
        let mut data = Code::default();
        data.uleb(generator.data.len() as u64);
        for (blob, address) in generator.data.iter().zip(&emitter.data_addresses) {
            data.op(0x00);
            data.i32_const(*address as i32);
            data.op(0x0B);
            data.uleb(blob.len() as u64);
            data.bytes.extend_from_slice(blob);
        }
        module.section(11, &data.bytes);
    }
    Ok(module.bytes)
}

fn name(code: &mut Code, text: &str) {
    code.uleb(text.len() as u64);
    code.bytes.extend_from_slice(text.as_bytes());
}

fn max_depth(insts: &[Inst], current: u32) -> u32 {
    let mut depth = current;
    let mut max = current;
    for inst in insts {
        match inst {
            Inst::Push => {
                depth += 1;
                max = max.max(depth);
            }
            Inst::Pop | Inst::PopA | Inst::CopyN => depth -= 1,
            Inst::If { then, otherwise } => {
                max = max.max(max_depth(then, depth)).max(max_depth(otherwise, depth));
            }
            Inst::Loop { condition, body } => {
                max = max.max(max_depth(condition, depth)).max(max_depth(body, depth));
            }
            _ => {}
        }
    }
    max
}

impl Emitter {
    fn function(&mut self, function: &Function) -> Result<Vec<u8>> {
        self.code = Code::default();
        self.depth = 0;
        self.labels = 0;
        let slots = max_depth(&function.body, 0);
        let code = &mut self.code;
        code.uleb(1);
        code.uleb((FIRST_SLOT - 1 + slots) as u64);
        code.op(0x7E);
        code.global_get(0);
        code.i64_const(16);
        code.op(0x7D);
        code.local_set(FP);
        code.local_get(FP);
        code.i64_const(function.frame_size as i64);
        code.op(0x7D);
        code.global_set(0);
        code.global_get(0);
        code.i64_const(self.stack_bottom as i64);
        code.op(0x54);
        code.op(0x04);
        code.op(0x40);
        code.op(0x00);
        code.op(0x0B);
        code.local_get(FP);
        code.i64_const(RETURN_SLOT as i64);
        code.op(0x7C);
        code.wrap();
        code.local_get(0);
        code.store(Width::B8);
        code.op(0x02);
        code.op(0x40);
        self.body(&function.body)?;
        let code = &mut self.code;
        code.op(0x0B);
        code.local_get(FP);
        code.i64_const(16);
        code.op(0x7C);
        code.global_set(0);
        code.op(0x0B);
        Ok(std::mem::take(&mut self.code).bytes)
    }

    fn entry(&mut self, main: FnRef, result: &ResultKind) -> Vec<u8> {
        let mut code = Code::default();
        code.uleb(1);
        code.uleb(1);
        code.op(0x7E);
        code.global_get(0);
        code.i64_const(16);
        code.op(0x7D);
        code.op(0x22);
        code.uleb(0);
        code.global_set(0);
        code.local_get(0);
        code.call(1 + main.0);
        match result.width {
            Some(width) => {
                code.local_get(0);
                code.wrap();
                code.load(width, result.signed);
            }
            None => code.i64_const(0),
        }
        code.op(0x0B);
        code.bytes
    }

    fn body(&mut self, insts: &[Inst]) -> Result<()> {
        for inst in insts {
            self.inst(inst)?;
        }
        Ok(())
    }

    fn frame_address(&mut self, offset: i32) {
        self.code.local_get(FP);
        if offset != 0 {
            self.code.i64_const(offset as i64);
            self.code.op(0x7C);
        }
    }

    fn outgoing_address(&mut self, offset: i32) {
        self.code.global_get(0);
        if offset != 0 {
            self.code.i64_const(offset as i64);
            self.code.op(0x7C);
        }
    }

    fn slot(&self) -> u32 {
        FIRST_SLOT + self.depth
    }

    fn inst(&mut self, inst: &Inst) -> Result<()> {
        match inst {
            Inst::Const(value) => {
                self.code.i64_const(*value);
                self.code.local_set(A);
            }
            Inst::Data(blob) => {
                self.code.i64_const(self.data_addresses[blob.0 as usize] as i64);
                self.code.local_set(A);
            }
            Inst::Frame(offset) => {
                self.frame_address(*offset);
                self.code.local_set(A);
            }
            Inst::Outgoing(offset) => {
                self.outgoing_address(*offset);
                self.code.local_set(A);
            }
            Inst::AddConst(value) => {
                self.code.local_get(A);
                self.code.i64_const(*value);
                self.code.op(0x7C);
                self.code.local_set(A);
            }
            Inst::Load { offset, width, signed } => {
                self.code.local_get(A);
                if *offset != 0 {
                    self.code.i64_const(*offset as i64);
                    self.code.op(0x7C);
                }
                self.code.wrap();
                self.code.load(*width, *signed);
                self.code.local_set(A);
            }
            Inst::LoadFrame { offset, width, signed } => {
                self.frame_address(*offset);
                self.code.wrap();
                self.code.load(*width, *signed);
                self.code.local_set(A);
            }
            Inst::StoreFrame { offset, width } => {
                self.frame_address(*offset);
                self.code.wrap();
                self.code.local_get(A);
                self.code.store(*width);
            }
            Inst::Store { width } => {
                self.code.local_get(A);
                self.code.wrap();
                self.code.local_get(B);
                self.code.store(*width);
            }
            Inst::ToB => {
                self.code.local_get(A);
                self.code.local_set(B);
            }
            Inst::Swap => {
                self.code.local_get(A);
                self.code.local_get(B);
                self.code.local_set(A);
                self.code.local_set(B);
            }
            Inst::Push => {
                self.code.local_get(A);
                let slot = self.slot();
                self.code.local_set(slot);
                self.depth += 1;
            }
            Inst::Pop => {
                self.depth -= 1;
                let slot = self.slot();
                self.code.local_get(slot);
                self.code.local_set(B);
            }
            Inst::PopA => {
                self.depth -= 1;
                let slot = self.slot();
                self.code.local_get(slot);
                self.code.local_set(A);
            }
            Inst::Binary(op) => {
                self.code.local_get(B);
                self.code.local_get(A);
                self.code.op(match op {
                    Op::Add => 0x7C,
                    Op::Sub => 0x7D,
                    Op::Mul => 0x7E,
                    Op::DivSigned => 0x7F,
                    Op::DivUnsigned => 0x80,
                    Op::RemSigned => 0x81,
                    Op::RemUnsigned => 0x82,
                    Op::And => 0x83,
                    Op::Or => 0x84,
                    Op::Xor => 0x85,
                    Op::Shl => 0x86,
                    Op::ShrSigned => 0x87,
                    Op::ShrUnsigned => 0x88,
                });
                self.code.local_set(A);
            }
            Inst::Compare(cond) => {
                self.code.local_get(B);
                self.code.local_get(A);
                self.code.op(match cond {
                    Cond::Eq => 0x51,
                    Cond::Ne => 0x52,
                    Cond::Lt => 0x53,
                    Cond::Below => 0x54,
                    Cond::Gt => 0x55,
                    Cond::Above => 0x56,
                    Cond::Le => 0x57,
                    Cond::BelowEq => 0x58,
                    Cond::Ge => 0x59,
                    Cond::AboveEq => 0x5A,
                });
                self.code.op(0xAD);
                self.code.local_set(A);
            }
            Inst::Neg => {
                self.code.i64_const(0);
                self.code.local_get(A);
                self.code.op(0x7D);
                self.code.local_set(A);
            }
            Inst::Copy(size) => {
                self.code.local_get(A);
                self.code.wrap();
                self.code.local_get(B);
                self.code.wrap();
                self.code.i32_const(*size as i32);
                self.code.memory_copy();
            }
            Inst::CopyN => {
                self.code.local_get(A);
                self.code.wrap();
                self.code.local_get(B);
                self.code.wrap();
                self.depth -= 1;
                let slot = self.slot();
                self.code.local_get(slot);
                self.code.wrap();
                self.code.memory_copy();
            }
            Inst::CopyToFrame { offset, size } => {
                self.frame_address(*offset);
                self.code.wrap();
                self.code.local_get(A);
                self.code.wrap();
                self.code.i32_const(*size as i32);
                self.code.memory_copy();
            }
            Inst::CopyFromFrame { offset, size } => {
                self.code.local_get(A);
                self.code.wrap();
                self.frame_address(*offset);
                self.code.wrap();
                self.code.i32_const(*size as i32);
                self.code.memory_copy();
            }
            Inst::CopyToOutgoing { offset, size } => {
                self.outgoing_address(*offset);
                self.code.wrap();
                self.code.local_get(A);
                self.code.wrap();
                self.code.i32_const(*size as i32);
                self.code.memory_copy();
            }
            Inst::Reserve(size) => {
                self.code.global_get(0);
                self.code.i64_const(*size as i64);
                self.code.op(0x7D);
                self.code.global_set(0);
            }
            Inst::Release(size) => {
                self.code.global_get(0);
                self.code.i64_const(*size as i64);
                self.code.op(0x7C);
                self.code.global_set(0);
            }
            Inst::Call(callee) => {
                self.code.local_get(A);
                self.code.call(1 + callee.0);
            }
            Inst::Syscall { .. } | Inst::Spawn { .. } => return Err(Diagnostic::unlocated("system calls are only available on x86-64")),
            Inst::Exchange => {
                self.code.local_get(A);
                self.code.wrap();
                self.code.load(Width::B8, false);
                self.code.local_get(A);
                self.code.wrap();
                self.code.local_get(B);
                self.code.store(Width::B8);
                self.code.local_set(A);
            }
            Inst::Host { op, slots } => self.host(*op, slots),
            Inst::Panic => self.code.op(0x00),
            Inst::If { then, otherwise } => {
                self.code.local_get(A);
                self.code.i64_const(0);
                self.code.op(0x52);
                self.code.op(0x04);
                self.code.op(0x40);
                self.labels += 1;
                let depth = self.depth;
                self.body(then)?;
                self.depth = depth;
                self.code.op(0x05);
                self.body(otherwise)?;
                self.depth = depth;
                self.labels -= 1;
                self.code.op(0x0B);
            }
            Inst::Loop { condition, body } => {
                self.code.op(0x02);
                self.code.op(0x40);
                self.code.op(0x03);
                self.code.op(0x40);
                let base = self.labels;
                self.labels += 2;
                let depth = self.depth;
                self.body(condition)?;
                self.code.local_get(A);
                self.code.op(0x50);
                self.code.br_if(1);
                self.loops.push(base);
                self.body(body)?;
                self.loops.pop();
                self.depth = depth;
                self.code.br(0);
                self.labels -= 2;
                self.code.op(0x0B);
                self.code.op(0x0B);
            }
            Inst::Break => {
                let base = *self.loops.last().expect("loop");
                self.code.br(self.labels - base - 1);
            }
            Inst::Continue => {
                let base = *self.loops.last().expect("loop");
                self.code.br(self.labels - base - 2);
            }
            Inst::Return => {
                let labels = self.labels;
                self.code.br(labels);
            }
        }
        Ok(())
    }

    fn host(&mut self, op: HostOp, slots: &[i32]) {
        match op {
            HostOp::ConsoleWrite => {
                for slot in slots {
                    self.frame_address(*slot);
                    self.code.wrap();
                    self.code.load(Width::B8, false);
                }
                self.code.call(0);
                self.code.local_set(A);
            }
            HostOp::Exit => self.code.op(0x00),
            HostOp::ArenaBase => {
                self.code.i64_const(self.arena_base as i64);
                self.code.local_set(A);
            }
            HostOp::Reserve => {
                self.frame_address(slots[0]);
                self.code.wrap();
                self.code.load(Width::B8, false);
                self.code.local_set(A);
                self.memory_bytes();
                self.code.local_set(B);
                self.code.local_get(A);
                self.code.local_get(B);
                self.code.op(0x56);
                self.code.op(0x04);
                self.code.op(0x40);
                self.code.local_get(A);
                self.code.local_get(B);
                self.code.op(0x7D);
                self.code.i64_const(PAGE as i64 - 1);
                self.code.op(0x7C);
                self.code.i64_const(PAGE as i64);
                self.code.op(0x80);
                self.code.wrap();
                self.code.op(0x40);
                self.code.op(0x00);
                self.code.i32_const(-1);
                self.code.op(0x46);
                self.code.op(0x04);
                self.code.op(0x40);
                self.code.i64_const(0);
                self.code.local_set(A);
                self.code.op(0x05);
                self.memory_bytes();
                self.code.local_set(A);
                self.code.op(0x0B);
                self.code.op(0x05);
                self.code.local_get(B);
                self.code.local_set(A);
                self.code.op(0x0B);
            }
        }
    }

    fn memory_bytes(&mut self) {
        self.code.op(0x3F);
        self.code.op(0x00);
        self.code.op(0xAD);
        self.code.i64_const(PAGE as i64);
        self.code.op(0x7E);
    }
}

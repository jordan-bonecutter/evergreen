use super::code::{Code, Label, Virtual};
use crate::codegen::core::{Body, Function, LocalId, Location, OpRef, Statement, Value, ValueKind};
use crate::codegen::layout::{Layout, RETURN_SLOT, SELF_SLOT, SLOT, align_up, register_sized};

#[derive(Clone, Copy)]
enum Storage {
    Frame(i32),
    Indirect { slot: i32, offset: i32 },
}

impl Storage {
    fn shifted(self, by: u32) -> Storage {
        match self {
            Storage::Frame(offset) => Storage::Frame(offset + by as i32),
            Storage::Indirect { slot, offset } => Storage::Indirect { slot, offset: offset + by as i32 },
        }
    }
}

pub struct Routine {
    pub code: Vec<Code<Virtual>>,
    pub frame: i32,
    pub labels: usize,
}

struct Lowering {
    pointer: u32,
    slots: Vec<i32>,
    frame: i32,
    code: Vec<Code<Virtual>>,
    registers: u32,
    labels: usize,
    loops: Vec<(Label, Label)>,
    scratch: Option<i32>,
}

pub fn lower(function: &Function, pointer: u32) -> Routine {
    let mut lowering = Lowering { pointer, slots: vec![0; function.locals.len()], frame: -16, code: Vec::new(), registers: 0, labels: 0, loops: Vec::new(), scratch: None };
    lowering.place_locals(function);
    match &function.body {
        Body::Statements(statements) => lowering.body(statements),
        Body::Op { op, produces } => lowering.op_body(function, *op, *produces),
    }
    Routine { code: lowering.code, frame: lowering.frame, labels: lowering.labels }
}

impl Lowering {
    fn alloc(&mut self, layout: Layout) -> i32 {
        self.frame -= align_up(layout.size.max(1), 8) as i32;
        self.frame
    }

    fn room(&mut self, layout: Layout) -> i32 {
        match (layout.size, self.scratch) {
            (0, Some(scratch)) => scratch,
            (0, None) => {
                let scratch = self.alloc(SLOT);
                self.scratch = Some(scratch);
                scratch
            }
            _ => self.alloc(layout),
        }
    }

    fn emit(&mut self, code: Code<Virtual>) {
        self.code.push(code);
    }

    fn fresh(&mut self) -> Virtual {
        self.registers += 1;
        Virtual(self.registers - 1)
    }

    fn label(&mut self) -> Label {
        self.labels += 1;
        Label(self.labels - 1)
    }

    fn made(&mut self, make: impl FnOnce(Virtual) -> Code<Virtual>) -> Virtual {
        let to = self.fresh();
        self.emit(make(to));
        to
    }

    fn constant(&mut self, value: i64) -> Virtual {
        self.made(|to| Code::Constant { to, value })
    }

    fn place_locals(&mut self, function: &Function) {
        let mut offset = SELF_SLOT;
        if let Some(receiver) = function.receiver {
            self.slots[receiver.0 as usize] = offset;
            offset += 8;
        }
        for parameter in &function.parameters {
            self.slots[parameter.0 as usize] = offset;
            offset += (function.locals[parameter.0 as usize].layout.padded() as i32).max(8);
        }
        let passed = |id: u32| function.receiver == Some(LocalId(id)) || function.parameters.contains(&LocalId(id));
        for (index, local) in function.locals.iter().enumerate().filter(|(index, _)| !passed(*index as u32)) {
            self.slots[index] = self.room(local.layout);
        }
    }

    fn body(&mut self, statements: &[Statement]) {
        match statements.split_last() {
            Some((Statement::Return(value), rest)) => {
                self.statements(rest);
                value.iter().for_each(|value| self.result(value));
            }
            _ => self.statements(statements),
        }
    }

    fn statements(&mut self, statements: &[Statement]) {
        statements.iter().for_each(|statement| self.statement(statement));
    }

    fn storage(&self, place: &Location) -> Option<Storage> {
        match place {
            Location::Local(id) => Some(Storage::Frame(self.slots[id.0 as usize])),
            Location::Offset(base, by) => Some(self.storage(base)?.shifted(*by)),
            Location::Pointee(pointer) => match &pointer.kind {
                ValueKind::Read(held) => match self.storage(held)? {
                    Storage::Frame(slot) => Some(Storage::Indirect { slot, offset: 0 }),
                    Storage::Indirect { .. } => None,
                },
                _ => None,
            },
            Location::Element { .. } => None,
        }
    }

    fn shifted(&mut self, to: Virtual, by: i64) -> Virtual {
        if by != 0 {
            self.emit(Code::AddConstant { to, value: by });
        }
        to
    }

    fn address(&mut self, place: &Location) -> Virtual {
        match (self.storage(place), place) {
            (Some(Storage::Frame(offset)), _) => self.made(|to| Code::FrameAddress { to, offset }),
            (Some(Storage::Indirect { slot, offset }), _) => {
                let size = self.pointer;
                let held = self.made(|to| Code::LoadFrame { to, offset: slot, size });
                self.shifted(held, offset as i64)
            }
            (None, Location::Offset(base, by)) => {
                let base = self.address(base);
                self.shifted(base, *by as i64)
            }
            (None, Location::Element { base, index, stride }) => {
                let base = self.address(base);
                let index = self.value(index);
                let stride = self.constant(*stride as i64);
                self.emit(Code::Multiply { to: index, from: stride });
                self.emit(Code::Add { to: base, from: index });
                base
            }
            (None, Location::Pointee(pointer)) => self.value(pointer),
            (None, Location::Local(_)) => unreachable!("a local always has storage"),
        }
    }

    fn source<'v>(&self, value: &'v Value) -> &'v Location {
        match &value.kind {
            ValueKind::Read(place) => place,
            other => panic!("a value wider than a register is read from a place, found {other:?}"),
        }
    }

    fn value(&mut self, value: &Value) -> Virtual {
        let size = value.layout.size;
        match &value.kind {
            ValueKind::Nothing => self.constant(0),
            ValueKind::Literal(bytes) => self.made(|to| Code::Literal { to, bytes: bytes.clone() }),
            ValueKind::Word(word) => self.constant(*word),
            ValueKind::Data(blob) => self.made(|to| Code::Data { to, blob: *blob }),
            ValueKind::Read(place) if register_sized(size) => match self.storage(place) {
                Some(Storage::Frame(offset)) => self.made(|to| Code::LoadFrame { to, offset, size }),
                _ => {
                    let base = self.address(place);
                    self.made(|to| Code::Load { to, base, size })
                }
            },
            ValueKind::Read(place) | ValueKind::Address(place) => self.address(place),
            ValueKind::Op { op, arguments } => {
                let operands = arguments.iter().map(|argument| self.value(argument)).collect();
                let result = self.fresh();
                self.emit(Code::Op { op: *op, result: Some(result), operands });
                result
            }
            ValueKind::Same(left, right) | ValueKind::Differ(left, right) => {
                let (to, from) = (self.value(left), self.value(right));
                self.emit(if matches!(value.kind, ValueKind::Same(..)) { Code::Equal { to, from } } else { Code::Unequal { to, from } });
                to
            }
            ValueKind::Not(inner) => {
                let to = self.value(inner);
                let from = self.constant(0);
                self.emit(Code::Equal { to, from });
                to
            }
            ValueKind::Resized(inner) => {
                let to = self.value(inner);
                if size < inner.layout.size && register_sized(size) {
                    self.emit(Code::Narrow { to, size });
                }
                to
            }
        }
    }

    fn stored(&mut self, value: &Value) -> Virtual {
        match &value.kind {
            ValueKind::Resized(inner) if value.layout.size < inner.layout.size => self.value(inner),
            _ => self.value(value),
        }
    }

    fn copy(&mut self, to: Virtual, from: Virtual, size: u32) {
        let count = self.constant(size as i64);
        self.emit(Code::Copy { to, from, count });
    }

    fn fill(&mut self, base: Virtual, value: &Value) {
        let size = value.layout.size;
        if register_sized(size) {
            let from = self.stored(value);
            self.emit(Code::Store { base, from, size });
        } else {
            let from = self.address(self.source(value));
            self.copy(base, from, size);
        }
    }

    fn statement(&mut self, statement: &Statement) {
        match statement {
            Statement::Assign { value, .. } if value.layout.size == 0 => {}
            Statement::Assign { place, value } => match (self.storage(place), register_sized(value.layout.size)) {
                (Some(Storage::Frame(offset)), true) => {
                    let from = self.stored(value);
                    self.emit(Code::StoreFrame { offset, from, size: value.layout.size });
                }
                _ => {
                    let base = self.address(place);
                    self.fill(base, value);
                }
            },
            Statement::Call { callee, receiver, arguments, result, returns } => {
                let passed: Vec<&Value> = receiver.iter().chain(arguments).collect();
                let sizes: Vec<u32> = passed.iter().map(|value| value.layout.padded().max(8)).collect();
                let total: u32 = sizes.iter().sum();
                self.emit(Code::Reserve(total));
                let mut offset = 0;
                for (value, size) in passed.into_iter().zip(sizes) {
                    if value.layout.size != 0 {
                        let base = self.made(|to| Code::StackAddress { to, offset });
                        self.fill(base, value);
                    }
                    offset += size as i32;
                }
                let result = match result {
                    Some(place) => self.address(place),
                    None => {
                        let offset = self.room(*returns);
                        self.made(|to| Code::FrameAddress { to, offset })
                    }
                };
                self.emit(Code::Call { callee: *callee, result });
                self.emit(Code::Release(total));
            }
            Statement::Swap { first, second, layout } => {
                let kept = self.alloc(*layout);
                let (to, from) = (self.made(|to| Code::FrameAddress { to, offset: kept }), self.address(first));
                self.copy(to, from, layout.size);
                let (to, from) = (self.address(first), self.address(second));
                self.copy(to, from, layout.size);
                let (to, from) = (self.address(second), self.made(|to| Code::FrameAddress { to, offset: kept }));
                self.copy(to, from, layout.size);
            }
            Statement::Copy { to, from, count, stride } => {
                let (to, from, count) = (self.address(to), self.address(from), self.value(count));
                let stride = self.constant(*stride as i64);
                self.emit(Code::Multiply { to: count, from: stride });
                self.emit(Code::Copy { to, from, count });
            }
            Statement::If { condition, then, otherwise } => {
                let (other, end) = (self.label(), self.label());
                let condition = self.value(condition);
                self.emit(Code::JumpIfZero { condition, to: other });
                self.statements(then);
                if !otherwise.is_empty() {
                    self.emit(Code::Jump(end));
                }
                self.emit(Code::Label(other));
                self.statements(otherwise);
                self.emit(Code::Label(end));
            }
            Statement::Switch { on, arms, otherwise } => {
                let end = self.label();
                let landings: Vec<Label> = arms.iter().map(|_| self.label()).collect();
                let chosen = self.value(on);
                for ((number, _), landing) in arms.iter().zip(&landings) {
                    let differs = self.constant(*number);
                    self.emit(Code::Unequal { to: differs, from: chosen });
                    self.emit(Code::JumpIfZero { condition: differs, to: *landing });
                }
                self.statements(otherwise);
                for ((_, arm), landing) in arms.iter().zip(landings) {
                    self.emit(Code::Jump(end));
                    self.emit(Code::Label(landing));
                    self.statements(arm);
                }
                self.emit(Code::Label(end));
            }
            Statement::Loop { test, condition, body } => {
                let (top, end) = (self.label(), self.label());
                self.emit(Code::Label(top));
                self.statements(test);
                let condition = self.value(condition);
                self.emit(Code::JumpIfZero { condition, to: end });
                self.loops.push((top, end));
                self.statements(body);
                self.loops.pop();
                self.emit(Code::Jump(top));
                self.emit(Code::Label(end));
            }
            Statement::Break => self.emit(Code::Jump(self.enclosing().1)),
            Statement::Continue => self.emit(Code::Jump(self.enclosing().0)),
            Statement::Return(value) => {
                value.iter().for_each(|value| self.result(value));
                self.emit(Code::Return);
            }
            Statement::Panic => self.emit(Code::Panic),
        }
    }

    fn enclosing(&self) -> (Label, Label) {
        *self.loops.last().expect("break and continue sit inside a loop")
    }

    fn result(&mut self, value: &Value) {
        if value.layout.size != 0 {
            let size = self.pointer;
            let base = self.made(|to| Code::LoadFrame { to, offset: RETURN_SLOT, size });
            self.fill(base, value);
        }
    }

    fn op_body(&mut self, function: &Function, op: OpRef, produces: bool) {
        let passed: Vec<(i32, u32)> = function.receiver.iter().chain(&function.parameters).map(|local| (self.slots[local.0 as usize], function.locals[local.0 as usize].layout.size.clamp(1, 8))).collect();
        let operands = passed.into_iter().map(|(offset, size)| self.made(|to| Code::LoadFrame { to, offset, size })).collect();
        let result = produces.then(|| self.fresh());
        self.emit(Code::Op { op, result, operands });
        if let Some(from) = result {
            let pointer = self.pointer;
            let base = self.made(|to| Code::LoadFrame { to, offset: RETURN_SLOT, size: pointer });
            self.emit(Code::Store { base, from, size: if register_sized(function.result.size) { function.result.size } else { 8 } });
        }
    }
}

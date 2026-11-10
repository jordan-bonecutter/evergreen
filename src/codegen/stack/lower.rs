use super::code::{Code, Routine, deepest};
use crate::codegen::core::{Body, Function, LocalId, Location, Statement, Value, ValueKind};
use crate::codegen::ir::{OpRef, SELF_SLOT};
use crate::codegen::layout::{Layout, SLOT, align_up};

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

struct Lowering {
    pointer: u32,
    slots: Vec<i32>,
    frame: i32,
    blocks: Vec<Vec<Code>>,
    scratch: Option<i32>,
}

pub fn lower(function: &Function, pointer: u32) -> Routine {
    let mut lowering = Lowering { pointer, slots: vec![0; function.locals.len()], frame: -16, blocks: vec![Vec::new()], scratch: None };
    lowering.place_locals(function);
    match &function.body {
        Body::Statements(statements) => lowering.body(statements),
        Body::Op { op, produces } => lowering.op_body(function, *op, *produces),
    }
    let body = lowering.blocks.pop().expect("routine body");
    Routine { frame: align_up((-lowering.frame) as u32, 16), depth: deepest(&body, 0) as u32, body }
}

fn register(size: u32) -> bool {
    matches!(size, 1 | 2 | 4 | 8)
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

    fn emit(&mut self, code: Code) {
        self.blocks.last_mut().expect("open block").push(code);
    }

    fn nested(&mut self, fill: impl FnOnce(&mut Self)) -> Vec<Code> {
        self.blocks.push(Vec::new());
        fill(self);
        self.blocks.pop().expect("open block")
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

    fn shift(&mut self, by: i64) {
        if by != 0 {
            self.emit(Code::Constant(by));
            self.emit(Code::Add);
        }
    }

    fn frame_at(&mut self, offset: i32) {
        self.emit(Code::Frame);
        self.shift(offset as i64);
    }

    fn outgoing(&mut self, offset: u32) {
        self.emit(Code::Stack);
        self.shift(offset as i64);
        self.emit(Code::Address);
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

    fn word_address(&mut self, place: &Location) {
        match (self.storage(place), place) {
            (Some(Storage::Frame(offset)), _) => self.frame_at(offset),
            (Some(Storage::Indirect { slot, offset }), _) => {
                self.frame_at(slot);
                self.emit(Code::Address);
                self.emit(Code::Load(self.pointer));
                self.shift(offset as i64);
            }
            (None, Location::Offset(base, by)) => {
                self.word_address(base);
                self.shift(*by as i64);
            }
            (None, Location::Element { base, index, stride }) => {
                self.word_address(base);
                self.value(index);
                self.emit(Code::Constant(*stride as i64));
                self.emit(Code::Multiply);
                self.emit(Code::Add);
            }
            (None, Location::Pointee(pointer)) => self.value(pointer),
            (None, Location::Local(_)) => unreachable!("a local always has storage"),
        }
    }

    fn address(&mut self, place: &Location) {
        self.word_address(place);
        self.emit(Code::Address);
    }

    fn source<'v>(&self, value: &'v Value) -> &'v Location {
        match &value.kind {
            ValueKind::Read(place) => place,
            other => panic!("a value wider than a register is read from a place, found {other:?}"),
        }
    }

    fn value(&mut self, value: &Value) {
        match &value.kind {
            ValueKind::Nothing => {}
            ValueKind::Literal(bytes) => self.emit(Code::Literal(bytes.clone())),
            ValueKind::Word(word) => self.emit(Code::Constant(*word)),
            ValueKind::Data(blob) => self.emit(Code::Data(*blob)),
            ValueKind::Read(place) if register(value.layout.size) => {
                self.address(place);
                self.emit(Code::Load(value.layout.size));
            }
            ValueKind::Read(place) | ValueKind::Address(place) => self.word_address(place),
            ValueKind::Op { op, arguments } => {
                arguments.iter().for_each(|argument| self.value(argument));
                self.emit(Code::Op { op: *op, operands: arguments.len() as u32, produces: true });
            }
            ValueKind::Same(left, right) | ValueKind::Differ(left, right) => {
                self.value(left);
                self.value(right);
                self.emit(if matches!(value.kind, ValueKind::Same(..)) { Code::Equal } else { Code::Unequal });
            }
            ValueKind::Not(inner) => {
                self.value(inner);
                self.emit(Code::Constant(0));
                self.emit(Code::Equal);
            }
            ValueKind::Resized(inner) => {
                self.value(inner);
                if value.layout.size < inner.layout.size && register(value.layout.size) {
                    self.emit(Code::Narrow(value.layout.size));
                }
            }
        }
    }

    fn stored(&mut self, value: &Value) {
        match &value.kind {
            ValueKind::Resized(inner) if value.layout.size < inner.layout.size => self.value(inner),
            _ => self.value(value),
        }
    }

    fn fill(&mut self, value: &Value) {
        let size = value.layout.size;
        if register(size) {
            self.stored(value);
            self.emit(Code::Store(size));
        } else {
            self.address(self.source(value));
            self.emit(Code::Constant(size as i64));
            self.emit(Code::Copy);
        }
    }

    fn copy(&mut self, to: i32, from: &Location, size: u32) {
        self.frame_at(to);
        self.emit(Code::Address);
        self.address(from);
        self.emit(Code::Constant(size as i64));
        self.emit(Code::Copy);
    }

    fn statement(&mut self, statement: &Statement) {
        match statement {
            Statement::Assign { value, .. } if value.layout.size == 0 => {}
            Statement::Assign { place, value } => {
                self.address(place);
                self.fill(value);
            }
            Statement::Call { callee, receiver, arguments, result, returns } => {
                let passed: Vec<&Value> = receiver.iter().chain(arguments).collect();
                let sizes: Vec<u32> = passed.iter().map(|value| value.layout.padded().max(8)).collect();
                let total: u32 = sizes.iter().sum();
                self.emit(Code::Reserve(total));
                let mut offset = 0;
                for (value, size) in passed.into_iter().zip(sizes) {
                    if value.layout.size != 0 {
                        self.outgoing(offset);
                        self.fill(value);
                    }
                    offset += size;
                }
                match result {
                    Some(place) => self.word_address(place),
                    None => {
                        let unused = self.room(*returns);
                        self.frame_at(unused);
                    }
                }
                self.emit(Code::Call(*callee));
                self.emit(Code::Release(total));
            }
            Statement::Swap { first, second, layout } => {
                let kept = self.alloc(*layout);
                self.copy(kept, first, layout.size);
                self.address(first);
                self.address(second);
                self.emit(Code::Constant(layout.size as i64));
                self.emit(Code::Copy);
                self.address(second);
                self.frame_at(kept);
                self.emit(Code::Address);
                self.emit(Code::Constant(layout.size as i64));
                self.emit(Code::Copy);
            }
            Statement::Copy { to, from, count, stride } => {
                self.address(to);
                self.address(from);
                self.value(count);
                self.emit(Code::Constant(*stride as i64));
                self.emit(Code::Multiply);
                self.emit(Code::Copy);
            }
            Statement::If { condition, then, otherwise } => {
                self.value(condition);
                let then = self.nested(|lowering| lowering.statements(then));
                let otherwise = self.nested(|lowering| lowering.statements(otherwise));
                self.emit(Code::If { then, otherwise });
            }
            Statement::Switch { on, arms, otherwise } => self.switch(on, arms, otherwise),
            Statement::Loop { test, condition, body } => {
                let test = self.nested(|lowering| {
                    lowering.statements(test);
                    lowering.value(condition);
                });
                let body = self.nested(|lowering| lowering.statements(body));
                self.emit(Code::Loop { test, body });
            }
            Statement::Break => self.emit(Code::Break),
            Statement::Continue => self.emit(Code::Continue),
            Statement::Return(value) => {
                value.iter().for_each(|value| self.result(value));
                self.emit(Code::Return);
            }
            Statement::Panic => self.emit(Code::Panic),
        }
    }

    fn switch(&mut self, on: &Value, arms: &[(i64, Vec<Statement>)], otherwise: &[Statement]) {
        let highest = arms.iter().map(|(number, _)| *number).max().unwrap_or(0);
        let dense = arms.iter().all(|(number, _)| *number >= 0) && highest < 2 * arms.len() as i64 + 8;
        if !dense {
            let kept = self.alloc(SLOT);
            self.frame_at(kept);
            self.emit(Code::Address);
            self.value(on);
            self.emit(Code::Store(8));
            return self.chain(kept, arms, otherwise);
        }
        let targets = (0..=highest).map(|number| arms.iter().position(|(arm, _)| *arm == number).unwrap_or(arms.len())).collect();
        self.value(on);
        let arms = arms.iter().map(|(_, arm)| self.nested(|lowering| lowering.statements(arm))).collect();
        let otherwise = self.nested(|lowering| lowering.statements(otherwise));
        self.emit(Code::Switch { arms, targets, otherwise });
    }

    fn chain(&mut self, kept: i32, arms: &[(i64, Vec<Statement>)], otherwise: &[Statement]) {
        let Some(((number, arm), rest)) = arms.split_first() else { return self.statements(otherwise) };
        self.frame_at(kept);
        self.emit(Code::Address);
        self.emit(Code::Load(8));
        self.emit(Code::Constant(*number));
        self.emit(Code::Equal);
        let then = self.nested(|lowering| lowering.statements(arm));
        let otherwise = self.nested(|lowering| lowering.chain(kept, rest, otherwise));
        self.emit(Code::If { then, otherwise });
    }

    fn result(&mut self, value: &Value) {
        if value.layout.size != 0 {
            self.emit(Code::Result);
            self.emit(Code::Address);
            self.fill(value);
        }
    }

    fn op_body(&mut self, function: &Function, op: OpRef, produces: bool) {
        if produces {
            self.emit(Code::Result);
            self.emit(Code::Address);
        }
        let operands: Vec<(i32, u32)> = function.receiver.iter().chain(&function.parameters).map(|local| (self.slots[local.0 as usize], function.locals[local.0 as usize].layout.size.clamp(1, 8))).collect();
        for (slot, size) in &operands {
            self.frame_at(*slot);
            self.emit(Code::Address);
            self.emit(Code::Load(*size));
        }
        self.emit(Code::Op { op, operands: operands.len() as u32, produces });
        if produces {
            self.emit(Code::Store(if register(function.result.size) { function.result.size } else { 8 }));
        }
    }
}

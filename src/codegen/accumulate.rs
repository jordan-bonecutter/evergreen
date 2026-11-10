use super::Generator;
use super::core::{self, Body, Intrinsic, LocalId, Location, Statement, Value, ValueKind};
use super::ir::{Function, Inst, OpRef, Operand, RETURN_SLOT, SELF_SLOT, Width};
use super::layout::{self, Layout, align_up};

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

struct Accumulator<'g, 'a> {
    generator: &'g Generator<'a>,
    slots: Vec<i32>,
    frame: i32,
    blocks: Vec<Vec<Inst>>,
    temps: Vec<i32>,
    scratch: Option<i32>,
}

pub fn accumulate(generator: &Generator, function: &core::Function) -> Function {
    let mut accumulator = Accumulator { generator, slots: vec![0; function.locals.len()], frame: -16, blocks: vec![Vec::new()], temps: Vec::new(), scratch: None };
    accumulator.place_locals(function);
    match &function.body {
        Body::Statements(statements) => accumulator.body(statements),
        Body::Op { op, produces } => accumulator.op_body(function, *op, *produces),
        Body::Intrinsic { intrinsic, element } => accumulator.intrinsic(*intrinsic, element.size),
    }
    let body = accumulator.blocks.pop().expect("function body");
    Function { body, frame_size: align_up((-accumulator.frame) as u32, 16) }
}

impl Accumulator<'_, '_> {
    fn pointer(&self) -> Width {
        Width::of_size(self.generator.program.pointer).expect("the resolver checked the pointer size")
    }

    fn word(&self) -> Width {
        Width::of_size(layout::layout(&self.generator.types, &self.generator.machine_named("usize")).size).unwrap_or(Width::B8)
    }

    fn alloc(&mut self, layout: Layout) -> i32 {
        self.frame -= align_up(layout.size.max(1), 8) as i32;
        self.frame
    }

    fn emit(&mut self, inst: Inst) {
        self.blocks.last_mut().expect("open block").push(inst);
    }

    fn nested(&mut self, fill: impl FnOnce(&mut Self)) -> Vec<Inst> {
        self.blocks.push(Vec::new());
        fill(self);
        self.blocks.pop().expect("open block")
    }

    fn place_locals(&mut self, function: &core::Function) {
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

    fn statement(&mut self, statement: &Statement) {
        match statement {
            Statement::Assign { place, value } => match self.storage(place) {
                Some(Storage::Frame(offset)) => self.fill(offset, value),
                _ => self.write(place, value),
            },
            Statement::Call { callee, receiver, arguments, result, returns } => {
                let mut staged: Vec<(i32, u32)> = Vec::new();
                if let Some(receiver) = receiver {
                    let temp = self.alloc(layout::SLOT);
                    self.scalar(receiver);
                    self.emit(Inst::StoreFrame { offset: temp, width: self.pointer() });
                    staged.push((temp, 8));
                }
                for argument in arguments {
                    let size = argument.layout.padded().max(8);
                    let temp = self.alloc(Layout::new(size, 8));
                    self.fill(temp, argument);
                    staged.push((temp, size));
                }
                let total: u32 = staged.iter().map(|(_, size)| size).sum();
                let (target, elsewhere) = match result.as_ref().map(|place| (place, self.storage(place))) {
                    None => (self.room(*returns), None),
                    Some((_, Some(Storage::Frame(offset)))) => (offset, None),
                    Some((place, _)) => (self.alloc(*returns), Some(place)),
                };
                self.emit(Inst::Reserve(total as i32));
                let mut offset = 0;
                for (temp, size) in staged {
                    self.emit(Inst::Frame(temp));
                    self.emit(Inst::CopyToOutgoing { offset, size });
                    offset += size as i32;
                }
                self.emit(Inst::Frame(target));
                self.emit(Inst::Call(*callee));
                self.emit(Inst::Release(total as i32));
                if let (Some(place), true) = (elsewhere, returns.size != 0) {
                    self.address(place);
                    self.emit(Inst::CopyFromFrame { offset: target, size: returns.size });
                }
            }
            Statement::Swap { first, second, layout } => {
                let size = layout.size;
                let temp = self.alloc(Layout::new(size, 8));
                self.address(second);
                self.emit(Inst::Push);
                self.address(first);
                self.emit(Inst::CopyToFrame { offset: temp, size });
                self.emit(Inst::Pop);
                self.emit(Inst::Copy(size));
                self.emit(Inst::Swap);
                self.emit(Inst::CopyFromFrame { offset: temp, size });
            }
            Statement::If { condition, then, otherwise } => {
                self.scalar(condition);
                let then = self.nested(|accumulator| accumulator.statements(then));
                let otherwise = self.nested(|accumulator| accumulator.statements(otherwise));
                self.emit(Inst::If { then, otherwise });
            }
            Statement::Switch { on, arms, otherwise } => {
                let kept = self.alloc(layout::SLOT);
                let width = Width::of_size(on.layout.size).unwrap_or(Width::B8);
                self.scalar(on);
                self.emit(Inst::StoreFrame { offset: kept, width });
                self.arms(kept, width, arms, otherwise);
            }
            Statement::Loop { test, condition, body } => {
                let condition = self.nested(|accumulator| {
                    accumulator.statements(test);
                    accumulator.scalar(condition);
                });
                let body = self.nested(|accumulator| accumulator.statements(body));
                self.emit(Inst::Loop { condition, body });
            }
            Statement::Break => self.emit(Inst::Break),
            Statement::Continue => self.emit(Inst::Continue),
            Statement::Return(value) => {
                value.iter().for_each(|value| self.result(value));
                self.emit(Inst::Return);
            }
            Statement::Panic => self.emit(Inst::Panic),
        }
    }

    fn arms(&mut self, kept: i32, width: Width, arms: &[(i64, Vec<Statement>)], otherwise: &[Statement]) {
        let Some(((number, arm), rest)) = arms.split_first() else { return self.statements(otherwise) };
        self.emit(Inst::LoadFrame { offset: kept, width });
        self.emit(Inst::ToB);
        self.emit(Inst::Const(*number));
        self.emit(Inst::Equal);
        let then = self.nested(|accumulator| accumulator.statements(arm));
        let otherwise = self.nested(|accumulator| accumulator.arms(kept, width, rest, otherwise));
        self.emit(Inst::If { then, otherwise });
    }

    fn room(&mut self, returned: Layout) -> i32 {
        match (returned.size, self.scratch) {
            (0, Some(scratch)) => scratch,
            (0, None) => {
                let scratch = self.alloc(layout::SLOT);
                self.scratch = Some(scratch);
                scratch
            }
            _ => self.alloc(returned),
        }
    }

    fn source<'v>(&self, value: &'v Value) -> &'v Location {
        match &value.kind {
            ValueKind::Read(place) => place,
            other => panic!("a value wider than a register is read from a place, found {other:?}"),
        }
    }

    fn fill(&mut self, offset: i32, value: &Value) {
        match (Width::of_size(value.layout.size), value.layout.size) {
            (_, 0) => {}
            (Some(width), _) => {
                self.scalar(value);
                self.emit(Inst::StoreFrame { offset, width });
            }
            (None, size) => {
                self.address(self.source(value));
                self.emit(Inst::CopyToFrame { offset, size });
            }
        }
    }

    fn store_at(&mut self, place: &Location, width: Width) {
        self.emit(Inst::Push);
        self.address(place);
        self.emit(Inst::Pop);
        self.emit(Inst::Store { width });
    }

    fn write(&mut self, place: &Location, value: &Value) {
        let size = value.layout.size;
        let held = match &value.kind {
            ValueKind::Read(source) => self.storage(source),
            _ => None,
        };
        match (Width::of_size(size), held) {
            _ if size == 0 => {}
            (Some(width), _) => {
                self.scalar(value);
                self.store_at(place, width);
            }
            (None, Some(Storage::Frame(from))) => {
                self.address(place);
                self.emit(Inst::CopyFromFrame { offset: from, size });
            }
            (None, _) => {
                self.address(self.source(value));
                self.emit(Inst::Push);
                self.address(place);
                self.emit(Inst::Pop);
                self.emit(Inst::Copy(size));
            }
        }
    }

    fn result(&mut self, value: &Value) {
        let size = value.layout.size;
        let held = match &value.kind {
            ValueKind::Read(source) => self.storage(source),
            _ => None,
        };
        match (held, Width::of_size(size)) {
            _ if size == 0 => {}
            (Some(Storage::Frame(from)), _) => {
                self.emit(Inst::LoadFrame { offset: RETURN_SLOT, width: self.pointer() });
                self.emit(Inst::CopyFromFrame { offset: from, size });
            }
            (_, Some(_)) => {
                self.scalar(value);
                self.scalar_result(size);
            }
            (_, None) => {
                self.address(self.source(value));
                self.emit(Inst::ToB);
                self.emit(Inst::LoadFrame { offset: RETURN_SLOT, width: self.pointer() });
                self.emit(Inst::Copy(size));
            }
        }
    }

    fn scalar_result(&mut self, size: u32) {
        self.emit(Inst::ToB);
        self.emit(Inst::LoadFrame { offset: RETURN_SLOT, width: self.pointer() });
        self.emit(Inst::Store { width: Width::of_size(size).unwrap_or(Width::B8) });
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

    fn address(&mut self, place: &Location) {
        match self.storage(place) {
            Some(Storage::Frame(offset)) => return self.emit(Inst::Frame(offset)),
            Some(Storage::Indirect { slot, offset }) => {
                self.emit(Inst::LoadFrame { offset: slot, width: self.pointer() });
                return self.shift(offset as i64);
            }
            None => {}
        }
        match place {
            Location::Local(_) => unreachable!("a local always has storage"),
            Location::Offset(base, by) => {
                self.address(base);
                self.shift(*by as i64);
            }
            Location::Element { base, index, stride } => {
                self.address(base);
                self.emit(Inst::Push);
                self.scalar(index);
                self.emit(Inst::ToB);
                self.emit(Inst::Const(*stride as i64));
                self.emit(Inst::Multiply);
                self.emit(Inst::Pop);
                self.emit(Inst::Add);
            }
            Location::Pointee(pointer) => self.scalar(pointer),
        }
    }

    fn shift(&mut self, by: i64) {
        if by != 0 {
            self.emit(Inst::AddConst(by));
        }
    }

    fn scalar(&mut self, value: &Value) {
        match &value.kind {
            ValueKind::Nothing => {}
            ValueKind::Literal(bytes) => self.emit(Inst::Literal(bytes.clone())),
            ValueKind::Word(word) => self.emit(Inst::Const(*word)),
            ValueKind::Data(blob) => self.emit(Inst::Data(*blob)),
            ValueKind::Read(place) => match (self.storage(place), Width::of_size(value.layout.size)) {
                (Some(Storage::Frame(offset)), Some(width)) => self.emit(Inst::LoadFrame { offset, width }),
                (_, Some(width)) => {
                    self.address(place);
                    self.emit(Inst::Load { offset: 0, width });
                }
                (_, None) => self.address(place),
            },
            ValueKind::Address(place) => self.address(place),
            ValueKind::Op { op, arguments } => {
                let mut operands = Vec::new();
                for argument in arguments {
                    let size = argument.layout.size;
                    let width = Width::of_size(size).expect("lowering checked that an op takes values that fit a register");
                    let offset = self.temps.pop().unwrap_or_else(|| self.alloc(layout::SLOT));
                    self.scalar(argument);
                    self.emit(Inst::StoreFrame { offset, width });
                    operands.push(Operand { offset, size });
                }
                self.temps.extend(operands.iter().map(|operand| operand.offset));
                self.emit(Inst::Op { op: *op, operands, produces: true });
            }
            ValueKind::Same(left, right) | ValueKind::Differ(left, right) => {
                self.scalar(left);
                self.emit(Inst::Push);
                self.scalar(right);
                self.emit(Inst::Pop);
                self.emit(if matches!(value.kind, ValueKind::Same(..)) { Inst::Equal } else { Inst::Unequal });
            }
            ValueKind::Not(inner) => {
                self.scalar(inner);
                self.emit(Inst::ToB);
                self.emit(Inst::Const(0));
                self.emit(Inst::Equal);
            }
            ValueKind::Resized(inner) => self.scalar(inner),
        }
    }

    fn op_body(&mut self, function: &core::Function, op: OpRef, produces: bool) {
        let operands = function.receiver.iter().chain(&function.parameters).map(|local| Operand { offset: self.slots[local.0 as usize], size: function.locals[local.0 as usize].layout.size.clamp(1, 8) }).collect();
        self.emit(Inst::Op { op, operands, produces });
        if produces {
            self.scalar_result(function.result.size);
        }
    }

    fn load_slot(&mut self, slot: i32, width: Width) {
        self.emit(Inst::LoadFrame { offset: slot, width });
    }

    fn intrinsic(&mut self, intrinsic: Intrinsic, element_size: u32) {
        let (pointer, word) = (self.pointer(), self.word());
        match intrinsic {
            Intrinsic::Place => {
                self.load_slot(SELF_SLOT + 8, word);
                self.emit(Inst::CopyFromFrame { offset: SELF_SLOT + 16, size: element_size });
                self.load_slot(SELF_SLOT + 8, word);
                self.scalar_result(pointer.bytes());
            }
            Intrinsic::ClaimArray => {
                self.load_slot(SELF_SLOT + 24, word);
                self.emit(Inst::ToB);
                self.load_slot(SELF_SLOT + 16, pointer);
                self.emit(Inst::Store { width: word });
                self.load_slot(SELF_SLOT + 8, word);
                self.scalar_result(pointer.bytes());
            }
            Intrinsic::Address => {
                self.load_slot(SELF_SLOT + 8, pointer);
                self.emit(Inst::Load { offset: 0, width: pointer });
                self.scalar_result(word.bytes());
            }
            Intrinsic::Disown => {
                self.load_slot(SELF_SLOT + 8, pointer);
                self.scalar_result(word.bytes());
            }
            Intrinsic::Relocate => {
                self.load_slot(SELF_SLOT + 8, pointer);
                self.emit(Inst::Load { offset: 0, width: pointer });
                self.emit(Inst::ToB);
                self.load_slot(SELF_SLOT + 24, word);
                self.emit(Inst::Unequal);
                let moved = self.nested(|accumulator| {
                    accumulator.load_slot(SELF_SLOT + 16, pointer);
                    accumulator.emit(Inst::Load { offset: 0, width: word });
                    accumulator.emit(Inst::ToB);
                    accumulator.emit(Inst::Const(element_size as i64));
                    accumulator.emit(Inst::Multiply);
                    accumulator.emit(Inst::Push);
                    accumulator.load_slot(SELF_SLOT + 8, pointer);
                    accumulator.emit(Inst::Load { offset: 0, width: pointer });
                    accumulator.emit(Inst::ToB);
                    accumulator.load_slot(SELF_SLOT + 24, word);
                    accumulator.emit(Inst::CopyN);
                });
                self.emit(Inst::If { then: moved, otherwise: Vec::new() });
                self.load_slot(SELF_SLOT + 24, word);
                self.emit(Inst::ToB);
                self.load_slot(SELF_SLOT + 8, pointer);
                self.emit(Inst::Store { width: pointer });
                self.load_slot(SELF_SLOT + 32, word);
                self.emit(Inst::ToB);
                self.load_slot(SELF_SLOT + 16, pointer);
                self.emit(Inst::Store { width: word });
            }
        }
    }
}

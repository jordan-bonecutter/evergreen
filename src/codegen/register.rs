mod allocate;
mod code;
mod lower;

use std::cell::RefCell;
use std::collections::HashMap;

use super::Generator;
use super::core::{FnRef, Function, OpRef};
use super::layout::{RETURN_SLOT, align_up};
use crate::diagnostics::{Diagnostic, Result};
use crate::ideal::value::Value;
use crate::syntax::ast::Expr;
use allocate::{Limits, allocate};
use code::Code;

#[derive(Clone, Copy)]
struct Label(usize);

enum Reference {
    Call,
    Jump,
    JumpIfZero(Value),
    Address(Value),
    Start,
}

struct Fixup {
    at: usize,
    length: usize,
    label: Label,
    reference: Reference,
}

struct Driver<'g, 'a> {
    generator: &'g Generator<'a>,
    registers: Vec<Value>,
    code: Vec<u8>,
    labels: Vec<Option<usize>>,
    fixups: Vec<Fixup>,
    functions: Vec<Label>,
    data: Vec<Label>,
    panic: Label,
    ops: HashMap<(u32, Option<usize>, Vec<usize>), Vec<u8>>,
    limits: RefCell<HashMap<u32, Limits>>,
}

pub fn emit(generator: &Generator, functions: &[Function], main: FnRef) -> Result<Vec<u8>> {
    let registers = match generator.evaluator.machine("registers", Vec::new())? {
        Value::List(registers) => (*registers).clone(),
        other => return Err(Diagnostic::unlocated(format!("`registers` returned {}", other.show()))),
    };
    let mut driver = Driver { generator, registers, code: Vec::new(), labels: Vec::new(), fixups: Vec::new(), functions: Vec::new(), data: Vec::new(), panic: Label(0), ops: HashMap::new(), limits: RefCell::new(HashMap::new()) };
    driver.functions = functions.iter().map(|_| driver.label()).collect();
    driver.data = generator.data.iter().map(|_| driver.label()).collect();
    driver.panic = driver.label();
    driver.refer(Reference::Start, driver.functions[main.0 as usize])?;
    driver.bind(driver.panic);
    driver.machine("panic", Vec::new())?;
    for (index, function) in functions.iter().enumerate() {
        driver.bind(driver.functions[index]);
        driver.function(function)?;
    }
    for (index, blob) in generator.data.iter().enumerate() {
        driver.code.resize(driver.code.len().next_multiple_of(8), 0);
        driver.bind(driver.data[index]);
        driver.code.extend_from_slice(blob);
    }
    driver.resolve()?;
    let image = generator.evaluator.machine("program", vec![Value::bytes(&driver.code)])?;
    bytes(image, "program")
}

fn bytes(value: Value, name: &str) -> Result<Vec<u8>> {
    value.as_bytes().ok_or_else(|| Diagnostic::unlocated(format!("`{name}` must return bytes, found {}", value.show())))
}

fn optional(value: Value, span: crate::source::Span) -> Result<Option<Value>> {
    match value {
        Value::Variant { name, payload: Some(payload) } if name == "Some" => Ok(Some((*payload).clone())),
        Value::Variant { name, payload: None } if name == "None" => Ok(None),
        other => Err(Diagnostic::new(span, format!("expected `Some(register)` or `None`, found {}", other.show()))),
    }
}

impl Driver<'_, '_> {
    fn label(&mut self) -> Label {
        self.labels.push(None);
        Label(self.labels.len() - 1)
    }

    fn bind(&mut self, label: Label) {
        self.labels[label.0] = Some(self.code.len());
    }

    fn machine(&mut self, name: &str, arguments: Vec<Value>) -> Result<()> {
        let encoded = self.generator.evaluator.machine(name, arguments)?;
        self.code.extend(bytes(encoded, name)?);
        Ok(())
    }

    fn encode(&self, reference: &Reference, distance: i64) -> Result<Vec<u8>> {
        let distance = Value::integer(distance);
        let (name, arguments) = match reference {
            Reference::Call => ("call", vec![distance]),
            Reference::Jump => ("jump", vec![distance]),
            Reference::JumpIfZero(condition) => ("jump_if_zero", vec![condition.clone(), distance]),
            Reference::Address(to) => ("address", vec![to.clone(), distance]),
            Reference::Start => ("start", vec![distance]),
        };
        bytes(self.generator.evaluator.machine(name, arguments)?, name)
    }

    fn refer(&mut self, reference: Reference, label: Label) -> Result<()> {
        let placeholder = self.encode(&reference, 0)?;
        self.fixups.push(Fixup { at: self.code.len(), length: placeholder.len(), label, reference });
        self.code.extend(placeholder);
        Ok(())
    }

    fn resolve(&mut self) -> Result<()> {
        for fixup in std::mem::take(&mut self.fixups) {
            let target = self.labels[fixup.label.0].expect("every label is bound") as i64;
            let origin = match fixup.reference {
                Reference::Start => fixup.at,
                _ => fixup.at + fixup.length,
            };
            let encoded = self.encode(&fixup.reference, target - origin as i64)?;
            if encoded.len() != fixup.length {
                return Err(Diagnostic::unlocated("the target encodes a jump, call or address with a size that depends on the distance; the compiler needs a fixed size"));
            }
            self.code[fixup.at..fixup.at + fixup.length].copy_from_slice(&encoded);
        }
        Ok(())
    }

    fn index(&self, register: &Value) -> Option<usize> {
        self.registers.iter().position(|known| known == register)
    }

    fn limits(&self, op: OpRef, operands: usize) -> Result<Limits> {
        if let Some(known) = self.limits.borrow().get(&op.0) {
            return Ok(known.clone());
        }
        let generator = self.generator;
        let registration = generator.emitter(op)?.registration;
        let listed = |list: &Option<Expr>, what: &str| match list.as_ref().map(|list| generator.evaluator.evaluate(list, None)).transpose()? {
            Some(Value::List(values)) => Ok(Some((*values).clone())),
            Some(other) => Err(Diagnostic::new(registration.span, format!("`{what}` takes a list, found {}", other.show()))),
            None => Ok(None),
        };
        let pinned = |pin: Value| match optional(pin, registration.span)? {
            Some(register) => self.index(&register).map(Some).ok_or_else(|| Diagnostic::new(registration.span, format!("{} is not one of the machine's `registers`", register.show()))),
            None => Ok(None),
        };
        let pins = match listed(&registration.operands, "operands")? {
            Some(pins) if pins.len() != operands => return Err(Diagnostic::new(registration.span, format!("`operands` lists {} places for {operands} operands", pins.len()))),
            Some(pins) => pins.into_iter().map(pinned).collect::<Result<Vec<_>>>()?,
            None => vec![None; operands],
        };
        let result = registration.result.as_ref().map(|pin| generator.evaluator.evaluate(pin, None).and_then(pinned)).transpose()?.flatten();
        let clobbers: Vec<usize> = listed(&registration.clobbers, "clobbers")?.unwrap_or_default().iter().filter_map(|register| self.index(register)).collect();
        let limits = Limits { operands: pins, result, clobbers };
        self.limits.borrow_mut().insert(op.0, limits.clone());
        Ok(limits)
    }

    fn function(&mut self, function: &Function) -> Result<()> {
        let pointer = self.generator.program.pointer;
        let routine = lower::lower(function, pointer);
        let (placed, frame) = allocate(routine.code, self.registers.len(), routine.frame, &|op, operands| self.limits(op, operands))?;
        let locals: Vec<Label> = (0..routine.labels).map(|_| self.label()).collect();
        self.machine("enter", vec![Value::integer(align_up((-frame) as u32, 16))])?;
        self.machine("store_frame", vec![Value::integer(RETURN_SLOT), self.registers[0].clone(), Value::integer(pointer)])?;
        placed.iter().try_for_each(|step| self.step(step, &locals))?;
        self.machine("leave", Vec::new())
    }

    fn step(&mut self, step: &Code<usize>, locals: &[Label]) -> Result<()> {
        let at = |register: &usize| self.registers[*register].clone();
        let number = |value: i64| Value::integer(value);
        match step {
            Code::Constant { to, value } => self.machine("constant", vec![at(to), number(*value)]),
            Code::Literal { to, bytes } => self.machine("literal", vec![at(to), Value::bytes(bytes)]),
            Code::Data { to, blob } => self.refer(Reference::Address(at(to)), self.data[blob.0 as usize]),
            Code::FrameAddress { to, offset } => self.machine("frame_address", vec![at(to), number(*offset as i64)]),
            Code::StackAddress { to, offset } => self.machine("stack_address", vec![at(to), number(*offset as i64)]),
            Code::Move { to, from } if to == from => Ok(()),
            Code::Move { to, from } => self.machine("move", vec![at(to), at(from)]),
            Code::Load { to, base, size } => self.machine("load", vec![at(to), at(base), number(0), number(*size as i64)]),
            Code::LoadFrame { to, offset, size } => self.machine("load_frame", vec![at(to), number(*offset as i64), number(*size as i64)]),
            Code::Store { base, from, size } => self.machine("store", vec![at(base), at(from), number(*size as i64)]),
            Code::StoreFrame { offset, from, size } => self.machine("store_frame", vec![number(*offset as i64), at(from), number(*size as i64)]),
            Code::Narrow { to, size } => self.machine("narrow", vec![at(to), number(*size as i64)]),
            Code::AddConstant { to, value } => self.machine("add_constant", vec![at(to), number(*value)]),
            Code::Add { to, from } => self.machine("add", vec![at(to), at(from)]),
            Code::Multiply { to, from } => self.machine("multiply", vec![at(to), at(from)]),
            Code::Equal { to, from } => self.machine("equal", vec![at(to), at(from)]),
            Code::Unequal { to, from } => self.machine("unequal", vec![at(to), at(from)]),
            Code::Copy { to, from, count } => self.machine("copy", vec![at(to), at(from), at(count)]),
            Code::Op { op, result, operands } => self.op(*op, *result, operands),
            Code::Reserve(size) => self.machine("grow_stack", vec![number(*size as i64)]),
            Code::Release(size) => self.machine("shrink_stack", vec![number(*size as i64)]),
            Code::Call { callee, .. } => self.refer(Reference::Call, self.functions[callee.0 as usize]),
            Code::Panic => self.refer(Reference::Call, self.panic),
            Code::Label(label) => {
                self.bind(locals[label.0]);
                Ok(())
            }
            Code::Jump(label) => self.refer(Reference::Jump, locals[label.0]),
            Code::JumpIfZero { condition, to } => self.refer(Reference::JumpIfZero(at(condition)), locals[to.0]),
            Code::Return => self.machine("leave", Vec::new()),
        }
    }

    fn op(&mut self, op: OpRef, result: Option<usize>, operands: &[usize]) -> Result<()> {
        let key = (op.0, result, operands.to_vec());
        if let Some(known) = self.ops.get(&key) {
            self.code.extend_from_slice(known);
            return Ok(());
        }
        let emitter = self.generator.emitter(op)?;
        let places = result.iter().chain(operands).map(|register| self.registers[*register].clone()).collect();
        let encoded = bytes(self.generator.evaluator.call_with(emitter.function, None, emitter.types, places, emitter.registration.span)?, &emitter.function.name.name)?;
        self.code.extend_from_slice(&encoded);
        self.ops.insert(key, encoded);
        Ok(())
    }
}

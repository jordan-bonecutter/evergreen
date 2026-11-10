use std::collections::HashMap;

use super::Generator;
use super::ir::{FnRef, Function, Inst, OpRef, Operand, RETURN_SLOT};
use crate::diagnostics::{Diagnostic, Result};
use crate::ideal::value::Value;
use crate::syntax::ast::Expr;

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

struct Roles {
    first: Value,
    second: Value,
    count: Value,
    spare: Value,
}

struct Driver<'g, 'a> {
    generator: &'g Generator<'a>,
    registers: Vec<Value>,
    roles: Roles,
    code: Vec<u8>,
    labels: Vec<Option<usize>>,
    fixups: Vec<Fixup>,
    loops: Vec<(Label, Label)>,
    functions: Vec<Label>,
    data: Vec<Label>,
    panic: Label,
    ops: HashMap<(u32, Vec<Operand>), Vec<u8>>,
}

pub fn emit(generator: &Generator, main: FnRef) -> Result<Vec<u8>> {
    let registers = match generator.evaluator.machine("registers", Vec::new())? {
        Value::List(registers) => (*registers).clone(),
        other => return Err(Diagnostic::unlocated(format!("`registers` returned {}", other.show()))),
    };
    let [first, second, count, spare, ..] = registers.as_slice() else {
        return Err(Diagnostic::unlocated("a register machine needs at least four registers: two for values, one for counts and one spare"));
    };
    let roles = Roles { first: first.clone(), second: second.clone(), count: count.clone(), spare: spare.clone() };
    let mut driver = Driver { generator, registers, roles, code: Vec::new(), labels: Vec::new(), fixups: Vec::new(), loops: Vec::new(), functions: Vec::new(), data: Vec::new(), panic: Label(0), ops: HashMap::new() };
    driver.functions = generator.functions.iter().map(|_| driver.label()).collect();
    driver.data = generator.data.iter().map(|_| driver.label()).collect();
    driver.panic = driver.label();
    driver.refer(Reference::Start, driver.functions[main.0 as usize])?;
    driver.bind(driver.panic);
    driver.machine("panic", Vec::new())?;
    for (index, function) in generator.functions.iter().enumerate() {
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

    fn function(&mut self, function: &Function) -> Result<()> {
        self.machine("enter", vec![Value::integer(function.frame_size)])?;
        self.machine("store_frame", vec![Value::integer(RETURN_SLOT), self.roles.first.clone(), Value::integer(self.generator.program.pointer)])?;
        self.body(&function.body)?;
        self.machine("leave", Vec::new())
    }

    fn body(&mut self, insts: &[Inst]) -> Result<()> {
        insts.iter().try_for_each(|inst| self.inst(inst))
    }

    fn copy(&mut self, to: Value, from: Value, size: u32) -> Result<()> {
        self.machine("constant", vec![self.roles.count.clone(), Value::integer(size)])?;
        self.machine("copy", vec![to, from, self.roles.count.clone()])
    }

    fn inst(&mut self, inst: &Inst) -> Result<()> {
        let Roles { first, second, count, spare } = &self.roles;
        let (first, second, count, spare) = (first.clone(), second.clone(), count.clone(), spare.clone());
        let integer = |value: i64| Value::integer(value);
        match inst {
            Inst::Const(value) => self.machine("constant", vec![first, integer(*value)]),
            Inst::Literal(literal) => self.machine("literal", vec![first, Value::bytes(literal)]),
            Inst::Data(blob) => self.refer(Reference::Address(first), self.data[blob.0 as usize]),
            Inst::Frame(offset) => self.machine("frame_address", vec![first, integer(*offset as i64)]),
            Inst::Outgoing(offset) => self.machine("stack_address", vec![first, integer(*offset as i64)]),
            Inst::AddConst(value) => self.machine("add_constant", vec![first, integer(*value)]),
            Inst::Load { offset, width } => self.machine("load", vec![first.clone(), first, integer(*offset as i64), integer(width.bytes() as i64)]),
            Inst::LoadFrame { offset, width } => self.machine("load_frame", vec![first, integer(*offset as i64), integer(width.bytes() as i64)]),
            Inst::StoreFrame { offset, width } => self.machine("store_frame", vec![integer(*offset as i64), first, integer(width.bytes() as i64)]),
            Inst::Store { width } => self.machine("store", vec![first, second, integer(width.bytes() as i64)]),
            Inst::ToB => self.machine("move", vec![second, first]),
            Inst::Swap => {
                self.machine("move", vec![spare.clone(), first.clone()])?;
                self.machine("move", vec![first, second.clone()])?;
                self.machine("move", vec![second, spare])
            }
            Inst::Push => self.machine("push", vec![first]),
            Inst::Pop => self.machine("pop", vec![second]),
            Inst::PopA => self.machine("pop", vec![first]),
            Inst::Add => self.machine("add", vec![first, second]),
            Inst::Multiply => self.machine("multiply", vec![first, second]),
            Inst::Equal => self.machine("equal", vec![first, second]),
            Inst::Unequal => self.machine("unequal", vec![first, second]),
            Inst::Copy(size) => self.copy(first, second, *size),
            Inst::CopyN => {
                self.machine("pop", vec![count.clone()])?;
                self.machine("copy", vec![first, second, count])
            }
            Inst::CopyToFrame { offset, size } => {
                self.machine("frame_address", vec![spare.clone(), integer(*offset as i64)])?;
                self.copy(spare, first, *size)
            }
            Inst::CopyFromFrame { offset, size } => {
                self.machine("frame_address", vec![spare.clone(), integer(*offset as i64)])?;
                self.copy(first, spare, *size)
            }
            Inst::CopyToOutgoing { offset, size } => {
                self.machine("stack_address", vec![spare.clone(), integer(*offset as i64)])?;
                self.copy(spare, first, *size)
            }
            Inst::Reserve(size) => self.machine("grow_stack", vec![integer(*size as i64)]),
            Inst::Release(size) => self.machine("shrink_stack", vec![integer(*size as i64)]),
            Inst::Call(callee) => self.refer(Reference::Call, self.functions[callee.0 as usize]),
            Inst::Op { op, operands, produces } => self.op(*op, operands, *produces),
            Inst::Panic => self.refer(Reference::Call, self.panic),
            Inst::If { then, otherwise } => {
                let (otherwise_label, end) = (self.label(), self.label());
                self.refer(Reference::JumpIfZero(first), otherwise_label)?;
                self.body(then)?;
                self.refer(Reference::Jump, end)?;
                self.bind(otherwise_label);
                self.body(otherwise)?;
                self.bind(end);
                Ok(())
            }
            Inst::Loop { condition, body } => {
                let (top, end) = (self.label(), self.label());
                self.bind(top);
                self.body(condition)?;
                self.refer(Reference::JumpIfZero(first), end)?;
                self.loops.push((top, end));
                self.body(body)?;
                self.loops.pop();
                self.refer(Reference::Jump, top)?;
                self.bind(end);
                Ok(())
            }
            Inst::Break => self.refer(Reference::Jump, self.loops.last().expect("break inside a loop").1),
            Inst::Continue => self.refer(Reference::Jump, self.loops.last().expect("continue inside a loop").0),
            Inst::Return => self.machine("leave", Vec::new()),
        }
    }

    fn op(&mut self, op: OpRef, operands: &[Operand], produces: bool) -> Result<()> {
        let key = (op.0, operands.to_vec());
        if let Some(known) = self.ops.get(&key) {
            self.code.extend_from_slice(known);
            return Ok(());
        }
        let start = self.code.len();
        self.encode_op(op, operands, produces)?;
        self.ops.insert(key, self.code[start..].to_vec());
        Ok(())
    }

    fn encode_op(&mut self, op: OpRef, operands: &[Operand], produces: bool) -> Result<()> {
        let generator = self.generator;
        let emitter = generator.emitter(op)?;
        let registration = emitter.registration;
        let listed = |list: &Option<Expr>, what: &str| match list.as_ref().map(|list| generator.evaluator.evaluate(list, None)).transpose()? {
            Some(Value::List(values)) => Ok(Some((*values).clone())),
            Some(other) => Err(Diagnostic::new(registration.span, format!("`{what}` takes a list, found {}", other.show()))),
            None => Ok(None),
        };
        let pins = match listed(&registration.operands, "operands")? {
            Some(pins) if pins.len() != operands.len() => return Err(Diagnostic::new(registration.span, format!("`operands` lists {} places for {} operands", pins.len(), operands.len()))),
            Some(pins) => pins.into_iter().map(|pin| optional(pin, registration.span)).collect::<Result<Vec<_>>>()?,
            None => vec![None; operands.len()],
        };
        let result_pin = registration.result.as_ref().map(|pin| generator.evaluator.evaluate(pin, None).and_then(|pin| optional(pin, registration.span))).transpose()?.flatten();
        let clobbers = listed(&registration.clobbers, "clobbers")?.unwrap_or_default();
        let mut taken: Vec<Value> = pins.iter().flatten().chain(&result_pin).chain(&clobbers).cloned().collect();
        let free = |taken: &mut Vec<Value>| {
            let register = self.registers.iter().find(|register| !taken.contains(register)).cloned();
            taken.extend(register.clone());
            register.ok_or_else(|| Diagnostic::new(registration.span, "this op needs more registers than the machine has"))
        };
        let assigned = pins.into_iter().map(|pin| pin.map_or_else(|| free(&mut taken), Ok)).collect::<Result<Vec<_>>>()?;
        let result = match (produces, result_pin) {
            (false, _) => None,
            (true, Some(pin)) => Some(pin),
            (true, None) => Some(free(&mut taken)?),
        };
        for (operand, register) in operands.iter().zip(&assigned) {
            self.machine("load_frame", vec![register.clone(), Value::integer(operand.offset), Value::integer(operand.size)])?;
        }
        let places = result.iter().cloned().chain(assigned).collect();
        let encoded = generator.evaluator.call_with(emitter.function, None, emitter.types, places, registration.span)?;
        self.code.extend(bytes(encoded, &emitter.function.name.name)?);
        match result {
            Some(result) if result != self.roles.first => self.machine("move", vec![self.roles.first.clone(), result]),
            _ => Ok(()),
        }
    }
}

fn optional(value: Value, span: crate::source::Span) -> Result<Option<Value>> {
    match value {
        Value::Variant { name, payload: Some(payload) } if name == "Some" => Ok(Some((*payload).clone())),
        Value::Variant { name, payload: None } if name == "None" => Ok(None),
        other => Err(Diagnostic::new(span, format!("expected `Some(register)` or `None`, found {}", other.show()))),
    }
}

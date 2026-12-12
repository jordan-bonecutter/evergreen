use std::collections::HashMap;
use std::rc::Rc;

use crate::eval::{Eval, OpId, ScopeId, Value, bytes_of};
use crate::fault::{Fault, Res, Span, fail};
use crate::ir::{Function, Inst, Place, Program, call_layout};

const NOWHERE: Span = Span { file: 0, at: 0 };

struct Plan {
    operands: Vec<Value>,
    result: Option<Value>,
    bytes: Vec<u8>,
}

struct Fixup {
    at: usize,
    name: &'static str,
    arguments: Vec<Value>,
}

enum Label {
    Block(Vec<Fixup>),
    Loop(usize),
    If(Option<Fixup>, Vec<Fixup>),
}

struct Frame {
    offsets: Vec<i64>,
    outgoing: i64,
}

struct Backend<'a> {
    eval: &'a mut Eval,
    machine: ScopeId,
    scratch: [Value; 2],
    registers: Vec<Value>,
    code: Vec<u8>,
    encoded: HashMap<(&'static str, Vec<Value>), Rc<Vec<u8>>>,
    plans: HashMap<OpId, Rc<Plan>>,
    calls: Vec<(Fixup, u32)>,
    data: Vec<(Fixup, u32)>,
}

fn int(value: i64) -> Value {
    Value::Int(value as i128)
}

fn chunks(size: u32) -> Vec<(i64, i64)> {
    let mut chunks = Vec::new();
    let mut done = 0;
    while done < size {
        let chunk = [8, 4, 2, 1].into_iter().find(|chunk| done + chunk <= size).unwrap_or(1);
        chunks.push((done as i64, chunk as i64));
        done += chunk;
    }
    chunks
}

fn module(eval: &mut Eval, path: &[&str]) -> Res<ScopeId> {
    match eval.resolve(path, NOWHERE)? {
        Value::Module(scope) => Ok(scope),
        _ => fail(NOWHERE, format!("`{}` is not a module", path.join("::"))),
    }
}

fn run(eval: &mut Eval, scope: ScopeId, name: &str, arguments: Vec<Value>) -> Res<Value> {
    match eval.member(scope, name, NOWHERE)? {
        Some(Value::Fn(function)) => eval.call(function, arguments, NOWHERE),
        _ => fail(NOWHERE, format!("the target does not define `{name}`")),
    }
}

pub fn emit(eval: &mut Eval, program: &Program) -> Res<Vec<u8>> {
    let machine = module(eval, &["machine", "machine"])?;
    let platform = module(eval, &["platform", "platform"])?;
    let Value::List(registers) = run(eval, machine, "registers", Vec::new())? else { return fail(NOWHERE, "`registers` must return a list") };
    let [first, second, ..] = &registers[..] else { return fail(NOWHERE, "the machine needs at least two registers") };
    let start = bytes_of(&run(eval, platform, "start", vec![int(0)])?, NOWHERE)?;
    let start = bytes_of(&run(eval, platform, "start", vec![int(start.len() as i64)])?, NOWHERE)?;
    let mut backend = Backend {
        eval,
        machine,
        scratch: [first.clone(), second.clone()],
        registers: registers.to_vec(),
        code: start,
        encoded: HashMap::new(),
        plans: HashMap::new(),
        calls: Vec::new(),
        data: Vec::new(),
    };
    let mut starts = Vec::new();
    for function in &program.functions {
        starts.push(backend.code.len());
        backend.function(function)?;
    }
    for (fixup, function) in std::mem::take(&mut backend.calls) {
        backend.patch(&fixup, starts[function as usize])?;
    }
    let mut blobs = Vec::new();
    for blob in &program.data {
        backend.code.resize(backend.code.len().next_multiple_of(8), 0);
        blobs.push(backend.code.len());
        backend.code.extend_from_slice(blob);
    }
    for (fixup, blob) in std::mem::take(&mut backend.data) {
        backend.patch(&fixup, blobs[blob as usize])?;
    }
    let code = backend.code;
    let mut image = bytes_of(&run(eval, platform, "header", vec![int(code.len() as i64)])?, NOWHERE)?;
    image.extend(code);
    Ok(image)
}

impl Backend<'_> {
    fn encode(&mut self, name: &'static str, arguments: Vec<Value>) -> Res<Rc<Vec<u8>>> {
        let key = (name, arguments);
        if let Some(bytes) = self.encoded.get(&key) {
            return Ok(bytes.clone());
        }
        let bytes = Rc::new(bytes_of(&run(self.eval, self.machine, name, key.1.clone())?, NOWHERE)?);
        self.encoded.insert(key, bytes.clone());
        Ok(bytes)
    }

    fn put(&mut self, name: &'static str, arguments: Vec<Value>) -> Res<()> {
        let bytes = self.encode(name, arguments)?;
        self.code.extend_from_slice(&bytes);
        Ok(())
    }

    fn with_distance(&mut self, fixup: &Fixup, distance: i64) -> Res<Rc<Vec<u8>>> {
        let mut arguments = fixup.arguments.clone();
        arguments.push(int(distance));
        match distance {
            0 => self.encode(fixup.name, arguments),
            _ => Ok(Rc::new(bytes_of(&run(self.eval, self.machine, fixup.name, arguments)?, NOWHERE)?)),
        }
    }

    fn placeholder(&mut self, name: &'static str, arguments: Vec<Value>) -> Res<Fixup> {
        let fixup = Fixup { at: self.code.len(), name, arguments };
        let bytes = self.with_distance(&fixup, 0)?;
        self.code.extend_from_slice(&bytes);
        Ok(fixup)
    }

    fn patch(&mut self, fixup: &Fixup, target: usize) -> Res<()> {
        let end = fixup.at + self.with_distance(fixup, 0)?.len();
        let bytes = self.with_distance(fixup, target as i64 - end as i64)?;
        if fixup.at + bytes.len() != end {
            return fail(NOWHERE, format!("`{}` must encode to the same length for every distance", fixup.name));
        }
        self.code[fixup.at..end].copy_from_slice(&bytes);
        Ok(())
    }

    fn here(&mut self, fixups: impl IntoIterator<Item = Fixup>) -> Res<()> {
        let target = self.code.len();
        fixups.into_iter().try_for_each(|fixup| self.patch(&fixup, target))
    }

    fn copy(&mut self, to: i64, from: i64, size: u32) -> Res<()> {
        if to == from {
            return Ok(());
        }
        let register = self.scratch[0].clone();
        for (offset, chunk) in chunks(size) {
            self.put("load_frame", vec![register.clone(), int(from + offset), int(chunk)])?;
            self.put("store_frame", vec![register.clone(), int(to + offset), int(chunk)])?;
        }
        Ok(())
    }

    fn plan(&mut self, op: OpId, count: usize, has_result: bool) -> Res<Rc<Plan>> {
        if let Some(plan) = self.plans.get(&op) {
            return Ok(plan.clone());
        }
        let info = &self.eval.ops[op as usize];
        let emit = info.emit.clone();
        let (pinned, pinned_result) = (info.operands.clone(), info.result.clone());
        let mut taken: Vec<Value> = pinned.iter().flatten().chain(&pinned_result).chain(&info.clobbers).cloned().collect();
        let registers = self.registers.clone();
        let mut free = || {
            let register = registers.iter().find(|register| !taken.contains(register)).cloned();
            taken.extend(register.clone());
            register.ok_or_else(|| Fault::new(NOWHERE, "this operation needs more registers than the machine has".to_owned()))
        };
        let mut operands = Vec::new();
        for index in 0..count {
            operands.push(pinned.get(index).cloned().flatten().map_or_else(&mut free, Ok)?);
        }
        let result = has_result.then(|| pinned_result.map_or_else(&mut free, Ok)).transpose()?;
        let arguments = result.iter().chain(&operands).cloned().collect();
        let bytes = match emit {
            Value::Fn(emit) => self.eval.call(emit, arguments, NOWHERE)?,
            bytes => bytes,
        };
        let bytes = bytes_of(&bytes, NOWHERE)?;
        let plan = Rc::new(Plan { operands, result, bytes });
        self.plans.insert(op, plan.clone());
        Ok(plan)
    }

    fn function(&mut self, function: &Function) -> Res<()> {
        let mut locals = 0u32;
        let offsets = function
            .slots
            .iter()
            .map(|slot| match slot.incoming {
                Some(offset) => 16 + offset as i64,
                None => {
                    locals = (locals + slot.size).next_multiple_of(slot.alignment.max(1));
                    -(locals as i64)
                }
            })
            .collect();
        let outgoing = function
            .insts
            .iter()
            .map(|inst| match inst {
                Inst::Call { arguments, result, .. } => call_layout(result.1, arguments.iter().map(|(_, size)| *size)).1,
                _ => 0,
            })
            .max()
            .unwrap_or(0);
        let size = (locals + outgoing).next_multiple_of(16) as i64;
        let frame = Frame { offsets, outgoing: -size };
        self.put("enter", vec![int(size)])?;
        let mut labels = Vec::new();
        for inst in &function.insts {
            self.inst(inst, &frame, &mut labels)?;
        }
        Ok(())
    }

    fn inst(&mut self, inst: &Inst, frame: &Frame, labels: &mut Vec<Label>) -> Res<()> {
        let at = |place: &Place| frame.offsets[place.slot as usize] + place.offset as i64;
        let [first, second] = self.scratch.clone();
        match inst {
            Inst::Literal { to, bytes } => {
                for (offset, chunk) in chunks(bytes.len() as u32) {
                    let value = bytes[offset as usize..(offset + chunk) as usize].iter().rev().fold(0i128, |value, byte| value << 8 | *byte as i128);
                    self.put("constant", vec![first.clone(), Value::Int(value)])?;
                    self.put("store_frame", vec![first.clone(), int(at(to) + offset), int(chunk)])?;
                }
            }
            Inst::Copy { to, from, size } => self.copy(at(to), at(from), *size)?,
            Inst::Address { to, of } => {
                self.put("frame_address", vec![first.clone(), int(at(of))])?;
                self.put("store_frame", vec![first, int(at(to)), int(8)])?;
            }
            Inst::DataAddress { to, data } => {
                let fixup = self.placeholder("data_address", vec![first.clone()])?;
                self.data.push((fixup, *data));
                self.put("store_frame", vec![first, int(at(to)), int(8)])?;
            }
            Inst::Load { to, pointer, offset, size } => {
                self.put("load_frame", vec![first.clone(), int(at(pointer)), int(8)])?;
                for (step, chunk) in chunks(*size) {
                    self.put("load", vec![second.clone(), first.clone(), int(*offset as i64 + step), int(chunk)])?;
                    self.put("store_frame", vec![second.clone(), int(at(to) + step), int(chunk)])?;
                }
            }
            Inst::Store { pointer, offset, from, size } => {
                self.put("load_frame", vec![first.clone(), int(at(pointer)), int(8)])?;
                for (step, chunk) in chunks(*size) {
                    self.put("load_frame", vec![second.clone(), int(at(from) + step), int(chunk)])?;
                    self.put("store", vec![second.clone(), first.clone(), int(*offset as i64 + step), int(chunk)])?;
                }
            }
            Inst::Element { to, pointer, index, stride } => {
                self.put("load_frame", vec![first.clone(), int(at(pointer)), int(8)])?;
                self.put("load_frame", vec![second.clone(), int(at(&index.0)), int(index.1 as i64)])?;
                self.put("multiply_constant", vec![second.clone(), int(*stride as i64)])?;
                self.put("add", vec![first.clone(), second])?;
                self.put("store_frame", vec![first, int(at(to)), int(8)])?;
            }
            Inst::Offset { to, pointer, by } => {
                self.put("load_frame", vec![first.clone(), int(at(pointer)), int(8)])?;
                self.put("add_constant", vec![first.clone(), int(*by as i64)])?;
                self.put("store_frame", vec![first, int(at(to)), int(8)])?;
            }
            Inst::Op { op, arguments, result } => {
                let plan = self.plan(*op, arguments.len(), result.1 > 0)?;
                let sized = |size: u32| matches!(size, 1 | 2 | 4 | 8).then_some(size as i64).ok_or_else(|| Fault::new(NOWHERE, "a machine operation takes values of 1, 2, 4 or 8 bytes".to_owned()));
                for ((place, size), register) in arguments.iter().zip(&plan.operands) {
                    self.put("load_frame", vec![register.clone(), int(at(place)), int(sized(*size)?)])?;
                }
                self.code.extend_from_slice(&plan.bytes);
                if let Some(register) = &plan.result {
                    self.put("store_frame", vec![register.clone(), int(at(&result.0)), int(sized(result.1)?)])?;
                }
            }
            Inst::Call { function, arguments, result } => {
                let (offsets, _) = call_layout(result.1, arguments.iter().map(|(_, size)| *size));
                for ((place, size), offset) in arguments.iter().zip(offsets) {
                    self.copy(frame.outgoing + offset as i64, at(place), *size)?;
                }
                let fixup = self.placeholder("call", Vec::new())?;
                self.calls.push((fixup, *function));
                self.copy(at(&result.0), frame.outgoing, result.1)?;
            }
            Inst::Block => labels.push(Label::Block(Vec::new())),
            Inst::Loop => labels.push(Label::Loop(self.code.len())),
            Inst::If((place, size)) => {
                self.put("load_frame", vec![first.clone(), int(at(place)), int(*size as i64)])?;
                let fixup = self.placeholder("jump_if_zero", vec![first])?;
                labels.push(Label::If(Some(fixup), Vec::new()));
            }
            Inst::Else => {
                let exit = self.placeholder("jump", Vec::new())?;
                let Some(Label::If(pending, exits)) = labels.last_mut() else { return fail(NOWHERE, "`else` without `if`") };
                exits.push(exit);
                let pending = pending.take();
                self.here(pending)?;
            }
            Inst::End => match labels.pop() {
                Some(Label::Block(exits)) => self.here(exits)?,
                Some(Label::If(pending, exits)) => self.here(pending.into_iter().chain(exits))?,
                Some(Label::Loop(_)) => {}
                None => return fail(NOWHERE, "`end` without a block"),
            },
            Inst::Branch(depth) => {
                let fixup = self.placeholder("jump", Vec::new())?;
                let index = labels.len() - 1 - *depth as usize;
                match &mut labels[index] {
                    Label::Loop(start) => {
                        let start = *start;
                        self.patch(&fixup, start)?
                    }
                    Label::Block(exits) | Label::If(_, exits) => exits.push(fixup),
                }
            }
            Inst::Return((place, size)) => {
                self.copy(16, at(place), *size)?;
                self.put("leave", Vec::new())?;
            }
        }
        Ok(())
    }
}

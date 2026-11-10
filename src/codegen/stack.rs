use super::Generator;
use super::ir::{FnRef, Function, Inst, OpRef, Operand, RETURN_SLOT};
use crate::diagnostics::{Diagnostic, Result};
use crate::ideal::value::Value;

const ARGUMENT: u32 = 0;
const FIRST: u32 = 2;
const SECOND: u32 = 3;
const FIRST_SLOT: u32 = 4;

struct Driver<'g, 'a> {
    generator: &'g Generator<'a>,
    data: Vec<i64>,
    depth: u32,
    labels: u32,
    loops: Vec<u32>,
}

pub fn emit(generator: &Generator, main: FnRef, result: u32) -> Result<Vec<u8>> {
    let base = generator.evaluator.machine("data", Vec::new())?.as_usize().ok_or_else(|| Diagnostic::unlocated("`data` must return where data lives"))?;
    let mut blob = Vec::new();
    let data = generator
        .data
        .iter()
        .map(|bytes| {
            blob.resize(blob.len().next_multiple_of(8), 0);
            let address = (base + blob.len()) as i64;
            blob.extend_from_slice(bytes);
            address
        })
        .collect();
    let mut driver = Driver { generator, data, depth: 0, labels: 0, loops: Vec::new() };
    let routines = generator.functions.iter().map(|function| driver.function(function)).collect::<Result<Vec<_>>>()?;
    let arguments = vec![Value::list(routines), Value::integer(main.0), Value::integer(result), Value::bytes(&blob)];
    bytes(generator.evaluator.machine("program", arguments)?, "program")
}

fn bytes(value: Value, name: &str) -> Result<Vec<u8>> {
    value.as_bytes().ok_or_else(|| Diagnostic::unlocated(format!("`{name}` must return bytes, found {}", value.show())))
}

fn slots(insts: &[Inst], current: u32) -> u32 {
    let mut depth = current;
    let mut deepest = current;
    for inst in insts {
        match inst {
            Inst::Push => {
                depth += 1;
                deepest = deepest.max(depth);
            }
            Inst::Pop | Inst::PopA | Inst::CopyN => depth -= 1,
            Inst::If { then, otherwise } => deepest = deepest.max(slots(then, depth)).max(slots(otherwise, depth)),
            Inst::Loop { condition, body } => deepest = deepest.max(slots(condition, depth)).max(slots(body, depth)),
            _ => {}
        }
    }
    deepest
}

impl Driver<'_, '_> {
    fn machine(&self, name: &str, arguments: Vec<Value>) -> Result<Vec<u8>> {
        bytes(self.generator.evaluator.machine(name, arguments)?, name)
    }

    fn word(&self, name: &str) -> Result<Vec<u8>> {
        self.machine(name, Vec::new())
    }

    fn numbered(&self, name: &str, value: i64) -> Result<Vec<u8>> {
        self.machine(name, vec![Value::integer(value)])
    }

    fn get(&self, local: u32) -> Result<Vec<u8>> {
        self.numbered("get", local as i64)
    }

    fn set(&self, local: u32) -> Result<Vec<u8>> {
        self.numbered("set", local as i64)
    }

    fn sequence(&self, parts: impl IntoIterator<Item = Result<Vec<u8>>>) -> Result<Vec<u8>> {
        parts.into_iter().collect::<Result<Vec<_>>>().map(|parts| parts.concat())
    }

    fn offset(&self, base: &str, offset: i32) -> Result<Vec<u8>> {
        self.sequence([self.word(base), self.numbered("constant", offset as i64), self.word("add")])
    }

    fn address(&self, word: Result<Vec<u8>>) -> Result<Vec<u8>> {
        self.sequence([word, self.word("address")])
    }

    fn function(&mut self, function: &Function) -> Result<Value> {
        self.depth = 0;
        self.labels = 0;
        let keep_argument = self.sequence([self.address(self.offset("frame", RETURN_SLOT)), self.get(ARGUMENT), self.numbered("store", self.generator.program.pointer as i64)])?;
        let body = [keep_argument, self.body(&function.body)?].concat();
        let arguments = vec![Value::integer(function.frame_size), Value::integer(slots(&function.body, 0)), Value::bytes(&body)];
        self.generator.evaluator.machine("routine", arguments)
    }

    fn body(&mut self, insts: &[Inst]) -> Result<Vec<u8>> {
        insts.iter().map(|inst| self.inst(inst)).collect::<Result<Vec<_>>>().map(|parts| parts.concat())
    }

    fn nested(&mut self, levels: u32, insts: &[Inst]) -> Result<Vec<u8>> {
        let depth = self.depth;
        self.labels += levels;
        let body = self.body(insts);
        self.labels -= levels;
        self.depth = depth;
        body
    }

    fn copy(&self, to: Result<Vec<u8>>, from: Result<Vec<u8>>, count: Result<Vec<u8>>) -> Result<Vec<u8>> {
        self.sequence([self.address(to), self.address(from), count, self.word("copy")])
    }

    fn inst(&mut self, inst: &Inst) -> Result<Vec<u8>> {
        let size = |size: u32| self.numbered("constant", size as i64);
        match inst {
            Inst::Const(value) => self.sequence([self.numbered("constant", *value), self.set(FIRST)]),
            Inst::Literal(literal) => self.sequence([self.machine("literal", vec![Value::bytes(literal)]), self.set(FIRST)]),
            Inst::Data(blob) => self.sequence([self.numbered("constant", self.data[blob.0 as usize]), self.set(FIRST)]),
            Inst::Frame(offset) => self.sequence([self.offset("frame", *offset), self.set(FIRST)]),
            Inst::Outgoing(offset) => self.sequence([self.offset("stack", *offset), self.set(FIRST)]),
            Inst::AddConst(value) => self.sequence([self.get(FIRST), self.numbered("constant", *value), self.word("add"), self.set(FIRST)]),
            Inst::Load { offset, width } => {
                let place = self.sequence([self.get(FIRST), self.numbered("constant", *offset as i64), self.word("add")]);
                self.sequence([self.address(place), self.numbered("load", width.bytes() as i64), self.set(FIRST)])
            }
            Inst::LoadFrame { offset, width } => self.sequence([self.address(self.offset("frame", *offset)), self.numbered("load", width.bytes() as i64), self.set(FIRST)]),
            Inst::StoreFrame { offset, width } => self.sequence([self.address(self.offset("frame", *offset)), self.get(FIRST), self.numbered("store", width.bytes() as i64)]),
            Inst::Store { width } => self.sequence([self.address(self.get(FIRST)), self.get(SECOND), self.numbered("store", width.bytes() as i64)]),
            Inst::ToB => self.sequence([self.get(FIRST), self.set(SECOND)]),
            Inst::Swap => self.sequence([self.get(FIRST), self.get(SECOND), self.set(FIRST), self.set(SECOND)]),
            Inst::Push => {
                self.depth += 1;
                self.sequence([self.get(FIRST), self.set(FIRST_SLOT + self.depth - 1)])
            }
            Inst::Pop => {
                self.depth -= 1;
                self.sequence([self.get(FIRST_SLOT + self.depth), self.set(SECOND)])
            }
            Inst::PopA => {
                self.depth -= 1;
                self.sequence([self.get(FIRST_SLOT + self.depth), self.set(FIRST)])
            }
            Inst::Add | Inst::Multiply | Inst::Equal | Inst::Unequal => {
                let name = match inst {
                    Inst::Add => "add",
                    Inst::Multiply => "multiply",
                    Inst::Equal => "equal",
                    _ => "unequal",
                };
                self.sequence([self.get(SECOND), self.get(FIRST), self.word(name), self.set(FIRST)])
            }
            Inst::Copy(bytes) => self.copy(self.get(FIRST), self.get(SECOND), size(*bytes)),
            Inst::CopyN => {
                self.depth -= 1;
                self.copy(self.get(FIRST), self.get(SECOND), self.get(FIRST_SLOT + self.depth))
            }
            Inst::CopyToFrame { offset, size: bytes } => self.copy(self.offset("frame", *offset), self.get(FIRST), size(*bytes)),
            Inst::CopyFromFrame { offset, size: bytes } => self.copy(self.get(FIRST), self.offset("frame", *offset), size(*bytes)),
            Inst::CopyToOutgoing { offset, size: bytes } => self.copy(self.offset("stack", *offset), self.get(FIRST), size(*bytes)),
            Inst::Reserve(bytes) => self.numbered("grow_stack", *bytes as i64),
            Inst::Release(bytes) => self.numbered("shrink_stack", *bytes as i64),
            Inst::Call(callee) => self.sequence([self.get(FIRST), self.numbered("call", callee.0 as i64)]),
            Inst::Op { op, operands, produces } => self.op(*op, operands, *produces),
            Inst::Panic => self.word("panic"),
            Inst::If { then, otherwise } => {
                let then = self.nested(1, then)?;
                let otherwise = self.nested(1, otherwise)?;
                self.sequence([self.get(FIRST), self.machine("when", vec![Value::bytes(&then), Value::bytes(&otherwise)])])
            }
            Inst::Loop { condition, body } => {
                self.loops.push(self.labels);
                let test = [self.nested(2, condition)?, self.get(FIRST)?].concat();
                let body = self.nested(2, body);
                self.loops.pop();
                self.machine("repeat", vec![Value::bytes(&test), Value::bytes(&body?)])
            }
            Inst::Break => self.numbered("branch", (self.labels - self.enclosing_loop() - 1) as i64),
            Inst::Continue => self.numbered("branch", (self.labels - self.enclosing_loop() - 2) as i64),
            Inst::Return => self.numbered("branch", self.labels as i64),
        }
    }

    fn enclosing_loop(&self) -> u32 {
        *self.loops.last().expect("break and continue sit inside a loop")
    }

    fn op(&self, op: OpRef, operands: &[Operand], produces: bool) -> Result<Vec<u8>> {
        let emitter = self.generator.emitter(op)?;
        let registration = emitter.registration;
        if registration.operands.is_some() || registration.result.is_some() || registration.clobbers.is_some() {
            return Err(Diagnostic::new(registration.span, "a stack machine has no registers to place operands in or clobber"));
        }
        let pushed = operands.iter().map(|operand| self.sequence([self.address(self.offset("frame", operand.offset)), self.numbered("load", operand.size as i64)]));
        let encoded = self.generator.evaluator.call_with(emitter.function, None, emitter.types, Vec::new(), registration.span).and_then(|encoded| bytes(encoded, &emitter.function.name.name));
        let kept = if produces { self.set(FIRST) } else { Ok(Vec::new()) };
        self.sequence(pushed.chain([encoded, kept]))
    }
}

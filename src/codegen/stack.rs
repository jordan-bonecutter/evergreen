mod code;
mod lower;

use super::Generator;
use super::core::Function;
use super::ir::{FnRef, OpRef};
use crate::diagnostics::{Diagnostic, Result};
use crate::ideal::value::Value;
use code::{Code, Routine};

struct Driver<'g, 'a> {
    generator: &'g Generator<'a>,
    data: Vec<i64>,
    labels: u32,
    loops: Vec<u32>,
}

pub fn emit(generator: &Generator, functions: &[Function], main: FnRef, result: u32) -> Result<Vec<u8>> {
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
    let mut driver = Driver { generator, data, labels: 0, loops: Vec::new() };
    let routines = functions.iter().map(|function| driver.routine(&lower::lower(function, generator.program.pointer))).collect::<Result<Vec<_>>>()?;
    let arguments = vec![Value::list(routines), Value::integer(main.0), Value::integer(result), Value::bytes(&blob)];
    bytes(generator.evaluator.machine("program", arguments)?, "program")
}

fn bytes(value: Value, name: &str) -> Result<Vec<u8>> {
    value.as_bytes().ok_or_else(|| Diagnostic::unlocated(format!("`{name}` must return bytes, found {}", value.show())))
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

    fn routine(&mut self, routine: &Routine) -> Result<Value> {
        self.labels = 0;
        let body = self.block(&routine.body)?;
        self.generator.evaluator.machine("routine", vec![Value::integer(routine.frame), Value::integer(routine.depth), Value::bytes(&body)])
    }

    fn block(&mut self, code: &[Code]) -> Result<Vec<u8>> {
        code.iter().map(|step| self.step(step)).collect::<Result<Vec<_>>>().map(|parts| parts.concat())
    }

    fn nested(&mut self, levels: u32, code: &[Code]) -> Result<Vec<u8>> {
        self.labels += levels;
        let body = self.block(code);
        self.labels -= levels;
        body
    }

    fn step(&mut self, step: &Code) -> Result<Vec<u8>> {
        match step {
            Code::Constant(value) => self.numbered("constant", *value),
            Code::Literal(literal) => self.machine("literal", vec![Value::bytes(literal)]),
            Code::Data(blob) => self.numbered("constant", self.data[blob.0 as usize]),
            Code::Frame => self.word("frame"),
            Code::Stack => self.word("stack"),
            Code::Result => self.word("result"),
            Code::Address => self.word("address"),
            Code::Load(size) => self.numbered("load", *size as i64),
            Code::Store(size) => self.numbered("store", *size as i64),
            Code::Narrow(size) => self.numbered("narrow", *size as i64),
            Code::Add => self.word("add"),
            Code::Multiply => self.word("multiply"),
            Code::Equal => self.word("equal"),
            Code::Unequal => self.word("unequal"),
            Code::Copy => self.word("copy"),
            Code::Op { op, .. } => self.op(*op),
            Code::Reserve(size) => self.numbered("grow_stack", *size as i64),
            Code::Release(size) => self.numbered("shrink_stack", *size as i64),
            Code::Call(callee) => self.numbered("call", callee.0 as i64),
            Code::Panic => self.word("panic"),
            Code::If { then, otherwise } => {
                let then = self.nested(1, then)?;
                let otherwise = self.nested(1, otherwise)?;
                self.machine("when", vec![Value::bytes(&then), Value::bytes(&otherwise)])
            }
            Code::Switch { arms, targets, otherwise } => {
                let count = arms.len() as u32;
                let arms = arms.iter().enumerate().map(|(index, arm)| self.nested(count - index as u32 + 1, arm).map(|arm| Value::bytes(&arm))).collect::<Result<Vec<_>>>()?;
                let otherwise = self.nested(1, otherwise)?;
                let targets = targets.iter().map(|target| Value::integer(*target as i64)).collect();
                self.machine("choose", vec![Value::list(targets), Value::list(arms), Value::bytes(&otherwise)])
            }
            Code::Loop { test, body } => {
                self.loops.push(self.labels);
                let test = self.nested(2, test);
                let body = self.nested(2, body);
                self.loops.pop();
                self.machine("repeat", vec![Value::bytes(&test?), Value::bytes(&body?)])
            }
            Code::Break => self.numbered("branch", (self.labels - self.enclosing_loop() - 1) as i64),
            Code::Continue => self.numbered("branch", (self.labels - self.enclosing_loop() - 2) as i64),
            Code::Return => self.numbered("branch", self.labels as i64),
        }
    }

    fn enclosing_loop(&self) -> u32 {
        *self.loops.last().expect("break and continue sit inside a loop")
    }

    fn op(&self, op: OpRef) -> Result<Vec<u8>> {
        let emitter = self.generator.emitter(op)?;
        let registration = emitter.registration;
        if registration.operands.is_some() || registration.result.is_some() || registration.clobbers.is_some() {
            return Err(Diagnostic::new(registration.span, "a stack machine has no registers to place operands in or clobber"));
        }
        self.generator.evaluator.call_with(emitter.function, None, emitter.types, Vec::new(), registration.span).and_then(|encoded| bytes(encoded, &emitter.function.name.name))
    }
}

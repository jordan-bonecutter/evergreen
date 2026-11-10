mod code;
mod lower;

use super::Generator;
use super::core::Function;
use super::core::{FnRef, OpRef};
use crate::diagnostics::{Diagnostic, Result};
use crate::ideal::value::Value;
use code::{Code, Routine};

#[derive(Clone, Copy)]
struct Label(usize);

enum Reference {
    Jump(Label),
    JumpIfZero(Label),
    Table(Vec<Label>),
}

struct Fixup {
    at: usize,
    length: usize,
    reference: Reference,
}

struct Driver<'g, 'a> {
    generator: &'g Generator<'a>,
    data: Vec<i64>,
    jumps: bool,
    code: Vec<u8>,
    depth: u32,
    nests: Vec<u32>,
    labels: Vec<Option<usize>>,
    fixups: Vec<Fixup>,
    loops: Vec<(Label, Label)>,
    exit: Label,
}

pub fn emit(generator: &Generator, functions: &[Function], main: FnRef, result: u32) -> Result<Vec<u8>> {
    let world = &generator.program.world;
    let jumps = match (world.inhabits("Blocks"), world.inhabits("Jumps")) {
        (true, false) => false,
        (false, true) => true,
        _ => return Err(Diagnostic::unlocated("a stack machine says how control flows exactly once: an `ideal impl Blocks` or an `ideal impl Jumps`")),
    };
    let mut blob = Vec::new();
    let data = generator
        .data
        .iter()
        .map(|bytes| {
            blob.resize(blob.len().next_multiple_of(8), 0);
            let offset = blob.len() as i64;
            blob.extend_from_slice(bytes);
            offset
        })
        .collect();
    let mut driver = Driver { generator, data, jumps, code: Vec::new(), depth: 0, nests: Vec::new(), labels: Vec::new(), fixups: Vec::new(), loops: Vec::new(), exit: Label(0) };
    let routines = functions.iter().map(|function| driver.routine(&lower::lower(function, generator.program.pointer))).collect::<Result<Vec<_>>>()?;
    let arguments = vec![Value::list(routines), Value::integer(main.0), Value::integer(result), Value::bytes(&blob)];
    bytes(generator.evaluator.machine("program", arguments)?, "program")
}

fn bytes(value: Value, name: &str) -> Result<Vec<u8>> {
    value.as_bytes().ok_or_else(|| Diagnostic::unlocated(format!("`{name}` must return bytes, found {}", value.show())))
}

impl Driver<'_, '_> {
    fn machine(&mut self, name: &str, arguments: Vec<Value>) -> Result<()> {
        let encoded = bytes(self.generator.evaluator.machine(name, arguments)?, name)?;
        self.code.extend(encoded);
        Ok(())
    }

    fn word(&mut self, name: &str) -> Result<()> {
        self.machine(name, Vec::new())
    }

    fn numbered(&mut self, name: &str, value: i64) -> Result<()> {
        self.machine(name, vec![Value::integer(value)])
    }

    fn routine(&mut self, routine: &Routine) -> Result<Value> {
        self.depth = 0;
        self.labels.clear();
        self.exit = self.label();
        self.block(&routine.body)?;
        self.bind(self.exit);
        self.resolve()?;
        let body = std::mem::take(&mut self.code);
        self.generator.evaluator.machine("routine", vec![Value::integer(routine.frame), Value::integer(routine.depth), Value::bytes(&body)])
    }

    fn block(&mut self, code: &[Code]) -> Result<()> {
        code.iter().try_for_each(|step| self.step(step))
    }

    fn nested(&mut self, levels: u32, code: &[Code]) -> Result<Value> {
        let outer = std::mem::take(&mut self.code);
        self.depth += levels;
        let filled = self.block(code);
        self.depth -= levels;
        let inner = std::mem::replace(&mut self.code, outer);
        filled.map(|()| Value::bytes(&inner))
    }

    fn label(&mut self) -> Label {
        self.labels.push(None);
        Label(self.labels.len() - 1)
    }

    fn bind(&mut self, label: Label) {
        self.labels[label.0] = Some(self.code.len());
    }

    fn encode(&self, reference: &Reference, distances: &[i64]) -> Result<Vec<u8>> {
        let (name, argument) = match reference {
            Reference::Jump(_) => ("jump", Value::integer(distances[0])),
            Reference::JumpIfZero(_) => ("jump_if_zero", Value::integer(distances[0])),
            Reference::Table(_) => ("jump_table", Value::list(distances.iter().map(|distance| Value::integer(*distance)).collect())),
        };
        bytes(self.generator.evaluator.machine(name, vec![argument])?, name)
    }

    fn targets(reference: &Reference) -> Vec<Label> {
        match reference {
            Reference::Jump(label) | Reference::JumpIfZero(label) => vec![*label],
            Reference::Table(labels) => labels.clone(),
        }
    }

    fn refer(&mut self, reference: Reference) -> Result<()> {
        let placeholder = self.encode(&reference, &vec![0; Self::targets(&reference).len()])?;
        self.fixups.push(Fixup { at: self.code.len(), length: placeholder.len(), reference });
        self.code.extend(placeholder);
        Ok(())
    }

    fn resolve(&mut self) -> Result<()> {
        for fixup in std::mem::take(&mut self.fixups) {
            let origin = (fixup.at + fixup.length) as i64;
            let distances: Vec<i64> = Self::targets(&fixup.reference).iter().map(|label| self.labels[label.0].expect("every label is bound") as i64 - origin).collect();
            let encoded = self.encode(&fixup.reference, &distances)?;
            if encoded.len() != fixup.length {
                return Err(Diagnostic::unlocated("the target encodes a jump with a size that depends on the distance; the compiler needs a fixed size"));
            }
            self.code[fixup.at..fixup.at + fixup.length].copy_from_slice(&encoded);
        }
        Ok(())
    }

    fn step(&mut self, step: &Code) -> Result<()> {
        match step {
            Code::Constant(value) => self.numbered("constant", *value),
            Code::Literal(literal) => self.machine("literal", vec![Value::bytes(literal)]),
            Code::Data(blob) => self.numbered("data", self.data[blob.0 as usize]),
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
            Code::If { then, otherwise } if self.jumps => {
                let (other, end) = (self.label(), self.label());
                self.refer(Reference::JumpIfZero(other))?;
                self.block(then)?;
                self.refer(Reference::Jump(end))?;
                self.bind(other);
                self.block(otherwise)?;
                self.bind(end);
                Ok(())
            }
            Code::If { then, otherwise } => {
                let then = self.nested(1, then)?;
                let otherwise = self.nested(1, otherwise)?;
                self.machine("when", vec![then, otherwise])
            }
            Code::Switch { arms, targets, otherwise } if self.jumps => {
                let landings: Vec<Label> = arms.iter().map(|_| self.label()).collect();
                let (other, end) = (self.label(), self.label());
                self.refer(Reference::Table(targets.iter().map(|target| landings.get(*target).copied().unwrap_or(other)).collect()))?;
                self.refer(Reference::Jump(other))?;
                for (arm, landing) in arms.iter().zip(landings) {
                    self.bind(landing);
                    self.block(arm)?;
                    self.refer(Reference::Jump(end))?;
                }
                self.bind(other);
                self.block(otherwise)?;
                self.bind(end);
                Ok(())
            }
            Code::Switch { arms, targets, otherwise } => {
                let count = arms.len() as u32;
                let arms = arms.iter().enumerate().map(|(index, arm)| self.nested(count - index as u32 + 1, arm)).collect::<Result<Vec<_>>>()?;
                let otherwise = self.nested(1, otherwise)?;
                let targets = targets.iter().map(|target| Value::integer(*target as i64)).collect();
                self.machine("choose", vec![Value::list(targets), Value::list(arms), otherwise])
            }
            Code::Loop { test, body } if self.jumps => {
                let (top, end) = (self.label(), self.label());
                self.bind(top);
                self.block(test)?;
                self.refer(Reference::JumpIfZero(end))?;
                self.loops.push((top, end));
                let looped = self.block(body);
                self.loops.pop();
                looped?;
                self.refer(Reference::Jump(top))?;
                self.bind(end);
                Ok(())
            }
            Code::Loop { test, body } => {
                self.nests.push(self.depth);
                let test = self.nested(2, test);
                let body = self.nested(2, body);
                self.nests.pop();
                self.machine("repeat", vec![test?, body?])
            }
            Code::Break if self.jumps => self.refer(Reference::Jump(self.enclosing().1)),
            Code::Continue if self.jumps => self.refer(Reference::Jump(self.enclosing().0)),
            Code::Return if self.jumps => self.refer(Reference::Jump(self.exit)),
            Code::Break => self.numbered("branch", (self.depth - self.nest() - 1) as i64),
            Code::Continue => self.numbered("branch", (self.depth - self.nest() - 2) as i64),
            Code::Return => self.numbered("branch", self.depth as i64),
        }
    }

    fn enclosing(&self) -> (Label, Label) {
        *self.loops.last().expect("break and continue sit inside a loop")
    }

    fn nest(&self) -> u32 {
        *self.nests.last().expect("break and continue sit inside a loop")
    }

    fn op(&mut self, op: OpRef) -> Result<()> {
        let emitter = self.generator.emitter(op)?;
        let registration = emitter.registration;
        if registration.operands.is_some() || registration.result.is_some() || registration.clobbers.is_some() {
            return Err(Diagnostic::new(registration.span, "a stack machine has no registers to place operands in or clobber"));
        }
        let encoded = self.generator.evaluator.call_with(emitter.function, None, emitter.types, Vec::new(), registration.span).and_then(|encoded| bytes(encoded, &emitter.function.name.name))?;
        self.code.extend(encoded);
        Ok(())
    }
}

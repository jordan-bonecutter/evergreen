use std::collections::HashMap;

use super::code::{Code, Virtual};
use crate::codegen::core::OpRef;
use crate::codegen::layout::SLOT;
use crate::diagnostics::{Diagnostic, Result};

#[derive(Clone)]
pub struct Limits {
    pub operands: Vec<Option<usize>>,
    pub result: Option<usize>,
    pub clobbers: Vec<usize>,
}

#[derive(Clone, Copy)]
enum Home {
    Register(usize),
    Slot(i32),
}

struct Allocator<'a> {
    limits: &'a dyn Fn(OpRef, usize) -> Result<Limits>,
    placed: Vec<Code<usize>>,
    held: Vec<Option<Virtual>>,
    homes: HashMap<Virtual, Home>,
    last: HashMap<Virtual, usize>,
    wanted: HashMap<Virtual, usize>,
    frame: i32,
}

pub fn allocate(code: Vec<Code<Virtual>>, registers: usize, frame: i32, limits: &dyn Fn(OpRef, usize) -> Result<Limits>) -> Result<(Vec<Code<usize>>, i32)> {
    let mut last = HashMap::new();
    let mut wanted = HashMap::new();
    for (index, step) in code.iter().enumerate() {
        step.reads().into_iter().for_each(|read| {
            last.insert(read, index);
        });
        match step {
            Code::Op { op, operands, .. } => limits(*op, operands.len())?.operands.iter().zip(operands).for_each(|(pin, operand)| {
                pin.iter().for_each(|pin| {
                    wanted.insert(*operand, *pin);
                })
            }),
            Code::Call { result, .. } => {
                wanted.insert(*result, 0);
            }
            _ => {}
        }
    }
    let mut allocator = Allocator { limits, placed: Vec::new(), held: vec![None; registers], homes: HashMap::new(), last, wanted, frame };
    code.into_iter().enumerate().try_for_each(|(index, step)| allocator.step(index, step))?;
    Ok((allocator.placed, allocator.frame))
}

fn short() -> Diagnostic {
    Diagnostic::unlocated("this needs more registers than the machine has")
}

impl Allocator<'_> {
    fn register(&self, value: Virtual) -> usize {
        match self.homes[&value] {
            Home::Register(register) => register,
            Home::Slot(_) => unreachable!("a value is brought into a register before it is used"),
        }
    }

    fn hold(&mut self, value: Virtual, register: usize) {
        self.held[register] = Some(value);
        self.homes.insert(value, Home::Register(register));
    }

    fn spill(&mut self, value: Virtual) {
        let from = self.register(value);
        self.frame -= SLOT.size as i32;
        self.placed.push(Code::StoreFrame { offset: self.frame, from, size: SLOT.size });
        self.held[from] = None;
        self.homes.insert(value, Home::Slot(self.frame));
    }

    fn free(&mut self, avoid: &[usize], busy: &[Virtual], prefer: Option<usize>) -> Result<usize> {
        let open = |held: &[Option<Virtual>], register: &usize| held[*register].is_none() && !avoid.contains(register);
        if let Some(register) = prefer.filter(|register| open(&self.held, register)).or_else(|| (0..self.held.len()).find(|register| open(&self.held, register))) {
            return Ok(register);
        }
        let victim = (0..self.held.len())
            .filter(|register| !avoid.contains(register))
            .filter_map(|register| self.held[register].filter(|value| !busy.contains(value)).map(|value| (register, value)))
            .max_by_key(|(_, value)| self.last.get(value).copied().unwrap_or(0));
        let (register, value) = victim.ok_or_else(short)?;
        self.spill(value);
        Ok(register)
    }

    fn bring(&mut self, value: Virtual, busy: &[Virtual]) -> Result<()> {
        if let Home::Slot(offset) = self.homes[&value] {
            let to = self.free(&[], busy, self.wanted.get(&value).copied())?;
            self.placed.push(Code::LoadFrame { to, offset, size: SLOT.size });
            self.hold(value, to);
        }
        Ok(())
    }

    fn shift(&mut self, value: Virtual, to: usize) {
        let from = self.register(value);
        self.placed.push(Code::Move { to, from });
        self.held[from] = None;
        self.hold(value, to);
    }

    fn evacuate(&mut self, value: Virtual, avoid: &[usize], busy: &[Virtual]) -> Result<()> {
        match (0..self.held.len()).find(|register| self.held[*register].is_none() && !avoid.contains(register)) {
            Some(to) => self.shift(value, to),
            None if busy.contains(&value) => {
                let to = self.free(avoid, busy, None)?;
                self.shift(value, to);
            }
            None => self.spill(value),
        }
        Ok(())
    }

    fn retire(&mut self, index: usize, values: &[Virtual]) {
        for value in values.iter().filter(|value| self.last.get(value).is_none_or(|last| *last <= index)) {
            if let Some(Home::Register(register)) = self.homes.remove(value) {
                self.held[register] = None;
            }
        }
    }

    fn step(&mut self, index: usize, step: Code<Virtual>) -> Result<()> {
        match step {
            Code::Label(_) if self.homes.keys().any(|value| self.last.get(value).is_some_and(|last| *last > index)) => Err(Diagnostic::unlocated("a value was still held in a register where two paths meet; this is a bug in the compiler")),
            Code::Op { op, result, operands } => self.op(index, op, result, operands),
            Code::Call { callee, result } => {
                self.bring(result, &[result])?;
                let others: Vec<Virtual> = self.held.iter().flatten().copied().filter(|value| *value != result).collect();
                others.into_iter().for_each(|value| self.spill(value));
                if self.register(result) != 0 {
                    self.shift(result, 0);
                }
                self.placed.push(Code::Call { callee, result: 0 });
                self.retire(index, &[result]);
                Ok(())
            }
            other => {
                let reads = other.reads();
                reads.iter().try_for_each(|read| self.bring(*read, &reads))?;
                let at: HashMap<Virtual, usize> = reads.iter().map(|read| (*read, self.register(*read))).collect();
                self.retire(index, &reads);
                let made = match other.makes() {
                    Some(made) => {
                        let live: Vec<Virtual> = reads.iter().copied().filter(|read| self.homes.contains_key(read)).collect();
                        let to = self.free(&[], &live, self.wanted.get(&made).copied())?;
                        self.hold(made, to);
                        Some((made, to))
                    }
                    None => None,
                };
                self.placed.push(other.placed(&mut |value| match made {
                    Some((made, to)) if made == value => to,
                    _ => at[&value],
                }));
                made.iter().for_each(|(made, _)| self.retire(index, &[*made]));
                Ok(())
            }
        }
    }

    fn op(&mut self, index: usize, op: OpRef, result: Option<Virtual>, operands: Vec<Virtual>) -> Result<()> {
        let limits = (self.limits)(op, operands.len())?;
        if operands.iter().any(|operand| self.last.get(operand) != Some(&index)) {
            return Err(Diagnostic::unlocated("an op's operand was needed again after the op; this is a bug in the compiler"));
        }
        let pins: Vec<usize> = limits.operands.iter().flatten().copied().collect();
        let forbidden: Vec<usize> = pins.iter().chain(&limits.result).chain(&limits.clobbers).copied().collect();
        operands.iter().try_for_each(|operand| self.bring(*operand, &operands))?;
        let bystanders: Vec<Virtual> = (0..self.held.len()).filter(|register| forbidden.contains(register)).filter_map(|register| self.held[register]).filter(|value| !operands.contains(value)).collect();
        bystanders.into_iter().try_for_each(|value| self.evacuate(value, &forbidden, &operands))?;
        for (operand, pin) in operands.iter().zip(&limits.operands) {
            match pin {
                Some(pin) if self.register(*operand) != *pin => {
                    if let Some(sitting) = self.held[*pin] {
                        let pinned = operands.iter().zip(&limits.operands).any(|(other, pin)| *other == sitting && pin.is_some());
                        self.evacuate(sitting, if pinned { &pins } else { &forbidden }, &operands)?;
                    }
                    self.shift(*operand, *pin);
                }
                None if forbidden.contains(&self.register(*operand)) => self.evacuate(*operand, &forbidden, &operands)?,
                _ => {}
            }
        }
        let places: Vec<usize> = operands.iter().map(|operand| self.register(*operand)).collect();
        let to = match (result, limits.result) {
            (None, _) => None,
            (Some(_), Some(pin)) => Some(pin),
            (Some(_), None) => {
                let avoid: Vec<usize> = forbidden.iter().chain(&places).copied().collect();
                Some(self.free(&avoid, &operands, None)?)
            }
        };
        self.placed.push(Code::Op { op, result: to, operands: places });
        self.retire(index, &operands);
        for register in &limits.clobbers {
            self.held[*register] = None;
        }
        if let (Some(result), Some(to)) = (result, to) {
            self.hold(result, to);
            self.retire(index, &[result]);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEPT: i32 = -8;
    const POISON: i64 = 0x0BAD_0BAD;

    fn limits_of(op: OpRef, operands: usize) -> Result<Limits> {
        Ok(match op.0 {
            1 => Limits { operands: vec![Some(0), None], result: Some(0), clobbers: vec![3] },
            2 => Limits { operands: vec![Some(0)], result: Some(1), clobbers: Vec::new() },
            3 => Limits { operands: vec![Some(0), Some(1)], result: None, clobbers: vec![2] },
            _ => Limits { operands: vec![None; operands], result: None, clobbers: Vec::new() },
        })
    }

    fn meaning(op: OpRef, operands: &[i64]) -> i64 {
        operands.iter().enumerate().map(|(index, operand)| operand * (index as i64 + 2)).sum::<i64>() + i64::from(op.0)
    }

    fn run<R: Copy + Eq + std::hash::Hash + std::fmt::Debug>(code: &[Code<R>], after_op: &mut dyn FnMut(OpRef, &[R], Option<R>, &mut HashMap<R, i64>)) -> i64 {
        let mut held: HashMap<R, i64> = HashMap::new();
        let mut frame: HashMap<i32, i64> = HashMap::new();
        for step in code {
            match step {
                Code::Constant { to, value } => drop(held.insert(*to, *value)),
                Code::Move { to, from } => drop(held.insert(*to, held[from])),
                Code::LoadFrame { to, offset, .. } => drop(held.insert(*to, frame[offset])),
                Code::StoreFrame { offset, from, .. } => drop(frame.insert(*offset, held[from])),
                Code::Add { to, from } => drop(held.insert(*to, held[to] + held[from])),
                Code::Op { op, result, operands } => {
                    let computed = meaning(*op, &operands.iter().map(|operand| held[operand]).collect::<Vec<_>>());
                    after_op(*op, operands, *result, &mut held);
                    result.iter().for_each(|result| drop(held.insert(*result, computed)));
                }
                other => panic!("the test machine does not run {other:?}"),
            }
        }
        frame[&KEPT]
    }

    fn agree(code: Vec<Code<Virtual>>, registers: usize) {
        let expected = run(&code, &mut |_, _, _, _| {});
        let (placed, _) = allocate(code, registers, -16, &limits_of).expect("the values fit");
        assert!(placed.iter().flat_map(|step| step.reads().into_iter().chain(step.makes())).all(|register| register < registers));
        let found = run(&placed, &mut |op, operands, result, held| {
            let limits = limits_of(op, operands.len()).expect("limits");
            let forbidden: Vec<usize> = limits.operands.iter().flatten().chain(&limits.result).chain(&limits.clobbers).copied().collect();
            for (operand, pin) in operands.iter().zip(&limits.operands) {
                match pin {
                    Some(pin) => assert_eq!(operand, pin, "a pinned operand sits in its register"),
                    None => assert!(!forbidden.contains(operand), "a free operand stays out of the registers the op claims"),
                }
            }
            match (result, limits.result) {
                (Some(result), Some(pin)) => assert_eq!(result, pin),
                (Some(result), None) => assert!(!operands.contains(&result) && !forbidden.contains(&result)),
                (None, _) => {}
            }
            operands.iter().chain(&limits.clobbers).for_each(|register| drop(held.insert(*register, POISON)));
        });
        assert_eq!(found, expected);
    }

    fn constant(to: u32, value: i64) -> Code<Virtual> {
        Code::Constant { to: Virtual(to), value }
    }

    fn add(to: u32, from: u32) -> Code<Virtual> {
        Code::Add { to: Virtual(to), from: Virtual(from) }
    }

    fn op(op: u32, result: u32, operands: &[u32]) -> Code<Virtual> {
        Code::Op { op: OpRef(op), result: Some(Virtual(result)), operands: operands.iter().map(|operand| Virtual(*operand)).collect() }
    }

    fn keep(from: u32) -> Code<Virtual> {
        Code::StoreFrame { offset: KEPT, from: Virtual(from), size: 8 }
    }

    #[test]
    fn more_values_than_registers_spill_and_come_back() {
        let made = (0..8).map(|index| constant(index, i64::from(index) + 1));
        let summed = (1..8).rev().map(|index| add(0, index));
        agree(made.chain(summed).chain([keep(0)]).collect(), 3);
    }

    #[test]
    fn values_an_op_does_not_use_survive_its_pins_and_clobbers() {
        agree(vec![constant(0, 10), constant(1, 20), constant(2, 30), constant(3, 3), constant(4, 4), op(1, 5, &[3, 4]), add(5, 0), add(5, 1), add(5, 2), keep(5)], 4);
    }

    #[test]
    fn operands_reach_their_pins_when_others_sit_there() {
        agree(vec![constant(0, 5), constant(1, 6), constant(2, 7), op(2, 3, &[0]), op(3, 4, &[1, 2]), add(4, 3), keep(4)], 4);
    }

    #[test]
    fn many_shuffled_programs_compute_what_they_would_with_endless_registers() {
        let mut seed: u64 = 0x2545F4914F6CDD1D;
        let mut draw = |below: u64| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) % below
        };
        for round in 0..400 {
            let mut code = Vec::new();
            let mut pool: Vec<u32> = Vec::new();
            let mut next = 0;
            for _ in 0..(6 + draw(20)) {
                match (draw(4), pool.len()) {
                    (0, _) | (_, 0 | 1) => {
                        code.push(constant(next, draw(50) as i64));
                        pool.push(next);
                        next += 1;
                    }
                    (1, _) => {
                        let from = pool.swap_remove(draw(pool.len() as u64) as usize);
                        let to = pool[draw(pool.len() as u64) as usize];
                        code.push(add(to, from));
                    }
                    (_, _) => {
                        let (kind, count) = [(1, 2), (2, 1), (3, 2), (9, 2), (9, 1)][draw(5) as usize];
                        let operands: Vec<u32> = (0..count).map(|_| pool.swap_remove(draw(pool.len() as u64) as usize)).collect();
                        code.push(op(kind, next, &operands));
                        pool.push(next);
                        next += 1;
                    }
                }
            }
            let (kept, rest) = pool.split_first().expect("a value is left");
            code.extend(rest.iter().map(|from| add(*kept, *from)));
            code.push(keep(*kept));
            agree(code, 4 + (round % 3));
        }
    }

    #[test]
    fn free_operands_and_results_fit_in_few_registers() {
        agree(vec![constant(0, 2), constant(1, 3), op(9, 2, &[0, 1]), constant(3, 4), op(9, 4, &[2, 3]), constant(5, 5), op(1, 6, &[4, 5]), keep(6)], 4);
    }
}

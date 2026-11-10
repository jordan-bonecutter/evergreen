use super::core::{Body, Function, LocalId, Location, Statement, Value, ValueKind};
use super::ir::{DataRef, FnRef};

pub struct Pruned {
    pub functions: Vec<Function>,
    pub kept: Vec<usize>,
    pub entry: FnRef,
    pub data: Vec<Vec<u8>>,
}

enum Seen<'a> {
    Read(&'a mut LocalId),
    Written(&'a mut LocalId),
    Callee(&'a mut FnRef),
    Data(&'a mut DataRef),
}

pub fn prune(mut functions: Vec<Function>, entry: FnRef, data: Vec<Vec<u8>>) -> Pruned {
    let mut hollow = vec![false; functions.len()];
    loop {
        functions.iter_mut().for_each(|function| tidy(function, &hollow));
        let now: Vec<bool> = functions.iter().map(does_nothing).collect();
        if now == hollow {
            break;
        }
        hollow = now;
    }
    let reached = reach(&mut functions, entry);
    let mut used = vec![false; data.len()];
    functions.iter_mut().zip(&reached).filter(|(_, reached)| **reached).for_each(|(function, _)| {
        each(function, &mut |seen| {
            if let Seen::Data(blob) = seen {
                used[blob.0 as usize] = true;
            }
        })
    });
    let (functions_renamed, data_renamed) = (numbering(&reached), numbering(&used));
    let kept: Vec<usize> = (0..functions.len()).filter(|index| reached[*index]).collect();
    let mut functions: Vec<Function> = functions.into_iter().zip(&reached).filter(|(_, reached)| **reached).map(|(function, _)| function).collect();
    functions.iter_mut().for_each(|function| {
        each(function, &mut |seen| match seen {
            Seen::Callee(callee) => *callee = FnRef(functions_renamed[callee.0 as usize]),
            Seen::Data(blob) => *blob = DataRef(data_renamed[blob.0 as usize]),
            Seen::Read(_) | Seen::Written(_) => {}
        })
    });
    let data = data.into_iter().zip(&used).filter(|(_, used)| **used).map(|(blob, _)| blob).collect();
    Pruned { functions, kept, entry: FnRef(functions_renamed[entry.0 as usize]), data }
}

pub fn known(value: &Value) -> Option<bool> {
    constant(value).map(|constant| constant != 0)
}

fn constant(value: &Value) -> Option<u64> {
    match &value.kind {
        ValueKind::Literal(bytes) if bytes.len() <= 8 => Some(bytes.iter().rev().fold(0, |number, byte| number << 8 | u64::from(*byte))),
        ValueKind::Word(word) => Some(*word as u64),
        ValueKind::Resized(inner) => constant(inner).map(|constant| match value.layout.size {
            size @ 1..8 => constant & ((1 << (8 * size)) - 1),
            _ => constant,
        }),
        ValueKind::Not(inner) => constant(inner).map(|constant| u64::from(constant == 0)),
        ValueKind::Same(left, right) => Some(u64::from(constant(left)? == constant(right)?)),
        ValueKind::Differ(left, right) => Some(u64::from(constant(left)? != constant(right)?)),
        _ => None,
    }
}

fn numbering(kept: &[bool]) -> Vec<u32> {
    kept.iter()
        .scan(0, |next, kept| {
            let number = *next;
            *next += u32::from(*kept);
            Some(number)
        })
        .collect()
}

fn does_nothing(function: &Function) -> bool {
    function.result.size == 0 && matches!(&function.body, Body::Statements(statements) if statements.is_empty())
}

fn reach(functions: &mut [Function], entry: FnRef) -> Vec<bool> {
    let mut reached = vec![false; functions.len()];
    let mut waiting = vec![entry.0 as usize];
    while let Some(index) = waiting.pop() {
        if std::mem::replace(&mut reached[index], true) {
            continue;
        }
        each(&mut functions[index], &mut |seen| {
            if let Seen::Callee(callee) = seen {
                waiting.push(callee.0 as usize);
            }
        });
    }
    reached
}

fn each(function: &mut Function, seen: &mut dyn FnMut(Seen)) {
    if let Body::Statements(statements) = &mut function.body {
        block(statements, seen);
    }
}

fn block(statements: &mut [Statement], seen: &mut dyn FnMut(Seen)) {
    statements.iter_mut().for_each(|statement| match statement {
        Statement::Assign { place, value } => {
            location(place, false, seen);
            operand(value, seen);
        }
        Statement::Call { callee, receiver, arguments, result, .. } => {
            seen(Seen::Callee(callee));
            receiver.iter_mut().chain(arguments).for_each(|value| operand(value, seen));
            result.iter_mut().for_each(|place| location(place, false, seen));
        }
        Statement::Swap { first, second, .. } => {
            location(first, true, seen);
            location(second, true, seen);
        }
        Statement::If { condition, then, otherwise } => {
            operand(condition, seen);
            block(then, seen);
            block(otherwise, seen);
        }
        Statement::Switch { on, arms, otherwise } => {
            operand(on, seen);
            arms.iter_mut().for_each(|(_, arm)| block(arm, seen));
            block(otherwise, seen);
        }
        Statement::Loop { test, condition, body } => {
            block(test, seen);
            operand(condition, seen);
            block(body, seen);
        }
        Statement::Return(value) => value.iter_mut().for_each(|value| operand(value, seen)),
        Statement::Break | Statement::Continue | Statement::Panic => {}
    });
}

fn location(place: &mut Location, read: bool, seen: &mut dyn FnMut(Seen)) {
    match place {
        Location::Local(id) => seen(if read { Seen::Read(id) } else { Seen::Written(id) }),
        Location::Offset(base, _) => location(base, read, seen),
        Location::Element { base, index, .. } => {
            location(base, read, seen);
            operand(index, seen);
        }
        Location::Pointee(pointer) => operand(pointer, seen),
    }
}

fn operand(value: &mut Value, seen: &mut dyn FnMut(Seen)) {
    match &mut value.kind {
        ValueKind::Nothing | ValueKind::Literal(_) | ValueKind::Word(_) => {}
        ValueKind::Data(blob) => seen(Seen::Data(blob)),
        ValueKind::Read(place) | ValueKind::Address(place) => location(place, true, seen),
        ValueKind::Op { arguments, .. } => arguments.iter_mut().for_each(|argument| operand(argument, seen)),
        ValueKind::Same(left, right) | ValueKind::Differ(left, right) => {
            operand(left, seen);
            operand(right, seen);
        }
        ValueKind::Not(inner) | ValueKind::Resized(inner) => operand(inner, seen),
    }
}

fn root(place: &Location) -> Option<LocalId> {
    match place {
        Location::Local(id) => Some(*id),
        Location::Offset(base, _) | Location::Element { base, .. } => root(base),
        Location::Pointee(_) => None,
    }
}

fn diverges(statement: &Statement) -> bool {
    match statement {
        Statement::Return(_) | Statement::Break | Statement::Continue | Statement::Panic => true,
        Statement::If { then, otherwise, .. } => then.last().is_some_and(diverges) && otherwise.last().is_some_and(diverges),
        Statement::Switch { arms, otherwise, .. } => arms.iter().all(|(_, arm)| arm.last().is_some_and(diverges)) && otherwise.last().is_some_and(diverges),
        _ => false,
    }
}

fn tidy(function: &mut Function, hollow: &[bool]) {
    let passed: Vec<LocalId> = function.receiver.iter().chain(&function.parameters).copied().collect();
    let count = function.locals.len();
    let Body::Statements(body) = &mut function.body else { return };
    loop {
        let mut read = vec![false; count];
        passed.iter().for_each(|id| read[id.0 as usize] = true);
        block(body, &mut |seen| {
            if let Seen::Read(id) = seen {
                read[id.0 as usize] = true;
            }
        });
        let mut pruner = Pruner { read: &read, hollow, changed: false };
        *body = pruner.block(std::mem::take(body));
        if !pruner.changed {
            break;
        }
    }
    if matches!(body.last(), Some(Statement::Return(None))) {
        body.pop();
    }
    let mut mentioned = vec![false; count];
    passed.iter().for_each(|id| mentioned[id.0 as usize] = true);
    block(body, &mut |seen| {
        if let Seen::Read(id) | Seen::Written(id) = seen {
            mentioned[id.0 as usize] = true;
        }
    });
    let renamed = numbering(&mentioned);
    let rename = |id: &mut LocalId| *id = LocalId(renamed[id.0 as usize]);
    block(body, &mut |seen| {
        if let Seen::Read(id) | Seen::Written(id) = seen {
            rename(id);
        }
    });
    function.receiver.iter_mut().chain(&mut function.parameters).for_each(rename);
    let mut index = 0;
    function.locals.retain(|_| {
        index += 1;
        mentioned[index - 1]
    });
}

struct Pruner<'a> {
    read: &'a [bool],
    hollow: &'a [bool],
    changed: bool,
}

impl Pruner<'_> {
    fn unread(&self, place: &Location) -> bool {
        root(place).is_some_and(|id| !self.read[id.0 as usize])
    }

    fn block(&mut self, statements: Vec<Statement>) -> Vec<Statement> {
        let total = statements.len();
        let mut kept = Vec::new();
        for (index, statement) in statements.into_iter().enumerate() {
            self.statement(statement, &mut kept);
            if kept.last().is_some_and(diverges) {
                self.changed |= index + 1 < total;
                break;
            }
        }
        kept
    }

    fn drop(&mut self) {
        self.changed = true;
    }

    fn statement(&mut self, statement: Statement, kept: &mut Vec<Statement>) {
        match statement {
            Statement::Assign { place, value } if value.layout.size == 0 || self.unread(&place) => self.drop(),
            Statement::Call { callee, .. } if self.hollow[callee.0 as usize] => self.drop(),
            Statement::Call { callee, receiver, mut arguments, result, returns } => {
                let unread = result.as_ref().is_some_and(|place| self.unread(place));
                let empty = |argument: &&mut Value| argument.layout.size == 0 && !matches!(argument.kind, ValueKind::Nothing);
                let emptied = arguments.iter_mut().filter(empty).map(|argument| *argument = Value::nothing()).count();
                self.changed |= unread || emptied > 0;
                kept.push(Statement::Call { callee, receiver, arguments, result: result.filter(|_| !unread), returns });
            }
            Statement::Swap { layout, .. } if layout.size == 0 => self.drop(),
            Statement::If { condition, then, otherwise } => {
                let (then, otherwise) = (self.block(then), self.block(otherwise));
                match known(&condition) {
                    Some(taken) => {
                        self.drop();
                        kept.extend(if taken { then } else { otherwise });
                    }
                    None if then.is_empty() && otherwise.is_empty() => self.drop(),
                    None => kept.push(Statement::If { condition, then, otherwise }),
                }
            }
            Statement::Switch { on, arms, otherwise } => {
                let otherwise = self.block(otherwise);
                let total = arms.len();
                let arms: Vec<(i64, Vec<Statement>)> = arms.into_iter().map(|(number, arm)| (number, self.block(arm))).filter(|(_, arm)| !(arm.is_empty() && otherwise.is_empty())).collect();
                self.changed |= arms.len() < total;
                match constant(&on) {
                    Some(chosen) => {
                        self.drop();
                        kept.extend(arms.into_iter().find(|(number, _)| *number as u64 == chosen).map_or(otherwise, |(_, arm)| arm));
                    }
                    None if arms.is_empty() => {
                        self.drop();
                        kept.extend(otherwise);
                    }
                    None => kept.push(Statement::Switch { on, arms, otherwise }),
                }
            }
            Statement::Loop { test, condition, body } => {
                let (test, body) = (self.block(test), self.block(body));
                match known(&condition) {
                    Some(false) => {
                        self.drop();
                        kept.extend(test);
                    }
                    _ => kept.push(Statement::Loop { test, condition, body }),
                }
            }
            Statement::Return(Some(value)) if value.layout.size == 0 => {
                self.drop();
                kept.push(Statement::Return(None));
            }
            other => kept.push(other),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codegen::core::Local;
    use crate::codegen::layout::Layout;

    const WORD: Layout = Layout::new(8, 8);

    fn local(id: u32) -> Location {
        Location::Local(LocalId(id))
    }

    fn number(word: i64) -> Value {
        Value { kind: ValueKind::Word(word), layout: WORD }
    }

    fn call(callee: u32, result: Option<Location>) -> Statement {
        Statement::Call { callee: FnRef(callee), receiver: None, arguments: Vec::new(), result, returns: WORD }
    }

    fn function(locals: usize, body: Vec<Statement>) -> Function {
        Function { locals: vec![Local { name: String::new(), layout: WORD }; locals], receiver: None, parameters: Vec::new(), result: WORD, body: Body::Statements(body) }
    }

    fn returns(word: i64) -> Function {
        function(0, vec![Statement::Return(Some(number(word)))])
    }

    fn statements(function: &Function) -> &[Statement] {
        match &function.body {
            Body::Statements(statements) => statements,
            _ => &[],
        }
    }

    #[test]
    fn a_branch_never_taken_goes_and_so_does_what_only_it_called() {
        let main = function(1, vec![Statement::If { condition: number(0), then: vec![call(1, Some(local(0)))], otherwise: vec![call(2, Some(local(0)))] }, Statement::Return(Some(local(0).read(WORD)))]);
        let pruned = prune(vec![main, returns(1), returns(2)], FnRef(0), Vec::new());
        assert_eq!(pruned.kept, vec![0, 2]);
        assert!(matches!(statements(&pruned.functions[0]), [Statement::Call { callee: FnRef(1), .. }, Statement::Return(Some(_))]));
    }

    #[test]
    fn a_store_nobody_reads_goes_and_its_local_with_it() {
        let main = function(2, vec![Statement::Assign { place: local(0), value: number(7) }, Statement::Assign { place: local(1), value: local(0).read(WORD) }, Statement::Return(Some(number(3)))]);
        let pruned = prune(vec![main], FnRef(0), Vec::new());
        assert!(pruned.functions[0].locals.is_empty());
        assert!(matches!(statements(&pruned.functions[0]), [Statement::Return(Some(_))]));
    }

    #[test]
    fn a_call_is_kept_for_its_effects_when_its_result_is_unread() {
        let main = function(1, vec![call(1, Some(local(0))), Statement::Return(Some(number(3)))]);
        let pruned = prune(vec![main, returns(1)], FnRef(0), Vec::new());
        assert!(matches!(statements(&pruned.functions[0]), [Statement::Call { result: None, .. }, Statement::Return(Some(_))]));
    }

    #[test]
    fn a_call_to_a_function_that_does_nothing_goes() {
        let nothing = Function { result: Layout::new(0, 1), ..function(0, vec![Statement::Return(None)]) };
        let main = function(0, vec![call(1, None), Statement::Return(Some(number(3)))]);
        let pruned = prune(vec![main, nothing], FnRef(0), Vec::new());
        assert_eq!(pruned.kept, vec![0]);
        assert!(matches!(statements(&pruned.functions[0]), [Statement::Return(Some(_))]));
    }

    #[test]
    fn code_after_a_return_goes_and_unused_data_with_it() {
        let text = Value { kind: ValueKind::Data(DataRef(0)), layout: WORD };
        let main = function(1, vec![Statement::Return(Some(number(3))), Statement::Assign { place: Location::pointee(local(0).read(WORD)), value: text }]);
        let pruned = prune(vec![main], FnRef(0), vec![b"unused".to_vec()]);
        assert!(pruned.data.is_empty());
        assert!(matches!(statements(&pruned.functions[0]), [Statement::Return(Some(_))]));
    }

    #[test]
    fn a_switch_on_a_known_number_keeps_only_that_arm() {
        let switch = Statement::Switch { on: number(1), arms: vec![(0, vec![call(1, None)]), (1, vec![call(2, None)])], otherwise: vec![call(3, None)] };
        let pruned = prune(vec![function(0, vec![switch, Statement::Return(Some(number(3)))]), returns(1), returns(2), returns(3)], FnRef(0), Vec::new());
        assert_eq!(pruned.kept, vec![0, 2]);
    }

    #[test]
    fn a_loop_that_never_runs_keeps_only_its_test() {
        let main = function(1, vec![Statement::Loop { test: vec![call(1, Some(local(0)))], condition: number(0), body: vec![call(2, None)] }, Statement::Return(Some(number(3)))]);
        let pruned = prune(vec![main, returns(1), returns(2)], FnRef(0), Vec::new());
        assert_eq!(pruned.kept, vec![0, 1]);
    }
}

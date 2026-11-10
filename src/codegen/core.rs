use super::layout::Layout;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FnRef(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DataRef(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OpRef(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalId(pub u32);

#[derive(Debug, Clone)]
pub struct Local {
    pub name: String,
    pub layout: Layout,
}

#[derive(Debug, Clone)]
pub enum Location {
    Local(LocalId),
    Offset(Box<Location>, u32),
    Element { base: Box<Location>, index: Box<Value>, stride: u32 },
    Pointee(Box<Value>),
}

#[derive(Debug, Clone)]
pub struct Value {
    pub kind: ValueKind,
    pub layout: Layout,
}

#[derive(Debug, Clone)]
pub enum ValueKind {
    Nothing,
    Literal(Vec<u8>),
    Word(i64),
    Data(DataRef),
    Read(Location),
    Address(Location),
    Op { op: OpRef, arguments: Vec<Value> },
    Same(Box<Value>, Box<Value>),
    Differ(Box<Value>, Box<Value>),
    Not(Box<Value>),
    Resized(Box<Value>),
}

#[derive(Debug, Clone)]
pub enum Statement {
    Assign { place: Location, value: Value },
    Call { callee: FnRef, receiver: Option<Value>, arguments: Vec<Value>, result: Option<Location>, returns: Layout },
    Swap { first: Location, second: Location, layout: Layout },
    Copy { to: Location, from: Location, count: Value, stride: u32 },
    If { condition: Value, then: Vec<Statement>, otherwise: Vec<Statement> },
    Switch { on: Value, arms: Vec<(i64, Vec<Statement>)>, otherwise: Vec<Statement> },
    Loop { test: Vec<Statement>, condition: Value, body: Vec<Statement> },
    Break,
    Continue,
    Return(Option<Value>),
    Panic,
}

#[derive(Debug, Clone)]
pub enum Body {
    Statements(Vec<Statement>),
    Op { op: OpRef, produces: bool },
}

#[derive(Debug, Clone)]
pub struct Function {
    pub locals: Vec<Local>,
    pub receiver: Option<LocalId>,
    pub parameters: Vec<LocalId>,
    pub result: Layout,
    pub body: Body,
}

impl Location {
    pub fn offset(self, by: u32) -> Location {
        match (by, self) {
            (0, place) => place,
            (by, Location::Offset(base, already)) => Location::Offset(base, already + by),
            (by, place) => Location::Offset(Box::new(place), by),
        }
    }

    pub fn pointee(pointer: Value) -> Location {
        Location::Pointee(Box::new(pointer))
    }

    pub fn read(self, layout: Layout) -> Value {
        Value { kind: ValueKind::Read(self), layout }
    }

    pub fn stable(&self) -> bool {
        match self {
            Location::Local(_) => true,
            Location::Offset(base, _) => base.stable(),
            Location::Pointee(pointer) => matches!(&pointer.kind, ValueKind::Read(place) if place.stable()),
            Location::Element { .. } => false,
        }
    }
}

impl Value {
    pub fn nothing() -> Value {
        Value { kind: ValueKind::Nothing, layout: Layout::new(0, 1) }
    }

    pub fn resized(self, layout: Layout) -> Value {
        if self.layout.size == layout.size { Value { layout, ..self } } else { Value { kind: ValueKind::Resized(Box::new(self)), layout } }
    }
}

impl Function {
    pub fn render(&self, name: &str) -> String {
        let passed = self.receiver.iter().chain(&self.parameters).map(|id| format!("{}: {}", self.named(*id), self.locals[id.0 as usize].layout.size)).collect::<Vec<_>>().join(", ");
        let kept = (0..self.locals.len() as u32).map(LocalId).filter(|id| self.receiver != Some(*id) && !self.parameters.contains(id)).map(|id| format!("    {}: {}\n", self.named(id), self.locals[id.0 as usize].layout.size)).collect::<String>();
        let body = match &self.body {
            Body::Statements(statements) => self.block(statements, 1),
            Body::Op { op, .. } => format!("    op{}\n", op.0),
        };
        format!("fn {name}({passed}) -> {}\n{kept}{body}", self.result.size)
    }

    fn named(&self, id: LocalId) -> String {
        match self.locals[id.0 as usize].name.as_str() {
            "" => format!("_{}", id.0),
            name => format!("{name}{}", id.0),
        }
    }

    fn block(&self, statements: &[Statement], depth: usize) -> String {
        statements.iter().map(|statement| self.statement(statement, depth)).collect()
    }

    fn statement(&self, statement: &Statement, depth: usize) -> String {
        let pad = "    ".repeat(depth);
        match statement {
            Statement::Assign { place, value } => format!("{pad}{} = {}\n", self.location(place), self.value(value)),
            Statement::Call { callee, receiver, arguments, result, .. } => {
                let passed = receiver.iter().chain(arguments).map(|value| self.value(value)).collect::<Vec<_>>().join(", ");
                let kept = result.as_ref().map_or(String::new(), |place| format!("{} = ", self.location(place)));
                format!("{pad}{kept}fn{}({passed})\n", callee.0)
            }
            Statement::Swap { first, second, layout } => format!("{pad}swap {} bytes of {} and {}\n", layout.size, self.location(first), self.location(second)),
            Statement::Copy { to, from, count, stride } => format!("{pad}copy {} * {stride} bytes from {} to {}\n", self.value(count), self.location(from), self.location(to)),
            Statement::If { condition, then, otherwise } if otherwise.is_empty() => format!("{pad}if {} {{\n{}{pad}}}\n", self.value(condition), self.block(then, depth + 1)),
            Statement::If { condition, then, otherwise } => format!("{pad}if {} {{\n{}{pad}}} else {{\n{}{pad}}}\n", self.value(condition), self.block(then, depth + 1), self.block(otherwise, depth + 1)),
            Statement::Switch { on, arms, otherwise } => {
                let arms = arms.iter().map(|(number, arm)| format!("{pad}    {number} {{\n{}{pad}    }}\n", self.block(arm, depth + 2))).collect::<String>();
                format!("{pad}switch {} {{\n{arms}{pad}    else {{\n{}{pad}    }}\n{pad}}}\n", self.value(on), self.block(otherwise, depth + 2))
            }
            Statement::Loop { test, condition, body } => format!("{pad}loop {{\n{}{pad}    break unless {}\n{}{pad}}}\n", self.block(test, depth + 1), self.value(condition), self.block(body, depth + 1)),
            Statement::Break => format!("{pad}break\n"),
            Statement::Continue => format!("{pad}continue\n"),
            Statement::Return(None) => format!("{pad}return\n"),
            Statement::Return(Some(value)) => format!("{pad}return {}\n", self.value(value)),
            Statement::Panic => format!("{pad}panic\n"),
        }
    }

    fn location(&self, place: &Location) -> String {
        match place {
            Location::Local(id) => self.named(*id),
            Location::Offset(base, by) => format!("{}+{by}", self.location(base)),
            Location::Element { base, index, stride } => format!("{}[{} * {stride}]", self.location(base), self.value(index)),
            Location::Pointee(pointer) => format!("*({})", self.value(pointer)),
        }
    }

    fn value(&self, value: &Value) -> String {
        match &value.kind {
            ValueKind::Nothing => "nothing".to_owned(),
            ValueKind::Literal(bytes) => format!("0x{}", bytes.iter().rev().map(|byte| format!("{byte:02x}")).collect::<String>()),
            ValueKind::Word(word) => word.to_string(),
            ValueKind::Data(blob) => format!("data{}", blob.0),
            ValueKind::Read(place) => format!("{}:{}", self.location(place), value.layout.size),
            ValueKind::Address(place) => format!("&{}", self.location(place)),
            ValueKind::Op { op, arguments } => format!("op{}({})", op.0, arguments.iter().map(|argument| self.value(argument)).collect::<Vec<_>>().join(", ")),
            ValueKind::Same(left, right) => format!("({} == {})", self.value(left), self.value(right)),
            ValueKind::Differ(left, right) => format!("({} != {})", self.value(left), self.value(right)),
            ValueKind::Not(inner) => format!("!{}", self.value(inner)),
            ValueKind::Resized(inner) => format!("({} as {})", self.value(inner), value.layout.size),
        }
    }
}

pub enum Seen<'a> {
    Read(&'a mut LocalId),
    Borrowed(&'a mut LocalId),
    Written(&'a mut LocalId),
    Callee(&'a mut FnRef),
    Data(&'a mut DataRef),
    Value(&'a mut Value),
}

#[derive(Clone, Copy)]
enum Use {
    Read,
    Borrowed,
    Written,
}

pub fn visit(statements: &mut [Statement], seen: &mut dyn FnMut(Seen)) {
    statements.iter_mut().for_each(|statement| match statement {
        Statement::Assign { place, value } => {
            location(place, Use::Written, seen);
            operand(value, seen);
        }
        Statement::Call { callee, receiver, arguments, result, .. } => {
            seen(Seen::Callee(callee));
            receiver.iter_mut().chain(arguments).for_each(|value| operand(value, seen));
            result.iter_mut().for_each(|place| location(place, Use::Written, seen));
        }
        Statement::Swap { first, second, .. } => {
            location(first, Use::Borrowed, seen);
            location(second, Use::Borrowed, seen);
        }
        Statement::Copy { to, from, count, .. } => {
            location(to, Use::Borrowed, seen);
            location(from, Use::Borrowed, seen);
            operand(count, seen);
        }
        Statement::If { condition, then, otherwise } => {
            operand(condition, seen);
            visit(then, seen);
            visit(otherwise, seen);
        }
        Statement::Switch { on, arms, otherwise } => {
            operand(on, seen);
            arms.iter_mut().for_each(|(_, arm)| visit(arm, seen));
            visit(otherwise, seen);
        }
        Statement::Loop { test, condition, body } => {
            visit(test, seen);
            operand(condition, seen);
            visit(body, seen);
        }
        Statement::Return(value) => value.iter_mut().for_each(|value| operand(value, seen)),
        Statement::Break | Statement::Continue | Statement::Panic => {}
    });
}

fn location(place: &mut Location, used: Use, seen: &mut dyn FnMut(Seen)) {
    match place {
        Location::Local(id) => seen(match used {
            Use::Read => Seen::Read(id),
            Use::Borrowed => Seen::Borrowed(id),
            Use::Written => Seen::Written(id),
        }),
        Location::Offset(base, _) => location(base, used, seen),
        Location::Element { base, index, .. } => {
            location(base, used, seen);
            operand(index, seen);
        }
        Location::Pointee(pointer) => operand(pointer, seen),
    }
}

fn operand(value: &mut Value, seen: &mut dyn FnMut(Seen)) {
    match &mut value.kind {
        ValueKind::Nothing | ValueKind::Literal(_) | ValueKind::Word(_) => {}
        ValueKind::Data(blob) => seen(Seen::Data(blob)),
        ValueKind::Read(place) => location(place, Use::Read, seen),
        ValueKind::Address(place) => location(place, Use::Borrowed, seen),
        ValueKind::Op { arguments, .. } => arguments.iter_mut().for_each(|argument| operand(argument, seen)),
        ValueKind::Same(left, right) | ValueKind::Differ(left, right) => {
            operand(left, seen);
            operand(right, seen);
        }
        ValueKind::Not(inner) | ValueKind::Resized(inner) => operand(inner, seen),
    }
    seen(Seen::Value(value));
}

impl Function {
    pub fn visit(&mut self, seen: &mut dyn FnMut(Seen)) {
        if let Body::Statements(statements) = &mut self.body {
            visit(statements, seen);
        }
    }
}

impl Value {
    pub fn known(&self) -> Option<Vec<u8>> {
        let sized = |mut bytes: Vec<u8>| {
            bytes.resize(self.layout.size as usize, 0);
            bytes
        };
        match &self.kind {
            ValueKind::Literal(bytes) => Some(bytes.clone()),
            ValueKind::Word(word) if self.layout.size <= 8 => Some(sized(word.to_le_bytes().to_vec())),
            ValueKind::Resized(inner) => inner.known().map(sized),
            _ => None,
        }
    }
}

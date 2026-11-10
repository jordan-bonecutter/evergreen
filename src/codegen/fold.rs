use std::rc::Rc;

use super::Generator;
use super::core::{Function, Location, Seen, Statement, Value, ValueKind};
use super::core::OpRef;
use super::prune::constant;
use crate::ideal::eval::Evaluator;
use crate::ideal::value::Value as Ideal;
use crate::model::types::Type;
use crate::syntax::ast::{BinaryOp, Expr, ExprKind};

pub type Precompute<'a> = &'a dyn Fn(OpRef, &[Vec<u8>]) -> Option<Vec<u8>>;

pub fn fold(functions: &mut [Function], precompute: Precompute) -> bool {
    functions.iter_mut().fold(false, |changed, function| settle(function, precompute) || changed)
}

fn settle(function: &mut Function, precompute: Precompute) -> bool {
    let mut rounds = 0;
    while round(function, precompute) {
        rounds += 1;
    }
    rounds > 0
}

fn round(function: &mut Function, precompute: Precompute) -> bool {
    let fixed = fixed(function);
    let mut changed = false;
    function.visit(&mut |seen| {
        if let Seen::Value(value) = seen {
            let found = simpler(value, &fixed, precompute);
            changed |= found.is_some();
            found.into_iter().for_each(|bytes| value.kind = ValueKind::Literal(bytes));
        }
    });
    changed
}

fn fixed(function: &mut Function) -> Vec<Option<Vec<u8>>> {
    let mut writes = vec![0; function.locals.len()];
    let mut borrowed = vec![false; function.locals.len()];
    function.receiver.iter().chain(&function.parameters).for_each(|id| writes[id.0 as usize] += 1);
    function.visit(&mut |seen| match seen {
        Seen::Written(id) => writes[id.0 as usize] += 1,
        Seen::Borrowed(id) => borrowed[id.0 as usize] = true,
        _ => {}
    });
    let mut assigned = vec![None; function.locals.len()];
    if let super::core::Body::Statements(statements) = &function.body {
        constants(statements, &mut assigned);
    }
    assigned.into_iter().enumerate().map(|(index, bytes)| bytes.filter(|_| writes[index] == 1 && !borrowed[index])).collect()
}

fn constants(statements: &[Statement], assigned: &mut [Option<Vec<u8>>]) {
    statements.iter().for_each(|statement| match statement {
        Statement::Assign { place: Location::Local(id), value } => assigned[id.0 as usize] = value.known(),
        Statement::If { then, otherwise, .. } => {
            constants(then, assigned);
            constants(otherwise, assigned);
        }
        Statement::Switch { arms, otherwise, .. } => {
            arms.iter().for_each(|(_, arm)| constants(arm, assigned));
            constants(otherwise, assigned);
        }
        Statement::Loop { test, body, .. } => {
            constants(test, assigned);
            constants(body, assigned);
        }
        _ => {}
    });
}

fn simpler(value: &Value, fixed: &[Option<Vec<u8>>], precompute: Precompute) -> Option<Vec<u8>> {
    let size = value.layout.size as usize;
    let sized = |mut bytes: Vec<u8>| {
        bytes.resize(size, 0);
        bytes
    };
    match &value.kind {
        _ if size == 0 => None,
        ValueKind::Read(Location::Local(id)) => fixed[id.0 as usize].as_ref().filter(|bytes| bytes.len() >= size).map(|bytes| bytes[..size].to_vec()),
        ValueKind::Op { op, arguments } => arguments.iter().map(Value::known).collect::<Option<Vec<_>>>().and_then(|operands| precompute(*op, &operands)).map(sized),
        ValueKind::Same(..) | ValueKind::Differ(..) | ValueKind::Not(_) => constant(value).map(|number| sized(number.to_le_bytes().to_vec())),
        _ => None,
    }
}

pub fn precompute(generator: &Generator, op: OpRef, operands: &[Vec<u8>]) -> Option<Vec<u8>> {
    let instance = &generator.ops[op.0 as usize];
    let program = generator.program;
    let decl = program.fn_decl(instance.id);
    if !decl.requires.is_empty() || decl.params.len() != operands.len() {
        return None;
    }
    let named = |ty: &Type| match ty {
        Type::Param(id) => decl.generics.iter().find(|generic| generic.id == *id).and_then(|generic| instance.types.iter().find(|(name, _)| *name == generic.name)).map(|(_, bound)| bound.clone()),
        other => Some(program.type_name(other)),
    };
    let evaluator = &generator.evaluator;
    let read = |ty: &str, bytes: &[u8]| match evaluator.world.literal_kind(ty)? {
        "Rational" => Some(Ideal::Actual { ty: ty.to_owned(), bytes: Rc::new(bytes.to_vec()) }),
        kind => evaluator.ideal(ty, bytes, kind, decl.span).ok(),
    };
    let locals = decl.params.iter().zip(operands).map(|(param, bytes)| Some((param.name.clone(), read(&named(&param.ty)?, bytes)?))).collect::<Option<Vec<_>>>()?;
    let returned = named(&decl.ret)?;
    let defined = decl.ensures.iter().flat_map(clauses).find_map(|clause| meaning(evaluator, clause, &locals, &instance.types))?;
    match defined {
        Ideal::Actual { ty, bytes } => (ty == returned).then(|| (*bytes).clone()),
        value => evaluator.literal(&returned, &value, decl.span).ok(),
    }
}

fn clauses(expr: &Expr) -> Vec<&Expr> {
    match &expr.kind {
        ExprKind::Binary(BinaryOp::And, left, right) => [clauses(left), clauses(right)].concat(),
        _ => vec![expr],
    }
}

fn meaning<'w>(evaluator: &Evaluator<'w>, clause: &'w Expr, locals: &[(String, Ideal)], types: &[(String, String)]) -> Option<Ideal> {
    let compute = |expr: &'w Expr| evaluator.compute(expr, locals.to_vec(), types.to_vec()).ok();
    let result = |expr: &Expr| matches!(&expr.kind, ExprKind::Path(path) if path.segments.len() == 1 && path.segments[0].name.name == "result");
    match &clause.kind {
        ExprKind::Binary(BinaryOp::Implies, condition, defined) => match compute(condition)? {
            Ideal::Boolean(true) => meaning(evaluator, defined, locals, types),
            _ => None,
        },
        ExprKind::Binary(BinaryOp::Eq | BinaryOp::Iff, defined, value) if result(defined) => compute(value),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codegen::core::{Body, Local, LocalId};
    use crate::codegen::layout::Layout;

    const WORD: Layout = Layout::new(8, 8);

    fn number(word: i64) -> Value {
        Value { kind: ValueKind::Word(word), layout: WORD }
    }

    fn sum(_: OpRef, operands: &[Vec<u8>]) -> Option<Vec<u8>> {
        let read = |bytes: &Vec<u8>| u64::from_le_bytes(bytes.as_slice().try_into().expect("a word"));
        Some(operands.iter().map(read).sum::<u64>().to_le_bytes().to_vec())
    }

    fn function(locals: usize, body: Vec<Statement>) -> Function {
        Function { locals: vec![Local { name: String::new(), layout: WORD }; locals], receiver: None, parameters: Vec::new(), result: WORD, body: Body::Statements(body) }
    }

    fn returned(function: &Function) -> Option<Vec<u8>> {
        match &function.body {
            Body::Statements(statements) => statements.iter().find_map(|statement| match statement {
                Statement::Return(Some(value)) => value.known(),
                _ => None,
            }),
            _ => None,
        }
    }

    #[test]
    fn a_number_flows_through_locals_written_once_and_ops_on_it_are_computed() {
        let local = |id: u32| Location::Local(LocalId(id));
        let added = Value { kind: ValueKind::Op { op: OpRef(0), arguments: vec![local(0).read(WORD), number(2)] }, layout: WORD };
        let body = vec![Statement::Assign { place: local(0), value: number(4) }, Statement::Assign { place: local(1), value: added }, Statement::Return(Some(local(1).read(WORD)))];
        let mut functions = vec![function(2, body)];
        assert!(fold(&mut functions, &sum));
        assert_eq!(returned(&functions[0]), Some(6u64.to_le_bytes().to_vec()));
    }

    #[test]
    fn a_local_written_twice_or_borrowed_keeps_its_reads() {
        let local = |id: u32| Location::Local(LocalId(id));
        let borrowed = Value { kind: ValueKind::Address(local(1)), layout: WORD };
        let body = vec![
            Statement::Assign { place: local(0), value: number(4) },
            Statement::Assign { place: local(0), value: number(5) },
            Statement::Assign { place: local(1), value: number(6) },
            Statement::Assign { place: local(2), value: borrowed },
            Statement::Return(Some(Value { kind: ValueKind::Op { op: OpRef(0), arguments: vec![local(0).read(WORD), local(1).read(WORD)] }, layout: WORD })),
        ];
        let mut functions = vec![function(3, body)];
        assert!(!fold(&mut functions, &sum));
        assert_eq!(returned(&functions[0]), None);
    }
}

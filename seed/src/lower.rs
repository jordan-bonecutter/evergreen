use std::collections::HashMap;
use std::rc::Rc;

use crate::ast::{Arg, Binary, Block, Expr, ExprKind, FnBody, FnDecl, Piece, Stmt, StmtKind, Unary};
use crate::eval::{Eval, FnId, Kind, ScopeId, TypeId, Value, bytes_of};
use crate::fault::{Fault, Res, Span, fail};
use crate::ir::{Function, Inst, Place, Program, Slot, call_layout};

#[derive(Clone, Copy)]
enum Loc {
    Frame(Place),
    Indirect(Place, u32),
}

#[derive(Clone, Copy)]
struct Operand {
    ty: TypeId,
    loc: Loc,
    fresh: bool,
}

struct Lowering<'a> {
    eval: &'a mut Eval,
    indexes: HashMap<FnId, u32>,
    queue: Vec<FnId>,
    data: Vec<Rc<Vec<u8>>>,
    data_ids: HashMap<Rc<Vec<u8>>, u32>,
    prelude: ScopeId,
}

struct Cx<'a, 'b> {
    low: &'a mut Lowering<'b>,
    scope: ScopeId,
    slots: Vec<Slot>,
    insts: Vec<Inst>,
    locals: Vec<(String, Operand)>,
    labels: u32,
    loops: Vec<(u32, u32, bool)>,
    result: TypeId,
}

pub fn lower(eval: &mut Eval, main: FnId) -> Res<Program> {
    let prelude = eval.prelude(Span { file: 0, at: 0 })?;
    let mut low = Lowering { eval, indexes: HashMap::from([(main, 0)]), queue: vec![main], data: Vec::new(), data_ids: HashMap::new(), prelude };
    let mut functions = Vec::new();
    while functions.len() < low.queue.len() {
        let id = low.queue[functions.len()];
        functions.push(low.function(id)?);
    }
    Ok(Program { functions, data: low.data })
}

fn method_name(operator: Binary) -> &'static str {
    match operator {
        Binary::Add => "add",
        Binary::Sub => "sub",
        Binary::Mul => "mul",
        Binary::Div => "div",
        Binary::Rem => "rem",
        Binary::Eq => "eq",
        Binary::Ne => "ne",
        Binary::Lt => "lt",
        Binary::Le => "le",
        Binary::Gt => "gt",
        Binary::Ge => "ge",
        Binary::BitAnd => "and",
        Binary::BitOr => "or",
        Binary::BitXor => "xor",
        Binary::Shl => "shl",
        Binary::Shr => "shr",
        Binary::Concat | Binary::And | Binary::Or | Binary::Implies | Binary::Iff => "",
    }
}

impl Lowering<'_> {
    fn function(&mut self, id: FnId) -> Res<Function> {
        let decl = self.eval.fns[id as usize].decl.clone();
        let scope = self.eval.fns[id as usize].scope;
        let signature = self.eval.signature(id)?;
        let FnBody::Block(body) = &decl.body else { return fail(decl.span, "a machine operation cannot be called this way") };
        let mut sizes = Vec::new();
        for param in &signature.params {
            sizes.push(self.eval.layout(*param, decl.span)?);
        }
        let result_size = self.eval.layout(signature.result, decl.span)?.0;
        let (offsets, _) = call_layout(result_size, sizes.iter().map(|(size, _)| *size));
        let mut cx = Cx { low: self, scope, slots: Vec::new(), insts: Vec::new(), locals: Vec::new(), labels: 0, loops: Vec::new(), result: signature.result };
        for (index, (name, _)) in decl.params.iter().enumerate() {
            cx.slots.push(Slot { size: sizes[index].0, alignment: sizes[index].1, incoming: Some(offsets[index]) });
            let place = Place { slot: index as u32, offset: 0 };
            cx.locals.push((name.clone(), Operand { ty: signature.params[index], loc: Loc::Frame(place), fresh: false }));
        }
        let value = cx.block(body, Some(signature.result))?;
        if !cx.is_never(value.ty) {
            cx.fits(value.ty, signature.result, decl.span)?;
            let place = cx.frame(value, decl.span)?;
            cx.insts.push(Inst::Return((place, result_size)));
        }
        Ok(Function { slots: cx.slots, insts: cx.insts })
    }

    fn request(&mut self, id: FnId) -> u32 {
        let next = self.queue.len() as u32;
        *self.indexes.entry(id).or_insert_with(|| {
            self.queue.push(id);
            next
        })
    }

    fn well_known(&mut self, name: &str, span: Span) -> Res<TypeId> {
        let value = self.eval.member(self.prelude, name, span)?.ok_or_else(|| Fault::new(span, format!("the prelude has no `{name}`")))?;
        self.eval.as_type(&value, span)
    }
}

impl Cx<'_, '_> {
    fn eval(&mut self) -> &mut Eval {
        self.low.eval
    }

    fn size(&mut self, ty: TypeId, span: Span) -> Res<u32> {
        Ok(self.eval().layout(ty, span)?.0)
    }

    fn slot(&mut self, size: u32, alignment: u32) -> Place {
        self.slots.push(Slot { size, alignment, incoming: None });
        Place { slot: self.slots.len() as u32 - 1, offset: 0 }
    }

    fn temp(&mut self, ty: TypeId, span: Span) -> Res<Operand> {
        let (size, alignment) = self.eval().layout(ty, span)?;
        Ok(Operand { ty, loc: Loc::Frame(self.slot(size, alignment)), fresh: true })
    }

    fn unit(&mut self, span: Span) -> Res<Operand> {
        let unit = self.eval().unit();
        self.temp(unit, span)
    }

    fn never(&mut self, span: Span) -> Res<Operand> {
        let never = self.eval().intern(Kind::Never);
        self.temp(never, span)
    }

    fn is_never(&self, ty: TypeId) -> bool {
        *self.low.eval.kind(ty) == Kind::Never
    }

    fn pointee(&self, ty: TypeId) -> Option<TypeId> {
        match self.low.eval.kind(ty) {
            Kind::Ref(_, to) | Kind::Owned(to) => Some(*to),
            _ => None,
        }
    }

    fn holds(&self, place: TypeId, want: TypeId) -> bool {
        match (self.low.eval.kind(place), self.low.eval.kind(want)) {
            (Kind::Union(members), _) => members.contains(&want),
            (Kind::ArrayHead(place), Kind::ArrayHead(want)) => self.holds(*place, *want),
            _ => false,
        }
    }

    fn rooms(&self, found: TypeId, want: TypeId) -> bool {
        match (self.low.eval.kind(found), self.low.eval.kind(want)) {
            (Kind::ArrayHead(items), Kind::ArrayHead(room)) => match self.low.eval.kind(*room) {
                Kind::Union(members) => members.contains(items),
                _ => false,
            },
            _ => false,
        }
    }

    fn fits(&mut self, found: TypeId, want: TypeId, span: Span) -> Res<()> {
        let relaxed = match (self.low.eval.kind(found), self.low.eval.kind(want)) {
            (Kind::Never, _) => true,
            (Kind::Ref(_, found), Kind::Ref(_, want)) => found == want || self.rooms(*found, *want),
            (_, Kind::Union(members)) => members.contains(&found),
            _ => false,
        };
        if found == want || relaxed {
            return Ok(());
        }
        fail(span, format!("expected `{}`, found `{}`", self.low.eval.show(want), self.low.eval.show(found)))
    }

    fn frame(&mut self, operand: Operand, span: Span) -> Res<Place> {
        match operand.loc {
            Loc::Frame(place) => Ok(place),
            Loc::Indirect(pointer, offset) => {
                let (size, alignment) = self.eval().layout(operand.ty, span)?;
                let to = self.slot(size, alignment);
                self.insts.push(Inst::Load { to, pointer, offset, size });
                Ok(to)
            }
        }
    }

    fn store(&mut self, target: Loc, value: Operand, span: Span) -> Res<()> {
        let size = self.size(value.ty, span)?;
        if size == 0 {
            return Ok(());
        }
        match (target, value.loc) {
            (Loc::Frame(to), Loc::Frame(from)) => self.insts.push(Inst::Copy { to, from, size }),
            (Loc::Frame(to), Loc::Indirect(pointer, offset)) => self.insts.push(Inst::Load { to, pointer, offset, size }),
            (Loc::Indirect(pointer, offset), _) => {
                let from = self.frame(value, span)?;
                self.insts.push(Inst::Store { pointer, offset, from, size });
            }
        }
        Ok(())
    }

    fn address(&mut self, operand: Operand) -> Place {
        match operand.loc {
            Loc::Indirect(pointer, 0) => pointer,
            Loc::Indirect(pointer, by) => {
                let to = self.slot(8, 8);
                self.insts.push(Inst::Offset { to, pointer, by });
                to
            }
            Loc::Frame(of) => {
                let to = self.slot(8, 8);
                self.insts.push(Inst::Address { to, of });
                to
            }
        }
    }

    fn deref(&mut self, operand: Operand, span: Span) -> Res<Operand> {
        let Some(ty) = self.pointee(operand.ty) else { return fail(span, format!("`{}` cannot be dereferenced", self.low.eval.show(operand.ty))) };
        let pointer = self.frame(operand, span)?;
        Ok(Operand { ty, loc: Loc::Indirect(pointer, 0), fresh: false })
    }

    fn local(&self, name: &str) -> Option<Operand> {
        self.locals.iter().rev().find(|(local, _)| local == name).map(|(_, operand)| *operand)
    }

    fn mentions_local(&self, expr: &Expr) -> bool {
        let any = |arguments: &[Arg]| arguments.iter().any(|argument| self.mentions_local(&argument.value));
        match &expr.kind {
            ExprKind::Name(name) => self.local(name).is_some(),
            ExprKind::Int(_) | ExprKind::Str(_) | ExprKind::Bool(_) | ExprKind::Unit | ExprKind::Struct(_) | ExprKind::MakeType(..) | ExprKind::Fn(_) | ExprKind::Forall => false,
            ExprKind::Path(base, _) | ExprKind::Field(base, _) | ExprKind::Unary(_, base) | ExprKind::Ref(_, base) => self.mentions_local(base),
            ExprKind::Call(callee, arguments) => matches!(&callee.kind, ExprKind::Name(name) if name == "forge") || self.mentions_local(callee) || any(arguments),
            ExprKind::Index(left, right) | ExprKind::Slice(left, right) | ExprKind::Binary(_, left, right) | ExprKind::As(left, right) | ExprKind::Repeat(left, right) => self.mentions_local(left) || self.mentions_local(right),
            ExprKind::Literal(ty, fields) => self.mentions_local(ty) || fields.iter().any(|(_, value)| self.mentions_local(value)),
            ExprKind::List(items) => items.iter().any(|item| self.mentions_local(item)),
            ExprKind::If(..) | ExprKind::Block(_) | ExprKind::Try(_) => true,
            ExprKind::Format(pieces) => pieces.iter().any(|piece| matches!(piece, Piece::Hole(hole) if self.mentions_local(hole))),
        }
    }

    fn ideal(&mut self, expr: &Expr) -> Res<Option<Value>> {
        if self.mentions_local(expr) {
            return Ok(None);
        }
        let scope = self.scope;
        match self.eval().eval(expr, scope) {
            Ok(value) => Ok(Some(value)),
            Err(fault) if fault.actual => {
                self.eval().settle();
                Ok(None)
            }
            Err(fault) => Err(fault),
        }
    }

    fn member_fn(&mut self, ty: TypeId, name: &str, span: Span) -> Res<Option<FnId>> {
        Ok(match self.eval().type_member(ty, name, span)? {
            Some(Value::Fn(id)) => Some(id),
            _ => None,
        })
    }

    fn materialize(&mut self, value: Value, expected: Option<TypeId>, span: Span) -> Res<Operand> {
        if value == Value::Unit {
            return self.unit(span);
        }
        if let Value::Type(ty) = value
            && matches!(self.low.eval.kind(ty), Kind::Shape(_))
        {
            return self.temp(ty, span);
        }
        if let Value::Fn(function) = value {
            let item = self.eval().intern(Kind::Item(function));
            return self.temp(item, span);
        }
        if let (Value::List(_), None) = (&value, expected) {
            let text = self.low.well_known("str", span)?;
            return self.string(&value, text, span);
        }
        if let (Value::List(_), Some(ty)) = (&value, expected) {
            if self.member_fn(ty, "from_string", span)?.is_some() {
                return self.string(&value, ty, span);
            }
        }
        let ty = match (expected, &value) {
            (Some(ty), _) => ty,
            (None, Value::Bool(_)) => self.low.well_known("bool", span)?,
            (None, Value::Struct(ty, _)) => *ty,
            (None, Value::Int(_)) => return fail(span, "this number needs a type, as in `let x: u64 = 1;`"),
            (None, _) => return fail(span, format!("`{}` exists only at compile time", self.low.eval.show_value(&value))),
        };
        let bytes = self.eval().encode(&value, ty, span)?;
        let to = self.temp(ty, span)?;
        let Loc::Frame(place) = to.loc else { unreachable!() };
        if !bytes.is_empty() {
            self.insts.push(Inst::Literal { to: place, bytes: Rc::new(bytes) });
        }
        Ok(to)
    }

    fn string(&mut self, value: &Value, ty: TypeId, span: Span) -> Res<Operand> {
        let Some(convert) = self.member_fn(ty, "from_string", span)? else { return fail(span, format!("`{}` cannot be written as a string", self.low.eval.show(ty))) };
        let bytes = Rc::new(bytes_of(value, span)?);
        let length = bytes.len() as i128;
        let next = self.low.data.len() as u32;
        let data = *self.low.data_ids.entry(bytes.clone()).or_insert(next);
        if data == next {
            self.low.data.push(bytes);
        }
        let signature = self.eval().signature(convert)?;
        let [pointer_type, length_type] = signature.params[..] else { return fail(span, "`from_string` takes a pointer and a length") };
        let pointer = self.temp(pointer_type, span)?;
        let Loc::Frame(to) = pointer.loc else { unreachable!() };
        self.insts.push(Inst::DataAddress { to, data });
        let length = self.materialize(Value::Int(length), Some(length_type), span)?;
        self.call(convert, vec![pointer, length], span)
    }

    fn call(&mut self, function: FnId, arguments: Vec<Operand>, span: Span) -> Res<Operand> {
        let signature = self.eval().signature(function)?;
        let name = self.low.eval.fns[function as usize].decl.name.clone();
        if signature.params.len() != arguments.len() {
            return fail(span, format!("`{name}` takes {} arguments, found {}", signature.params.len(), arguments.len()));
        }
        let mut places = Vec::new();
        for (argument, want) in arguments.iter().zip(&signature.params) {
            self.fits(argument.ty, *want, span)?;
            let size = self.size(*want, span)?;
            places.push((self.frame(*argument, span)?, size));
        }
        let result = self.temp(signature.result, span)?;
        let Loc::Frame(place) = result.loc else { unreachable!() };
        let result_size = self.size(signature.result, span)?;
        match self.eval().op_of(function)? {
            Some(op) => self.insts.push(Inst::Op { op, arguments: places, result: (place, result_size) }),
            None if self.low.eval.fns[function as usize].decl.ideal => return fail(span, format!("`{name}` is ideal, so its arguments must be known at compile time")),
            None => {
                let function = self.low.request(function);
                self.insts.push(Inst::Call { function, arguments: places, result: (place, result_size) });
            }
        }
        Ok(result)
    }

    fn find_method(&mut self, mut ty: TypeId, name: &str, span: Span) -> Res<FnId> {
        let start = ty;
        loop {
            if let Some(method) = self.member_fn(ty, name, span)? {
                return Ok(method);
            }
            match self.pointee(ty) {
                Some(inner) => ty = inner,
                None => return fail(span, format!("`{}` has no method `{name}`", self.low.eval.show(start))),
            }
        }
    }

    fn receiver(&mut self, operand: Operand, want: TypeId, span: Span) -> Res<Operand> {
        let target = self.pointee(want);
        let mut current = operand;
        loop {
            if target == Some(current.ty) {
                let pointer = self.address(current);
                return Ok(Operand { ty: want, loc: Loc::Frame(pointer), fresh: false });
            }
            if target.is_none() && current.ty == want {
                return Ok(current);
            }
            if self.pointee(current.ty).is_none() {
                return fail(span, format!("this method takes `{}`, found `{}`", self.low.eval.show(want), self.low.eval.show(operand.ty)));
            }
            current = self.deref(current, span)?;
        }
    }

    fn method(&mut self, receiver: Operand, name: &str, known: &[Arg], given: &[Arg], span: Span) -> Res<Operand> {
        let mut held = receiver;
        while let Kind::Ref(..) = self.low.eval.kind(held.ty) {
            held = self.deref(held, span)?;
        }
        if name.ends_with(".is") && matches!(self.low.eval.kind(held.ty), Kind::Union(_)) {
            let word = self.low.well_known("usize", span)?;
            let zero = self.materialize(Value::Int(0), Some(word), span)?;
            return self.operate(Binary::Eq, Operand { ty: word, ..held }, zero, span);
        }
        if name == "clone" && known.is_empty() && given.is_empty() {
            let copied = if self.pointee(receiver.ty).is_some() { self.deref(receiver, span)? } else { receiver };
            if self.pointee(copied.ty).is_some() || self.member_fn(copied.ty, name, span)?.is_none() {
                let made = self.temp(copied.ty, span)?;
                self.store(made.loc, copied, span)?;
                return Ok(made);
            }
        }
        let mut method = self.find_method(receiver.ty, name, span)?;
        if given.is_empty() && self.told(method, known.len() + 1) {
            return self.infer(method, Some(receiver), known, span);
        }
        let mut arguments = given;
        if self.low.eval.fns[method as usize].decl.ideal {
            let scope = self.scope;
            let values = known.iter().map(|argument| self.eval().eval(&argument.value, scope)).collect::<Res<Vec<_>>>()?;
            let Value::Fn(made) = self.eval().call(method, values, span)? else { return fail(span, format!("`{name}` is ideal, so it must return the function to call")) };
            method = made;
        } else {
            arguments = known;
        }
        let signature = self.eval().signature(method)?;
        if signature.params.len() != arguments.len() + 1 {
            return fail(span, format!("`{name}` takes {} arguments, found {}", signature.params.len().saturating_sub(1), arguments.len()));
        }
        let mut operands = vec![self.receiver(receiver, signature.params[0], span)?];
        for (argument, want) in arguments.iter().zip(&signature.params[1..]) {
            operands.push(self.expr(&argument.value, Some(*want))?);
        }
        self.call(method, operands, span)
    }

    fn told(&self, template: FnId, count: usize) -> bool {
        let decl = &self.low.eval.fns[template as usize].decl;
        decl.generic && matches!(&decl.body, FnBody::Block(Block { tail: Some(made), .. }) if matches!(&made.kind, ExprKind::Fn(inner) if inner.params.len() == count))
    }

    fn infer(&mut self, template: FnId, receiver: Option<Operand>, arguments: &[Arg], span: Span) -> Res<Operand> {
        let decl = self.low.eval.fns[template as usize].decl.clone();
        let FnBody::Block(Block { tail: Some(made), .. }) = &decl.body else { unreachable!() };
        let ExprKind::Fn(inner) = &made.kind else { unreachable!() };
        let mut operands = Vec::new();
        for argument in arguments {
            operands.push(self.expr(&argument.value, None)?);
        }
        let mut told = Vec::new();
        for (name, _) in &decl.params {
            let named = |annotation: &Expr| matches!(&annotation.kind, ExprKind::Name(found) if found == name);
            let offered = &inner.params[receiver.is_some() as usize..];
            if let Some(at) = offered.iter().position(|(_, annotation)| named(annotation)) {
                told.push(Some(operands[at].ty));
                continue;
            }
            let lent = offered.iter().position(|(_, annotation)| matches!(&annotation.kind, ExprKind::Ref(_, behind) if named(behind)));
            told.push(lent.and_then(|at| self.pointee(operands[at].ty)));
        }
        let mut types = Vec::new();
        for (at, (name, _)) in decl.params.iter().enumerate() {
            let found = match told[at] {
                Some(found) => Some(found),
                None => self.given_by_call(&decl, &told, name)?,
            };
            let Some(found) = found else { return fail(span, format!("`{name}` cannot be told from the arguments; write `{}<...>(...)`", decl.name)) };
            types.push(Value::Type(found));
        }
        let Value::Fn(function) = self.eval().call(template, types, span)? else { return fail(span, "this cannot be called") };
        if let Some(receiver) = receiver {
            let signature = self.eval().signature(function)?;
            operands.insert(0, self.receiver(receiver, signature.params[0], span)?);
        }
        self.call(function, operands, span)
    }

    /// What the type parameter `name` of `decl` is when it is what a function given for another
    /// parameter gives: that parameter is bounded `Call<.., name>`, `CallMut<.., name>` or
    /// `CallOnce<.., name>`, whose last argument is the result of the call, and the function
    /// given for it is known.
    fn given_by_call(&mut self, decl: &FnDecl, told: &[Option<TypeId>], name: &str) -> Res<Option<TypeId>> {
        for (holder, bound) in &decl.bounds {
            let ExprKind::Call(callee, arguments) = &bound.kind else { continue };
            let calls = matches!(&callee.kind, ExprKind::Name(found) if matches!(found.as_str(), "Call" | "CallMut" | "CallOnce"));
            let gives = matches!(arguments.last(), Some(Arg { value: Expr { kind: ExprKind::Name(found), .. }, .. }) if found == name);
            let held = decl.params.iter().position(|(param, _)| param == holder).and_then(|at| told[at]);
            if let (true, true, Some(held)) = (calls, gives, held)
                && let Kind::Item(function) = *self.low.eval.kind(held)
            {
                return Ok(Some(self.eval().signature(function)?.result));
            }
        }
        Ok(None)
    }

    fn send(&mut self, receiver: Operand, name: &str, mut operands: Vec<Operand>, span: Span) -> Res<Operand> {
        let method = self.find_method(receiver.ty, name, span)?;
        let signature = self.eval().signature(method)?;
        let Some(want) = signature.params.first() else { return fail(span, format!("`{name}` takes no `self`")) };
        operands.insert(0, self.receiver(receiver, *want, span)?);
        self.call(method, operands, span)
    }

    fn settled(&mut self, value: Operand, span: Span) -> Res<Operand> {
        if value.fresh {
            return Ok(Operand { fresh: false, ..value });
        }
        let slot = self.temp(value.ty, span)?;
        self.store(slot.loc, value, span)?;
        Ok(Operand { fresh: false, ..slot })
    }

    fn format(&mut self, pieces: &[Piece], span: Span) -> Res<Operand> {
        let string = self.low.well_known("String", span)?;
        let Some(new) = self.member_fn(string, "new", span)? else { return fail(span, "`String` has no `new`") };
        let text = self.call(new, Vec::new(), span)?;
        let target = Operand { ty: self.eval().intern(Kind::Ref(true, string)), loc: Loc::Frame(self.address(text)), fresh: false };
        let plain = self.low.well_known("str", span)?;
        for piece in pieces {
            match piece {
                Piece::Text(bytes) if bytes.is_empty() => {}
                Piece::Text(bytes) => {
                    let part = self.string(&crate::eval::list_of(bytes), plain, span)?;
                    self.send(text, "push_str", vec![part], span)?;
                }
                Piece::Hole(hole) => {
                    let value = self.expr(hole, None)?;
                    let method = self.find_method(value.ty, "format", hole.span)?;
                    if self.low.eval.fns[method as usize].decl.generic {
                        let Value::Fn(function) = self.eval().call(method, vec![Value::Type(string)], hole.span)? else { return fail(hole.span, "this cannot be called") };
                        let signature = self.eval().signature(function)?;
                        let receiver = self.receiver(value, signature.params[0], hole.span)?;
                        self.call(function, vec![receiver, target], hole.span)?;
                    } else {
                        self.send(value, "format", vec![target], hole.span)?;
                    }
                }
            }
        }
        Ok(text)
    }

    fn field(&mut self, mut base: Operand, name: &str, span: Span) -> Res<Operand> {
        let start = base.ty;
        loop {
            if *self.low.eval.kind(base.ty) == Kind::Struct {
                let fields = self.eval().fields(base.ty, span)?;
                let Some(field) = fields.iter().find(|field| field.name == name) else { return fail(span, format!("`{}` has no field `{name}`", self.low.eval.show(base.ty))) };
                let loc = match base.loc {
                    Loc::Frame(place) => Loc::Frame(Place { slot: place.slot, offset: place.offset + field.offset }),
                    Loc::Indirect(pointer, offset) => Loc::Indirect(pointer, offset + field.offset),
                };
                return Ok(Operand { ty: field.ty, loc, fresh: false });
            }
            if self.pointee(base.ty).is_none() {
                return fail(span, format!("`{}` has no field `{name}`", self.low.eval.show(start)));
            }
            base = self.deref(base, span)?;
        }
    }

    fn element(&mut self, pointer: Place, of: TypeId, index: &Expr) -> Res<Operand> {
        let word = self.low.well_known("usize", index.span)?;
        let index_value = self.expr(index, Some(word))?;
        let index_size = self.size(index_value.ty, index.span)?;
        let index_place = self.frame(index_value, index.span)?;
        let stride = self.size(of, index.span)?;
        let to = self.slot(8, 8);
        self.insts.push(Inst::Element { to, pointer, index: (index_place, index_size), stride });
        Ok(Operand { ty: of, loc: Loc::Indirect(to, 0), fresh: false })
    }

    fn run(&self, ty: TypeId) -> bool {
        self.pointee(ty).is_some_and(|to| matches!(self.low.eval.kind(to), Kind::ArrayHead(_)))
    }

    fn index(&mut self, base: &Expr, index: &Expr, span: Span) -> Res<Operand> {
        let declared = match &base.kind {
            ExprKind::Name(name) => {
                let scope = self.scope;
                self.eval().annotation(scope, name)?
            }
            _ => None,
        };
        let mut base = self.expr(base, declared)?;
        loop {
            match self.low.eval.kind(base.ty).clone() {
                Kind::Array(of, _) => {
                    let pointer = self.address(base);
                    return self.element(pointer, of, index);
                }
                Kind::Ref(_, to) | Kind::Owned(to) => {
                    if let Kind::ArrayHead(of) = *self.low.eval.kind(to) {
                        let pointer = self.frame(base, span)?;
                        return self.element(pointer, of, index);
                    }
                    base = self.deref(base, span)?;
                }
                Kind::Union(members) if members.iter().any(|member| self.run(*member)) => {
                    base.ty = *members.iter().find(|member| self.run(**member)).unwrap();
                }
                _ => {
                    let method = self.find_method(base.ty, "index", span)?;
                    let signature = self.eval().signature(method)?;
                    let [this, position] = signature.params[..] else { return fail(span, "`index` takes `self` and a position") };
                    let this = self.receiver(base, this, span)?;
                    let position = self.expr(index, Some(position))?;
                    let found = self.call(method, vec![this, position], span)?;
                    return self.deref(found, span);
                }
            }
        }
    }

    fn operate(&mut self, operator: Binary, left: Operand, right: Operand, span: Span) -> Res<Operand> {
        if let Some(method) = self.member_fn(left.ty, method_name(operator), span)? {
            let signature = self.eval().signature(method)?;
            let [first, second] = signature.params[..] else { return fail(span, format!("`{}` must take two operands", method_name(operator))) };
            let left = self.receiver(left, first, span)?;
            let right = self.receiver(right, second, span).unwrap_or(right);
            return self.call(method, vec![left, right], span);
        }
        let (inner, left, right) = match operator {
            Binary::Ne => (Binary::Eq, left, right),
            Binary::Gt => return self.operate(Binary::Lt, right, left, span),
            Binary::Le => (Binary::Lt, right, left),
            Binary::Ge => (Binary::Lt, left, right),
            _ => return fail(span, format!("`{}` has no `{}`", self.low.eval.show(left.ty), method_name(operator))),
        };
        let inner = self.operate(inner, left, right, span)?;
        self.negate(inner, "not", span)
    }

    fn negate(&mut self, value: Operand, name: &str, span: Span) -> Res<Operand> {
        let Some(method) = self.member_fn(value.ty, name, span)? else { return fail(span, format!("`{}` has no `{name}`", self.low.eval.show(value.ty))) };
        self.call(method, vec![value], span)
    }

    fn pair(&mut self, left: &Expr, right: &Expr, operator: Binary) -> Res<(Operand, Operand)> {
        if let Some(value) = self.ideal(left)? {
            let right = self.expr(right, None)?;
            return Ok((self.materialize(value, Some(right.ty), left.span)?, right));
        }
        let left = self.expr(left, None)?;
        let want = match self.member_fn(left.ty, method_name(operator), right.span)? {
            Some(method) => self.eval().signature(method)?.params.get(1).copied().unwrap_or(left.ty),
            None => left.ty,
        };
        let want = match self.low.eval.kind(want) {
            Kind::Ref(_, to) => *to,
            _ => want,
        };
        Ok((left, self.expr(right, Some(want))?))
    }

    fn binary(&mut self, operator: Binary, left: &Expr, right: &Expr, span: Span) -> Res<Operand> {
        if matches!(operator, Binary::And | Binary::Or) {
            let boolean = self.low.well_known("bool", span)?;
            let result = self.temp(boolean, span)?;
            let Loc::Frame(place) = result.loc else { unreachable!() };
            let first = self.expr(left, Some(boolean))?;
            self.fits(first.ty, boolean, left.span)?;
            self.store(result.loc, first, span)?;
            self.insts.push(Inst::If((place, 1)));
            if operator == Binary::Or {
                self.insts.push(Inst::Else);
            }
            self.labels += 1;
            let second = self.expr(right, Some(boolean))?;
            self.labels -= 1;
            self.fits(second.ty, boolean, right.span)?;
            self.store(result.loc, second, span)?;
            self.insts.push(Inst::End);
            return Ok(result);
        }
        if method_name(operator).is_empty() {
            return fail(span, "this operator only exists at compile time");
        }
        let (left, right) = self.pair(left, right, operator)?;
        self.operate(operator, left, right, span)
    }

    fn cast(&mut self, value: &Expr, target: &Expr, span: Span) -> Res<Operand> {
        let scope = self.scope;
        let ideal = self.ideal(value)?;
        let mut lowered = None;
        if let (None, ExprKind::Name(variant)) = (&ideal, &target.kind) {
            let subject = self.expr(value, None)?;
            let lent = self.pointee(subject.ty);
            let part = format!("{variant}.{}", if lent.is_some() { "get" } else { "take" });
            if self.member_fn(lent.unwrap_or(subject.ty), &part, span)?.is_some() {
                return self.send(subject, &part, Vec::new(), span);
            }
            lowered = Some(subject);
        }
        let target = self.eval().eval(target, scope)?;
        let target = self.eval().as_type(&target, span)?;
        if let Some(value) = ideal {
            return self.materialize(value, Some(target), span);
        }
        let value = match lowered {
            Some(value) => value,
            None => self.expr(value, None)?,
        };
        if value.ty == target {
            return Ok(value);
        }
        let cast = if self.pointee(target).is_none() { self.member_fn(value.ty, "cast", span)? } else { None };
        if let Some(cast) = cast {
            let Value::Fn(convert) = self.eval().call(cast, vec![Value::Type(target)], span)? else { return fail(span, "`cast` must return a function") };
            let result = self.call(convert, vec![value], span)?;
            self.fits(result.ty, target, span)?;
            return Ok(result);
        }
        if self.size(target, span)? <= self.size(value.ty, span)? {
            return Ok(Operand { ty: target, loc: value.loc, fresh: value.fresh });
        }
        let wide = self.temp(target, span)?;
        self.store(wide.loc, value, span)?;
        Ok(wide)
    }

    fn literal(&mut self, ty: &Expr, given: &[(String, Expr)], span: Span) -> Res<Operand> {
        let scope = self.scope;
        let ty = self.eval().eval(ty, scope)?;
        let ty = self.eval().as_type(&ty, span)?;
        if *self.low.eval.kind(ty) != Kind::Struct {
            return fail(span, format!("`{}` is not a struct", self.low.eval.show(ty)));
        }
        let fields = self.eval().fields(ty, span)?;
        let result = self.temp(ty, span)?;
        let Loc::Frame(place) = result.loc else { unreachable!() };
        for (name, value) in given {
            let Some(field) = fields.iter().find(|field| field.name == *name) else { continue };
            let operand = self.expr(value, Some(field.ty))?;
            self.fits(operand.ty, field.ty, value.span)?;
            self.store(Loc::Frame(Place { slot: place.slot, offset: field.offset }), operand, value.span)?;
        }
        if let Some(missing) = fields.iter().find(|field| !given.iter().any(|(name, _)| *name == field.name)) {
            return fail(span, format!("the field `{}` is missing", missing.name));
        }
        Ok(result)
    }

    fn list(&mut self, items: &[&Expr], expected: Option<TypeId>, span: Span) -> Res<Operand> {
        let Some((ty, Kind::Array(of, count))) = expected.map(|ty| (ty, self.low.eval.kind(ty).clone())) else { return fail(span, "a list needs an array type here, as in `let x: array(u8, 3) = [1, 2, 3];`") };
        if items.len() != count as usize {
            return fail(span, format!("expected {count} elements, found {}", items.len()));
        }
        let stride = self.size(of, span)?;
        let result = self.temp(ty, span)?;
        let Loc::Frame(place) = result.loc else { unreachable!() };
        for (index, item) in items.iter().enumerate() {
            let operand = self.expr(item, Some(of))?;
            self.fits(operand.ty, of, item.span)?;
            self.store(Loc::Frame(Place { slot: place.slot, offset: index as u32 * stride }), operand, item.span)?;
        }
        Ok(result)
    }

    fn branch(&mut self, condition: &Expr, then: &Block, otherwise: &Option<Box<Expr>>, expected: Option<TypeId>, span: Span) -> Res<Operand> {
        if let Some(Value::Bool(known)) = self.ideal(condition)? {
            return match (known, otherwise) {
                (true, Some(_)) => self.block(then, expected),
                (true, None) => self.block(then, None).and_then(|_| self.unit(span)),
                (false, Some(otherwise)) => self.expr(otherwise, expected),
                (false, None) => self.unit(span),
            };
        }
        let boolean = self.low.well_known("bool", span)?;
        let condition_value = self.expr(condition, Some(boolean))?;
        self.fits(condition_value.ty, boolean, condition.span)?;
        let place = self.frame(condition_value, span)?;
        self.insts.push(Inst::If((place, 1)));
        self.labels += 1;
        let then_value = self.block(then, expected)?;
        let Some(otherwise) = otherwise else {
            self.labels -= 1;
            self.insts.push(Inst::End);
            return self.unit(span);
        };
        let mut result = None;
        if !self.is_never(then_value.ty) {
            let slot = self.temp(then_value.ty, span)?;
            self.store(slot.loc, then_value, span)?;
            result = Some(slot);
        }
        self.insts.push(Inst::Else);
        let else_value = self.expr(otherwise, expected.or(result.map(|result| result.ty)))?;
        let result = match result {
            Some(result) => {
                self.fits(else_value.ty, result.ty, otherwise.span)?;
                self.store(result.loc, else_value, span)?;
                result
            }
            None => {
                let slot = self.temp(else_value.ty, span)?;
                self.store(slot.loc, else_value, span)?;
                slot
            }
        };
        self.labels -= 1;
        self.insts.push(Inst::End);
        Ok(result)
    }

    fn expr(&mut self, expr: &Expr, expected: Option<TypeId>) -> Res<Operand> {
        let ExprKind::Call(callee, _) = &expr.kind else { return self.placed(expr, expected) };
        let (ExprKind::Path(..), Some(ty)) = (&callee.kind, expected) else { return self.placed(expr, expected) };
        self.low.eval.hints.insert(callee.span, ty);
        let lowered = self.placed(expr, expected);
        self.low.eval.hints.remove(&callee.span);
        lowered
    }

    fn propagate(&mut self, value: &Expr, span: Span) -> Res<Operand> {
        let held = self.expr(value, None)?;
        let held = self.settled(held, span)?;
        let (good, bad) = match (self.member_fn(held.ty, "Ok.is", span)?, self.member_fn(held.ty, "Some.is", span)?) {
            (Some(_), _) => ("Ok", "Err"),
            (_, Some(_)) => ("Some", "None"),
            _ => return fail(span, format!("`?` needs an Option or a Result, found `{}`", self.low.eval.show(held.ty))),
        };
        let result = self.result;
        let made = match self.member_fn(result, bad, span)? {
            Some(made) if self.low.eval.types[result as usize].origin == self.low.eval.types[held.ty as usize].origin => made,
            _ => return fail(span, format!("`?` returns early, so the function must return the same kind as `{}`", self.low.eval.show(held.ty))),
        };
        let failed = self.send(held, &format!("{bad}.is"), Vec::new(), span)?;
        let place = self.frame(failed, span)?;
        self.insts.push(Inst::If((place, 1)));
        self.labels += 1;
        let payload = if bad == "Err" { vec![self.send(held, "Err.take", Vec::new(), span)?] } else { Vec::new() };
        let returned = self.call(made, payload, span)?;
        self.fits(returned.ty, result, span)?;
        let size = self.size(result, span)?;
        let place = self.frame(returned, span)?;
        self.insts.push(Inst::Return((place, size)));
        self.labels -= 1;
        self.insts.push(Inst::End);
        self.send(held, &format!("{good}.take"), Vec::new(), span)
    }

    fn placed(&mut self, expr: &Expr, expected: Option<TypeId>) -> Res<Operand> {
        let span = expr.span;
        let array = expected.is_some_and(|ty| matches!(self.low.eval.kind(ty), Kind::Array(..)));
        let piecewise = matches!(expr.kind, ExprKind::As(..) | ExprKind::Literal(..)) || (array && matches!(expr.kind, ExprKind::List(_) | ExprKind::Repeat(..)));
        if let ExprKind::Call(callee, arguments) = &expr.kind
            && !matches!(callee.kind, ExprKind::Field(..))
            && !matches!(&callee.kind, ExprKind::Name(name) if name == "forge")
            && let Some(Value::Fn(template)) = self.ideal(callee)?
            && self.told(template, arguments.len())
        {
            return self.infer(template, None, arguments, span);
        }
        if !piecewise {
            if let Some(value) = self.ideal(expr)? {
                return self.materialize(value, expected, span);
            }
        }
        match &expr.kind {
            ExprKind::Name(name) => self.local(name).ok_or_else(|| Fault::new(span, format!("there is no `{name}` in scope"))),
            ExprKind::Field(base, name) => {
                let base = self.expr(base, None)?;
                self.field(base, name, span)
            }
            ExprKind::Call(callee, arguments) => {
                if let ExprKind::Field(receiver, name) = &callee.kind {
                    let receiver = self.expr(receiver, None)?;
                    return self.method(receiver, name, arguments, &[], span);
                }
                if let ExprKind::Call(applied, known) = &callee.kind
                    && let ExprKind::Field(receiver, name) = &applied.kind
                {
                    let receiver = self.expr(receiver, None)?;
                    return self.method(receiver, name, known, arguments, span);
                }
                if let ExprKind::Name(name) = &callee.kind
                    && name == "forge"
                    && arguments.len() == 2
                {
                    return self.cast(&arguments[1].value, &arguments[0].value, span);
                }
                let scope = self.scope;
                let held = match &callee.kind {
                    ExprKind::Name(name) => self.local(name).map(|local| self.low.eval.kind(local.ty).clone()),
                    _ => None,
                };
                let called = match held {
                    Some(Kind::Item(function)) => Value::Fn(function),
                    _ => self.eval().eval(callee, scope)?,
                };
                if let (Value::Type(refinement), [base]) = (&called, arguments.as_slice()) {
                    let made = self.expr(&base.value, Some(*refinement))?;
                    return Ok(Operand { ty: *refinement, ..made });
                }
                let Value::Fn(function) = called else { return fail(span, "this cannot be called") };
                let signature = self.eval().signature(function)?;
                if signature.params.len() != arguments.len() {
                    return fail(span, format!("this function takes {} arguments, found {}", signature.params.len(), arguments.len()));
                }
                let mut operands = Vec::new();
                for (argument, want) in arguments.iter().zip(&signature.params) {
                    operands.push(self.expr(&argument.value, Some(*want))?);
                }
                self.call(function, operands, span)
            }
            ExprKind::Index(base, index) => self.index(base, index, span),
            ExprKind::Slice(base, from) => {
                let mut first = self.index(base, from, span)?;
                first.ty = self.low.eval.intern(Kind::ArrayHead(first.ty));
                Ok(first)
            }
            ExprKind::Unary(Unary::Deref, inner) => {
                let inner = self.expr(inner, None)?;
                self.deref(inner, span)
            }
            ExprKind::Unary(operator, inner) => {
                let inner = self.expr(inner, expected)?;
                self.negate(inner, if *operator == Unary::Neg { "neg" } else { "not" }, span)
            }
            ExprKind::Ref(mutable, inner) => {
                let inner = self.expr(inner, expected.and_then(|expected| self.pointee(expected)))?;
                let pointer = self.address(inner);
                let held = expected.and_then(|expected| self.pointee(expected)).filter(|want| self.holds(inner.ty, *want));
                let ty = self.eval().intern(Kind::Ref(*mutable, held.unwrap_or(inner.ty)));
                Ok(Operand { ty, loc: Loc::Frame(pointer), fresh: false })
            }
            ExprKind::Binary(operator, left, right) => self.binary(*operator, left, right, span),
            ExprKind::As(value, target) => self.cast(value, target, span),
            ExprKind::Literal(ty, fields) => self.literal(ty, fields, span),
            ExprKind::List(items) => self.list(&items.iter().collect::<Vec<_>>(), expected, span),
            ExprKind::Repeat(item, count) => {
                let scope = self.scope;
                let Value::Int(count) = self.eval().eval(count, scope)? else { return fail(span, "the count must be an Integer") };
                self.list(&vec![&**item; count.max(0) as usize], expected, span)
            }
            ExprKind::If(condition, then, otherwise) => self.branch(condition, then, otherwise, expected, span),
            ExprKind::Format(pieces) => self.format(pieces, span),
            ExprKind::Block(block) => self.block(block, expected),
            ExprKind::Try(value) => self.propagate(value, span),
            _ => fail(span, "this exists only at compile time"),
        }
    }

    fn block(&mut self, block: &Block, expected: Option<TypeId>) -> Res<Operand> {
        let mark = self.locals.len();
        let mut diverged = false;
        for stmt in &block.stmts {
            diverged = self.stmt(stmt)?;
        }
        let span = block.stmts.last().map_or(Span { file: 0, at: 0 }, |stmt| stmt.span);
        let value = match &block.tail {
            Some(tail) => self.expr(tail, expected)?,
            None if diverged => self.never(span)?,
            None => self.unit(span)?,
        };
        self.locals.truncate(mark);
        Ok(value)
    }

    fn open_loop(&mut self, condition: Operand, span: Span) -> Res<()> {
        let place = self.frame(condition, span)?;
        self.insts.extend([Inst::If((place, 1)), Inst::Else, Inst::Branch(2), Inst::End]);
        Ok(())
    }

    fn stmt(&mut self, stmt: &Stmt) -> Res<bool> {
        let span = stmt.span;
        let scope = self.scope;
        match &stmt.kind {
            StmtKind::Let(name, annotation, value) => {
                let annotation = match annotation {
                    Some(annotation) => {
                        let ty = self.eval().eval(annotation, scope)?;
                        Some(self.eval().as_type(&ty, annotation.span)?)
                    }
                    None => None,
                };
                let value = self.expr(value, annotation)?;
                let ty = annotation.unwrap_or(value.ty);
                self.fits(value.ty, ty, span)?;
                let local = if value.fresh && value.ty == ty {
                    value
                } else {
                    let slot = self.temp(ty, span)?;
                    self.store(slot.loc, value, span)?;
                    slot
                };
                self.locals.push((name.clone(), Operand { fresh: false, ..local }));
                Ok(self.is_never(value.ty))
            }
            StmtKind::Assign(target, value) if matches!(target.kind, ExprKind::Slice(..)) => {
                self.expr(value, None)?;
                Ok(false)
            }
            StmtKind::Assign(target, value) => {
                let target = self.expr(target, None)?;
                let value = self.expr(value, Some(target.ty))?;
                self.fits(value.ty, target.ty, span)?;
                self.store(target.loc, value, span)?;
                Ok(false)
            }
            StmtKind::Expr(expr) => {
                let value = self.expr(expr, None)?;
                Ok(self.is_never(value.ty))
            }
            StmtKind::While(condition, body) => {
                let boolean = self.low.well_known("bool", span)?;
                self.insts.extend([Inst::Block, Inst::Loop]);
                self.loops.push((self.labels, self.labels + 1, false));
                self.labels += 2;
                let condition_value = self.expr(condition, Some(boolean))?;
                self.fits(condition_value.ty, boolean, condition.span)?;
                self.open_loop(condition_value, span)?;
                self.block(body, None)?;
                self.insts.extend([Inst::Branch(0), Inst::End, Inst::End]);
                self.labels -= 2;
                let left = self.loops.pop().is_some_and(|(_, _, left)| left);
                Ok(matches!(condition.kind, ExprKind::Bool(true)) && !left)
            }
            StmtKind::For(name, from, to, body) => {
                let (start, end) = match (self.ideal(from)?, self.ideal(to)?) {
                    (Some(start), Some(end)) => {
                        let counter = self.low.well_known("usize", span)?;
                        (self.materialize(start, Some(counter), from.span)?, self.materialize(end, Some(counter), to.span)?)
                    }
                    _ => self.pair(from, to, Binary::Lt)?,
                };
                let index = self.temp(start.ty, span)?;
                self.store(index.loc, start, span)?;
                let limit = self.temp(end.ty, span)?;
                self.store(limit.loc, end, span)?;
                self.insts.extend([Inst::Block, Inst::Loop]);
                self.labels += 2;
                let more = self.operate(Binary::Lt, index, limit, span)?;
                self.open_loop(more, span)?;
                self.insts.push(Inst::Block);
                self.loops.push((self.labels - 2, self.labels, false));
                self.labels += 1;
                self.locals.push((name.clone(), Operand { fresh: false, ..index }));
                self.block(body, None)?;
                self.locals.pop();
                self.insts.push(Inst::End);
                self.labels -= 1;
                self.loops.pop();
                let one = self.materialize(Value::Int(1), Some(index.ty), span)?;
                let next = self.operate(Binary::Add, index, one, span)?;
                self.store(index.loc, next, span)?;
                self.insts.extend([Inst::Branch(0), Inst::End, Inst::End]);
                self.labels -= 2;
                Ok(false)
            }
            StmtKind::Each(name, items, body) => {
                let items = self.expr(items, None)?;
                let items = self.settled(items, span)?;
                self.insts.extend([Inst::Block, Inst::Loop]);
                self.labels += 2;
                let next = self.send(items, "next", Vec::new(), span)?;
                let more = self.send(next, "Some.is", Vec::new(), span)?;
                self.open_loop(more, span)?;
                self.insts.push(Inst::Block);
                self.loops.push((self.labels - 2, self.labels, false));
                self.labels += 1;
                let item = self.send(next, "Some.take", Vec::new(), span)?;
                let item = self.settled(item, span)?;
                self.locals.push((name.clone(), item));
                self.block(body, None)?;
                self.locals.pop();
                self.insts.extend([Inst::End, Inst::Branch(0), Inst::End, Inst::End]);
                self.labels -= 3;
                self.loops.pop();
                Ok(false)
            }
            StmtKind::Break | StmtKind::Continue => {
                let Some((exit, next, left)) = self.loops.last_mut() else { return fail(span, "this is not inside a loop") };
                let breaks = matches!(stmt.kind, StmtKind::Break);
                *left |= breaks;
                let target = if breaks { *exit } else { *next };
                self.insts.push(Inst::Branch(self.labels - 1 - target));
                Ok(true)
            }
            StmtKind::Return(value) => {
                let result = self.result;
                let value = match value {
                    Some(value) => self.expr(value, Some(result))?,
                    None => self.unit(span)?,
                };
                self.fits(value.ty, result, span)?;
                let size = self.size(result, span)?;
                let place = self.frame(value, span)?;
                self.insts.push(Inst::Return((place, size)));
                Ok(true)
            }
        }
    }
}

mod accumulate;
mod core;
mod fold;
mod ir;
pub mod layout;
mod lower;
mod prune;
mod register;
mod stack;

use indexmap::IndexMap;

use crate::check::types::Types;
use crate::diagnostics::{Diagnostic, Result};
use crate::ideal::eval::Evaluator;
use crate::model::decls::*;
use crate::model::types::*;
use crate::program::loader::ModuleId;
use ir::{DataRef, FnRef, Function, OpRef};

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Instance {
    pub id: FnId,
    pub bindings: Vec<(ParamId, GenericArg)>,
    pub self_type: Option<Type>,
}

pub struct OpInstance {
    pub id: FnId,
    pub types: Vec<(String, String)>,
}

pub struct Generator<'a> {
    pub program: &'a Program,
    pub types: Types<'a>,
    pub evaluator: Evaluator<'a>,
    instances: IndexMap<Instance, FnRef>,
    queue: Vec<Instance>,
    pub functions: Vec<Function>,
    pub data: Vec<Vec<u8>>,
    pub ops: Vec<OpInstance>,
}

pub fn compile(program: &Program) -> Result<Vec<u8>> {
    let main_module = program.roots.get("main").copied().ok_or_else(|| Diagnostic::unlocated("no program module"))?;
    let main = find_main(program, main_module)?;
    let mut generator = Generator { program, types: Types { program }, evaluator: Evaluator::new(&program.world), instances: IndexMap::new(), queue: Vec::new(), functions: Vec::new(), data: Vec::new(), ops: Vec::new() };
    let entry = generator.instance(Instance { id: main, bindings: Vec::new(), self_type: None });
    let mut lowered: Vec<Option<core::Function>> = Vec::new();
    while let Some(instance) = generator.queue.pop() {
        let index = generator.instances[&instance].0 as usize;
        let function = lower::lower_function(&mut generator, &instance)?;
        lowered.resize(generator.instances.len(), None);
        lowered[index] = Some(function);
    }
    let mut lowered: Vec<core::Function> = lowered.into_iter().map(|function| function.expect("every instance is lowered")).collect();
    let folding = std::env::var_os("EVG_NO_FOLD").is_none();
    while (folding && fold::fold(&mut lowered, &|op, operands| fold::precompute(&generator, op, operands))) | prune::tidy(&mut lowered) {}
    let prune::Pruned { functions, kept, entry, data } = prune::sweep(lowered, entry, std::mem::take(&mut generator.data));
    generator.data = data;
    if std::env::var_os("EVG_IR").is_some() {
        functions.iter().zip(&kept).enumerate().for_each(|(index, (function, instance))| {
            let (instance, _) = generator.instances.get_index(*instance).expect("a kept function is an instance");
            eprintln!("fn{index} = {}", function.render(&program.fn_decl(instance.id).name));
        });
        generator.ops.iter().enumerate().for_each(|(index, op)| eprintln!("op{index} = {}{:?}", program.fn_decl(op.id).name, op.types.iter().map(|(_, ty)| ty).collect::<Vec<_>>()));
    }
    let result = layout::layout(&generator.types, &program.fn_decl(main).ret).size;
    let world = &program.world;
    let unsupported = |platform: &str| Diagnostic::unlocated(format!("the platform does not serve this kind of machine: it needs an `ideal impl {platform}`"));
    match (world.inhabits("RegisterMachine"), world.inhabits("StackMachine")) {
        (true, false) if world.inhabits("RegisterPlatform") => {
            generator.functions = functions.iter().map(|function| accumulate::accumulate(&generator, function)).collect();
            register::emit(&generator, entry)
        }
        (false, true) if world.inhabits("StackPlatform") => stack::emit(&generator, &functions, entry, result),
        (true, false) => Err(unsupported("RegisterPlatform")),
        (false, true) => Err(unsupported("StackPlatform")),
        _ => Err(Diagnostic::unlocated("the machine must be exactly one kind: an `ideal impl RegisterMachine` or an `ideal impl StackMachine`")),
    }
}

pub struct Emitter<'a> {
    pub registration: &'a crate::syntax::ast::Registration,
    pub function: &'a crate::syntax::ast::FnDecl,
    pub types: Vec<String>,
}

impl<'a> Generator<'a> {
    pub fn emitter(&self, op: OpRef) -> Result<Emitter<'a>> {
        let instance = &self.ops[op.0 as usize];
        let decl = self.program.fn_decl(instance.id);
        let registration = decl.op.as_ref().expect("an op is registered");
        let segment = registration.emitter.segments.last().expect("a path has a segment");
        let function = self
            .program
            .world
            .functions
            .get(&segment.name.name)
            .ok_or_else(|| Diagnostic::new(segment.name.span, format!("`{}` is not an ideal function", segment.name.name)))?;
        let types = segment
            .generics
            .iter()
            .filter_map(|argument| match &argument.value {
                crate::syntax::ast::GenericValue::Type(ty) => crate::ideal::world::type_ref(ty),
                _ => None,
            })
            .map(|ty| instance.types.iter().find(|(parameter, _)| parameter == ty.name).map_or(ty.name.to_owned(), |(_, bound)| bound.clone()))
            .collect();
        Ok(Emitter { registration, function, types })
    }
}

fn find_main(program: &Program, module: ModuleId) -> Result<FnId> {
    match program.namespaces[module.0 as usize].items.get("main") {
        Some(ItemRef::Fn(id)) => Ok(*id),
        _ => Err(Diagnostic::unlocated("the program module has no `main` function")),
    }
}

impl<'a> Generator<'a> {
    pub fn instance(&mut self, instance: Instance) -> FnRef {
        let instance = Instance { id: instance.id, bindings: instance.bindings.into_iter().map(|(p, a)| (p, erase_arg(a))).collect(), self_type: instance.self_type.map(|t| t.erase_places()) };
        if let Some(reference) = self.instances.get(&instance) {
            return *reference;
        }
        let reference = FnRef(self.instances.len() as u32);
        self.instances.insert(instance.clone(), reference);
        self.queue.push(instance);
        reference
    }

    pub fn op(&mut self, id: FnId, bindings: &[(ParamId, GenericArg)]) -> OpRef {
        let decl = self.program.fn_decl(id);
        let types: Vec<(String, String)> = decl
            .generics
            .iter()
            .filter_map(|generic| {
                let bound = bindings.iter().find(|(param, _)| *param == generic.id)?;
                match &bound.1 {
                    GenericArg::Type(ty) => Some((generic.name.clone(), self.program.type_name(ty))),
                    GenericArg::Ideal(_) => None,
                }
            })
            .collect();
        let known = self.ops.iter().position(|op| op.id == id && op.types == types);
        OpRef(known.unwrap_or_else(|| {
            self.ops.push(OpInstance { id, types });
            self.ops.len() - 1
        }) as u32)
    }

    pub fn machine_named(&self, name: &str) -> Type {
        match self.program.prelude.get(name) {
            Some(ItemRef::Type(id)) => Type::Machine(*id),
            _ => Type::Integer,
        }
    }

    pub fn data(&mut self, bytes: &[u8]) -> DataRef {
        self.data.push(bytes.to_vec());
        DataRef(self.data.len() as u32 - 1)
    }
}

fn erase_arg(arg: GenericArg) -> GenericArg {
    match arg {
        GenericArg::Type(ty) => GenericArg::Type(ty.erase_places()),
        GenericArg::Ideal(_) => GenericArg::Ideal(Place { root: PlaceRoot::Result, projections: Vec::new() }),
    }
}

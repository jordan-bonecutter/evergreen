mod asm;
mod elf;
mod ir;
pub mod layout;
mod lower;
mod wasm;
mod x86;

use indexmap::IndexMap;

use crate::check::types::Types;
use crate::diagnostics::{Diagnostic, Result};
use crate::model::decls::*;
use crate::model::types::*;
use crate::program::loader::ModuleId;
use ir::{DataRef, FnRef, Function};
pub use x86::syscall;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Target {
    X86_64,
    Wasm32,
}

impl Target {
    pub fn from_name(name: &str) -> Option<Target> {
        match name {
            "x86_64" => Some(Target::X86_64),
            "wasm32" => Some(Target::Wasm32),
            _ => None,
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Target::X86_64 => "",
            Target::Wasm32 => "wasm",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Instance {
    pub id: FnId,
    pub bindings: Vec<(ParamId, GenericArg)>,
    pub self_type: Option<Type>,
}

pub struct Generator<'a> {
    pub program: &'a Program,
    pub types: Types<'a>,
    pub target: Target,
    instances: IndexMap<Instance, FnRef>,
    queue: Vec<Instance>,
    pub functions: Vec<Function>,
    pub data: Vec<Vec<u8>>,
}

pub struct Compiled {
    pub image: Vec<u8>,
    pub trusted: Vec<FnId>,
}

pub fn compile(program: &Program, target: Target) -> Result<Compiled> {
    let main_module = program.roots.get("main").copied().ok_or_else(|| Diagnostic::unlocated("no program module"))?;
    let main = find_main(program, main_module)?;
    let mut generator = Generator { program, types: Types { program }, target, instances: IndexMap::new(), queue: Vec::new(), functions: Vec::new(), data: Vec::new() };
    let entry = generator.instance(Instance { id: main, bindings: Vec::new(), self_type: None });
    while let Some(instance) = generator.queue.pop() {
        let index = generator.instances[&instance].0 as usize;
        if std::env::var_os("EVG_IR").is_some() {
            eprintln!("lowering {} with {:?}", program.fn_decl(instance.id).name, instance.self_type.as_ref().map(|t| program.type_name(t)));
        }
        let function = lower::lower_function(&mut generator, &instance)?;
        if std::env::var_os("EVG_IR").is_some() {
            eprintln!("fn {} ({} bytes of frame)\n{:#?}", program.fn_decl(instance.id).name, function.frame_size, function.body);
        }
        generator.functions[index] = function;
    }
    let mut trusted: Vec<FnId> = generator.instances.keys().map(|i| i.id).filter(|id| matches!(program.fn_decl(*id).body, crate::syntax::ast::FnBody::Extern(_))).collect();
    trusted.sort();
    trusted.dedup();
    let image = match target {
        Target::X86_64 => x86::emit(&generator, entry)?,
        Target::Wasm32 => {
            let ret = &program.fn_decl(main).ret;
            let width = ir::Width::of_size(layout::layout(&generator.types, ret).size);
            let signed = generator.types.machine(ret).is_some_and(|m| matches!(m.repr, Repr::Integral { signed: true, .. }));
            wasm::emit(&generator, entry, wasm::ResultKind { width, signed })?
        }
    };
    Ok(Compiled { image, trusted })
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
        let reference = FnRef(self.functions.len() as u32);
        self.functions.push(Function { body: Vec::new(), frame_size: 0 });
        self.instances.insert(instance.clone(), reference);
        self.queue.push(instance);
        reference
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

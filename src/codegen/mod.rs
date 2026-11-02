mod asm;
mod elf;
pub mod layout;
mod lower;
mod runtime;

use indexmap::IndexMap;

use crate::check::types::Types;
use crate::diagnostics::{Diagnostic, Result};
use crate::model::decls::*;
use crate::model::types::*;
use crate::program::loader::ModuleId;
use asm::{Asm, Label};

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Instance {
    pub id: FnId,
    pub bindings: Vec<(ParamId, GenericArg)>,
    pub self_type: Option<Type>,
}

pub struct Generator<'a> {
    pub program: &'a Program,
    pub types: Types<'a>,
    pub asm: Asm,
    instances: IndexMap<Instance, Label>,
    queue: Vec<Instance>,
    strings: Vec<(Label, Vec<u8>)>,
    pub runtime: runtime::Runtime,
}

pub fn compile(program: &Program) -> Result<Vec<u8>> {
    let main_module = program.roots.get("main").copied().ok_or_else(|| Diagnostic::unlocated("no program module"))?;
    let main = find_main(program, main_module)?;
    let mut asm = Asm::default();
    let runtime = runtime::Runtime::new(&mut asm);
    let mut generator = Generator { program, types: Types { program }, asm, instances: IndexMap::new(), queue: Vec::new(), strings: Vec::new(), runtime };
    let entry = generator.asm.position();
    let main_label = generator.instance(Instance { id: main, bindings: Vec::new(), self_type: None });
    generator.runtime.emit_start(&mut generator.asm, main_label);
    generator.runtime.emit_bodies(&mut generator.asm);
    while let Some(instance) = generator.queue.pop() {
        let label = generator.instances[&instance];
        generator.asm.bind(label);
        lower::lower_function(&mut generator, &instance)?;
    }
    for (label, bytes) in std::mem::take(&mut generator.strings) {
        generator.asm.align(8);
        generator.asm.bind(label);
        generator.asm.bytes(&bytes);
    }
    let code = generator.asm.finish(elf::code_address());
    Ok(elf::executable(&code, entry))
}

fn find_main(program: &Program, module: ModuleId) -> Result<FnId> {
    match program.namespaces[module.0 as usize].items.get("main") {
        Some(ItemRef::Fn(id)) => Ok(*id),
        _ => Err(Diagnostic::unlocated("the program module has no `main` function")),
    }
}

impl<'a> Generator<'a> {
    pub fn instance(&mut self, instance: Instance) -> Label {
        let instance = Instance { id: instance.id, bindings: instance.bindings.into_iter().map(|(p, a)| (p, erase_arg(a))).collect(), self_type: instance.self_type.map(|t| t.erase_places()) };
        if let Some(label) = self.instances.get(&instance) {
            return *label;
        }
        let label = self.asm.label();
        self.instances.insert(instance.clone(), label);
        self.queue.push(instance);
        label
    }

    pub fn string(&mut self, bytes: &[u8]) -> Label {
        let label = self.asm.label();
        self.strings.push((label, bytes.to_vec()));
        label
    }
}

fn erase_arg(arg: GenericArg) -> GenericArg {
    match arg {
        GenericArg::Type(ty) => GenericArg::Type(ty.erase_places()),
        GenericArg::Ideal(_) => GenericArg::Ideal(Place { root: PlaceRoot::Result, projections: Vec::new() }),
    }
}

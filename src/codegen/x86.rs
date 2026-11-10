use super::asm::{Asm, Label, Mem, Reg};
use super::elf;
use super::ir::{Cond, Function, Inst, Op, RETURN_SLOT, Width};
use super::Generator;
use crate::diagnostics::{Diagnostic, Result};

const SYSCALL_ARGS: [Reg; 6] = [Reg::Rdi, Reg::Rsi, Reg::Rdx, Reg::R10, Reg::R8, Reg::R9];
const CLONE_THREAD_FLAGS: i64 = 0x1350F00;
const THREAD_STACK: i64 = 256 << 20;

struct Emitter {
    asm: Asm,
    functions: Vec<Label>,
    data: Vec<Label>,
    panic: Label,
    epilogue: Label,
    loops: Vec<(Label, Label)>,
}

pub fn emit(generator: &Generator, main: super::ir::FnRef) -> Result<Vec<u8>> {
    let mut asm = Asm::default();
    let functions: Vec<Label> = generator.functions.iter().map(|_| asm.label()).collect();
    let data: Vec<Label> = generator.data.iter().map(|_| asm.label()).collect();
    let panic = asm.label();
    let message = asm.label();
    let epilogue = asm.label();
    let mut emitter = Emitter { asm, functions, data, panic, epilogue, loops: Vec::new() };
    let entry = emitter.asm.position();
    emitter.asm.mov_ri(Reg::Rax, elf::initial_stack_address() as i64);
    emitter.asm.store(Mem::new(Reg::Rax, 0), Reg::Rsp, Width::B8);
    emitter.asm.sub_ri(Reg::Rsp, 16);
    emitter.asm.mov_rr(Reg::Rdi, Reg::Rsp);
    emitter.asm.call(emitter.functions[main.0 as usize]);
    emitter.asm.load(Reg::Rdi, Mem::new(Reg::Rsp, 0), Width::B8, false);
    emitter.asm.mov_ri(Reg::Rax, 231);
    emitter.asm.syscall();
    emitter.asm.bind(panic);
    emitter.asm.mov_ri(Reg::Rdi, 2);
    emitter.asm.mov_label_address(Reg::Rsi, message);
    emitter.asm.mov_ri(Reg::Rdx, 17);
    emitter.asm.mov_ri(Reg::Rax, 1);
    emitter.asm.syscall();
    emitter.asm.mov_ri(Reg::Rdi, 101);
    emitter.asm.mov_ri(Reg::Rax, 231);
    emitter.asm.syscall();
    emitter.asm.bind(message);
    emitter.asm.bytes(b"evergreen: panic\n");
    let mapping = std::env::var_os("EVG_MAP").is_some();
    for (k, function) in generator.functions.iter().enumerate() {
        let label = emitter.functions[k];
        emitter.asm.bind(label);
        if mapping {
            let (instance, _) = generator.instances.get_index(k).expect("instance");
            let owner = instance.self_type.as_ref().map(|t| format!("{}::", generator.program.type_name(t))).unwrap_or_default();
            eprintln!("{:#x} {owner}{}", elf::code_address() as usize + emitter.asm.position(), generator.program.fn_decl(instance.id).name);
        }
        emitter.epilogue = emitter.asm.label();
        emitter.function(function)?;
    }
    for (k, blob) in generator.data.iter().enumerate() {
        emitter.asm.align(8);
        let label = emitter.data[k];
        emitter.asm.bind(label);
        emitter.asm.bytes(blob);
    }
    let code = emitter.asm.finish(elf::code_address());
    Ok(elf::executable(&code, entry))
}

impl Emitter {
    fn function(&mut self, function: &Function) -> Result<()> {
        let asm = &mut self.asm;
        asm.push(Reg::Rbp);
        asm.mov_rr(Reg::Rbp, Reg::Rsp);
        asm.sub_ri(Reg::Rsp, function.frame_size as i32);
        asm.store(Mem::new(Reg::Rbp, RETURN_SLOT), Reg::Rdi, Width::B8);
        self.body(&function.body)?;
        let asm = &mut self.asm;
        asm.bind(self.epilogue);
        asm.mov_rr(Reg::Rsp, Reg::Rbp);
        asm.pop(Reg::Rbp);
        asm.ret();
        Ok(())
    }

    fn body(&mut self, insts: &[Inst]) -> Result<()> {
        for inst in insts {
            self.inst(inst)?;
        }
        Ok(())
    }

    fn copy(&mut self, size: u32) {
        self.asm.mov_ri(Reg::Rcx, size as i64);
        self.asm.rep_movsb();
    }

    fn inst(&mut self, inst: &Inst) -> Result<()> {
        let asm = &mut self.asm;
        match inst {
            Inst::Const(value) => asm.mov_ri(Reg::Rax, *value),
            Inst::Data(blob) => asm.mov_label_address(Reg::Rax, self.data[blob.0 as usize]),
            Inst::Frame(offset) => asm.lea(Reg::Rax, Mem::new(Reg::Rbp, *offset)),
            Inst::Outgoing(offset) => asm.lea(Reg::Rax, Mem::new(Reg::Rsp, *offset)),
            Inst::AddConst(value) => asm.add_ri(Reg::Rax, *value as i32),
            Inst::Load { offset, width, signed } => asm.load(Reg::Rax, Mem::new(Reg::Rax, *offset), *width, *signed),
            Inst::LoadFrame { offset, width, signed } => asm.load(Reg::Rax, Mem::new(Reg::Rbp, *offset), *width, *signed),
            Inst::StoreFrame { offset, width } => asm.store(Mem::new(Reg::Rbp, *offset), Reg::Rax, *width),
            Inst::Store { width } => asm.store(Mem::new(Reg::Rax, 0), Reg::Rbx, *width),
            Inst::ToB => asm.mov_rr(Reg::Rbx, Reg::Rax),
            Inst::Swap => {
                asm.mov_rr(Reg::Rdx, Reg::Rax);
                asm.mov_rr(Reg::Rax, Reg::Rbx);
                asm.mov_rr(Reg::Rbx, Reg::Rdx);
            }
            Inst::Push => asm.push(Reg::Rax),
            Inst::Pop => asm.pop(Reg::Rbx),
            Inst::PopA => asm.pop(Reg::Rax),
            Inst::Binary(op) => match op {
                Op::Add => asm.add_rr(Reg::Rax, Reg::Rbx),
                Op::Sub => {
                    asm.mov_rr(Reg::Rdx, Reg::Rax);
                    asm.mov_rr(Reg::Rax, Reg::Rbx);
                    asm.sub_rr(Reg::Rax, Reg::Rdx);
                }
                Op::Mul => asm.imul_rr(Reg::Rax, Reg::Rbx),
                Op::Xor => asm.xor_rr(Reg::Rax, Reg::Rbx),
                Op::And => asm.and_rr(Reg::Rax, Reg::Rbx),
                Op::Or => asm.or_rr(Reg::Rax, Reg::Rbx),
                Op::Shl | Op::ShrSigned | Op::ShrUnsigned => {
                    asm.mov_rr(Reg::Rcx, Reg::Rax);
                    asm.mov_rr(Reg::Rax, Reg::Rbx);
                    asm.shift_cl(Reg::Rax, match op {
                        Op::Shl => 4,
                        Op::ShrUnsigned => 5,
                        _ => 7,
                    });
                }
                Op::DivSigned | Op::DivUnsigned | Op::RemSigned | Op::RemUnsigned => {
                    let signed = matches!(op, Op::DivSigned | Op::RemSigned);
                    asm.mov_rr(Reg::Rsi, Reg::Rax);
                    asm.mov_rr(Reg::Rax, Reg::Rbx);
                    asm.div_r(Reg::Rsi, signed);
                    if matches!(op, Op::RemSigned | Op::RemUnsigned) {
                        asm.mov_rr(Reg::Rax, Reg::Rdx);
                    }
                }
            },
            Inst::Compare(cond) => {
                asm.cmp_rr(Reg::Rbx, Reg::Rax);
                asm.setcc(*cond, Reg::Rax);
            }
            Inst::Neg => asm.neg(Reg::Rax),
            Inst::Copy(size) => {
                asm.mov_rr(Reg::Rdi, Reg::Rax);
                asm.mov_rr(Reg::Rsi, Reg::Rbx);
                self.copy(*size);
            }
            Inst::CopyN => {
                asm.mov_rr(Reg::Rdi, Reg::Rax);
                asm.mov_rr(Reg::Rsi, Reg::Rbx);
                asm.pop(Reg::Rcx);
                asm.rep_movsb();
            }
            Inst::CopyToFrame { offset, size } => {
                asm.mov_rr(Reg::Rsi, Reg::Rax);
                asm.lea(Reg::Rdi, Mem::new(Reg::Rbp, *offset));
                self.copy(*size);
            }
            Inst::CopyFromFrame { offset, size } => {
                asm.mov_rr(Reg::Rdi, Reg::Rax);
                asm.lea(Reg::Rsi, Mem::new(Reg::Rbp, *offset));
                self.copy(*size);
            }
            Inst::CopyToOutgoing { offset, size } => {
                asm.mov_rr(Reg::Rsi, Reg::Rax);
                asm.lea(Reg::Rdi, Mem::new(Reg::Rsp, *offset));
                self.copy(*size);
            }
            Inst::Reserve(size) => asm.sub_ri(Reg::Rsp, *size),
            Inst::Release(size) => asm.add_ri(Reg::Rsp, *size),
            Inst::Call(callee) => {
                asm.mov_rr(Reg::Rdi, Reg::Rax);
                asm.call(self.functions[callee.0 as usize]);
            }
            Inst::Syscall { number, slots } => {
                for (reg, slot) in SYSCALL_ARGS.iter().zip(slots) {
                    asm.load(*reg, Mem::new(Reg::Rbp, *slot), Width::B8, false);
                }
                asm.mov_ri(Reg::Rax, *number);
                asm.syscall();
            }
            Inst::Exchange => {
                asm.xchg_mem(Mem::new(Reg::Rax, 0), Reg::Rbx);
                asm.mov_rr(Reg::Rax, Reg::Rbx);
            }
            Inst::Spawn { entry, task, control } => {
                asm.xor_rr(Reg::Rdi, Reg::Rdi);
                asm.mov_ri(Reg::Rsi, THREAD_STACK);
                asm.mov_ri(Reg::Rdx, 3);
                asm.mov_ri(Reg::R10, 0x22);
                asm.mov_ri(Reg::R8, -1);
                asm.xor_rr(Reg::R9, Reg::R9);
                asm.mov_ri(Reg::Rax, 9);
                asm.syscall();
                asm.test_rr(Reg::Rax, Reg::Rax);
                asm.jcc(Cond::Lt, self.panic);
                asm.lea(Reg::Rsi, Mem::new(Reg::Rax, THREAD_STACK as i32 - 32));
                asm.store(Mem::new(Reg::Rsi, 16), Reg::Rax, Width::B8);
                asm.load(Reg::Rax, Mem::new(Reg::Rbp, *task), Width::B8, false);
                asm.store(Mem::new(Reg::Rsi, 0), Reg::Rax, Width::B8);
                asm.load(Reg::Rdx, Mem::new(Reg::Rbp, *control), Width::B8, false);
                asm.mov_rr(Reg::R10, Reg::Rdx);
                asm.xor_rr(Reg::R8, Reg::R8);
                asm.mov_ri(Reg::Rdi, CLONE_THREAD_FLAGS);
                asm.mov_ri(Reg::Rax, 56);
                asm.syscall();
                let parent = asm.label();
                asm.test_rr(Reg::Rax, Reg::Rax);
                asm.jcc(Cond::Ne, parent);
                asm.lea(Reg::Rdi, Mem::new(Reg::Rsp, 8));
                asm.call(self.functions[entry.0 as usize]);
                asm.load(Reg::Rdi, Mem::new(Reg::Rsp, 16), Width::B8, false);
                asm.mov_ri(Reg::Rsi, THREAD_STACK);
                asm.mov_ri(Reg::Rax, 11);
                asm.syscall();
                asm.xor_rr(Reg::Rdi, Reg::Rdi);
                asm.mov_ri(Reg::Rax, 60);
                asm.syscall();
                asm.bind(parent);
            }
            Inst::Host { .. } => return Err(Diagnostic::unlocated("host operations are only available on wasm32")),
            Inst::Panic => asm.call(self.panic),
            Inst::If { then, otherwise } => {
                let else_label = asm.label();
                let end = asm.label();
                asm.test_rr(Reg::Rax, Reg::Rax);
                asm.jcc(Cond::Eq, else_label);
                self.body(then)?;
                self.asm.jmp(end);
                self.asm.bind(else_label);
                self.body(otherwise)?;
                self.asm.bind(end);
            }
            Inst::Loop { condition, body } => {
                let top = asm.label();
                let end = asm.label();
                asm.bind(top);
                self.body(condition)?;
                self.asm.test_rr(Reg::Rax, Reg::Rax);
                self.asm.jcc(Cond::Eq, end);
                self.loops.push((top, end));
                self.body(body)?;
                self.loops.pop();
                self.asm.jmp(top);
                self.asm.bind(end);
            }
            Inst::Break => asm.jmp(self.loops.last().expect("loop").1),
            Inst::Continue => asm.jmp(self.loops.last().expect("loop").0),
            Inst::Return => asm.jmp(self.epilogue),
        }
        Ok(())
    }
}

pub fn syscall(name: &str) -> Option<(i64, &'static [usize])> {
    match name {
        "read" => Some((0, &[0, 1, 3])),
        "write" => Some((1, &[0, 1, 2])),
        "open" => Some((2, &[0, 1, 2])),
        "close" => Some((3, &[0])),
        "mmap" => Some((9, &[0, 1, 2, 3, 4, 5])),
        "munmap" => Some((11, &[0, 1])),
        "exit" => Some((60, &[0])),
        "unlink" => Some((87, &[0])),
        "futex" => Some((202, &[0, 1, 2, 3, 4, 5])),
        "sched_getaffinity" => Some((204, &[0, 1, 2])),
        "getdents64" => Some((217, &[0, 1, 3])),
        _ => None,
    }
}

use super::asm::{Asm, Label, Mem, Reg, Width};

pub struct Runtime {
    pub panic: Label,
    panic_message: Label,
}

impl Runtime {
    pub fn new(asm: &mut Asm) -> Self {
        Runtime { panic: asm.label(), panic_message: asm.label() }
    }

    pub fn emit_bodies(&self, asm: &mut Asm) {
        asm.bind(self.panic);
        asm.mov_ri(Reg::Rdi, 2);
        asm.mov_label_address(Reg::Rsi, self.panic_message);
        asm.mov_ri(Reg::Rdx, 17);
        asm.mov_ri(Reg::Rax, 1);
        asm.syscall();
        asm.mov_ri(Reg::Rdi, 101);
        asm.mov_ri(Reg::Rax, 60);
        asm.syscall();
        asm.bind(self.panic_message);
        asm.bytes(b"evergreen: panic\n");
    }

    pub fn emit_start(&self, asm: &mut Asm, main: Label) {
        asm.sub_ri(Reg::Rsp, 16);
        asm.mov_rr(Reg::Rdi, Reg::Rsp);
        asm.call(main);
        asm.load(Reg::Rdi, Mem::new(Reg::Rsp, 0), Width::B8, false);
        asm.mov_ri(Reg::Rax, 60);
        asm.syscall();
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
        _ => None,
    }
}

pub const SYSCALL_ARGS: [Reg; 6] = [Reg::Rdi, Reg::Rsi, Reg::Rdx, Reg::R10, Reg::R8, Reg::R9];

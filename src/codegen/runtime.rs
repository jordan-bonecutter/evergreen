use super::asm::{Asm, Cond, Label, Mem, Reg, Width};

pub struct Runtime {
    pub panic: Label,
    pub alloc: Label,
    pub free: Label,
    pub realloc: Label,
    heap: Label,
    free_lists: Label,
    panic_message: Label,
}

const HEAP_SIZE: i64 = 1 << 36;
const HEADER: i32 = 16;
const SMALLEST_CLASS: i64 = 5;
const CLASS_COUNT: usize = 64;

impl Runtime {
    pub fn new(asm: &mut Asm) -> Self {
        Runtime { panic: asm.label(), alloc: asm.label(), free: asm.label(), realloc: asm.label(), heap: asm.label(), free_lists: asm.label(), panic_message: asm.label() }
    }

    pub fn emit_bodies(&self, asm: &mut Asm) {
        self.emit_panic(asm);
        self.emit_alloc(asm);
        self.emit_free(asm);
        self.emit_realloc(asm);
        asm.align(8);
        asm.bind(self.heap);
        asm.bytes(&[0; 16]);
        asm.bind(self.free_lists);
        asm.bytes(&[0; CLASS_COUNT * 8]);
        asm.bind(self.panic_message);
        asm.bytes(b"evergreen: panic\n");
    }

    fn emit_panic(&self, asm: &mut Asm) {
        asm.bind(self.panic);
        asm.mov_ri(Reg::Rdi, 2);
        asm.mov_label_address(Reg::Rsi, self.panic_message);
        asm.mov_ri(Reg::Rdx, 17);
        asm.mov_ri(Reg::Rax, 1);
        asm.syscall();
        asm.mov_ri(Reg::Rdi, 101);
        asm.mov_ri(Reg::Rax, 60);
        asm.syscall();
    }

    fn emit_class_of_size(asm: &mut Asm) {
        asm.add_ri(Reg::Rax, HEADER);
        asm.mov_ri(Reg::Rcx, 1 << SMALLEST_CLASS);
        asm.mov_ri(Reg::Rdx, SMALLEST_CLASS);
        let grow = asm.label();
        let done = asm.label();
        asm.bind(grow);
        asm.cmp_rr(Reg::Rax, Reg::Rcx);
        asm.jcc(Cond::BelowEq, done);
        asm.add_rr(Reg::Rcx, Reg::Rcx);
        asm.add_ri(Reg::Rdx, 1);
        asm.jmp(grow);
        asm.bind(done);
    }

    fn emit_free_list_address(&self, asm: &mut Asm) {
        asm.mov_rr(Reg::R8, Reg::Rdx);
        asm.add_rr(Reg::R8, Reg::R8);
        asm.add_rr(Reg::R8, Reg::R8);
        asm.add_rr(Reg::R8, Reg::R8);
        asm.mov_label_address(Reg::Rsi, self.free_lists);
        asm.add_rr(Reg::Rsi, Reg::R8);
    }

    fn emit_alloc(&self, asm: &mut Asm) {
        asm.bind(self.alloc);
        Self::emit_class_of_size(asm);
        self.emit_free_list_address(asm);
        asm.load(Reg::Rax, Mem::new(Reg::Rsi, 0), Width::B8, false);
        let bump = asm.label();
        asm.test_rr(Reg::Rax, Reg::Rax);
        asm.jcc(Cond::Eq, bump);
        asm.load(Reg::Rbx, Mem::new(Reg::Rax, HEADER), Width::B8, false);
        asm.store(Mem::new(Reg::Rsi, 0), Reg::Rbx, Width::B8);
        asm.add_ri(Reg::Rax, HEADER);
        asm.ret();
        asm.bind(bump);
        asm.mov_label_address(Reg::Rbx, self.heap);
        asm.load(Reg::Rax, Mem::new(Reg::Rbx, 0), Width::B8, false);
        let initialized = asm.label();
        asm.test_rr(Reg::Rax, Reg::Rax);
        asm.jcc(Cond::Ne, initialized);
        asm.push(Reg::Rcx);
        asm.push(Reg::Rdx);
        asm.mov_ri(Reg::Rdi, 0);
        asm.mov_ri(Reg::Rsi, HEAP_SIZE);
        asm.mov_ri(Reg::Rdx, 3);
        asm.mov_ri(Reg::R10, 0x22 | 0x4000);
        asm.mov_ri(Reg::R8, -1);
        asm.mov_ri(Reg::R9, 0);
        asm.mov_ri(Reg::Rax, 9);
        asm.syscall();
        asm.pop(Reg::Rdx);
        asm.pop(Reg::Rcx);
        asm.cmp_ri(Reg::Rax, 0);
        asm.jcc(Cond::Lt, self.panic);
        asm.store(Mem::new(Reg::Rbx, 0), Reg::Rax, Width::B8);
        asm.mov_rr(Reg::Rsi, Reg::Rax);
        asm.mov_ri(Reg::Rdi, HEAP_SIZE);
        asm.add_rr(Reg::Rsi, Reg::Rdi);
        asm.store(Mem::new(Reg::Rbx, 8), Reg::Rsi, Width::B8);
        asm.bind(initialized);
        asm.mov_rr(Reg::Rsi, Reg::Rax);
        asm.add_rr(Reg::Rsi, Reg::Rcx);
        asm.load(Reg::Rdi, Mem::new(Reg::Rbx, 8), Width::B8, false);
        asm.cmp_rr(Reg::Rsi, Reg::Rdi);
        asm.jcc(Cond::Above, self.panic);
        asm.store(Mem::new(Reg::Rbx, 0), Reg::Rsi, Width::B8);
        asm.store(Mem::new(Reg::Rax, 0), Reg::Rdx, Width::B8);
        asm.store(Mem::new(Reg::Rax, 8), Reg::Rcx, Width::B8);
        asm.add_ri(Reg::Rax, HEADER);
        asm.ret();
    }

    fn emit_free(&self, asm: &mut Asm) {
        asm.bind(self.free);
        asm.sub_ri(Reg::Rdi, HEADER);
        asm.load(Reg::Rdx, Mem::new(Reg::Rdi, 0), Width::B8, false);
        self.emit_free_list_address(asm);
        asm.load(Reg::Rax, Mem::new(Reg::Rsi, 0), Width::B8, false);
        asm.store(Mem::new(Reg::Rdi, HEADER), Reg::Rax, Width::B8);
        asm.store(Mem::new(Reg::Rsi, 0), Reg::Rdi, Width::B8);
        asm.ret();
    }

    fn emit_realloc(&self, asm: &mut Asm) {
        asm.bind(self.realloc);
        Self::emit_class_of_size(asm);
        asm.load(Reg::Rsi, Mem::new(Reg::Rdi, -HEADER), Width::B8, false);
        let grow = asm.label();
        asm.cmp_rr(Reg::Rdx, Reg::Rsi);
        asm.jcc(Cond::Ne, grow);
        asm.mov_rr(Reg::Rax, Reg::Rdi);
        asm.ret();
        asm.bind(grow);
        asm.sub_ri(Reg::Rax, HEADER);
        asm.push(Reg::Rdi);
        asm.call(self.alloc);
        asm.pop(Reg::Rsi);
        asm.push(Reg::Rsi);
        asm.push(Reg::Rax);
        asm.mov_rr(Reg::Rdi, Reg::Rax);
        asm.load(Reg::Rcx, Mem::new(Reg::Rsi, 8 - HEADER), Width::B8, false);
        asm.sub_ri(Reg::Rcx, HEADER);
        asm.rep_movsb();
        asm.pop(Reg::Rax);
        asm.pop(Reg::Rdi);
        asm.push(Reg::Rax);
        asm.call(self.free);
        asm.pop(Reg::Rax);
        asm.ret();
    }
}

pub fn emit_start(asm: &mut Asm, main: Label) {
    asm.sub_ri(Reg::Rsp, 16);
    asm.mov_rr(Reg::Rdi, Reg::Rsp);
    asm.call(main);
    asm.load(Reg::Rdi, Mem::new(Reg::Rsp, 0), Width::B8, false);
    asm.mov_ri(Reg::Rax, 60);
    asm.syscall();
}

pub fn syscall_number(name: &str) -> Option<(i64, usize)> {
    match name {
        "write" => Some((1, 3)),
        "exit" => Some((60, 1)),
        "mmap" => Some((9, 6)),
        "munmap" => Some((11, 2)),
        _ => None,
    }
}

pub const SYSCALL_ARGS: [Reg; 6] = [Reg::Rdi, Reg::Rsi, Reg::Rdx, Reg::R10, Reg::R8, Reg::R9];

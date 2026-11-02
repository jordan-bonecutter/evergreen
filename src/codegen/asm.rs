#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reg {
    Rax = 0,
    Rcx = 1,
    Rdx = 2,
    Rbx = 3,
    Rsp = 4,
    Rbp = 5,
    Rsi = 6,
    Rdi = 7,
    R8 = 8,
    R9 = 9,
    R10 = 10,
    R11 = 11,
}

#[derive(Debug, Clone, Copy)]
pub struct Mem {
    pub base: Reg,
    pub disp: i32,
}

impl Mem {
    pub fn new(base: Reg, disp: i32) -> Self {
        Mem { base, disp }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cond {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Below,
    BelowEq,
    Above,
    AboveEq,
}

impl Cond {
    fn code(self) -> u8 {
        match self {
            Cond::Eq => 0x4,
            Cond::Ne => 0x5,
            Cond::Lt => 0xC,
            Cond::Le => 0xE,
            Cond::Gt => 0xF,
            Cond::Ge => 0xD,
            Cond::Below => 0x2,
            Cond::BelowEq => 0x6,
            Cond::Above => 0x7,
            Cond::AboveEq => 0x3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Label(pub u32);

enum Fixup {
    Rel32 { at: usize, label: Label },
    Abs64 { at: usize, label: Label },
}

#[derive(Default)]
pub struct Asm {
    pub code: Vec<u8>,
    labels: Vec<Option<usize>>,
    fixups: Vec<Fixup>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Width {
    B1,
    B2,
    B4,
    B8,
}

impl Width {
    pub fn of_size(size: u32) -> Option<Width> {
        match size {
            1 => Some(Width::B1),
            2 => Some(Width::B2),
            4 => Some(Width::B4),
            8 => Some(Width::B8),
            _ => None,
        }
    }
}

impl Asm {
    pub fn label(&mut self) -> Label {
        self.labels.push(None);
        Label(self.labels.len() as u32 - 1)
    }

    pub fn bind(&mut self, label: Label) {
        self.labels[label.0 as usize] = Some(self.code.len());
    }

    pub fn position(&self) -> usize {
        self.code.len()
    }

    fn rex(&mut self, w: bool, reg: u8, rm: u8) {
        let value = 0x40 | (w as u8) << 3 | ((reg >> 3) & 1) << 2 | (rm >> 3) & 1;
        if value != 0x40 {
            self.code.push(value);
        }
    }

    fn rex_always(&mut self, w: bool, reg: u8, rm: u8) {
        self.code.push(0x40 | (w as u8) << 3 | ((reg >> 3) & 1) << 2 | (rm >> 3) & 1);
    }

    fn modrm_mem(&mut self, reg: u8, mem: Mem) {
        let base = mem.base as u8;
        self.code.push(0x80 | (reg & 7) << 3 | base & 7);
        if base & 7 == 4 {
            self.code.push(0x24);
        }
        self.code.extend_from_slice(&mem.disp.to_le_bytes());
    }

    fn modrm_reg(&mut self, reg: u8, rm: u8) {
        self.code.push(0xC0 | (reg & 7) << 3 | rm & 7);
    }

    pub fn mov_ri(&mut self, dst: Reg, value: i64) {
        if value >= 0 && value <= u32::MAX as i64 {
            self.rex(false, 0, dst as u8);
            self.code.push(0xB8 | (dst as u8 & 7));
            self.code.extend_from_slice(&(value as u32).to_le_bytes());
        } else if value >= i32::MIN as i64 && value <= i32::MAX as i64 {
            self.rex_always(true, 0, dst as u8);
            self.code.push(0xC7);
            self.modrm_reg(0, dst as u8);
            self.code.extend_from_slice(&(value as i32).to_le_bytes());
        } else {
            self.rex_always(true, 0, dst as u8);
            self.code.push(0xB8 | (dst as u8 & 7));
            self.code.extend_from_slice(&value.to_le_bytes());
        }
    }

    pub fn mov_rr(&mut self, dst: Reg, src: Reg) {
        self.rex_always(true, src as u8, dst as u8);
        self.code.push(0x89);
        self.modrm_reg(src as u8, dst as u8);
    }

    pub fn load(&mut self, dst: Reg, mem: Mem, width: Width, signed: bool) {
        match (width, signed) {
            (Width::B8, _) => {
                self.rex_always(true, dst as u8, mem.base as u8);
                self.code.push(0x8B);
            }
            (Width::B4, false) => {
                self.rex(false, dst as u8, mem.base as u8);
                self.code.push(0x8B);
            }
            (Width::B4, true) => {
                self.rex_always(true, dst as u8, mem.base as u8);
                self.code.push(0x63);
            }
            (Width::B2, false) => {
                self.rex(false, dst as u8, mem.base as u8);
                self.code.extend_from_slice(&[0x0F, 0xB7]);
            }
            (Width::B2, true) => {
                self.rex_always(true, dst as u8, mem.base as u8);
                self.code.extend_from_slice(&[0x0F, 0xBF]);
            }
            (Width::B1, false) => {
                self.rex(false, dst as u8, mem.base as u8);
                self.code.extend_from_slice(&[0x0F, 0xB6]);
            }
            (Width::B1, true) => {
                self.rex_always(true, dst as u8, mem.base as u8);
                self.code.extend_from_slice(&[0x0F, 0xBE]);
            }
        }
        self.modrm_mem(dst as u8, mem);
    }

    pub fn store(&mut self, mem: Mem, src: Reg, width: Width) {
        match width {
            Width::B8 => {
                self.rex_always(true, src as u8, mem.base as u8);
                self.code.push(0x89);
            }
            Width::B4 => {
                self.rex(false, src as u8, mem.base as u8);
                self.code.push(0x89);
            }
            Width::B2 => {
                self.code.push(0x66);
                self.rex(false, src as u8, mem.base as u8);
                self.code.push(0x89);
            }
            Width::B1 => {
                self.rex_always(false, src as u8, mem.base as u8);
                self.code.push(0x88);
            }
        }
        self.modrm_mem(src as u8, mem);
    }

    pub fn lea(&mut self, dst: Reg, mem: Mem) {
        self.rex_always(true, dst as u8, mem.base as u8);
        self.code.push(0x8D);
        self.modrm_mem(dst as u8, mem);
    }

    fn alu_rr(&mut self, opcode: u8, dst: Reg, src: Reg) {
        self.rex_always(true, src as u8, dst as u8);
        self.code.push(opcode);
        self.modrm_reg(src as u8, dst as u8);
    }

    pub fn add_rr(&mut self, dst: Reg, src: Reg) {
        self.alu_rr(0x01, dst, src);
    }

    pub fn sub_rr(&mut self, dst: Reg, src: Reg) {
        self.alu_rr(0x29, dst, src);
    }

    pub fn and_rr(&mut self, dst: Reg, src: Reg) {
        self.alu_rr(0x21, dst, src);
    }

    pub fn or_rr(&mut self, dst: Reg, src: Reg) {
        self.alu_rr(0x09, dst, src);
    }

    pub fn xor_rr(&mut self, dst: Reg, src: Reg) {
        self.alu_rr(0x31, dst, src);
    }

    pub fn cmp_rr(&mut self, left: Reg, right: Reg) {
        self.alu_rr(0x39, left, right);
    }

    pub fn test_rr(&mut self, left: Reg, right: Reg) {
        self.alu_rr(0x85, left, right);
    }

    pub fn imul_rr(&mut self, dst: Reg, src: Reg) {
        self.rex_always(true, dst as u8, src as u8);
        self.code.extend_from_slice(&[0x0F, 0xAF]);
        self.modrm_reg(dst as u8, src as u8);
    }

    pub fn div_r(&mut self, divisor: Reg, signed: bool) {
        if signed {
            self.code.extend_from_slice(&[0x48, 0x99]);
        } else {
            self.xor_rr32(Reg::Rdx, Reg::Rdx);
        }
        self.rex_always(true, 0, divisor as u8);
        self.code.push(0xF7);
        self.modrm_reg(if signed { 7 } else { 6 }, divisor as u8);
    }

    fn xor_rr32(&mut self, dst: Reg, src: Reg) {
        self.rex(false, src as u8, dst as u8);
        self.code.push(0x31);
        self.modrm_reg(src as u8, dst as u8);
    }

    pub fn neg(&mut self, reg: Reg) {
        self.rex_always(true, 0, reg as u8);
        self.code.push(0xF7);
        self.modrm_reg(3, reg as u8);
    }

    pub fn add_ri(&mut self, dst: Reg, value: i32) {
        self.rex_always(true, 0, dst as u8);
        self.code.push(0x81);
        self.modrm_reg(0, dst as u8);
        self.code.extend_from_slice(&value.to_le_bytes());
    }

    pub fn sub_ri(&mut self, dst: Reg, value: i32) {
        self.rex_always(true, 0, dst as u8);
        self.code.push(0x81);
        self.modrm_reg(5, dst as u8);
        self.code.extend_from_slice(&value.to_le_bytes());
    }

    pub fn cmp_ri(&mut self, reg: Reg, value: i32) {
        self.rex_always(true, 0, reg as u8);
        self.code.push(0x81);
        self.modrm_reg(7, reg as u8);
        self.code.extend_from_slice(&value.to_le_bytes());
    }

    pub fn setcc(&mut self, cond: Cond, dst: Reg) {
        self.rex_always(false, 0, dst as u8);
        self.code.extend_from_slice(&[0x0F, 0x90 | cond.code()]);
        self.modrm_reg(0, dst as u8);
        self.rex(false, dst as u8, dst as u8);
        self.code.extend_from_slice(&[0x0F, 0xB6]);
        self.modrm_reg(dst as u8, dst as u8);
    }

    pub fn push(&mut self, reg: Reg) {
        self.rex(false, 0, reg as u8);
        self.code.push(0x50 | (reg as u8 & 7));
    }

    pub fn pop(&mut self, reg: Reg) {
        self.rex(false, 0, reg as u8);
        self.code.push(0x58 | (reg as u8 & 7));
    }

    pub fn ret(&mut self) {
        self.code.push(0xC3);
    }

    pub fn rep_movsb(&mut self) {
        self.code.extend_from_slice(&[0xF3, 0xA4]);
    }

    pub fn syscall(&mut self) {
        self.code.extend_from_slice(&[0x0F, 0x05]);
    }

    pub fn jmp(&mut self, label: Label) {
        self.code.push(0xE9);
        self.rel32(label);
    }

    pub fn jcc(&mut self, cond: Cond, label: Label) {
        self.code.extend_from_slice(&[0x0F, 0x80 | cond.code()]);
        self.rel32(label);
    }

    pub fn call(&mut self, label: Label) {
        self.code.push(0xE8);
        self.rel32(label);
    }

    pub fn mov_label_address(&mut self, dst: Reg, label: Label) {
        self.rex_always(true, 0, dst as u8);
        self.code.push(0xB8 | (dst as u8 & 7));
        self.fixups.push(Fixup::Abs64 { at: self.code.len(), label });
        self.code.extend_from_slice(&[0; 8]);
    }

    fn rel32(&mut self, label: Label) {
        self.fixups.push(Fixup::Rel32 { at: self.code.len(), label });
        self.code.extend_from_slice(&[0; 4]);
    }

    pub fn bytes(&mut self, data: &[u8]) {
        self.code.extend_from_slice(data);
    }

    pub fn align(&mut self, alignment: usize) {
        while self.code.len() % alignment != 0 {
            self.code.push(0);
        }
    }

    pub fn finish(mut self, base_address: u64) -> Vec<u8> {
        for fixup in std::mem::take(&mut self.fixups) {
            match fixup {
                Fixup::Rel32 { at, label } => {
                    let target = self.labels[label.0 as usize].expect("label bound");
                    let rel = target as i64 - (at as i64 + 4);
                    self.code[at..at + 4].copy_from_slice(&(rel as i32).to_le_bytes());
                }
                Fixup::Abs64 { at, label } => {
                    let target = self.labels[label.0 as usize].expect("label bound");
                    self.code[at..at + 8].copy_from_slice(&(base_address + target as u64).to_le_bytes());
                }
            }
        }
        self.code
    }
}

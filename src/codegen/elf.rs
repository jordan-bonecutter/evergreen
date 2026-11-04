pub const BASE_ADDRESS: u64 = 0x400000;
const CODE_OFFSET: u64 = 0x2000;

pub fn executable(code: &[u8], entry_offset: usize) -> Vec<u8> {
    let image_size = CODE_OFFSET + code.len() as u64;
    let entry = BASE_ADDRESS + CODE_OFFSET + entry_offset as u64;
    let mut out = Vec::with_capacity(image_size as usize);
    out.extend_from_slice(&[0x7F, b'E', b'L', b'F', 2, 1, 1, 0]);
    out.extend_from_slice(&[0; 8]);
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&0x3Eu16.to_le_bytes());
    out.extend_from_slice(&1u32.to_le_bytes());
    out.extend_from_slice(&entry.to_le_bytes());
    out.extend_from_slice(&64u64.to_le_bytes());
    out.extend_from_slice(&0u64.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&64u16.to_le_bytes());
    out.extend_from_slice(&56u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&64u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&1u32.to_le_bytes());
    out.extend_from_slice(&7u32.to_le_bytes());
    out.extend_from_slice(&0u64.to_le_bytes());
    out.extend_from_slice(&BASE_ADDRESS.to_le_bytes());
    out.extend_from_slice(&BASE_ADDRESS.to_le_bytes());
    out.extend_from_slice(&image_size.to_le_bytes());
    out.extend_from_slice(&image_size.to_le_bytes());
    out.extend_from_slice(&0x1000u64.to_le_bytes());
    out.resize(CODE_OFFSET as usize, 0);
    out.extend_from_slice(code);
    out
}

pub fn code_address() -> u64 {
    BASE_ADDRESS + CODE_OFFSET
}

pub fn initial_stack_address() -> u64 {
    BASE_ADDRESS + 0x1400
}

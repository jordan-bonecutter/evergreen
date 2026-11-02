use std::cell::RefCell;

use evergreen::web::{MAX_SOURCE, compile};

#[derive(Default)]
struct Buffers {
    source: Vec<u8>,
    metadata: Vec<u8>,
    module: Vec<u8>,
}

thread_local! { static BUFFERS: RefCell<Buffers> = RefCell::new(Buffers::default()); }

#[unsafe(no_mangle)]
pub extern "C" fn evg_source_resize(length: u32) -> *mut u8 {
    if length as usize > MAX_SOURCE {
        return std::ptr::null_mut();
    }
    BUFFERS.with_borrow_mut(|buffers| {
        buffers.source.resize(length as usize, 0);
        buffers.source.as_mut_ptr()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn evg_compile() {
    BUFFERS.with_borrow_mut(|buffers| {
        let (metadata, module) = match std::str::from_utf8(&buffers.source) {
            Ok(source) => compile(source),
            Err(_) => ("{\"ok\":false,\"stage\":\"verify\",\"error\":\"Source must be valid UTF-8\"}".into(), Vec::new()),
        };
        buffers.metadata = metadata.into_bytes();
        buffers.module = module;
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn evg_metadata_ptr() -> *const u8 {
    BUFFERS.with_borrow(|buffers| buffers.metadata.as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn evg_metadata_len() -> u32 {
    BUFFERS.with_borrow(|buffers| buffers.metadata.len() as u32)
}

#[unsafe(no_mangle)]
pub extern "C" fn evg_module_ptr() -> *const u8 {
    BUFFERS.with_borrow(|buffers| buffers.module.as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn evg_module_len() -> u32 {
    BUFFERS.with_borrow(|buffers| buffers.module.len() as u32)
}

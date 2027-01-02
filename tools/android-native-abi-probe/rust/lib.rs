use std::slice;

extern "C" { fn getuid() -> u32; }

#[no_mangle]
pub extern "C" fn native_probe_rust_uid() -> u32 {
    unsafe { getuid() }
}

/// This test-only FFI operates on a bounded, borrowed pipe scratch buffer.
/// Caller retains ownership; no pointers are retained.
#[no_mangle]
pub extern "C" fn native_probe_rust_transform(ptr: *mut u8, n: usize) -> u32 {
    if ptr.is_null() || n == 0 || n > 64 { return 0; }
    let bytes = unsafe { slice::from_raw_parts_mut(ptr, n) };
    for byte in bytes { *byte = byte.wrapping_add(17); }
    n as u32
}

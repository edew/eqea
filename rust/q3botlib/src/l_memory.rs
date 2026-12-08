//! l_memory.c without MEMORYMANEGER (as the engine builds it): every block
//! comes from the engine through botimport.GetMemory / HunkAlloc, behind a
//! 16-byte header holding MEM_ID or HUNK_ID. The header is the size of the
//! tree's `memheader_t` (a union with a long double), so the memory after
//! it keeps the 16-byte alignment `script_t`'s long double needs, and the
//! engine sees the same request sizes as from the C.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_int, c_ulong, c_void};

use crate::shared::*;

const MEM_ID: c_ulong = 0x12345678;
const HUNK_ID: c_ulong = 0x87654321;
const MEM_HEADER_SIZE: usize = std::mem::size_of::<memheader_t>();

#[no_mangle]
pub static mut allocatedmemory: c_int = 0;
#[no_mangle]
pub static mut totalmemorysize: c_int = 0;
#[no_mangle]
pub static mut numblocks: c_int = 0;

#[no_mangle]
pub unsafe extern "C" fn GetMemory(size: c_ulong) -> *mut c_void {
    let ptr = (botimport.GetMemory.unwrap())((size as usize + MEM_HEADER_SIZE) as c_int);
    if ptr.is_null() {
        return null_mut();
    }
    let memid = ptr as *mut c_ulong;
    *memid = MEM_ID;
    (ptr as *mut u8).add(MEM_HEADER_SIZE) as *mut c_void
}

#[no_mangle]
pub unsafe extern "C" fn GetClearedMemory(size: c_ulong) -> *mut c_void {
    let ptr = GetMemory(size);
    std::ptr::write_bytes(ptr as *mut u8, 0, size as usize);
    ptr
}

#[no_mangle]
pub unsafe extern "C" fn GetHunkMemory(size: c_ulong) -> *mut c_void {
    let ptr = (botimport.HunkAlloc.unwrap())((size as usize + MEM_HEADER_SIZE) as c_int);
    if ptr.is_null() {
        return null_mut();
    }
    let memid = ptr as *mut c_ulong;
    *memid = HUNK_ID;
    (ptr as *mut u8).add(MEM_HEADER_SIZE) as *mut c_void
}

#[no_mangle]
pub unsafe extern "C" fn GetClearedHunkMemory(size: c_ulong) -> *mut c_void {
    let ptr = GetHunkMemory(size);
    std::ptr::write_bytes(ptr as *mut u8, 0, size as usize);
    ptr
}

#[no_mangle]
pub unsafe extern "C" fn FreeMemory(ptr: *mut c_void) {
    let memid = (ptr as *mut u8).sub(MEM_HEADER_SIZE) as *mut c_ulong;
    if *memid == MEM_ID {
        (botimport.FreeMemory.unwrap())(memid as *mut c_void);
    }
}

#[no_mangle]
pub unsafe extern "C" fn AvailableMemory() -> c_int {
    (botimport.AvailableMemory.unwrap())()
}

#[no_mangle]
pub extern "C" fn PrintUsedMemorySize() {}

#[no_mangle]
pub extern "C" fn PrintMemoryLabels() {}

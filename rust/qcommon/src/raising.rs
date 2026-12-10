//! The engine functions the renderer and the platform call through
//! refimport_t or by name: C-ABI wrappers that raise the error the engine
//! function returns.

use crate::host::DrawPoly;
use crate::sys::{cvar_t, ha_pref};
use core::ffi::{c_char, c_int, c_void};
use q3shared::error::OrRaise;

#[export_name = "Z_Free"]
pub unsafe extern "C-unwind" fn z_free(ptr: *mut c_void) {
    crate::common::Z_Free(ptr).or_raise()
}

#[export_name = "Cvar_Get"]
pub unsafe extern "C-unwind" fn cvar_get(name: *const c_char, value: *const c_char, flags: c_int) -> *mut cvar_t {
    crate::cvar::Cvar_Get(name, value, flags).or_raise()
}

pub unsafe extern "C-unwind" fn hunk_alloc(size: c_int, preference: ha_pref) -> *mut c_void {
    crate::common::Hunk_Alloc(size, preference).or_raise()
}

pub unsafe extern "C-unwind" fn hunk_allocate_temp_memory(size: c_int) -> *mut c_void {
    crate::common::Hunk_AllocateTempMemory(size).or_raise()
}

pub unsafe extern "C-unwind" fn hunk_free_temp_memory(buf: *mut c_void) {
    crate::common::Hunk_FreeTempMemory(buf).or_raise()
}

pub unsafe extern "C-unwind" fn fs_read_file(qpath: *const c_char, buffer: *mut *mut c_void) -> c_int {
    crate::files::FS_ReadFile(qpath, buffer).or_raise()
}

pub unsafe extern "C-unwind" fn fs_free_file(buffer: *mut c_void) {
    crate::files::FS_FreeFile(buffer).or_raise()
}

pub unsafe extern "C-unwind" fn fs_write_file(qpath: *const c_char, buffer: *const c_void, size: c_int) {
    crate::files::FS_WriteFile(qpath, buffer, size).or_raise()
}

pub unsafe extern "C-unwind" fn fs_file_is_in_pak(filename: *const c_char, checksum: *mut c_int) -> c_int {
    crate::files::FS_FileIsInPAK(filename, checksum).or_raise()
}

#[export_name = "Z_Malloc"]
pub unsafe extern "C-unwind" fn z_malloc(size: c_int) -> *mut c_void {
    crate::common::Z_Malloc(size).or_raise()
}

#[export_name = "CopyString"]
pub unsafe extern "C-unwind" fn copy_string(s: *const c_char) -> *mut c_char {
    crate::common::CopyString(s).or_raise()
}

#[export_name = "Cvar_Set"]
pub unsafe extern "C-unwind" fn cvar_set(name: *const c_char, value: *const c_char) {
    crate::cvar::Cvar_Set(name, value).or_raise()
}

#[export_name = "Cvar_SetValue"]
pub unsafe extern "C-unwind" fn cvar_set_value(name: *const c_char, value: f32) {
    crate::cvar::Cvar_SetValue(name, value).or_raise()
}

pub unsafe extern "C-unwind" fn fs_list_files(
    path: *const c_char,
    extension: *const c_char,
    numfiles: *mut c_int,
) -> *mut *mut c_char {
    crate::files::FS_ListFiles(path, extension, numfiles).or_raise()
}

pub unsafe extern "C-unwind" fn fs_free_file_list(list: *mut *mut c_char) {
    crate::files::FS_FreeFileList(list).or_raise()
}

pub unsafe extern "C-unwind" fn cm_draw_debug_surface(draw_poly: DrawPoly) {
    crate::cm::patch::CM_DrawDebugSurface(draw_poly).or_raise()
}

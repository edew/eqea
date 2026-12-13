//! The engine functions the renderer and the platform call through
//! refimport_t or by name: wrappers that raise the error the engine
//! function returns.

use crate::host::DrawPoly;
use q3shared::cvar::CvarRef;
use q3shared::error::OrRaise;
use std::ffi::{c_int, CStr, CString};

pub fn cvar_get(name: &CStr, value: &CStr, flags: c_int) -> CvarRef {
    crate::cvar::Cvar_Get(name, value, flags).or_raise()
}

pub fn cvar_set(name: &CStr, value: &CStr) {
    crate::cvar::Cvar_Set(name, value).or_raise()
}

pub fn cvar_set_value(name: &CStr, value: f32) {
    crate::cvar::Cvar_SetValue(name, value).or_raise()
}

pub fn fs_read_file(qpath: &CStr) -> Option<Vec<u8>> {
    crate::files::FS_ReadFile(qpath).or_raise()
}

pub fn fs_write_file(qpath: &CStr, buffer: &[u8]) {
    crate::files::FS_WriteFile(qpath, buffer).or_raise()
}

pub fn fs_list_files(path: &CStr, extension: &CStr) -> Vec<CString> {
    crate::files::FS_ListFiles(path, extension).or_raise()
}

/// CM_DrawDebugSurface: false if the bots' polygons are to be drawn instead
pub fn cm_draw_debug_surface(draw_poly: DrawPoly<'_>) -> bool {
    crate::cm::patch::CM_DrawDebugSurface(draw_poly).or_raise()
}

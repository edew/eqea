//! The botlib behind botlib.h's C function-pointer tables, for what checks
//! it against id's C botlib or loads it as a C library (feature `c-abi`,
//! which the game does not use):
//! - [`CImport`]: a C `botlib_import_t` as the botlib's [`BotImport`]
//!   (q3ref-botlib's test imports, the lockstep test's hosts);
//! - [`CBotLib`]: a C `botlib_export_t` as a [`BotLib`] (id's C botlib,
//!   ref_GetBotLibAPI, or a test's stand-in);
//! - [`GetBotLibAPI`]: the Rust botlib with C tables both ways, as
//!   be_interface.c's (lockstep-botlib's shared object).
//!
//! `Com_Error`, which the C botlib calls by name, is the C engine's here
//! too: [`CImport`]'s `Error`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int, c_long, c_ulong, c_void, CStr};
use std::ptr::addr_of_mut;

use crate::be_interface::{botlib_exports, BotImport, BotLib, Botlib};
use crate::types::*;

extern "C" {
    /// common.c's (does not return)
    fn Com_Error(level: c_int, fmt: *const c_char, ...) -> !;
}

const ERR_FATAL: c_int = 0;

/// A C import table as the botlib's imports.
pub struct CImport(pub botlib_import_t);

impl BotImport for CImport {
    unsafe fn Print(&self, type_: c_int, text: &CStr) {
        (self.0.Print.unwrap())(type_, c"%s".as_ptr() as *mut c_char, text.as_ptr())
    }
    unsafe fn Error(&self, text: &CStr) -> ! {
        Com_Error(ERR_FATAL, c"%s".as_ptr(), text.as_ptr())
    }
    unsafe fn Trace(
        &self,
        trace: *mut bsp_trace_t,
        start: *mut vec_t,
        mins: *mut vec_t,
        maxs: *mut vec_t,
        end: *mut vec_t,
        passent: c_int,
        contentmask: c_int,
    ) {
        (self.0.Trace.unwrap())(trace, start, mins, maxs, end, passent, contentmask)
    }
    unsafe fn EntityTrace(
        &self,
        trace: *mut bsp_trace_t,
        start: *mut vec_t,
        mins: *mut vec_t,
        maxs: *mut vec_t,
        end: *mut vec_t,
        entnum: c_int,
        contentmask: c_int,
    ) {
        (self.0.EntityTrace.unwrap())(trace, start, mins, maxs, end, entnum, contentmask)
    }
    unsafe fn PointContents(&self, point: *mut vec_t) -> c_int {
        (self.0.PointContents.unwrap())(point)
    }
    unsafe fn inPVS(&self, p1: *mut vec_t, p2: *mut vec_t) -> c_int {
        (self.0.inPVS.unwrap())(p1, p2)
    }
    unsafe fn BSPEntityData(&self) -> *mut c_char {
        (self.0.BSPEntityData.unwrap())()
    }
    unsafe fn BSPModelMinsMaxsOrigin(
        &self,
        modelnum: c_int,
        angles: *mut vec_t,
        mins: *mut vec_t,
        maxs: *mut vec_t,
        origin: *mut vec_t,
    ) {
        (self.0.BSPModelMinsMaxsOrigin.unwrap())(modelnum, angles, mins, maxs, origin)
    }
    unsafe fn BotClientCommand(&self, client: c_int, command: *mut c_char) {
        (self.0.BotClientCommand.unwrap())(client, command)
    }
    unsafe fn GetMemory(&self, size: c_int) -> *mut c_void {
        (self.0.GetMemory.unwrap())(size)
    }
    unsafe fn FreeMemory(&self, ptr: *mut c_void) {
        (self.0.FreeMemory.unwrap())(ptr)
    }
    unsafe fn AvailableMemory(&self) -> c_int {
        (self.0.AvailableMemory.unwrap())()
    }
    unsafe fn HunkAlloc(&self, size: c_int) -> *mut c_void {
        (self.0.HunkAlloc.unwrap())(size)
    }
    unsafe fn FS_FOpenFile(&self, qpath: *const c_char, file: *mut fileHandle_t, mode: fsMode_t) -> c_int {
        (self.0.FS_FOpenFile.unwrap())(qpath, file, mode)
    }
    unsafe fn FS_Read(&self, buffer: *mut c_void, len: c_int, f: fileHandle_t) -> c_int {
        (self.0.FS_Read.unwrap())(buffer, len, f)
    }
    unsafe fn FS_Write(&self, buffer: *const c_void, len: c_int, f: fileHandle_t) -> c_int {
        (self.0.FS_Write.unwrap())(buffer, len, f)
    }
    unsafe fn FS_FCloseFile(&self, f: fileHandle_t) {
        (self.0.FS_FCloseFile.unwrap())(f)
    }
    unsafe fn FS_Seek(&self, f: fileHandle_t, offset: c_long, origin: c_int) -> c_int {
        (self.0.FS_Seek.unwrap())(f, offset, origin)
    }
    unsafe fn DebugLineCreate(&self) -> c_int {
        (self.0.DebugLineCreate.unwrap())()
    }
    unsafe fn DebugLineDelete(&self, line: c_int) {
        (self.0.DebugLineDelete.unwrap())(line)
    }
    unsafe fn DebugLineShow(&self, line: c_int, start: *mut vec_t, end: *mut vec_t, color: c_int) {
        (self.0.DebugLineShow.unwrap())(line, start, end, color)
    }
    unsafe fn DebugPolygonCreate(&self, color: c_int, numPoints: c_int, points: *mut vec3_t) -> c_int {
        (self.0.DebugPolygonCreate.unwrap())(color, numPoints, points)
    }
    unsafe fn DebugPolygonDelete(&self, id: c_int) {
        (self.0.DebugPolygonDelete.unwrap())(id)
    }
}

/// A botlib behind a C export table.
pub struct CBotLib(pub *const botlib_export_t);

// the table is only read
unsafe impl Sync for CBotLib {}

macro_rules! c_tables {
    ($([$($sub:ident)?] fn $name:ident($($arg:ident: $ty:ty),* $(,)?) $(-> $ret:ty)? = $func:ident;)*) => {
        impl BotLib for CBotLib {
            $(
                unsafe fn $name(&self, $($arg: $ty),*) $(-> $ret)? {
                    ((*self.0).$($sub.)?$name.unwrap())($($arg),*)
                }
            )*
        }

        /// The Rust botlib's entry points as C functions.
        mod entry {
            use super::*;
            $(
                pub(super) unsafe extern "C" fn $name($($arg: $ty),*) $(-> $ret)? {
                    Botlib.$name($($arg),*)
                }
            )*
        }

        /// The Rust botlib's export table.
        fn export_table() -> botlib_export_t {
            let mut t = botlib_export_t::default();
            $(t.$($sub.)?$name = Some(entry::$name);)*
            t
        }
    };
}

botlib_exports!(c_tables);

/// be_interface.c's GetBotLibAPI: the import table copied (the C's
/// `botimport = *import`), the Rust botlib's export table back (NULL for
/// another API version).
///
/// # Safety
/// `import` points to a complete import table.
pub unsafe fn GetBotLibAPI(apiVersion: c_int, import: *const botlib_import_t) -> *mut botlib_export_t {
    static mut EXPORT: botlib_export_t = unsafe { std::mem::zeroed() };
    // one per call: the botlib keeps it as long as it runs
    let import: &'static CImport = Box::leak(Box::new(CImport(*import)));
    EXPORT = botlib_export_t::default();
    match crate::be_interface::GetBotLibAPI(apiVersion, import) {
        Some(_) => {
            EXPORT = export_table();
            addr_of_mut!(EXPORT)
        }
        None => std::ptr::null_mut(),
    }
}

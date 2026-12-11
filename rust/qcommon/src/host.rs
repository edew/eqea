//! What qcommon calls upward: q3host's traits and accessors, re-exported.
//! The executable installs its host before Com_Init (q3host::install).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

pub use q3host::{
    client, devices, engine, install, install_modules, installed, is_dedicated, native_module, platform, renderer,
    server, Engine,
    Client, Devices, DrawPoly, Host, ModuleEntry, ModuleImports, NativeModule, Platform, Renderer, Server,
    MAX_VMSYSCALL_ARGS,
};

use crate::sys::{cvar_t, field_t, msg_t, netadr_t, xcommand_t};
use q3shared::cvar::CvarCell;
use q3shared::error::OrRaise;
use std::ffi::{c_char, c_int, c_void, CStr};

/// qcommon as the platform and SDL layers call it ([`Engine`]): an
/// executable puts it in its [`Host`]
pub struct QCommon;

pub static ENGINE: QCommon = QCommon;

impl q3shared::q_shared::Console for QCommon {
    fn print(&self, msg: &CStr) {
        // SAFETY: a NUL-terminated string, only read
        unsafe { crate::common::Com_PrintString(msg.as_ptr()) }
    }

    fn dprint(&self, msg: &CStr) {
        // SAFETY: as print's
        unsafe { crate::common::Com_DPrintString(msg.as_ptr()) }
    }
}

impl q3host::Engine for QCommon {
    unsafe fn com_init(&self, command_line: *mut c_char) {
        crate::common::Com_Init(command_line)
    }
    unsafe fn com_frame(&self) {
        crate::common::Com_Frame()
    }
    unsafe fn com_filter_path(&self, filter: *mut c_char, name: *mut c_char, casesensitive: c_int) -> c_int {
        crate::common::Com_FilterPath(filter, name, casesensitive)
    }
    unsafe fn copy_string(&self, s: *const c_char) -> *mut c_char {
        crate::common::CopyString(s).or_raise()
    }
    unsafe fn z_malloc(&self, size: c_int) -> *mut c_void {
        crate::common::Z_Malloc(size).or_raise()
    }
    unsafe fn z_free(&self, ptr: *mut c_void) {
        crate::common::Z_Free(ptr)
    }
    unsafe fn field_clear(&self, edit: *mut field_t) {
        crate::common::Field_Clear(edit)
    }
    unsafe fn field_complete_command(&self, edit: *mut field_t) {
        crate::common::Field_CompleteCommand(edit)
    }
    fn com_dedicated(&self) -> &'static CvarCell {
        &crate::common::com_dedicated
    }
    unsafe fn cvar_get(&self, var_name: *const c_char, value: *const c_char, flags: c_int) -> *mut cvar_t {
        crate::cvar::Cvar_Get(var_name, value, flags).or_raise()
    }
    unsafe fn cvar_set(&self, var_name: *const c_char, value: *const c_char) {
        crate::cvar::Cvar_Set(var_name, value).or_raise()
    }
    unsafe fn cvar_set_value(&self, var_name: *const c_char, value: f32) {
        crate::cvar::Cvar_SetValue(var_name, value).or_raise()
    }
    unsafe fn cvar_variable_value(&self, var_name: *const c_char) -> f32 {
        crate::cvar::Cvar_VariableValue(var_name)
    }
    unsafe fn cmd_add_command(&self, cmd_name: *const c_char, function: xcommand_t) {
        crate::cmd::Cmd_AddCommand(cmd_name, function)
    }
    unsafe fn cbuf_execute_text(&self, exec_when: c_int, text: *const c_char) {
        crate::cmd::Cbuf_ExecuteText(exec_when, text)
    }
    unsafe fn msg_init(&self, buf: *mut msg_t, data: *mut u8, length: c_int) {
        crate::msg::MSG_Init(buf, data, length)
    }
    unsafe fn net_adr_to_string(&self, a: netadr_t) -> *const c_char {
        crate::net_chan::NET_AdrToString(a)
    }
}

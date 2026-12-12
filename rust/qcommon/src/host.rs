//! What qcommon calls upward: q3host's traits and accessors, re-exported.
//! The executable installs its host before Com_Init (q3host::install).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

pub use q3host::{
    client, devices, engine, install, install_modules, installed, is_dedicated, native_module, platform, renderer,
    server, Client, Devices, DrawPoly, Engine, Host, ModuleEntry, ModuleImports, NativeModule, Platform, Renderer,
    Server, MAX_VMSYSCALL_ARGS,
};

use crate::sys::{field_t, msg_t, netadr_t};
use q3shared::cvar::{CvarCell, CvarRef};
use q3shared::error::{ComResult, OrRaise};
use std::ffi::{c_int, CStr, CString};

/// qcommon as the platform and SDL layers call it ([`Engine`]): an
/// executable puts it in its [`Host`]
pub struct QCommon;

pub static ENGINE: QCommon = QCommon;

impl q3shared::q_shared::Console for QCommon {
    fn print(&self, msg: &CStr) {
        crate::common::Com_PrintString(msg)
    }

    fn dprint(&self, msg: &CStr) {
        crate::common::Com_DPrintString(msg)
    }
}

impl q3host::Engine for QCommon {
    fn com_init(&self, command_line: &CStr) {
        crate::common::Com_Init(command_line)
    }
    fn com_frame(&self) {
        crate::common::Com_Frame()
    }
    fn com_filter_path(&self, filter: &CStr, name: &CStr, casesensitive: bool) -> bool {
        crate::common::Com_FilterPath(filter, name, casesensitive as c_int) != 0
    }
    fn field_clear(&self, edit: &mut field_t) {
        crate::common::Field_Clear(edit)
    }
    fn field_complete_command(&self, edit: &mut field_t) {
        crate::common::Field_CompleteCommand(edit)
    }
    fn com_dedicated(&self) -> &'static CvarCell {
        &crate::common::com_dedicated
    }
    fn cvar_get(&self, var_name: &CStr, value: &CStr, flags: c_int) -> ComResult<CvarRef> {
        crate::cvar::Cvar_Get(var_name, value, flags)
    }
    fn cvar_set(&self, var_name: &CStr, value: &CStr) {
        crate::cvar::Cvar_Set(var_name, value).or_raise()
    }
    fn cvar_set_value(&self, var_name: &CStr, value: f32) {
        crate::cvar::Cvar_SetValue(var_name, value).or_raise()
    }
    fn cvar_variable_value(&self, var_name: &CStr) -> f32 {
        crate::cvar::Cvar_VariableValue(var_name)
    }
    fn cmd_add_command(&self, cmd_name: &CStr, function: crate::cmd::CmdFn) {
        crate::cmd::Cmd_AddCommand(cmd_name, function)
    }
    fn cbuf_execute_text(&self, exec_when: c_int, text: &CStr) {
        crate::cmd::Cbuf_ExecuteText(exec_when, text).or_raise()
    }
    fn msg_init(&self, buf: &mut msg_t, length: c_int) {
        crate::msg::MSG_Init(buf, length)
    }
    fn net_adr_to_string(&self, a: netadr_t) -> CString {
        crate::net_chan::NET_AdrToString(a)
    }
}

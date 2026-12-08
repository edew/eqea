//! null_client.c: the client functions the server and qcommon call, as
//! no-ops (CL_Init registers cl_shownet, which msg.c reads).

use std::ffi::{c_char, c_int, c_uint, c_void};
use std::ptr::null_mut;

/// `cvar_t`, opaque here: only its address is kept.
pub type cvar_t = c_void;

/// `netadr_t` (qcommon.h), passed by value to CL_PacketEvent
#[repr(C)]
#[derive(Clone, Copy)]
pub struct netadr_t {
    pub type_: c_uint,
    pub ip: [u8; 4],
    pub ipx: [u8; 10],
    pub port: u16,
}

extern "C" {
    fn Cvar_Get(var_name: *const c_char, value: *const c_char, flags: c_int) -> *mut cvar_t;
}

/// `CVAR_TEMP` (q_shared.h)
pub const CVAR_TEMP: c_int = 256;

#[no_mangle]
pub static mut cl_shownet: *mut cvar_t = null_mut();

#[no_mangle]
pub extern "C" fn CL_Shutdown() {}

#[no_mangle]
pub unsafe extern "C" fn CL_Init() {
    cl_shownet = Cvar_Get(c"cl_shownet".as_ptr(), c"0".as_ptr(), CVAR_TEMP);
}

#[no_mangle]
pub extern "C" fn CL_MouseEvent(_dx: c_int, _dy: c_int, _time: c_int) {}

#[no_mangle]
pub extern "C" fn Key_WriteBindings(_f: c_int) {}

#[no_mangle]
pub extern "C" fn CL_Frame(_msec: c_int) {}

#[no_mangle]
pub extern "C" fn CL_PacketEvent(_from: netadr_t, _msg: *mut c_void) {}

#[no_mangle]
pub extern "C" fn CL_CharEvent(_key: c_int) {}

#[no_mangle]
pub extern "C" fn CL_Disconnect(_showMainMenu: c_int) {}

#[no_mangle]
pub extern "C" fn CL_MapLoading() {}

#[no_mangle]
pub extern "C" fn CL_GameCommand() -> c_int {
    0 // bk001204 - non-void
}

#[no_mangle]
pub extern "C" fn CL_KeyEvent(_key: c_int, _down: c_int, _time: c_uint) {}

#[no_mangle]
pub extern "C" fn UI_GameCommand() -> c_int {
    0
}

#[no_mangle]
pub extern "C" fn CL_ForwardCommandToServer(_string: *const c_char) {}

#[no_mangle]
pub extern "C" fn CL_ConsolePrint(_txt: *mut c_char) {}

#[no_mangle]
pub extern "C" fn CL_JoystickEvent(_axis: c_int, _value: c_int, _time: c_int) {}

#[no_mangle]
pub extern "C" fn CL_InitKeyCommands() {}

#[no_mangle]
pub extern "C" fn CL_CDDialog() {}

#[no_mangle]
pub extern "C" fn CL_FlushMemory() {}

#[no_mangle]
pub extern "C" fn CL_StartHunkUsers() {}

// bk001119 - added new dummy for sv_init.c
#[no_mangle]
pub extern "C" fn CL_ShutdownAll() {}

// bk001208 - added new dummy (RC4)
#[no_mangle]
pub extern "C" fn CL_CDKeyValidate(_key: *const c_char, _checksum: *const c_char) -> c_int {
    1
}

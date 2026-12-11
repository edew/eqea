//! The client and devices q3ded installs (code/null: null_client.c,
//! null_input.c, null_snddma.c): no client, no input, no sound, no window.
//! The null client is what makes this the dedicated server (`DEDICATED`).

use q3shared::error::{ComResult, OrRaise};
use std::ffi::{c_char, c_int, c_uint};

use q3shared::cvar::{CvarCell, CvarRef};
use q3types::{dma_t, fileHandle_t, msg_t, netadr_t, CVAR_TEMP};

/// null_client.c's CL_Init registers it; msg.c reads it
static CL_SHOWNET: CvarCell = CvarCell::new();

pub struct NullClient;

pub static NULL_CLIENT: NullClient = NullClient;

impl q3host::Client for NullClient {
    fn is_dedicated(&self) -> bool {
        true
    }
    unsafe fn init(&self) -> ComResult<()> {
        CL_SHOWNET.set(CvarRef::from_ptr(
            qcommon::cvar::Cvar_Get(c"cl_shownet".as_ptr(), c"0".as_ptr(), CVAR_TEMP).or_raise(),
        ));
        Ok(())
    }
    unsafe fn shutdown(&self) -> ComResult<()> {
        Ok(())
    }
    unsafe fn frame(&self, _msec: c_int) -> ComResult<()> {
        Ok(())
    }
    unsafe fn console_print(&self, _text: *mut c_char) {}
    unsafe fn disconnect(&self, _show_main_menu: bool) -> ComResult<()> {
        Ok(())
    }
    unsafe fn flush_memory(&self) -> ComResult<()> {
        Ok(())
    }
    unsafe fn map_loading(&self) -> ComResult<()> {
        Ok(())
    }
    unsafe fn shutdown_all(&self) -> ComResult<()> {
        Ok(())
    }
    unsafe fn key_event(&self, _key: c_int, _down: bool, _time: c_uint) -> ComResult<()> {
        Ok(())
    }
    unsafe fn char_event(&self, _key: c_int) -> ComResult<()> {
        Ok(())
    }
    unsafe fn mouse_event(&self, _dx: c_int, _dy: c_int, _time: c_int) -> ComResult<()> {
        Ok(())
    }
    unsafe fn joystick_event(&self, _axis: c_int, _value: c_int, _time: c_int) -> ComResult<()> {
        Ok(())
    }
    unsafe fn packet_event(&self, _from: netadr_t, _msg: *mut msg_t) -> ComResult<()> {
        Ok(())
    }
    unsafe fn init_key_commands(&self) {}
    unsafe fn start_hunk_users(&self) -> ComResult<()> {
        Ok(())
    }
    unsafe fn cd_key_validate(&self, _key: *const c_char, _checksum: *const c_char) -> bool {
        true
    }
    unsafe fn shutdown_cgame(&self) -> ComResult<()> {
        Ok(())
    }
    unsafe fn shutdown_ui(&self) -> ComResult<()> {
        Ok(())
    }
    unsafe fn cin_close_all_videos(&self) -> ComResult<()> {
        Ok(())
    }
    unsafe fn ui_uses_unique_cd_key(&self) -> ComResult<bool> {
        Ok(false)
    }
    unsafe fn key_write_bindings(&self, _f: fileHandle_t) -> ComResult<()> {
        Ok(())
    }
    unsafe fn game_command(&self) -> ComResult<bool> {
        Ok(false)
    }
    unsafe fn ui_game_command(&self) -> ComResult<bool> {
        Ok(false)
    }
    unsafe fn forward_command_to_server(&self, _string: *const c_char) -> ComResult<()> {
        Ok(())
    }
    unsafe fn clear_sound_buffer(&self) {}
    unsafe fn shownet(&self) -> c_int {
        CL_SHOWNET.try_get().map_or(0, |c| c.integer())
    }
    unsafe fn key_catchers(&self) -> c_int {
        0
    }
}

pub struct NullDevices;

pub static NULL_DEVICES: NullDevices = NullDevices;

impl q3host::Devices for NullDevices {
    unsafe fn in_init(&self) {}
    unsafe fn in_frame(&self) {}
    unsafe fn in_shutdown(&self) {}
    unsafe fn send_key_events(&self) {}
    unsafe fn glimp_shutdown(&self) {}
    /// no sound device
    unsafe fn snddma_init(&self, _dma: &mut dma_t) -> bool {
        false
    }
    unsafe fn snddma_get_dma_pos(&self) -> c_int {
        0
    }
    unsafe fn snddma_shutdown(&self, _dma: &mut dma_t) {}
    unsafe fn snddma_begin_painting(&self) {}
    unsafe fn snddma_submit(&self) {}
}

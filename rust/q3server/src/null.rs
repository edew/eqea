//! The client and devices q3ded installs (code/null: null_client.c,
//! null_input.c, null_snddma.c): no client, no input, no sound, no window.
//! The null client is what makes this the dedicated server (`DEDICATED`).

use q3shared::error::{ComResult, OrRaise};
use std::ffi::{c_int, c_uint, CStr};

use q3shared::cvar::CvarCell;
use q3types::{dma_t, fileHandle_t, msg_t, netadr_t, CVAR_TEMP};

/// null_client.c's CL_Init registers it; msg.c reads it
static CL_SHOWNET: CvarCell = CvarCell::new();

pub struct NullClient;

pub static NULL_CLIENT: NullClient = NullClient;

impl q3host::Client for NullClient {
    fn is_dedicated(&self) -> bool {
        true
    }
    fn init(&self) -> ComResult<()> {
        CL_SHOWNET.set(Some(q3host::engine().cvar_get(c"cl_shownet", c"0", CVAR_TEMP as c_int).or_raise()));
        Ok(())
    }
    fn shutdown(&self) -> ComResult<()> {
        Ok(())
    }
    fn frame(&self, _msec: c_int) -> ComResult<()> {
        Ok(())
    }
    fn console_print(&self, _text: &CStr) {}
    fn disconnect(&self, _show_main_menu: bool) -> ComResult<()> {
        Ok(())
    }
    fn flush_memory(&self) -> ComResult<()> {
        Ok(())
    }
    fn map_loading(&self) -> ComResult<()> {
        Ok(())
    }
    fn shutdown_all(&self) -> ComResult<()> {
        Ok(())
    }
    fn key_event(&self, _key: c_int, _down: bool, _time: c_uint) -> ComResult<()> {
        Ok(())
    }
    fn char_event(&self, _key: c_int) -> ComResult<()> {
        Ok(())
    }
    fn mouse_event(&self, _dx: c_int, _dy: c_int, _time: c_int) -> ComResult<()> {
        Ok(())
    }
    fn joystick_event(&self, _axis: c_int, _value: c_int, _time: c_int) -> ComResult<()> {
        Ok(())
    }
    fn packet_event(&self, _from: netadr_t, _msg: &mut msg_t) -> ComResult<()> {
        Ok(())
    }
    fn init_key_commands(&self) {}
    fn start_hunk_users(&self) -> ComResult<()> {
        Ok(())
    }
    fn cd_key_validate(&self, _key: &CStr, _checksum: &CStr) -> bool {
        true
    }
    fn shutdown_cgame(&self) -> ComResult<()> {
        Ok(())
    }
    fn shutdown_ui(&self) -> ComResult<()> {
        Ok(())
    }
    fn cin_close_all_videos(&self) -> ComResult<()> {
        Ok(())
    }
    fn ui_uses_unique_cd_key(&self) -> ComResult<bool> {
        Ok(false)
    }
    fn key_write_bindings(&self, _f: fileHandle_t) -> ComResult<()> {
        Ok(())
    }
    fn game_command(&self) -> ComResult<bool> {
        Ok(false)
    }
    fn ui_game_command(&self) -> ComResult<bool> {
        Ok(false)
    }
    fn forward_command_to_server(&self, _string: &CStr) -> ComResult<()> {
        Ok(())
    }
    fn clear_sound_buffer(&self) {}
    fn shownet(&self) -> c_int {
        CL_SHOWNET.try_get().map_or(0, |c| c.integer())
    }
    fn key_catchers(&self) -> c_int {
        0
    }
}

pub struct NullDevices;

pub static NULL_DEVICES: NullDevices = NullDevices;

impl q3host::Devices for NullDevices {
    fn in_init(&self) {}
    fn in_frame(&self) {}
    fn in_shutdown(&self) {}
    fn send_key_events(&self) {}
    fn glimp_shutdown(&self) {}
    /// no sound device
    fn snddma_init(&self, _dma: &mut dma_t) -> bool {
        false
    }
    fn snddma_get_dma_pos(&self) -> c_int {
        0
    }
    fn snddma_shutdown(&self, _dma: &mut dma_t) {}
    fn snddma_begin_painting(&self) {}
    fn snddma_submit(&self, _dma: &dma_t) {}
}

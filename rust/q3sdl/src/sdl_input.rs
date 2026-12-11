//! sdl_input.c: keyboard, mouse and joystick, through winit and gilrs (the
//! window module has the devices; this is the engine's side).
//!
//! Replaces the input half of linux_glimp.c (X11 events, DGA mouse) and
//! linux_joystick.c. Keys become SE_KEY events with the same key numbers the
//! X11 code produced, typed text becomes SE_CHAR, mouse motion SE_MOUSE.
//!
//! Lost with SDL: joysticks are gilrs's gamepads, whose buttons and axes
//! are named by their place on the pad (window.rs maps them to K_JOY1.. and
//! axes 0-5 in the order a pad's raw numbering has them), not SDL's raw
//! joystick indexes, and there is no axis and button count in the console
//! line.

use std::ffi::c_int;
use std::ptr::null_mut;

use crate::engine::*;
use crate::window::{self, Event};
use q3shared::global::Global;

pub static in_mouse: CvarCell = CvarCell::new();
pub static in_nograb: CvarCell = CvarCell::new(); // developer feature: don't grab the pointer
pub static in_joystick: CvarCell = CvarCell::new();
pub static in_joystickDebug: CvarCell = CvarCell::new();
pub static joy_threshold: CvarCell = CvarCell::new();

/// The mouse grab, and mouse motion not yet sent (it comes as floats)
pub struct SdlInput {
    pub mouse_active: c_int,
    pub mouse_dx: f32,
    pub mouse_dy: f32,
    pub joystick: bool,
}

pub static SDL_INPUT: Global<SdlInput> =
    Global::new(SdlInput { mouse_active: 0, mouse_dx: 0.0, mouse_dy: 0.0, joystick: false });

/// SDL_INPUT as a place (event handling queues events and runs commands
/// between the accesses)
macro_rules! sdlin {
    () => {
        (*SDL_INPUT.as_ptr())
    };
}

const fn k(key: keyNum_t) -> c_int {
    key as c_int
}

pub unsafe fn IN_ActivateMouse() {
    if in_mouse.try_get().is_none()
        || in_mouse.get().integer() == 0
        || !window::has_window()
        || sdlin!().mouse_active != 0
    {
        return;
    }
    if in_nograb.get().integer() == 0 {
        window::set_relative_mouse(true);
    }
    sdlin!().mouse_dy = 0.0;
    sdlin!().mouse_dx = sdlin!().mouse_dy;
    sdlin!().mouse_active = qtrue;
}

pub unsafe fn IN_DeactivateMouse() {
    if sdlin!().mouse_active == 0 {
        return;
    }
    window::set_relative_mouse(false);
    sdlin!().mouse_active = qfalse;
}

unsafe fn IN_InitJoystick() {
    if in_joystick.get().integer() == 0 {
        return;
    }
    match window::open_joystick(true) {
        Err(e) => {
            let e = std::ffi::CString::new(e).unwrap_or_default();
            com_printf!(c"Couldn't initialize joysticks: %s\n".as_ptr(), e.as_ptr());
        }
        Ok(None) => com_printf!(c"No joystick found.\n".as_ptr()),
        Ok(Some(name)) => {
            sdlin!().joystick = true;
            let name = std::ffi::CString::new(name).unwrap_or_default();
            com_printf!(c"Joystick: %s\n".as_ptr(), name.as_ptr());
        }
    }
}

unsafe fn IN_ShutdownJoystick() {
    if sdlin!().joystick {
        let _ = window::open_joystick(false);
        sdlin!().joystick = false;
    }
}

pub unsafe fn IN_Init() {
    com_printf!(c"\n------- Input Initialization -------\n".as_ptr());
    in_mouse.set(CvarRef::from_ptr(Cvar_Get(c"in_mouse".as_ptr(), c"1".as_ptr(), CVAR_ARCHIVE as c_int)));
    // the X11 code's DGA mouse: kept so configs that set it still work
    Cvar_Get(c"in_dgamouse".as_ptr(), c"1".as_ptr(), CVAR_ARCHIVE as c_int);
    in_nograb.set(CvarRef::from_ptr(Cvar_Get(c"in_nograb".as_ptr(), c"0".as_ptr(), 0)));
    in_joystick.set(CvarRef::from_ptr(Cvar_Get(
        c"in_joystick".as_ptr(),
        c"0".as_ptr(),
        (CVAR_ARCHIVE | CVAR_LATCH) as c_int,
    )));
    in_joystickDebug.set(CvarRef::from_ptr(Cvar_Get(c"in_debugjoystick".as_ptr(), c"0".as_ptr(), CVAR_TEMP as c_int)));
    joy_threshold.set(CvarRef::from_ptr(Cvar_Get(c"joy_threshold".as_ptr(), c"0.15".as_ptr(), CVAR_ARCHIVE as c_int)));
    IN_InitJoystick();
    com_printf!(c"------------------------------------\n".as_ptr());
}

pub unsafe fn IN_Shutdown() {
    IN_DeactivateMouse();
    IN_ShutdownJoystick();
}

/// IN_Frame: grab the mouse in game, release it to the desktop when the
/// console is down in a window, as the X11 code did.
pub unsafe fn IN_Frame() {
    let mut want: c_int;

    want = qtrue;
    if (q3host::client().key_catchers() & KEYCATCH_CONSOLE as c_int) != 0
        && Cvar_VariableValue(c"r_fullscreen".as_ptr()) == 0.0
    {
        want = qfalse;
    }
    if window::has_window() && !window::has_focus() {
        want = qfalse;
    }
    if want != 0 {
        IN_ActivateMouse();
    } else {
        IN_DeactivateMouse();
    }
}

pub unsafe fn IN_SendMouseMotion() {
    let dx = q3shared::c_ftoi(sdlin!().mouse_dx);
    let dy = q3shared::c_ftoi(sdlin!().mouse_dy);

    if dx != 0 || dy != 0 {
        Sys_QueEvent(0, SE_MOUSE, dx, dy, 0, null_mut());
        sdlin!().mouse_dx -= dx as f32;
        sdlin!().mouse_dy -= dy as f32;
    }
}

pub unsafe fn IN_JoyAxis(axis: c_int, mut value: i16) {
    if axis >= MAX_JOYSTICK_AXIS as c_int {
        return;
    }
    if in_joystickDebug.get().integer() != 0 {
        com_printf!(c"joystick axis %d: %d\n".as_ptr(), axis, value as c_int);
    }
    // a dead zone of joy_threshold, then the -127..127 range cl_input uses
    if ((value as c_int).abs() as f32) < joy_threshold.get().value() * 32767.0 {
        value = 0;
    }
    Sys_QueEvent(0, SE_JOYSTICK_AXIS, axis, value as c_int / 256, 0, null_mut());
}

/// Sys_SendKeyEvents: turn pending window system events into Quake events.
pub unsafe fn Sys_SendKeyEvents() {
    if !window::has_window() {
        return;
    }
    for e in window::pump() {
        match e {
            Event::Key { key, down } => {
                Sys_QueEvent(0, SE_KEY, key, down as c_int, 0, null_mut());
            }
            Event::Char(c) => {
                Sys_QueEvent(0, SE_CHAR, c, 0, 0, null_mut());
            }
            Event::MouseDelta(dx, dy) => {
                if sdlin!().mouse_active != 0 {
                    sdlin!().mouse_dx += dx;
                    sdlin!().mouse_dy += dy;
                }
            }
            Event::MouseButton { key, down } => {
                if sdlin!().mouse_active != 0 {
                    Sys_QueEvent(0, SE_KEY, key, down as c_int, 0, null_mut());
                }
            }
            Event::Wheel(up) => {
                let key = k(if up { K_MWHEELUP } else { K_MWHEELDOWN });
                Sys_QueEvent(0, SE_KEY, key, qtrue, 0, null_mut());
                Sys_QueEvent(0, SE_KEY, key, qfalse, 0, null_mut());
            }
            Event::JoyButton { index, down } => {
                if index < 32 {
                    Sys_QueEvent(0, SE_KEY, k(K_JOY1) + index, down as c_int, 0, null_mut());
                }
            }
            Event::JoyAxis { axis, value } => IN_JoyAxis(axis, value),
            Event::FocusLost => IN_DeactivateMouse(),
            Event::Quit => Cbuf_ExecuteText(EXEC_APPEND, c"quit\n".as_ptr()),
        }
    }
    IN_SendMouseMotion();
}

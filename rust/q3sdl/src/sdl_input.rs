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

use crate::engine::*;
use crate::window::{self, Event};
use q3shared::global::{Entered, Global};

pub static in_mouse: CvarCell = CvarCell::new();
pub static in_nograb: CvarCell = CvarCell::new(); // developer feature: don't grab the pointer
pub static in_noinput: CvarCell = CvarCell::new(); // harness: the window takes no keyboard, mouse or close events
pub static in_joystick: CvarCell = CvarCell::new();
pub static in_joystickDebug: CvarCell = CvarCell::new();
pub static joy_threshold: CvarCell = CvarCell::new();

/// The mouse grab, and mouse motion not yet sent (it comes as floats)
pub struct SdlInput {
    pub mouse_active: bool,
    pub mouse_dx: f32,
    pub mouse_dy: f32,
    pub joystick: bool,
}

q3shared::platform_global!(pub static SDL_INPUT: SdlInput = SdlInput { mouse_active: false, mouse_dx: 0.0, mouse_dy: 0.0, joystick: false };);

/// SDL_INPUT, entered for the statement it is used in (event handling
/// queues events and runs commands between the accesses)
fn sdlin() -> Entered<'static, SdlInput> {
    SDL_INPUT.enter()
}

const fn k(key: keyNum_t) -> c_int {
    key as c_int
}

/// in_noinput is set: no grab, and the window system's events are dropped
/// (window.rs); gamepads still count
pub fn input_ignored() -> bool {
    in_noinput.try_get().is_some_and(|c| c.integer() != 0)
}

pub fn IN_ActivateMouse() {
    if in_mouse.try_get().is_none() || in_mouse.get().integer() == 0 || input_ignored() || !window::has_window() || sdlin().mouse_active {
        return;
    }
    if in_nograb.get().integer() == 0 {
        window::set_relative_mouse(true);
    }
    let mut s = sdlin();
    s.mouse_dy = 0.0;
    s.mouse_dx = 0.0;
    s.mouse_active = true;
}

pub fn IN_DeactivateMouse() {
    if !sdlin().mouse_active {
        return;
    }
    window::set_relative_mouse(false);
    sdlin().mouse_active = false;
}

fn IN_InitJoystick() {
    if in_joystick.get().integer() == 0 {
        return;
    }
    match window::open_joystick(true) {
        Err(e) => com_print(&format!("Couldn't initialize joysticks: {e}\n")),
        Ok(None) => com_print("No joystick found.\n"),
        Ok(Some(name)) => {
            sdlin().joystick = true;
            com_print(&format!("Joystick: {name}\n"));
        }
    }
}

fn IN_ShutdownJoystick() {
    if sdlin().joystick {
        let _ = window::open_joystick(false);
        sdlin().joystick = false;
    }
}

pub fn IN_Init() {
    com_print("\n------- Input Initialization -------\n");
    in_mouse.set(Some(Cvar_Get(c"in_mouse", c"1", CVAR_ARCHIVE as c_int)));
    // the X11 code's DGA mouse: kept so configs that set it still work
    Cvar_Get(c"in_dgamouse", c"1", CVAR_ARCHIVE as c_int);
    in_nograb.set(Some(Cvar_Get(c"in_nograb", c"0", 0)));
    in_noinput.set(Some(Cvar_Get(c"in_noinput", c"0", 0)));
    in_joystick.set(Some(Cvar_Get(c"in_joystick", c"0", (CVAR_ARCHIVE | CVAR_LATCH) as c_int)));
    in_joystickDebug.set(Some(Cvar_Get(c"in_debugjoystick", c"0", CVAR_TEMP as c_int)));
    joy_threshold.set(Some(Cvar_Get(c"joy_threshold", c"0.15", CVAR_ARCHIVE as c_int)));
    IN_InitJoystick();
    com_print("------------------------------------\n");
}

pub fn IN_Shutdown() {
    IN_DeactivateMouse();
    IN_ShutdownJoystick();
}

/// IN_Frame: grab the mouse in game, release it to the desktop when the
/// console is down in a window, as the X11 code did.
pub fn IN_Frame() {
    let mut want = true;
    if (q3cl::types::mirror_key_catchers() & KEYCATCH_CONSOLE as c_int) != 0
        && Cvar_VariableValue(c"r_fullscreen") == 0.0
    {
        want = false;
    }
    if window::has_window() && !window::has_focus() {
        want = false;
    }
    if want {
        IN_ActivateMouse();
    } else {
        IN_DeactivateMouse();
    }
}

pub fn IN_SendMouseMotion() {
    let (mx, my) = {
        let s = sdlin();
        (s.mouse_dx, s.mouse_dy)
    };
    let dx = q3shared::c_ftoi(mx);
    let dy = q3shared::c_ftoi(my);

    if dx != 0 || dy != 0 {
        Sys_QueEvent(0, SE_MOUSE, dx, dy, Vec::new());
        let mut s = sdlin();
        s.mouse_dx -= dx as f32;
        s.mouse_dy -= dy as f32;
    }
}

pub fn IN_JoyAxis(axis: c_int, mut value: i16) {
    if axis >= MAX_JOYSTICK_AXIS as c_int {
        return;
    }
    if in_joystickDebug.get().integer() != 0 {
        com_print(&format!("joystick axis {}: {}\n", axis, value));
    }
    // a dead zone of joy_threshold, then the -127..127 range cl_input uses
    if ((value as c_int).abs() as f32) < joy_threshold.get().value() * 32767.0 {
        value = 0;
    }
    Sys_QueEvent(0, SE_JOYSTICK_AXIS, axis, value as c_int / 256, Vec::new());
}

/// Sys_SendKeyEvents: turn pending window system events into Quake events.
pub fn Sys_SendKeyEvents() {
    if !window::has_window() {
        return;
    }
    for e in window::pump() {
        match e {
            Event::Key { key, down } => {
                Sys_QueEvent(0, SE_KEY, key, down as c_int, Vec::new());
            }
            Event::Char(c) => {
                Sys_QueEvent(0, SE_CHAR, c, 0, Vec::new());
            }
            Event::MouseDelta(dx, dy) => {
                let mut s = sdlin();
                if s.mouse_active {
                    s.mouse_dx += dx;
                    s.mouse_dy += dy;
                }
            }
            Event::MouseButton { key, down } => {
                if sdlin().mouse_active {
                    Sys_QueEvent(0, SE_KEY, key, down as c_int, Vec::new());
                }
            }
            Event::Wheel(up) => {
                let key = k(if up { K_MWHEELUP } else { K_MWHEELDOWN });
                Sys_QueEvent(0, SE_KEY, key, 1, Vec::new());
                Sys_QueEvent(0, SE_KEY, key, 0, Vec::new());
            }
            Event::JoyButton { index, down } => {
                if index < 32 {
                    Sys_QueEvent(0, SE_KEY, k(K_JOY1) + index, down as c_int, Vec::new());
                }
            }
            Event::JoyAxis { axis, value } => IN_JoyAxis(axis, value),
            Event::FocusLost => IN_DeactivateMouse(),
            Event::Quit => Cbuf_ExecuteText(EXEC_APPEND, c"quit\n"),
        }
    }
    IN_SendMouseMotion();
}

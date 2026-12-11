//! sdl_input.c: keyboard, mouse and joystick through SDL3.
//!
//! Replaces the input half of linux_glimp.c (X11 events, DGA mouse) and
//! linux_joystick.c. Keys become SE_KEY events with the same key numbers the
//! X11 code produced, typed text becomes SE_CHAR, mouse motion SE_MOUSE.
//!
//! Found in the C (undefined behaviour, stopped at the bound here): none;
//! IN_TextEvent reads `s[1]` of a lead byte only when that byte is not the
//! terminator (a lead byte 0xC0-0xDF followed by the NUL fails the
//! continuation test and is skipped), which this keeps.

use std::ffi::{c_char, c_int, c_void};
use std::ptr::null_mut;

use sdl3_sys::everything::*;

use crate::engine::*;
use crate::sdl_glimp::win;
use q3shared::global::Global;

pub static in_mouse: CvarCell = CvarCell::new();
pub static in_nograb: CvarCell = CvarCell::new(); // developer feature: don't grab the pointer
pub static in_joystick: CvarCell = CvarCell::new();
pub static in_joystickDebug: CvarCell = CvarCell::new();
pub static joy_threshold: CvarCell = CvarCell::new();

/// The mouse grab, mouse motion not yet sent, and the open joystick
pub struct SdlInput {
    pub mouse_active: c_int,
    /// motion not yet sent, SDL3 reports floats
    pub mouse_dx: f32,
    pub mouse_dy: f32,
    pub joystick: *mut SDL_Joystick,
}

pub static SDL_INPUT: Global<SdlInput> =
    Global::new(SdlInput { mouse_active: 0, mouse_dx: 0.0, mouse_dy: 0.0, joystick: null_mut() });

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

/// IN_TranslateKey: SDL keycode to Quake key number, 0 for keys Quake
/// doesn't have. Printable keys are their lower-case ASCII code.
pub fn IN_TranslateKey(key: SDL_Keycode) -> c_int {
    let key = key.0;
    if key >= SDLK_SPACE.0 && key < SDLK_DELETE.0 {
        if key >= b'A' as u32 && key <= b'Z' as u32 {
            return (key - b'A' as u32 + b'a' as u32) as c_int;
        }
        return key as c_int;
    }

    match SDL_Keycode(key) {
        SDLK_TAB => k(K_TAB),
        SDLK_RETURN => k(K_ENTER),
        SDLK_ESCAPE => k(K_ESCAPE),
        SDLK_BACKSPACE => k(K_BACKSPACE),
        SDLK_CAPSLOCK => k(K_CAPSLOCK),
        SDLK_POWER => k(K_POWER),
        SDLK_PAUSE => k(K_PAUSE),
        SDLK_UP => k(K_UPARROW),
        SDLK_DOWN => k(K_DOWNARROW),
        SDLK_LEFT => k(K_LEFTARROW),
        SDLK_RIGHT => k(K_RIGHTARROW),
        SDLK_LALT | SDLK_RALT => k(K_ALT),
        SDLK_LCTRL | SDLK_RCTRL => k(K_CTRL),
        SDLK_LSHIFT | SDLK_RSHIFT => k(K_SHIFT),
        SDLK_LGUI | SDLK_RGUI => k(K_COMMAND),
        SDLK_INSERT => k(K_INS),
        SDLK_DELETE => k(K_DEL),
        SDLK_PAGEDOWN => k(K_PGDN),
        SDLK_PAGEUP => k(K_PGUP),
        SDLK_HOME => k(K_HOME),
        SDLK_END => k(K_END),
        SDLK_F1 => k(K_F1),
        SDLK_F2 => k(K_F2),
        SDLK_F3 => k(K_F3),
        SDLK_F4 => k(K_F4),
        SDLK_F5 => k(K_F5),
        SDLK_F6 => k(K_F6),
        SDLK_F7 => k(K_F7),
        SDLK_F8 => k(K_F8),
        SDLK_F9 => k(K_F9),
        SDLK_F10 => k(K_F10),
        SDLK_F11 => k(K_F11),
        SDLK_F12 => k(K_F12),
        SDLK_F13 => k(K_F13),
        SDLK_F14 => k(K_F14),
        SDLK_F15 => k(K_F15),
        SDLK_KP_7 => k(K_KP_HOME),
        SDLK_KP_8 => k(K_KP_UPARROW),
        SDLK_KP_9 => k(K_KP_PGUP),
        SDLK_KP_4 => k(K_KP_LEFTARROW),
        SDLK_KP_5 => k(K_KP_5),
        SDLK_KP_6 => k(K_KP_RIGHTARROW),
        SDLK_KP_1 => k(K_KP_END),
        SDLK_KP_2 => k(K_KP_DOWNARROW),
        SDLK_KP_3 => k(K_KP_PGDN),
        SDLK_KP_ENTER => k(K_KP_ENTER),
        SDLK_KP_0 => k(K_KP_INS),
        SDLK_KP_PERIOD => k(K_KP_DEL),
        SDLK_KP_DIVIDE => k(K_KP_SLASH),
        SDLK_KP_MINUS => k(K_KP_MINUS),
        SDLK_KP_PLUS => k(K_KP_PLUS),
        SDLK_NUMLOCKCLEAR => k(K_KP_NUMLOCK),
        SDLK_KP_MULTIPLY => k(K_KP_STAR),
        SDLK_KP_EQUALS => k(K_KP_EQUALS),
        _ => 0,
    }
}

pub unsafe fn IN_ActivateMouse() {
    if in_mouse.try_get().is_none()
        || in_mouse.get().integer() == 0
        || win!().sdl_window.is_null()
        || sdlin!().mouse_active != 0
    {
        return;
    }
    if in_nograb.get().integer() == 0 {
        SDL_SetWindowRelativeMouseMode(win!().sdl_window, true);
    }
    sdlin!().mouse_dy = 0.0;
    sdlin!().mouse_dx = sdlin!().mouse_dy;
    sdlin!().mouse_active = qtrue;
}

pub unsafe fn IN_DeactivateMouse() {
    if sdlin!().mouse_active == 0 {
        return;
    }
    if !win!().sdl_window.is_null() {
        SDL_SetWindowRelativeMouseMode(win!().sdl_window, false);
    }
    sdlin!().mouse_active = qfalse;
}

unsafe fn IN_InitJoystick() {
    let ids: *mut SDL_JoystickID;
    let mut count: c_int = 0;

    if in_joystick.get().integer() == 0 {
        return;
    }
    if !(SDL_WasInit(SDL_INIT_JOYSTICK).0 != 0) && !SDL_InitSubSystem(SDL_INIT_JOYSTICK) {
        com_printf!(c"Couldn't initialize joysticks: %s\n".as_ptr(), SDL_GetError());
        return;
    }
    ids = SDL_GetJoysticks(&mut count);
    if !ids.is_null() && count > 0 {
        sdlin!().joystick = SDL_OpenJoystick(*ids);
    }
    SDL_free(ids as *mut c_void);
    if sdlin!().joystick.is_null() {
        com_printf!(c"No joystick found.\n".as_ptr());
        return;
    }
    com_printf!(
        c"Joystick: %s, %d axes, %d buttons\n".as_ptr(),
        SDL_GetJoystickName(sdlin!().joystick),
        SDL_GetNumJoystickAxes(sdlin!().joystick),
        SDL_GetNumJoystickButtons(sdlin!().joystick),
    );
}

unsafe fn IN_ShutdownJoystick() {
    if !sdlin!().joystick.is_null() {
        SDL_CloseJoystick(sdlin!().joystick);
        sdlin!().joystick = null_mut();
    }
    if SDL_WasInit(SDL_INIT_JOYSTICK).0 != 0 {
        SDL_QuitSubSystem(SDL_INIT_JOYSTICK);
    }
}

pub unsafe extern "C-unwind" fn IN_Init() {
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

pub unsafe extern "C-unwind" fn IN_Shutdown() {
    IN_DeactivateMouse();
    IN_ShutdownJoystick();
}

/// IN_Frame: grab the mouse in game, release it to the desktop when the
/// console is down in a window, as the X11 code did.
pub unsafe extern "C-unwind" fn IN_Frame() {
    let mut want: c_int;

    want = qtrue;
    if (q3host::client().key_catchers() & KEYCATCH_CONSOLE as c_int) != 0
        && Cvar_VariableValue(c"r_fullscreen".as_ptr()) == 0.0
    {
        want = qfalse;
    }
    if !win!().sdl_window.is_null() && (SDL_GetWindowFlags(win!().sdl_window).0 & SDL_WINDOW_INPUT_FOCUS.0) == 0 {
        want = qfalse;
    }
    if want != 0 {
        IN_ActivateMouse();
    } else {
        IN_DeactivateMouse();
    }
}

pub unsafe fn IN_KeyEvent(e: *const SDL_KeyboardEvent) {
    let key = IN_TranslateKey((*e).key);

    if key != 0 {
        Sys_QueEvent(0, SE_KEY, key, (*e).down as c_int, 0, null_mut());
    }
    if !(*e).down {
        return;
    }
    // The console's line editing takes some control characters as SE_CHAR,
    // which X11 produced from the key press: backspace and ctrl-letter
    // (ctrl-v pastes, ctrl-a/e move, ctrl-h deletes...).
    if (*e).key == SDLK_BACKSPACE {
        Sys_QueEvent(0, SE_CHAR, b'\x08' as c_int, 0, 0, null_mut());
    } else if ((*e).r#mod.0 & SDL_KMOD_CTRL.0) != 0 && (*e).key.0 >= b'a' as u32 && (*e).key.0 <= b'z' as u32 {
        Sys_QueEvent(0, SE_CHAR, ((*e).key.0 - b'a' as u32 + 1) as c_int, 0, 0, null_mut());
    }
}

/// IN_TextEvent: typed text, as Latin-1 characters (Quake's character set).
pub unsafe fn IN_TextEvent(text: *const c_char) {
    let mut s = text as *const u8;

    while *s != 0 {
        let c: c_int;

        if *s < 0x80 {
            c = *s as c_int;
            s = s.add(1);
        } else if (*s & 0xe0) == 0xc0 && (*s.add(1) & 0xc0) == 0x80 {
            c = ((*s as c_int & 0x1f) << 6) | (*s.add(1) as c_int & 0x3f);
            s = s.add(2);
        } else {
            // outside Latin-1: skip the whole character
            s = s.add(1);
            while (*s & 0xc0) == 0x80 {
                s = s.add(1);
            }
            continue;
        }
        if c >= 0x20 && c != 0x7f {
            Sys_QueEvent(0, SE_CHAR, c, 0, 0, null_mut());
        }
    }
}

pub unsafe fn IN_MouseButton(button: Uint8, down: c_int) {
    let key: c_int = match button as i32 {
        SDL_BUTTON_LEFT => k(K_MOUSE1),
        SDL_BUTTON_RIGHT => k(K_MOUSE2),
        SDL_BUTTON_MIDDLE => k(K_MOUSE3),
        SDL_BUTTON_X1 => k(K_MOUSE4),
        SDL_BUTTON_X2 => k(K_MOUSE5),
        _ => return,
    };
    Sys_QueEvent(0, SE_KEY, key, down, 0, null_mut());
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

pub unsafe fn IN_JoyAxis(axis: c_int, mut value: Sint16) {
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

/// Sys_SendKeyEvents: turn pending SDL events into Quake events.
pub unsafe extern "C-unwind" fn Sys_SendKeyEvents() {
    let mut e: SDL_Event = std::mem::zeroed();

    if SDL_WasInit(SDL_INIT_VIDEO).0 == 0 {
        return;
    }
    if !win!().sdl_window.is_null() && !SDL_TextInputActive(win!().sdl_window) {
        SDL_StartTextInput(win!().sdl_window);
    }

    while SDL_PollEvent(&mut e) {
        match SDL_EventType(e.r#type) {
            SDL_EVENT_KEY_DOWN | SDL_EVENT_KEY_UP => {
                IN_KeyEvent(&e.key);
            }
            SDL_EVENT_TEXT_INPUT => {
                IN_TextEvent(e.text.text);
            }
            SDL_EVENT_MOUSE_MOTION => {
                if sdlin!().mouse_active != 0 {
                    sdlin!().mouse_dx += e.motion.xrel;
                    sdlin!().mouse_dy += e.motion.yrel;
                }
            }
            SDL_EVENT_MOUSE_BUTTON_DOWN | SDL_EVENT_MOUSE_BUTTON_UP => {
                if sdlin!().mouse_active != 0 {
                    IN_MouseButton(e.button.button, e.button.down as c_int);
                }
            }
            SDL_EVENT_MOUSE_WHEEL => {
                if e.wheel.y > 0.0 {
                    Sys_QueEvent(0, SE_KEY, k(K_MWHEELUP), qtrue, 0, null_mut());
                    Sys_QueEvent(0, SE_KEY, k(K_MWHEELUP), qfalse, 0, null_mut());
                } else if e.wheel.y < 0.0 {
                    Sys_QueEvent(0, SE_KEY, k(K_MWHEELDOWN), qtrue, 0, null_mut());
                    Sys_QueEvent(0, SE_KEY, k(K_MWHEELDOWN), qfalse, 0, null_mut());
                }
            }
            SDL_EVENT_JOYSTICK_BUTTON_DOWN | SDL_EVENT_JOYSTICK_BUTTON_UP => {
                if e.jbutton.button < 32 {
                    Sys_QueEvent(
                        0,
                        SE_KEY,
                        k(K_JOY1) + e.jbutton.button as c_int,
                        e.jbutton.down as c_int,
                        0,
                        null_mut(),
                    );
                }
            }
            SDL_EVENT_JOYSTICK_AXIS_MOTION => {
                IN_JoyAxis(e.jaxis.axis as c_int, e.jaxis.value);
            }
            SDL_EVENT_WINDOW_FOCUS_LOST => {
                IN_DeactivateMouse();
            }
            SDL_EVENT_QUIT => {
                Cbuf_ExecuteText(EXEC_APPEND, c"quit\n".as_ptr());
            }
            _ => {}
        }
    }
    IN_SendMouseMotion();
}

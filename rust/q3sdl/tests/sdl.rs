//! q3sdl's behaviour: the SDL keycode table, SDL events turned into Quake
//! events (through q3platform's Sys_QueEvent), GLW_InitExtensions, the qgl
//! table and gl.log, the sound ring handed to SDL, SNDDMA_Init's format,
//! and GLimp_Init's window and device. The expected values are written out
//! here; the C SDL layer these were once compared with was the fork's own,
//! not id's, and is gone.
//!
//! The engine around it is q3ref-platform's shim (Com_Printf, the cvars,
//! logged to one output buffer) and its shim_sdl.c (glConfig, ri, cls, dma,
//! the r_* cvars).
//!
//! SDL's video runs on its offscreen driver, or, with Q3SDL_XVFB=1 (set it
//! only under xvfb-run), on the X server of DISPLAY; the GLimp_Init test
//! (a window and a Vulkan device) runs only then. Never on a desktop.
#![allow(non_snake_case, non_upper_case_globals, static_mut_refs, clippy::missing_safety_doc)]

use proptest::prelude::*;
use q3platform::unix_main as um;
use q3ref_platform as cref;
use q3sdl::engine::*;
use q3sdl::{linux_qgl as qgl, sdl_glimp as gl, sdl_input as inp, sdl_snd as snd};
use sdl3_sys::everything::*;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::ptr::{addr_of, addr_of_mut, null_mut};
use std::sync::{Mutex, MutexGuard};

/// unix_main.c's Sys_Quit and Sys_Error call it (cl_main.c in the game)
#[no_mangle]
extern "C" fn CL_Shutdown() {
    let s = "[CL_Shutdown]";
    unsafe { cref::plt_out_append(s.as_ptr() as *const c_char, s.len() as c_int) }
}

static LOCK: Mutex<()> = Mutex::new(());

fn lock() -> MutexGuard<'static, ()> {
    let g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    unsafe {
        if !INIT {
            INIT = true;
            cref::plt_sdl_init();
        }
    }
    cref::take_output();
    g
}
static mut INIT: bool = false;

fn out() -> String {
    cref::take_output()
}

fn cs(s: &str) -> CString {
    CString::new(s).unwrap()
}

unsafe fn cstr(p: *const c_char) -> String {
    if p.is_null() {
        return "(NULL)".into();
    }
    String::from_utf8_lossy(CStr::from_ptr(p).to_bytes()).into_owned()
}

fn xvfb() -> bool {
    std::env::var("Q3SDL_XVFB").is_ok_and(|v| v == "1") && std::env::var("DISPLAY").is_ok()
}

/// SDL's video driver: offscreen, or X11 under Xvfb (see the top; never
/// Wayland, which would be the desktop's)
unsafe fn video_hint() {
    let driver = if xvfb() { c"x11" } else { c"offscreen" };
    SDL_SetHint(SDL_HINT_VIDEO_DRIVER, driver.as_ptr());
    SDL_SetHint(SDL_HINT_AUDIO_DRIVER, c"dummy".as_ptr());
}

/// q3vk's entry point for a GL function name
fn vk_proc(name: &str) -> usize {
    unsafe { q3vk::qvk_get_proc_address(cs(name).as_ptr()) as usize }
}

unsafe fn cvar(name: &CStr, value: &str) -> *mut cvar_t {
    cref::plt_cvar(name.as_ptr(), cs(value).as_ptr()) as *mut cvar_t
}

// ---------------------------------------------------------------------------
// layouts

/// bindgen's structs against the C compiler's, for the structs the SDL
/// layer shares with the renderer, the client and cgame (glconfig_t);
/// internal state: only with Q3H_STATE=1
#[test]
fn layouts() {
    if !q3testkit::state::enabled() {
        return;
    }
    unsafe {
        assert_eq!(std::mem::size_of::<glconfig_t>() as c_int, cref::plt_sizeof_glconfig_t());
        assert_eq!(std::mem::size_of::<glstate_t>() as c_int, cref::plt_sizeof_glstate_t());
        assert_eq!(std::mem::size_of::<refimport_t>() as c_int, cref::plt_sizeof_refimport_t());
        assert_eq!(std::mem::size_of::<clientStatic_t>() as c_int, cref::plt_sizeof_clientStatic_t());
        assert_eq!(std::mem::offset_of!(clientStatic_t, keyCatchers) as c_int, cref::plt_offsetof_keyCatchers());
        assert_eq!(std::mem::size_of::<dma_t>() as c_int, cref::plt_sizeof_dma_t());
    }
}

// ---------------------------------------------------------------------------
// sdl_input.rs

fn tr(k: u32) -> c_int {
    inp::IN_TranslateKey(SDL_Keycode(k))
}

/// IN_TranslateKey: printable ASCII is itself (capitals lower-cased), the
/// named keys their K_* number, everything else 0
#[test]
fn translate_key_table() {
    for k in 0x20u32..0x7f {
        assert_eq!(tr(k), (k as u8).to_ascii_lowercase() as c_int, "keycode {k:#x}");
    }
    let named = [
        (SDLK_TAB, K_TAB),
        (SDLK_RETURN, K_ENTER),
        (SDLK_ESCAPE, K_ESCAPE),
        (SDLK_BACKSPACE, K_BACKSPACE),
        (SDLK_DELETE, K_DEL),
        (SDLK_CAPSLOCK, K_CAPSLOCK),
        (SDLK_PAUSE, K_PAUSE),
        (SDLK_UP, K_UPARROW),
        (SDLK_LEFT, K_LEFTARROW),
        (SDLK_RALT, K_ALT),
        (SDLK_LCTRL, K_CTRL),
        (SDLK_RSHIFT, K_SHIFT),
        (SDLK_LGUI, K_COMMAND),
        (SDLK_INSERT, K_INS),
        (SDLK_PAGEDOWN, K_PGDN),
        (SDLK_END, K_END),
        (SDLK_F1, K_F1),
        (SDLK_F12, K_F12),
        (SDLK_F15, K_F15),
        (SDLK_KP_7, K_KP_HOME),
        (SDLK_KP_5, K_KP_5),
        (SDLK_KP_0, K_KP_INS),
        (SDLK_KP_PERIOD, K_KP_DEL),
        (SDLK_KP_ENTER, K_KP_ENTER),
        (SDLK_KP_MULTIPLY, K_KP_STAR),
        (SDLK_KP_EQUALS, K_KP_EQUALS),
        (SDLK_NUMLOCKCLEAR, K_KP_NUMLOCK),
    ];
    for (sdl, q) in named {
        assert_eq!(tr(sdl.0), q as c_int, "keycode {:#x}", sdl.0);
    }
    for k in [0, 0x1f, 0x80, 0xe9, 0x263a, SDLK_F16.0, SDLK_PRINTSCREEN.0, SDLK_SCROLLLOCK.0, SDLK_MENU.0, 0x4000_01ff, u32::MAX] {
        assert_eq!(tr(k), 0, "keycode {k:#x}");
    }
    // every keycode SDL has (the low Unicode plane, the scancode keys, the
    // extended keys): the 95 printable ones and 58 named ones
    let ranges = [0u32..0x11000, 0x4000_0000..0x4000_0300, 0x2000_0000..0x2000_0100];
    let n = ranges.into_iter().flatten().filter(|&k| tr(k) != 0).count();
    assert_eq!(n, 95 + 58);
}

type Ev = (u32, c_int, c_int, c_int);

fn ev_key(k: impl TryInto<c_int>, down: bool) -> Ev {
    (SE_KEY, k.try_into().ok().unwrap(), down as c_int, 0)
}
fn ev_char(c: impl TryInto<c_int>) -> Ev {
    (SE_CHAR, c.try_into().ok().unwrap(), 0, 0)
}

/// The events queued since the last call, without their times
unsafe fn take_events() -> Vec<Ev> {
    let mut v = Vec::new();
    while um::eventTail < um::eventHead {
        let e: cref::SysEvent = std::mem::transmute(um::eventQue[(um::eventTail & 255) as usize]);
        v.push((e.evType, e.evValue, e.evValue2, e.evPtrLength));
        um::eventTail += 1;
    }
    v
}

unsafe fn input_cvars(debug: &str, threshold: &str) {
    inp::in_mouse = cvar(c"in_mouse", "1");
    inp::in_nograb = cvar(c"in_nograb", "0");
    inp::in_joystick = cvar(c"in_joystick", "0");
    inp::in_joystickDebug = cvar(c"in_debugjoystick", debug);
    inp::joy_threshold = cvar(c"joy_threshold", threshold);
}

fn key_event(key: u32, mods: u16, down: bool, repeat: bool) -> SDL_KeyboardEvent {
    let mut e: SDL_KeyboardEvent = unsafe { std::mem::zeroed() };
    e.r#type = if down { SDL_EVENT_KEY_DOWN } else { SDL_EVENT_KEY_UP };
    e.key = SDL_Keycode(key);
    e.r#mod = SDL_Keymod(mods);
    e.down = down;
    e.repeat = repeat;
    e
}

/// IN_KeyEvent: SE_KEY for keys Quake has, SE_CHAR for backspace and
/// ctrl-letters on the way down
#[test]
fn key_events() {
    let _g = lock();
    let ctrl = SDL_KMOD_LCTRL.0;
    let cases: &[(u32, u16, bool, bool, &[Ev])] = &[
        (SDLK_A.0, 0, true, false, &[ev_key(b'a', true)]),
        (SDLK_A.0, 0, false, false, &[ev_key(b'a', false)]),
        (SDLK_A.0, 0, true, true, &[ev_key(b'a', true)]),
        (b'Q' as u32, SDL_KMOD_SHIFT.0, true, false, &[ev_key(b'q', true)]),
        (SDLK_C.0, ctrl, true, false, &[ev_key(b'c', true), ev_char(3)]),
        (SDLK_Z.0, SDL_KMOD_RCTRL.0, true, false, &[ev_key(b'z', true), ev_char(26)]),
        (SDLK_C.0, ctrl, false, false, &[ev_key(b'c', false)]),
        (SDLK_1.0, ctrl, true, false, &[ev_key(b'1', true)]),
        (SDLK_BACKSPACE.0, 0, true, false, &[ev_key(K_BACKSPACE, true), ev_char(8)]),
        (SDLK_BACKSPACE.0, 0, false, false, &[ev_key(K_BACKSPACE, false)]),
        (SDLK_F1.0, ctrl, true, false, &[ev_key(K_F1, true)]),
        (SDLK_GRAVE.0, SDL_KMOD_SHIFT.0, true, false, &[ev_key(b'`', true)]),
        (0x4000_01ff, 0, true, false, &[]),
        (0x4000_01ff, ctrl, true, false, &[]),
    ];
    unsafe {
        take_events();
        for &(k, m, d, r, want) in cases {
            inp::IN_KeyEvent(&key_event(k, m, d, r));
            assert_eq!(take_events(), want, "key {k:#x} mods {m:#x} down {d}");
        }
        assert_eq!(out(), "");
    }
}

unsafe fn text(bytes: &[u8]) -> Vec<Ev> {
    let t = CString::new(bytes).unwrap();
    inp::IN_TextEvent(t.as_ptr());
    take_events()
}

/// IN_TextEvent: one SE_CHAR per one- or two-byte UTF-8 character, not for
/// control characters; longer characters and broken bytes are skipped
#[test]
fn text_events() {
    let _g = lock();
    unsafe {
        take_events();
        let chars = |v: &[c_int]| v.iter().map(|&c| ev_char(c)).collect::<Vec<_>>();
        assert_eq!(text(b"hello"), chars(&[104, 101, 108, 108, 111]));
        assert_eq!(text("\u{e9}t\u{e9}".as_bytes()), chars(&[0xe9, 0x74, 0xe9]));
        assert_eq!(text("\u{263a}x\u{1f600}y".as_bytes()), chars(&[0x78, 0x79]));
        assert_eq!(text(b"\x01a\x7fb\x1f\t"), chars(&[0x61, 0x62]));
        // two bytes pass whole, past Latin-1 too
        assert_eq!(text("\u{ff}\u{100}\u{7ff}".as_bytes()), chars(&[0xff, 0x100, 0x7ff]));
        // a lead byte before the end, a lone continuation byte
        assert_eq!(text(b"\xc3"), chars(&[]));
        assert_eq!(text(b"\x80\x80A\xc3("), chars(&[0x41, 0x28]));
        assert_eq!(text(b""), chars(&[]));
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 256, ..ProptestConfig::default() })]

    /// on valid UTF-8, the characters below U+0800 that are not controls
    #[test]
    fn text_any(t in "\\PC{0,16}") {
        let _g = lock();
        unsafe {
            take_events();
            let want: Vec<Ev> = t.chars().map(|c| c as c_int).filter(|&c| (0x20..0x800).contains(&c) && c != 0x7f).map(ev_char).collect();
            prop_assert_eq!(text(t.as_bytes()), want);
        }
    }
}

/// IN_MouseButton, IN_SendMouseMotion (whole pixels, the rest kept),
/// IN_JoyAxis (the dead zone, then -128..127)
#[test]
fn mouse_and_joystick() {
    let _g = lock();
    unsafe {
        take_events();
        input_cvars("0", "0.15");
        for (b, k) in [(1u8, K_MOUSE1), (2, K_MOUSE3), (3, K_MOUSE2), (4, K_MOUSE4), (5, K_MOUSE5)] {
            inp::IN_MouseButton(b, 1);
            inp::IN_MouseButton(b, 0);
            assert_eq!(take_events(), [ev_key(k, true), ev_key(k, false)], "button {b}");
        }
        for b in [0u8, 6, 9, 255] {
            inp::IN_MouseButton(b, 1);
            assert_eq!(take_events(), [], "button {b}");
        }

        inp::mouse_dx = 2.75;
        inp::mouse_dy = -3.5;
        inp::IN_SendMouseMotion();
        assert_eq!(take_events(), [(SE_MOUSE, 2, -3, 0)]);
        // the remainder kept shows in the next motion (below)
        if q3testkit::state::enabled() {
            assert_eq!((inp::mouse_dx, inp::mouse_dy), (0.75, -0.5));
        }
        inp::IN_SendMouseMotion();
        assert_eq!(take_events(), []);
        inp::mouse_dx += 0.5;
        inp::IN_SendMouseMotion();
        assert_eq!(take_events(), [(SE_MOUSE, 1, 0, 0)]);
        if q3testkit::state::enabled() {
            assert_eq!((inp::mouse_dx, inp::mouse_dy), (0.25, -0.5));
        }
        inp::mouse_dx = 0.0;
        inp::mouse_dy = 0.0;

        let axis = |a: c_int, v: c_int| (SE_JOYSTICK_AXIS, a, v, 0);
        for (a, v, want) in [
            (0, 32767i16, vec![axis(0, 127)]),
            (1, -32768, vec![axis(1, -128)]),
            (5, -5000, vec![axis(5, -19)]),
            (2, 4900, vec![axis(2, 0)]),
            (3, -4900, vec![axis(3, 0)]),
            (6, 32767, vec![]),
            (200, 32767, vec![]),
        ] {
            inp::IN_JoyAxis(a, v);
            assert_eq!(take_events(), want, "axis {a} {v}");
        }
        input_cvars("1", "0");
        inp::IN_JoyAxis(4, 100);
        inp::IN_JoyAxis(9, 100);
        assert_eq!(take_events(), [axis(4, 0)]);
        assert_eq!(out(), "joystick axis 4: 100\n");
    }
}

/// IN_Init, IN_Frame, IN_Shutdown without a window: the cvars, the
/// joystick (none under test), the mouse that cannot be grabbed
#[test]
fn input_init_frame_shutdown() {
    let _g = lock();
    unsafe {
        let video = SDL_WasInit(SDL_INIT_VIDEO).0 != 0;
        for (joy, catchers, fullscreen) in [("0", 0, "1"), ("1", 0, "0"), ("0", KEYCATCH_CONSOLE as c_int, "0")] {
            cvar(c"in_joystick", joy);
            cvar(c"r_fullscreen", fullscreen);
            cls.keyCatchers = catchers;
            inp::IN_Init();
            inp::IN_Frame();
            let init = out();
            assert_eq!(inp::mouse_active, 0, "no window: no mouse");
            inp::IN_Shutdown();
            assert_eq!(out(), "");
            let joy_line = if joy == "1" { "No joystick found.\n" } else { "" };
            assert_eq!(
                init,
                format!(
                    "\n------- Input Initialization -------\n\
                     [Cvar_Get in_mouse 1 1][Cvar_Get in_dgamouse 1 1][Cvar_Get in_nograb 0 0]\
                     [Cvar_Get in_joystick 0 33][Cvar_Get in_debugjoystick 0 256][Cvar_Get joy_threshold 0.15 1]\
                     {joy_line}------------------------------------\n"
                ),
                "joystick {joy}"
            );
            // with the mouse marked active, IN_Frame in the console of a
            // window lets it go
            inp::mouse_active = 1;
            inp::IN_Frame();
            assert_eq!(inp::mouse_active, (catchers == 0) as c_int, "catchers {catchers}");
            inp::mouse_active = 0;
            assert_eq!(out(), "");
        }
        assert_eq!(SDL_WasInit(SDL_INIT_VIDEO).0 != 0, video);
        assert_eq!(SDL_WasInit(SDL_INIT_JOYSTICK).0, 0);
        cls.keyCatchers = 0;
        cvar(c"in_joystick", "0");
        cvar(c"r_fullscreen", "1");
    }
}

/// Sys_SendKeyEvents on SDL's event queue
#[test]
fn sdl_event_pump() {
    let _g = lock();
    unsafe {
        // no video: nothing
        inp::Sys_SendKeyEvents();
        assert_eq!(out(), "");

        video_hint();
        assert!(SDL_InitSubSystem(SDL_INIT_VIDEO), "{}", cstr(SDL_GetError()));
        input_cvars("1", "0.15");
        let texts: Vec<CString> = ["hello", "\u{e9}t\u{e9}", "\u{263a}x", ""].iter().map(|s| cs(s)).collect();
        let mut evs: Vec<SDL_Event> = Vec::new();
        let mut want: Vec<Ev> = Vec::new();
        for (k, m, d, w) in [
            (SDLK_A.0, 0u16, true, vec![ev_key(b'a', true)]),
            (SDLK_A.0, 0, false, vec![ev_key(b'a', false)]),
            (SDLK_C.0, SDL_KMOD_LCTRL.0, true, vec![ev_key(b'c', true), ev_char(3)]),
            (SDLK_BACKSPACE.0, 0, true, vec![ev_key(K_BACKSPACE, true), ev_char(8)]),
            (SDLK_F1.0, 0, true, vec![ev_key(K_F1, true)]),
            (SDLK_GRAVE.0, SDL_KMOD_SHIFT.0, true, vec![ev_key(b'`', true)]),
            (0x4000_01ff, 0, true, vec![]),
        ] {
            let mut e: SDL_Event = std::mem::zeroed();
            e.key = key_event(k, m, d, false);
            evs.push(e);
            want.extend(w);
        }
        for t in &texts {
            let mut e: SDL_Event = std::mem::zeroed();
            e.text.r#type = SDL_EVENT_TEXT_INPUT;
            e.text.text = t.as_ptr();
            evs.push(e);
        }
        want.extend([104, 101, 108, 108, 111, 0xe9, 0x74, 0xe9, 0x78].map(ev_char));
        // summed, sent once at the end
        for (xr, yr) in [(1.5f32, -2.25f32), (0.75, 0.5), (-10.0, 300.0)] {
            let mut e: SDL_Event = std::mem::zeroed();
            e.motion.r#type = SDL_EVENT_MOUSE_MOTION;
            e.motion.xrel = xr;
            e.motion.yrel = yr;
            evs.push(e);
        }
        for (b, d) in [(1u8, true), (1, false), (3, true), (4, true), (5, false), (9, true)] {
            let mut e: SDL_Event = std::mem::zeroed();
            e.button.r#type = if d { SDL_EVENT_MOUSE_BUTTON_DOWN } else { SDL_EVENT_MOUSE_BUTTON_UP };
            e.button.button = b;
            e.button.down = d;
            evs.push(e);
        }
        want.extend([
            ev_key(K_MOUSE1, true),
            ev_key(K_MOUSE1, false),
            ev_key(K_MOUSE2, true),
            ev_key(K_MOUSE4, true),
            ev_key(K_MOUSE5, false),
        ]);
        for y in [1.0f32, -2.0, 0.0, 0.25] {
            let mut e: SDL_Event = std::mem::zeroed();
            e.wheel.r#type = SDL_EVENT_MOUSE_WHEEL;
            e.wheel.y = y;
            evs.push(e);
        }
        want.extend([
            ev_key(K_MWHEELUP, true),
            ev_key(K_MWHEELUP, false),
            ev_key(K_MWHEELDOWN, true),
            ev_key(K_MWHEELDOWN, false),
            ev_key(K_MWHEELUP, true),
            ev_key(K_MWHEELUP, false),
        ]);
        for (b, d) in [(0u8, true), (31, false), (32, true), (200, true)] {
            let mut e: SDL_Event = std::mem::zeroed();
            e.jbutton.r#type = if d { SDL_EVENT_JOYSTICK_BUTTON_DOWN } else { SDL_EVENT_JOYSTICK_BUTTON_UP };
            e.jbutton.button = b;
            e.jbutton.down = d;
            evs.push(e);
        }
        want.extend([ev_key(K_JOY1, true), ev_key(K_JOY1 + 31, false)]);
        for (a, v) in [(0u8, 32767i16), (1, -32768), (5, 1000), (15, -20000), (16, 30000), (200, 5)] {
            let mut e: SDL_Event = std::mem::zeroed();
            e.jaxis.r#type = SDL_EVENT_JOYSTICK_AXIS_MOTION;
            e.jaxis.axis = a;
            e.jaxis.value = v;
            evs.push(e);
        }
        want.extend([(SE_JOYSTICK_AXIS, 0, 127, 0), (SE_JOYSTICK_AXIS, 1, -128, 0), (SE_JOYSTICK_AXIS, 5, 0, 0)]);
        {
            let mut e: SDL_Event = std::mem::zeroed();
            e.r#type = SDL_EVENT_QUIT.0;
            evs.push(e);
            let mut e: SDL_Event = std::mem::zeroed();
            e.window.r#type = SDL_EVENT_WINDOW_FOCUS_LOST;
            evs.push(e);
            // after the focus is lost, the mouse is not active
            let mut e: SDL_Event = std::mem::zeroed();
            e.button.r#type = SDL_EVENT_MOUSE_BUTTON_DOWN;
            e.button.button = 1;
            e.button.down = true;
            evs.push(e);
        }
        want.push((SE_MOUSE, -7, 298, 0));

        // drop what SDL queued itself
        let mut e: SDL_Event = std::mem::zeroed();
        while SDL_PollEvent(&mut e) {}
        for ev in &evs {
            let mut ev = *ev;
            assert!(SDL_PushEvent(&mut ev), "{}", cstr(SDL_GetError()));
        }
        take_events();
        inp::mouse_active = 1;
        inp::mouse_dx = 0.0;
        inp::mouse_dy = 0.0;
        inp::Sys_SendKeyEvents();
        assert_eq!(take_events(), want);
        assert_eq!(
            out(),
            "joystick axis 0: 32767\njoystick axis 1: -32768\njoystick axis 5: 1000\n[Cbuf_ExecuteText 2 quit\n]"
        );
        assert_eq!(inp::mouse_active, 0);
        if q3testkit::state::enabled() {
            assert_eq!((inp::mouse_dx, inp::mouse_dy), (-0.75, 0.25));
        }
        inp::mouse_dx = 0.0;
        inp::mouse_dy = 0.0;
        SDL_QuitSubSystem(SDL_INIT_VIDEO);
    }
}

// ---------------------------------------------------------------------------
// sdl_glimp.rs

const EXT_FNS: &[&str] = &["glMultiTexCoord2fARB", "glActiveTextureARB", "glClientActiveTextureARB", "glLockArraysEXT", "glUnlockArraysEXT"];

/// the extension pointers GLW_InitExtensions sets
unsafe fn ext_ptrs() -> [usize; 5] {
    [
        std::mem::transmute::<_, usize>(qgl::qglMultiTexCoord2fARB),
        std::mem::transmute::<_, usize>(qgl::qglActiveTextureARB),
        std::mem::transmute::<_, usize>(qgl::qglClientActiveTextureARB),
        std::mem::transmute::<_, usize>(qgl::qglLockArraysEXT),
        std::mem::transmute::<_, usize>(qgl::qglUnlockArraysEXT),
    ]
}

unsafe fn clear_ext_ptrs() {
    qgl::qglMultiTexCoord2fARB = None;
    qgl::qglActiveTextureARB = None;
    qgl::qglClientActiveTextureARB = None;
    qgl::qglLockArraysEXT = None;
    qgl::qglUnlockArraysEXT = None;
}

/// GLW_InitExtensions: what it prints, sets in glConfig and binds, for an
/// extension string, the cvars and the texture units glConfig holds (q3vk's
/// glGetIntegerv does nothing without a device)
#[test]
fn init_extensions() {
    let _g = lock();
    const ALL: &str = "GL_S3_s3tc GL_EXT_texture_env_add GL_ARB_multitexture GL_EXT_compiled_vertex_array";
    let vk: Vec<usize> = EXT_FNS.iter().map(|n| vk_proc(n)).collect();
    assert!(vk.iter().all(|&p| p != 0));
    let (multi, cva) = ([vk[0], vk[1], vk[2], 0, 0], [0, 0, 0, vk[3], vk[4]]);
    let both: [usize; 5] = std::array::from_fn(|i| multi[i] | cva[i]);
    let none = [0usize; 5];
    // (extensions, units, r_allowExtensions, compressed, env_add, multi, cva) ->
    // (printed, textureCompression, textureEnvAddAvailable, pointers)
    let using = "Initializing OpenGL extensions\n";
    let cases: &[(&str, c_int, [&str; 5], String, u32, u32, [usize; 5])] = &[
        (ALL, 2, ["1", "1", "1", "1", "1"],
         format!("{using}...using GL_S3_s3tc\n...using GL_EXT_texture_env_add\n...using GL_ARB_multitexture\n...using GL_EXT_compiled_vertex_array\n"),
         TC_S3TC, 1, both),
        (ALL, 2, ["1", "0", "0", "0", "0"],
         format!("{using}...ignoring GL_S3_s3tc\n...ignoring GL_EXT_texture_env_add\n...ignoring GL_ARB_multitexture\n...ignoring GL_EXT_compiled_vertex_array\n"),
         TC_NONE, 0, none),
        (ALL, 1, ["1", "0", "1", "1", "1"],
         format!("{using}...ignoring GL_S3_s3tc\n...using GL_EXT_texture_env_add\n...not using GL_ARB_multitexture, < 2 texture units\n...using GL_EXT_compiled_vertex_array\n"),
         TC_NONE, 1, cva),
        (ALL, 8, ["0", "1", "1", "1", "1"], "*** IGNORING OPENGL EXTENSIONS ***\n".into(), TC_NONE, 0, none),
        ("", 2, ["1", "1", "1", "1", "1"],
         format!("{using}...GL_S3_s3tc not found\n...GL_EXT_texture_env_add not found\n...GL_ARB_multitexture not found\n...GL_EXT_compiled_vertex_array not found\n"),
         TC_NONE, 0, none),
        // case does not matter
        ("gl_s3_S3TC gl_arb_MULTITEXTURE", 4, ["1", "1", "1", "1", "1"],
         format!("{using}...using GL_S3_s3tc\n...GL_EXT_texture_env_add not found\n...using GL_ARB_multitexture\n...GL_EXT_compiled_vertex_array not found\n"),
         TC_S3TC, 0, multi),
        // a substring is enough, a prefix is not
        ("xGL_EXT_texture_env_addGL_ARB_multitextur GL_EXT_compiled_vertex_arra", 2, ["1", "1", "1", "1", "1"],
         format!("{using}...GL_S3_s3tc not found\n...using GL_EXT_texture_env_add\n...GL_ARB_multitexture not found\n...GL_EXT_compiled_vertex_array not found\n"),
         TC_NONE, 1, none),
    ];
    unsafe {
        assert_eq!(qgl::QGL_Init(c"vulkan".as_ptr()), qtrue);
        out();
        for (ext, units, cv, printed, tc, envadd, ptrs) in cases {
            for (name, v) in
                [c"r_allowExtensions", c"r_ext_compressed_textures", c"r_ext_texture_env_add", c"r_ext_multitexture", c"r_ext_compiled_vertex_array"]
                    .into_iter()
                    .zip(cv)
            {
                cvar(name, v);
            }
            std::ptr::write_bytes(addr_of_mut!(glConfig), 0, 1);
            libc::strcpy(addr_of_mut!(glConfig.extensions_string) as *mut c_char, cs(ext).as_ptr());
            glConfig.maxActiveTextures = *units;
            clear_ext_ptrs();
            gl::GLW_InitExtensions();
            let what = format!("{ext:?} {units} {cv:?}");
            assert_eq!(&out(), printed, "{what}");
            assert_eq!(glConfig.textureCompression, *tc, "{what}");
            assert_eq!(glConfig.textureEnvAddAvailable as u32, *envadd, "{what}");
            assert_eq!(glConfig.maxActiveTextures, *units, "{what}");
            assert_eq!(&ext_ptrs(), ptrs, "{what}");
        }
        clear_ext_ptrs();
        qgl::QGL_Shutdown();
        std::ptr::write_bytes(addr_of_mut!(glConfig), 0, 1);
        out();
    }
}

#[test]
fn glimp_stubs() {
    let _g = lock();
    unsafe {
        let mut ramp = [7u8; 256];
        gl::GLimp_SetGamma(ramp.as_mut_ptr(), ramp.as_mut_ptr(), ramp.as_mut_ptr());
        assert_eq!(ramp, [7u8; 256]);
        // nothing to log to, nothing up
        gl::GLimp_LogComment(c"x".as_ptr() as *mut c_char);
        gl::GLimp_EndFrame();
        assert_eq!(out(), "");
    }
}

/// GLimp_EndFrame checks r_logFile every frame, as linux_glimp.c's did
/// (QGL_EnableLogging), so setting it starts gl.log
#[test]
fn end_frame_logging() {
    let _g = lock();
    unsafe {
        assert_eq!(qgl::QGL_Init(c"vulkan".as_ptr()), qtrue);
        let dir = std::env::current_exe().unwrap().parent().unwrap().join(format!("q3sdl-endframe-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        cvar(c"fs_basepath", dir.to_str().unwrap());
        cvar(c"r_logFile", "0");
        out();
        gl::GLimp_EndFrame();
        assert_eq!(out(), "");
        cvar(c"r_logFile", "2");
        gl::GLimp_EndFrame();
        let o = out().replace(dir.to_str().unwrap(), "DIR");
        assert_eq!(o, "[Cvar_Get fs_basepath  0]QGL_EnableLogging(2): writing DIR/gl.log\n");
        gl::GLimp_EndFrame();
        gl::GLimp_EndFrame();
        gl::GLimp_EndFrame();
        assert_eq!(out(), "[Cvar_Set r_logFile 1][Cvar_Set r_logFile 0]");
        assert!(dir.join("gl.log").exists());
        qgl::QGL_Shutdown();
        // the log stays open for the process, as id's did; close it for the
        // other tests
        libc::fclose(gl::glw_state.log_fp);
        gl::glw_state.log_fp = null_mut();
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

// ---------------------------------------------------------------------------
// linux_qgl.rs

/// The qgl pointers by name
unsafe fn rust_qgl() -> Vec<(String, usize, usize)> {
    qgl::qgl_table().iter().map(|&(n, q, d)| (n.to_string(), q as usize, d as usize)).collect()
}

/// QGL_Init binds each core pointer to q3vk's function of that name (all
/// 64 exist), QGL_Shutdown clears them; logging points them at wrappers
/// that write each call to gl.log, counting r_logFile down a frame per
/// QGL_EnableLogging
#[test]
fn qgl_init_and_logging() {
    let _g = lock();
    unsafe {
        qgl::QGL_Shutdown();
        assert!(rust_qgl().iter().all(|e| e.1 == 0));

        // an OpenGL library name: refused
        assert_eq!(qgl::QGL_Init(c"libGL.so.1".as_ptr()), qfalse);
        assert_eq!(out(), "QGL_Init: no OpenGL in this build, only vulkan\n");
        assert!(rust_qgl().iter().all(|e| e.1 == 0));

        assert_eq!(qgl::QGL_Init(c"vulkan".as_ptr()), qtrue);
        assert_eq!(out(), "");
        let t = rust_qgl();
        assert_eq!(t.len(), qgl::QGL_COUNT);
        for (n, q, d) in &t {
            let vk = vk_proc(&n[1..]);
            assert!(vk != 0, "{n}: q3vk has none");
            assert_eq!((*q, *d), (vk, vk), "{n}");
        }
        assert_eq!(ext_ptrs(), [0; 5], "QGL_Init clears the extensions");

        // logging: to fs_basepath/gl.log
        let dir = std::env::current_exe().unwrap().parent().unwrap().join(format!("q3sdl-gllog-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        cvar(c"fs_basepath", dir.to_str().unwrap());
        cvar(c"r_logFile", "3");
        qgl::QGL_EnableLogging(1);
        let o = out().replace(dir.to_str().unwrap(), "DIR");
        assert_eq!(o, "[Cvar_Get fs_basepath  0]QGL_EnableLogging(3): writing DIR/gl.log\n");
        let logging = rust_qgl();
        for (n, q, d) in &logging {
            assert!(*q != 0 && q != d, "{n}: not the wrapper");
        }
        call_some_gl();
        gl::GLimp_LogComment(c"a comment\n".as_ptr() as *mut c_char);
        // counts r_logFile down to 0, then turns it off
        qgl::QGL_EnableLogging(1);
        qgl::QGL_EnableLogging(1);
        assert_eq!(rust_qgl(), logging);
        qgl::QGL_EnableLogging(1);
        assert_eq!(rust_qgl(), t);
        qgl::QGL_EnableLogging(0);
        assert_eq!(rust_qgl(), t);
        call_some_gl(); // not logged
        cvar(c"r_logFile", "1");
        qgl::QGL_EnableLogging(1);
        assert_eq!(rust_qgl(), logging);
        let geterr: unsafe extern "C" fn() -> u32 = std::mem::transmute(qgl::qglGetError.unwrap());
        let _ = geterr();
        qgl::QGL_EnableLogging(0);
        assert_eq!(rust_qgl(), t);
        libc::fflush(gl::glw_state.log_fp);
        let log = std::fs::read_to_string(dir.join("gl.log")).unwrap();
        // the first line is the time it was opened (asctime's, which ends
        // in a newline of its own)
        let log: String = log.lines().skip(1).map(|l| format!("{l}\n")).collect();
        let want = "
glEnable( 3042 )
glBlendFunc( 770, 771 )
glViewport( 0, 0, 640, 480 )
glTexParameteri( 3553, 10241, 9729 )
glBegin( 4 )
glColor4f( 1, 0.5, 0.25, 1 )
glVertex3f( -1.5, 2, 10000000000 )
glVertex3f( 0, -0, 3.25 )
glEnd()
glColor4ubv( PTR )
glGetError()
a comment
glGetError()
";
        let ptr = |l: &str| match l.find("0x") {
            Some(i) => format!("{}PTR )", &l[..i]),
            None => l.to_string(),
        };
        let log: String = log.lines().map(|l| format!("{}\n", ptr(l))).collect();
        assert_eq!(log, want);

        // shutdown: all NULL; the extensions are QGL_Init's to clear
        qgl::qglActiveTextureARB = Some(ext_stub);
        qgl::QGL_Shutdown();
        assert!(rust_qgl().iter().all(|e| e.1 == 0));
        assert!(qgl::qglActiveTextureARB.is_some());
        qgl::qglActiveTextureARB = None;
        // the count-down's Cvar_Sets
        assert_eq!(out(), "[Cvar_Set r_logFile 2][Cvar_Set r_logFile 1][Cvar_Set r_logFile 0]");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

unsafe extern "C" fn ext_stub(_: u32) {}

/// a few calls through the qgl pointers (q3vk's functions do nothing
/// without a device)
unsafe fn call_some_gl() {
    qgl::qglEnable.unwrap()(0x0BE2);
    qgl::qglBlendFunc.unwrap()(0x0302, 0x0303);
    qgl::qglViewport.unwrap()(0, 0, 640, 480);
    qgl::qglTexParameteri.unwrap()(0x0DE1, 0x2801, 0x2601);
    qgl::qglBegin.unwrap()(0x0004);
    qgl::qglColor4f.unwrap()(1.0, 0.5, 0.25, 1.0);
    qgl::qglVertex3f.unwrap()(-1.5, 2.0, 1e10);
    qgl::qglVertex3f.unwrap()(0.0, -0.0, 3.25);
    qgl::qglEnd.unwrap()();
    qgl::qglColor4ubv.unwrap()([1u8, 2, 3, 4].as_ptr());
    let _ = qgl::qglGetError.unwrap()();
}

// ---------------------------------------------------------------------------
// sdl_snd.rs

proptest! {
    #![proptest_config(ProptestConfig { cases: 64, ..ProptestConfig::default() })]

    /// SNDDMA_Callback hands SDL whole sample frames from the ring, from the
    /// play position on, wrapping at its end, and moves the play position
    /// past them
    #[test]
    fn sound_callback(bits16 in any::<bool>(), stereo in any::<bool>(), size_pow in 4u32..12, pos in any::<u32>(),
                      additional in 0..20000, seed in any::<u64>()) {
        let _g = lock();
        unsafe {
            let samples = 1usize << size_pow;
            let bytes = if bits16 { 2 } else { 1 };
            let chans = if stereo { 2 } else { 1 };
            let size = samples * bytes;
            let mut ring: Vec<u8> = (0..size).map(|i| (seed.wrapping_mul(i as u64 + 1) >> 13) as u8).collect();
            // the play position only ever moves by whole frames (SDL takes
            // no part of one)
            let pos = pos as usize % (samples / chans as usize) * chans as usize;
            dma.samplebits = bytes as c_int * 8;
            dma.channels = chans;
            dma.samples = samples as c_int;
            dma.buffer = ring.as_mut_ptr();
            let spec = SDL_AudioSpec {
                format: if bits16 { SDL_AUDIO_S16 } else { SDL_AUDIO_U8 },
                channels: chans,
                freq: 22050,
            };
            let s = SDL_CreateAudioStream(&spec, &spec);
            prop_assert!(!s.is_null(), "{}", cstr(SDL_GetError()));
            snd::dmapos = pos as c_int;
            snd::dmasize = size as c_int;
            snd::SNDDMA_Callback(null_mut(), s, additional, additional);
            SDL_FlushAudioStream(s);
            let n = SDL_GetAudioStreamAvailable(s);
            let mut buf = vec![0u8; n.max(0) as usize];
            let got = SDL_GetAudioStreamData(s, buf.as_mut_ptr() as *mut c_void, n);
            SDL_DestroyAudioStream(s);
            dma.buffer = null_mut();

            let frame = bytes * chans as usize;
            let want_n = additional as usize / frame * frame;
            let want: Vec<u8> = (0..want_n).map(|i| ring[(pos * bytes + i) % size]).collect();
            prop_assert_eq!(got as usize, want_n);
            prop_assert!(buf == want);
            prop_assert_eq!(snd::dmapos as usize, (pos * bytes + want_n) % size / bytes);
        }
    }
}

#[test]
fn snd_memset() {
    let mut a = [7u8; 100];
    unsafe { snd::Snd_Memset(a.as_mut_ptr().add(3) as *mut c_void, 0x1ff, 50) };
    let want: Vec<u8> = (0..100).map(|i| if (3..53).contains(&i) { 0xff } else { 7 }).collect();
    assert_eq!(a.to_vec(), want);
}

// ---------------------------------------------------------------------------
// child processes: SNDDMA_Init on SDL's dummy audio driver; GLimp_Init
// (a window and q3vk) under Xvfb

const MARK: &str = "<<<child>>>\n";

fn child(scenario: &str, env: &[(&str, &str)]) -> String {
    let mut cmd = std::process::Command::new(std::env::current_exe().unwrap());
    cmd.args(["--exact", "child_entry", "--nocapture", "--test-threads=1"])
        .env("Q3SDL_CHILD", scenario)
        .env_remove("WAYLAND_DISPLAY");
    for (k, v) in env {
        cmd.env(k, v);
    }
    let o = cmd.output().unwrap();
    let s = String::from_utf8_lossy(&o.stdout).into_owned();
    assert!(o.status.success(), "{scenario} {env:?}: {s}\n{}", String::from_utf8_lossy(&o.stderr));
    match s.find(MARK) {
        Some(i) => s[i + MARK.len()..].to_string(),
        None => s,
    }
}

/// the child's output with SDL's own words (the device's name, SDL's
/// error) cut out of the lines that carry them
fn without_sdl_words(o: &str) -> String {
    o.lines()
        .map(|l| {
            for p in ["SDL audio driver dummy, device \"", "SDL_Init(SDL_INIT_AUDIO) failed: ", "Couldn't open an audio device: "] {
                if let Some(at) = l.find(p) {
                    let (head, rest) = l.split_at(at + p.len());
                    return match rest.find("\": ") {
                        Some(i) if p.ends_with('"') => format!("{head}...{}", &rest[i..]),
                        _ => format!("{head}..."),
                    };
                }
            }
            l.to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// SNDDMA_Init: the format asked of SDL from the cvars, the ring (a power
/// of two of about half a second, or sndsamples) filled with silence
#[test]
fn sound_init() {
    let cvars = "[Cvar_Get sndbits 16 1][Cvar_Get sndspeed 0 1][Cvar_Get sndchannels 2 1][Cvar_Get sndsamples 0 1]";
    let tail = "[pos in ring true]\n[shutdown: true 0 true]\n[audio up false]";
    let cases: &[(&[(&str, &str)], String)] = &[
        (&[], format!("{cvars}SDL audio driver dummy, device \"...\": 22050 Hz, 16 bits, 2 channels, 32768 samples\n\
                       [init 1: channels 2 samples 32768 submission_chunk 1 samplebits 16 speed 22050 buffer true]\n[ring {{0}}]\n{tail}")),
        (&[("Q3SDL_SNDBITS", "8"), ("Q3SDL_SNDCHANNELS", "1"), ("Q3SDL_SNDSPEED", "11025")],
         format!("{cvars}SDL audio driver dummy, device \"...\": 11025 Hz, 8 bits, 1 channels, 8192 samples\n\
                  [init 1: channels 1 samples 8192 submission_chunk 1 samplebits 8 speed 11025 buffer true]\n[ring {{128}}]\n{tail}")),
        (&[("Q3SDL_SNDSAMPLES", "4096"), ("Q3SDL_SNDCHANNELS", "3")],
         format!("{cvars}SDL audio driver dummy, device \"...\": 22050 Hz, 16 bits, 2 channels, 4096 samples\n\
                  [init 1: channels 2 samples 4096 submission_chunk 1 samplebits 16 speed 22050 buffer true]\n[ring {{0}}]\n{tail}")),
        // no audio driver at all
        (&[("Q3SDL_NOAUDIO", "1")],
         format!("{cvars}SDL_Init(SDL_INIT_AUDIO) failed: ...\n\
                  [init 0: channels 0 samples 0 submission_chunk 0 samplebits 0 speed 0 buffer false]\n[shutdown: true 0 true]\n[audio up false]")),
    ];
    for (env, want) in cases {
        assert_eq!(without_sdl_words(child("sound", env).trim_end()), *want, "{env:?}");
    }
}

/// GLimp_Init: a window of the mode's size with a Vulkan device behind it,
/// glConfig filled in; GLimp_Shutdown takes them down again
#[test]
fn glimp_init() {
    if !xvfb() {
        eprintln!("glimp_init: skipped (set Q3SDL_XVFB=1 under xvfb-run)");
        return;
    }
    let up = "[window true vk_up 1]";
    let after = "[after: window false video false glConfig zero true]";
    for (env, size, printed) in [
        (&[][..], "[640x480 aspect 1.3333334 colour 24 depth 24 stencil 8 fullscreen 0 tc 0 envadd 1 units 2 gamma 1 driver 0 hw 0]", vec!["...setting mode 3: 640 480\n"]),
        (&[("Q3SDL_DRIVER", "libGL.so.1"), ("Q3SDL_MODE", "-1")][..],
         "[640x480 aspect 1 colour 24 depth 24 stencil 8 fullscreen 0 tc 0 envadd 1 units 2 gamma 1 driver 0 hw 0]",
         vec!["r_glDriver libGL.so.1 ignored: no OpenGL in this build, using vulkan\n", "...setting mode -1: 640 480\n"]),
        (&[("Q3SDL_MODE", "99")][..], "[640x480 aspect 1.3333334 colour 24 depth 24 stencil 8 fullscreen 0 tc 0 envadd 1 units 2 gamma 1 driver 0 hw 0]",
         vec!["...setting mode 99: invalid mode\n", "...WARNING: could not set the given mode (99)\n", "...setting mode 3: 640 480\n"]),
        (&[("Q3SDL_MODE", "0"), ("Q3SDL_FULLSCREEN", "1")][..],
         "[320x240 aspect 1.3333334 colour 24 depth 24 stencil 8 fullscreen 1 tc 0 envadd 1 units 2 gamma 1 driver 0 hw 0]",
         vec!["...setting mode 0: 320 240\n"]),
    ] {
        let o = child("glimp", env);
        for p in printed.iter().chain(&["GL_RENDERER: ", "...loading vulkan: ", "Using 8/8/8 Color bits, 24 depth, 8 stencil display.\n", "...using GL_ARB_multitexture\n", "validation failures: 0\n"]) {
            assert!(o.contains(p), "{env:?}: {p:?} not in {o}");
        }
        for l in [size, up, after] {
            assert!(o.lines().any(|x| x.ends_with(l)), "{env:?}: {l} not in {o}");
        }
    }
}

#[test]
fn child_entry() {
    let Ok(scenario) = std::env::var("Q3SDL_CHILD") else { return };
    unsafe {
        libc::write(1, MARK.as_ptr() as *const c_void, MARK.len());
        cref::plt_sdl_init();
        video_hint();
        let env = |k: &str| std::env::var(k).ok();
        match scenario.as_str() {
            "sound" => {
                for (var, name) in [("Q3SDL_SNDBITS", c"sndbits"), ("Q3SDL_SNDCHANNELS", c"sndchannels"), ("Q3SDL_SNDSPEED", c"sndspeed"), ("Q3SDL_SNDSAMPLES", c"sndsamples")] {
                    if let Some(v) = env(var) {
                        cvar(name, &v);
                    }
                }
                if env("Q3SDL_NOAUDIO").is_some() {
                    SDL_SetHint(SDL_HINT_AUDIO_DRIVER, c"nosuchdriver".as_ptr());
                }
                let ok = snd::SNDDMA_Init();
                let d = &*addr_of!(dma);
                println!(
                    "{}[init {ok}: channels {} samples {} submission_chunk {} samplebits {} speed {} buffer {}]",
                    out(),
                    d.channels,
                    d.samples,
                    d.submission_chunk,
                    d.samplebits,
                    d.speed,
                    !d.buffer.is_null()
                );
                if ok != 0 {
                    // the ring is silence
                    let size = (d.samples * d.samplebits / 8) as usize;
                    let ring = std::slice::from_raw_parts(d.buffer, size);
                    println!("[ring {:?}]", ring.iter().collect::<std::collections::BTreeSet<_>>());
                    snd::SNDDMA_BeginPainting();
                    snd::SNDDMA_Submit();
                    let p = snd::SNDDMA_GetDMAPos();
                    println!("[pos in ring {}]", p >= 0 && p < d.samples);
                }
                snd::SNDDMA_Shutdown();
                println!("[shutdown: {} {} {}]", (*addr_of!(dma)).buffer.is_null(), snd::dmasize, snd::stream.is_null());
                println!("[audio up {}]", SDL_WasInit(SDL_INIT_AUDIO).0 != 0);
                print!("{}", out());
            }
            "glimp" => {
                if let Some(v) = env("Q3SDL_DRIVER") {
                    cvar(c"r_glDriver", &v);
                }
                if let Some(v) = env("Q3SDL_MODE") {
                    cvar(c"r_mode", &v);
                }
                cvar(c"r_fullscreen", &env("Q3SDL_FULLSCREEN").unwrap_or("0".into()));
                gl::GLimp_Init();
                let g = &*addr_of!(glConfig);
                println!(
                    "{}[{}x{} aspect {} colour {} depth {} stencil {} fullscreen {} tc {} envadd {} units {} gamma {} driver {} hw {}]",
                    out(),
                    g.vidWidth,
                    g.vidHeight,
                    g.windowAspect,
                    g.colorBits,
                    g.depthBits,
                    g.stencilBits,
                    g.isFullscreen,
                    g.textureCompression,
                    g.textureEnvAddAvailable,
                    g.maxActiveTextures,
                    g.deviceSupportsGamma,
                    g.driverType,
                    g.hardwareType
                );
                println!("[{}|{}|{}]", cstr(g.vendor_string.as_ptr()), cstr(g.renderer_string.as_ptr()), cstr(g.version_string.as_ptr()));
                println!("[window {} vk_up {}]", !gl::sdl_window.is_null(), gl::vk_up);
                for _ in 0..3 {
                    gl::GLimp_EndFrame();
                }
                cvar(c"r_swapInterval", "1");
                gl::GLimp_EndFrame();
                gl::GLimp_Shutdown();
                let zero = std::slice::from_raw_parts(addr_of!(glConfig) as *const u8, std::mem::size_of::<glconfig_t>()).iter().all(|&b| b == 0);
                println!("{}[after: window {} video {} glConfig zero {zero}]", out(), !gl::sdl_window.is_null(), SDL_WasInit(SDL_INIT_VIDEO).0 != 0);
            }
            s => panic!("unknown scenario {s}"),
        }
        use std::io::Write;
        std::io::stdout().flush().unwrap();
        libc::_exit(0);
    }
}

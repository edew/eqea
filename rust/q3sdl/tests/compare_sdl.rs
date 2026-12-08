//! q3sdl against the original C (q3ref-platform's `sdl` feature):
//! sdl_glimp.c, sdl_input.c, sdl_snd.c and linux_qgl.c, run side by side
//! with the same engine (the shim: glConfig, ri, cls, dma, the cvars) and
//! the same q3vk.
//!
//! The Rust side queues its events through q3platform's Sys_QueEvent, the
//! C side through the C unix_main.c's; the two queues are compared.
//!
//! SDL's video runs on its offscreen driver, or, with Q3SDL_XVFB=1 (set it
//! only under xvfb-run), on the X server of DISPLAY; the GLimp_Init tests
//! (a window and a Vulkan device) run only then. Never on a desktop.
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

/// SDL's video driver: offscreen, unless under Xvfb (see the top)
unsafe fn video_hint() {
    if !xvfb() {
        SDL_SetHint(SDL_HINT_VIDEO_DRIVER, c"offscreen".as_ptr());
    }
    SDL_SetHint(SDL_HINT_AUDIO_DRIVER, c"dummy".as_ptr());
}

unsafe fn cvar(name: &CStr, value: &str) -> *mut cvar_t {
    cref::plt_cvar(name.as_ptr(), cs(value).as_ptr()) as *mut cvar_t
}

// ---------------------------------------------------------------------------
// layouts

#[test]
fn layouts() {
    unsafe {
        assert_eq!(std::mem::size_of::<glconfig_t>() as c_int, cref::plt_sizeof_glconfig_t());
        assert_eq!(std::mem::size_of::<glstate_t>() as c_int, cref::plt_sizeof_glstate_t());
        assert_eq!(std::mem::size_of::<refimport_t>() as c_int, cref::plt_sizeof_refimport_t());
        assert_eq!(std::mem::size_of::<clientStatic_t>() as c_int, cref::plt_sizeof_clientStatic_t());
        assert_eq!(std::mem::offset_of!(clientStatic_t, keyCatchers) as c_int, cref::plt_offsetof_keyCatchers());
        assert_eq!(std::mem::size_of::<dma_t>() as c_int, cref::plt_sizeof_dma_t());
        assert_eq!(std::mem::size_of::<gl::glwstate_t>(), std::mem::size_of_val(&*addr_of!(cref::ref_glw_state)));
        assert_eq!(qgl::QGL_COUNT as c_int, cref::ref_qgl_count());
    }
}

// ---------------------------------------------------------------------------
// sdl_input.c

/// every keycode SDL has: the Unicode range of the low plane, the scancode
/// keys, the extended keys
#[test]
fn translate_key_all() {
    let _g = lock();
    let mut n = 0;
    let ranges = [0u32..0x11000, 0x4000_0000..0x4000_0300, 0x2000_0000..0x2000_0100];
    for r in ranges {
        for k in r {
            unsafe {
                let c = cref::ref_IN_TranslateKey(k);
                let r = inp::IN_TranslateKey(SDL_Keycode(k));
                assert_eq!(c, r, "keycode {k:#x}");
            }
            n += 1;
        }
    }
    assert!(n > 70000);
    assert_eq!(out(), "");
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 2048, ..ProptestConfig::default() })]

    #[test]
    fn translate_key_any(k in any::<u32>()) {
        let _g = lock();
        unsafe {
            prop_assert_eq!(cref::ref_IN_TranslateKey(k), inp::IN_TranslateKey(SDL_Keycode(k)));
        }
    }
}

type Ev = (u32, c_int, c_int, c_int);

/// The events queued since the last call, without their times
unsafe fn take_events(side_c: bool) -> Vec<Ev> {
    let mut v = Vec::new();
    if side_c {
        while cref::ref_eventTail < cref::ref_eventHead {
            let e = cref::ref_eventQue[(cref::ref_eventTail & 255) as usize];
            v.push((e.evType, e.evValue, e.evValue2, e.evPtrLength));
            cref::ref_eventTail += 1;
        }
    } else {
        while um::eventTail < um::eventHead {
            let e: cref::SysEvent = std::mem::transmute(um::eventQue[(um::eventTail & 255) as usize]);
            v.push((e.evType, e.evValue, e.evValue2, e.evPtrLength));
            um::eventTail += 1;
        }
    }
    v
}

unsafe fn input_cvars(debug: &str, threshold: &str) {
    let m = cvar(c"in_mouse", "1");
    let ng = cvar(c"in_nograb", "0");
    let j = cvar(c"in_joystick", "0");
    let jd = cvar(c"in_debugjoystick", debug);
    let jt = cvar(c"joy_threshold", threshold);
    *cref::ref_p_in_mouse() = m as *mut c_void;
    *cref::ref_p_in_nograb() = ng as *mut c_void;
    *cref::ref_p_in_joystick() = j as *mut c_void;
    *cref::ref_p_in_joystickDebug() = jd as *mut c_void;
    *cref::ref_p_joy_threshold() = jt as *mut c_void;
    inp::in_mouse = m;
    inp::in_nograb = ng;
    inp::in_joystick = j;
    inp::in_joystickDebug = jd;
    inp::joy_threshold = jt;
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

fn keycode() -> impl Strategy<Value = u32> {
    prop_oneof![
        4 => 0u32..0x80,
        2 => (0u32..0x200).prop_map(|s| s | 0x4000_0000),
        1 => any::<u32>(),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 512, ..ProptestConfig::default() })]

    /// IN_KeyEvent: SE_KEY for keys Quake has, SE_CHAR for backspace and
    /// ctrl-letters
    #[test]
    fn key_events(keys in proptest::collection::vec((keycode(), any::<u16>(), any::<bool>(), any::<bool>()), 0..40)) {
        let _g = lock();
        unsafe {
            take_events(true);
            take_events(false);
            for &(k, m, d, r) in &keys {
                let e = key_event(k, m, d, r);
                cref::ref_IN_KeyEvent(&e as *const SDL_KeyboardEvent as *const c_void);
                inp::IN_KeyEvent(&e);
            }
            prop_assert_eq!(take_events(true), take_events(false));
            prop_assert_eq!(out(), "");
        }
    }

    /// IN_TextEvent: UTF-8 to Latin-1, the rest dropped
    #[test]
    fn text_events(text in proptest::collection::vec(1u8..=255, 0..64), utf8 in "\\PC{0,16}") {
        let _g = lock();
        unsafe {
            for t in [text.clone(), utf8.into_bytes()] {
                let t = CString::new(t).unwrap();
                cref::ref_IN_TextEvent(t.as_ptr());
                inp::IN_TextEvent(t.as_ptr());
                prop_assert_eq!(take_events(true), take_events(false));
            }
        }
    }

    #[test]
    fn mouse_and_joystick(button in any::<u8>(), down in 0i32..2, dx in -5000.0f32..5000.0, dy in -5000.0f32..5000.0,
                          axis in -2i32..20, value in any::<i16>(), debug in 0i32..2, threshold in 0.0f32..1.2) {
        let _g = lock();
        unsafe {
            input_cvars(&debug.to_string(), &threshold.to_string());
            cref::ref_IN_MouseButton(button, down);
            inp::IN_MouseButton(button, down);
            prop_assert_eq!(take_events(true), take_events(false));

            *cref::ref_p_mouse_dx() = dx;
            *cref::ref_p_mouse_dy() = dy;
            inp::mouse_dx = dx;
            inp::mouse_dy = dy;
            cref::ref_IN_SendMouseMotion();
            inp::IN_SendMouseMotion();
            prop_assert_eq!(take_events(true), take_events(false));
            prop_assert_eq!((*cref::ref_p_mouse_dx()).to_bits(), inp::mouse_dx.to_bits());
            prop_assert_eq!((*cref::ref_p_mouse_dy()).to_bits(), inp::mouse_dy.to_bits());
            cref::ref_IN_SendMouseMotion();
            inp::IN_SendMouseMotion();
            prop_assert_eq!(take_events(true), take_events(false));

            cref::ref_IN_JoyAxis(axis, value);
            let co = out();
            inp::IN_JoyAxis(axis, value);
            prop_assert_eq!(co, out());
            prop_assert_eq!(take_events(true), take_events(false));
        }
    }
}

/// IN_Init, IN_Frame, IN_Shutdown without a window: the cvars, the
/// joystick (none under test), the mouse that cannot be grabbed
#[test]
fn input_init_frame_shutdown() {
    let _g = lock();
    unsafe {
        for (joy, catchers, fullscreen) in [("0", 0, "1"), ("1", 0, "0"), ("0", KEYCATCH_CONSOLE as c_int, "0")] {
            cvar(c"in_joystick", joy);
            cvar(c"r_fullscreen", fullscreen);
            cls.keyCatchers = catchers;
            cref::ref_IN_Init();
            cref::ref_IN_Frame();
            let c = (out(), *cref::ref_p_mouse_active());
            cref::ref_IN_Shutdown();
            let c2 = (out(), *cref::ref_p_mouse_active());
            inp::IN_Init();
            inp::IN_Frame();
            let r = (out(), inp::mouse_active);
            inp::IN_Shutdown();
            let r2 = (out(), inp::mouse_active);
            assert_eq!(c, r);
            assert_eq!(c2, r2);
            // with the mouse marked active, IN_Frame in the console lets it go
            *cref::ref_p_mouse_active() = 1;
            inp::mouse_active = 1;
            cref::ref_IN_Frame();
            inp::IN_Frame();
            assert_eq!(*cref::ref_p_mouse_active(), inp::mouse_active);
            *cref::ref_p_mouse_active() = 0;
            inp::mouse_active = 0;
            cref::ref_IN_Activate();
            inp::IN_Activate();
            cref::ref_IN_JoyMove();
            inp::IN_JoyMove();
            assert_eq!(out(), "");
        }
        cls.keyCatchers = 0;
        cvar(c"in_joystick", "0");
        cvar(c"r_fullscreen", "1");
    }
}

/// Sys_SendKeyEvents on SDL's event queue: the same events pushed for each
/// side
#[test]
fn sdl_event_pump() {
    let _g = lock();
    unsafe {
        // no video: nothing
        cref::ref_Sys_SendKeyEvents();
        inp::Sys_SendKeyEvents();
        assert_eq!(out(), "");

        video_hint();
        assert!(SDL_InitSubSystem(SDL_INIT_VIDEO), "{}", cstr(SDL_GetError()));
        input_cvars("1", "0.15");
        let texts: Vec<CString> = ["hello", "\u{e9}t\u{e9}", "\u{263a}x", ""].iter().map(|s| cs(s)).collect();
        let mut evs: Vec<SDL_Event> = Vec::new();
        for (k, m, d) in [
            (SDLK_A.0, 0u16, true),
            (SDLK_A.0, 0, false),
            (SDLK_C.0, SDL_KMOD_LCTRL.0, true),
            (SDLK_BACKSPACE.0, 0, true),
            (SDLK_F1.0, 0, true),
            (SDLK_GRAVE.0, SDL_KMOD_SHIFT.0, true),
            (0x4000_01ff, 0, true),
        ] {
            let mut e: SDL_Event = std::mem::zeroed();
            e.key = key_event(k, m, d, false);
            evs.push(e);
        }
        for t in &texts {
            let mut e: SDL_Event = std::mem::zeroed();
            e.text.r#type = SDL_EVENT_TEXT_INPUT;
            e.text.text = t.as_ptr();
            evs.push(e);
        }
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
        for y in [1.0f32, -2.0, 0.0, 0.25] {
            let mut e: SDL_Event = std::mem::zeroed();
            e.wheel.r#type = SDL_EVENT_MOUSE_WHEEL;
            e.wheel.y = y;
            evs.push(e);
        }
        for (b, d) in [(0u8, true), (31, false), (32, true), (200, true)] {
            let mut e: SDL_Event = std::mem::zeroed();
            e.jbutton.r#type = if d { SDL_EVENT_JOYSTICK_BUTTON_DOWN } else { SDL_EVENT_JOYSTICK_BUTTON_UP };
            e.jbutton.button = b;
            e.jbutton.down = d;
            evs.push(e);
        }
        for (a, v) in [(0u8, 32767i16), (1, -32768), (5, 1000), (15, -20000), (16, 30000), (200, 5)] {
            let mut e: SDL_Event = std::mem::zeroed();
            e.jaxis.r#type = SDL_EVENT_JOYSTICK_AXIS_MOTION;
            e.jaxis.axis = a;
            e.jaxis.value = v;
            evs.push(e);
        }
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
        let mut res = Vec::new();
        for side_c in [true, false] {
            // drop what SDL queued itself
            let mut e: SDL_Event = std::mem::zeroed();
            while SDL_PollEvent(&mut e) {}
            for ev in &evs {
                let mut ev = *ev;
                assert!(SDL_PushEvent(&mut ev), "{}", cstr(SDL_GetError()));
            }
            if side_c {
                *cref::ref_p_mouse_active() = 1;
                *cref::ref_p_mouse_dx() = 0.0;
                *cref::ref_p_mouse_dy() = 0.0;
                cref::ref_Sys_SendKeyEvents();
                res.push((take_events(true), out(), *cref::ref_p_mouse_active(), *cref::ref_p_mouse_dx(), *cref::ref_p_mouse_dy()));
            } else {
                inp::mouse_active = 1;
                inp::mouse_dx = 0.0;
                inp::mouse_dy = 0.0;
                inp::Sys_SendKeyEvents();
                res.push((take_events(false), out(), inp::mouse_active, inp::mouse_dx, inp::mouse_dy));
            }
        }
        assert_eq!(res[0], res[1]);
        assert!(res[0].1.contains("quit"), "{:?}", res[0]);
        assert!(res[0].0.len() > 20, "{:?}", res[0]);
        SDL_QuitSubSystem(SDL_INIT_VIDEO);
    }
}

// ---------------------------------------------------------------------------
// sdl_glimp.c

proptest! {
    #![proptest_config(ProptestConfig { cases: 2048, ..ProptestConfig::default() })]

    #[test]
    fn stristr(s in "[aAbBcC_xXyYzZ@`{\\[]{0,12}", f in "[aAbBcCyYzZ_@`{\\[]{0,4}") {
        let _g = lock();
        let s = cs(&s);
        let f = cs(&f);
        unsafe {
            let c = cref::ref_Q_stristr(s.as_ptr(), f.as_ptr());
            let r = gl::Q_stristr(s.as_ptr(), f.as_ptr());
            let off = |p: *const c_char| if p.is_null() { -1 } else { p.offset_from(s.as_ptr()) };
            prop_assert_eq!(off(c), off(r));
        }
    }
}

unsafe fn glconfig_bytes() -> Vec<u8> {
    std::slice::from_raw_parts(addr_of!(glConfig) as *const u8, std::mem::size_of::<glconfig_t>()).to_vec()
}

/// The qgl pointers by name, each side's
unsafe fn c_qgl() -> Vec<(String, usize, usize)> {
    (0..cref::ref_qgl_count())
        .map(|i| (cstr(cref::ref_qgl_name(i)), cref::ref_qgl_q(i) as usize, cref::ref_qgl_dll(i) as usize))
        .collect()
}
unsafe fn rust_qgl() -> Vec<(String, usize, usize)> {
    qgl::qgl_table().iter().map(|&(n, q, d)| (n.to_string(), q as usize, d as usize)).collect()
}

const EXTS: &[&str] = &[
    "",
    "GL_S3_s3tc GL_EXT_texture_env_add GL_ARB_multitexture GL_EXT_compiled_vertex_array",
    "gl_s3_S3TC gl_arb_MULTITEXTURE",
    "GL_EXT_texture_env_addGL_ARB_multitextur GL_EXT_compiled_vertex_arra",
    "GL_ARB_multitexture",
];

/// GLW_InitExtensions, for each extension string and setting (q3vk's
/// glGetIntegerv does nothing without a device: the texture units are what
/// glConfig held)
#[test]
fn init_extensions() {
    let _g = lock();
    unsafe {
        assert_eq!(cref::ref_QGL_Init(c"vulkan".as_ptr()), qtrue);
        assert_eq!(qgl::QGL_Init(c"vulkan".as_ptr()), qtrue);
        out();
        for ext in EXTS {
            for units in [0, 1, 2, 8] {
                for flags in 0..32 {
                    let b = |i: i32| if flags & (1 << i) != 0 { "1" } else { "0" };
                    cvar(c"r_allowExtensions", if flags == 31 { "0" } else { "1" });
                    cvar(c"r_ext_compressed_textures", b(0));
                    cvar(c"r_ext_texture_env_add", b(1));
                    cvar(c"r_ext_multitexture", b(2));
                    cvar(c"r_ext_compiled_vertex_array", b(3));
                    let mut res = Vec::new();
                    for side_c in [true, false] {
                        std::ptr::write_bytes(addr_of_mut!(glConfig), 0, 1);
                        let e = cs(ext);
                        let dst = addr_of_mut!(glConfig.extensions_string) as *mut c_char;
                        libc::strcpy(dst, e.as_ptr());
                        glConfig.maxActiveTextures = units;
                        let ext_ptrs = if side_c {
                            cref::ref_GLW_InitExtensions();
                            c_qgl()
                        } else {
                            gl::GLW_InitExtensions();
                            rust_qgl()
                        };
                        res.push((out(), glconfig_bytes(), ext_ptrs));
                    }
                    assert_eq!(res[0].0, res[1].0, "{ext} {units} {flags}");
                    assert!(res[0].1 == res[1].1, "glConfig: {ext} {units} {flags}");
                    assert_eq!(res[0].2, res[1].2, "{ext} {units} {flags}");
                }
            }
        }
        cref::ref_QGL_Shutdown();
        qgl::QGL_Shutdown();
        std::ptr::write_bytes(addr_of_mut!(glConfig), 0, 1);
        out();
    }
}

#[test]
fn glimp_stubs() {
    let _g = lock();
    unsafe {
        unsafe extern "C" fn f() {}
        let c = (cref::ref_GLimp_SpawnRenderThread(Some(f)), out());
        let r = (gl::GLimp_SpawnRenderThread(Some(f)), out());
        assert_eq!(c, r);
        assert!(c.1.contains("SMP"), "{c:?}");
        assert_eq!(cref::ref_GLimp_RendererSleep(), gl::GLimp_RendererSleep());
        cref::ref_GLimp_FrontEndSleep();
        gl::GLimp_FrontEndSleep();
        cref::ref_GLimp_WakeRenderer(null_mut());
        gl::GLimp_WakeRenderer(null_mut());
        let mut ramp = [0u8; 256];
        cref::ref_GLimp_SetGamma(ramp.as_mut_ptr(), ramp.as_mut_ptr(), ramp.as_mut_ptr());
        gl::GLimp_SetGamma(ramp.as_mut_ptr(), ramp.as_mut_ptr(), ramp.as_mut_ptr());
        // nothing to log to, nothing up
        cref::ref_GLimp_LogComment(c"x".as_ptr() as *mut c_char);
        gl::GLimp_LogComment(c"x".as_ptr() as *mut c_char);
        cref::ref_GLimp_EndFrame();
        gl::GLimp_EndFrame();
        assert_eq!(out(), "");
    }
}

// ---------------------------------------------------------------------------
// linux_qgl.c

/// QGL_Init, QGL_EnableLogging, QGL_Shutdown: every pointer of the table
/// set to the same function as the C's, the log written the same way
#[test]
fn qgl_table_and_logging() {
    let _g = lock();
    unsafe {
        // before: the same (QGL_Shutdown clears the qgl* pointers but the
        // extensions, which only QGL_Init clears, and leaves the dll* ones)
        assert_eq!(c_qgl(), rust_qgl());

        // an OpenGL library name: refused
        let c = (cref::ref_QGL_Init(c"libGL.so.1".as_ptr()), out(), c_qgl());
        let r = (qgl::QGL_Init(c"libGL.so.1".as_ptr()), out(), rust_qgl());
        assert_eq!(c, r);

        let c = (cref::ref_QGL_Init(c"vulkan".as_ptr()), out());
        let r = (qgl::QGL_Init(c"vulkan".as_ptr()), out());
        assert_eq!(c, r);
        let (ct, rt) = (c_qgl(), rust_qgl());
        assert_eq!(ct, rt);
        let set = ct.iter().filter(|e| e.1 != 0).count();
        assert!(set > 50, "{set} set");
        // qwglGetProcAddress
        for n in ["glBegin", "glActiveTextureARB", "glNothing"] {
            let n = cs(n);
            assert_eq!(
                cref::ref_qwglGetProcAddress(n.as_ptr() as *mut c_char),
                qgl::qwglGetProcAddress(n.as_ptr() as *mut c_char)
            );
        }

        // logging: to fs_basepath/gl.log, a directory per side
        let dir = std::env::current_exe().unwrap().parent().unwrap().join(format!("q3sdl-gllog-{}", std::process::id()));
        let cdir = dir.join("c");
        let rdir = dir.join("rust");
        std::fs::create_dir_all(&cdir).unwrap();
        std::fs::create_dir_all(&rdir).unwrap();
        let mut logs = Vec::new();
        let mut tables = Vec::new();
        for side_c in [true, false] {
            let d = if side_c { &cdir } else { &rdir };
            cvar(c"fs_basepath", d.to_str().unwrap());
            cvar(c"r_logFile", "3");
            if side_c {
                cref::ref_QGL_EnableLogging(1);
                tables.push(c_qgl());
                call_some_gl(true);
                cref::ref_GLimp_LogNewFrame();
                cref::ref_GLimp_LogComment(c"a comment\n".as_ptr() as *mut c_char);
                // counts r_logFile down to 0, then turns it off
                cref::ref_QGL_EnableLogging(1);
                cref::ref_QGL_EnableLogging(1);
                cref::ref_QGL_EnableLogging(1);
                tables.push(c_qgl());
                cref::ref_QGL_EnableLogging(0);
                cvar(c"r_logFile", "1");
                cref::ref_QGL_EnableLogging(1);
                call_some_gl(true);
                cref::ref_QGL_EnableLogging(0);
                tables.push(c_qgl());
                libc::fflush(cref::ref_glw_state[1] as *mut libc::FILE);
            } else {
                qgl::QGL_EnableLogging(1);
                tables.push(rust_qgl());
                call_some_gl(false);
                qgl::GLimp_LogNewFrame();
                gl::GLimp_LogComment(c"a comment\n".as_ptr() as *mut c_char);
                qgl::QGL_EnableLogging(1);
                qgl::QGL_EnableLogging(1);
                qgl::QGL_EnableLogging(1);
                tables.push(rust_qgl());
                qgl::QGL_EnableLogging(0);
                cvar(c"r_logFile", "1");
                qgl::QGL_EnableLogging(1);
                call_some_gl(false);
                qgl::QGL_EnableLogging(0);
                tables.push(rust_qgl());
                libc::fflush(gl::glw_state.log_fp);
            }
            let o = out().replace(d.to_str().unwrap(), "DIR");
            let log = std::fs::read_to_string(d.join("gl.log")).unwrap();
            // the first line is the time it was opened
            let log: String = log.lines().skip(1).map(|l| format!("{l}\n")).collect();
            logs.push((o, log));
        }
        assert_eq!(logs[0], logs[1]);
        assert!(logs[0].1.contains("glBegin"), "{:?}", logs[0]);
        // the shape of the tables: which pointers are set, which are the
        // driver's (the log* wrappers are each side's own)
        for i in 0..3 {
            let shape = |t: &Vec<(String, usize, usize)>| -> Vec<(String, bool, bool, bool)> {
                t.iter().map(|e| (e.0.clone(), e.1 != 0, e.2 != 0, e.1 == e.2)).collect()
            };
            assert_eq!(shape(&tables[i]), shape(&tables[i + 3]), "table {i}");
        }
        assert_eq!(tables[2], tables[5]);

        // shutdown: all NULL (QGL_Shutdown leaves gl.log open: nothing
        // closes it)
        cref::ref_QGL_Shutdown();
        qgl::QGL_Shutdown();
        assert_eq!(out(), out());
        assert_eq!(c_qgl(), rust_qgl());
        assert!(c_qgl().iter().filter(|e| e.1 != 0).count() <= 11);
        assert!(!cref::ref_glw_state[1].is_null() && !gl::glw_state.log_fp.is_null());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

/// a few calls through the qgl pointers (q3vk's functions do nothing
/// without a device)
unsafe fn call_some_gl(side_c: bool) {
    let t: Vec<(String, usize, usize)> = if side_c { c_qgl() } else { rust_qgl() };
    let get = |n: &str| t.iter().find(|e| e.0 == n).unwrap().1;
    let begin: unsafe extern "C" fn(u32) = std::mem::transmute(get("qglBegin"));
    let vertex3f: unsafe extern "C" fn(f32, f32, f32) = std::mem::transmute(get("qglVertex3f"));
    let color4f: unsafe extern "C" fn(f32, f32, f32, f32) = std::mem::transmute(get("qglColor4f"));
    let end: unsafe extern "C" fn() = std::mem::transmute(get("qglEnd"));
    let enable: unsafe extern "C" fn(u32) = std::mem::transmute(get("qglEnable"));
    let blend: unsafe extern "C" fn(u32, u32) = std::mem::transmute(get("qglBlendFunc"));
    let viewport: unsafe extern "C" fn(i32, i32, i32, i32) = std::mem::transmute(get("qglViewport"));
    let texparam: unsafe extern "C" fn(u32, u32, i32) = std::mem::transmute(get("qglTexParameteri"));
    let geterr: unsafe extern "C" fn() -> u32 = std::mem::transmute(get("qglGetError"));
    let loadm: unsafe extern "C" fn(*const f32) = std::mem::transmute(get("qglLoadMatrixf"));
    let color4ubv: unsafe extern "C" fn(*const u8) = std::mem::transmute(get("qglColor4ubv"));
    enable(0x0BE2);
    blend(0x0302, 0x0303);
    viewport(0, 0, 640, 480);
    texparam(0x0DE1, 0x2801, 0x2601);
    begin(0x0004);
    color4f(1.0, 0.5, 0.25, 1.0);
    vertex3f(-1.5, 2.0, 1e10);
    vertex3f(0.0, -0.0, 3.25);
    end();
    loadm([0.0f32; 16].as_ptr());
    color4ubv([1u8, 2, 3, 4].as_ptr());
    let _ = geterr();
}

// ---------------------------------------------------------------------------
// sdl_snd.c

proptest! {
    #![proptest_config(ProptestConfig { cases: 256, ..ProptestConfig::default() })]

    /// SNDDMA_Callback: what it hands SDL from the ring, and where it leaves
    /// the play position
    #[test]
    fn sound_callback(bits16 in any::<bool>(), stereo in any::<bool>(), size_pow in 4u32..12, pos in any::<u32>(),
                      additional in 0..20000, seed in any::<u64>()) {
        let _g = lock();
        unsafe {
            let samples = 1 << size_pow;
            let bits = if bits16 { 16 } else { 8 };
            let chans = if stereo { 2 } else { 1 };
            let size = samples * bits / 8;
            let mut ring: Vec<u8> = (0..size).map(|i| (seed.wrapping_mul(i as u64 + 1) >> 13) as u8).collect();
            let pos = (pos % samples as u32) as c_int;
            dma.samplebits = bits as c_int;
            dma.channels = chans;
            dma.samples = samples as c_int;
            dma.buffer = ring.as_mut_ptr();
            let spec = SDL_AudioSpec {
                format: if bits16 { SDL_AUDIO_S16 } else { SDL_AUDIO_U8 },
                channels: chans,
                freq: 22050,
            };
            let mut res = Vec::new();
            for side_c in [true, false] {
                let s = SDL_CreateAudioStream(&spec, &spec);
                prop_assert!(!s.is_null(), "{}", cstr(SDL_GetError()));
                if side_c {
                    *cref::ref_p_dmapos() = pos;
                    *cref::ref_p_dmasize() = size as c_int;
                    cref::ref_SNDDMA_Callback(null_mut(), s as *mut c_void, additional, additional);
                } else {
                    snd::dmapos = pos;
                    snd::dmasize = size as c_int;
                    snd::SNDDMA_Callback(null_mut(), s, additional, additional);
                }
                let n = SDL_GetAudioStreamAvailable(s);
                let mut buf = vec![0u8; n.max(0) as usize];
                let got = SDL_GetAudioStreamData(s, buf.as_mut_ptr() as *mut c_void, n);
                SDL_DestroyAudioStream(s);
                let p = if side_c { *cref::ref_p_dmapos() } else { snd::dmapos };
                res.push((got, buf, p));
            }
            dma.buffer = null_mut();
            prop_assert_eq!(&res[0], &res[1]);
        }
    }
}

#[test]
fn snd_memset() {
    let _g = lock();
    unsafe {
        let mut a = [7u8; 100];
        let mut b = [7u8; 100];
        cref::ref_Snd_Memset(a.as_mut_ptr().add(3) as *mut c_void, 0x1ff, 50);
        snd::Snd_Memset(b.as_mut_ptr().add(3) as *mut c_void, 0x1ff, 50);
        assert_eq!(a, b);
    }
}

// ---------------------------------------------------------------------------
// child processes: SNDDMA_Init on SDL's dummy audio driver; GLimp_Init
// (a window and q3vk) under Xvfb

struct Child {
    stdout: String,
    status: Option<i32>,
}

const MARK: &str = "<<<child>>>\n";

fn child(scenario: &str, side: &str, env: &[(&str, &str)]) -> Child {
    let mut cmd = std::process::Command::new(std::env::current_exe().unwrap());
    cmd.args(["--exact", "child_entry", "--nocapture", "--test-threads=1"])
        .env("Q3SDL_CHILD", scenario)
        .env("Q3SDL_SIDE", side);
    for (k, v) in env {
        cmd.env(k, v);
    }
    let o = cmd.output().unwrap();
    let s = String::from_utf8_lossy(&o.stdout).into_owned();
    let stdout = match s.find(MARK) {
        Some(i) => s[i + MARK.len()..].to_string(),
        None => s,
    };
    if !o.status.success() {
        eprintln!("{scenario} {side}: {}", String::from_utf8_lossy(&o.stderr));
    }
    Child { stdout, status: o.status.code() }
}

fn both(scenario: &str, env: &[(&str, &str)]) -> String {
    let c = child(scenario, "c", env);
    let r = child(scenario, "rust", env);
    assert_eq!(c.stdout, r.stdout, "{scenario} {env:?}");
    assert_eq!(c.status, r.status, "{scenario} {env:?}");
    c.stdout
}

#[test]
fn sound_init() {
    let o = both("sound", &[]);
    assert!(o.contains("SDL audio driver dummy"), "{o}");
    both("sound", &[("Q3SDL_SNDBITS", "8"), ("Q3SDL_SNDCHANNELS", "1"), ("Q3SDL_SNDSPEED", "11025")]);
    both("sound", &[("Q3SDL_SNDSAMPLES", "4096")]);
    // no audio driver at all
    both("sound", &[("Q3SDL_NOAUDIO", "1")]);
}

#[test]
fn glimp_init() {
    if !xvfb() {
        eprintln!("glimp_init: skipped (set Q3SDL_XVFB=1 under xvfb-run)");
        return;
    }
    let o = both("glimp", &[]);
    assert!(o.contains("GL_RENDERER"), "{o}");
    both("glimp", &[("Q3SDL_DRIVER", "libGL.so.1"), ("Q3SDL_MODE", "-1")]);
    both("glimp", &[("Q3SDL_MODE", "99")]);
    both("glimp", &[("Q3SDL_MODE", "0"), ("Q3SDL_FULLSCREEN", "1")]);
}

#[test]
fn child_entry() {
    let Ok(scenario) = std::env::var("Q3SDL_CHILD") else { return };
    let c = std::env::var("Q3SDL_SIDE").unwrap() == "c";
    unsafe {
        libc::write(1, MARK.as_ptr() as *const c_void, MARK.len());
        cref::plt_sdl_init();
        video_hint();
        let env = |k: &str| std::env::var(k).ok();
        match scenario.as_str() {
            "sound" => {
                if let Some(v) = env("Q3SDL_SNDBITS") {
                    cvar(c"sndbits", &v);
                }
                if let Some(v) = env("Q3SDL_SNDCHANNELS") {
                    cvar(c"sndchannels", &v);
                }
                if let Some(v) = env("Q3SDL_SNDSPEED") {
                    cvar(c"sndspeed", &v);
                }
                if let Some(v) = env("Q3SDL_SNDSAMPLES") {
                    cvar(c"sndsamples", &v);
                }
                if env("Q3SDL_NOAUDIO").is_some() {
                    SDL_SetHint(SDL_HINT_AUDIO_DRIVER, c"nosuchdriver".as_ptr());
                }
                let ok = if c { cref::ref_SNDDMA_Init() } else { snd::SNDDMA_Init() };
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
                    if c {
                        cref::ref_SNDDMA_BeginPainting();
                        cref::ref_SNDDMA_Submit();
                        let p = cref::ref_SNDDMA_GetDMAPos();
                        println!("[pos in ring {}]", p >= 0 && p < d.samples);
                    } else {
                        snd::SNDDMA_BeginPainting();
                        snd::SNDDMA_Submit();
                        let p = snd::SNDDMA_GetDMAPos();
                        println!("[pos in ring {}]", p >= 0 && p < d.samples);
                    }
                }
                if c {
                    cref::ref_SNDDMA_Shutdown();
                    println!("[shutdown: {} {} {}]", (*addr_of!(dma)).buffer.is_null(), *cref::ref_p_dmasize(), (*cref::ref_p_stream()).is_null());
                } else {
                    snd::SNDDMA_Shutdown();
                    println!("[shutdown: {} {} {}]", (*addr_of!(dma)).buffer.is_null(), snd::dmasize, snd::stream.is_null());
                }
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
                if c {
                    cref::ref_GLimp_Init();
                } else {
                    gl::GLimp_Init();
                }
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
                let window = if c { !cref::ref_sdl_window.is_null() } else { !gl::sdl_window.is_null() };
                println!("[window {window} vk_up {}]", if c { *cref::ref_p_vk_up() } else { gl::vk_up });
                for _ in 0..3 {
                    if c {
                        cref::ref_GLimp_EndFrame();
                    } else {
                        gl::GLimp_EndFrame();
                    }
                }
                cvar(c"r_swapInterval", "1");
                if c {
                    cref::ref_GLimp_EndFrame();
                    cref::ref_GLimp_Shutdown();
                } else {
                    gl::GLimp_EndFrame();
                    gl::GLimp_Shutdown();
                }
                let window = if c { !cref::ref_sdl_window.is_null() } else { !gl::sdl_window.is_null() };
                println!("{}[after: window {window} video {} glConfig zero {}]", out(), SDL_WasInit(SDL_INIT_VIDEO).0 != 0, glconfig_bytes().iter().all(|&b| b == 0));
            }
            s => panic!("unknown scenario {s}"),
        }
        use std::io::Write;
        std::io::stdout().flush().unwrap();
        libc::_exit(0);
    }
}

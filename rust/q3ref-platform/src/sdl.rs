//! The C SDL layer (sdl_glimp.c, sdl_input.c, sdl_snd.c) and linux_qgl.c,
//! prefixed `ref_`, with accessors for their statics (src/*_ref.c), and
//! the renderer and client globals shim_sdl.c defines for both sides.

use std::ffi::{c_char, c_int, c_void};

extern "C" {
    // ---- shim_sdl.c ----
    /// Sets ri (Printf, Error, Cvar_Get, Cvar_Set) and the r_* cvars.
    pub fn plt_sdl_init();
    pub fn plt_sizeof_glconfig_t() -> c_int;
    pub fn plt_sizeof_glstate_t() -> c_int;
    pub fn plt_sizeof_refimport_t() -> c_int;
    pub fn plt_sizeof_clientStatic_t() -> c_int;
    pub fn plt_offsetof_keyCatchers() -> c_int;
    pub fn plt_sizeof_dma_t() -> c_int;

    // ---- sdl_glimp.c ----
    pub static mut ref_glw_state: [*mut c_void; 2];
    pub static mut ref_sdl_window: *mut c_void;
    pub fn ref_GLimp_Init();
    pub fn ref_GLimp_Shutdown();
    pub fn ref_GLimp_EndFrame();
    pub fn ref_GLimp_SetGamma(red: *mut u8, green: *mut u8, blue: *mut u8);
    pub fn ref_GLimp_LogComment(comment: *mut c_char);
    pub fn ref_GLimp_SpawnRenderThread(function: Option<unsafe extern "C" fn()>) -> c_int;
    pub fn ref_GLimp_RendererSleep() -> *mut c_void;
    pub fn ref_GLimp_FrontEndSleep();
    pub fn ref_GLimp_WakeRenderer(data: *mut c_void);
    pub fn ref_Q_stristr(s: *const c_char, find: *const c_char) -> *const c_char;
    pub fn ref_GLW_InitExtensions();
    pub fn ref_p_vk_up() -> *mut c_int;
    pub fn ref_p_r_vkValidation() -> *mut *mut c_void;

    // ---- sdl_input.c ----
    pub fn ref_IN_Init();
    pub fn ref_IN_Shutdown();
    pub fn ref_IN_Frame();
    pub fn ref_IN_Activate();
    pub fn ref_IN_JoyMove();
    pub fn ref_Sys_SendKeyEvents();
    pub fn ref_IN_TranslateKey(key: u32) -> c_int;
    /// `e`: an `SDL_KeyboardEvent *`
    pub fn ref_IN_KeyEvent(e: *const c_void);
    pub fn ref_IN_TextEvent(text: *const c_char);
    pub fn ref_IN_MouseButton(button: u8, down: c_int);
    pub fn ref_IN_SendMouseMotion();
    pub fn ref_IN_JoyAxis(axis: c_int, value: i16);
    pub fn ref_IN_ActivateMouse();
    pub fn ref_IN_DeactivateMouse();
    pub fn ref_p_in_mouse() -> *mut *mut c_void;
    pub fn ref_p_in_nograb() -> *mut *mut c_void;
    pub fn ref_p_in_joystick() -> *mut *mut c_void;
    pub fn ref_p_in_joystickDebug() -> *mut *mut c_void;
    pub fn ref_p_joy_threshold() -> *mut *mut c_void;
    pub fn ref_p_mouse_active() -> *mut c_int;
    pub fn ref_p_mouse_dx() -> *mut f32;
    pub fn ref_p_mouse_dy() -> *mut f32;
    pub fn ref_p_joystick() -> *mut *mut c_void;

    // ---- sdl_snd.c ----
    pub fn ref_Snd_Memset(dest: *mut c_void, val: c_int, count: usize);
    pub fn ref_SNDDMA_Init() -> c_int;
    pub fn ref_SNDDMA_GetDMAPos() -> c_int;
    pub fn ref_SNDDMA_Shutdown();
    pub fn ref_SNDDMA_BeginPainting();
    pub fn ref_SNDDMA_Submit();
    /// `s`: an `SDL_AudioStream *`
    pub fn ref_SNDDMA_Callback(userdata: *mut c_void, s: *mut c_void, additional: c_int, total: c_int);
    pub fn ref_p_dmapos() -> *mut c_int;
    pub fn ref_p_dmasize() -> *mut c_int;
    pub fn ref_p_stream() -> *mut *mut c_void;

    // ---- linux_qgl.c ----
    pub fn ref_QGL_Init(dllname: *const c_char) -> c_int;
    pub fn ref_QGL_Shutdown();
    pub fn ref_QGL_EnableLogging(enable: c_int);
    pub fn ref_GLimp_LogNewFrame();
    pub fn ref_qwglGetProcAddress(symbol: *mut c_char) -> *mut c_void;
    /// the table of linux_qgl_ref.c: every qgl* pointer, with its dll*
    pub fn ref_qgl_count() -> c_int;
    pub fn ref_qgl_name(i: c_int) -> *const c_char;
    pub fn ref_qgl_q(i: c_int) -> *mut c_void;
    pub fn ref_qgl_dll(i: c_int) -> *mut c_void;
}

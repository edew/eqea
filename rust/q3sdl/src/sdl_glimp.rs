//! sdl_glimp.c: the window, through SDL3, and the Vulkan backend.
//!
//! Replaces linux_glimp.c (X11, GLX, XFree86-VidMode). The renderer calls
//! GLimp_Init, GLimp_Shutdown, GLimp_EndFrame, GLimp_SetGamma and the SMP
//! hooks. There is no OpenGL: the window gets a Vulkan surface and the GL
//! entry points the renderer calls come from the q3vk library (rust/q3vk),
//! which implements them on Vulkan. r_glDriver is always "vulkan".
//!
//! The gamma ramp is q3vk's: GLimp_SetGamma hands it the ramp, which it
//! applies when a frame is shown, as a display's hardware ramp does, so
//! deviceSupportsGamma is true and the renderer takes id's hardware-gamma
//! path (overbright when fullscreen, r_gamma not baked into textures).
//!
//! Found in the C: nothing undefined.

use std::ffi::{c_char, c_int, c_void};
use std::ptr::{addr_of, addr_of_mut, null, null_mut};

use sdl3_sys::everything::*;

use crate::engine::*;
use crate::linux_qgl::{qglGetIntegerv, qglGetString, QGL_Init, QGL_Shutdown};
use crate::linux_qgl::{qglActiveTextureARB, qglClientActiveTextureARB, qglLockArraysEXT, qglMultiTexCoord2fARB, qglUnlockArraysEXT};
use crate::sdl_input::IN_Shutdown;

/// `sizeof` of an array, without a reference to the static it is in
fn arr_len<T, const N: usize>(_: *const [T; N]) -> usize {
    N
}

const WINDOW_TITLE: &std::ffi::CStr = c"Quake III: Arena";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(C)]
enum rserr_t {
    RSERR_OK,
    #[allow(dead_code)]
    RSERR_INVALID_FULLSCREEN,
    RSERR_INVALID_MODE,
    #[allow(dead_code)]
    RSERR_UNKNOWN,
}
use rserr_t::*;

/// unix_glw.h's `glwstate_t`
#[repr(C)]
pub struct glwstate_t {
    pub OpenGLLib: *mut c_void, // instance of OpenGL library
    pub log_fp: *mut libc::FILE,
}

#[no_mangle]
pub static mut glw_state: glwstate_t = glwstate_t { OpenGLLib: null_mut(), log_fp: null_mut() };

#[no_mangle]
pub static mut sdl_window: *mut SDL_Window = null_mut();

pub static mut r_vkValidation: *mut cvar_t = null_mut();
pub static mut vk_up: c_int = 0;

unsafe extern "C" fn GLW_VkPrint(msg: *const c_char) {
    (ri.Printf.unwrap())(PRINT_ALL, c"%s".as_ptr(), msg);
}

unsafe extern "C" fn GLW_VkCreateSurface(instance: u64, surface: *mut u64) -> c_int {
    let mut s: VkSurfaceKHR = null_mut();

    if !SDL_Vulkan_CreateSurface(sdl_window, instance as usize as VkInstance, null(), &mut s) {
        (ri.Printf.unwrap())(PRINT_ALL, c"SDL_Vulkan_CreateSurface: %s\n".as_ptr(), SDL_GetError());
        return 0;
    }
    *surface = s as usize as u64;
    1
}

/// GLW_SetModeVulkan: a window with a Vulkan surface, and the q3vk device
/// for it. Always 24-bit colour, 24-bit depth and 8-bit stencil.
unsafe fn GLW_SetModeVulkan(fullscreen: c_int) -> rserr_t {
    let mut flags: SDL_WindowFlags = SDL_WINDOW_VULKAN | SDL_WINDOW_HIDDEN;
    let mut init: qvk_init_t;
    let mut count: Uint32 = 0;

    if fullscreen != 0 {
        flags |= SDL_WINDOW_FULLSCREEN;
    }
    sdl_window = SDL_CreateWindow(WINDOW_TITLE.as_ptr(), glConfig.vidWidth, glConfig.vidHeight, flags);
    if sdl_window.is_null() {
        (ri.Printf.unwrap())(PRINT_ALL, c"Couldn't create a Vulkan window: %s\n".as_ptr(), SDL_GetError());
        return RSERR_INVALID_MODE;
    }
    if fullscreen != 0 {
        let mut closest: SDL_DisplayMode = std::mem::zeroed();
        let display = SDL_GetDisplayForWindow(sdl_window);

        if SDL_GetClosestFullscreenDisplayMode(display, glConfig.vidWidth, glConfig.vidHeight, 0.0, false, &mut closest)
        {
            SDL_SetWindowFullscreenMode(sdl_window, &closest);
            glConfig.displayFrequency = q3shared::c_ftoi(closest.refresh_rate);
        }
    }
    SDL_SetWindowResizable(sdl_window, false);
    SDL_ShowWindow(sdl_window);
    SDL_SyncWindow(sdl_window);

    init = std::mem::zeroed();
    init.print = Some(GLW_VkPrint);
    init.create_surface = Some(GLW_VkCreateSurface);
    init.instance_extensions = SDL_Vulkan_GetInstanceExtensions(&mut count);
    init.num_instance_extensions = count;
    init.width = glConfig.vidWidth;
    init.height = glConfig.vidHeight;
    init.validation = (*r_vkValidation).integer;
    init.swap_interval = (*r_swapInterval).integer;
    if init.instance_extensions.is_null() || qvk_init(&init) == 0 {
        (ri.Printf.unwrap())(PRINT_ALL, c"Couldn't start Vulkan\n".as_ptr());
        SDL_DestroyWindow(sdl_window);
        sdl_window = null_mut();
        return RSERR_INVALID_MODE;
    }
    vk_up = qtrue;
    (*r_swapInterval).modified = qfalse as _;
    (ri.Printf.unwrap())(PRINT_ALL, c"Using 8/8/8 Color bits, 24 depth, 8 stencil display.\n".as_ptr());
    glConfig.colorBits = 24;
    glConfig.depthBits = 24;
    glConfig.stencilBits = 8;
    glConfig.isFullscreen = fullscreen as _;
    (ri.Printf.unwrap())(PRINT_ALL, c"GL_RENDERER: %s\n".as_ptr(), (qglGetString.unwrap())(GL_RENDERER) as *const c_char);
    RSERR_OK
}

/// GLW_SetMode
unsafe fn GLW_SetMode(mode: c_int, fullscreen: c_int) -> rserr_t {
    (ri.Printf.unwrap())(PRINT_ALL, c"Initializing OpenGL display\n".as_ptr());
    (ri.Printf.unwrap())(PRINT_ALL, c"...setting mode %d:".as_ptr(), mode);
    if R_GetModeInfo(
        addr_of_mut!(glConfig.vidWidth),
        addr_of_mut!(glConfig.vidHeight),
        addr_of_mut!(glConfig.windowAspect),
        mode,
    ) == 0
    {
        (ri.Printf.unwrap())(PRINT_ALL, c" invalid mode\n".as_ptr());
        return RSERR_INVALID_MODE;
    }
    (ri.Printf.unwrap())(PRINT_ALL, c" %d %d\n".as_ptr(), glConfig.vidWidth, glConfig.vidHeight);
    GLW_SetModeVulkan(fullscreen)
}

unsafe fn GLW_StartDriverAndSetMode(mode: c_int, mut fullscreen: c_int) -> c_int {
    if fullscreen != 0 && (*(ri.Cvar_Get.unwrap())(c"in_nograb".as_ptr(), c"0".as_ptr(), 0)).integer != 0 {
        (ri.Printf.unwrap())(PRINT_ALL, c"Fullscreen not allowed with in_nograb 1\n".as_ptr());
        (ri.Cvar_Set.unwrap())(c"r_fullscreen".as_ptr(), c"0".as_ptr());
        (*r_fullscreen).modified = qfalse as _;
        fullscreen = qfalse;
    }

    let err = GLW_SetMode(mode, fullscreen);
    match err {
        RSERR_INVALID_FULLSCREEN => {
            (ri.Printf.unwrap())(PRINT_ALL, c"...WARNING: fullscreen unavailable in this mode\n".as_ptr());
            return qfalse;
        }
        RSERR_INVALID_MODE => {
            (ri.Printf.unwrap())(PRINT_ALL, c"...WARNING: could not set the given mode (%d)\n".as_ptr(), mode);
            return qfalse;
        }
        _ => {}
    }
    qtrue
}

unsafe fn GLW_LoadOpenGL(name: *const c_char) -> c_int {
    (ri.Printf.unwrap())(PRINT_ALL, c"...loading %s: ".as_ptr(), name);
    if QGL_Init(name) == 0 {
        (ri.Printf.unwrap())(PRINT_ALL, c"failed\n".as_ptr());
        QGL_Shutdown();
        return qfalse;
    }
    let fullscreen = (*r_fullscreen).integer;
    if GLW_StartDriverAndSetMode((*r_mode).integer, fullscreen) == 0
        && ((*r_mode).integer == 3 || GLW_StartDriverAndSetMode(3, fullscreen) == 0)
    {
        GLimp_Shutdown();
        return qfalse;
    }
    qtrue
}

/// Q_stristr: case-insensitive strstr, as linux_glimp.c had
pub unsafe fn Q_stristr(mut s: *const c_char, mut find: *const c_char) -> *const c_char {
    let mut c: c_char;
    let mut sc: c_char;
    let len: usize;

    c = *find;
    find = find.add(1);
    if c != 0 {
        if c >= b'a' as c_char && c <= b'z' as c_char {
            c -= (b'a' - b'A') as c_char;
        }
        len = libc::strlen(find);
        loop {
            loop {
                sc = *s;
                s = s.add(1);
                if sc == 0 {
                    return null();
                }
                if sc >= b'a' as c_char && sc <= b'z' as c_char {
                    sc -= (b'a' - b'A') as c_char;
                }
                if sc == c {
                    break;
                }
            }
            if Q_stricmpn(s, find, len as c_int) == 0 {
                break;
            }
        }
        s = s.sub(1);
    }
    s
}

unsafe fn GLW_GetProcAddress(name: *const c_char) -> *const c_void {
    qvk_get_proc_address(name)
}

/// GLW_InitExtensions: the extensions linux_glimp.c used, chosen the same way.
pub unsafe fn GLW_InitExtensions() {
    let ext = addr_of_mut!(glConfig.extensions_string) as *const c_char;

    if (*r_allowExtensions).integer == 0 {
        (ri.Printf.unwrap())(PRINT_ALL, c"*** IGNORING OPENGL EXTENSIONS ***\n".as_ptr());
        return;
    }

    (ri.Printf.unwrap())(PRINT_ALL, c"Initializing OpenGL extensions\n".as_ptr());

    // GL_S3_s3tc
    glConfig.textureCompression = TC_NONE;
    if !Q_stristr(ext, c"GL_S3_s3tc".as_ptr()).is_null() {
        if (*r_ext_compressed_textures).value != 0.0 {
            glConfig.textureCompression = TC_S3TC;
            (ri.Printf.unwrap())(PRINT_ALL, c"...using GL_S3_s3tc\n".as_ptr());
        } else {
            (ri.Printf.unwrap())(PRINT_ALL, c"...ignoring GL_S3_s3tc\n".as_ptr());
        }
    } else {
        (ri.Printf.unwrap())(PRINT_ALL, c"...GL_S3_s3tc not found\n".as_ptr());
    }

    // GL_EXT_texture_env_add
    glConfig.textureEnvAddAvailable = qfalse as _;
    if !Q_stristr(ext, c"EXT_texture_env_add".as_ptr()).is_null() {
        if (*r_ext_texture_env_add).integer != 0 {
            glConfig.textureEnvAddAvailable = qtrue as _;
            (ri.Printf.unwrap())(PRINT_ALL, c"...using GL_EXT_texture_env_add\n".as_ptr());
        } else {
            (ri.Printf.unwrap())(PRINT_ALL, c"...ignoring GL_EXT_texture_env_add\n".as_ptr());
        }
    } else {
        (ri.Printf.unwrap())(PRINT_ALL, c"...GL_EXT_texture_env_add not found\n".as_ptr());
    }

    // GL_ARB_multitexture
    qglMultiTexCoord2fARB = None;
    qglActiveTextureARB = None;
    qglClientActiveTextureARB = None;
    if !Q_stristr(ext, c"GL_ARB_multitexture".as_ptr()).is_null() {
        if (*r_ext_multitexture).value != 0.0 {
            qglMultiTexCoord2fARB = std::mem::transmute(GLW_GetProcAddress(c"glMultiTexCoord2fARB".as_ptr()));
            qglActiveTextureARB = std::mem::transmute(GLW_GetProcAddress(c"glActiveTextureARB".as_ptr()));
            qglClientActiveTextureARB = std::mem::transmute(GLW_GetProcAddress(c"glClientActiveTextureARB".as_ptr()));
            if (*addr_of!(qglActiveTextureARB)).is_some() {
                (qglGetIntegerv.unwrap())(GL_MAX_ACTIVE_TEXTURES_ARB, addr_of_mut!(glConfig.maxActiveTextures));
                if glConfig.maxActiveTextures > 1 {
                    (ri.Printf.unwrap())(PRINT_ALL, c"...using GL_ARB_multitexture\n".as_ptr());
                } else {
                    qglMultiTexCoord2fARB = None;
                    qglActiveTextureARB = None;
                    qglClientActiveTextureARB = None;
                    (ri.Printf.unwrap())(PRINT_ALL, c"...not using GL_ARB_multitexture, < 2 texture units\n".as_ptr());
                }
            }
        } else {
            (ri.Printf.unwrap())(PRINT_ALL, c"...ignoring GL_ARB_multitexture\n".as_ptr());
        }
    } else {
        (ri.Printf.unwrap())(PRINT_ALL, c"...GL_ARB_multitexture not found\n".as_ptr());
    }

    // GL_EXT_compiled_vertex_array
    if !Q_stristr(ext, c"GL_EXT_compiled_vertex_array".as_ptr()).is_null() {
        if (*r_ext_compiled_vertex_array).value != 0.0 {
            (ri.Printf.unwrap())(PRINT_ALL, c"...using GL_EXT_compiled_vertex_array\n".as_ptr());
            qglLockArraysEXT = std::mem::transmute(GLW_GetProcAddress(c"glLockArraysEXT".as_ptr()));
            qglUnlockArraysEXT = std::mem::transmute(GLW_GetProcAddress(c"glUnlockArraysEXT".as_ptr()));
            if (*addr_of!(qglLockArraysEXT)).is_none() || (*addr_of!(qglUnlockArraysEXT)).is_none() {
                (ri.Error.unwrap())(ERR_FATAL, c"bad getprocaddress".as_ptr());
            }
        } else {
            (ri.Printf.unwrap())(PRINT_ALL, c"...ignoring GL_EXT_compiled_vertex_array\n".as_ptr());
        }
    } else {
        (ri.Printf.unwrap())(PRINT_ALL, c"...GL_EXT_compiled_vertex_array not found\n".as_ptr());
    }
}

/// strlen(s), for a NUL-terminated string in a char array
unsafe fn cstrlen(s: *const c_char) -> usize {
    libc::strlen(s)
}

/// GLimp_Init
#[no_mangle]
pub unsafe extern "C" fn GLimp_Init() {
    let mut buf = [0 as c_char; 1024];
    let lastValidRenderer = (ri.Cvar_Get.unwrap())(
        c"r_lastValidRenderer".as_ptr(),
        c"(uninitialized)".as_ptr(),
        CVAR_ARCHIVE as c_int,
    );

    // -1: on when q3vk is a debug build
    r_vkValidation = (ri.Cvar_Get.unwrap())(c"r_vkValidation".as_ptr(), c"-1".as_ptr(), (CVAR_ARCHIVE | CVAR_LATCH) as c_int);

    InitSig();

    // the Vulkan backend is the only driver; a config or the UI may still
    // name an OpenGL library, which is ignored
    if Q_stricmp((*r_glDriver).string, QVK_DRIVER_NAME.as_ptr()) != 0 {
        (ri.Printf.unwrap())(
            PRINT_ALL,
            c"r_glDriver %s ignored: no OpenGL in this build, using %s\n".as_ptr(),
            (*r_glDriver).string,
            QVK_DRIVER_NAME.as_ptr(),
        );
    }

    if !(SDL_WasInit(SDL_INIT_VIDEO).0 != 0) && !SDL_InitSubSystem(SDL_INIT_VIDEO) {
        (ri.Error.unwrap())(ERR_FATAL, c"GLimp_Init() - SDL_Init(SDL_INIT_VIDEO) failed: %s\n".as_ptr(), SDL_GetError());
    }
    (ri.Printf.unwrap())(
        PRINT_ALL,
        c"SDL %d.%d.%d, video driver %s\n".as_ptr(),
        SDL_GetVersion() / 1000000,
        (SDL_GetVersion() / 1000) % 1000,
        SDL_GetVersion() % 1000,
        SDL_GetCurrentVideoDriver(),
    );

    if GLW_LoadOpenGL(QVK_DRIVER_NAME.as_ptr()) == 0 {
        (ri.Error.unwrap())(ERR_FATAL, c"GLimp_Init() - could not start the Vulkan backend\n".as_ptr());
    }

    // these values force the UI to disable driver selection
    glConfig.driverType = GLDRV_ICD;
    glConfig.hardwareType = GLHW_GENERIC;

    let vendor = addr_of_mut!(glConfig.vendor_string) as *mut c_char;
    let renderer = addr_of_mut!(glConfig.renderer_string) as *mut c_char;
    let version = addr_of_mut!(glConfig.version_string) as *mut c_char;
    let extensions = addr_of_mut!(glConfig.extensions_string) as *mut c_char;
    Q_strncpyz(vendor, (qglGetString.unwrap())(GL_VENDOR) as *const c_char, arr_len(addr_of!(glConfig.vendor_string)) as c_int);
    Q_strncpyz(renderer, (qglGetString.unwrap())(GL_RENDERER) as *const c_char, arr_len(addr_of!(glConfig.renderer_string)) as c_int);
    if *renderer != 0 && *renderer.add(cstrlen(renderer) - 1) == b'\n' as c_char {
        *renderer.add(cstrlen(renderer) - 1) = 0;
    }
    Q_strncpyz(version, (qglGetString.unwrap())(GL_VERSION) as *const c_char, arr_len(addr_of!(glConfig.version_string)) as c_int);
    Q_strncpyz(
        extensions,
        (qglGetString.unwrap())(GL_EXTENSIONS) as *const c_char,
        arr_len(addr_of!(glConfig.extensions_string)) as c_int,
    );

    // on a new renderer, reset the cvars the X11 code reset (the old
    // chipset workarounds are for hardware SDL3 can't drive)
    Q_strncpyz(buf.as_mut_ptr(), renderer, buf.len() as c_int);
    Q_strlwr(buf.as_mut_ptr());
    if Q_stricmp((*lastValidRenderer).string, renderer) != 0 {
        (ri.Cvar_Set.unwrap())(c"r_textureMode".as_ptr(), c"GL_LINEAR_MIPMAP_NEAREST".as_ptr());
        (ri.Cvar_Set.unwrap())(c"r_picmip".as_ptr(), c"1".as_ptr());
    }
    (ri.Cvar_Set.unwrap())(c"r_lastValidRenderer".as_ptr(), renderer);

    GLW_InitExtensions();

    // q3vk applies the gamma ramp at swap (GLimp_SetGamma)
    glConfig.deviceSupportsGamma = qtrue as _;

    InitSig();
}

/// GLimp_Shutdown
#[no_mangle]
pub unsafe extern "C" fn GLimp_Shutdown() {
    IN_Shutdown();
    if vk_up != 0 {
        qvk_shutdown();
        vk_up = qfalse;
    }
    if !sdl_window.is_null() {
        SDL_DestroyWindow(sdl_window);
        sdl_window = null_mut();
    }
    if SDL_WasInit(SDL_INIT_VIDEO).0 != 0 {
        SDL_QuitSubSystem(SDL_INIT_VIDEO);
    }
    libc::memset(addr_of_mut!(glConfig) as *mut c_void, 0, std::mem::size_of::<glconfig_t>());
    libc::memset(addr_of_mut!(glState) as *mut c_void, 0, std::mem::size_of::<glstate_t>());
    QGL_Shutdown();
}

/// GLimp_EndFrame
#[no_mangle]
pub unsafe extern "C" fn GLimp_EndFrame() {
    if vk_up != 0 {
        qvk_swap_buffers();
        if (*r_swapInterval).modified != 0 {
            qvk_set_swap_interval((*r_swapInterval).integer);
            (*r_swapInterval).modified = qfalse as _;
        }
    }
}

/// GLimp_SetGamma: q3vk applies the ramps from the next frame shown on.
#[no_mangle]
pub unsafe extern "C" fn GLimp_SetGamma(red: *mut u8, green: *mut u8, blue: *mut u8) {
    q3vk::qvk_set_gamma(red, green, blue);
}

#[no_mangle]
pub unsafe extern "C" fn GLimp_LogComment(comment: *mut c_char) {
    if !glw_state.log_fp.is_null() {
        libc::fprintf(glw_state.log_fp, c"%s".as_ptr(), comment);
    }
}

/// No SMP renderer thread: r_smp needs a second context current on another
/// thread, which the original only did with GLX.
#[no_mangle]
pub unsafe extern "C" fn GLimp_SpawnRenderThread(_function: Option<unsafe extern "C" fn()>) -> c_int {
    (ri.Printf.unwrap())(PRINT_WARNING, c"ERROR: SMP support was disabled at compile time\n".as_ptr());
    qfalse
}

#[no_mangle]
pub extern "C" fn GLimp_RendererSleep() -> *mut c_void {
    null_mut()
}

#[no_mangle]
pub extern "C" fn GLimp_FrontEndSleep() {}

#[no_mangle]
pub extern "C" fn GLimp_WakeRenderer(_data: *mut c_void) {}

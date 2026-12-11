//! sdl_glimp.c: the window, through winit, and the wgpu backend (q3vk).
//!
//! Replaces linux_glimp.c (X11, GLX, XFree86-VidMode). The renderer calls
//! GLimp_Init, GLimp_Shutdown, GLimp_EndFrame and GLimp_SetGamma (the SMP
//! hooks went with the renderer's SMP path). There is no OpenGL: the window gets a surface and the GL
//! entry points the renderer calls come from the q3vk library (rust/q3vk),
//! which implements them on wgpu's Vulkan backend. r_glDriver is always
//! "vulkan".
//!
//! The gamma ramp is q3vk's: GLimp_SetGamma hands it the ramp, which it
//! applies when a frame is shown, as a display's hardware ramp does, so
//! deviceSupportsGamma is true and the renderer takes id's hardware-gamma
//! path (overbright when fullscreen, r_gamma not baked into textures).
//!
//! Found in the C: nothing undefined.

use q3shared::global::Global;
use std::ffi::{c_char, c_int};
use std::ptr::{addr_of, addr_of_mut};

use crate::engine::*;
use crate::sdl_input::IN_Shutdown;
use crate::window;

/// `sizeof` of an array, without a reference to the static it is in
fn arr_len<T, const N: usize>(_: *const [T; N]) -> usize {
    N
}

const WINDOW_TITLE: &str = "Quake III: Arena";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(C)]
enum rserr_t {
    RSERR_OK,
    RSERR_INVALID_MODE,
}
use rserr_t::*;

/// The platform's window state: whether q3vk is up (the window is
/// window.rs's)
pub struct Window {
    pub vk_up: c_int,
}

pub static WINDOW: Global<Window> = Global::new(Window { vk_up: 0 });

/// WINDOW as a place: the GL layer is reached from the renderer, q3vk's
/// callbacks and the input code, so no reference to it is held
macro_rules! win {
    () => {
        (*crate::sdl_glimp::WINDOW.as_ptr())
    };
}

pub static r_vkValidation: CvarCell = CvarCell::new();

fn GLW_VkPrint(msg: &str) {
    let msg = std::ffi::CString::new(msg).unwrap();
    unsafe { ri_printf!(PRINT_ALL, c"%s".as_ptr(), msg.as_ptr()) };
}

/// GLW_SetModeVulkan: a window, and the q3vk device for it. Always 24-bit
/// colour, 24-bit depth and 8-bit stencil.
unsafe fn GLW_SetModeVulkan(fullscreen: c_int) -> rserr_t {
    let info = match window::create_window(WINDOW_TITLE, glConfig!().vidWidth, glConfig!().vidHeight, fullscreen != 0) {
        Ok(i) => i,
        Err(e) => {
            let e = std::ffi::CString::new(e).unwrap_or_default();
            ri_printf!(PRINT_ALL, c"Couldn't create a window: %s\n".as_ptr(), e.as_ptr());
            return RSERR_INVALID_MODE;
        }
    };
    if let Some(hz) = info.refresh_hz {
        glConfig!().displayFrequency = hz;
    }
    let Some(w) = window::window() else { return RSERR_INVALID_MODE };
    let init = qvk_init_t {
        print: GLW_VkPrint,
        window: Some(std::sync::Arc::new(window::SurfaceWindow(w))),
        width: glConfig!().vidWidth,
        height: glConfig!().vidHeight,
        validation: r_vkValidation.get().integer(),
        swap_interval: r_swapInterval.get().integer(),
    };
    if qvk_init(&init) == 0 {
        ri_printf!(PRINT_ALL, c"Couldn't start Vulkan\n".as_ptr());
        drop(init);
        window::destroy_window();
        return RSERR_INVALID_MODE;
    }
    win!().vk_up = qtrue;
    r_swapInterval.get().set_modified(false);
    ri_printf!(PRINT_ALL, c"Using 8/8/8 Color bits, 24 depth, 8 stencil display.\n".as_ptr());
    glConfig!().colorBits = 24;
    glConfig!().depthBits = 24;
    glConfig!().stencilBits = 8;
    glConfig!().isFullscreen = fullscreen as _;
    ri_printf!(PRINT_ALL, c"GL_RENDERER: %s\n".as_ptr(), renderer_string().as_ptr());
    RSERR_OK
}

/// GLW_SetMode
unsafe fn GLW_SetMode(mode: c_int, fullscreen: c_int) -> rserr_t {
    ri_printf!(PRINT_ALL, c"Initializing OpenGL display\n".as_ptr());
    ri_printf!(PRINT_ALL, c"...setting mode %d:".as_ptr(), mode);
    if R_GetModeInfo(
        addr_of_mut!(glConfig!().vidWidth),
        addr_of_mut!(glConfig!().vidHeight),
        addr_of_mut!(glConfig!().windowAspect),
        mode,
    ) == 0
    {
        ri_printf!(PRINT_ALL, c" invalid mode\n".as_ptr());
        return RSERR_INVALID_MODE;
    }
    ri_printf!(PRINT_ALL, c" %d %d\n".as_ptr(), glConfig!().vidWidth, glConfig!().vidHeight);
    GLW_SetModeVulkan(fullscreen)
}

unsafe fn GLW_StartDriverAndSetMode(mode: c_int, mut fullscreen: c_int) -> c_int {
    if fullscreen != 0 && (*q3renderer::ri().Cvar_Get(c"in_nograb".as_ptr(), c"0".as_ptr(), 0)).integer != 0 {
        ri_printf!(PRINT_ALL, c"Fullscreen not allowed with in_nograb 1\n".as_ptr());
        q3renderer::ri().Cvar_Set(c"r_fullscreen".as_ptr(), c"0".as_ptr());
        r_fullscreen.get().set_modified(false);
        fullscreen = qfalse;
    }

    if GLW_SetMode(mode, fullscreen) == RSERR_INVALID_MODE {
        ri_printf!(PRINT_ALL, c"...WARNING: could not set the given mode (%d)\n".as_ptr(), mode);
        return qfalse;
    }
    qtrue
}

unsafe fn GLW_LoadOpenGL(name: *const c_char) -> c_int {
    // linux_qgl.c's QGL_Init loaded the GL library here: the Vulkan
    // backend is in the executable, and its device comes with the window
    ri_printf!(PRINT_ALL, c"...loading %s: ".as_ptr(), name);
    let fullscreen = r_fullscreen.get().integer();
    if GLW_StartDriverAndSetMode(r_mode.get().integer(), fullscreen) == 0
        && (r_mode.get().integer() == 3 || GLW_StartDriverAndSetMode(3, fullscreen) == 0)
    {
        GLimp_Shutdown();
        return qfalse;
    }
    qtrue
}

/// What the renderer logs and the UI shows as GL_VENDOR, GL_VERSION and
/// GL_EXTENSIONS. The extensions are GL_S3_s3tc as the reference's GL has
/// it, so the renderer logs the same lines; with r_ext_compressed_textures
/// it would get GL_RGB4_S3TC, which is stored uncompressed.
const VENDOR: &std::ffi::CStr = c"q3vk";
const VERSION: &std::ffi::CStr = c"1.1 q3vk";
const EXTENSIONS: &std::ffi::CStr = c"GL_ARB_multitexture GL_EXT_texture_env_add GL_S3_s3tc ";

/// GL_RENDERER: the Vulkan device
fn renderer_string() -> std::ffi::CString {
    let name = q3vk::device_name().unwrap_or_default().replace('\0', " ");
    std::ffi::CString::new(format!("q3vk Vulkan on {name}")).unwrap()
}

/// GLW_InitExtensions: the extensions linux_glimp.c used, chosen the same
/// way. All three are in EXTENSIONS, so none is "not found".
pub unsafe fn GLW_InitExtensions() {
    if r_allowExtensions.get().integer() == 0 {
        ri_printf!(PRINT_ALL, c"*** IGNORING OPENGL EXTENSIONS ***\n".as_ptr());
        return;
    }

    ri_printf!(PRINT_ALL, c"Initializing OpenGL extensions\n".as_ptr());

    // GL_S3_s3tc
    glConfig!().textureCompression = TC_NONE;
    if r_ext_compressed_textures.get().value() != 0.0 {
        glConfig!().textureCompression = TC_S3TC;
        ri_printf!(PRINT_ALL, c"...using GL_S3_s3tc\n".as_ptr());
    } else {
        ri_printf!(PRINT_ALL, c"...ignoring GL_S3_s3tc\n".as_ptr());
    }

    // GL_EXT_texture_env_add
    glConfig!().textureEnvAddAvailable = qfalse as _;
    if r_ext_texture_env_add.get().integer() != 0 {
        glConfig!().textureEnvAddAvailable = qtrue as _;
        ri_printf!(PRINT_ALL, c"...using GL_EXT_texture_env_add\n".as_ptr());
    } else {
        ri_printf!(PRINT_ALL, c"...ignoring GL_EXT_texture_env_add\n".as_ptr());
    }

    // GL_ARB_multitexture: the renderer multitextures when
    // glConfig!().maxActiveTextures says it has q3vk's two units
    if r_ext_multitexture.get().value() != 0.0 {
        glConfig!().maxActiveTextures = q3vk::TEXTURE_UNITS;
        ri_printf!(PRINT_ALL, c"...using GL_ARB_multitexture\n".as_ptr());
    } else {
        ri_printf!(PRINT_ALL, c"...ignoring GL_ARB_multitexture\n".as_ptr());
    }
}

/// strlen(s), for a NUL-terminated string in a char array
unsafe fn cstrlen(s: *const c_char) -> usize {
    std::ffi::CStr::from_ptr(s).count_bytes()
}

/// GLimp_Init
pub unsafe fn GLimp_Init() {
    let mut buf = [0 as c_char; 1024];
    let lastValidRenderer =
        q3renderer::ri().Cvar_Get(c"r_lastValidRenderer".as_ptr(), c"(uninitialized)".as_ptr(), CVAR_ARCHIVE as c_int);

    // -1: on when q3vk is a debug build
    r_vkValidation.set(CvarRef::from_ptr(q3renderer::ri().Cvar_Get(
        c"r_vkValidation".as_ptr(),
        c"-1".as_ptr(),
        (CVAR_ARCHIVE | CVAR_LATCH) as c_int,
    )));

    // the Vulkan backend is the only driver; a config or the UI may still
    // name an OpenGL library, which is ignored
    if Q_stricmp(r_glDriver.get().string_ptr(), QVK_DRIVER_NAME.as_ptr()) != 0 {
        ri_printf!(
            PRINT_ALL,
            c"r_glDriver %s ignored: no OpenGL in this build, using %s\n".as_ptr(),
            r_glDriver.get().string_ptr(),
            QVK_DRIVER_NAME.as_ptr(),
        );
    }

    if let Err(e) = window::init_video() {
        let e = std::ffi::CString::new(e).unwrap_or_default();
        ri_error!(ERR_FATAL, c"GLimp_Init() - the window system failed: %s\n".as_ptr(), e.as_ptr());
    }
    let driver = std::ffi::CString::new(window::video_driver()).unwrap();
    ri_printf!(PRINT_ALL, c"winit, video driver %s\n".as_ptr(), driver.as_ptr());

    if GLW_LoadOpenGL(QVK_DRIVER_NAME.as_ptr()) == 0 {
        ri_error!(ERR_FATAL, c"GLimp_Init() - could not start the Vulkan backend\n".as_ptr());
    }

    // these values force the UI to disable driver selection
    glConfig!().driverType = GLDRV_ICD;
    glConfig!().hardwareType = GLHW_GENERIC;

    let vendor = addr_of_mut!(glConfig!().vendor_string) as *mut c_char;
    let renderer = addr_of_mut!(glConfig!().renderer_string) as *mut c_char;
    let version = addr_of_mut!(glConfig!().version_string) as *mut c_char;
    let extensions = addr_of_mut!(glConfig!().extensions_string) as *mut c_char;
    Q_strncpyz(vendor, VENDOR.as_ptr(), arr_len(addr_of!(glConfig!().vendor_string)) as c_int);
    Q_strncpyz(renderer, renderer_string().as_ptr(), arr_len(addr_of!(glConfig!().renderer_string)) as c_int);
    if *renderer != 0 && *renderer.add(cstrlen(renderer) - 1) == b'\n' as c_char {
        *renderer.add(cstrlen(renderer) - 1) = 0;
    }
    Q_strncpyz(version, VERSION.as_ptr(), arr_len(addr_of!(glConfig!().version_string)) as c_int);
    Q_strncpyz(extensions, EXTENSIONS.as_ptr(), arr_len(addr_of!(glConfig!().extensions_string)) as c_int);

    // on a new renderer, reset the cvars the X11 code reset (the old
    // chipset workarounds are for hardware SDL3 can't drive)
    Q_strncpyz(buf.as_mut_ptr(), renderer, buf.len() as c_int);
    Q_strlwr(buf.as_mut_ptr());
    if Q_stricmp((*lastValidRenderer).string, renderer) != 0 {
        q3renderer::ri().Cvar_Set(c"r_textureMode".as_ptr(), c"GL_LINEAR_MIPMAP_NEAREST".as_ptr());
        q3renderer::ri().Cvar_Set(c"r_picmip".as_ptr(), c"1".as_ptr());
    }
    q3renderer::ri().Cvar_Set(c"r_lastValidRenderer".as_ptr(), renderer);

    GLW_InitExtensions();

    // q3vk applies the gamma ramp at swap (GLimp_SetGamma)
    glConfig!().deviceSupportsGamma = qtrue as _;
}

/// GLimp_Shutdown
pub unsafe fn GLimp_Shutdown() {
    IN_Shutdown();
    if win!().vk_up != 0 {
        qvk_shutdown();
        win!().vk_up = qfalse;
    }
    window::quit_video();
    std::ptr::write_bytes(addr_of_mut!(glConfig!()), 0, 1);
}

/// GLimp_EndFrame
pub unsafe fn GLimp_EndFrame() {
    if win!().vk_up != 0 {
        qvk_swap_buffers();
        if r_swapInterval.get().modified() {
            qvk_set_swap_interval(r_swapInterval.get().integer());
            r_swapInterval.get().set_modified(false);
        }
    }
}

/// GLimp_SetGamma: q3vk applies the ramps from the next frame shown on.
pub unsafe fn GLimp_SetGamma(red: *mut u8, green: *mut u8, blue: *mut u8) {
    let ramp = |p: *mut u8| &*(p as *const [u8; 256]);
    q3vk::qvk_set_gamma(ramp(red), ramp(green), ramp(blue));
}

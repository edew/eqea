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

use std::ffi::{c_int, CStr, CString};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use crate::engine::*;
use crate::sdl_input::IN_Shutdown;
use crate::window;

const WINDOW_TITLE: &str = "Quake III: Arena";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum rserr_t {
    RSERR_OK,
    RSERR_INVALID_MODE,
}
use rserr_t::*;

/// Whether q3vk is up (the window is window.rs's)
static VK_UP: AtomicBool = AtomicBool::new(false);

pub static r_vkValidation: CvarCell = CvarCell::new();

fn GLW_VkPrint(msg: &str) {
    ri_print(PRINT_ALL, msg);
}

/// GLW_SetModeVulkan: a window, and the q3vk device for it. Always 24-bit
/// colour, 24-bit depth and 8-bit stencil.
fn GLW_SetModeVulkan(glConfig: &mut glconfig_t, fullscreen: bool) -> rserr_t {
    window::set_ignore_input(crate::sdl_input::input_ignored());
    let info = match window::create_window(WINDOW_TITLE, glConfig.vidWidth, glConfig.vidHeight, fullscreen) {
        Ok(i) => i,
        Err(e) => {
            ri_print(PRINT_ALL, &format!("Couldn't create a window: {e}\n"));
            return RSERR_INVALID_MODE;
        }
    };
    if let Some(hz) = info.refresh_hz {
        glConfig.displayFrequency = hz;
    }
    let Some(w) = window::window() else { return RSERR_INVALID_MODE };
    let init = qvk_init_t {
        print: GLW_VkPrint,
        window: Some(std::sync::Arc::new(window::SurfaceWindow(w))),
        width: glConfig.vidWidth,
        height: glConfig.vidHeight,
        validation: r_vkValidation.get().integer(),
        swap_interval: r_swapInterval.get().integer(),
    };
    if qvk_init(&init) == 0 {
        ri_print(PRINT_ALL, "Couldn't start Vulkan\n");
        drop(init);
        window::destroy_window();
        return RSERR_INVALID_MODE;
    }
    VK_UP.store(true, Relaxed);
    r_swapInterval.get().set_modified(false);
    ri_print(PRINT_ALL, "Using 8/8/8 Color bits, 24 depth, 8 stencil display.\n");
    glConfig.colorBits = 24;
    glConfig.depthBits = 24;
    glConfig.stencilBits = 8;
    glConfig.isFullscreen = fullscreen as _;
    ri_print(PRINT_ALL, &format!("GL_RENDERER: {}\n", renderer_string().to_string_lossy()));
    RSERR_OK
}

/// GLW_SetMode
fn GLW_SetMode(glConfig: &mut glconfig_t, mode: c_int, fullscreen: bool) -> rserr_t {
    ri_print(PRINT_ALL, "Initializing OpenGL display\n");
    ri_print(PRINT_ALL, &format!("...setting mode {mode}:"));
    let Some((w, h, aspect)) = R_GetModeInfo(mode) else {
        ri_print(PRINT_ALL, " invalid mode\n");
        return RSERR_INVALID_MODE;
    };
    glConfig.vidWidth = w;
    glConfig.vidHeight = h;
    glConfig.windowAspect = aspect;
    ri_print(PRINT_ALL, &format!(" {} {}\n", w, h));
    GLW_SetModeVulkan(glConfig, fullscreen)
}

fn GLW_StartDriverAndSetMode(glConfig: &mut glconfig_t, mode: c_int, mut fullscreen: bool) -> bool {
    if fullscreen && q3renderer::ri().Cvar_Get(c"in_nograb", c"0", 0).integer() != 0 {
        ri_print(PRINT_ALL, "Fullscreen not allowed with in_nograb 1\n");
        q3renderer::ri().Cvar_Set(c"r_fullscreen", Some(c"0"));
        r_fullscreen.get().set_modified(false);
        fullscreen = false;
    }

    if GLW_SetMode(glConfig, mode, fullscreen) == RSERR_INVALID_MODE {
        ri_print(PRINT_ALL, &format!("...WARNING: could not set the given mode ({mode})\n"));
        return false;
    }
    true
}

fn GLW_LoadOpenGL(glConfig: &mut glconfig_t, name: &CStr) -> bool {
    // linux_qgl.c's QGL_Init loaded the GL library here: the Vulkan
    // backend is in the executable, and its device comes with the window
    ri_print(PRINT_ALL, &format!("...loading {}: ", name.to_string_lossy()));
    let fullscreen = r_fullscreen.get().integer() != 0;
    if !GLW_StartDriverAndSetMode(glConfig, r_mode.get().integer(), fullscreen)
        && (r_mode.get().integer() == 3 || !GLW_StartDriverAndSetMode(glConfig, 3, fullscreen))
    {
        shutdown(Some(glConfig));
        return false;
    }
    true
}

/// What the renderer logs and the UI shows as GL_VENDOR, GL_VERSION and
/// GL_EXTENSIONS. The extensions are GL_S3_s3tc as the reference's GL has
/// it, so the renderer logs the same lines; with r_ext_compressed_textures
/// it would get GL_RGB4_S3TC, which is stored uncompressed.
const VENDOR: &CStr = c"q3vk";
const VERSION: &CStr = c"1.1 q3vk";
const EXTENSIONS: &CStr = c"GL_ARB_multitexture GL_EXT_texture_env_add GL_S3_s3tc ";

/// GL_RENDERER: the Vulkan device
fn renderer_string() -> CString {
    let name = q3vk::device_name().unwrap_or_default().replace('\0', " ");
    cs(&format!("q3vk Vulkan on {name}"))
}

/// GLW_InitExtensions: the extensions linux_glimp.c used, chosen the same
/// way. All three are in EXTENSIONS, so none is "not found".
pub fn GLW_InitExtensions(glConfig: &mut glconfig_t) {
    if r_allowExtensions.get().integer() == 0 {
        ri_print(PRINT_ALL, "*** IGNORING OPENGL EXTENSIONS ***\n");
        return;
    }

    ri_print(PRINT_ALL, "Initializing OpenGL extensions\n");

    // GL_S3_s3tc
    glConfig.textureCompression = TC_NONE;
    if r_ext_compressed_textures.get().value() != 0.0 {
        glConfig.textureCompression = TC_S3TC;
        ri_print(PRINT_ALL, "...using GL_S3_s3tc\n");
    } else {
        ri_print(PRINT_ALL, "...ignoring GL_S3_s3tc\n");
    }

    // GL_EXT_texture_env_add
    glConfig.textureEnvAddAvailable = 0;
    if r_ext_texture_env_add.get().integer() != 0 {
        glConfig.textureEnvAddAvailable = 1;
        ri_print(PRINT_ALL, "...using GL_EXT_texture_env_add\n");
    } else {
        ri_print(PRINT_ALL, "...ignoring GL_EXT_texture_env_add\n");
    }

    // GL_ARB_multitexture: the renderer multitextures when
    // glConfig.maxActiveTextures says it has q3vk's two units
    if r_ext_multitexture.get().value() != 0.0 {
        glConfig.maxActiveTextures = q3vk::TEXTURE_UNITS;
        ri_print(PRINT_ALL, "...using GL_ARB_multitexture\n");
    } else {
        ri_print(PRINT_ALL, "...ignoring GL_ARB_multitexture\n");
    }
}

/// GLimp_Init
pub fn GLimp_Init(glConfig: &mut glconfig_t) {
    let lastValidRenderer = q3renderer::ri().Cvar_Get(c"r_lastValidRenderer", c"(uninitialized)", CVAR_ARCHIVE as c_int);

    // -1: on when q3vk is a debug build
    r_vkValidation.set(Some(q3renderer::ri().Cvar_Get(c"r_vkValidation", c"-1", (CVAR_ARCHIVE | CVAR_LATCH) as c_int)));

    // the Vulkan backend is the only driver; a config or the UI may still
    // name an OpenGL library, which is ignored
    let driver = r_glDriver.get().string();
    if Q_stricmp(&driver, QVK_DRIVER_NAME) != 0 {
        ri_print(
            PRINT_ALL,
            &format!(
                "r_glDriver {} ignored: no OpenGL in this build, using {}\n",
                driver.to_string_lossy(),
                QVK_DRIVER_NAME.to_string_lossy()
            ),
        );
    }

    if let Err(e) = window::init_video() {
        ri_error(ERR_FATAL, &format!("GLimp_Init() - the window system failed: {e}\n"));
    }
    ri_print(PRINT_ALL, &format!("winit, video driver {}\n", window::video_driver()));

    if !GLW_LoadOpenGL(glConfig, QVK_DRIVER_NAME) {
        ri_error(ERR_FATAL, "GLimp_Init() - could not start the Vulkan backend\n");
    }

    // these values force the UI to disable driver selection
    glConfig.driverType = GLDRV_ICD;
    glConfig.hardwareType = GLHW_GENERIC;

    let renderer = renderer_string();
    Q_strncpyz(&mut glConfig.vendor_string, VENDOR);
    Q_strncpyz(&mut glConfig.renderer_string, &renderer);
    // a trailing newline of the renderer string goes
    let r = &mut glConfig.renderer_string;
    let n = r.iter().position(|&c| c == 0).unwrap_or(r.len());
    if n > 0 && r[n - 1] == b'\n' as _ {
        r[n - 1] = 0;
    }
    Q_strncpyz(&mut glConfig.version_string, VERSION);
    Q_strncpyz(&mut glConfig.extensions_string, EXTENSIONS);

    // on a new renderer, reset the cvars the X11 code reset (the old
    // chipset workarounds are for hardware SDL3 can't drive)
    let renderer = cs(&String::from_utf8_lossy(
        &glConfig.renderer_string.iter().take_while(|&&c| c != 0).map(|&c| c as u8).collect::<Vec<u8>>(),
    ));
    if Q_stricmp(&lastValidRenderer.string(), &renderer) != 0 {
        q3renderer::ri().Cvar_Set(c"r_textureMode", Some(c"GL_LINEAR_MIPMAP_NEAREST"));
        q3renderer::ri().Cvar_Set(c"r_picmip", Some(c"1"));
    }
    q3renderer::ri().Cvar_Set(c"r_lastValidRenderer", Some(&renderer));

    GLW_InitExtensions(glConfig);

    // q3vk applies the gamma ramp at swap (GLimp_SetGamma)
    glConfig.deviceSupportsGamma = 1;
}

/// GLimp_Shutdown, and glConfig cleared where the caller has it
fn shutdown(glConfig: Option<&mut glconfig_t>) {
    IN_Shutdown();
    if VK_UP.swap(false, Relaxed) {
        qvk_shutdown();
    }
    window::quit_video();
    if let Some(c) = glConfig {
        *c = glconfig_t::default();
    }
}

/// GLimp_Shutdown (the renderer clears its glConfig itself)
pub fn GLimp_Shutdown() {
    shutdown(None)
}

/// GLimp_EndFrame
pub fn GLimp_EndFrame() {
    if VK_UP.load(Relaxed) {
        qvk_swap_buffers();
        if r_swapInterval.get().modified() {
            qvk_set_swap_interval(r_swapInterval.get().integer());
            r_swapInterval.get().set_modified(false);
        }
    }
}

/// GLimp_SetGamma: q3vk applies the ramps from the next frame shown on.
pub fn GLimp_SetGamma(red: &[u8; 256], green: &[u8; 256], blue: &[u8; 256]) {
    q3vk::qvk_set_gamma(red, green, blue);
}

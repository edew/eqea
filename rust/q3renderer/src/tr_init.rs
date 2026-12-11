//! tr_init.c: functions that are not called every frame: the renderer's
//! globals (glConfig, glState, the r_* cvars, max_polys/max_polyverts),
//! cvar registration, R_Init, screenshots and levelshots, the default GL
//! state, gfxinfo, RE_Shutdown and GetRefAPI.
//!
//! The extension pointers tr_init.c defines (qglActiveTextureARB & co.) are
//! `Gl::multitexture` here.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
//!
//! Found in the C: nothing undefined on the paths the engine takes.
//! (R_LevelShot dereferences tr.world, so `screenshot levelshot` with no
//! map loaded is a NULL dereference in both.)

use crate::draw::{gl, read_pixels, set_color, texture_2d};
use core::ffi::CStr;
use core::ptr::{null, null_mut};
use crate::shared::*;
use crate::tr_main::{Renderer, R};

/// A console command: a function for Cmd_AddCommand that takes the
/// renderer once and calls `f(r)`.
macro_rules! entry {
    ($f:path, ()) => {{
        unsafe fn e() {
            $f($crate::tr_main::R.get())
        }
        Some(e)
    }};
}

/// An entry point: an `extern "C"` function for the engine's tables
/// (refexport_t, Cmd_AddCommand) that takes the renderer once and calls
/// `f(r, args)`.
use crate::tr_backend::{GL_SelectTexture, GL_TexEnv, RB_ShowImages, RE_StretchRaw, RE_UploadCinematic};
use crate::tr_bsp::{RE_LoadWorldMap, R_GetEntityToken};
use crate::tr_cmds::{RE_BeginFrame, RE_EndFrame, RE_SetColor, RE_StretchPic, R_GetCommandBuffer, R_SyncRenderThread};
use crate::tr_font::{RE_RegisterFont, R_DoneFreeType, R_InitFreeType};
use crate::tr_image::{
    GL_TextureMode, RE_RegisterSkin, R_DeleteTextures, R_GammaCorrect, R_ImageList_f, R_InitFogTable, R_InitImages,
    R_InitSkins, R_SkinList_f, SaveJPG,
};
use crate::tr_light::R_LightForPoint;
use crate::tr_marks::R_MarkFragments;
use crate::tr_model::{RE_BeginRegistration, RE_RegisterModel, R_LerpTag, R_ModelBounds, R_ModelInit, R_Modellist_f};
use crate::tr_noise::R_NoiseInit;
use crate::tr_scene::{
    RE_AddAdditiveLightToScene, RE_AddLightToScene, RE_AddPolyToScene, RE_AddRefEntityToScene, RE_ClearScene,
    RE_RenderScene, R_ToggleSmpFrame,
};

use crate::tr_shader::{RE_RegisterShader, RE_RegisterShaderNoMip, R_InitShaders, R_RemapShader, R_ShaderList_f};
use crate::tr_world::R_inPVS;
use q3shared::cvar::{CvarCell, CvarRef};
use q3shared::q_shared::{Q_strlwr, Q_strncpyz};

/// tr_init.c's file statics, in the [`Renderer`](crate::tr_main::Renderer).
pub struct InitState {
    pub(crate) max_polys: c_int,
    pub(crate) max_polyverts: c_int,
    /// bad things if two screenshots per frame?
    pub(crate) R_TakeScreenshot_fileName: [c_char; MAX_OSPATH as usize],
    pub(crate) R_ScreenShot_f_lastNumber: c_int,
    pub(crate) R_ScreenShotJPEG_f_lastNumber: c_int,
}

impl InitState {
    pub(crate) const fn new() -> Self {
        InitState {
            max_polys: 0,
            max_polyverts: 0,
            R_TakeScreenshot_fileName: [0; MAX_OSPATH as usize],
            R_ScreenShot_f_lastNumber: -1,
            R_ScreenShotJPEG_f_lastNumber: -1,
        }
    }
}

/// tr_init.c's glConfig: what the window and the backend can do. q3sdl's
/// GLimp_Init fills it in. The renderer and q3sdl reach it as a place
/// (`glConfig!().vidWidth`), as the client reaches its state (`client!()`),
/// and keep no reference to it across a call: the engine's thread alone
/// touches it.
pub static GL_CONFIG: q3shared::global::Global<glconfig_t> = q3shared::global::Global::new(unsafe { zeroed() });
/// The GL state the back end keeps (see glstate_t), as glConfig
pub static GL_STATE: q3shared::global::Global<glstate_t> = q3shared::global::Global::new(glstate_t::new());

/// `glConfig`, as a place
macro_rules! glConfig {
    () => {
        (*$crate::tr_init::GL_CONFIG.as_ptr())
    };
}
pub(crate) use glConfig;

/// `glState`, as a place
macro_rules! glState {
    () => {
        (*$crate::tr_init::GL_STATE.as_ptr())
    };
}
pub(crate) use glState;

pub(crate) static r_railWidth: CvarCell = CvarCell::new();
pub(crate) static r_railCoreWidth: CvarCell = CvarCell::new();
pub(crate) static r_railSegmentLength: CvarCell = CvarCell::new();
pub(crate) static r_ignoreFastPath: CvarCell = CvarCell::new();
pub(crate) static r_detailTextures: CvarCell = CvarCell::new();
pub(crate) static r_znear: CvarCell = CvarCell::new();
pub(crate) static r_skipBackEnd: CvarCell = CvarCell::new();
pub(crate) static r_measureOverdraw: CvarCell = CvarCell::new();
pub(crate) static r_fastsky: CvarCell = CvarCell::new();
pub(crate) static r_dynamiclight: CvarCell = CvarCell::new();
pub(crate) static r_lodbias: CvarCell = CvarCell::new();
pub(crate) static r_lodscale: CvarCell = CvarCell::new();
pub(crate) static r_norefresh: CvarCell = CvarCell::new();
pub(crate) static r_drawentities: CvarCell = CvarCell::new();
pub(crate) static r_drawworld: CvarCell = CvarCell::new();
pub(crate) static r_speeds: CvarCell = CvarCell::new();
pub(crate) static r_fullbright: CvarCell = CvarCell::new();
pub(crate) static r_novis: CvarCell = CvarCell::new();
pub(crate) static r_nocull: CvarCell = CvarCell::new();
pub(crate) static r_facePlaneCull: CvarCell = CvarCell::new();
pub(crate) static r_showcluster: CvarCell = CvarCell::new();
pub(crate) static r_nocurves: CvarCell = CvarCell::new();
pub static r_allowExtensions: CvarCell = CvarCell::new();
pub static r_ext_compressed_textures: CvarCell = CvarCell::new();
pub static r_ext_multitexture: CvarCell = CvarCell::new();
pub static r_ext_texture_env_add: CvarCell = CvarCell::new();
pub(crate) static r_texturebits: CvarCell = CvarCell::new();
pub static r_glDriver: CvarCell = CvarCell::new();
pub(crate) static r_lightmap: CvarCell = CvarCell::new();
pub(crate) static r_vertexLight: CvarCell = CvarCell::new();
pub(crate) static r_uiFullScreen: CvarCell = CvarCell::new();
pub(crate) static r_shadows: CvarCell = CvarCell::new();
pub static r_mode: CvarCell = CvarCell::new();
pub(crate) static r_nobind: CvarCell = CvarCell::new();
pub(crate) static r_singleShader: CvarCell = CvarCell::new();
pub(crate) static r_roundImagesDown: CvarCell = CvarCell::new();
pub(crate) static r_colorMipLevels: CvarCell = CvarCell::new();
pub(crate) static r_picmip: CvarCell = CvarCell::new();
pub(crate) static r_showtris: CvarCell = CvarCell::new();
pub(crate) static r_showsky: CvarCell = CvarCell::new();
pub(crate) static r_shownormals: CvarCell = CvarCell::new();
pub(crate) static r_finish: CvarCell = CvarCell::new();
pub(crate) static r_clear: CvarCell = CvarCell::new();
pub static r_swapInterval: CvarCell = CvarCell::new();
pub(crate) static r_textureMode: CvarCell = CvarCell::new();
pub(crate) static r_offsetFactor: CvarCell = CvarCell::new();
pub(crate) static r_offsetUnits: CvarCell = CvarCell::new();
pub(crate) static r_gamma: CvarCell = CvarCell::new();
pub(crate) static r_intensity: CvarCell = CvarCell::new();
pub(crate) static r_lockpvs: CvarCell = CvarCell::new();
pub(crate) static r_noportals: CvarCell = CvarCell::new();
pub(crate) static r_portalOnly: CvarCell = CvarCell::new();
pub(crate) static r_subdivisions: CvarCell = CvarCell::new();
pub(crate) static r_lodCurveError: CvarCell = CvarCell::new();
pub static r_fullscreen: CvarCell = CvarCell::new();
pub(crate) static r_customwidth: CvarCell = CvarCell::new();
pub(crate) static r_customheight: CvarCell = CvarCell::new();
pub(crate) static r_customaspect: CvarCell = CvarCell::new();
pub(crate) static r_overBrightBits: CvarCell = CvarCell::new();
pub(crate) static r_mapOverBrightBits: CvarCell = CvarCell::new();
pub(crate) static r_debugSurface: CvarCell = CvarCell::new();
pub(crate) static r_simpleMipMaps: CvarCell = CvarCell::new();
pub(crate) static r_showImages: CvarCell = CvarCell::new();
pub(crate) static r_ambientScale: CvarCell = CvarCell::new();
pub(crate) static r_directedScale: CvarCell = CvarCell::new();
pub(crate) static r_debugLight: CvarCell = CvarCell::new();
pub(crate) static r_debugSort: CvarCell = CvarCell::new();
pub(crate) static r_printShaders: CvarCell = CvarCell::new();
pub(crate) static r_maxpolys: CvarCell = CvarCell::new();
pub(crate) static r_maxpolyverts: CvarCell = CvarCell::new();

unsafe fn AssertCvarRange(cv: CvarRef, minVal: f32, maxVal: f32, shouldBeIntegral: qboolean) {
    if shouldBeIntegral != 0 {
        if c_ftoi(cv.value()) != cv.integer() {
            ri_printf!(
                PRINT_WARNING,
                "WARNING: cvar '%s' must be integral (%f)\n",
                cv.name().as_ptr(),
                cv.value() as f64
            );
            ri!(Cvar_Set(CStr::from_ptr(cv.name().as_ptr()), Some(CStr::from_ptr(va!(cs!("%d") as *mut c_char, cv.integer())))));
        }
    }

    if cv.value() < minVal {
        ri_printf!(
            PRINT_WARNING,
            "WARNING: cvar '%s' out of range (%f < %f)\n",
            cv.name().as_ptr(),
            cv.value() as f64,
            minVal as f64
        );
        ri!(Cvar_Set(CStr::from_ptr(cv.name().as_ptr()), Some(CStr::from_ptr(va!(cs!("%f") as *mut c_char, minVal as f64)))));
    } else if cv.value() > maxVal {
        ri_printf!(
            PRINT_WARNING,
            "WARNING: cvar '%s' out of range (%f > %f)\n",
            cv.name().as_ptr(),
            cv.value() as f64,
            maxVal as f64
        );
        ri!(Cvar_Set(CStr::from_ptr(cv.name().as_ptr()), Some(CStr::from_ptr(va!(cs!("%f") as *mut c_char, maxVal as f64)))));
    }
}

/*
** InitOpenGL
**
** This function is responsible for initializing a valid OpenGL subsystem.  This
** is done by calling GLimp_Init (which gives us a working OGL subsystem) then
** setting variables, checking GL constants, and reporting the gfx system config
** to the user.
*/
unsafe fn InitOpenGL(r: &mut Renderer) {
    let mut renderer_buffer: [c_char; 1024] = [0; 1024];

    //
    // initialize OS specific portions of the renderer
    //
    // GLimp_Init directly or indirectly references the following cvars:
    //		- r_fullscreen
    //		- r_glDriver
    //		- r_mode
    //		- r_gamma
    //

    if glConfig!().vidWidth == 0 {
        GLimp_Init();

        strcpy(renderer_buffer.as_mut_ptr(), glConfig!().renderer_string.as_ptr());
        Q_strlwr(renderer_buffer.as_mut_ptr());

        // GL's viewport and scissor start as the window
        let g = gl();
        g.viewport = [0, 0, glConfig!().vidWidth, glConfig!().vidHeight];
        g.scissor = g.viewport;

        // OpenGL driver constants
        glConfig!().maxTextureSize = q3vk::max_texture_size().min(i32::MAX as u32) as GLint;

        // stubbed or broken drivers may have reported 0...
        if glConfig!().maxTextureSize <= 0 {
            glConfig!().maxTextureSize = 0;
        }
    }

    // print info
    GfxInfo_f(r);

    // set default state
    GL_SetDefaultState(r);
}

/// GL_ARB_multitexture is on: GLimp_Init gives the renderer its texture
/// units only then
pub(crate) unsafe fn multitexture() -> bool {
    glConfig!().maxActiveTextures > 1
}

/*
** R_GetModeInfo
*/
pub(crate) const r_vidModes: [vidmode_t; 12] = [
    vidmode_t { description: cs!("Mode  0: 320x240"), width: 320, height: 240, pixelAspect: 1.0 },
    vidmode_t { description: cs!("Mode  1: 400x300"), width: 400, height: 300, pixelAspect: 1.0 },
    vidmode_t { description: cs!("Mode  2: 512x384"), width: 512, height: 384, pixelAspect: 1.0 },
    vidmode_t { description: cs!("Mode  3: 640x480"), width: 640, height: 480, pixelAspect: 1.0 },
    vidmode_t { description: cs!("Mode  4: 800x600"), width: 800, height: 600, pixelAspect: 1.0 },
    vidmode_t { description: cs!("Mode  5: 960x720"), width: 960, height: 720, pixelAspect: 1.0 },
    vidmode_t { description: cs!("Mode  6: 1024x768"), width: 1024, height: 768, pixelAspect: 1.0 },
    vidmode_t { description: cs!("Mode  7: 1152x864"), width: 1152, height: 864, pixelAspect: 1.0 },
    vidmode_t { description: cs!("Mode  8: 1280x1024"), width: 1280, height: 1024, pixelAspect: 1.0 },
    vidmode_t { description: cs!("Mode  9: 1600x1200"), width: 1600, height: 1200, pixelAspect: 1.0 },
    vidmode_t { description: cs!("Mode 10: 2048x1536"), width: 2048, height: 1536, pixelAspect: 1.0 },
    vidmode_t { description: cs!("Mode 11: 856x480 (wide)"), width: 856, height: 480, pixelAspect: 1.0 },
];
const s_numVidModes: c_int = 12;

pub unsafe fn R_GetModeInfo(width: *mut c_int, height: *mut c_int, windowAspect: *mut f32, mode: c_int) -> qboolean {
    let vm: *const vidmode_t;

    if mode < -1 {
        return qfalse;
    }
    if mode >= s_numVidModes {
        return qfalse;
    }

    if mode == -1 {
        *width = r_customwidth.get().integer();
        *height = r_customheight.get().integer();
        *windowAspect = r_customaspect.get().value();
        return qtrue;
    }

    let modes = r_vidModes;
    vm = &modes[mode as usize];

    *width = (*vm).width;
    *height = (*vm).height;
    *windowAspect = (*vm).width as f32 / ((*vm).height as f32 * (*vm).pixelAspect);

    qtrue
}

/*
** R_ModeList_f
*/
unsafe fn R_ModeList_f() {
    let mut i: c_int;

    ri_printf!(PRINT_ALL, "\n");
    i = 0;
    while i < s_numVidModes {
        ri_printf!(PRINT_ALL, "%s\n", r_vidModes[i as usize].description);
        i += 1;
    }
    ri_printf!(PRINT_ALL, "\n");
}

/*
==============================================================================

                        SCREEN SHOTS

NOTE TTimo
some thoughts about the screenshots system:
screenshots get written in fs_homepath + fs_gamedir
vanilla q3 .. baseq3/screenshots/ *.tga
team arena .. missionpack/screenshots/ *.tga

two commands: "screenshot" and "screenshotJPEG"
we use statics to store a count and start writing the first screenshot/screenshot????.tga (.jpg) available
(with FS_FileExists / FS_FOpenFileWrite calls)
FIXME: the statics don't get a reinit between fs_game changes

==============================================================================
*/

/*
==================
RB_TakeScreenshot
==================
*/
pub(crate) unsafe fn RB_TakeScreenshot(
    r: &mut Renderer,
    x: c_int,
    y: c_int,
    width: c_int,
    height: c_int,
    fileName: *mut c_char,
) {
    let buffer: *mut byte;
    let mut i: c_int;
    let c: c_int;
    let mut temp: c_int;

    let mut buf: Vec<byte> = vec![0; (glConfig!().vidWidth * glConfig!().vidHeight * 3 + 18) as usize];
    buffer = buf.as_mut_ptr();

    *buffer.add(2) = 2; // uncompressed type
    *buffer.add(12) = (width & 255) as byte;
    *buffer.add(13) = (width >> 8) as byte;
    *buffer.add(14) = (height & 255) as byte;
    *buffer.add(15) = (height >> 8) as byte;
    *buffer.add(16) = 24; // pixel size

    read_pixels(x, y, width, height, GL_RGB, buffer.add(18));

    // swap rgb to bgr
    c = 18 + width * height * 3;
    i = 18;
    while i < c {
        temp = *buffer.offset(i as isize) as c_int;
        *buffer.offset(i as isize) = *buffer.offset((i + 2) as isize);
        *buffer.offset((i + 2) as isize) = temp as byte;
        i += 3;
    }

    // gamma correct
    if r.tr.overbrightBits > 0 {
        R_GammaCorrect(r, buffer.add(18), glConfig!().vidWidth * glConfig!().vidHeight * 3);
    }

    ri!(FS_WriteFile(CStr::from_ptr(fileName), std::slice::from_raw_parts(buffer as *const u8, c as usize)));
}

/*
==================
RB_TakeScreenshotJPEG
==================
*/
pub(crate) unsafe fn RB_TakeScreenshotJPEG(
    r: &mut Renderer,
    x: c_int,
    y: c_int,
    width: c_int,
    height: c_int,
    fileName: *mut c_char,
) {
    let buffer: *mut byte;

    let mut buf: Vec<byte> = vec![0; (glConfig!().vidWidth * glConfig!().vidHeight * 4) as usize];
    buffer = buf.as_mut_ptr();

    read_pixels(x, y, width, height, GL_RGBA, buffer);

    // gamma correct
    if r.tr.overbrightBits > 0 {
        R_GammaCorrect(r, buffer, glConfig!().vidWidth * glConfig!().vidHeight * 4);
    }

    ri!(FS_WriteFile(CStr::from_ptr(fileName), std::slice::from_raw_parts(buffer as *const u8, 1))); // create path
    SaveJPG(fileName, 95, glConfig!().vidWidth, glConfig!().vidHeight, buffer);
}

/*
==================
RB_TakeScreenshotCmd
==================
*/
pub(crate) unsafe fn RB_TakeScreenshotCmd(r: &mut Renderer, data: *const c_void) -> *const c_void {
    let cmd: *const screenshotCommand_t;

    cmd = data as *const screenshotCommand_t;

    if (*cmd).jpeg != 0 {
        RB_TakeScreenshotJPEG(r, (*cmd).x, (*cmd).y, (*cmd).width, (*cmd).height, (*cmd).fileName);
    } else {
        RB_TakeScreenshot(r, (*cmd).x, (*cmd).y, (*cmd).width, (*cmd).height, (*cmd).fileName);
    }

    cmd.add(1) as *const c_void
}

/*
==================
R_TakeScreenshot
==================
*/

pub(crate) unsafe fn R_TakeScreenshot(
    r: &mut Renderer,
    x: c_int,
    y: c_int,
    width: c_int,
    height: c_int,
    name: *mut c_char,
    jpeg: qboolean,
) {
    let fileName = addr_of_mut!(r.init.R_TakeScreenshot_fileName) as *mut c_char;
    let cmd: *mut screenshotCommand_t;

    cmd = R_GetCommandBuffer(r, size_of::<screenshotCommand_t>() as c_int) as *mut screenshotCommand_t;
    if cmd.is_null() {
        return;
    }
    (*cmd).commandId = RC_SCREENSHOT as c_int;

    (*cmd).x = x;
    (*cmd).y = y;
    (*cmd).width = width;
    (*cmd).height = height;
    Q_strncpyz(fileName, name, MAX_OSPATH);
    (*cmd).fileName = fileName;
    (*cmd).jpeg = jpeg;
}

/*
==================
R_ScreenshotFilename
==================
*/
pub(crate) unsafe fn R_ScreenshotFilename(mut lastNumber: c_int, fileName: *mut c_char) {
    let a: c_int;
    let b: c_int;
    let c: c_int;
    let d: c_int;

    if lastNumber < 0 || lastNumber > 9999 {
        com_sprintf!(fileName, MAX_OSPATH, cs!("screenshots/shot9999.tga"));
        return;
    }

    a = lastNumber / 1000;
    lastNumber -= a * 1000;
    b = lastNumber / 100;
    lastNumber -= b * 100;
    c = lastNumber / 10;
    lastNumber -= c * 10;
    d = lastNumber;

    com_sprintf!(fileName, MAX_OSPATH, cs!("screenshots/shot%i%i%i%i.tga"), a, b, c, d);
}

/*
==================
R_ScreenshotFilename
==================
*/
pub(crate) unsafe fn R_ScreenshotFilenameJPEG(mut lastNumber: c_int, fileName: *mut c_char) {
    let a: c_int;
    let b: c_int;
    let c: c_int;
    let d: c_int;

    if lastNumber < 0 || lastNumber > 9999 {
        com_sprintf!(fileName, MAX_OSPATH, cs!("screenshots/shot9999.jpg"));
        return;
    }

    a = lastNumber / 1000;
    lastNumber -= a * 1000;
    b = lastNumber / 100;
    lastNumber -= b * 100;
    c = lastNumber / 10;
    lastNumber -= c * 10;
    d = lastNumber;

    com_sprintf!(fileName, MAX_OSPATH, cs!("screenshots/shot%i%i%i%i.jpg"), a, b, c, d);
}

/*
====================
R_LevelShot

levelshots are specialized 128*128 thumbnails for
the menu system, sampled down from full screen distorted images
====================
*/
pub(crate) unsafe fn R_LevelShot(r: &mut Renderer) {
    let mut checkname: [c_char; MAX_OSPATH as usize] = [0; MAX_OSPATH as usize];
    let buffer: *mut byte;
    let source: *mut byte;
    let mut src: *mut byte;
    let mut dst: *mut byte;
    let mut x: c_int;
    let mut y: c_int;
    let mut red: c_int;
    let mut g: c_int;
    let mut b: c_int;
    let xScale: f32;
    let yScale: f32;
    let mut xx: c_int;
    let mut yy: c_int;

    sprintf(checkname.as_mut_ptr(), cs!("levelshots/%s.tga"), (*r.tr.world).baseName.as_ptr());

    let mut source_buf: Vec<byte> = vec![0; (glConfig!().vidWidth * glConfig!().vidHeight * 3) as usize];
    source = source_buf.as_mut_ptr();

    let mut buf: Vec<byte> = vec![0; 128 * 128 * 3 + 18];
    buffer = buf.as_mut_ptr();
    *buffer.add(2) = 2; // uncompressed type
    *buffer.add(12) = 128;
    *buffer.add(14) = 128;
    *buffer.add(16) = 24; // pixel size

    read_pixels(0, 0, glConfig!().vidWidth, glConfig!().vidHeight, GL_RGB, source);

    // resample from source
    xScale = glConfig!().vidWidth as f32 / 512.0f32;
    yScale = glConfig!().vidHeight as f32 / 384.0f32;
    y = 0;
    while y < 128 {
        x = 0;
        while x < 128 {
            b = 0;
            g = b;
            red = g;
            yy = 0;
            while yy < 3 {
                xx = 0;
                while xx < 4 {
                    src = source.offset(
                        (3 * (glConfig!().vidWidth * c_ftoi((y * 3 + yy) as f32 * yScale)
                            + c_ftoi((x * 4 + xx) as f32 * xScale))) as isize,
                    );
                    red += *src.add(0) as c_int;
                    g += *src.add(1) as c_int;
                    b += *src.add(2) as c_int;
                    xx += 1;
                }
                yy += 1;
            }
            dst = buffer.offset((18 + 3 * (y * 128 + x)) as isize);
            *dst.add(0) = (b / 12) as byte;
            *dst.add(1) = (g / 12) as byte;
            *dst.add(2) = (red / 12) as byte;
            x += 1;
        }
        y += 1;
    }

    // gamma correct
    if r.tr.overbrightBits > 0 {
        R_GammaCorrect(r, buffer.add(18), 128 * 128 * 3);
    }

    ri!(FS_WriteFile(CStr::from_ptr(checkname.as_ptr()), std::slice::from_raw_parts(buffer as *const u8, 128 * 128 * 3 + 18)));

    ri_printf!(PRINT_ALL, "Wrote %s\n", checkname.as_ptr());
}

/*
==================
R_ScreenShot_f

screenshot
screenshot [silent]
screenshot [levelshot]
screenshot [filename]

Doesn't print the pacifier message if there is a second arg
==================
*/

pub(crate) unsafe fn R_ScreenShot_f(r: &mut Renderer) {
    let mut checkname: [c_char; MAX_OSPATH as usize] = [0; MAX_OSPATH as usize];
    let lastNumber = addr_of_mut!(r.init.R_ScreenShot_f_lastNumber);
    let silent: qboolean;

    if strcmp(ri!(Cmd_Argv(1)), cs!("levelshot")) == 0 {
        R_LevelShot(r);
        return;
    }

    if strcmp(ri!(Cmd_Argv(1)), cs!("silent")) == 0 {
        silent = qtrue;
    } else {
        silent = qfalse;
    }

    if ri!(Cmd_Argc()) == 2 && silent == 0 {
        // explicit filename
        com_sprintf!(checkname.as_mut_ptr(), MAX_OSPATH, cs!("screenshots/%s.tga"), ri!(Cmd_Argv(1)));
    } else {
        // scan for a free filename

        // if we have saved a previous screenshot, don't scan
        // again, because recording demo avis can involve
        // thousands of shots
        if *lastNumber == -1 {
            *lastNumber = 0;
        }
        // scan for a free number
        while *lastNumber <= 9999 {
            R_ScreenshotFilename(*lastNumber, checkname.as_mut_ptr());

            if ri!(FS_FileExists(CStr::from_ptr(checkname.as_ptr()))) == 0 {
                break; // file doesn't exist
            }
            *lastNumber += 1;
        }

        if *lastNumber >= 9999 {
            ri_printf!(PRINT_ALL, "ScreenShot: Couldn't create a file\n");
            return;
        }

        *lastNumber += 1;
    }

    R_TakeScreenshot(r, 0, 0, glConfig!().vidWidth, glConfig!().vidHeight, checkname.as_mut_ptr(), qfalse);

    if silent == 0 {
        ri_printf!(PRINT_ALL, "Wrote %s\n", checkname.as_ptr());
    }
}

pub(crate) unsafe fn R_ScreenShotJPEG_f(r: &mut Renderer) {
    let mut checkname: [c_char; MAX_OSPATH as usize] = [0; MAX_OSPATH as usize];
    let lastNumber = addr_of_mut!(r.init.R_ScreenShotJPEG_f_lastNumber);
    let silent: qboolean;

    if strcmp(ri!(Cmd_Argv(1)), cs!("levelshot")) == 0 {
        R_LevelShot(r);
        return;
    }

    if strcmp(ri!(Cmd_Argv(1)), cs!("silent")) == 0 {
        silent = qtrue;
    } else {
        silent = qfalse;
    }

    if ri!(Cmd_Argc()) == 2 && silent == 0 {
        // explicit filename
        com_sprintf!(checkname.as_mut_ptr(), MAX_OSPATH, cs!("screenshots/%s.jpg"), ri!(Cmd_Argv(1)));
    } else {
        // scan for a free filename

        // if we have saved a previous screenshot, don't scan
        // again, because recording demo avis can involve
        // thousands of shots
        if *lastNumber == -1 {
            *lastNumber = 0;
        }
        // scan for a free number
        while *lastNumber <= 9999 {
            R_ScreenshotFilenameJPEG(*lastNumber, checkname.as_mut_ptr());

            if ri!(FS_FileExists(CStr::from_ptr(checkname.as_ptr()))) == 0 {
                break; // file doesn't exist
            }
            *lastNumber += 1;
        }

        if *lastNumber == 10000 {
            ri_printf!(PRINT_ALL, "ScreenShot: Couldn't create a file\n");
            return;
        }

        *lastNumber += 1;
    }

    R_TakeScreenshot(r, 0, 0, glConfig!().vidWidth, glConfig!().vidHeight, checkname.as_mut_ptr(), qtrue);

    if silent == 0 {
        ri_printf!(PRINT_ALL, "Wrote %s\n", checkname.as_ptr());
    }
}

//============================================================================

/*
** GL_SetDefaultState
*/
pub(crate) unsafe fn GL_SetDefaultState(r: &mut Renderer) {
    // (glClearDepth(1): depth always clears to 1)
    gl().cull_face = GL_FRONT;

    set_color(1.0, 1.0, 1.0, 1.0);

    // initialize downstream texture unit if we're running
    // in a multitexture environment
    if multitexture() {
        GL_SelectTexture(1);
        GL_TextureMode(r, r_textureMode.get().string_ptr());
        GL_TexEnv(GL_MODULATE as c_int);
        texture_2d(false);
        GL_SelectTexture(0);
    }

    texture_2d(true);
    GL_TextureMode(r, r_textureMode.get().string_ptr());
    GL_TexEnv(GL_MODULATE as c_int);

    gl().depth_func = GL_LEQUAL;

    //
    // make sure our GL state vector is set correctly
    //
    glState!().glStateBits = (GLS_DEPTHTEST_DISABLE | GLS_DEPTHMASK_TRUE) as c_ulong;

    let g = gl();
    g.polygon_line = false;
    g.depth_mask = true;
    g.depth_test = false;
    g.scissor_test = true;
    g.cull = false;
    g.blend = false;
}

/*
================
GfxInfo_f
================
*/
unsafe fn GfxInfo_f(r: &mut Renderer) {
    let sys_cpustring: *mut cvar_t = ri!(Cvar_Get(c"sys_cpustring", c"", 0));
    let enablestrings: [*const c_char; 2] = [cs!("disabled"), cs!("enabled")];
    let fsstrings: [*const c_char; 2] = [cs!("windowed"), cs!("fullscreen")];

    ri_printf!(PRINT_ALL, "\nGL_VENDOR: %s\n", glConfig!().vendor_string.as_ptr());
    ri_printf!(PRINT_ALL, "GL_RENDERER: %s\n", glConfig!().renderer_string.as_ptr());
    ri_printf!(PRINT_ALL, "GL_VERSION: %s\n", glConfig!().version_string.as_ptr());
    ri_printf!(PRINT_ALL, "GL_EXTENSIONS: %s\n", glConfig!().extensions_string.as_ptr());
    ri_printf!(PRINT_ALL, "GL_MAX_TEXTURE_SIZE: %d\n", glConfig!().maxTextureSize);
    ri_printf!(PRINT_ALL, "GL_MAX_ACTIVE_TEXTURES_ARB: %d\n", glConfig!().maxActiveTextures);
    ri_printf!(
        PRINT_ALL,
        "\nPIXELFORMAT: color(%d-bits) Z(%d-bit) stencil(%d-bits)\n",
        glConfig!().colorBits,
        glConfig!().depthBits,
        glConfig!().stencilBits
    );
    ri_printf!(
        PRINT_ALL,
        "MODE: %d, %d x %d %s hz:",
        r_mode.get().integer(),
        glConfig!().vidWidth,
        glConfig!().vidHeight,
        fsstrings[(r_fullscreen.get().integer() == 1) as usize]
    );
    if glConfig!().displayFrequency != 0 {
        ri_printf!(PRINT_ALL, "%d\n", glConfig!().displayFrequency);
    } else {
        ri_printf!(PRINT_ALL, "N/A\n");
    }
    ri_printf!(PRINT_ALL, "GAMMA: hardware w/ %d overbright bits\n", r.tr.overbrightBits);
    ri_printf!(PRINT_ALL, "CPU: %s\n", (*sys_cpustring).string);

    ri_printf!(PRINT_ALL, "texturemode: %s\n", r_textureMode.get().string_ptr());
    ri_printf!(PRINT_ALL, "picmip: %d\n", r_picmip.get().integer());
    ri_printf!(PRINT_ALL, "texture bits: %d\n", r_texturebits.get().integer());
    ri_printf!(PRINT_ALL, "multitexture: %s\n", enablestrings[multitexture() as usize]);
    ri_printf!(PRINT_ALL, "texenv add: %s\n", enablestrings[(glConfig!().textureEnvAddAvailable != 0) as usize]);
    ri_printf!(
        PRINT_ALL,
        "compressed textures: %s\n",
        enablestrings[(glConfig!().textureCompression != TC_NONE) as usize]
    );
    if r_vertexLight.get().integer() != 0 {
        ri_printf!(PRINT_ALL, "HACK: using vertex lightmap approximation\n");
    }
    if r_finish.get().integer() != 0 {
        ri_printf!(PRINT_ALL, "Forcing glFinish\n");
    }
}

/// `ri.Cvar_Get( name, value, flags )`
unsafe fn cvar_get(name: *const c_char, value: *const c_char, flags: i32) -> Option<CvarRef> {
    CvarRef::from_ptr(ri!(Cvar_Get(CStr::from_ptr(name), CStr::from_ptr(value), flags as c_int)))
}

/*
===============
R_Register
===============
*/
pub(crate) unsafe fn R_Register() {
    //
    // latched and archived variables
    //
    // the Vulkan backend (rust/q3vk) is the only driver; see sdl_glimp.c
    r_glDriver.set(cvar_get(cs!("r_glDriver"), cs!("vulkan"), CVAR_ARCHIVE | CVAR_LATCH));
    r_allowExtensions.set(cvar_get(cs!("r_allowExtensions"), cs!("1"), CVAR_ARCHIVE | CVAR_LATCH));
    r_ext_compressed_textures.set(cvar_get(cs!("r_ext_compressed_textures"), cs!("0"), CVAR_ARCHIVE | CVAR_LATCH));
    // the cvars registered and never read below are the ones the UI or the
    // paks' configs set: the pixel format is fixed and gamma is q3vk's
    cvar_get(cs!("r_ext_gamma_control"), cs!("1"), CVAR_ARCHIVE | CVAR_LATCH);
    r_ext_multitexture.set(cvar_get(cs!("r_ext_multitexture"), cs!("1"), CVAR_ARCHIVE | CVAR_LATCH));
    // __linux__: broken on linux
    r_ext_texture_env_add.set(cvar_get(cs!("r_ext_texture_env_add"), cs!("0"), CVAR_ARCHIVE | CVAR_LATCH));

    r_picmip.set(cvar_get(cs!("r_picmip"), cs!("1"), CVAR_ARCHIVE | CVAR_LATCH));
    r_roundImagesDown.set(cvar_get(cs!("r_roundImagesDown"), cs!("1"), CVAR_ARCHIVE | CVAR_LATCH));
    r_colorMipLevels.set(cvar_get(cs!("r_colorMipLevels"), cs!("0"), CVAR_LATCH));
    AssertCvarRange(r_picmip.get(), 0.0, 16.0, qtrue);
    r_detailTextures.set(cvar_get(cs!("r_detailtextures"), cs!("1"), CVAR_ARCHIVE | CVAR_LATCH));
    r_texturebits.set(cvar_get(cs!("r_texturebits"), cs!("0"), CVAR_ARCHIVE | CVAR_LATCH));
    cvar_get(cs!("r_colorbits"), cs!("0"), CVAR_ARCHIVE | CVAR_LATCH);
    // no stereo (glConfig.stereoEnabled): registered for the configs that set it, unused
    cvar_get(cs!("r_stereo"), cs!("0"), CVAR_ARCHIVE | CVAR_LATCH);
    // __linux__
    cvar_get(cs!("r_stencilbits"), cs!("0"), CVAR_ARCHIVE | CVAR_LATCH);
    cvar_get(cs!("r_depthbits"), cs!("0"), CVAR_ARCHIVE | CVAR_LATCH);
    r_overBrightBits.set(cvar_get(cs!("r_overBrightBits"), cs!("1"), CVAR_ARCHIVE | CVAR_LATCH));
    cvar_get(cs!("r_ignorehwgamma"), cs!("0"), CVAR_ARCHIVE | CVAR_LATCH);
    r_mode.set(cvar_get(cs!("r_mode"), cs!("3"), CVAR_ARCHIVE | CVAR_LATCH));
    r_fullscreen.set(cvar_get(cs!("r_fullscreen"), cs!("1"), CVAR_ARCHIVE | CVAR_LATCH));
    r_customwidth.set(cvar_get(cs!("r_customwidth"), cs!("1600"), CVAR_ARCHIVE | CVAR_LATCH));
    r_customheight.set(cvar_get(cs!("r_customheight"), cs!("1024"), CVAR_ARCHIVE | CVAR_LATCH));
    r_customaspect.set(cvar_get(cs!("r_customaspect"), cs!("1"), CVAR_ARCHIVE | CVAR_LATCH));
    r_simpleMipMaps.set(cvar_get(cs!("r_simpleMipMaps"), cs!("1"), CVAR_ARCHIVE | CVAR_LATCH));
    r_vertexLight.set(cvar_get(cs!("r_vertexLight"), cs!("0"), CVAR_ARCHIVE | CVAR_LATCH));
    r_uiFullScreen.set(cvar_get(cs!("r_uifullscreen"), cs!("0"), 0));
    r_subdivisions.set(cvar_get(cs!("r_subdivisions"), cs!("4"), CVAR_ARCHIVE | CVAR_LATCH));
    // no render thread: registered for the configs that set it, unused
    cvar_get(cs!("r_smp"), cs!("0"), CVAR_ARCHIVE | CVAR_LATCH);
    r_ignoreFastPath.set(cvar_get(cs!("r_ignoreFastPath"), cs!("1"), CVAR_ARCHIVE | CVAR_LATCH));

    //
    // temporary latched variables that can only change over a restart
    //
    r_fullbright.set(cvar_get(cs!("r_fullbright"), cs!("0"), CVAR_LATCH | CVAR_CHEAT));
    r_mapOverBrightBits.set(cvar_get(cs!("r_mapOverBrightBits"), cs!("2"), CVAR_LATCH));
    r_intensity.set(cvar_get(cs!("r_intensity"), cs!("1"), CVAR_LATCH));
    r_singleShader.set(cvar_get(cs!("r_singleShader"), cs!("0"), CVAR_CHEAT | CVAR_LATCH));

    //
    // archived variables that can change at any time
    //
    r_lodCurveError.set(cvar_get(cs!("r_lodCurveError"), cs!("250"), CVAR_ARCHIVE | CVAR_CHEAT));
    r_lodbias.set(cvar_get(cs!("r_lodbias"), cs!("0"), CVAR_ARCHIVE));
    r_znear.set(cvar_get(cs!("r_znear"), cs!("4"), CVAR_CHEAT));
    AssertCvarRange(r_znear.get(), 0.001f32, 200.0, qtrue);
    cvar_get(cs!("r_ignoreGLErrors"), cs!("1"), CVAR_ARCHIVE);
    r_fastsky.set(cvar_get(cs!("r_fastsky"), cs!("0"), CVAR_ARCHIVE));
    cvar_get(cs!("r_inGameVideo"), cs!("1"), CVAR_ARCHIVE);
    r_dynamiclight.set(cvar_get(cs!("r_dynamiclight"), cs!("1"), CVAR_ARCHIVE));
    cvar_get(cs!("r_dlightBacks"), cs!("1"), CVAR_ARCHIVE);
    r_finish.set(cvar_get(cs!("r_finish"), cs!("0"), CVAR_ARCHIVE));
    r_textureMode.set(cvar_get(cs!("r_textureMode"), cs!("GL_LINEAR_MIPMAP_NEAREST"), CVAR_ARCHIVE));
    r_swapInterval.set(cvar_get(cs!("r_swapInterval"), cs!("0"), CVAR_ARCHIVE));
    // not __MACOS__
    r_gamma.set(cvar_get(cs!("r_gamma"), cs!("1"), CVAR_ARCHIVE));
    r_facePlaneCull.set(cvar_get(cs!("r_facePlaneCull"), cs!("1"), CVAR_ARCHIVE));

    r_railWidth.set(cvar_get(cs!("r_railWidth"), cs!("16"), CVAR_ARCHIVE));
    r_railCoreWidth.set(cvar_get(cs!("r_railCoreWidth"), cs!("6"), CVAR_ARCHIVE));
    r_railSegmentLength.set(cvar_get(cs!("r_railSegmentLength"), cs!("32"), CVAR_ARCHIVE));

    r_ambientScale.set(cvar_get(cs!("r_ambientScale"), cs!("0.6"), CVAR_CHEAT));
    r_directedScale.set(cvar_get(cs!("r_directedScale"), cs!("1"), CVAR_CHEAT));

    //
    // temporary variables that can change at any time
    //
    r_showImages.set(cvar_get(cs!("r_showImages"), cs!("0"), CVAR_TEMP));

    r_debugLight.set(cvar_get(cs!("r_debuglight"), cs!("0"), CVAR_TEMP));
    r_debugSort.set(cvar_get(cs!("r_debugSort"), cs!("0"), CVAR_CHEAT));
    r_printShaders.set(cvar_get(cs!("r_printShaders"), cs!("0"), 0));

    r_nocurves.set(cvar_get(cs!("r_nocurves"), cs!("0"), CVAR_CHEAT));
    r_drawworld.set(cvar_get(cs!("r_drawworld"), cs!("1"), CVAR_CHEAT));
    r_lightmap.set(cvar_get(cs!("r_lightmap"), cs!("0"), 0));
    r_portalOnly.set(cvar_get(cs!("r_portalOnly"), cs!("0"), CVAR_CHEAT));

    r_skipBackEnd.set(cvar_get(cs!("r_skipBackEnd"), cs!("0"), CVAR_CHEAT));

    r_measureOverdraw.set(cvar_get(cs!("r_measureOverdraw"), cs!("0"), CVAR_CHEAT));
    r_lodscale.set(cvar_get(cs!("r_lodscale"), cs!("5"), CVAR_CHEAT));
    r_norefresh.set(cvar_get(cs!("r_norefresh"), cs!("0"), CVAR_CHEAT));
    r_drawentities.set(cvar_get(cs!("r_drawentities"), cs!("1"), CVAR_CHEAT));
    r_nocull.set(cvar_get(cs!("r_nocull"), cs!("0"), CVAR_CHEAT));
    r_novis.set(cvar_get(cs!("r_novis"), cs!("0"), CVAR_CHEAT));
    r_showcluster.set(cvar_get(cs!("r_showcluster"), cs!("0"), CVAR_CHEAT));
    r_speeds.set(cvar_get(cs!("r_speeds"), cs!("0"), CVAR_CHEAT));
    r_debugSurface.set(cvar_get(cs!("r_debugSurface"), cs!("0"), CVAR_CHEAT));
    r_nobind.set(cvar_get(cs!("r_nobind"), cs!("0"), CVAR_CHEAT));
    r_showtris.set(cvar_get(cs!("r_showtris"), cs!("0"), CVAR_CHEAT));
    r_showsky.set(cvar_get(cs!("r_showsky"), cs!("0"), CVAR_CHEAT));
    r_shownormals.set(cvar_get(cs!("r_shownormals"), cs!("0"), CVAR_CHEAT));
    r_clear.set(cvar_get(cs!("r_clear"), cs!("0"), CVAR_CHEAT));
    r_offsetFactor.set(cvar_get(cs!("r_offsetfactor"), cs!("-1"), CVAR_CHEAT));
    r_offsetUnits.set(cvar_get(cs!("r_offsetunits"), cs!("-2"), CVAR_CHEAT));
    r_lockpvs.set(cvar_get(cs!("r_lockpvs"), cs!("0"), CVAR_CHEAT));
    r_noportals.set(cvar_get(cs!("r_noportals"), cs!("0"), CVAR_CHEAT));
    r_shadows.set(cvar_get(cs!("cg_shadows"), cs!("1"), 0));

    r_maxpolys.set(cvar_get(cs!("r_maxpolys"), va!(cs!("%d") as *mut c_char, MAX_POLYS), 0));
    r_maxpolyverts.set(cvar_get(cs!("r_maxpolyverts"), va!(cs!("%d") as *mut c_char, MAX_POLYVERTS), 0));

    // make sure all the commands added here are also
    // removed in R_Shutdown
    ri!(Cmd_AddCommand(c"imagelist", entry!(R_ImageList_f, ())));
    ri!(Cmd_AddCommand(c"shaderlist", entry!(R_ShaderList_f, ())));
    ri!(Cmd_AddCommand(c"skinlist", entry!(R_SkinList_f, ())));
    ri!(Cmd_AddCommand(c"modellist", entry!(R_Modellist_f, ())));
    ri!(Cmd_AddCommand(c"modelist", Some(R_ModeList_f)));
    ri!(Cmd_AddCommand(c"screenshot", entry!(R_ScreenShot_f, ())));
    ri!(Cmd_AddCommand(c"screenshotJPEG", entry!(R_ScreenShotJPEG_f, ())));
    ri!(Cmd_AddCommand(c"gfxinfo", entry!(GfxInfo_f, ())));
}

/*
===============
R_Init
===============
*/
pub(crate) unsafe fn R_Init(r: &mut Renderer) {
    let mut i: c_int;
    let ptr: *mut byte;

    ri_printf!(PRINT_ALL, "----- R_Init -----\n");

    // clear all our internal state
    memzero(addr_of_mut!(r.tr));
    memzero(addr_of_mut!(r.backEnd));
    memzero(addr_of_mut!(r.tess));

    //	Swap_Init();

    if (addr_of!(r.tess.xyz) as usize) & 15 != 0 {
        com_printf!(cs!("WARNING: tess.xyz not 16 byte aligned\n"));
    }
    std::ptr::write_bytes(addr_of_mut!(r.tess.constantColor255), 255, 1);

    //
    // init function tables
    //
    i = 0;
    while i < FUNCTABLE_SIZE {
        let iu = i as usize;
        // DEG2RAD( a ) is ( ( (a) * M_PI ) / 180.0F ): double
        r.tr.sinTable[iu] =
            (((i as f32 * 360.0f32 / ((FUNCTABLE_SIZE - 1) as f32)) as f64 * M_PI) / 180.0f32 as f64).sin() as f32;
        r.tr.squareTable[iu] = if i < FUNCTABLE_SIZE / 2 { 1.0f32 } else { -1.0f32 };
        r.tr.sawToothTable[iu] = i as f32 / FUNCTABLE_SIZE as f32;
        r.tr.inverseSawToothTable[iu] = 1.0f32 - r.tr.sawToothTable[iu];

        if i < FUNCTABLE_SIZE / 2 {
            if i < FUNCTABLE_SIZE / 4 {
                r.tr.triangleTable[iu] = i as f32 / (FUNCTABLE_SIZE / 4) as f32;
            } else {
                r.tr.triangleTable[iu] = 1.0f32 - r.tr.triangleTable[iu - (FUNCTABLE_SIZE / 4) as usize];
            }
        } else {
            r.tr.triangleTable[iu] = -r.tr.triangleTable[iu - (FUNCTABLE_SIZE / 2) as usize];
        }
        i += 1;
    }

    R_InitFogTable(r);

    R_NoiseInit(r);

    R_Register();

    r.init.max_polys = r_maxpolys.get().integer();
    if r.init.max_polys < MAX_POLYS {
        r.init.max_polys = MAX_POLYS;
    }

    r.init.max_polyverts = r_maxpolyverts.get().integer();
    if r.init.max_polyverts < MAX_POLYVERTS {
        r.init.max_polyverts = MAX_POLYVERTS;
    }

    // size_t arithmetic, then the conversion to Hunk_Alloc's int
    let size = size_of::<backEndData_t>()
        .wrapping_add(size_of::<srfPoly_t>().wrapping_mul(r.init.max_polys as usize))
        .wrapping_add(size_of::<polyVert_t>().wrapping_mul(r.init.max_polyverts as usize)) as c_int;
    ptr = ri!(Hunk_Alloc(size, h_low)) as *mut byte;
    r.backEndData = ptr as *mut backEndData_t;
    (*r.backEndData).polys = ptr.add(size_of::<backEndData_t>()) as *mut srfPoly_t;
    (*r.backEndData).polyVerts =
        ptr.add(size_of::<backEndData_t>()).add(size_of::<srfPoly_t>().wrapping_mul(r.init.max_polys as usize))
            as *mut polyVert_t;
    R_ToggleSmpFrame(r);

    InitOpenGL(r);

    R_InitImages(r);

    R_InitShaders(r);

    R_InitSkins(r);

    R_ModelInit(r);

    R_InitFreeType(r);

    ri_printf!(PRINT_ALL, "----- finished R_Init -----\n");
}

/*
===============
RE_Shutdown
===============
*/
pub(crate) unsafe fn RE_Shutdown(r: &mut Renderer, destroyWindow: qboolean) {
    ri_printf!(PRINT_ALL, "RE_Shutdown( %i )\n", destroyWindow);

    ri!(Cmd_RemoveCommand(c"modellist"));
    ri!(Cmd_RemoveCommand(c"screenshotJPEG"));
    ri!(Cmd_RemoveCommand(c"screenshot"));
    ri!(Cmd_RemoveCommand(c"imagelist"));
    ri!(Cmd_RemoveCommand(c"shaderlist"));
    ri!(Cmd_RemoveCommand(c"skinlist"));
    ri!(Cmd_RemoveCommand(c"gfxinfo"));
    ri!(Cmd_RemoveCommand(c"modelist"));
    ri!(Cmd_RemoveCommand(c"shaderstate"));

    if r.tr.registered != 0 {
        R_SyncRenderThread(r);
        R_DeleteTextures(r);
    }

    R_DoneFreeType(r);

    // shut down platform specific OpenGL stuff
    if destroyWindow != 0 {
        GLimp_Shutdown();
        // a new window starts with GL's defaults (GLimp_Shutdown cleared
        // this in the C)
        glState!() = glstate_t::new();
    }

    r.tr.registered = qfalse;
}

/*
=============
RE_EndRegistration

Touch all images to make sure they are resident
=============
*/
pub(crate) unsafe fn RE_EndRegistration(r: &mut Renderer) {
    R_SyncRenderThread(r);
    // (only if !Sys_LowPhysicalMemory(), which is always false on Linux)
    RB_ShowImages(r);
}

/*
@@@@@@@@@@@@@@@@@@@@@
GetRefAPI

@@@@@@@@@@@@@@@@@@@@@
*/
/// The table GetRefAPI returns: the RE_ functions are Renderer Entry
/// points, each through [`entry!`].
/// The renderer as the client sees it (GetRefAPI's refexport_t)
struct Re;

impl RefExport for Re {
    fn Shutdown(&self, destroyWindow: qboolean) {
        // SAFETY: the renderer state is only touched from the main thread
        unsafe { RE_Shutdown(R.get(), destroyWindow) }
    }
    fn BeginRegistration(&self, glconfigOut: &mut glconfig_t) {
        // SAFETY: the reference is a valid out pointer
        unsafe { RE_BeginRegistration(R.get(), glconfigOut) }
    }
    fn RegisterModel(&self, name: &CStr) -> qhandle_t {
        // SAFETY: name is a valid NUL-terminated string
        unsafe { RE_RegisterModel(R.get(), name.as_ptr()) }
    }
    fn RegisterSkin(&self, name: &CStr) -> qhandle_t {
        // SAFETY: name is a valid NUL-terminated string
        unsafe { RE_RegisterSkin(R.get(), name.as_ptr()) }
    }
    fn RegisterShader(&self, name: &CStr) -> qhandle_t {
        // SAFETY: name is a valid NUL-terminated string
        unsafe { RE_RegisterShader(R.get(), name.as_ptr()) }
    }
    fn RegisterShaderNoMip(&self, name: &CStr) -> qhandle_t {
        // SAFETY: name is a valid NUL-terminated string
        unsafe { RE_RegisterShaderNoMip(R.get(), name.as_ptr()) }
    }
    fn LoadWorld(&self, name: &CStr) {
        // SAFETY: name is a valid NUL-terminated string
        unsafe { RE_LoadWorldMap(R.get(), name.as_ptr()) }
    }
    fn EndRegistration(&self) {
        // SAFETY: the renderer state is only touched from the main thread
        unsafe { RE_EndRegistration(R.get()) }
    }
    fn BeginFrame(&self, stereoFrame: stereoFrame_t) {
        // SAFETY: the renderer state is only touched from the main thread
        unsafe { RE_BeginFrame(R.get(), stereoFrame) }
    }
    fn EndFrame(&self, frontEndMsec: Option<&mut c_int>, backEndMsec: Option<&mut c_int>) {
        let f = frontEndMsec.map_or(null_mut(), |r| r as *mut c_int);
        let b = backEndMsec.map_or(null_mut(), |r| r as *mut c_int);
        // SAFETY: both are null or valid out pointers
        unsafe { RE_EndFrame(R.get(), f, b) }
    }
    fn MarkFragments(
        &self,
        points: &[vec3_t],
        projection: &vec3_t,
        pointBuffer: &mut [vec3_t],
        fragmentBuffer: &mut [markFragment_t],
    ) -> c_int {
        // SAFETY: the slices give the pointers and the counts together
        unsafe {
            R_MarkFragments(
                R.get(),
                points.len() as c_int,
                points.as_ptr(),
                projection.as_ptr(),
                pointBuffer.len() as c_int,
                pointBuffer.as_mut_ptr() as *mut vec_t,
                fragmentBuffer.len() as c_int,
                fragmentBuffer.as_mut_ptr(),
            )
        }
    }
    fn LerpTag(
        &self,
        tag: &mut orientation_t,
        handle: qhandle_t,
        startFrame: c_int,
        endFrame: c_int,
        frac: f32,
        tagName: &CStr,
    ) -> c_int {
        // SAFETY: tag is a valid out pointer, tagName a NUL-terminated string
        unsafe { R_LerpTag(R.get(), tag, handle, startFrame, endFrame, frac, tagName.as_ptr()) }
    }
    fn ModelBounds(&self, handle: qhandle_t, mins: &mut vec3_t, maxs: &mut vec3_t) {
        // SAFETY: both are valid out vectors
        unsafe { R_ModelBounds(R.get(), handle, mins.as_mut_ptr(), maxs.as_mut_ptr()) }
    }
    fn ClearScene(&self) {
        // SAFETY: the renderer state is only touched from the main thread
        unsafe { RE_ClearScene(R.get()) }
    }
    fn AddRefEntityToScene(&self, ent: &refEntity_t) {
        // SAFETY: ent is a valid reference
        unsafe { RE_AddRefEntityToScene(R.get(), ent) }
    }
    fn AddPolyToScene(&self, hShader: qhandle_t, verts: &[polyVert_t], numPolys: c_int) {
        // SAFETY: the slice gives the pointer and the vertex count together
        unsafe { RE_AddPolyToScene(R.get(), hShader, verts.len() as c_int, verts.as_ptr(), numPolys) }
    }
    fn LightForPoint(
        &self,
        point: &mut vec3_t,
        ambientLight: &mut vec3_t,
        directedLight: &mut vec3_t,
        lightDir: &mut vec3_t,
    ) -> c_int {
        // SAFETY: all four are valid vectors
        unsafe {
            R_LightForPoint(
                R.get(),
                point.as_mut_ptr(),
                ambientLight.as_mut_ptr(),
                directedLight.as_mut_ptr(),
                lightDir.as_mut_ptr(),
            )
        }
    }
    fn AddLightToScene(&self, org: &vec3_t, intensity: f32, red: f32, g: f32, b: f32) {
        // SAFETY: org is a valid vector
        unsafe { RE_AddLightToScene(R.get(), org.as_ptr(), intensity, red, g, b) }
    }
    fn AddAdditiveLightToScene(&self, org: &vec3_t, intensity: f32, red: f32, g: f32, b: f32) {
        // SAFETY: org is a valid vector
        unsafe { RE_AddAdditiveLightToScene(R.get(), org.as_ptr(), intensity, red, g, b) }
    }
    fn RenderScene(&self, fd: &refdef_t) {
        // SAFETY: fd is a valid reference
        unsafe { RE_RenderScene(R.get(), fd) }
    }
    fn SetColor(&self, rgba: Option<&vec4_t>) {
        // SAFETY: rgba is null or a valid vec4
        unsafe { RE_SetColor(R.get(), rgba.map_or(null(), |c| c.as_ptr())) }
    }
    fn DrawStretchPic(&self, x: f32, y: f32, w: f32, h: f32, s1: f32, t1: f32, s2: f32, t2: f32, hShader: qhandle_t) {
        // SAFETY: the renderer state is only touched from the main thread
        unsafe { RE_StretchPic(R.get(), x, y, w, h, s1, t1, s2, t2, hShader) }
    }
    fn DrawStretchRaw(
        &self,
        x: c_int,
        y: c_int,
        w: c_int,
        h: c_int,
        cols: c_int,
        rows: c_int,
        data: &[byte],
        client: c_int,
        dirty: qboolean,
    ) {
        // SAFETY: data is the frame's pixels
        unsafe { RE_StretchRaw(R.get(), x, y, w, h, cols, rows, data.as_ptr(), client, dirty) }
    }
    fn RegisterFont(&self, fontName: &CStr, pointSize: c_int, font: &mut fontInfo_t) {
        // SAFETY: fontName is a NUL-terminated string, font a valid out pointer
        unsafe { RE_RegisterFont(R.get(), fontName.as_ptr(), pointSize, font) }
    }
    fn RemapShader(&self, shaderName: &CStr, newShaderName: &CStr, timeOffset: Option<&CStr>) {
        // SAFETY: NUL-terminated strings, the last may be null
        unsafe {
            R_RemapShader(R.get(), shaderName.as_ptr(), newShaderName.as_ptr(), timeOffset.map_or(null(), |t| t.as_ptr()))
        }
    }
    fn GetEntityToken(&self, buffer: &mut [c_char]) -> qboolean {
        // SAFETY: the slice gives the pointer and the size together
        unsafe { R_GetEntityToken(R.get(), buffer.as_mut_ptr(), buffer.len() as c_int) }
    }
    fn inPVS(&self, p1: &vec3_t, p2: &vec3_t) -> qboolean {
        // SAFETY: both are valid vectors
        unsafe { R_inPVS(R.get(), p1.as_ptr(), p2.as_ptr()) }
    }
    fn UploadCinematic(
        &self,
        w: c_int,
        h: c_int,
        cols: c_int,
        rows: c_int,
        data: &[byte],
        client: c_int,
        dirty: qboolean,
    ) {
        // SAFETY: shared: see RE_UploadCinematic; data is the frame's pixels
        unsafe { RE_UploadCinematic(&*R.as_ptr(), w, h, cols, rows, data.as_ptr(), client, dirty) }
    }
}

pub unsafe fn GetRefAPI(apiVersion: c_int, rimp: &'static &'static dyn RefImport) -> Option<&'static dyn RefExport> {
    crate::tr_main::set_ri(rimp);

    if apiVersion != REF_API_VERSION {
        ri_printf!(PRINT_ALL, "Mismatched REF_API_VERSION: expected %i, got %i\n", REF_API_VERSION, apiVersion);
        return None;
    }

    Some(&Re)
}

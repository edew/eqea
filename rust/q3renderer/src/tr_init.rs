//! tr_init.c: functions that are not called every frame: the renderer's
//! globals (glConfig, glState, the r_* cvars, max_polys/max_polyverts),
//! cvar registration, R_Init, screenshots and levelshots, the default GL
//! state, gfxinfo, RE_Shutdown and GetRefAPI.
//!
//! The extension pointers tr_init.c defines (qglActiveTextureARB & co.) are
//! `Gl::multitexture` and `Gl::compiled_vertex_arrays` here.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
//!
//! Found in the C: nothing undefined on the paths the engine takes.
//! (R_LevelShot dereferences tr.world, so `screenshot levelshot` with no
//! map loaded is a NULL dereference in both.)

use crate::shared::*;
use crate::tr_main::{Renderer, R};

/// An entry point: an `extern "C"` function for the engine's tables
/// (refexport_t, Cmd_AddCommand) that takes the renderer once and calls
/// `f(r, args)`.
macro_rules! entry {
    ($f:path, ($($a:ident: $t:ty),*) $(-> $ret:ty)?) => {{
        unsafe extern "C" fn e($($a: $t),*) $(-> $ret)? {
            $f($crate::tr_main::R.get(), $($a),*)
        }
        Some(e)
    }};
}

use crate::tr_backend::{GL_SelectTexture, GL_TexEnv, RB_ShowImages, RE_StretchRaw, RE_UploadCinematic};
use crate::tr_bsp::{RE_LoadWorldMap, RE_SetWorldVisData, R_GetEntityToken};
use crate::tr_cmds::{
    RE_BeginFrame, RE_EndFrame, RE_SetColor, RE_StretchPic, R_GetCommandBuffer, R_SyncRenderThread,
};
use crate::tr_font::{RE_RegisterFont, R_DoneFreeType, R_InitFreeType};
use crate::tr_image::{
    GL_TextureMode, RE_RegisterSkin, R_DeleteTextures, R_GammaCorrect, R_ImageList_f,
    R_InitFogTable, R_InitImages, R_InitSkins, R_SkinList_f, SaveJPG,
};
use crate::tr_light::R_LightForPoint;
use crate::tr_main::{ri};
use crate::tr_marks::R_MarkFragments;
use crate::tr_model::{
    RE_BeginRegistration, RE_RegisterModel, R_LerpTag, R_ModelBounds, R_ModelInit, R_Modellist_f,
};
use crate::tr_noise::R_NoiseInit;
use crate::tr_scene::{
    RE_AddAdditiveLightToScene, RE_AddLightToScene, RE_AddPolyToScene, RE_AddRefEntityToScene,
    RE_ClearScene, RE_RenderScene, R_ToggleSmpFrame,
};

use crate::tr_shader::{
    RE_RegisterShader, RE_RegisterShaderNoMip, R_InitShaders, R_RemapShader, R_ShaderList_f,
};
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

#[no_mangle]
pub static mut glConfig: glconfig_t = unsafe { zeroed() };
#[no_mangle]
pub static mut glState: glstate_t = unsafe { zeroed() };

pub(crate) static r_flareSize: CvarCell = CvarCell::new();
pub(crate) static r_flareFade: CvarCell = CvarCell::new();
pub(crate) static r_railWidth: CvarCell = CvarCell::new();
pub(crate) static r_railCoreWidth: CvarCell = CvarCell::new();
pub(crate) static r_railSegmentLength: CvarCell = CvarCell::new();
pub(crate) static r_ignoreFastPath: CvarCell = CvarCell::new();
pub(crate) static r_verbose: CvarCell = CvarCell::new();
pub(crate) static r_ignore: CvarCell = CvarCell::new();
pub(crate) static r_displayRefresh: CvarCell = CvarCell::new();
pub(crate) static r_detailTextures: CvarCell = CvarCell::new();
pub(crate) static r_znear: CvarCell = CvarCell::new();
pub(crate) static r_skipBackEnd: CvarCell = CvarCell::new();
pub(crate) static r_ignorehwgamma: CvarCell = CvarCell::new();
pub(crate) static r_measureOverdraw: CvarCell = CvarCell::new();
pub(crate) static r_inGameVideo: CvarCell = CvarCell::new();
pub(crate) static r_fastsky: CvarCell = CvarCell::new();
pub(crate) static r_drawSun: CvarCell = CvarCell::new();
pub(crate) static r_dynamiclight: CvarCell = CvarCell::new();
pub(crate) static r_dlightBacks: CvarCell = CvarCell::new();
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
#[no_mangle]
pub static r_allowExtensions: CvarCell = CvarCell::new();
#[no_mangle]
pub static r_ext_compressed_textures: CvarCell = CvarCell::new();
pub(crate) static r_ext_gamma_control: CvarCell = CvarCell::new();
#[no_mangle]
pub static r_ext_multitexture: CvarCell = CvarCell::new();
#[no_mangle]
pub static r_ext_compiled_vertex_array: CvarCell = CvarCell::new();
#[no_mangle]
pub static r_ext_texture_env_add: CvarCell = CvarCell::new();
pub(crate) static r_ignoreGLErrors: CvarCell = CvarCell::new();
#[no_mangle]
pub static r_logFile: CvarCell = CvarCell::new();
pub(crate) static r_stencilbits: CvarCell = CvarCell::new();
pub(crate) static r_depthbits: CvarCell = CvarCell::new();
pub(crate) static r_colorbits: CvarCell = CvarCell::new();
pub(crate) static r_stereo: CvarCell = CvarCell::new();
pub(crate) static r_primitives: CvarCell = CvarCell::new();
pub(crate) static r_texturebits: CvarCell = CvarCell::new();
pub(crate) static r_drawBuffer: CvarCell = CvarCell::new();
#[no_mangle]
pub static r_glDriver: CvarCell = CvarCell::new();
pub(crate) static r_lightmap: CvarCell = CvarCell::new();
pub(crate) static r_vertexLight: CvarCell = CvarCell::new();
pub(crate) static r_uiFullScreen: CvarCell = CvarCell::new();
pub(crate) static r_shadows: CvarCell = CvarCell::new();
pub(crate) static r_flares: CvarCell = CvarCell::new();
#[no_mangle]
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
#[no_mangle]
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
#[no_mangle]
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
pub(crate) static r_saveFontData: CvarCell = CvarCell::new();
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
            ri!(Cvar_Set(cv.name().as_ptr(), va!(cs!("%d") as *mut c_char, cv.integer())));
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
        ri!(Cvar_Set(cv.name().as_ptr(), va!(cs!("%f") as *mut c_char, minVal as f64)));
    } else if cv.value() > maxVal {
        ri_printf!(
            PRINT_WARNING,
            "WARNING: cvar '%s' out of range (%f > %f)\n",
            cv.name().as_ptr(),
            cv.value() as f64,
            maxVal as f64
        );
        ri!(Cvar_Set(cv.name().as_ptr(), va!(cs!("%f") as *mut c_char, maxVal as f64)));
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
    //		- r_(color|depth|stencil)bits
    //		- r_ignorehwgamma
    //		- r_gamma
    //

    if glConfig.vidWidth == 0 {
        let mut temp: GLint = 0;

        GLimp_Init();

        strcpy(renderer_buffer.as_mut_ptr(), glConfig.renderer_string.as_ptr());
        Q_strlwr(renderer_buffer.as_mut_ptr());

        // OpenGL driver constants
        qgl().GetIntegerv(GL_MAX_TEXTURE_SIZE as GLenum, &mut temp);
        glConfig.maxTextureSize = temp;

        // stubbed or broken drivers may have reported 0...
        if glConfig.maxTextureSize <= 0 {
            glConfig.maxTextureSize = 0;
        }
    }

    // print info
    GfxInfo_f(r);

    // set default state
    GL_SetDefaultState(r);
}

/*
==================
GL_CheckErrors
==================
*/
pub(crate) unsafe fn GL_CheckErrors() {
    let err: c_int;
    let mut s: [c_char; 64] = [0; 64];

    err = qgl().GetError() as c_int;
    if err == GL_NO_ERROR as c_int {
        return;
    }
    if r_ignoreGLErrors.get().integer() != 0 {
        return;
    }
    match err as u32 {
        GL_INVALID_ENUM => {
            strcpy(s.as_mut_ptr(), cs!("GL_INVALID_ENUM"));
        }
        GL_INVALID_VALUE => {
            strcpy(s.as_mut_ptr(), cs!("GL_INVALID_VALUE"));
        }
        GL_INVALID_OPERATION => {
            strcpy(s.as_mut_ptr(), cs!("GL_INVALID_OPERATION"));
        }
        GL_STACK_OVERFLOW => {
            strcpy(s.as_mut_ptr(), cs!("GL_STACK_OVERFLOW"));
        }
        GL_STACK_UNDERFLOW => {
            strcpy(s.as_mut_ptr(), cs!("GL_STACK_UNDERFLOW"));
        }
        GL_OUT_OF_MEMORY => {
            strcpy(s.as_mut_ptr(), cs!("GL_OUT_OF_MEMORY"));
        }
        _ => {
            com_sprintf!(s.as_mut_ptr(), size_of::<[c_char; 64]>() as c_int, cs!("%i"), err);
        }
    }

    ri_error!(ERR_FATAL, "GL_CheckErrors: %s", s.as_ptr());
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

#[no_mangle]
pub unsafe extern "C" fn R_GetModeInfo(
    width: *mut c_int,
    height: *mut c_int,
    windowAspect: *mut f32,
    mode: c_int,
) -> qboolean {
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
unsafe extern "C" fn R_ModeList_f() {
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
pub(crate) unsafe fn RB_TakeScreenshot(r: &mut Renderer, x: c_int, y: c_int, width: c_int, height: c_int, fileName: *mut c_char) {
    let buffer: *mut byte;
    let mut i: c_int;
    let c: c_int;
    let mut temp: c_int;

    buffer = ri!(Hunk_AllocateTempMemory(
        glConfig.vidWidth.wrapping_mul(glConfig.vidHeight).wrapping_mul(3).wrapping_add(18)
    )) as *mut byte;

    std::ptr::write_bytes(buffer, 0, 18);
    *buffer.add(2) = 2; // uncompressed type
    *buffer.add(12) = (width & 255) as byte;
    *buffer.add(13) = (width >> 8) as byte;
    *buffer.add(14) = (height & 255) as byte;
    *buffer.add(15) = (height >> 8) as byte;
    *buffer.add(16) = 24; // pixel size

    qgl().ReadPixels(
        x,
        y,
        width,
        height,
        GL_RGB as GLenum,
        GL_UNSIGNED_BYTE as GLenum,
        buffer.add(18) as *mut c_void
    );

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
        R_GammaCorrect(r, buffer.add(18), glConfig.vidWidth * glConfig.vidHeight * 3);
    }

    ri!(FS_WriteFile(fileName, buffer as *const c_void, c));

    ri!(Hunk_FreeTempMemory(buffer as *mut c_void));
}

/*
==================
RB_TakeScreenshotJPEG
==================
*/
pub(crate) unsafe fn RB_TakeScreenshotJPEG(r: &mut Renderer, x: c_int, y: c_int, width: c_int, height: c_int, fileName: *mut c_char) {
    let buffer: *mut byte;

    buffer = ri!(Hunk_AllocateTempMemory(glConfig.vidWidth.wrapping_mul(glConfig.vidHeight).wrapping_mul(4)))
        as *mut byte;

    qgl().ReadPixels(
        x,
        y,
        width,
        height,
        GL_RGBA as GLenum,
        GL_UNSIGNED_BYTE as GLenum,
        buffer as *mut c_void
    );

    // gamma correct
    if r.tr.overbrightBits > 0 {
        R_GammaCorrect(r, buffer, glConfig.vidWidth * glConfig.vidHeight * 4);
    }

    ri!(FS_WriteFile(fileName, buffer as *const c_void, 1)); // create path
    SaveJPG(fileName, 95, glConfig.vidWidth, glConfig.vidHeight, buffer);

    ri!(Hunk_FreeTempMemory(buffer as *mut c_void));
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

    source = ri!(Hunk_AllocateTempMemory(glConfig.vidWidth.wrapping_mul(glConfig.vidHeight).wrapping_mul(3)))
        as *mut byte;

    buffer = ri!(Hunk_AllocateTempMemory(128 * 128 * 3 + 18)) as *mut byte;
    std::ptr::write_bytes(buffer, 0, 18);
    *buffer.add(2) = 2; // uncompressed type
    *buffer.add(12) = 128;
    *buffer.add(14) = 128;
    *buffer.add(16) = 24; // pixel size

    qgl().ReadPixels(
        0,
        0,
        glConfig.vidWidth,
        glConfig.vidHeight,
        GL_RGB as GLenum,
        GL_UNSIGNED_BYTE as GLenum,
        source as *mut c_void
    );

    // resample from source
    xScale = glConfig.vidWidth as f32 / 512.0f32;
    yScale = glConfig.vidHeight as f32 / 384.0f32;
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
                        (3 * (glConfig.vidWidth * c_ftoi((y * 3 + yy) as f32 * yScale)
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

    ri!(FS_WriteFile(checkname.as_ptr(), buffer as *const c_void, 128 * 128 * 3 + 18));

    ri!(Hunk_FreeTempMemory(buffer as *mut c_void));
    ri!(Hunk_FreeTempMemory(source as *mut c_void));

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

            if ri!(FS_FileExists(checkname.as_ptr())) == 0 {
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

    R_TakeScreenshot(r, 0, 0, glConfig.vidWidth, glConfig.vidHeight, checkname.as_mut_ptr(), qfalse);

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

            if ri!(FS_FileExists(checkname.as_ptr())) == 0 {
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

    R_TakeScreenshot(r, 0, 0, glConfig.vidWidth, glConfig.vidHeight, checkname.as_mut_ptr(), qtrue);

    if silent == 0 {
        ri_printf!(PRINT_ALL, "Wrote %s\n", checkname.as_ptr());
    }
}

//============================================================================

/*
** GL_SetDefaultState
*/
pub(crate) unsafe fn GL_SetDefaultState(r: &mut Renderer) {
    qgl().ClearDepth(1.0f32 as GLclampd);

    qgl().CullFace(GL_FRONT as GLenum);

    qgl().Color4f(1.0, 1.0, 1.0, 1.0);

    // initialize downstream texture unit if we're running
    // in a multitexture environment
    if qgl().multitexture() {
        GL_SelectTexture(1);
        GL_TextureMode(r, r_textureMode.get().string_ptr());
        GL_TexEnv(GL_MODULATE as c_int);
        qgl().Disable(GL_TEXTURE_2D as GLenum);
        GL_SelectTexture(0);
    }

    qgl().Enable(GL_TEXTURE_2D as GLenum);
    GL_TextureMode(r, r_textureMode.get().string_ptr());
    GL_TexEnv(GL_MODULATE as c_int);

    qgl().ShadeModel(GL_SMOOTH as GLenum);
    qgl().DepthFunc(GL_LEQUAL as GLenum);

    // the vertex array is always enabled, but the color and texture
    // arrays are enabled and disabled around the compiled vertex array call
    qgl().EnableClientState(GL_VERTEX_ARRAY as GLenum);

    //
    // make sure our GL state vector is set correctly
    //
    glState.glStateBits = (GLS_DEPTHTEST_DISABLE | GLS_DEPTHMASK_TRUE) as c_ulong;

    qgl().PolygonMode(GL_FRONT_AND_BACK as GLenum, GL_FILL as GLenum);
    qgl().DepthMask(GL_TRUE as GLboolean);
    qgl().Disable(GL_DEPTH_TEST as GLenum);
    qgl().Enable(GL_SCISSOR_TEST as GLenum);
    qgl().Disable(GL_CULL_FACE as GLenum);
    qgl().Disable(GL_BLEND as GLenum);
}

/*
================
GfxInfo_f
================
*/
unsafe fn GfxInfo_f(r: &mut Renderer) {
    let sys_cpustring: *mut cvar_t = ri!(Cvar_Get(cs!("sys_cpustring"), cs!(""), 0));
    let enablestrings: [*const c_char; 2] = [cs!("disabled"), cs!("enabled")];
    let fsstrings: [*const c_char; 2] = [cs!("windowed"), cs!("fullscreen")];

    ri_printf!(PRINT_ALL, "\nGL_VENDOR: %s\n", glConfig.vendor_string.as_ptr());
    ri_printf!(PRINT_ALL, "GL_RENDERER: %s\n", glConfig.renderer_string.as_ptr());
    ri_printf!(PRINT_ALL, "GL_VERSION: %s\n", glConfig.version_string.as_ptr());
    ri_printf!(PRINT_ALL, "GL_EXTENSIONS: %s\n", glConfig.extensions_string.as_ptr());
    ri_printf!(PRINT_ALL, "GL_MAX_TEXTURE_SIZE: %d\n", glConfig.maxTextureSize);
    ri_printf!(PRINT_ALL, "GL_MAX_ACTIVE_TEXTURES_ARB: %d\n", glConfig.maxActiveTextures);
    ri_printf!(
        PRINT_ALL,
        "\nPIXELFORMAT: color(%d-bits) Z(%d-bit) stencil(%d-bits)\n",
        glConfig.colorBits,
        glConfig.depthBits,
        glConfig.stencilBits
    );
    ri_printf!(
        PRINT_ALL,
        "MODE: %d, %d x %d %s hz:",
        r_mode.get().integer(),
        glConfig.vidWidth,
        glConfig.vidHeight,
        fsstrings[(r_fullscreen.get().integer() == 1) as usize]
    );
    if glConfig.displayFrequency != 0 {
        ri_printf!(PRINT_ALL, "%d\n", glConfig.displayFrequency);
    } else {
        ri_printf!(PRINT_ALL, "N/A\n");
    }
    ri_printf!(PRINT_ALL, "GAMMA: hardware w/ %d overbright bits\n", r.tr.overbrightBits);
    ri_printf!(PRINT_ALL, "CPU: %s\n", (*sys_cpustring).string);

    // rendering primitives
    {
        let mut primitives: c_int;

        // default is to use triangles if compiled vertex arrays are present
        ri_printf!(PRINT_ALL, "rendering primitives: ");
        primitives = r_primitives.get().integer();
        if primitives == 0 {
            if qgl().compiled_vertex_arrays() {
                primitives = 2;
            } else {
                primitives = 1;
            }
        }
        if primitives == -1 {
            ri_printf!(PRINT_ALL, "none\n");
        } else if primitives == 2 {
            ri_printf!(PRINT_ALL, "single glDrawElements\n");
        } else if primitives == 1 {
            ri_printf!(PRINT_ALL, "multiple glArrayElement\n");
        } else if primitives == 3 {
            ri_printf!(PRINT_ALL, "multiple glColor4ubv + glTexCoord2fv + glVertex3fv\n");
        }
    }

    ri_printf!(PRINT_ALL, "texturemode: %s\n", r_textureMode.get().string_ptr());
    ri_printf!(PRINT_ALL, "picmip: %d\n", r_picmip.get().integer());
    ri_printf!(PRINT_ALL, "texture bits: %d\n", r_texturebits.get().integer());
    ri_printf!(PRINT_ALL, "multitexture: %s\n", enablestrings[qgl().multitexture() as usize]);
    ri_printf!(PRINT_ALL, "compiled vertex arrays: %s\n", enablestrings[qgl().compiled_vertex_arrays() as usize]);
    ri_printf!(PRINT_ALL, "texenv add: %s\n", enablestrings[(glConfig.textureEnvAddAvailable != 0) as usize]);
    ri_printf!(PRINT_ALL, "compressed textures: %s\n", enablestrings[(glConfig.textureCompression != TC_NONE) as usize]);
    if r_vertexLight.get().integer() != 0 {
        ri_printf!(PRINT_ALL, "HACK: using vertex lightmap approximation\n");
    }
    if r_finish.get().integer() != 0 {
        ri_printf!(PRINT_ALL, "Forcing glFinish\n");
    }
}

/// `ri.Cvar_Get( name, value, flags )`
unsafe fn cvar_get(name: *const c_char, value: *const c_char, flags: i32) -> Option<CvarRef> {
    CvarRef::from_ptr(ri!(Cvar_Get(name, value, flags as c_int)))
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
    r_ext_gamma_control.set(cvar_get(cs!("r_ext_gamma_control"), cs!("1"), CVAR_ARCHIVE | CVAR_LATCH));
    r_ext_multitexture.set(cvar_get(cs!("r_ext_multitexture"), cs!("1"), CVAR_ARCHIVE | CVAR_LATCH));
    r_ext_compiled_vertex_array.set(cvar_get(cs!("r_ext_compiled_vertex_array"), cs!("1"), CVAR_ARCHIVE | CVAR_LATCH));
    // __linux__: broken on linux
    r_ext_texture_env_add.set(cvar_get(cs!("r_ext_texture_env_add"), cs!("0"), CVAR_ARCHIVE | CVAR_LATCH));

    r_picmip.set(cvar_get(cs!("r_picmip"), cs!("1"), CVAR_ARCHIVE | CVAR_LATCH));
    r_roundImagesDown.set(cvar_get(cs!("r_roundImagesDown"), cs!("1"), CVAR_ARCHIVE | CVAR_LATCH));
    r_colorMipLevels.set(cvar_get(cs!("r_colorMipLevels"), cs!("0"), CVAR_LATCH));
    AssertCvarRange(r_picmip.get(), 0.0, 16.0, qtrue);
    r_detailTextures.set(cvar_get(cs!("r_detailtextures"), cs!("1"), CVAR_ARCHIVE | CVAR_LATCH));
    r_texturebits.set(cvar_get(cs!("r_texturebits"), cs!("0"), CVAR_ARCHIVE | CVAR_LATCH));
    r_colorbits.set(cvar_get(cs!("r_colorbits"), cs!("0"), CVAR_ARCHIVE | CVAR_LATCH));
    r_stereo.set(cvar_get(cs!("r_stereo"), cs!("0"), CVAR_ARCHIVE | CVAR_LATCH));
    // __linux__
    r_stencilbits.set(cvar_get(cs!("r_stencilbits"), cs!("0"), CVAR_ARCHIVE | CVAR_LATCH));
    r_depthbits.set(cvar_get(cs!("r_depthbits"), cs!("0"), CVAR_ARCHIVE | CVAR_LATCH));
    r_overBrightBits.set(cvar_get(cs!("r_overBrightBits"), cs!("1"), CVAR_ARCHIVE | CVAR_LATCH));
    r_ignorehwgamma.set(cvar_get(cs!("r_ignorehwgamma"), cs!("0"), CVAR_ARCHIVE | CVAR_LATCH));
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
    r_displayRefresh.set(cvar_get(cs!("r_displayRefresh"), cs!("0"), CVAR_LATCH));
    AssertCvarRange(r_displayRefresh.get(), 0.0, 200.0, qtrue);
    r_fullbright.set(cvar_get(cs!("r_fullbright"), cs!("0"), CVAR_LATCH | CVAR_CHEAT));
    r_mapOverBrightBits.set(cvar_get(cs!("r_mapOverBrightBits"), cs!("2"), CVAR_LATCH));
    r_intensity.set(cvar_get(cs!("r_intensity"), cs!("1"), CVAR_LATCH));
    r_singleShader.set(cvar_get(cs!("r_singleShader"), cs!("0"), CVAR_CHEAT | CVAR_LATCH));

    //
    // archived variables that can change at any time
    //
    r_lodCurveError.set(cvar_get(cs!("r_lodCurveError"), cs!("250"), CVAR_ARCHIVE | CVAR_CHEAT));
    r_lodbias.set(cvar_get(cs!("r_lodbias"), cs!("0"), CVAR_ARCHIVE));
    r_flares.set(cvar_get(cs!("r_flares"), cs!("0"), CVAR_ARCHIVE));
    r_znear.set(cvar_get(cs!("r_znear"), cs!("4"), CVAR_CHEAT));
    AssertCvarRange(r_znear.get(), 0.001f32, 200.0, qtrue);
    r_ignoreGLErrors.set(cvar_get(cs!("r_ignoreGLErrors"), cs!("1"), CVAR_ARCHIVE));
    r_fastsky.set(cvar_get(cs!("r_fastsky"), cs!("0"), CVAR_ARCHIVE));
    r_inGameVideo.set(cvar_get(cs!("r_inGameVideo"), cs!("1"), CVAR_ARCHIVE));
    r_drawSun.set(cvar_get(cs!("r_drawSun"), cs!("0"), CVAR_ARCHIVE));
    r_dynamiclight.set(cvar_get(cs!("r_dynamiclight"), cs!("1"), CVAR_ARCHIVE));
    r_dlightBacks.set(cvar_get(cs!("r_dlightBacks"), cs!("1"), CVAR_ARCHIVE));
    r_finish.set(cvar_get(cs!("r_finish"), cs!("0"), CVAR_ARCHIVE));
    r_textureMode.set(cvar_get(cs!("r_textureMode"), cs!("GL_LINEAR_MIPMAP_NEAREST"), CVAR_ARCHIVE));
    r_swapInterval.set(cvar_get(cs!("r_swapInterval"), cs!("0"), CVAR_ARCHIVE));
    // not __MACOS__
    r_gamma.set(cvar_get(cs!("r_gamma"), cs!("1"), CVAR_ARCHIVE));
    r_facePlaneCull.set(cvar_get(cs!("r_facePlaneCull"), cs!("1"), CVAR_ARCHIVE));

    r_railWidth.set(cvar_get(cs!("r_railWidth"), cs!("16"), CVAR_ARCHIVE));
    r_railCoreWidth.set(cvar_get(cs!("r_railCoreWidth"), cs!("6"), CVAR_ARCHIVE));
    r_railSegmentLength.set(cvar_get(cs!("r_railSegmentLength"), cs!("32"), CVAR_ARCHIVE));

    r_primitives.set(cvar_get(cs!("r_primitives"), cs!("0"), CVAR_ARCHIVE));

    r_ambientScale.set(cvar_get(cs!("r_ambientScale"), cs!("0.6"), CVAR_CHEAT));
    r_directedScale.set(cvar_get(cs!("r_directedScale"), cs!("1"), CVAR_CHEAT));

    //
    // temporary variables that can change at any time
    //
    r_showImages.set(cvar_get(cs!("r_showImages"), cs!("0"), CVAR_TEMP));

    r_debugLight.set(cvar_get(cs!("r_debuglight"), cs!("0"), CVAR_TEMP));
    r_debugSort.set(cvar_get(cs!("r_debugSort"), cs!("0"), CVAR_CHEAT));
    r_printShaders.set(cvar_get(cs!("r_printShaders"), cs!("0"), 0));
    r_saveFontData.set(cvar_get(cs!("r_saveFontData"), cs!("0"), 0));

    r_nocurves.set(cvar_get(cs!("r_nocurves"), cs!("0"), CVAR_CHEAT));
    r_drawworld.set(cvar_get(cs!("r_drawworld"), cs!("1"), CVAR_CHEAT));
    r_lightmap.set(cvar_get(cs!("r_lightmap"), cs!("0"), 0));
    r_portalOnly.set(cvar_get(cs!("r_portalOnly"), cs!("0"), CVAR_CHEAT));

    r_flareSize.set(cvar_get(cs!("r_flareSize"), cs!("40"), CVAR_CHEAT));
    r_flareFade.set(cvar_get(cs!("r_flareFade"), cs!("7"), CVAR_CHEAT));

    cvar_get(cs!("r_showSmp"), cs!("0"), CVAR_CHEAT); // unused, as r_smp
    r_skipBackEnd.set(cvar_get(cs!("r_skipBackEnd"), cs!("0"), CVAR_CHEAT));

    r_measureOverdraw.set(cvar_get(cs!("r_measureOverdraw"), cs!("0"), CVAR_CHEAT));
    r_lodscale.set(cvar_get(cs!("r_lodscale"), cs!("5"), CVAR_CHEAT));
    r_norefresh.set(cvar_get(cs!("r_norefresh"), cs!("0"), CVAR_CHEAT));
    r_drawentities.set(cvar_get(cs!("r_drawentities"), cs!("1"), CVAR_CHEAT));
    r_ignore.set(cvar_get(cs!("r_ignore"), cs!("1"), CVAR_CHEAT));
    r_nocull.set(cvar_get(cs!("r_nocull"), cs!("0"), CVAR_CHEAT));
    r_novis.set(cvar_get(cs!("r_novis"), cs!("0"), CVAR_CHEAT));
    r_showcluster.set(cvar_get(cs!("r_showcluster"), cs!("0"), CVAR_CHEAT));
    r_speeds.set(cvar_get(cs!("r_speeds"), cs!("0"), CVAR_CHEAT));
    r_verbose.set(cvar_get(cs!("r_verbose"), cs!("0"), CVAR_CHEAT));
    r_logFile.set(cvar_get(cs!("r_logFile"), cs!("0"), CVAR_CHEAT));
    r_debugSurface.set(cvar_get(cs!("r_debugSurface"), cs!("0"), CVAR_CHEAT));
    r_nobind.set(cvar_get(cs!("r_nobind"), cs!("0"), CVAR_CHEAT));
    r_showtris.set(cvar_get(cs!("r_showtris"), cs!("0"), CVAR_CHEAT));
    r_showsky.set(cvar_get(cs!("r_showsky"), cs!("0"), CVAR_CHEAT));
    r_shownormals.set(cvar_get(cs!("r_shownormals"), cs!("0"), CVAR_CHEAT));
    r_clear.set(cvar_get(cs!("r_clear"), cs!("0"), CVAR_CHEAT));
    r_offsetFactor.set(cvar_get(cs!("r_offsetfactor"), cs!("-1"), CVAR_CHEAT));
    r_offsetUnits.set(cvar_get(cs!("r_offsetunits"), cs!("-2"), CVAR_CHEAT));
    r_drawBuffer.set(cvar_get(cs!("r_drawBuffer"), cs!("GL_BACK"), CVAR_CHEAT));
    r_lockpvs.set(cvar_get(cs!("r_lockpvs"), cs!("0"), CVAR_CHEAT));
    r_noportals.set(cvar_get(cs!("r_noportals"), cs!("0"), CVAR_CHEAT));
    r_shadows.set(cvar_get(cs!("cg_shadows"), cs!("1"), 0));

    r_maxpolys.set(cvar_get(cs!("r_maxpolys"), va!(cs!("%d") as *mut c_char, MAX_POLYS), 0));
    r_maxpolyverts.set(cvar_get(cs!("r_maxpolyverts"), va!(cs!("%d") as *mut c_char, MAX_POLYVERTS), 0));

    // make sure all the commands added here are also
    // removed in R_Shutdown
    ri!(Cmd_AddCommand(cs!("imagelist"), entry!(R_ImageList_f, ())));
    ri!(Cmd_AddCommand(cs!("shaderlist"), entry!(R_ShaderList_f, ())));
    ri!(Cmd_AddCommand(cs!("skinlist"), entry!(R_SkinList_f, ())));
    ri!(Cmd_AddCommand(cs!("modellist"), entry!(R_Modellist_f, ())));
    ri!(Cmd_AddCommand(cs!("modelist"), Some(R_ModeList_f)));
    ri!(Cmd_AddCommand(cs!("screenshot"), entry!(R_ScreenShot_f, ())));
    ri!(Cmd_AddCommand(cs!("screenshotJPEG"), entry!(R_ScreenShotJPEG_f, ())));
    ri!(Cmd_AddCommand(cs!("gfxinfo"), entry!(GfxInfo_f, ())));
}

/*
===============
R_Init
===============
*/
pub(crate) unsafe fn R_Init(r: &mut Renderer) {
    let err: c_int;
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
    r.backEndData[0] = ptr as *mut backEndData_t;
    (*r.backEndData[0]).polys = ptr.add(size_of::<backEndData_t>()) as *mut srfPoly_t;
    (*r.backEndData[0]).polyVerts = ptr
        .add(size_of::<backEndData_t>())
        .add(size_of::<srfPoly_t>().wrapping_mul(r.init.max_polys as usize)) as *mut polyVert_t;
    R_ToggleSmpFrame(r);

    InitOpenGL(r);

    R_InitImages(r);

    R_InitShaders(r);

    R_InitSkins(r);

    R_ModelInit(r);

    R_InitFreeType(r);

    err = qgl().GetError() as c_int;
    if err != GL_NO_ERROR as c_int {
        ri_printf!(PRINT_ALL, "glGetError() = 0x%x\n", err);
    }

    ri_printf!(PRINT_ALL, "----- finished R_Init -----\n");
}

/*
===============
RE_Shutdown
===============
*/
pub(crate) unsafe fn RE_Shutdown(r: &mut Renderer, destroyWindow: qboolean) {
    ri_printf!(PRINT_ALL, "RE_Shutdown( %i )\n", destroyWindow);

    ri!(Cmd_RemoveCommand(cs!("modellist")));
    ri!(Cmd_RemoveCommand(cs!("screenshotJPEG")));
    ri!(Cmd_RemoveCommand(cs!("screenshot")));
    ri!(Cmd_RemoveCommand(cs!("imagelist")));
    ri!(Cmd_RemoveCommand(cs!("shaderlist")));
    ri!(Cmd_RemoveCommand(cs!("skinlist")));
    ri!(Cmd_RemoveCommand(cs!("gfxinfo")));
    ri!(Cmd_RemoveCommand(cs!("modelist")));
    ri!(Cmd_RemoveCommand(cs!("shaderstate")));

    if r.tr.registered != 0 {
        R_SyncRenderThread(r);
        R_DeleteTextures(r);
    }

    R_DoneFreeType(r);

    // shut down platform specific OpenGL stuff
    if destroyWindow != 0 {
        GLimp_Shutdown();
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
    if Sys_LowPhysicalMemory() == 0 {
        RB_ShowImages(r);
    }
}

/*
@@@@@@@@@@@@@@@@@@@@@
GetRefAPI

@@@@@@@@@@@@@@@@@@@@@
*/
/// The table GetRefAPI returns: the RE_ functions are Renderer Entry
/// points, each through [`entry!`].
static GetRefAPI_re: refexport_t = refexport_t {
    Shutdown: entry!(RE_Shutdown, (destroyWindow: qboolean)),

    BeginRegistration: entry!(RE_BeginRegistration, (glconfigOut: *mut glconfig_t)),
    RegisterModel: entry!(RE_RegisterModel, (name: *const c_char) -> qhandle_t),
    RegisterSkin: entry!(RE_RegisterSkin, (name: *const c_char) -> qhandle_t),
    RegisterShader: entry!(RE_RegisterShader, (name: *const c_char) -> qhandle_t),
    RegisterShaderNoMip: entry!(RE_RegisterShaderNoMip, (name: *const c_char) -> qhandle_t),
    LoadWorld: entry!(RE_LoadWorldMap, (name: *const c_char)),
    SetWorldVisData: entry!(RE_SetWorldVisData, (vis: *const byte)),
    EndRegistration: entry!(RE_EndRegistration, ()),

    BeginFrame: entry!(RE_BeginFrame, (stereoFrame: stereoFrame_t)),
    EndFrame: entry!(RE_EndFrame, (frontEndMsec: *mut c_int, backEndMsec: *mut c_int)),

    MarkFragments: entry!(R_MarkFragments, (numPoints: c_int, points: *const vec3_t, projection: *const vec_t, maxPoints: c_int, pointBuffer: *mut vec_t, maxFragments: c_int, fragmentBuffer: *mut markFragment_t) -> c_int),
    LerpTag: entry!(R_LerpTag, (tag: *mut orientation_t, handle: qhandle_t, startFrame: c_int, endFrame: c_int, frac: f32, tagName: *const c_char) -> c_int),
    ModelBounds: entry!(R_ModelBounds, (handle: qhandle_t, mins: *mut vec_t, maxs: *mut vec_t)),

    ClearScene: entry!(RE_ClearScene, ()),
    AddRefEntityToScene: entry!(RE_AddRefEntityToScene, (ent: *const refEntity_t)),
    AddPolyToScene: entry!(RE_AddPolyToScene, (hShader: qhandle_t, numVerts: c_int, verts: *const polyVert_t, numPolys: c_int)),
    LightForPoint: entry!(R_LightForPoint, (point: *mut vec_t, ambientLight: *mut vec_t, directedLight: *mut vec_t, lightDir: *mut vec_t) -> c_int),
    AddLightToScene: entry!(RE_AddLightToScene, (org: *const vec_t, intensity: f32, red: f32, g: f32, b: f32)),
    AddAdditiveLightToScene: entry!(RE_AddAdditiveLightToScene, (org: *const vec_t, intensity: f32, red: f32, g: f32, b: f32)),
    RenderScene: entry!(RE_RenderScene, (fd: *const refdef_t)),

    SetColor: entry!(RE_SetColor, (rgba: *const f32)),
    DrawStretchPic: entry!(RE_StretchPic, (x: f32, y: f32, w: f32, h: f32, s1: f32, t1: f32, s2: f32, t2: f32, hShader: qhandle_t)),
    DrawStretchRaw: entry!(RE_StretchRaw, (x: c_int, y: c_int, w: c_int, h: c_int, cols: c_int, rows: c_int, data: *const byte, client: c_int, dirty: qboolean)),
    UploadCinematic: {
        // shared: see RE_UploadCinematic
        unsafe extern "C" fn e(w: c_int, h: c_int, cols: c_int, rows: c_int, data: *const byte, client: c_int, dirty: qboolean) {
            RE_UploadCinematic(&*R.as_ptr(), w, h, cols, rows, data, client, dirty)
        }
        Some(e)
    },

    RegisterFont: entry!(RE_RegisterFont, (_fontName: *const c_char, pointSize: c_int, font: *mut fontInfo_t)),
    RemapShader: entry!(R_RemapShader, (shaderName: *const c_char, newShaderName: *const c_char, timeOffset: *const c_char)),
    GetEntityToken: entry!(R_GetEntityToken, (buffer: *mut c_char, size: c_int) -> qboolean),
    inPVS: entry!(R_inPVS, (p1: *const vec_t, p2: *const vec_t) -> qboolean),
};

#[no_mangle]
pub unsafe extern "C" fn GetRefAPI(apiVersion: c_int, rimp: *mut refimport_t) -> *mut refexport_t {
    ri = *rimp;

    if apiVersion != REF_API_VERSION {
        ri_printf!(PRINT_ALL, "Mismatched REF_API_VERSION: expected %i, got %i\n", REF_API_VERSION, apiVersion);
        return null_mut();
    }

    addr_of!(GetRefAPI_re) as *mut refexport_t
}

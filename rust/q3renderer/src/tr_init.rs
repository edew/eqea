//! tr_init.c: functions that are not called every frame: the renderer's
//! globals (glConfig, glState, the r_* cvars, max_polys/max_polyverts),
//! cvar registration, R_Init, screenshots and levelshots, the default GL
//! state, gfxinfo, RE_Shutdown and GetRefAPI.
//!
//! glConfig and glState are in the [`Renderer`]; the entry points here take it
//! with `enter()`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
//!
//! Found in the C: nothing undefined on the paths the engine takes.
//! (R_LevelShot dereferences tr.world, so `screenshot levelshot` with no
//! map loaded is a NULL dereference in both.)

use crate::draw::{read_pixels, set_color, texture_2d};
use crate::shared::*;
use crate::state::{enter, set_ri};
use std::ffi::CStr;

/// A console command: a `fn()` for Cmd_AddCommand that enters the renderer
/// and calls `f(r)`.
macro_rules! entry {
    ($f:path) => {{
        fn e() {
            let mut r = $crate::state::enter();
            $f(&mut r)
        }
        e as fn()
    }};
}

use crate::tr_backend::{GL_SelectTexture, GL_TexEnv, RB_ShowImages, RE_StretchRaw, RE_UploadCinematic};
use crate::tr_bsp::{RE_LoadWorldMap, R_GetEntityToken};
use crate::tr_cmds::{
    RE_BeginFrame, RE_EndFrame, RE_SetColor, RE_StretchPic, R_AddCommand, R_SyncRenderThread,
};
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

/// tr_init.c's file statics, in the [`Renderer`](crate::state::Renderer).
#[derive(Clone)]
pub struct InitState {
    pub(crate) max_polys: c_int,
    pub(crate) max_polyverts: c_int,
    pub(crate) R_ScreenShot_f_lastNumber: c_int,
    pub(crate) R_ScreenShotJPEG_f_lastNumber: c_int,
}

impl InitState {
    pub(crate) const fn new() -> Self {
        InitState { max_polys: 0, max_polyverts: 0, R_ScreenShot_f_lastNumber: -1, R_ScreenShotJPEG_f_lastNumber: -1 }
    }
}

/// The r_* cvars (tr_init.c's `cvar_t *r_...`): set by R_Register, read
/// anywhere by `r_x.get().integer()`. The window code reads the pub ones.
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
/// where to write this run's scene stream (scene_stream.rs); empty: none
pub(crate) static r_sceneStream: CvarCell = CvarCell::new();


/// `r_x = ri.Cvar_Get(name, value, flags)`
fn reg(cell: &CvarCell, name: &CStr, value: &CStr, flags: i32) {
    let cv = ri!(Cvar_Get(name, value, flags as c_int));
    cell.set(Some(cv));
    crate::scene_stream::track(cv);
}

fn AssertCvarRange(cv: CvarRef, minVal: f32, maxVal: f32, shouldBeIntegral: qboolean) {
    if shouldBeIntegral != 0 {
        if c_ftoi(cv.value()) != cv.integer() {
            ri_printf!(
                PRINT_WARNING,
                "WARNING: cvar '%s' must be integral (%f)\n",
                cv.name(),
                cv.value() as f64
            );
            ri!(Cvar_Set(cv.name(), Some(va!(c"%d", cv.integer()).as_c_str())));
        }
    }

    if cv.value() < minVal {
        ri_printf!(
            PRINT_WARNING,
            "WARNING: cvar '%s' out of range (%f < %f)\n",
            cv.name(),
            cv.value() as f64,
            minVal as f64
        );
        ri!(Cvar_Set(cv.name(), Some(va!(c"%f", minVal as f64).as_c_str())));
    } else if cv.value() > maxVal {
        ri_printf!(
            PRINT_WARNING,
            "WARNING: cvar '%s' out of range (%f > %f)\n",
            cv.name(),
            cv.value() as f64,
            maxVal as f64
        );
        ri!(Cvar_Set(cv.name(), Some(va!(c"%f", maxVal as f64).as_c_str())));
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
fn InitOpenGL(r: &mut Renderer) {
    //
    // initialize OS specific portions of the renderer
    //
    // GLimp_Init directly or indirectly references the following cvars:
    //		- r_fullscreen
    //		- r_glDriver
    //		- r_mode
    //		- r_gamma
    //

    if r.glConfig.vidWidth == 0 {
        GLimp_Init(&mut r.glConfig);

        // GL's viewport and scissor start as the window
        let g = &mut r.glState.gl;
        g.vid = [r.glConfig.vidWidth, r.glConfig.vidHeight];
        g.viewport = [0, 0, r.glConfig.vidWidth, r.glConfig.vidHeight];
        g.scissor = g.viewport;

        // OpenGL driver constants
        r.glConfig.maxTextureSize = q3vk::max_texture_size().min(i32::MAX as u32) as GLint;

        // stubbed or broken drivers may have reported 0...
        if r.glConfig.maxTextureSize <= 0 {
            r.glConfig.maxTextureSize = 0;
        }
    }

    // print info
    GfxInfo_f(r);

    // set default state
    GL_SetDefaultState(r);
}

/// GL_ARB_multitexture is on: GLimp_Init gives the renderer its texture
/// units only then
pub(crate) fn multitexture(r: &Renderer) -> bool {
    r.glConfig.maxActiveTextures > 1
}

/*
** R_GetModeInfo
*/
pub(crate) const r_vidModes: [vidmode_t; 12] = [
    vidmode_t { description: c"Mode  0: 320x240", width: 320, height: 240, pixelAspect: 1.0 },
    vidmode_t { description: c"Mode  1: 400x300", width: 400, height: 300, pixelAspect: 1.0 },
    vidmode_t { description: c"Mode  2: 512x384", width: 512, height: 384, pixelAspect: 1.0 },
    vidmode_t { description: c"Mode  3: 640x480", width: 640, height: 480, pixelAspect: 1.0 },
    vidmode_t { description: c"Mode  4: 800x600", width: 800, height: 600, pixelAspect: 1.0 },
    vidmode_t { description: c"Mode  5: 960x720", width: 960, height: 720, pixelAspect: 1.0 },
    vidmode_t { description: c"Mode  6: 1024x768", width: 1024, height: 768, pixelAspect: 1.0 },
    vidmode_t { description: c"Mode  7: 1152x864", width: 1152, height: 864, pixelAspect: 1.0 },
    vidmode_t { description: c"Mode  8: 1280x1024", width: 1280, height: 1024, pixelAspect: 1.0 },
    vidmode_t { description: c"Mode  9: 1600x1200", width: 1600, height: 1200, pixelAspect: 1.0 },
    vidmode_t { description: c"Mode 10: 2048x1536", width: 2048, height: 1536, pixelAspect: 1.0 },
    vidmode_t { description: c"Mode 11: 856x480 (wide)", width: 856, height: 480, pixelAspect: 1.0 },
];
const s_numVidModes: c_int = 12;

/// R_GetModeInfo: the width, height and window aspect of video mode
/// `mode`, or None for a mode that does not exist
pub fn R_GetModeInfo(mode: c_int) -> Option<(c_int, c_int, f32)> {
    if mode < -1 {
        return None;
    }
    if mode >= s_numVidModes {
        return None;
    }

    if mode == -1 {
        return Some((r_customwidth.get().integer(), r_customheight.get().integer(), r_customaspect.get().value()));
    }

    let vm = &r_vidModes[mode as usize];

    Some((vm.width, vm.height, vm.width as f32 / (vm.height as f32 * vm.pixelAspect)))
}

/*
** R_ModeList_f
*/
fn R_ModeList_f() {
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
pub(crate) fn RB_TakeScreenshot(r: &mut Renderer, x: c_int, y: c_int, width: c_int, height: c_int, fileName: &CStr) {
    let mut i: c_int;
    let c: c_int;
    let mut temp: c_int;

    let mut buffer: Vec<byte> = vec![0; (r.glConfig.vidWidth * r.glConfig.vidHeight * 3 + 18) as usize];

    buffer[2] = 2; // uncompressed type
    buffer[12] = (width & 255) as byte;
    buffer[13] = (width >> 8) as byte;
    buffer[14] = (height & 255) as byte;
    buffer[15] = (height >> 8) as byte;
    buffer[16] = 24; // pixel size

    read_pixels(&r.glState.gl, x, y, width, height, GL_RGB, &mut buffer[18..]);

    // swap rgb to bgr
    c = 18 + width * height * 3;
    i = 18;
    while i < c {
        temp = buffer[i as usize] as c_int;
        buffer[i as usize] = buffer[(i + 2) as usize];
        buffer[(i + 2) as usize] = temp as byte;
        i += 3;
    }

    // gamma correct
    if r.tr.overbrightBits > 0 {
        let n = (r.glConfig.vidWidth * r.glConfig.vidHeight * 3) as usize;
        R_GammaCorrect(r, &mut buffer[18..18 + n]);
    }

    ri!(FS_WriteFile(fileName, &buffer[..c as usize]));
}

/*
==================
RB_TakeScreenshotJPEG
==================
*/
pub(crate) fn RB_TakeScreenshotJPEG(r: &mut Renderer, x: c_int, y: c_int, width: c_int, height: c_int, fileName: &CStr) {
    let mut buffer: Vec<byte> = vec![0; (r.glConfig.vidWidth * r.glConfig.vidHeight * 4) as usize];

    read_pixels(&r.glState.gl, x, y, width, height, GL_RGBA, &mut buffer);

    // gamma correct
    if r.tr.overbrightBits > 0 {
        R_GammaCorrect(r, &mut buffer);
    }

    ri!(FS_WriteFile(fileName, &buffer[..1])); // create path
    SaveJPG(fileName, 95, r.glConfig.vidWidth, r.glConfig.vidHeight, &buffer);
}

/*
==================
RB_TakeScreenshotCmd
==================
*/
pub(crate) fn RB_TakeScreenshotCmd(
    r: &mut Renderer,
    x: c_int,
    y: c_int,
    width: c_int,
    height: c_int,
    fileName: &CStr,
    jpeg: qboolean,
) {
    if jpeg != 0 {
        RB_TakeScreenshotJPEG(r, x, y, width, height, fileName);
    } else {
        RB_TakeScreenshot(r, x, y, width, height, fileName);
    }
}

/*
==================
R_TakeScreenshot
==================
*/

pub(crate) fn R_TakeScreenshot(
    r: &mut Renderer,
    x: c_int,
    y: c_int,
    width: c_int,
    height: c_int,
    name: &CStr,
    jpeg: qboolean,
) {
    // Q_strncpyz( fileName, name, MAX_OSPATH )
    let bytes = name.to_bytes();
    let fileName = CString::new(&bytes[..bytes.len().min(MAX_OSPATH as usize - 1)]).unwrap_or_default();
    R_AddCommand(r, RenderCmd::Screenshot { x, y, width, height, fileName, jpeg });
}

/*
==================
R_ScreenshotFilename
==================
*/
pub(crate) fn R_ScreenshotFilename(mut lastNumber: c_int) -> CString {
    let a: c_int;
    let b: c_int;
    let c: c_int;
    let d: c_int;

    if lastNumber < 0 || lastNumber > 9999 {
        return c"screenshots/shot9999.tga".to_owned();
    }

    a = lastNumber / 1000;
    lastNumber -= a * 1000;
    b = lastNumber / 100;
    lastNumber -= b * 100;
    c = lastNumber / 10;
    lastNumber -= c * 10;
    d = lastNumber;

    va!(c"screenshots/shot%i%i%i%i.tga", a, b, c, d)
}

/*
==================
R_ScreenshotFilename
==================
*/
pub(crate) fn R_ScreenshotFilenameJPEG(mut lastNumber: c_int) -> CString {
    let a: c_int;
    let b: c_int;
    let c: c_int;
    let d: c_int;

    if lastNumber < 0 || lastNumber > 9999 {
        return c"screenshots/shot9999.jpg".to_owned();
    }

    a = lastNumber / 1000;
    lastNumber -= a * 1000;
    b = lastNumber / 100;
    lastNumber -= b * 100;
    c = lastNumber / 10;
    lastNumber -= c * 10;
    d = lastNumber;

    va!(c"screenshots/shot%i%i%i%i.jpg", a, b, c, d)
}

/*
====================
R_LevelShot

levelshots are specialized 128*128 thumbnails for
the menu system, sampled down from full screen distorted images
====================
*/
pub(crate) fn R_LevelShot(r: &mut Renderer) {
    let mut x: c_int;
    let mut y: c_int;
    let mut red: c_int;
    let mut g: c_int;
    let mut b: c_int;
    let xScale: f32;
    let yScale: f32;
    let mut xx: c_int;
    let mut yy: c_int;

    // (R_LevelShot dereferences tr.world: see the module doc)
    let baseName = r.tr.world.as_ref().map(|w| w.baseName.clone()).unwrap_or_default();
    let checkname = va!(c"levelshots/%s.tga", &baseName);

    let (vw, vh) = (r.glConfig.vidWidth, r.glConfig.vidHeight);
    let mut source: Vec<byte> = vec![0; (vw * vh * 3) as usize];

    let mut buffer: Vec<byte> = vec![0; 128 * 128 * 3 + 18];
    buffer[2] = 2; // uncompressed type
    buffer[12] = 128;
    buffer[14] = 128;
    buffer[16] = 24; // pixel size

    read_pixels(&r.glState.gl, 0, 0, vw, vh, GL_RGB, &mut source);

    // resample from source
    xScale = vw as f32 / 512.0f32;
    yScale = vh as f32 / 384.0f32;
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
                    let src = 3 * (vw * c_ftoi((y * 3 + yy) as f32 * yScale) + c_ftoi((x * 4 + xx) as f32 * xScale));
                    let src = src as usize;
                    red += source[src] as c_int;
                    g += source[src + 1] as c_int;
                    b += source[src + 2] as c_int;
                    xx += 1;
                }
                yy += 1;
            }
            let dst = (18 + 3 * (y * 128 + x)) as usize;
            buffer[dst] = (b / 12) as byte;
            buffer[dst + 1] = (g / 12) as byte;
            buffer[dst + 2] = (red / 12) as byte;
            x += 1;
        }
        y += 1;
    }

    // gamma correct
    if r.tr.overbrightBits > 0 {
        R_GammaCorrect(r, &mut buffer[18..18 + 128 * 128 * 3]);
    }

    ri!(FS_WriteFile(&checkname, &buffer));

    ri_printf!(PRINT_ALL, "Wrote %s\n", checkname);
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

pub(crate) fn R_ScreenShot_f(r: &mut Renderer) {
    let argc = ri!(Cmd_Argc());
    let arg1 = (argc >= 2).then(|| ri!(Cmd_Argv(1)));
    if arg1.as_deref() == Some(c"levelshot") {
        R_LevelShot(r);
        return;
    }
    // the file's name is the argument only when it is the only one
    let arg = arg1.filter(|a| argc == 2 || a.as_c_str() == c"silent");
    // a scene stream replays the screenshot, as the command was typed
    crate::scene_stream::record(r, || {
        crate::scene_stream::Event::Screenshot(arg.as_ref().map(|a| a.to_string_lossy().into_owned()))
    });
    R_ScreenShot(r, arg.as_deref());
}

/// `screenshot [silent|NAME]` (`arg`: its first argument, if it had one)
pub(crate) fn R_ScreenShot(r: &mut Renderer, arg: Option<&CStr>) {
    let checkname: CString;
    let silent = arg == Some(c"silent");

    if let Some(name) = arg.filter(|_| !silent) {
        // explicit filename
        checkname = va!(c"screenshots/%s.tga", name);
    } else {
        // scan for a free filename
        let lastNumber = &mut r.init.R_ScreenShot_f_lastNumber;
        let mut name;

        // if we have saved a previous screenshot, don't scan
        // again, because recording demo avis can involve
        // thousands of shots
        if *lastNumber == -1 {
            *lastNumber = 0;
        }
        // scan for a free number
        loop {
            name = R_ScreenshotFilename(*lastNumber);
            if *lastNumber > 9999 {
                break;
            }

            if ri!(FS_FileExists(&name)) == 0 {
                break; // file doesn't exist
            }
            *lastNumber += 1;
        }

        if *lastNumber >= 9999 {
            ri_printf!(PRINT_ALL, "ScreenShot: Couldn't create a file\n");
            return;
        }

        *lastNumber += 1;
        checkname = name;
    }

    R_TakeScreenshot(r, 0, 0, r.glConfig.vidWidth, r.glConfig.vidHeight, &checkname, qfalse);

    if !silent {
        ri_printf!(PRINT_ALL, "Wrote %s\n", checkname);
    }
}

pub(crate) fn R_ScreenShotJPEG_f(r: &mut Renderer) {
    let checkname: CString;
    let silent: qboolean;

    if ri!(Cmd_Argv(1)).as_c_str() == c"levelshot" {
        R_LevelShot(r);
        return;
    }

    if ri!(Cmd_Argv(1)).as_c_str() == c"silent" {
        silent = qtrue;
    } else {
        silent = qfalse;
    }

    if ri!(Cmd_Argc()) == 2 && silent == 0 {
        // explicit filename
        checkname = va!(c"screenshots/%s.jpg", ri!(Cmd_Argv(1)));
    } else {
        // scan for a free filename
        let lastNumber = &mut r.init.R_ScreenShotJPEG_f_lastNumber;
        let mut name;

        // if we have saved a previous screenshot, don't scan
        // again, because recording demo avis can involve
        // thousands of shots
        if *lastNumber == -1 {
            *lastNumber = 0;
        }
        // scan for a free number
        loop {
            name = R_ScreenshotFilenameJPEG(*lastNumber);
            if *lastNumber > 9999 {
                break;
            }

            if ri!(FS_FileExists(&name)) == 0 {
                break; // file doesn't exist
            }
            *lastNumber += 1;
        }

        if *lastNumber == 10000 {
            ri_printf!(PRINT_ALL, "ScreenShot: Couldn't create a file\n");
            return;
        }

        *lastNumber += 1;
        checkname = name;
    }

    R_TakeScreenshot(r, 0, 0, r.glConfig.vidWidth, r.glConfig.vidHeight, &checkname, qtrue);

    if silent == 0 {
        ri_printf!(PRINT_ALL, "Wrote %s\n", checkname);
    }
}

//============================================================================

/*
** GL_SetDefaultState
*/
pub(crate) fn GL_SetDefaultState(r: &mut Renderer) {
    // (glClearDepth(1): depth always clears to 1)
    r.glState.gl.cull_face = Face::Front;

    set_color(&mut r.glState.gl, 1.0, 1.0, 1.0, 1.0);

    // initialize downstream texture unit if we're running
    // in a multitexture environment
    if multitexture(r) {
        GL_SelectTexture(r, 1);
        GL_TextureMode(r, &r_textureMode.get().string());
        GL_TexEnv(r, GL_MODULATE as c_int);
        texture_2d(&mut r.glState, false);
        GL_SelectTexture(r, 0);
    }

    texture_2d(&mut r.glState, true);
    GL_TextureMode(r, &r_textureMode.get().string());
    GL_TexEnv(r, GL_MODULATE as c_int);

    r.glState.gl.depth_func = CompareFunction::LessEqual;

    //
    // make sure our GL state vector is set correctly
    //
    r.glState.glStateBits = (GLS_DEPTHTEST_DISABLE | GLS_DEPTHMASK_TRUE) as c_ulong;

    let g = &mut r.glState.gl;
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
fn GfxInfo_f(r: &mut Renderer) {
    let sys_cpustring = ri!(Cvar_Get(c"sys_cpustring", c"", 0));
    let enablestrings: [&CStr; 2] = [c"disabled", c"enabled"];
    let fsstrings: [&CStr; 2] = [c"windowed", c"fullscreen"];
    let cfg = &r.glConfig;

    ri_printf!(PRINT_ALL, "\nGL_VENDOR: %s\n", cfg.vendor_string);
    ri_printf!(PRINT_ALL, "GL_RENDERER: %s\n", cfg.renderer_string);
    ri_printf!(PRINT_ALL, "GL_VERSION: %s\n", cfg.version_string);
    ri_printf!(PRINT_ALL, "GL_EXTENSIONS: %s\n", cfg.extensions_string);
    ri_printf!(PRINT_ALL, "GL_MAX_TEXTURE_SIZE: %d\n", cfg.maxTextureSize);
    ri_printf!(PRINT_ALL, "GL_MAX_ACTIVE_TEXTURES_ARB: %d\n", cfg.maxActiveTextures);
    ri_printf!(
        PRINT_ALL,
        "\nPIXELFORMAT: color(%d-bits) Z(%d-bit) stencil(%d-bits)\n",
        cfg.colorBits,
        cfg.depthBits,
        cfg.stencilBits
    );
    ri_printf!(
        PRINT_ALL,
        "MODE: %d, %d x %d %s hz:",
        r_mode.get().integer(),
        cfg.vidWidth,
        cfg.vidHeight,
        fsstrings[(r_fullscreen.get().integer() == 1) as usize]
    );
    if cfg.displayFrequency != 0 {
        ri_printf!(PRINT_ALL, "%d\n", cfg.displayFrequency);
    } else {
        ri_printf!(PRINT_ALL, "N/A\n");
    }
    ri_printf!(PRINT_ALL, "GAMMA: hardware w/ %d overbright bits\n", r.tr.overbrightBits);
    ri_printf!(PRINT_ALL, "CPU: %s\n", sys_cpustring.string());

    ri_printf!(PRINT_ALL, "texturemode: %s\n", r_textureMode.get().string());
    ri_printf!(PRINT_ALL, "picmip: %d\n", r_picmip.get().integer());
    ri_printf!(PRINT_ALL, "texture bits: %d\n", r_texturebits.get().integer());
    ri_printf!(PRINT_ALL, "multitexture: %s\n", enablestrings[multitexture(r) as usize]);
    ri_printf!(PRINT_ALL, "texenv add: %s\n", enablestrings[(cfg.textureEnvAddAvailable != 0) as usize]);
    ri_printf!(
        PRINT_ALL,
        "compressed textures: %s\n",
        enablestrings[(cfg.textureCompression != TC_NONE) as usize]
    );
    if r_vertexLight.get().integer() != 0 {
        ri_printf!(PRINT_ALL, "HACK: using vertex lightmap approximation\n");
    }
    if r_finish.get().integer() != 0 {
        ri_printf!(PRINT_ALL, "Forcing glFinish\n");
    }
}

/*
===============
R_Register
===============
*/
pub(crate) fn R_Register() {
    //
    // latched and archived variables
    //
    // the Vulkan backend (rust/q3vk) is the only driver; see sdl_glimp.c
    reg(&r_glDriver, c"r_glDriver", c"vulkan", CVAR_ARCHIVE | CVAR_LATCH);
    reg(&r_allowExtensions, c"r_allowExtensions", c"1", CVAR_ARCHIVE | CVAR_LATCH);
    reg(&r_ext_compressed_textures, c"r_ext_compressed_textures", c"0", CVAR_ARCHIVE | CVAR_LATCH);
    // the cvars registered and never read below are the ones the UI or the
    // paks' configs set: the pixel format is fixed and gamma is q3vk's
    ri!(Cvar_Get(c"r_ext_gamma_control", c"1", CVAR_ARCHIVE | CVAR_LATCH as c_int));
    reg(&r_ext_multitexture, c"r_ext_multitexture", c"1", CVAR_ARCHIVE | CVAR_LATCH);
    // __linux__: broken on linux
    reg(&r_ext_texture_env_add, c"r_ext_texture_env_add", c"0", CVAR_ARCHIVE | CVAR_LATCH);

    reg(&r_picmip, c"r_picmip", c"1", CVAR_ARCHIVE | CVAR_LATCH);
    reg(&r_roundImagesDown, c"r_roundImagesDown", c"1", CVAR_ARCHIVE | CVAR_LATCH);
    reg(&r_colorMipLevels, c"r_colorMipLevels", c"0", CVAR_LATCH);
    AssertCvarRange(r_picmip.get(), 0.0, 16.0, qtrue);
    reg(&r_detailTextures, c"r_detailtextures", c"1", CVAR_ARCHIVE | CVAR_LATCH);
    reg(&r_texturebits, c"r_texturebits", c"0", CVAR_ARCHIVE | CVAR_LATCH);
    ri!(Cvar_Get(c"r_colorbits", c"0", CVAR_ARCHIVE | CVAR_LATCH as c_int));
    // no stereo (glConfig.stereoEnabled): registered for the configs that set it, unused
    ri!(Cvar_Get(c"r_stereo", c"0", CVAR_ARCHIVE | CVAR_LATCH as c_int));
    // __linux__
    ri!(Cvar_Get(c"r_stencilbits", c"0", CVAR_ARCHIVE | CVAR_LATCH as c_int));
    ri!(Cvar_Get(c"r_depthbits", c"0", CVAR_ARCHIVE | CVAR_LATCH as c_int));
    reg(&r_overBrightBits, c"r_overBrightBits", c"1", CVAR_ARCHIVE | CVAR_LATCH);
    ri!(Cvar_Get(c"r_ignorehwgamma", c"0", CVAR_ARCHIVE | CVAR_LATCH as c_int));
    reg(&r_mode, c"r_mode", c"3", CVAR_ARCHIVE | CVAR_LATCH);
    reg(&r_fullscreen, c"r_fullscreen", c"1", CVAR_ARCHIVE | CVAR_LATCH);
    reg(&r_customwidth, c"r_customwidth", c"1600", CVAR_ARCHIVE | CVAR_LATCH);
    reg(&r_customheight, c"r_customheight", c"1024", CVAR_ARCHIVE | CVAR_LATCH);
    reg(&r_customaspect, c"r_customaspect", c"1", CVAR_ARCHIVE | CVAR_LATCH);
    reg(&r_simpleMipMaps, c"r_simpleMipMaps", c"1", CVAR_ARCHIVE | CVAR_LATCH);
    reg(&r_vertexLight, c"r_vertexLight", c"0", CVAR_ARCHIVE | CVAR_LATCH);
    reg(&r_uiFullScreen, c"r_uifullscreen", c"0", 0);
    reg(&r_subdivisions, c"r_subdivisions", c"4", CVAR_ARCHIVE | CVAR_LATCH);
    // no render thread: registered for the configs that set it, unused
    ri!(Cvar_Get(c"r_smp", c"0", CVAR_ARCHIVE | CVAR_LATCH as c_int));
    reg(&r_ignoreFastPath, c"r_ignoreFastPath", c"1", CVAR_ARCHIVE | CVAR_LATCH);

    //
    // temporary latched variables that can only change over a restart
    //
    reg(&r_fullbright, c"r_fullbright", c"0", CVAR_LATCH | CVAR_CHEAT);
    reg(&r_mapOverBrightBits, c"r_mapOverBrightBits", c"2", CVAR_LATCH);
    reg(&r_intensity, c"r_intensity", c"1", CVAR_LATCH);
    reg(&r_singleShader, c"r_singleShader", c"0", CVAR_CHEAT | CVAR_LATCH);

    //
    // archived variables that can change at any time
    //
    reg(&r_lodCurveError, c"r_lodCurveError", c"250", CVAR_ARCHIVE | CVAR_CHEAT);
    reg(&r_lodbias, c"r_lodbias", c"0", CVAR_ARCHIVE);
    reg(&r_znear, c"r_znear", c"4", CVAR_CHEAT);
    AssertCvarRange(r_znear.get(), 0.001f32, 200.0, qtrue);
    ri!(Cvar_Get(c"r_ignoreGLErrors", c"1", CVAR_ARCHIVE as c_int));
    reg(&r_fastsky, c"r_fastsky", c"0", CVAR_ARCHIVE);
    ri!(Cvar_Get(c"r_inGameVideo", c"1", CVAR_ARCHIVE as c_int));
    reg(&r_dynamiclight, c"r_dynamiclight", c"1", CVAR_ARCHIVE);
    ri!(Cvar_Get(c"r_dlightBacks", c"1", CVAR_ARCHIVE as c_int));
    reg(&r_finish, c"r_finish", c"0", CVAR_ARCHIVE);
    reg(&r_textureMode, c"r_textureMode", c"GL_LINEAR_MIPMAP_NEAREST", CVAR_ARCHIVE);
    reg(&r_swapInterval, c"r_swapInterval", c"0", CVAR_ARCHIVE);
    // not __MACOS__
    reg(&r_gamma, c"r_gamma", c"1", CVAR_ARCHIVE);
    reg(&r_facePlaneCull, c"r_facePlaneCull", c"1", CVAR_ARCHIVE);

    reg(&r_railWidth, c"r_railWidth", c"16", CVAR_ARCHIVE);
    reg(&r_railCoreWidth, c"r_railCoreWidth", c"6", CVAR_ARCHIVE);
    reg(&r_railSegmentLength, c"r_railSegmentLength", c"32", CVAR_ARCHIVE);

    reg(&r_ambientScale, c"r_ambientScale", c"0.6", CVAR_CHEAT);
    reg(&r_directedScale, c"r_directedScale", c"1", CVAR_CHEAT);

    //
    // temporary variables that can change at any time
    //
    reg(&r_showImages, c"r_showImages", c"0", CVAR_TEMP);

    reg(&r_debugLight, c"r_debuglight", c"0", CVAR_TEMP);
    reg(&r_debugSort, c"r_debugSort", c"0", CVAR_CHEAT);
    reg(&r_printShaders, c"r_printShaders", c"0", 0);

    reg(&r_nocurves, c"r_nocurves", c"0", CVAR_CHEAT);
    reg(&r_drawworld, c"r_drawworld", c"1", CVAR_CHEAT);
    reg(&r_lightmap, c"r_lightmap", c"0", 0);
    reg(&r_portalOnly, c"r_portalOnly", c"0", CVAR_CHEAT);

    reg(&r_skipBackEnd, c"r_skipBackEnd", c"0", CVAR_CHEAT);

    reg(&r_measureOverdraw, c"r_measureOverdraw", c"0", CVAR_CHEAT);
    reg(&r_lodscale, c"r_lodscale", c"5", CVAR_CHEAT);
    reg(&r_norefresh, c"r_norefresh", c"0", CVAR_CHEAT);
    reg(&r_drawentities, c"r_drawentities", c"1", CVAR_CHEAT);
    reg(&r_nocull, c"r_nocull", c"0", CVAR_CHEAT);
    reg(&r_novis, c"r_novis", c"0", CVAR_CHEAT);
    reg(&r_showcluster, c"r_showcluster", c"0", CVAR_CHEAT);
    reg(&r_speeds, c"r_speeds", c"0", CVAR_CHEAT);
    reg(&r_debugSurface, c"r_debugSurface", c"0", CVAR_CHEAT);
    reg(&r_nobind, c"r_nobind", c"0", CVAR_CHEAT);
    reg(&r_showtris, c"r_showtris", c"0", CVAR_CHEAT);
    reg(&r_showsky, c"r_showsky", c"0", CVAR_CHEAT);
    reg(&r_shownormals, c"r_shownormals", c"0", CVAR_CHEAT);
    reg(&r_clear, c"r_clear", c"0", CVAR_CHEAT);
    reg(&r_offsetFactor, c"r_offsetfactor", c"-1", CVAR_CHEAT);
    reg(&r_offsetUnits, c"r_offsetunits", c"-2", CVAR_CHEAT);
    reg(&r_lockpvs, c"r_lockpvs", c"0", CVAR_CHEAT);
    reg(&r_noportals, c"r_noportals", c"0", CVAR_CHEAT);
    reg(&r_shadows, c"cg_shadows", c"1", 0);

    reg(&r_maxpolys, c"r_maxpolys", &va!(c"%d", MAX_POLYS), 0);
    reg(&r_maxpolyverts, c"r_maxpolyverts", &va!(c"%d", MAX_POLYVERTS), 0);
    // not a rendering cvar: the stream does not record it
    r_sceneStream.set(Some(ri!(Cvar_Get(c"r_sceneStream", c"", CVAR_LATCH as c_int))));

    // make sure all the commands added here are also
    // removed in R_Shutdown
    ri!(Cmd_AddCommand(c"imagelist", entry!(R_ImageList_f)));
    ri!(Cmd_AddCommand(c"shaderlist", entry!(R_ShaderList_f)));
    ri!(Cmd_AddCommand(c"skinlist", entry!(R_SkinList_f)));
    ri!(Cmd_AddCommand(c"modellist", entry!(R_Modellist_f)));
    ri!(Cmd_AddCommand(c"modelist", R_ModeList_f as fn()));
    ri!(Cmd_AddCommand(c"screenshot", entry!(R_ScreenShot_f)));
    ri!(Cmd_AddCommand(c"screenshotJPEG", entry!(R_ScreenShotJPEG_f)));
    ri!(Cmd_AddCommand(c"gfxinfo", entry!(GfxInfo_f)));
    ri!(Cmd_AddCommand(c"scenereplay", entry!(crate::scene_stream::R_SceneReplay_f)));
}

/*
===============
R_Init
===============
*/
pub(crate) fn R_Init(r: &mut Renderer) {
    let mut i: c_int;

    ri_printf!(PRINT_ALL, "----- R_Init -----\n");

    // clear all our internal state
    r.tr = trGlobals_t::new();
    r.backEnd = backEndState_t::default();
    r.tess = shaderCommands_t::default();

    //	Swap_Init();

    if (r.tess.xyz.as_ptr() as usize) & 15 != 0 {
        com_printf!(c"WARNING: tess.xyz not 16 byte aligned\n");
    }
    r.tess.constantColor255 = [[255; 4]; 1000];

    //
    // init function tables
    //
    i = 0;
    while i < FUNCTABLE_SIZE {
        let iu = i as usize;
        // DEG2RAD( a ) is ( ( (a) * M_PI ) / 180.0F ): double
        r.tr.sinTable[iu] =
            q3core::libm::sin(((i as f32 * 360.0f32 / ((FUNCTABLE_SIZE - 1) as f32)) as f64 * M_PI) / 180.0f32 as f64) as f32;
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

    // backEndData: the frame's arrays, sized once (the C's Hunk_Alloc)
    r.backEndData.drawSurfs = vec![drawSurf_t::default(); MAX_DRAWSURFS as usize];
    r.backEndData.entities = vec![trRefEntity_t::default(); MAX_ENTITIES + 2];
    r.backEndData.polys = vec![srfPoly_t::default(); r.init.max_polys as usize];
    r.backEndData.polyVerts = vec![polyVert_t::default(); r.init.max_polyverts as usize];
    r.backEndData.commands = renderCommandList_t::default();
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
pub(crate) fn RE_Shutdown(r: &mut Renderer, destroyWindow: qboolean) {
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
    ri!(Cmd_RemoveCommand(c"scenereplay"));

    if r.tr.registered != 0 {
        R_SyncRenderThread(r);
        R_DeleteTextures(r);
    }

    R_DoneFreeType(r);

    // shut down platform specific OpenGL stuff
    if destroyWindow != 0 {
        GLimp_Shutdown();
        // a new window starts with GL's defaults and a new glConfig
        r.glConfig = glconfig_t::default();
        r.glState = glstate_t::new();
    }

    r.tr.registered = qfalse;
}

/*
=============
RE_EndRegistration

Touch all images to make sure they are resident
=============
*/
pub(crate) fn RE_EndRegistration(r: &mut Renderer) {
    R_SyncRenderThread(r);
    // (only if !Sys_LowPhysicalMemory(), which is always false on Linux)
    RB_ShowImages(r);
    // the shaders are all registered: make their pipelines now
    crate::tr_prewarm::prepare_pipelines(r);
}

/*
@@@@@@@@@@@@@@@@@@@@@
GetRefAPI

@@@@@@@@@@@@@@@@@@@@@
*/
/// The renderer as the client sees it (GetRefAPI's refexport_t): each call
/// enters the renderer once and passes it down.
struct Re;

use crate::scene_stream::{record, Event, Raw};

fn lossy(s: &CStr) -> String {
    s.to_string_lossy().into_owned()
}

fn raw(x: c_int, y: c_int, w: c_int, h: c_int, cols: c_int, rows: c_int, data: &[byte], client: c_int, dirty: qboolean) -> Raw {
    Raw { x, y, w, h, cols, rows, client, dirty: dirty as i32, data: data.to_vec() }
}

impl RefExport for Re {
    fn Shutdown(&self, destroyWindow: qboolean) {
        let mut r = enter();
        RE_Shutdown(&mut r, destroyWindow);
        crate::scene_stream::recorded_shutdown(&mut r, destroyWindow != 0);
    }
    fn BeginRegistration(&self, glconfigOut: &mut glconfig_t) {
        let mut r = enter();
        RE_BeginRegistration(&mut r, glconfigOut);
        crate::scene_stream::recorded_begin_registration(&mut r);
    }
    fn RegisterModel(&self, name: &CStr) -> qhandle_t {
        let mut r = enter();
        let h = RE_RegisterModel(&mut r, name);
        record(&mut r, || Event::Register(0, lossy(name), h));
        h
    }
    fn RegisterSkin(&self, name: &CStr) -> qhandle_t {
        let mut r = enter();
        let h = RE_RegisterSkin(&mut r, name);
        record(&mut r, || Event::Register(1, lossy(name), h));
        h
    }
    fn RegisterShader(&self, name: &CStr) -> qhandle_t {
        let mut r = enter();
        let h = RE_RegisterShader(&mut r, name);
        record(&mut r, || Event::Register(2, lossy(name), h));
        h
    }
    fn RegisterShaderNoMip(&self, name: &CStr) -> qhandle_t {
        let mut r = enter();
        let h = RE_RegisterShaderNoMip(&mut r, name);
        record(&mut r, || Event::Register(3, lossy(name), h));
        h
    }
    fn LoadWorld(&self, name: &CStr) {
        let mut r = enter();
        RE_LoadWorldMap(&mut r, name);
        record(&mut r, || Event::LoadWorld(lossy(name)));
    }
    fn EndRegistration(&self) {
        let mut r = enter();
        RE_EndRegistration(&mut r);
        record(&mut r, || Event::EndRegistration);
    }
    fn BeginFrame(&self, stereoFrame: stereoFrame_t) {
        let mut r = enter();
        RE_BeginFrame(&mut r, stereoFrame);
        record(&mut r, || Event::BeginFrame(stereoFrame));
    }
    fn EndFrame(&self, frontEndMsec: Option<&mut c_int>, backEndMsec: Option<&mut c_int>) {
        let mut r = enter();
        RE_EndFrame(&mut r, frontEndMsec, backEndMsec);
        record(&mut r, || Event::EndFrame);
    }
    fn MarkFragments(
        &self,
        points: &[vec3_t],
        projection: &vec3_t,
        pointBuffer: &mut [vec3_t],
        fragmentBuffer: &mut [markFragment_t],
    ) -> c_int {
        R_MarkFragments(&mut enter(), points, projection, pointBuffer, fragmentBuffer)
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
        R_LerpTag(&mut enter(), tag, handle, startFrame, endFrame, frac, tagName)
    }
    fn ModelBounds(&self, handle: qhandle_t, mins: &mut vec3_t, maxs: &mut vec3_t) {
        R_ModelBounds(&mut enter(), handle, mins, maxs)
    }
    fn ClearScene(&self) {
        let mut r = enter();
        RE_ClearScene(&mut r);
        record(&mut r, || Event::ClearScene);
    }
    fn AddRefEntityToScene(&self, ent: &refEntity_t) {
        let mut r = enter();
        record(&mut r, || Event::AddRefEntity(*ent));
        RE_AddRefEntityToScene(&mut r, ent)
    }
    fn AddPolyToScene(&self, hShader: qhandle_t, verts: &[polyVert_t], numPolys: c_int) {
        let mut r = enter();
        record(&mut r, || Event::AddPoly { shader: hShader, polys: numPolys, verts: verts.to_vec() });
        RE_AddPolyToScene(&mut r, hShader, verts, numPolys)
    }
    fn LightForPoint(
        &self,
        point: &mut vec3_t,
        ambientLight: &mut vec3_t,
        directedLight: &mut vec3_t,
        lightDir: &mut vec3_t,
    ) -> c_int {
        R_LightForPoint(&mut enter(), point, ambientLight, directedLight, lightDir)
    }
    fn AddLightToScene(&self, org: &vec3_t, intensity: f32, red: f32, g: f32, b: f32) {
        let mut r = enter();
        record(&mut r, || Event::AddLight { additive: false, org: *org, intensity, rgb: [red, g, b] });
        RE_AddLightToScene(&mut r, org, intensity, red, g, b)
    }
    fn AddAdditiveLightToScene(&self, org: &vec3_t, intensity: f32, red: f32, g: f32, b: f32) {
        let mut r = enter();
        record(&mut r, || Event::AddLight { additive: true, org: *org, intensity, rgb: [red, g, b] });
        RE_AddAdditiveLightToScene(&mut r, org, intensity, red, g, b)
    }
    fn RenderScene(&self, fd: &refdef_t) {
        let mut r = enter();
        // after the call: the engine's answers it asked for come before it
        RE_RenderScene(&mut r, fd);
        record(&mut r, || Event::RenderScene(*fd));
    }
    fn SetColor(&self, rgba: Option<&vec4_t>) {
        let mut r = enter();
        record(&mut r, || Event::SetColor(rgba.copied()));
        RE_SetColor(&mut r, rgba)
    }
    fn DrawStretchPic(&self, x: f32, y: f32, w: f32, h: f32, s1: f32, t1: f32, s2: f32, t2: f32, hShader: qhandle_t) {
        let mut r = enter();
        record(&mut r, || Event::StretchPic { rect: [x, y, w, h, s1, t1, s2, t2], shader: hShader });
        RE_StretchPic(&mut r, x, y, w, h, s1, t1, s2, t2, hShader)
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
        let mut r = enter();
        record(&mut r, || Event::StretchRaw(raw(x, y, w, h, cols, rows, data, client, dirty)));
        RE_StretchRaw(&mut r, x, y, w, h, cols, rows, data, client, dirty)
    }
    fn RegisterFont(&self, fontName: &CStr, pointSize: c_int, font: &mut fontInfo_t) {
        let mut r = enter();
        RE_RegisterFont(&mut r, fontName, pointSize, font);
        record(&mut r, || Event::RegisterFont(lossy(fontName), pointSize));
    }
    fn RemapShader(&self, shaderName: &CStr, newShaderName: &CStr, timeOffset: Option<&CStr>) {
        let mut r = enter();
        R_RemapShader(&mut r, shaderName, newShaderName, timeOffset);
        record(&mut r, || Event::RemapShader(lossy(shaderName), lossy(newShaderName), timeOffset.map(lossy)));
    }
    fn GetEntityToken(&self, buffer: &mut [c_char]) -> qboolean {
        R_GetEntityToken(&mut enter(), buffer)
    }
    fn inPVS(&self, p1: &vec3_t, p2: &vec3_t) -> qboolean {
        R_inPVS(&mut enter(), p1, p2)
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
        let mut r = enter();
        record(&mut r, || Event::UploadCinematic(raw(0, 0, w, h, cols, rows, data, client, dirty)));
        RE_UploadCinematic(&mut r, w, h, cols, rows, data, client, dirty)
    }
}

pub fn GetRefAPI(apiVersion: c_int, rimp: &'static &'static dyn RefImport) -> Option<&'static dyn RefExport> {
    set_ri(rimp);

    if apiVersion != REF_API_VERSION {
        ri_printf!(PRINT_ALL, "Mismatched REF_API_VERSION: expected %i, got %i\n", REF_API_VERSION, apiVersion);
        return None;
    }

    Some(&Re)
}

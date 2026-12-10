//! tr_shader.c: parsing the .shader scripts into shader_t, the shader
//! hash tables, optimisation (multitexture collapse, vertex lighting
//! collapse, the stage iterator choice) and the shader registration entry
//! points.
//!
//! Found in the C (undefined behaviour, stopped at the bound here):
//! - ParseShader stores stage definitions at `stages[s]` with no bound: a
//!   shader with more than MAX_SHADER_STAGES (8) stages writes past
//!   `stages` (into texMods, the next static). The port refuses the shader
//!   (ParseShader returns qfalse, so the default shader is used) with a
//!   warning, as later id-derived engines do.
//! - ParseStage's `tcMod` collects the rest of the line with strcat into a
//!   1024-byte buffer with no bound; the port stops appending at the end of
//!   the buffer (a cut-off line).
//! - `rgbGen const` with a malformed vector (ParseVector fails) stores the
//!   uninitialised stack vector `color`; the port's is 0.
//! - `videoMap`: tr.scratchImage[handle] is indexed with the handle
//!   CIN_PlayCinematic returns, unchecked; the port only uses handles in
//!   0..32 (the array) and leaves the image NULL otherwise.
//! - R_FindShader strips the extension of a name of MAX_QPATH or more into
//!   the 64-byte strippedName (names from a BSP or a model file are not
//!   checked by the callers): the port copies at most 63 characters.
//! - FindShaderInShaderText reads shaderTextHashTable[hash] unchecked; with
//!   no shader files (ScanAndLoadShaderFiles returned early) it is NULL in
//!   the C (a NULL read); the port skips the hash table then.
//! - FixRenderCommandList walks the command list without the padding
//!   R_GetCommandBuffer puts after each command in this tree (see
//!   tr_cmds.c), and without a bound; the port walks it exactly as the C
//!   does but stops at the end of the command buffer.
//!
//! Kept as in the C (defined, if odd): ScanAndLoadShaderFiles hashes only
//! the first shader of each file but the last (the files are laid out in
//! reverse order, so `p > buffers[i+1]` is true at once), the rest are
//! found by FindShaderInShaderText's linear scan; FinishShader skips the
//! stage after a removed detail stage; FixRenderCommandList ors the entity
//! number into the sort key without its shift; CollapseMultitexture
//! compares alphaGen with CGEN_WAVEFORM (another enum's value).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![allow(unpredictable_function_pointer_comparisons)]
use crate::shared::*;
use crate::tr_main::Renderer;

use crate::tr_image::R_FindImageFile;
use crate::tr_init::{glConfig, r_detailTextures, r_ignoreFastPath, r_printShaders, r_uiFullScreen, r_vertexLight};
use crate::tr_main::R_DecomposeSort;
use crate::tr_shade::{
    RB_StageIteratorGeneric, RB_StageIteratorLightmappedMultitexture, RB_StageIteratorVertexLitTexture,
};
use crate::tr_sky::{RB_StageIteratorSky, R_InitSkyTexCoords};
use q3shared::q_math::VectorNormalize;
use q3shared::q_shared::{
    COM_Compress, COM_DefaultExtension, COM_ParseExt, COM_StripExtension, Q_stricmp, Q_stricmpn, Q_strncpyz,
    SkipBracedSection, SkipRestOfLine,
};

/// tr_shader.c's file statics, in the [`Renderer`](crate::tr_main::Renderer).
pub struct ShaderState {
    pub(crate) s_shaderText: *mut c_char,
    pub(crate) stages: [shaderStage_t; MAX_SHADER_STAGES as usize],
    pub(crate) shader: shader_t,
    pub(crate) texMods: [[texModInfo_t; TR_MAX_TEXMODS as usize]; MAX_SHADER_STAGES as usize],
    pub(crate) deferLoad: qboolean,
    pub(crate) hashTable: [*mut shader_t; FILE_HASH_SIZE as usize],
    pub(crate) shaderTextHashTable: [*mut *mut c_char; MAX_SHADERTEXT_HASH as usize],
}

impl ShaderState {
    pub(crate) const fn new() -> Self {
        ShaderState {
            s_shaderText: null_mut(),
            stages: unsafe { zeroed() },
            shader: unsafe { zeroed() },
            texMods: unsafe { zeroed() },
            deferLoad: qfalse,
            hashTable: [null_mut(); FILE_HASH_SIZE as usize],
            shaderTextHashTable: [null_mut(); MAX_SHADERTEXT_HASH as usize],
        }
    }
}

// the shader is parsed into these global variables, then copied into
// dynamically allocated memory if it is valid.

const FILE_HASH_SIZE: c_int = 1024;

const MAX_SHADERTEXT_HASH: c_int = 2048;

/// `!Q_stricmp(a, "lit")`
macro_rules! is {
    ($a:expr, $lit:literal) => {
        Q_stricmp($a, cs!($lit)) == 0
    };
}

/// return a hash value for the filename
unsafe fn generateHashValue(fname: *const c_char, size: c_int) -> c_int {
    let mut hash: c_int = 0;
    let mut i: c_int = 0;
    while *fname.add(i as usize) != 0 {
        let mut letter = c_tolower(*fname.add(i as usize));
        if letter == b'.' as c_char {
            break; // don't include extension
        }
        if letter == b'\\' as c_char {
            letter = b'/' as c_char; // damn path names
        }
        if letter == PATH_SEP as c_char {
            letter = b'/' as c_char; // damn path names
        }
        hash = hash.wrapping_add((letter as c_int).wrapping_mul(i.wrapping_add(119)));
        i += 1;
    }
    hash = hash ^ (hash >> 10) ^ (hash >> 20);
    hash &= size - 1;
    hash
}

pub unsafe fn R_RemapShader(
    r: &mut Renderer,
    shaderName: *const c_char,
    newShaderName: *const c_char,
    timeOffset: *const c_char,
) {
    let mut strippedName = [0 as c_char; MAX_QPATH as usize];
    let mut h: qhandle_t;

    // The names come from the server (CS_SHADERSTATE, through the cgame).
    // Stripping a name of MAX_QPATH or more overflowed strippedName, here
    // and in R_FindShaderByName: a malicious server could run code on
    // clients. Fixed in 1.32c.
    if strlen(shaderName) >= MAX_QPATH as usize || strlen(newShaderName) >= MAX_QPATH as usize {
        ri_printf!(PRINT_WARNING, "WARNING: R_RemapShader: shader name too long\n");
        return;
    }

    let mut sh = R_FindShaderByName(r, shaderName);
    if sh.is_null() || sh == r.tr.defaultShader {
        h = RE_RegisterShaderLightMap(r, shaderName, 0);
        sh = R_GetShaderByHandle(r, h);
    }
    if sh.is_null() || sh == r.tr.defaultShader {
        ri_printf!(PRINT_WARNING, "WARNING: R_RemapShader: shader %s not found\n", shaderName);
        return;
    }

    let mut sh2 = R_FindShaderByName(r, newShaderName);
    if sh2.is_null() || sh2 == r.tr.defaultShader {
        h = RE_RegisterShaderLightMap(r, newShaderName, 0);
        sh2 = R_GetShaderByHandle(r, h);
    }

    if sh2.is_null() || sh2 == r.tr.defaultShader {
        ri_printf!(PRINT_WARNING, "WARNING: R_RemapShader: new shader %s not found\n", newShaderName);
        return;
    }

    // remap all the shaders with the given name
    // even tho they might have different lightmaps
    COM_StripExtension(shaderName, strippedName.as_mut_ptr());
    let hash = generateHashValue(strippedName.as_ptr(), FILE_HASH_SIZE);
    sh = r.shaders.hashTable[hash as usize];
    while !sh.is_null() {
        if Q_stricmp((*sh).name.as_ptr(), strippedName.as_ptr()) == 0 {
            if sh != sh2 {
                (*sh).remappedShader = sh2;
            } else {
                (*sh).remappedShader = null_mut();
            }
        }
        sh = (*sh).next;
    }
    if !timeOffset.is_null() {
        (*sh2).timeOffset = atof(timeOffset) as f32;
    }
}

unsafe fn ParseVector(r: &mut Renderer, text: *mut *mut c_char, count: c_int, v: *mut f32) -> qboolean {
    // FIXME: spaces are currently required after parens, should change parseext...
    let mut token = COM_ParseExt(text, qfalse);
    if strcmp(token, cs!("(")) != 0 {
        ri_printf!(PRINT_WARNING, "WARNING: missing parenthesis in shader '%s'\n", r.shaders.shader.name.as_ptr());
        return qfalse;
    }

    for i in 0..count {
        token = COM_ParseExt(text, qfalse);
        if *token == 0 {
            ri_printf!(
                PRINT_WARNING,
                "WARNING: missing vector element in shader '%s'\n",
                r.shaders.shader.name.as_ptr()
            );
            return qfalse;
        }
        *v.add(i as usize) = atof(token) as f32;
    }

    token = COM_ParseExt(text, qfalse);
    if strcmp(token, cs!(")")) != 0 {
        ri_printf!(PRINT_WARNING, "WARNING: missing parenthesis in shader '%s'\n", r.shaders.shader.name.as_ptr());
        return qfalse;
    }

    qtrue
}

unsafe fn NameToAFunc(r: &mut Renderer, funcname: *const c_char) -> c_uint {
    if is!(funcname, "GT0") {
        return GLS_ATEST_GT_0;
    } else if is!(funcname, "LT128") {
        return GLS_ATEST_LT_80;
    } else if is!(funcname, "GE128") {
        return GLS_ATEST_GE_80;
    }

    ri_printf!(
        PRINT_WARNING,
        "WARNING: invalid alphaFunc name '%s' in shader '%s'\n",
        funcname,
        r.shaders.shader.name.as_ptr()
    );
    0
}

unsafe fn NameToSrcBlendMode(r: &mut Renderer, name: *const c_char) -> c_int {
    if is!(name, "GL_ONE") {
        return GLS_SRCBLEND_ONE as c_int;
    } else if is!(name, "GL_ZERO") {
        return GLS_SRCBLEND_ZERO as c_int;
    } else if is!(name, "GL_DST_COLOR") {
        return GLS_SRCBLEND_DST_COLOR as c_int;
    } else if is!(name, "GL_ONE_MINUS_DST_COLOR") {
        return GLS_SRCBLEND_ONE_MINUS_DST_COLOR as c_int;
    } else if is!(name, "GL_SRC_ALPHA") {
        return GLS_SRCBLEND_SRC_ALPHA as c_int;
    } else if is!(name, "GL_ONE_MINUS_SRC_ALPHA") {
        return GLS_SRCBLEND_ONE_MINUS_SRC_ALPHA as c_int;
    } else if is!(name, "GL_DST_ALPHA") {
        return GLS_SRCBLEND_DST_ALPHA as c_int;
    } else if is!(name, "GL_ONE_MINUS_DST_ALPHA") {
        return GLS_SRCBLEND_ONE_MINUS_DST_ALPHA as c_int;
    } else if is!(name, "GL_SRC_ALPHA_SATURATE") {
        return GLS_SRCBLEND_ALPHA_SATURATE as c_int;
    }

    ri_printf!(
        PRINT_WARNING,
        "WARNING: unknown blend mode '%s' in shader '%s', substituting GL_ONE\n",
        name,
        r.shaders.shader.name.as_ptr()
    );
    GLS_SRCBLEND_ONE as c_int
}

unsafe fn NameToDstBlendMode(r: &mut Renderer, name: *const c_char) -> c_int {
    if is!(name, "GL_ONE") {
        return GLS_DSTBLEND_ONE as c_int;
    } else if is!(name, "GL_ZERO") {
        return GLS_DSTBLEND_ZERO as c_int;
    } else if is!(name, "GL_SRC_ALPHA") {
        return GLS_DSTBLEND_SRC_ALPHA as c_int;
    } else if is!(name, "GL_ONE_MINUS_SRC_ALPHA") {
        return GLS_DSTBLEND_ONE_MINUS_SRC_ALPHA as c_int;
    } else if is!(name, "GL_DST_ALPHA") {
        return GLS_DSTBLEND_DST_ALPHA as c_int;
    } else if is!(name, "GL_ONE_MINUS_DST_ALPHA") {
        return GLS_DSTBLEND_ONE_MINUS_DST_ALPHA as c_int;
    } else if is!(name, "GL_SRC_COLOR") {
        return GLS_DSTBLEND_SRC_COLOR as c_int;
    } else if is!(name, "GL_ONE_MINUS_SRC_COLOR") {
        return GLS_DSTBLEND_ONE_MINUS_SRC_COLOR as c_int;
    }

    ri_printf!(
        PRINT_WARNING,
        "WARNING: unknown blend mode '%s' in shader '%s', substituting GL_ONE\n",
        name,
        r.shaders.shader.name.as_ptr()
    );
    GLS_DSTBLEND_ONE as c_int
}

unsafe fn NameToGenFunc(r: &mut Renderer, funcname: *const c_char) -> genFunc_t {
    if is!(funcname, "sin") {
        return GF_SIN;
    } else if is!(funcname, "square") {
        return GF_SQUARE;
    } else if is!(funcname, "triangle") {
        return GF_TRIANGLE;
    } else if is!(funcname, "sawtooth") {
        return GF_SAWTOOTH;
    } else if is!(funcname, "inversesawtooth") {
        return GF_INVERSE_SAWTOOTH;
    } else if is!(funcname, "noise") {
        return GF_NOISE;
    }

    ri_printf!(
        PRINT_WARNING,
        "WARNING: invalid genfunc name '%s' in shader '%s'\n",
        funcname,
        r.shaders.shader.name.as_ptr()
    );
    GF_SIN
}

/// `token = COM_ParseExt(text, qfalse); if (token[0] == 0) { warn; return; }`
macro_rules! next_or_return {
    ($r:ident, $text:expr, $msg:literal) => {{
        let t = COM_ParseExt($text, qfalse);
        if *t == 0 {
            ri_printf!(PRINT_WARNING, $msg, $r.shaders.shader.name.as_ptr());
            return;
        }
        t
    }};
}

unsafe fn ParseWaveForm(r: &mut Renderer, text: *mut *mut c_char, wave: *mut waveForm_t) {
    let mut token = next_or_return!(r, text, "WARNING: missing waveform parm in shader '%s'\n");
    (*wave).func = NameToGenFunc(r, token);

    // BASE, AMP, PHASE, FREQ
    token = next_or_return!(r, text, "WARNING: missing waveform parm in shader '%s'\n");
    (*wave).base = atof(token) as f32;

    token = next_or_return!(r, text, "WARNING: missing waveform parm in shader '%s'\n");
    (*wave).amplitude = atof(token) as f32;

    token = next_or_return!(r, text, "WARNING: missing waveform parm in shader '%s'\n");
    (*wave).phase = atof(token) as f32;

    token = next_or_return!(r, text, "WARNING: missing waveform parm in shader '%s'\n");
    (*wave).frequency = atof(token) as f32;
}

unsafe fn ParseTexMod(r: &mut Renderer, mut _text: *mut c_char, stage: *mut shaderStage_t) {
    let text: *mut *mut c_char = &mut _text;
    let mut token: *mut c_char;

    if (*stage).bundle[0].numTexMods == TR_MAX_TEXMODS {
        ri_error!(ERR_DROP, "ERROR: too many tcMod stages in shader '%s'\n", r.shaders.shader.name.as_ptr());
    }

    let tmi = (*stage).bundle[0].texMods.add((*stage).bundle[0].numTexMods as usize);
    (*stage).bundle[0].numTexMods += 1;

    token = COM_ParseExt(text, qfalse);

    //
    // turb
    //
    if is!(token, "turb") {
        token = next_or_return!(r, text, "WARNING: missing tcMod turb parms in shader '%s'\n");
        (*tmi).wave.base = atof(token) as f32;
        token = next_or_return!(r, text, "WARNING: missing tcMod turb in shader '%s'\n");
        (*tmi).wave.amplitude = atof(token) as f32;
        token = next_or_return!(r, text, "WARNING: missing tcMod turb in shader '%s'\n");
        (*tmi).wave.phase = atof(token) as f32;
        token = next_or_return!(r, text, "WARNING: missing tcMod turb in shader '%s'\n");
        (*tmi).wave.frequency = atof(token) as f32;

        (*tmi).type_ = TMOD_TURBULENT;
    }
    //
    // scale
    //
    else if is!(token, "scale") {
        token = next_or_return!(r, text, "WARNING: missing scale parms in shader '%s'\n");
        (*tmi).scale[0] = atof(token) as f32;

        token = next_or_return!(r, text, "WARNING: missing scale parms in shader '%s'\n");
        (*tmi).scale[1] = atof(token) as f32;
        (*tmi).type_ = TMOD_SCALE;
    }
    //
    // scroll
    //
    else if is!(token, "scroll") {
        token = next_or_return!(r, text, "WARNING: missing scale scroll parms in shader '%s'\n");
        (*tmi).scroll[0] = atof(token) as f32;
        token = next_or_return!(r, text, "WARNING: missing scale scroll parms in shader '%s'\n");
        (*tmi).scroll[1] = atof(token) as f32;
        (*tmi).type_ = TMOD_SCROLL;
    }
    //
    // stretch
    //
    else if is!(token, "stretch") {
        token = next_or_return!(r, text, "WARNING: missing stretch parms in shader '%s'\n");
        (*tmi).wave.func = NameToGenFunc(r, token);

        token = next_or_return!(r, text, "WARNING: missing stretch parms in shader '%s'\n");
        (*tmi).wave.base = atof(token) as f32;

        token = next_or_return!(r, text, "WARNING: missing stretch parms in shader '%s'\n");
        (*tmi).wave.amplitude = atof(token) as f32;

        token = next_or_return!(r, text, "WARNING: missing stretch parms in shader '%s'\n");
        (*tmi).wave.phase = atof(token) as f32;

        token = next_or_return!(r, text, "WARNING: missing stretch parms in shader '%s'\n");
        (*tmi).wave.frequency = atof(token) as f32;

        (*tmi).type_ = TMOD_STRETCH;
    }
    //
    // transform
    //
    else if is!(token, "transform") {
        token = next_or_return!(r, text, "WARNING: missing transform parms in shader '%s'\n");
        (*tmi).matrix[0][0] = atof(token) as f32;

        token = next_or_return!(r, text, "WARNING: missing transform parms in shader '%s'\n");
        (*tmi).matrix[0][1] = atof(token) as f32;

        token = next_or_return!(r, text, "WARNING: missing transform parms in shader '%s'\n");
        (*tmi).matrix[1][0] = atof(token) as f32;

        token = next_or_return!(r, text, "WARNING: missing transform parms in shader '%s'\n");
        (*tmi).matrix[1][1] = atof(token) as f32;

        token = next_or_return!(r, text, "WARNING: missing transform parms in shader '%s'\n");
        (*tmi).translate[0] = atof(token) as f32;

        token = next_or_return!(r, text, "WARNING: missing transform parms in shader '%s'\n");
        (*tmi).translate[1] = atof(token) as f32;

        (*tmi).type_ = TMOD_TRANSFORM;
    }
    //
    // rotate
    //
    else if is!(token, "rotate") {
        token = next_or_return!(r, text, "WARNING: missing tcMod rotate parms in shader '%s'\n");
        (*tmi).rotateSpeed = atof(token) as f32;
        (*tmi).type_ = TMOD_ROTATE;
    }
    //
    // entityTranslate
    //
    else if is!(token, "entityTranslate") {
        (*tmi).type_ = TMOD_ENTITY_TRANSLATE;
    } else {
        ri_printf!(
            PRINT_WARNING,
            "WARNING: unknown tcMod '%s' in shader '%s'\n",
            token,
            r.shaders.shader.name.as_ptr()
        );
    }
}

/// strcat into a buffer of `size` bytes, stopping at its end (the C's
/// strcat has no bound)
unsafe fn strcat_bounded(dest: *mut c_char, src: *const c_char, size: usize) {
    let mut d = strlen(dest);
    let mut s = src;
    while *s != 0 && d + 1 < size {
        *dest.add(d) = *s;
        d += 1;
        s = s.add(1);
    }
    *dest.add(d) = 0;
}

unsafe fn ParseStage(r: &mut Renderer, stage: *mut shaderStage_t, text: *mut *mut c_char) -> qboolean {
    let mut token: *mut c_char;
    let mut depthMaskBits: c_int = GLS_DEPTHMASK_TRUE as c_int;
    let mut blendSrcBits: c_int = 0;
    let mut blendDstBits: c_int = 0;
    let mut atestBits: c_int = 0;
    let mut depthFuncBits: c_int = 0;
    let mut depthMaskExplicit: qboolean = qfalse;

    (*stage).active = qtrue;

    loop {
        token = COM_ParseExt(text, qtrue);
        if *token == 0 {
            ri_printf!(PRINT_WARNING, "WARNING: no matching '}' found\n");
            return qfalse;
        }

        if *token == b'}' as c_char {
            break;
        }
        //
        // map <name>
        //
        else if is!(token, "map") {
            token = COM_ParseExt(text, qfalse);
            if *token == 0 {
                ri_printf!(
                    PRINT_WARNING,
                    "WARNING: missing parameter for 'map' keyword in shader '%s'\n",
                    r.shaders.shader.name.as_ptr()
                );
                return qfalse;
            }

            if is!(token, "$whiteimage") {
                (*stage).bundle[0].image[0] = r.tr.whiteImage;
                continue;
            } else if is!(token, "$lightmap") {
                (*stage).bundle[0].isLightmap = qtrue;
                if r.shaders.shader.lightmapIndex < 0 {
                    (*stage).bundle[0].image[0] = r.tr.whiteImage;
                } else {
                    (*stage).bundle[0].image[0] = r.tr.lightmaps[r.shaders.shader.lightmapIndex as usize];
                }
                continue;
            } else {
                (*stage).bundle[0].image[0] = R_FindImageFile(
                    r,
                    token,
                    (r.shaders.shader.noMipMaps == 0) as qboolean,
                    (r.shaders.shader.noPicMip == 0) as qboolean,
                    GL_REPEAT as c_int,
                );
                if (*stage).bundle[0].image[0].is_null() {
                    ri_printf!(
                        PRINT_WARNING,
                        "WARNING: R_FindImageFile could not find '%s' in shader '%s'\n",
                        token,
                        r.shaders.shader.name.as_ptr()
                    );
                    return qfalse;
                }
            }
        }
        //
        // clampmap <name>
        //
        else if is!(token, "clampmap") {
            token = COM_ParseExt(text, qfalse);
            if *token == 0 {
                ri_printf!(
                    PRINT_WARNING,
                    "WARNING: missing parameter for 'clampmap' keyword in shader '%s'\n",
                    r.shaders.shader.name.as_ptr()
                );
                return qfalse;
            }

            (*stage).bundle[0].image[0] = R_FindImageFile(
                r,
                token,
                (r.shaders.shader.noMipMaps == 0) as qboolean,
                (r.shaders.shader.noPicMip == 0) as qboolean,
                GL_CLAMP as c_int,
            );
            if (*stage).bundle[0].image[0].is_null() {
                ri_printf!(
                    PRINT_WARNING,
                    "WARNING: R_FindImageFile could not find '%s' in shader '%s'\n",
                    token,
                    r.shaders.shader.name.as_ptr()
                );
                return qfalse;
            }
        }
        //
        // animMap <frequency> <image1> .... <imageN>
        //
        else if is!(token, "animMap") {
            token = COM_ParseExt(text, qfalse);
            if *token == 0 {
                ri_printf!(
                    PRINT_WARNING,
                    "WARNING: missing parameter for 'animMmap' keyword in shader '%s'\n",
                    r.shaders.shader.name.as_ptr()
                );
                return qfalse;
            }
            (*stage).bundle[0].imageAnimationSpeed = atof(token) as f32;

            // parse up to MAX_IMAGE_ANIMATIONS animations
            loop {
                token = COM_ParseExt(text, qfalse);
                if *token == 0 {
                    break;
                }
                let num = (*stage).bundle[0].numImageAnimations;
                if num < MAX_IMAGE_ANIMATIONS {
                    (*stage).bundle[0].image[num as usize] = R_FindImageFile(
                        r,
                        token,
                        (r.shaders.shader.noMipMaps == 0) as qboolean,
                        (r.shaders.shader.noPicMip == 0) as qboolean,
                        GL_REPEAT as c_int,
                    );
                    if (*stage).bundle[0].image[num as usize].is_null() {
                        ri_printf!(
                            PRINT_WARNING,
                            "WARNING: R_FindImageFile could not find '%s' in shader '%s'\n",
                            token,
                            r.shaders.shader.name.as_ptr()
                        );
                        return qfalse;
                    }
                    (*stage).bundle[0].numImageAnimations += 1;
                }
            }
        } else if is!(token, "videoMap") {
            token = COM_ParseExt(text, qfalse);
            if *token == 0 {
                ri_printf!(
                    PRINT_WARNING,
                    "WARNING: missing parameter for 'videoMmap' keyword in shader '%s'\n",
                    r.shaders.shader.name.as_ptr()
                );
                return qfalse;
            }
            (*stage).bundle[0].videoMapHandle =
                ri!(CIN_PlayCinematic(token, 0, 0, 256, 256, CIN_loop | CIN_silent | CIN_shader));
            if (*stage).bundle[0].videoMapHandle != -1 {
                (*stage).bundle[0].isVideoMap = qtrue;
                // (the C indexes scratchImage unchecked)
                let h = (*stage).bundle[0].videoMapHandle;
                if h >= 0 && (h as usize) < r.tr.scratchImage.len() {
                    (*stage).bundle[0].image[0] = r.tr.scratchImage[h as usize];
                }
            }
        }
        //
        // alphafunc <func>
        //
        else if is!(token, "alphaFunc") {
            token = COM_ParseExt(text, qfalse);
            if *token == 0 {
                ri_printf!(
                    PRINT_WARNING,
                    "WARNING: missing parameter for 'alphaFunc' keyword in shader '%s'\n",
                    r.shaders.shader.name.as_ptr()
                );
                return qfalse;
            }

            atestBits = NameToAFunc(r, token) as c_int;
        }
        //
        // depthFunc <func>
        //
        else if is!(token, "depthfunc") {
            token = COM_ParseExt(text, qfalse);

            if *token == 0 {
                ri_printf!(
                    PRINT_WARNING,
                    "WARNING: missing parameter for 'depthfunc' keyword in shader '%s'\n",
                    r.shaders.shader.name.as_ptr()
                );
                return qfalse;
            }

            if is!(token, "lequal") {
                depthFuncBits = 0;
            } else if is!(token, "equal") {
                depthFuncBits = GLS_DEPTHFUNC_EQUAL as c_int;
            } else {
                ri_printf!(
                    PRINT_WARNING,
                    "WARNING: unknown depthfunc '%s' in shader '%s'\n",
                    token,
                    r.shaders.shader.name.as_ptr()
                );
                continue;
            }
        }
        //
        // detail
        //
        else if is!(token, "detail") {
            (*stage).isDetail = qtrue;
        }
        //
        // blendfunc <srcFactor> <dstFactor>
        // or blendfunc <add|filter|blend>
        //
        else if is!(token, "blendfunc") {
            token = COM_ParseExt(text, qfalse);
            if *token == 0 {
                ri_printf!(
                    PRINT_WARNING,
                    "WARNING: missing parm for blendFunc in shader '%s'\n",
                    r.shaders.shader.name.as_ptr()
                );
                continue;
            }
            // check for "simple" blends first
            if is!(token, "add") {
                blendSrcBits = GLS_SRCBLEND_ONE as c_int;
                blendDstBits = GLS_DSTBLEND_ONE as c_int;
            } else if is!(token, "filter") {
                blendSrcBits = GLS_SRCBLEND_DST_COLOR as c_int;
                blendDstBits = GLS_DSTBLEND_ZERO as c_int;
            } else if is!(token, "blend") {
                blendSrcBits = GLS_SRCBLEND_SRC_ALPHA as c_int;
                blendDstBits = GLS_DSTBLEND_ONE_MINUS_SRC_ALPHA as c_int;
            } else {
                // complex double blends
                blendSrcBits = NameToSrcBlendMode(r, token);

                token = COM_ParseExt(text, qfalse);
                if *token == 0 {
                    ri_printf!(
                        PRINT_WARNING,
                        "WARNING: missing parm for blendFunc in shader '%s'\n",
                        r.shaders.shader.name.as_ptr()
                    );
                    continue;
                }
                blendDstBits = NameToDstBlendMode(r, token);
            }

            // clear depth mask for blended surfaces
            if depthMaskExplicit == 0 {
                depthMaskBits = 0;
            }
        }
        //
        // rgbGen
        //
        else if is!(token, "rgbGen") {
            token = COM_ParseExt(text, qfalse);
            if *token == 0 {
                ri_printf!(
                    PRINT_WARNING,
                    "WARNING: missing parameters for rgbGen in shader '%s'\n",
                    r.shaders.shader.name.as_ptr()
                );
                continue;
            }

            if is!(token, "wave") {
                ParseWaveForm(r, text, &mut (*stage).rgbWave);
                (*stage).rgbGen = CGEN_WAVEFORM;
            } else if is!(token, "const") {
                // (uninitialised in the C if ParseVector fails)
                let mut color: vec3_t = [0.0; 3];

                ParseVector(r, text, 3, color.as_mut_ptr());
                (*stage).constantColor[0] = c_ftoi(255.0f32 * color[0]) as byte;
                (*stage).constantColor[1] = c_ftoi(255.0f32 * color[1]) as byte;
                (*stage).constantColor[2] = c_ftoi(255.0f32 * color[2]) as byte;

                (*stage).rgbGen = CGEN_CONST;
            } else if is!(token, "identity") {
                (*stage).rgbGen = CGEN_IDENTITY;
            } else if is!(token, "identityLighting") {
                (*stage).rgbGen = CGEN_IDENTITY_LIGHTING;
            } else if is!(token, "entity") {
                (*stage).rgbGen = CGEN_ENTITY;
            } else if is!(token, "oneMinusEntity") {
                (*stage).rgbGen = CGEN_ONE_MINUS_ENTITY;
            } else if is!(token, "vertex") {
                (*stage).rgbGen = CGEN_VERTEX;
                if (*stage).alphaGen == 0 {
                    (*stage).alphaGen = AGEN_VERTEX;
                }
            } else if is!(token, "exactVertex") {
                (*stage).rgbGen = CGEN_EXACT_VERTEX;
            } else if is!(token, "lightingDiffuse") {
                (*stage).rgbGen = CGEN_LIGHTING_DIFFUSE;
            } else if is!(token, "oneMinusVertex") {
                (*stage).rgbGen = CGEN_ONE_MINUS_VERTEX;
            } else {
                ri_printf!(
                    PRINT_WARNING,
                    "WARNING: unknown rgbGen parameter '%s' in shader '%s'\n",
                    token,
                    r.shaders.shader.name.as_ptr()
                );
                continue;
            }
        }
        //
        // alphaGen
        //
        else if is!(token, "alphaGen") {
            token = COM_ParseExt(text, qfalse);
            if *token == 0 {
                ri_printf!(
                    PRINT_WARNING,
                    "WARNING: missing parameters for alphaGen in shader '%s'\n",
                    r.shaders.shader.name.as_ptr()
                );
                continue;
            }

            if is!(token, "wave") {
                ParseWaveForm(r, text, &mut (*stage).alphaWave);
                (*stage).alphaGen = AGEN_WAVEFORM;
            } else if is!(token, "const") {
                token = COM_ParseExt(text, qfalse);
                (*stage).constantColor[3] = c_dtoi(255.0 * atof(token)) as byte;
                (*stage).alphaGen = AGEN_CONST;
            } else if is!(token, "identity") {
                (*stage).alphaGen = AGEN_IDENTITY;
            } else if is!(token, "entity") {
                (*stage).alphaGen = AGEN_ENTITY;
            } else if is!(token, "oneMinusEntity") {
                (*stage).alphaGen = AGEN_ONE_MINUS_ENTITY;
            } else if is!(token, "vertex") {
                (*stage).alphaGen = AGEN_VERTEX;
            } else if is!(token, "lightingSpecular") {
                (*stage).alphaGen = AGEN_LIGHTING_SPECULAR;
            } else if is!(token, "oneMinusVertex") {
                (*stage).alphaGen = AGEN_ONE_MINUS_VERTEX;
            } else if is!(token, "portal") {
                (*stage).alphaGen = AGEN_PORTAL;
                token = COM_ParseExt(text, qfalse);
                if *token == 0 {
                    r.shaders.shader.portalRange = 256.0;
                    ri_printf!(
                        PRINT_WARNING,
                        "WARNING: missing range parameter for alphaGen portal in shader '%s', defaulting to 256\n",
                        r.shaders.shader.name.as_ptr()
                    );
                } else {
                    r.shaders.shader.portalRange = atof(token) as f32;
                }
            } else {
                ri_printf!(
                    PRINT_WARNING,
                    "WARNING: unknown alphaGen parameter '%s' in shader '%s'\n",
                    token,
                    r.shaders.shader.name.as_ptr()
                );
                continue;
            }
        }
        //
        // tcGen <function>
        //
        else if is!(token, "texgen") || is!(token, "tcGen") {
            token = COM_ParseExt(text, qfalse);
            if *token == 0 {
                ri_printf!(
                    PRINT_WARNING,
                    "WARNING: missing texgen parm in shader '%s'\n",
                    r.shaders.shader.name.as_ptr()
                );
                continue;
            }

            if is!(token, "environment") {
                (*stage).bundle[0].tcGen = TCGEN_ENVIRONMENT_MAPPED;
            } else if is!(token, "lightmap") {
                (*stage).bundle[0].tcGen = TCGEN_LIGHTMAP;
            } else if is!(token, "texture") || is!(token, "base") {
                (*stage).bundle[0].tcGen = TCGEN_TEXTURE;
            } else if is!(token, "vector") {
                ParseVector(r, text, 3, (*stage).bundle[0].tcGenVectors[0].as_mut_ptr());
                ParseVector(r, text, 3, (*stage).bundle[0].tcGenVectors[1].as_mut_ptr());

                (*stage).bundle[0].tcGen = TCGEN_VECTOR;
            } else {
                ri_printf!(
                    PRINT_WARNING,
                    "WARNING: unknown texgen parm in shader '%s'\n",
                    r.shaders.shader.name.as_ptr()
                );
            }
        }
        //
        // tcMod <type> <...>
        //
        else if is!(token, "tcMod") {
            let mut buffer = [0 as c_char; 1024];

            loop {
                token = COM_ParseExt(text, qfalse);
                if *token == 0 {
                    break;
                }
                // (unbounded strcat in the C)
                strcat_bounded(buffer.as_mut_ptr(), token, buffer.len());
                strcat_bounded(buffer.as_mut_ptr(), cs!(" "), buffer.len());
            }

            ParseTexMod(r, buffer.as_mut_ptr(), stage);

            continue;
        }
        //
        // depthmask
        //
        else if is!(token, "depthwrite") {
            depthMaskBits = GLS_DEPTHMASK_TRUE as c_int;
            depthMaskExplicit = qtrue;

            continue;
        } else {
            ri_printf!(
                PRINT_WARNING,
                "WARNING: unknown parameter '%s' in shader '%s'\n",
                token,
                r.shaders.shader.name.as_ptr()
            );
            return qfalse;
        }
    }

    //
    // if cgen isn't explicitly specified, use either identity or identitylighting
    //
    if (*stage).rgbGen == CGEN_BAD {
        if blendSrcBits == 0
            || blendSrcBits == GLS_SRCBLEND_ONE as c_int
            || blendSrcBits == GLS_SRCBLEND_SRC_ALPHA as c_int
        {
            (*stage).rgbGen = CGEN_IDENTITY_LIGHTING;
        } else {
            (*stage).rgbGen = CGEN_IDENTITY;
        }
    }

    //
    // implicitly assume that a GL_ONE GL_ZERO blend mask disables blending
    //
    if (blendSrcBits == GLS_SRCBLEND_ONE as c_int) && (blendDstBits == GLS_DSTBLEND_ZERO as c_int) {
        blendSrcBits = 0;
        blendDstBits = 0;
        depthMaskBits = GLS_DEPTHMASK_TRUE as c_int;
    }

    // decide which agens we can skip
    if (*stage).alphaGen == CGEN_IDENTITY {
        if (*stage).rgbGen == CGEN_IDENTITY || (*stage).rgbGen == CGEN_LIGHTING_DIFFUSE {
            (*stage).alphaGen = AGEN_SKIP;
        }
    }

    //
    // compute state bits
    //
    (*stage).stateBits = (depthMaskBits | blendSrcBits | blendDstBits | atestBits | depthFuncBits) as c_uint;

    qtrue
}

/// ParseDeform
///
/// deformVertexes wave <spread> <waveform> <base> <amplitude> <phase> <frequency>
/// deformVertexes normal <frequency> <amplitude>
/// deformVertexes move <vector> <waveform> <base> <amplitude> <phase> <frequency>
/// deformVertexes bulge <bulgeWidth> <bulgeHeight> <bulgeSpeed>
/// deformVertexes projectionShadow
/// deformVertexes autoSprite
/// deformVertexes autoSprite2
/// deformVertexes text[0-7]
unsafe fn ParseDeform(r: &mut Renderer, text: *mut *mut c_char) {
    let mut token = next_or_return!(r, text, "WARNING: missing deform parm in shader '%s'\n");

    if r.shaders.shader.numDeforms == MAX_SHADER_DEFORMS {
        ri_printf!(PRINT_WARNING, "WARNING: MAX_SHADER_DEFORMS in '%s'\n", r.shaders.shader.name.as_ptr());
        return;
    }

    let ds: *mut deformStage_t = &mut r.shaders.shader.deforms[r.shaders.shader.numDeforms as usize];
    r.shaders.shader.numDeforms += 1;

    if is!(token, "projectionShadow") {
        (*ds).deformation = DEFORM_PROJECTION_SHADOW;
        return;
    }

    if is!(token, "autosprite") {
        (*ds).deformation = DEFORM_AUTOSPRITE;
        return;
    }

    if is!(token, "autosprite2") {
        (*ds).deformation = DEFORM_AUTOSPRITE2;
        return;
    }

    if Q_stricmpn(token, cs!("text"), 4) == 0 {
        let mut n: c_int = *token.add(4) as c_int - b'0' as c_int;
        if !(0..=7).contains(&n) {
            n = 0;
        }
        (*ds).deformation = (DEFORM_TEXT0 as c_int + n) as deform_t;
        return;
    }

    if is!(token, "bulge") {
        token = next_or_return!(r, text, "WARNING: missing deformVertexes bulge parm in shader '%s'\n");
        (*ds).bulgeWidth = atof(token) as f32;

        token = next_or_return!(r, text, "WARNING: missing deformVertexes bulge parm in shader '%s'\n");
        (*ds).bulgeHeight = atof(token) as f32;

        token = next_or_return!(r, text, "WARNING: missing deformVertexes bulge parm in shader '%s'\n");
        (*ds).bulgeSpeed = atof(token) as f32;

        (*ds).deformation = DEFORM_BULGE;
        return;
    }

    if is!(token, "wave") {
        token = next_or_return!(r, text, "WARNING: missing deformVertexes parm in shader '%s'\n");

        if atof(token) != 0.0 {
            (*ds).deformationSpread = (1.0f64 / atof(token)) as f32;
        } else {
            (*ds).deformationSpread = 100.0f32;
            ri_printf!(
                PRINT_WARNING,
                "WARNING: illegal div value of 0 in deformVertexes command for shader '%s'\n",
                r.shaders.shader.name.as_ptr()
            );
        }

        ParseWaveForm(r, text, &mut (*ds).deformationWave);
        (*ds).deformation = DEFORM_WAVE;
        return;
    }

    if is!(token, "normal") {
        token = next_or_return!(r, text, "WARNING: missing deformVertexes parm in shader '%s'\n");
        (*ds).deformationWave.amplitude = atof(token) as f32;

        token = next_or_return!(r, text, "WARNING: missing deformVertexes parm in shader '%s'\n");
        (*ds).deformationWave.frequency = atof(token) as f32;

        (*ds).deformation = DEFORM_NORMALS;
        return;
    }

    if is!(token, "move") {
        for i in 0..3 {
            token = next_or_return!(r, text, "WARNING: missing deformVertexes parm in shader '%s'\n");
            (*ds).moveVector[i] = atof(token) as f32;
        }

        ParseWaveForm(r, text, &mut (*ds).deformationWave);
        (*ds).deformation = DEFORM_MOVE;
        return;
    }

    ri_printf!(
        PRINT_WARNING,
        "WARNING: unknown deformVertexes subtype '%s' found in shader '%s'\n",
        token,
        r.shaders.shader.name.as_ptr()
    );
}

/// skyParms <outerbox> <cloudheight> <innerbox>
unsafe fn ParseSkyParms(r: &mut Renderer, text: *mut *mut c_char) {
    static suf: [&[u8; 3]; 6] = [b"rt\0", b"bk\0", b"lf\0", b"ft\0", b"up\0", b"dn\0"];
    let mut pathname = [0 as c_char; MAX_QPATH as usize];

    // outerbox
    let mut token = next_or_return!(r, text, "WARNING: 'skyParms' missing parameter in shader '%s'\n");
    if strcmp(token, cs!("-")) != 0 {
        for i in 0..6 {
            com_sprintf!(
                pathname.as_mut_ptr(),
                pathname.len() as c_int,
                cs!("%s_%s.tga"),
                token,
                suf[i].as_ptr() as *const c_char,
            );
            r.shaders.shader.sky.outerbox[i] = R_FindImageFile(r, pathname.as_ptr(), qtrue, qtrue, GL_CLAMP as c_int);
            if r.shaders.shader.sky.outerbox[i].is_null() {
                r.shaders.shader.sky.outerbox[i] = r.tr.defaultImage;
            }
        }
    }

    // cloudheight
    token = next_or_return!(r, text, "WARNING: 'skyParms' missing parameter in shader '%s'\n");
    r.shaders.shader.sky.cloudHeight = atof(token) as f32;
    if r.shaders.shader.sky.cloudHeight == 0.0 {
        r.shaders.shader.sky.cloudHeight = 512.0;
    }
    R_InitSkyTexCoords(r, r.shaders.shader.sky.cloudHeight);

    // innerbox
    token = next_or_return!(r, text, "WARNING: 'skyParms' missing parameter in shader '%s'\n");
    if strcmp(token, cs!("-")) != 0 {
        for i in 0..6 {
            com_sprintf!(
                pathname.as_mut_ptr(),
                pathname.len() as c_int,
                cs!("%s_%s.tga"),
                token,
                suf[i].as_ptr() as *const c_char,
            );
            r.shaders.shader.sky.innerbox[i] = R_FindImageFile(r, pathname.as_ptr(), qtrue, qtrue, GL_REPEAT as c_int);
            if r.shaders.shader.sky.innerbox[i].is_null() {
                r.shaders.shader.sky.innerbox[i] = r.tr.defaultImage;
            }
        }
    }

    r.shaders.shader.isSky = qtrue;
}

pub(crate) unsafe fn ParseSort(r: &mut Renderer, text: *mut *mut c_char) {
    let token = next_or_return!(r, text, "WARNING: missing sort parameter in shader '%s'\n");

    if is!(token, "portal") {
        r.shaders.shader.sort = SS_PORTAL as f32;
    } else if is!(token, "sky") {
        r.shaders.shader.sort = SS_ENVIRONMENT as f32;
    } else if is!(token, "opaque") {
        r.shaders.shader.sort = SS_OPAQUE as f32;
    } else if is!(token, "decal") {
        r.shaders.shader.sort = SS_DECAL as f32;
    } else if is!(token, "seeThrough") {
        r.shaders.shader.sort = SS_SEE_THROUGH as f32;
    } else if is!(token, "banner") {
        r.shaders.shader.sort = SS_BANNER as f32;
    } else if is!(token, "additive") {
        r.shaders.shader.sort = SS_BLEND1 as f32;
    } else if is!(token, "nearest") {
        r.shaders.shader.sort = SS_NEAREST as f32;
    } else if is!(token, "underwater") {
        r.shaders.shader.sort = SS_UNDERWATER as f32;
    } else {
        r.shaders.shader.sort = atof(token) as f32;
    }
}

// this table is also present in q3map

macro_rules! ip {
    ($name:literal, $clear:expr, $surf:expr, $contents:expr) => {
        infoParm_t {
            name: concat!($name, "\0").as_ptr() as *mut c_char,
            clearSolid: $clear,
            surfaceFlags: $surf as c_int,
            contents: $contents as c_int,
        }
    };
}

pub(crate) const infoParms: [infoParm_t; 32] = [
    // server relevant contents
    ip!("water", 1, 0, CONTENTS_WATER),
    ip!("slime", 1, 0, CONTENTS_SLIME), // mildly damaging
    ip!("lava", 1, 0, CONTENTS_LAVA),   // very damaging
    ip!("playerclip", 1, 0, CONTENTS_PLAYERCLIP),
    ip!("monsterclip", 1, 0, CONTENTS_MONSTERCLIP),
    ip!("nodrop", 1, 0, CONTENTS_NODROP), // don't drop items or leave bodies (death fog, lava, etc)
    ip!("nonsolid", 1, SURF_NONSOLID, 0), // clears the solid flag
    // utility relevant attributes
    ip!("origin", 1, 0, CONTENTS_ORIGIN),               // center of rotating brushes
    ip!("trans", 0, 0, CONTENTS_TRANSLUCENT),           // don't eat contained surfaces
    ip!("detail", 0, 0, CONTENTS_DETAIL),               // don't include in structural bsp
    ip!("structural", 0, 0, CONTENTS_STRUCTURAL),       // force into structural bsp even if trnas
    ip!("areaportal", 1, 0, CONTENTS_AREAPORTAL),       // divides areas
    ip!("clusterportal", 1, 0, CONTENTS_CLUSTERPORTAL), // for bots
    ip!("donotenter", 1, 0, CONTENTS_DONOTENTER),       // for bots
    ip!("fog", 1, 0, CONTENTS_FOG),                     // carves surfaces entering
    ip!("sky", 0, SURF_SKY, 0),                         // emit light from an environment map
    ip!("lightfilter", 0, SURF_LIGHTFILTER, 0),         // filter light going through it
    ip!("alphashadow", 0, SURF_ALPHASHADOW, 0),         // test light on a per-pixel basis
    ip!("hint", 0, SURF_HINT, 0),                       // use as a primary splitter
    // server attributes
    ip!("slick", 0, SURF_SLICK, 0),
    ip!("noimpact", 0, SURF_NOIMPACT, 0), // don't make impact explosions or marks
    ip!("nomarks", 0, SURF_NOMARKS, 0),   // don't make impact marks, but still explode
    ip!("ladder", 0, SURF_LADDER, 0),
    ip!("nodamage", 0, SURF_NODAMAGE, 0),
    ip!("metalsteps", 0, SURF_METALSTEPS, 0),
    ip!("flesh", 0, SURF_FLESH, 0),
    ip!("nosteps", 0, SURF_NOSTEPS, 0),
    // drawsurf attributes
    ip!("nodraw", 0, SURF_NODRAW, 0), // don't generate a drawsurface (or a lightmap)
    ip!("pointlight", 0, SURF_POINTLIGHT, 0), // sample lighting at vertexes
    ip!("nolightmap", 0, SURF_NOLIGHTMAP, 0), // don't generate a lightmap
    ip!("nodlight", 0, SURF_NODLIGHT, 0), // don't ever add dynamic lights
    ip!("dust", 0, SURF_DUST, 0),     // leave a dust trail when walking on this surface
];

/// surfaceparm <name>
unsafe fn ParseSurfaceParm(r: &mut Renderer, text: *mut *mut c_char) {
    let numInfoParms = infoParms.len();

    let token = COM_ParseExt(text, qfalse);
    for i in 0..numInfoParms {
        if Q_stricmp(token, infoParms[i].name) == 0 {
            r.shaders.shader.surfaceFlags |= infoParms[i].surfaceFlags;
            r.shaders.shader.contentFlags |= infoParms[i].contents;
            break;
        }
    }
}

/// The current text pointer is at the explicit text definition of the
/// shader. Parse it into the global shader variable. Later functions
/// will optimize it.
unsafe fn ParseShader(r: &mut Renderer, text: *mut *mut c_char) -> qboolean {
    let mut token: *mut c_char;
    let mut s: c_int = 0;

    token = COM_ParseExt(text, qtrue);
    if *token != b'{' as c_char {
        ri_printf!(
            PRINT_WARNING,
            "WARNING: expecting '{', found '%s' instead in shader '%s'\n",
            token,
            r.shaders.shader.name.as_ptr()
        );
        return qfalse;
    }

    loop {
        token = COM_ParseExt(text, qtrue);
        if *token == 0 {
            ri_printf!(PRINT_WARNING, "WARNING: no concluding '}' in shader %s\n", r.shaders.shader.name.as_ptr());
            return qfalse;
        }

        // end of shader definition
        if *token == b'}' as c_char {
            break;
        }
        // stage definition
        else if *token == b'{' as c_char {
            // (no bound in the C: it writes past stages[])
            if s >= MAX_SHADER_STAGES {
                ri_printf!(PRINT_WARNING, "WARNING: too many stages in shader %s\n", r.shaders.shader.name.as_ptr());
                return qfalse;
            }
            let stage = addr_of_mut!(r.shaders.stages[s as usize]);
            if ParseStage(r, stage, text) == 0 {
                return qfalse;
            }
            r.shaders.stages[s as usize].active = qtrue;
            s += 1;
            continue;
        }
        // skip stuff that only the QuakeEdRadient needs
        else if Q_stricmpn(token, cs!("qer"), 3) == 0 {
            SkipRestOfLine(text);
            continue;
        }
        // sun parms
        else if is!(token, "q3map_sun") {
            let mut a: f32;
            let mut b: f32;

            token = COM_ParseExt(text, qfalse);
            r.tr.sunLight[0] = atof(token) as f32;
            token = COM_ParseExt(text, qfalse);
            r.tr.sunLight[1] = atof(token) as f32;
            token = COM_ParseExt(text, qfalse);
            r.tr.sunLight[2] = atof(token) as f32;

            VectorNormalize(r.tr.sunLight.as_mut_ptr());

            token = COM_ParseExt(text, qfalse);
            a = atof(token) as f32;
            VectorScale(addr_of_mut!(r.tr.sunLight), a, addr_of_mut!(r.tr.sunLight));

            token = COM_ParseExt(text, qfalse);
            a = atof(token) as f32;
            a = ((a / 180.0f32) as f64 * M_PI) as f32;

            token = COM_ParseExt(text, qfalse);
            b = atof(token) as f32;
            b = ((b / 180.0f32) as f64 * M_PI) as f32;

            r.tr.sunDirection[0] = ((a as f64).cos() * (b as f64).cos()) as f32;
            r.tr.sunDirection[1] = ((a as f64).sin() * (b as f64).cos()) as f32;
            r.tr.sunDirection[2] = (b as f64).sin() as f32;
        } else if is!(token, "deformVertexes") {
            ParseDeform(r, text);
            continue;
        } else if is!(token, "tesssize") {
            SkipRestOfLine(text);
            continue;
        } else if is!(token, "clampTime") {
            token = COM_ParseExt(text, qfalse);
            if *token != 0 {
                r.shaders.shader.clampTime = atof(token) as f32;
            }
        }
        // skip stuff that only the q3map needs
        else if Q_stricmpn(token, cs!("q3map"), 5) == 0 {
            SkipRestOfLine(text);
            continue;
        }
        // skip stuff that only q3map or the server needs
        else if is!(token, "surfaceParm") {
            ParseSurfaceParm(r, text);
            continue;
        }
        // no mip maps
        else if is!(token, "nomipmaps") {
            r.shaders.shader.noMipMaps = qtrue;
            r.shaders.shader.noPicMip = qtrue;
            continue;
        }
        // no picmip adjustment
        else if is!(token, "nopicmip") {
            r.shaders.shader.noPicMip = qtrue;
            continue;
        }
        // polygonOffset
        else if is!(token, "polygonOffset") {
            r.shaders.shader.polygonOffset = qtrue;
            continue;
        }
        // entityMergable, allowing sprite surfaces from multiple entities
        // to be merged into one batch.  This is a savings for smoke
        // puffs and blood, but can't be used for anything where the
        // shader calcs (not the surface function) reference the entity color or scroll
        else if is!(token, "entityMergable") {
            r.shaders.shader.entityMergable = qtrue;
            continue;
        }
        // fogParms
        else if is!(token, "fogParms") {
            let color = r.shaders.shader.fogParms.color.as_mut_ptr();
            if ParseVector(r, text, 3, color) == 0 {
                return qfalse;
            }

            token = COM_ParseExt(text, qfalse);
            if *token == 0 {
                ri_printf!(
                    PRINT_WARNING,
                    "WARNING: missing parm for 'fogParms' keyword in shader '%s'\n",
                    r.shaders.shader.name.as_ptr()
                );
                continue;
            }
            r.shaders.shader.fogParms.depthForOpaque = atof(token) as f32;

            // skip any old gradient directions
            SkipRestOfLine(text);
            continue;
        }
        // portal
        else if is!(token, "portal") {
            r.shaders.shader.sort = SS_PORTAL as f32;
            continue;
        }
        // skyparms <cloudheight> <outerbox> <innerbox>
        else if is!(token, "skyparms") {
            ParseSkyParms(r, text);
            continue;
        }
        // light <value> determines flaring in q3map, not needed here
        else if is!(token, "light") {
            COM_ParseExt(text, qfalse);
            continue;
        }
        // cull <face>
        else if is!(token, "cull") {
            token = COM_ParseExt(text, qfalse);
            if *token == 0 {
                ri_printf!(
                    PRINT_WARNING,
                    "WARNING: missing cull parms in shader '%s'\n",
                    r.shaders.shader.name.as_ptr()
                );
                continue;
            }

            if is!(token, "none") || is!(token, "twosided") || is!(token, "disable") {
                r.shaders.shader.cullType = CT_TWO_SIDED;
            } else if is!(token, "back") || is!(token, "backside") || is!(token, "backsided") {
                r.shaders.shader.cullType = CT_BACK_SIDED;
            } else {
                ri_printf!(
                    PRINT_WARNING,
                    "WARNING: invalid cull parm '%s' in shader '%s'\n",
                    token,
                    r.shaders.shader.name.as_ptr()
                );
            }
            continue;
        }
        // sort
        else if is!(token, "sort") {
            ParseSort(r, text);
            continue;
        } else {
            ri_printf!(
                PRINT_WARNING,
                "WARNING: unknown general shader parameter '%s' in '%s'\n",
                token,
                r.shaders.shader.name.as_ptr()
            );
            return qfalse;
        }
    }

    //
    // ignore shaders that don't have any stages, unless it is a sky or fog
    //
    if s == 0 && r.shaders.shader.isSky == 0 && (r.shaders.shader.contentFlags & CONTENTS_FOG) == 0 {
        return qfalse;
    }

    r.shaders.shader.explicitlyDefined = qtrue;

    qtrue
}

/*
========================================================================================

SHADER OPTIMIZATION AND FOGGING

========================================================================================
*/

/// See if we can use on of the simple fastpath stage functions,
/// otherwise set to the generic stage function
fn ComputeStageIteratorFunc(r: &mut Renderer) {
    r.shaders.shader.optimalStageIteratorFunc = Some(RB_StageIteratorGeneric);

    //
    // see if this should go into the sky path
    //
    if r.shaders.shader.isSky != 0 {
        r.shaders.shader.optimalStageIteratorFunc = Some(RB_StageIteratorSky);
        return;
    }

    if r_ignoreFastPath.get().integer() != 0 {
        return;
    }

    //
    // see if this can go into the vertex lit fast path
    //
    if r.shaders.shader.numUnfoggedPasses == 1 {
        if r.shaders.stages[0].rgbGen == CGEN_LIGHTING_DIFFUSE {
            if r.shaders.stages[0].alphaGen == AGEN_IDENTITY {
                if r.shaders.stages[0].bundle[0].tcGen == TCGEN_TEXTURE {
                    if r.shaders.shader.polygonOffset == 0 {
                        if r.shaders.shader.multitextureEnv == 0 {
                            if r.shaders.shader.numDeforms == 0 {
                                r.shaders.shader.optimalStageIteratorFunc = Some(RB_StageIteratorVertexLitTexture);
                                return;
                            }
                        }
                    }
                }
            }
        }
    }

    //
    // see if this can go into an optimized LM, multitextured path
    //
    if r.shaders.shader.numUnfoggedPasses == 1 {
        if (r.shaders.stages[0].rgbGen == CGEN_IDENTITY) && (r.shaders.stages[0].alphaGen == AGEN_IDENTITY) {
            if r.shaders.stages[0].bundle[0].tcGen == TCGEN_TEXTURE
                && r.shaders.stages[0].bundle[1].tcGen == TCGEN_LIGHTMAP
            {
                if r.shaders.shader.polygonOffset == 0 {
                    if r.shaders.shader.numDeforms == 0 {
                        if r.shaders.shader.multitextureEnv != 0 {
                            r.shaders.shader.optimalStageIteratorFunc = Some(RB_StageIteratorLightmappedMultitexture);
                        }
                    }
                }
            }
        }
    }
}

const fn cl(blendA: u32, blendB: u32, multitextureEnv: u32, multitextureBlend: u32) -> collapse_t {
    collapse_t {
        blendA: blendA as c_int,
        blendB: blendB as c_int,
        multitextureEnv: multitextureEnv as c_int,
        multitextureBlend: multitextureBlend as c_int,
    }
}

static collapse: [collapse_t; 9] = [
    cl(0, GLS_DSTBLEND_SRC_COLOR | GLS_SRCBLEND_ZERO, GL_MODULATE, 0),
    cl(0, GLS_DSTBLEND_ZERO | GLS_SRCBLEND_DST_COLOR, GL_MODULATE, 0),
    cl(
        GLS_DSTBLEND_ZERO | GLS_SRCBLEND_DST_COLOR,
        GLS_DSTBLEND_ZERO | GLS_SRCBLEND_DST_COLOR,
        GL_MODULATE,
        GLS_DSTBLEND_ZERO | GLS_SRCBLEND_DST_COLOR,
    ),
    cl(
        GLS_DSTBLEND_SRC_COLOR | GLS_SRCBLEND_ZERO,
        GLS_DSTBLEND_ZERO | GLS_SRCBLEND_DST_COLOR,
        GL_MODULATE,
        GLS_DSTBLEND_ZERO | GLS_SRCBLEND_DST_COLOR,
    ),
    cl(
        GLS_DSTBLEND_ZERO | GLS_SRCBLEND_DST_COLOR,
        GLS_DSTBLEND_SRC_COLOR | GLS_SRCBLEND_ZERO,
        GL_MODULATE,
        GLS_DSTBLEND_ZERO | GLS_SRCBLEND_DST_COLOR,
    ),
    cl(
        GLS_DSTBLEND_SRC_COLOR | GLS_SRCBLEND_ZERO,
        GLS_DSTBLEND_SRC_COLOR | GLS_SRCBLEND_ZERO,
        GL_MODULATE,
        GLS_DSTBLEND_ZERO | GLS_SRCBLEND_DST_COLOR,
    ),
    cl(0, GLS_DSTBLEND_ONE | GLS_SRCBLEND_ONE, GL_ADD, 0),
    cl(
        GLS_DSTBLEND_ONE | GLS_SRCBLEND_ONE,
        GLS_DSTBLEND_ONE | GLS_SRCBLEND_ONE,
        GL_ADD,
        GLS_DSTBLEND_ONE | GLS_SRCBLEND_ONE,
    ),
    collapse_t { blendA: -1, blendB: 0, multitextureEnv: 0, multitextureBlend: 0 },
];

/// Attempt to combine two stages into a single multitexture stage
/// FIXME: I think modulated add + modulated add collapses incorrectly
unsafe fn CollapseMultitexture(r: &mut Renderer) -> qboolean {
    let mut abits: c_int;
    let mut bbits: c_int;
    let mut i: usize;

    if !qgl().multitexture() {
        return qfalse;
    }

    // make sure both stages are active
    if r.shaders.stages[0].active == 0 || r.shaders.stages[1].active == 0 {
        return qfalse;
    }

    abits = r.shaders.stages[0].stateBits as c_int;
    bbits = r.shaders.stages[1].stateBits as c_int;

    // make sure that both stages have identical state other than blend modes
    let others = !((GLS_DSTBLEND_BITS | GLS_SRCBLEND_BITS | GLS_DEPTHMASK_TRUE) as c_int);
    if (abits & others) != (bbits & others) {
        return qfalse;
    }

    abits &= (GLS_DSTBLEND_BITS | GLS_SRCBLEND_BITS) as c_int;
    bbits &= (GLS_DSTBLEND_BITS | GLS_SRCBLEND_BITS) as c_int;

    // search for a valid multitexture blend function
    i = 0;
    while collapse[i].blendA != -1 {
        if abits == collapse[i].blendA && bbits == collapse[i].blendB {
            break;
        }
        i += 1;
    }

    // nothing found
    if collapse[i].blendA == -1 {
        return qfalse;
    }

    // GL_ADD is a separate extension
    if collapse[i].multitextureEnv == GL_ADD as c_int && glConfig.textureEnvAddAvailable == 0 {
        return qfalse;
    }

    // make sure waveforms have identical parameters
    if (r.shaders.stages[0].rgbGen != r.shaders.stages[1].rgbGen)
        || (r.shaders.stages[0].alphaGen != r.shaders.stages[1].alphaGen)
    {
        return qfalse;
    }

    // an add collapse can only have identity colors
    if collapse[i].multitextureEnv == GL_ADD as c_int && r.shaders.stages[0].rgbGen != CGEN_IDENTITY {
        return qfalse;
    }

    if r.shaders.stages[0].rgbGen == CGEN_WAVEFORM {
        if memcmp(
            addr_of!(r.shaders.stages[0].rgbWave) as *const c_void,
            addr_of!(r.shaders.stages[1].rgbWave) as *const c_void,
            size_of::<waveForm_t>(),
        ) != 0
        {
            return qfalse;
        }
    }
    if r.shaders.stages[0].alphaGen == CGEN_WAVEFORM {
        if memcmp(
            addr_of!(r.shaders.stages[0].alphaWave) as *const c_void,
            addr_of!(r.shaders.stages[1].alphaWave) as *const c_void,
            size_of::<waveForm_t>(),
        ) != 0
        {
            return qfalse;
        }
    }

    // make sure that lightmaps are in bundle 1 for 3dfx
    if r.shaders.stages[0].bundle[0].isLightmap != 0 {
        let tmpBundle: textureBundle_t = r.shaders.stages[0].bundle[0];
        r.shaders.stages[0].bundle[0] = r.shaders.stages[1].bundle[0];
        r.shaders.stages[0].bundle[1] = tmpBundle;
    } else {
        r.shaders.stages[0].bundle[1] = r.shaders.stages[1].bundle[0];
    }

    // set the new blend state bits
    r.shaders.shader.multitextureEnv = collapse[i].multitextureEnv;
    r.shaders.stages[0].stateBits &= !(GLS_DSTBLEND_BITS | GLS_SRCBLEND_BITS);
    r.shaders.stages[0].stateBits |= collapse[i].multitextureBlend as c_uint;

    //
    // move down subsequent shaders
    //
    std::ptr::copy(addr_of!(r.shaders.stages[2]), addr_of_mut!(r.shaders.stages[1]), MAX_SHADER_STAGES as usize - 2);
    memzero(addr_of_mut!(r.shaders.stages[MAX_SHADER_STAGES as usize - 1]));

    qtrue
}

/// FixRenderCommandList
/// https://zerowing.idsoftware.com/bugzilla/show_bug.cgi?id=493
/// Arnout: this is a nasty issue. Shaders can be registered after drawsurfaces are generated
/// but before the frame is rendered. This will, for the duration of one frame, cause drawsurfaces
/// to be rendered with bad shaders. To fix this, need to go through all render commands and fix
/// sortedIndex.
unsafe fn FixRenderCommandList(r: &mut Renderer, newShader: c_int) {
    // &backEndData[0]->commands, as the C computes it
    let cmdList = (r.backEndData[0] as *mut u8).wrapping_add(std::mem::offset_of!(backEndData_t, commands))
        as *mut renderCommandList_t;

    if !cmdList.is_null() {
        let base = addr_of_mut!((*cmdList).cmds) as *mut u8;
        let end = MAX_RENDER_COMMANDS as usize;
        let mut off: usize = 0;

        loop {
            // (the C has no bound: stop at the end of the buffer)
            if off + size_of::<c_int>() > end {
                return;
            }
            let curCmd = base.add(off);
            match std::ptr::read_unaligned(curCmd as *const c_int) as c_uint {
                RC_SET_COLOR => {
                    off += size_of::<setColorCommand_t>();
                }
                RC_STRETCH_PIC => {
                    off += size_of::<stretchPicCommand_t>();
                }
                RC_DRAW_SURFS => {
                    if off + size_of::<drawSurfsCommand_t>() > end {
                        return;
                    }
                    let ds_cmd = curCmd as *const drawSurfsCommand_t;
                    let mut entityNum: c_int = 0;
                    let mut shader_: *mut shader_t = null_mut();
                    let mut fogNum: c_int = 0;
                    let mut dlightMap: c_int = 0;
                    let mut sortedIndex: c_int;

                    let mut drawSurf = std::ptr::read_unaligned(addr_of!((*ds_cmd).drawSurfs));
                    let numDrawSurfs = std::ptr::read_unaligned(addr_of!((*ds_cmd).numDrawSurfs));
                    let mut i: c_int = 0;
                    while i < numDrawSurfs {
                        R_DecomposeSort(r, (*drawSurf).sort, &mut entityNum, &mut shader_, &mut fogNum, &mut dlightMap);
                        sortedIndex =
                            (((*drawSurf).sort >> QSORT_SHADERNUM_SHIFT) & (MAX_SHADERS as c_uint - 1)) as c_int;
                        if sortedIndex >= newShader {
                            sortedIndex += 1;
                            (*drawSurf).sort = ((sortedIndex << QSORT_SHADERNUM_SHIFT)
                                | entityNum
                                | (fogNum << QSORT_FOGNUM_SHIFT)
                                | dlightMap) as c_uint;
                        }
                        i += 1;
                        drawSurf = drawSurf.add(1);
                    }
                    off += size_of::<drawSurfsCommand_t>();
                }
                RC_DRAW_BUFFER => {
                    off += size_of::<drawBufferCommand_t>();
                }
                RC_SWAP_BUFFERS => {
                    off += size_of::<swapBuffersCommand_t>();
                }
                _ => {
                    // RC_END_OF_LIST
                    return;
                }
            }
        }
    }
}

/// Positions the most recently created shader in the tr.sortedShaders[]
/// array so that the shader->sort key is sorted reletive to the other
/// shaders.
///
/// Sets shader->sortedIndex
unsafe fn SortNewShader(r: &mut Renderer) {
    let mut i: c_int;

    let newShader = r.tr.shaders[(r.tr.numShaders - 1) as usize];
    let sort = (*newShader).sort;

    i = r.tr.numShaders - 2;
    while i >= 0 {
        if (*r.tr.sortedShaders[i as usize]).sort <= sort {
            break;
        }
        r.tr.sortedShaders[(i + 1) as usize] = r.tr.sortedShaders[i as usize];
        (*r.tr.sortedShaders[(i + 1) as usize]).sortedIndex += 1;
        i -= 1;
    }

    // Arnout: fix rendercommandlist
    // https://zerowing.idsoftware.com/bugzilla/show_bug.cgi?id=493
    FixRenderCommandList(r, i + 1);

    (*newShader).sortedIndex = i + 1;
    r.tr.sortedShaders[(i + 1) as usize] = newShader;
}

unsafe fn GeneratePermanentShader(r: &mut Renderer) -> *mut shader_t {
    if r.tr.numShaders == MAX_SHADERS {
        ri_printf!(PRINT_WARNING, "WARNING: GeneratePermanentShader - MAX_SHADERS hit\n");
        return r.tr.defaultShader;
    }

    let newShader = ri!(Hunk_Alloc(size_of::<shader_t>() as c_int, h_low)) as *mut shader_t;

    *newShader = r.shaders.shader;

    if r.shaders.shader.sort <= SS_OPAQUE as f32 {
        (*newShader).fogPass = FP_EQUAL;
    } else if r.shaders.shader.contentFlags & CONTENTS_FOG != 0 {
        (*newShader).fogPass = FP_LE;
    }

    r.tr.shaders[r.tr.numShaders as usize] = newShader;
    (*newShader).index = r.tr.numShaders;

    r.tr.sortedShaders[r.tr.numShaders as usize] = newShader;
    (*newShader).sortedIndex = r.tr.numShaders;

    r.tr.numShaders += 1;

    let mut i: c_int = 0;
    while i < (*newShader).numUnfoggedPasses {
        if r.shaders.stages[i as usize].active == 0 {
            break;
        }
        (*newShader).stages[i as usize] =
            ri!(Hunk_Alloc(size_of::<shaderStage_t>() as c_int, h_low)) as *mut shaderStage_t;
        *(*newShader).stages[i as usize] = r.shaders.stages[i as usize];

        for b in 0..NUM_TEXTURE_BUNDLES as usize {
            let st = (*newShader).stages[i as usize];
            let size = (*st).bundle[b].numTexMods * size_of::<texModInfo_t>() as c_int;
            (*st).bundle[b].texMods = ri!(Hunk_Alloc(size, h_low)) as *mut texModInfo_t;
            Com_Memcpy(
                (*st).bundle[b].texMods as *mut c_void,
                r.shaders.stages[i as usize].bundle[b].texMods as *const c_void,
                size as usize,
            );
        }
        i += 1;
    }

    SortNewShader(r);

    let hash = generateHashValue((*newShader).name.as_ptr(), FILE_HASH_SIZE);
    (*newShader).next = r.shaders.hashTable[hash as usize];
    r.shaders.hashTable[hash as usize] = newShader;

    newShader
}

/// If vertex lighting is enabled, only render a single
/// pass, trying to guess which is the correct one to best aproximate
/// what it is supposed to look like.
unsafe fn VertexLightingCollapse(r: &mut Renderer) {
    let mut rank: c_int;

    // if we aren't opaque, just use the first pass
    if r.shaders.shader.sort == SS_OPAQUE as f32 {
        // pick the best texture for the single pass
        let mut bestStage: *mut shaderStage_t = addr_of_mut!(r.shaders.stages[0]);
        let mut bestImageRank: c_int = -999999;

        for stage in 0..MAX_SHADER_STAGES as usize {
            let pStage: *mut shaderStage_t = addr_of_mut!(r.shaders.stages[stage]);

            if (*pStage).active == 0 {
                break;
            }
            rank = 0;

            if (*pStage).bundle[0].isLightmap != 0 {
                rank -= 100;
            }
            if (*pStage).bundle[0].tcGen != TCGEN_TEXTURE {
                rank -= 5;
            }
            if (*pStage).bundle[0].numTexMods != 0 {
                rank -= 5;
            }
            if (*pStage).rgbGen != CGEN_IDENTITY && (*pStage).rgbGen != CGEN_IDENTITY_LIGHTING {
                rank -= 3;
            }

            if rank > bestImageRank {
                bestImageRank = rank;
                bestStage = pStage;
            }
        }

        r.shaders.stages[0].bundle[0] = (*bestStage).bundle[0];
        r.shaders.stages[0].stateBits &= !(GLS_DSTBLEND_BITS | GLS_SRCBLEND_BITS);
        r.shaders.stages[0].stateBits |= GLS_DEPTHMASK_TRUE;
        if r.shaders.shader.lightmapIndex == LIGHTMAP_NONE {
            r.shaders.stages[0].rgbGen = CGEN_LIGHTING_DIFFUSE;
        } else {
            r.shaders.stages[0].rgbGen = CGEN_EXACT_VERTEX;
        }
        r.shaders.stages[0].alphaGen = AGEN_SKIP;
    } else {
        // don't use a lightmap (tesla coils)
        if r.shaders.stages[0].bundle[0].isLightmap != 0 {
            r.shaders.stages[0] = r.shaders.stages[1];
        }

        // if we were in a cross-fade cgen, hack it to normal
        if r.shaders.stages[0].rgbGen == CGEN_ONE_MINUS_ENTITY || r.shaders.stages[1].rgbGen == CGEN_ONE_MINUS_ENTITY {
            r.shaders.stages[0].rgbGen = CGEN_IDENTITY_LIGHTING;
        }
        if (r.shaders.stages[0].rgbGen == CGEN_WAVEFORM && r.shaders.stages[0].rgbWave.func == GF_SAWTOOTH)
            && (r.shaders.stages[1].rgbGen == CGEN_WAVEFORM && r.shaders.stages[1].rgbWave.func == GF_INVERSE_SAWTOOTH)
        {
            r.shaders.stages[0].rgbGen = CGEN_IDENTITY_LIGHTING;
        }
        if (r.shaders.stages[0].rgbGen == CGEN_WAVEFORM && r.shaders.stages[0].rgbWave.func == GF_INVERSE_SAWTOOTH)
            && (r.shaders.stages[1].rgbGen == CGEN_WAVEFORM && r.shaders.stages[1].rgbWave.func == GF_SAWTOOTH)
        {
            r.shaders.stages[0].rgbGen = CGEN_IDENTITY_LIGHTING;
        }
    }

    for stage in 1..MAX_SHADER_STAGES as usize {
        let pStage: *mut shaderStage_t = addr_of_mut!(r.shaders.stages[stage]);

        if (*pStage).active == 0 {
            break;
        }

        memzero(pStage);
    }
}

/// Returns a freshly allocated shader with all the needed info
/// from the current global working shader
unsafe fn FinishShader(r: &mut Renderer) -> *mut shader_t {
    let mut stage: c_int;
    let mut hasLightmapStage: qboolean = qfalse;
    let vertexLightmap: qboolean = qfalse;

    //
    // set sky stuff appropriate
    //
    if r.shaders.shader.isSky != 0 {
        r.shaders.shader.sort = SS_ENVIRONMENT as f32;
    }

    //
    // set polygon offset
    //
    if r.shaders.shader.polygonOffset != 0 && r.shaders.shader.sort == 0.0 {
        r.shaders.shader.sort = SS_DECAL as f32;
    }

    //
    // set appropriate stage information
    //
    stage = 0;
    while stage < MAX_SHADER_STAGES {
        let pStage: *mut shaderStage_t = addr_of_mut!(r.shaders.stages[stage as usize]);

        if (*pStage).active == 0 {
            break;
        }

        // check for a missing texture
        if (*pStage).bundle[0].image[0].is_null() {
            ri_printf!(PRINT_WARNING, "Shader %s has a stage with no image\n", r.shaders.shader.name.as_ptr());
            (*pStage).active = qfalse;
            stage += 1;
            continue;
        }

        //
        // ditch this stage if it's detail and detail textures are disabled
        //
        if (*pStage).isDetail != 0 && r_detailTextures.get().integer() == 0 {
            if stage < (MAX_SHADER_STAGES - 1) {
                std::ptr::copy(pStage.add(1), pStage, (MAX_SHADER_STAGES - stage - 1) as usize);
                memzero(pStage.add(1));
            }
            stage += 1;
            continue;
        }

        //
        // default texture coordinate generation
        //
        if (*pStage).bundle[0].isLightmap != 0 {
            if (*pStage).bundle[0].tcGen == TCGEN_BAD {
                (*pStage).bundle[0].tcGen = TCGEN_LIGHTMAP;
            }
            hasLightmapStage = qtrue;
        } else {
            if (*pStage).bundle[0].tcGen == TCGEN_BAD {
                (*pStage).bundle[0].tcGen = TCGEN_TEXTURE;
            }
        }

        // not a true lightmap but we want to leave existing
        // behaviour in place and not print out a warning
        //if (pStage->rgbGen == CGEN_VERTEX) {
        //  vertexLightmap = qtrue;
        //}

        //
        // determine sort order and fog color adjustment
        //
        if ((*pStage).stateBits & (GLS_SRCBLEND_BITS | GLS_DSTBLEND_BITS)) != 0
            && (r.shaders.stages[0].stateBits & (GLS_SRCBLEND_BITS | GLS_DSTBLEND_BITS)) != 0
        {
            let blendSrcBits = (*pStage).stateBits & GLS_SRCBLEND_BITS;
            let blendDstBits = (*pStage).stateBits & GLS_DSTBLEND_BITS;

            // fog color adjustment only works for blend modes that have a contribution
            // that aproaches 0 as the modulate values aproach 0 --
            // GL_ONE, GL_ONE
            // GL_ZERO, GL_ONE_MINUS_SRC_COLOR
            // GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA

            // modulate, additive
            if ((blendSrcBits == GLS_SRCBLEND_ONE) && (blendDstBits == GLS_DSTBLEND_ONE))
                || ((blendSrcBits == GLS_SRCBLEND_ZERO) && (blendDstBits == GLS_DSTBLEND_ONE_MINUS_SRC_COLOR))
            {
                (*pStage).adjustColorsForFog = ACFF_MODULATE_RGB;
            }
            // strict blend
            else if (blendSrcBits == GLS_SRCBLEND_SRC_ALPHA) && (blendDstBits == GLS_DSTBLEND_ONE_MINUS_SRC_ALPHA) {
                (*pStage).adjustColorsForFog = ACFF_MODULATE_ALPHA;
            }
            // premultiplied alpha
            else if (blendSrcBits == GLS_SRCBLEND_ONE) && (blendDstBits == GLS_DSTBLEND_ONE_MINUS_SRC_ALPHA) {
                (*pStage).adjustColorsForFog = ACFF_MODULATE_RGBA;
            } else {
                // we can't adjust this one correctly, so it won't be exactly correct in fog
            }

            // don't screw with sort order if this is a portal or environment
            if r.shaders.shader.sort == 0.0 {
                // see through item, like a grill or grate
                if (*pStage).stateBits & GLS_DEPTHMASK_TRUE != 0 {
                    r.shaders.shader.sort = SS_SEE_THROUGH as f32;
                } else {
                    r.shaders.shader.sort = SS_BLEND0 as f32;
                }
            }
        }
        stage += 1;
    }

    // there are times when you will need to manually apply a sort to
    // opaque alpha tested shaders that have later blend passes
    if r.shaders.shader.sort == 0.0 {
        r.shaders.shader.sort = SS_OPAQUE as f32;
    }

    //
    // if we are in r_vertexLight mode, never use a lightmap texture
    //
    if stage > 1 && r_vertexLight.get().integer() != 0 && r_uiFullScreen.get().integer() == 0 {
        VertexLightingCollapse(r);
        stage = 1;
        hasLightmapStage = qfalse;
    }

    //
    // look for multitexture potential
    //
    if stage > 1 && CollapseMultitexture(r) != 0 {
        stage -= 1;
    }

    if r.shaders.shader.lightmapIndex >= 0 && hasLightmapStage == 0 {
        if vertexLightmap != 0 {
            ri_printf!(
                PRINT_DEVELOPER,
                "WARNING: shader '%s' has VERTEX forced lightmap!\n",
                r.shaders.shader.name.as_ptr()
            );
        } else {
            ri_printf!(
                PRINT_DEVELOPER,
                "WARNING: shader '%s' has lightmap but no lightmap stage!\n",
                r.shaders.shader.name.as_ptr()
            );
            r.shaders.shader.lightmapIndex = LIGHTMAP_NONE;
        }
    }

    //
    // compute number of passes
    //
    r.shaders.shader.numUnfoggedPasses = stage;

    // fogonly shaders don't have any normal passes
    if stage == 0 {
        r.shaders.shader.sort = SS_FOG as f32;
    }

    // determine which stage iterator function is appropriate
    ComputeStageIteratorFunc(r);

    GeneratePermanentShader(r)
}

//========================================================================================

/// Scans the combined text description of all the shader files for
/// the given shader name.
///
/// return NULL if not found
///
/// If found, it will return a valid shader
unsafe fn FindShaderInShaderText(r: &mut Renderer, shadername: *const c_char) -> *mut c_char {
    let mut token: *mut c_char;
    let mut p: *mut c_char;

    let hash = generateHashValue(shadername, MAX_SHADERTEXT_HASH);

    // (NULL in the C when no shader files were loaded)
    let list = r.shaders.shaderTextHashTable[hash as usize];
    if !list.is_null() {
        let mut i = 0usize;
        while !(*list.add(i)).is_null() {
            p = *list.add(i);
            token = COM_ParseExt(&mut p, qtrue);
            if Q_stricmp(token, shadername) == 0 {
                return p;
            }
            i += 1;
        }
    }

    p = r.shaders.s_shaderText;

    if p.is_null() {
        return null_mut();
    }

    // look for label
    loop {
        token = COM_ParseExt(&mut p, qtrue);
        if *token == 0 {
            break;
        }

        if Q_stricmp(token, shadername) == 0 {
            return p;
        } else {
            // skip the definition
            SkipBracedSection(&mut p);
        }
    }

    null_mut()
}

/// Will always return a valid shader, but it might be the
/// default shader if the real one can't be found.
pub unsafe fn R_FindShaderByName(r: &mut Renderer, name: *const c_char) -> *mut shader_t {
    let mut strippedName = [0 as c_char; MAX_QPATH as usize];

    if name.is_null() || *name == 0 {
        // bk001205
        return r.tr.defaultShader;
    }
    if strlen(name) >= MAX_QPATH as usize {
        // would overflow strippedName
        return r.tr.defaultShader;
    }

    COM_StripExtension(name, strippedName.as_mut_ptr());

    let hash = generateHashValue(strippedName.as_ptr(), FILE_HASH_SIZE);

    //
    // see if the shader is already loaded
    //
    let mut sh = r.shaders.hashTable[hash as usize];
    while !sh.is_null() {
        // NOTE: if there was no shader or image available with the name strippedName
        // then a default shader is created with lightmapIndex == LIGHTMAP_NONE, so we
        // have to check all default shaders otherwise for every call to R_FindShader
        // with that same strippedName a new default shader is created.
        if Q_stricmp((*sh).name.as_ptr(), strippedName.as_ptr()) == 0 {
            // match found
            return sh;
        }
        sh = (*sh).next;
    }

    r.tr.defaultShader
}

/// COM_StripExtension into a buffer of `size` bytes: the C's
/// COM_StripExtension has no bound (R_FindShader's names from a BSP or a
/// model are not checked for length)
unsafe fn strip_extension_bounded(mut in_: *const c_char, out: *mut c_char, size: usize) {
    let mut n = 0usize;
    while *in_ != 0 && *in_ != b'.' as c_char && n + 1 < size {
        *out.add(n) = *in_;
        n += 1;
        in_ = in_.add(1);
    }
    *out.add(n) = 0;
}

/// The default stages of an implicit shader (R_FindShader and
/// RE_RegisterShaderFromImage share this code in the C, written out twice)
fn DefaultStages(r: &mut Renderer, image: *mut image_t) {
    if r.shaders.shader.lightmapIndex == LIGHTMAP_NONE {
        // dynamic colors at vertexes
        r.shaders.stages[0].bundle[0].image[0] = image;
        r.shaders.stages[0].active = qtrue;
        r.shaders.stages[0].rgbGen = CGEN_LIGHTING_DIFFUSE;
        r.shaders.stages[0].stateBits = GLS_DEFAULT;
    } else if r.shaders.shader.lightmapIndex == LIGHTMAP_BY_VERTEX {
        // explicit colors at vertexes
        r.shaders.stages[0].bundle[0].image[0] = image;
        r.shaders.stages[0].active = qtrue;
        r.shaders.stages[0].rgbGen = CGEN_EXACT_VERTEX;
        r.shaders.stages[0].alphaGen = AGEN_SKIP;
        r.shaders.stages[0].stateBits = GLS_DEFAULT;
    } else if r.shaders.shader.lightmapIndex == LIGHTMAP_2D {
        // GUI elements
        r.shaders.stages[0].bundle[0].image[0] = image;
        r.shaders.stages[0].active = qtrue;
        r.shaders.stages[0].rgbGen = CGEN_VERTEX;
        r.shaders.stages[0].alphaGen = AGEN_VERTEX;
        r.shaders.stages[0].stateBits =
            GLS_DEPTHTEST_DISABLE | GLS_SRCBLEND_SRC_ALPHA | GLS_DSTBLEND_ONE_MINUS_SRC_ALPHA;
    } else if r.shaders.shader.lightmapIndex == LIGHTMAP_WHITEIMAGE {
        // fullbright level
        r.shaders.stages[0].bundle[0].image[0] = r.tr.whiteImage;
        r.shaders.stages[0].active = qtrue;
        r.shaders.stages[0].rgbGen = CGEN_IDENTITY_LIGHTING;
        r.shaders.stages[0].stateBits = GLS_DEFAULT;

        r.shaders.stages[1].bundle[0].image[0] = image;
        r.shaders.stages[1].active = qtrue;
        r.shaders.stages[1].rgbGen = CGEN_IDENTITY;
        r.shaders.stages[1].stateBits |= GLS_SRCBLEND_DST_COLOR | GLS_DSTBLEND_ZERO;
    } else {
        // two pass lightmap
        r.shaders.stages[0].bundle[0].image[0] = r.tr.lightmaps[r.shaders.shader.lightmapIndex as usize];
        r.shaders.stages[0].bundle[0].isLightmap = qtrue;
        r.shaders.stages[0].active = qtrue;
        r.shaders.stages[0].rgbGen = CGEN_IDENTITY; // lightmaps are scaled on creation
                                                    // for identitylight
        r.shaders.stages[0].stateBits = GLS_DEFAULT;

        r.shaders.stages[1].bundle[0].image[0] = image;
        r.shaders.stages[1].active = qtrue;
        r.shaders.stages[1].rgbGen = CGEN_IDENTITY;
        r.shaders.stages[1].stateBits |= GLS_SRCBLEND_DST_COLOR | GLS_DSTBLEND_ZERO;
    }
}

/// Will always return a valid shader, but it might be the
/// default shader if the real one can't be found.
///
/// In the interest of not requiring an explicit shader text entry to
/// be defined for every single image used in the game, three default
/// shader behaviors can be auto-created for any image:
///
/// If lightmapIndex == LIGHTMAP_NONE, then the image will have
/// dynamic diffuse lighting applied to it, as apropriate for most
/// entity skin surfaces.
///
/// If lightmapIndex == LIGHTMAP_2D, then the image will be used
/// for 2D rendering unless an explicit shader is found
///
/// If lightmapIndex == LIGHTMAP_BY_VERTEX, then the image will use
/// the vertex rgba modulate values, as apropriate for misc_model
/// pre-lit surfaces.
///
/// Other lightmapIndex values will have a lightmap stage created
/// and src*dest blending applied with the texture, as apropriate for
/// most world construction surfaces.
pub unsafe fn R_FindShader(
    r: &mut Renderer,
    name: *const c_char,
    mut lightmapIndex: c_int,
    mipRawImage: qboolean,
) -> *mut shader_t {
    let mut strippedName = [0 as c_char; MAX_QPATH as usize];
    let mut fileName = [0 as c_char; MAX_QPATH as usize];

    if *name == 0 {
        return r.tr.defaultShader;
    }

    // use (fullbright) vertex lighting if the bsp file doesn't have
    // lightmaps
    if lightmapIndex >= 0 && lightmapIndex >= r.tr.numLightmaps {
        lightmapIndex = LIGHTMAP_BY_VERTEX;
    }

    // (COM_StripExtension in the C, unbounded)
    strip_extension_bounded(name, strippedName.as_mut_ptr(), strippedName.len());

    let hash = generateHashValue(strippedName.as_ptr(), FILE_HASH_SIZE);

    //
    // see if the shader is already loaded
    //
    let mut sh = r.shaders.hashTable[hash as usize];
    while !sh.is_null() {
        // NOTE: if there was no shader or image available with the name strippedName
        // then a default shader is created with lightmapIndex == LIGHTMAP_NONE, so we
        // have to check all default shaders otherwise for every call to R_FindShader
        // with that same strippedName a new default shader is created.
        if ((*sh).lightmapIndex == lightmapIndex || (*sh).defaultShader != 0)
            && Q_stricmp((*sh).name.as_ptr(), strippedName.as_ptr()) == 0
        {
            // match found
            return sh;
        }
        sh = (*sh).next;
    }

    // clear the global shader
    memzero(addr_of_mut!(r.shaders.shader));
    memzero(addr_of_mut!(r.shaders.stages));
    Q_strncpyz(r.shaders.shader.name.as_mut_ptr(), strippedName.as_ptr(), r.shaders.shader.name.len() as c_int);
    r.shaders.shader.lightmapIndex = lightmapIndex;
    for i in 0..MAX_SHADER_STAGES as usize {
        r.shaders.stages[i].bundle[0].texMods = r.shaders.texMods[i].as_mut_ptr();
    }

    // FIXME: set these "need" values apropriately
    r.shaders.shader.needsNormal = qtrue;
    r.shaders.shader.needsST1 = qtrue;
    r.shaders.shader.needsST2 = qtrue;
    r.shaders.shader.needsColor = qtrue;

    //
    // attempt to define shader from an explicit parameter file
    //
    let mut shaderText = FindShaderInShaderText(r, strippedName.as_ptr());
    if !shaderText.is_null() {
        // enable this when building a pak file to get a global list
        // of all explicit shaders
        if r_printShaders.get().integer() != 0 {
            ri_printf!(PRINT_ALL, "*SHADER* %s\n", name);
        }

        if ParseShader(r, &mut shaderText) == 0 {
            // had errors, so use default shader
            r.shaders.shader.defaultShader = qtrue;
        }
        sh = FinishShader(r);
        return sh;
    }

    //
    // if not defined in the in-memory shader descriptions,
    // look for a single TGA, BMP, or PCX
    //
    Q_strncpyz(fileName.as_mut_ptr(), name, fileName.len() as c_int);
    COM_DefaultExtension(fileName.as_mut_ptr(), fileName.len() as c_int, cs!(".tga"));
    let image = R_FindImageFile(
        r,
        fileName.as_ptr(),
        mipRawImage,
        mipRawImage,
        if mipRawImage != 0 { GL_REPEAT as c_int } else { GL_CLAMP as c_int },
    );
    if image.is_null() {
        ri_printf!(PRINT_DEVELOPER, "Couldn't find image for shader %s\n", name);
        r.shaders.shader.defaultShader = qtrue;
        return FinishShader(r);
    }

    //
    // create the default shading commands
    //
    DefaultStages(r, image);

    FinishShader(r)
}

pub unsafe fn RE_RegisterShaderFromImage(
    r: &mut Renderer,
    name: *const c_char,
    lightmapIndex: c_int,
    image: *mut image_t,
    _mipRawImage: qboolean,
) -> qhandle_t {
    let hash = generateHashValue(name, FILE_HASH_SIZE);

    //
    // see if the shader is already loaded
    //
    let mut sh = r.shaders.hashTable[hash as usize];
    while !sh.is_null() {
        // NOTE: if there was no shader or image available with the name strippedName
        // then a default shader is created with lightmapIndex == LIGHTMAP_NONE, so we
        // have to check all default shaders otherwise for every call to R_FindShader
        // with that same strippedName a new default shader is created.
        if ((*sh).lightmapIndex == lightmapIndex || (*sh).defaultShader != 0)
            // index by name
            && Q_stricmp((*sh).name.as_ptr(), name) == 0
        {
            // match found
            return (*sh).index;
        }
        sh = (*sh).next;
    }

    // clear the global shader
    memzero(addr_of_mut!(r.shaders.shader));
    memzero(addr_of_mut!(r.shaders.stages));
    Q_strncpyz(r.shaders.shader.name.as_mut_ptr(), name, r.shaders.shader.name.len() as c_int);
    r.shaders.shader.lightmapIndex = lightmapIndex;
    for i in 0..MAX_SHADER_STAGES as usize {
        r.shaders.stages[i].bundle[0].texMods = r.shaders.texMods[i].as_mut_ptr();
    }

    // FIXME: set these "need" values apropriately
    r.shaders.shader.needsNormal = qtrue;
    r.shaders.shader.needsST1 = qtrue;
    r.shaders.shader.needsST2 = qtrue;
    r.shaders.shader.needsColor = qtrue;

    //
    // create the default shading commands
    //
    DefaultStages(r, image);

    sh = FinishShader(r);
    (*sh).index
}

/// This is the exported shader entry point for the rest of the system
/// It will always return an index that will be valid.
///
/// This should really only be used for explicit shaders, because there is no
/// way to ask for different implicit lighting modes (vertex, lightmap, etc)
pub unsafe fn RE_RegisterShaderLightMap(r: &mut Renderer, name: *const c_char, lightmapIndex: c_int) -> qhandle_t {
    if strlen(name) >= MAX_QPATH as usize {
        com_printf!(cs!("Shader name exceeds MAX_QPATH\n"));
        return 0;
    }

    let sh = R_FindShader(r, name, lightmapIndex, qtrue);

    // we want to return 0 if the shader failed to
    // load for some reason, but R_FindShader should
    // still keep a name allocated for it, so if
    // something calls RE_RegisterShader again with
    // the same name, we don't try looking for it again
    if (*sh).defaultShader != 0 {
        return 0;
    }

    (*sh).index
}

/// This is the exported shader entry point for the rest of the system
/// It will always return an index that will be valid.
///
/// This should really only be used for explicit shaders, because there is no
/// way to ask for different implicit lighting modes (vertex, lightmap, etc)
pub(crate) unsafe fn RE_RegisterShader(r: &mut Renderer, name: *const c_char) -> qhandle_t {
    if strlen(name) >= MAX_QPATH as usize {
        com_printf!(cs!("Shader name exceeds MAX_QPATH\n"));
        return 0;
    }

    let sh = R_FindShader(r, name, LIGHTMAP_2D, qtrue);

    // we want to return 0 if the shader failed to
    // load for some reason, but R_FindShader should
    // still keep a name allocated for it, so if
    // something calls RE_RegisterShader again with
    // the same name, we don't try looking for it again
    if (*sh).defaultShader != 0 {
        return 0;
    }

    (*sh).index
}

/// For menu graphics that should never be picmiped
pub(crate) unsafe fn RE_RegisterShaderNoMip(r: &mut Renderer, name: *const c_char) -> qhandle_t {
    if strlen(name) >= MAX_QPATH as usize {
        com_printf!(cs!("Shader name exceeds MAX_QPATH\n"));
        return 0;
    }

    let sh = R_FindShader(r, name, LIGHTMAP_2D, qfalse);

    // we want to return 0 if the shader failed to
    // load for some reason, but R_FindShader should
    // still keep a name allocated for it, so if
    // something calls RE_RegisterShader again with
    // the same name, we don't try looking for it again
    if (*sh).defaultShader != 0 {
        return 0;
    }

    (*sh).index
}

/// When a handle is passed in by another module, this range checks
/// it and returns a valid (possibly default) shader_t to be used internally.
pub unsafe fn R_GetShaderByHandle(r: &mut Renderer, hShader: qhandle_t) -> *mut shader_t {
    if hShader < 0 {
        ri_printf!(PRINT_WARNING, "R_GetShaderByHandle: out of range hShader '%d'\n", hShader); // bk: FIXME name
        return r.tr.defaultShader;
    }
    if hShader >= r.tr.numShaders {
        ri_printf!(PRINT_WARNING, "R_GetShaderByHandle: out of range hShader '%d'\n", hShader);
        return r.tr.defaultShader;
    }
    r.tr.shaders[hShader as usize]
}

/// Dump information on all valid shaders to the console
/// A second parameter will cause it to print in sorted order
pub(crate) unsafe fn R_ShaderList_f(r: &mut Renderer) {
    let mut shader_: *mut shader_t;

    ri_printf!(PRINT_ALL, "-----------------------\n");

    let mut count: c_int = 0;
    for i in 0..r.tr.numShaders as usize {
        if ri!(Cmd_Argc()) > 1 {
            shader_ = r.tr.sortedShaders[i];
        } else {
            shader_ = r.tr.shaders[i];
        }

        ri_printf!(PRINT_ALL, "%i ", (*shader_).numUnfoggedPasses);

        if (*shader_).lightmapIndex >= 0 {
            ri_printf!(PRINT_ALL, "L ");
        } else {
            ri_printf!(PRINT_ALL, "  ");
        }
        if (*shader_).multitextureEnv == GL_ADD as c_int {
            ri_printf!(PRINT_ALL, "MT(a) ");
        } else if (*shader_).multitextureEnv == GL_MODULATE as c_int {
            ri_printf!(PRINT_ALL, "MT(m) ");
        } else if (*shader_).multitextureEnv == GL_DECAL as c_int {
            ri_printf!(PRINT_ALL, "MT(d) ");
        } else {
            ri_printf!(PRINT_ALL, "      ");
        }
        if (*shader_).explicitlyDefined != 0 {
            ri_printf!(PRINT_ALL, "E ");
        } else {
            ri_printf!(PRINT_ALL, "  ");
        }

        let f = (*shader_).optimalStageIteratorFunc;
        if f == Some(RB_StageIteratorGeneric as unsafe fn(&mut Renderer)) {
            ri_printf!(PRINT_ALL, "gen ");
        } else if f == Some(RB_StageIteratorSky as unsafe fn(&mut Renderer)) {
            ri_printf!(PRINT_ALL, "sky ");
        } else if f == Some(RB_StageIteratorLightmappedMultitexture as unsafe fn(&mut Renderer)) {
            ri_printf!(PRINT_ALL, "lmmt");
        } else if f == Some(RB_StageIteratorVertexLitTexture as unsafe fn(&mut Renderer)) {
            ri_printf!(PRINT_ALL, "vlt ");
        } else {
            ri_printf!(PRINT_ALL, "    ");
        }

        if (*shader_).defaultShader != 0 {
            ri_printf!(PRINT_ALL, ": %s (DEFAULTED)\n", (*shader_).name.as_ptr());
        } else {
            ri_printf!(PRINT_ALL, ": %s\n", (*shader_).name.as_ptr());
        }
        count += 1;
    }
    ri_printf!(PRINT_ALL, "%i total shaders\n", count);
    ri_printf!(PRINT_ALL, "------------------\n");
}

const MAX_SHADER_FILES: c_int = 4096;

/// Finds and loads all .shader files, combining them into
/// a single large text block that can be scanned for shader names
unsafe fn ScanAndLoadShaderFiles(r: &mut Renderer) {
    let mut buffers: [*mut c_char; MAX_SHADER_FILES as usize] = [null_mut(); MAX_SHADER_FILES as usize];
    let mut p: *mut c_char;
    let mut numShaders: c_int = 0;
    let mut oldp: *mut c_char;
    let mut token: *mut c_char;
    let mut hashMem: *mut c_char;
    let mut shaderTextHashTableSizes = [0 as c_int; MAX_SHADERTEXT_HASH as usize];
    let mut hash: c_int;
    let mut size: c_int;

    let mut sum: c_long = 0;
    // scan for shader files
    let shaderFiles = ri!(FS_ListFiles(cs!("scripts"), cs!(".shader"), &mut numShaders));

    if shaderFiles.is_null() || numShaders == 0 {
        ri_printf!(PRINT_WARNING, "WARNING: no shader files found\n");
        return;
    }

    if numShaders > MAX_SHADER_FILES {
        numShaders = MAX_SHADER_FILES;
    }

    // load and parse shader files
    for i in 0..numShaders as usize {
        let mut filename = [0 as c_char; MAX_QPATH as usize];

        com_sprintf!(filename.as_mut_ptr(), filename.len() as c_int, cs!("scripts/%s"), *shaderFiles.add(i));
        ri_printf!(PRINT_ALL, "...loading '%s'\n", filename.as_ptr());
        sum += ri!(FS_ReadFile(filename.as_ptr(), addr_of_mut!(buffers[i]) as *mut *mut c_void)) as c_long;
        if buffers[i].is_null() {
            ri_error!(ERR_DROP, "Couldn't load %s", filename.as_ptr());
        }
    }

    // build single large buffer
    r.shaders.s_shaderText = ri!(Hunk_Alloc((sum + (numShaders * 2) as c_long) as c_int, h_low)) as *mut c_char;

    // free in reverse order, so the temp files are all dumped
    let mut i = numShaders - 1;
    while i >= 0 {
        strcat(r.shaders.s_shaderText, cs!("\n"));
        p = r.shaders.s_shaderText.add(strlen(r.shaders.s_shaderText));
        strcat(r.shaders.s_shaderText, buffers[i as usize]);
        ri!(FS_FreeFile(buffers[i as usize] as *mut c_void));
        buffers[i as usize] = p;
        COM_Compress(p);
        i -= 1;
    }

    // free up memory
    ri!(FS_FreeFileList(shaderFiles));

    shaderTextHashTableSizes.fill(0);
    size = 0;
    //
    for i in 0..numShaders as usize {
        // pointer to the first shader file
        p = buffers[i];
        // look for label
        loop {
            token = COM_ParseExt(&mut p, qtrue);
            if *token == 0 {
                break;
            }

            hash = generateHashValue(token, MAX_SHADERTEXT_HASH);
            shaderTextHashTableSizes[hash as usize] += 1;
            size += 1;
            SkipBracedSection(&mut p);
            // if we passed the pointer to the next shader file
            if (i as c_int) < numShaders - 1 {
                if p > buffers[i + 1] {
                    break;
                }
            }
        }
    }

    size += MAX_SHADERTEXT_HASH;

    hashMem = ri!(Hunk_Alloc(size * size_of::<*mut c_char>() as c_int, h_low)) as *mut c_char;

    for i in 0..MAX_SHADERTEXT_HASH as usize {
        r.shaders.shaderTextHashTable[i] = hashMem as *mut *mut c_char;
        hashMem = hashMem.add((shaderTextHashTableSizes[i] + 1) as usize * size_of::<*mut c_char>());
    }

    shaderTextHashTableSizes.fill(0);
    //
    for i in 0..numShaders as usize {
        // pointer to the first shader file
        p = buffers[i];
        // look for label
        loop {
            oldp = p;
            token = COM_ParseExt(&mut p, qtrue);
            if *token == 0 {
                break;
            }

            hash = generateHashValue(token, MAX_SHADERTEXT_HASH);
            *r.shaders.shaderTextHashTable[hash as usize].add(shaderTextHashTableSizes[hash as usize] as usize) = oldp;
            shaderTextHashTableSizes[hash as usize] += 1;

            SkipBracedSection(&mut p);
            // if we passed the pointer to the next shader file
            if (i as c_int) < numShaders - 1 {
                if p > buffers[i + 1] {
                    break;
                }
            }
        }
    }
}

unsafe fn CreateInternalShaders(r: &mut Renderer) {
    r.tr.numShaders = 0;

    // init the default shader
    memzero(addr_of_mut!(r.shaders.shader));
    memzero(addr_of_mut!(r.shaders.stages));

    Q_strncpyz(r.shaders.shader.name.as_mut_ptr(), cs!("<default>"), r.shaders.shader.name.len() as c_int);

    r.shaders.shader.lightmapIndex = LIGHTMAP_NONE;
    r.shaders.stages[0].bundle[0].image[0] = r.tr.defaultImage;
    r.shaders.stages[0].active = qtrue;
    r.shaders.stages[0].stateBits = GLS_DEFAULT;
    r.tr.defaultShader = FinishShader(r);

    // shadow shader is just a marker
    Q_strncpyz(r.shaders.shader.name.as_mut_ptr(), cs!("<stencil shadow>"), r.shaders.shader.name.len() as c_int);
    r.shaders.shader.sort = SS_STENCIL_SHADOW as f32;
    r.tr.shadowShader = FinishShader(r);
}

unsafe fn CreateExternalShaders(r: &mut Renderer) {
    r.tr.projectionShadowShader = R_FindShader(r, cs!("projectionShadow"), LIGHTMAP_NONE, qtrue);
    r.tr.flareShader = R_FindShader(r, cs!("flareShader"), LIGHTMAP_NONE, qtrue);
    r.tr.sunShader = R_FindShader(r, cs!("sun"), LIGHTMAP_NONE, qtrue);
}

pub(crate) unsafe fn R_InitShaders(r: &mut Renderer) {
    ri_printf!(PRINT_ALL, "Initializing Shaders\n");

    r.shaders.hashTable.fill(null_mut());

    r.shaders.deferLoad = qfalse;
    let _ = r.shaders.deferLoad;

    CreateInternalShaders(r);

    ScanAndLoadShaderFiles(r);

    CreateExternalShaders(r);
}

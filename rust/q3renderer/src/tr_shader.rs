//! tr_shader.c: parsing the .shader scripts into shader_t, the shader
//! hash tables, optimisation (multitexture collapse, vertex lighting
//! collapse, the stage iterator choice) and the shader registration entry
//! points.
//!
//! The C parses into file statics (`shader`, `stages`, `texMods`), then
//! copies the result into hunk memory. Here the working shader and stages
//! are a [`Work`] each registration makes and passes down; the finished
//! shader is pushed onto `tr.shaders` (an index is its handle), its stages
//! an `Rc<[shaderStage_t]>`. The shader text is one `Rc<[c_char]>` in
//! [`ShaderState`], and the C's pointers into it (the shader text hash
//! table) are offsets.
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
//! - ScanAndLoadShaderFiles leaves `s_shaderText` as it was when it finds
//!   no shader files (a stale hunk pointer after a restart); the port
//!   clears the text and its hash table first.
//!
//! Kept as in the C (defined, if odd): ScanAndLoadShaderFiles hashes only
//! the first shader of each file but the last (the files are laid out in
//! reverse order, so `p > buffers[i+1]` is true at once), the rest are
//! found by FindShaderInShaderText's linear scan; FinishShader skips the
//! stage after a removed detail stage; FixRenderCommandList ors the entity
//! number into the sort key without its shift, and stops at a screenshot
//! command (its `default:` case); CollapseMultitexture compares alphaGen
//! with CGEN_WAVEFORM (another enum's value).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![allow(unpredictable_function_pointer_comparisons)]
use crate::shared::*;

use crate::tr_image::R_FindImageFile;
use crate::tr_init::{multitexture, r_detailTextures, r_ignoreFastPath, r_printShaders, r_uiFullScreen, r_vertexLight};
use crate::tr_shade::{
    RB_StageIteratorGeneric, RB_StageIteratorLightmappedMultitexture, RB_StageIteratorVertexLitTexture,
};
use crate::tr_sky::{RB_StageIteratorSky, R_InitSkyTexCoords};
use q3shared::libc::c_atof;
use q3shared::q_shared::{
    cstr, COM_Compress, COM_DefaultExtension, COM_ParseExt, COM_StripExtension, Q_stricmp, Q_stricmpn, Q_strncpyz,
    SkipBracedSection, SkipRestOfLine,
};
use std::rc::Rc;

/// tr_shader.c's file statics that outlive a registration, in the
/// [`Renderer`](crate::state::Renderer). (The working `shader`, `stages`
/// and `texMods` are a [`Work`].)
pub struct ShaderState {
    /// the combined, compressed text of all the .shader files (with its NUL)
    pub(crate) s_shaderText: Option<Rc<[c_char]>>,
    /// `tr.shaders` indexes, by name hash
    pub(crate) hashTable: [Option<ShaderId>; FILE_HASH_SIZE as usize],
    /// offsets into `s_shaderText` of the shader definitions (before their
    /// names), by name hash
    pub(crate) shaderTextHashTable: Vec<Vec<usize>>,
}

impl ShaderState {
    pub(crate) const fn new() -> Self {
        ShaderState {
            s_shaderText: None,
            hashTable: [None; FILE_HASH_SIZE as usize],
            shaderTextHashTable: Vec::new(),
        }
    }
}

/// The shader is parsed into this working shader and stages, then copied
/// into `tr.shaders` if it is valid.
struct Work {
    shader: shader_t,
    stages: [shaderStage_t; MAX_SHADER_STAGES as usize],
}

impl Work {
    fn new() -> Self {
        Work { shader: shader_t::default(), stages: Default::default() }
    }
}

/// The parse cursor over the shader text
type Text<'a, 'b> = &'a mut Option<&'b [c_char]>;

const FILE_HASH_SIZE: c_int = 1024;

const MAX_SHADERTEXT_HASH: c_int = 2048;

/// `!Q_stricmp(a, lit)`
macro_rules! is {
    ($a:expr, $lit:expr) => {
        Q_stricmp(&$a, $lit) == 0
    };
}

fn atof(s: &CStr) -> f64 {
    c_atof(s)
}

/// the first character of a token (0 for the empty token)
fn c0(t: &CStr) -> u8 {
    t.to_bytes().first().copied().unwrap_or(0)
}

/// return a hash value for the filename
fn generateHashValue(fname: &CStr, size: c_int) -> usize {
    let mut hash: c_int = 0;
    let mut i: c_int = 0;
    for &b in fname.to_bytes() {
        let mut letter = c_tolower(b as c_char);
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
    hash as usize
}

pub fn R_RemapShader(r: &mut Renderer, shaderName: &CStr, newShaderName: &CStr, timeOffset: Option<&CStr>) {
    let mut strippedName = [0 as c_char; MAX_QPATH as usize];

    // The names come from the server (CS_SHADERSTATE, through the cgame).
    // Stripping a name of MAX_QPATH or more overflowed strippedName, here
    // and in R_FindShaderByName: a malicious server could run code on
    // clients. Fixed in 1.32c.
    if shaderName.to_bytes().len() >= MAX_QPATH as usize || newShaderName.to_bytes().len() >= MAX_QPATH as usize {
        ri_printf!(PRINT_WARNING, "WARNING: R_RemapShader: shader name too long\n");
        return;
    }

    let mut sh = R_FindShaderByName(r, shaderName);
    if sh == r.tr.defaultShader {
        let h = RE_RegisterShaderLightMap(r, shaderName, 0);
        sh = R_GetShaderByHandle(r, h);
    }
    if sh == r.tr.defaultShader {
        ri_printf!(PRINT_WARNING, "WARNING: R_RemapShader: shader %s not found\n", shaderName.as_ptr());
        return;
    }

    let mut sh2 = R_FindShaderByName(r, newShaderName);
    if sh2 == r.tr.defaultShader {
        let h = RE_RegisterShaderLightMap(r, newShaderName, 0);
        sh2 = R_GetShaderByHandle(r, h);
    }

    if sh2 == r.tr.defaultShader {
        ri_printf!(PRINT_WARNING, "WARNING: R_RemapShader: new shader %s not found\n", newShaderName.as_ptr());
        return;
    }

    // remap all the shaders with the given name
    // even tho they might have different lightmaps
    COM_StripExtension(shaderName, &mut strippedName);
    let hash = generateHashValue(cstr(&strippedName), FILE_HASH_SIZE);
    let mut cur = r.shaders.hashTable[hash];
    while let Some(id) = cur {
        if Q_stricmp(cstr(&r.tr.shaders[id].name), cstr(&strippedName)) == 0 {
            r.tr.shaders[id].remappedShader = if id != sh2 { Some(sh2) } else { None };
        }
        cur = r.tr.shaders[id].next;
    }
    if let Some(timeOffset) = timeOffset {
        r.tr.shaders[sh2].timeOffset = atof(timeOffset) as f32;
    }
}

fn ParseVector(name: &[c_char], text: Text, count: usize, v: &mut [f32]) -> qboolean {
    // FIXME: spaces are currently required after parens, should change parseext...
    let mut token = COM_ParseExt(text, false);
    if token.to_bytes() != b"(" {
        ri_printf!(PRINT_WARNING, "WARNING: missing parenthesis in shader '%s'\n", name.as_ptr());
        return qfalse;
    }

    for i in 0..count {
        token = COM_ParseExt(text, false);
        if token.to_bytes().is_empty() {
            ri_printf!(PRINT_WARNING, "WARNING: missing vector element in shader '%s'\n", name.as_ptr());
            return qfalse;
        }
        v[i] = atof(&token) as f32;
    }

    token = COM_ParseExt(text, false);
    if token.to_bytes() != b")" {
        ri_printf!(PRINT_WARNING, "WARNING: missing parenthesis in shader '%s'\n", name.as_ptr());
        return qfalse;
    }

    qtrue
}

fn NameToAFunc(name: &[c_char], funcname: &CStr) -> c_uint {
    if is!(funcname, c"GT0") {
        return GLS_ATEST_GT_0;
    } else if is!(funcname, c"LT128") {
        return GLS_ATEST_LT_80;
    } else if is!(funcname, c"GE128") {
        return GLS_ATEST_GE_80;
    }

    ri_printf!(
        PRINT_WARNING,
        "WARNING: invalid alphaFunc name '%s' in shader '%s'\n",
        funcname.as_ptr(),
        name.as_ptr()
    );
    0
}

fn NameToSrcBlendMode(shname: &[c_char], name: &CStr) -> c_int {
    if is!(name, c"GL_ONE") {
        return GLS_SRCBLEND_ONE as c_int;
    } else if is!(name, c"GL_ZERO") {
        return GLS_SRCBLEND_ZERO as c_int;
    } else if is!(name, c"GL_DST_COLOR") {
        return GLS_SRCBLEND_DST_COLOR as c_int;
    } else if is!(name, c"GL_ONE_MINUS_DST_COLOR") {
        return GLS_SRCBLEND_ONE_MINUS_DST_COLOR as c_int;
    } else if is!(name, c"GL_SRC_ALPHA") {
        return GLS_SRCBLEND_SRC_ALPHA as c_int;
    } else if is!(name, c"GL_ONE_MINUS_SRC_ALPHA") {
        return GLS_SRCBLEND_ONE_MINUS_SRC_ALPHA as c_int;
    } else if is!(name, c"GL_DST_ALPHA") {
        return GLS_SRCBLEND_DST_ALPHA as c_int;
    } else if is!(name, c"GL_ONE_MINUS_DST_ALPHA") {
        return GLS_SRCBLEND_ONE_MINUS_DST_ALPHA as c_int;
    } else if is!(name, c"GL_SRC_ALPHA_SATURATE") {
        return GLS_SRCBLEND_ALPHA_SATURATE as c_int;
    }

    ri_printf!(
        PRINT_WARNING,
        "WARNING: unknown blend mode '%s' in shader '%s', substituting GL_ONE\n",
        name.as_ptr(),
        shname.as_ptr()
    );
    GLS_SRCBLEND_ONE as c_int
}

fn NameToDstBlendMode(shname: &[c_char], name: &CStr) -> c_int {
    if is!(name, c"GL_ONE") {
        return GLS_DSTBLEND_ONE as c_int;
    } else if is!(name, c"GL_ZERO") {
        return GLS_DSTBLEND_ZERO as c_int;
    } else if is!(name, c"GL_SRC_ALPHA") {
        return GLS_DSTBLEND_SRC_ALPHA as c_int;
    } else if is!(name, c"GL_ONE_MINUS_SRC_ALPHA") {
        return GLS_DSTBLEND_ONE_MINUS_SRC_ALPHA as c_int;
    } else if is!(name, c"GL_DST_ALPHA") {
        return GLS_DSTBLEND_DST_ALPHA as c_int;
    } else if is!(name, c"GL_ONE_MINUS_DST_ALPHA") {
        return GLS_DSTBLEND_ONE_MINUS_DST_ALPHA as c_int;
    } else if is!(name, c"GL_SRC_COLOR") {
        return GLS_DSTBLEND_SRC_COLOR as c_int;
    } else if is!(name, c"GL_ONE_MINUS_SRC_COLOR") {
        return GLS_DSTBLEND_ONE_MINUS_SRC_COLOR as c_int;
    }

    ri_printf!(
        PRINT_WARNING,
        "WARNING: unknown blend mode '%s' in shader '%s', substituting GL_ONE\n",
        name.as_ptr(),
        shname.as_ptr()
    );
    GLS_DSTBLEND_ONE as c_int
}

fn NameToGenFunc(shname: &[c_char], funcname: &CStr) -> genFunc_t {
    if is!(funcname, c"sin") {
        return GF_SIN;
    } else if is!(funcname, c"square") {
        return GF_SQUARE;
    } else if is!(funcname, c"triangle") {
        return GF_TRIANGLE;
    } else if is!(funcname, c"sawtooth") {
        return GF_SAWTOOTH;
    } else if is!(funcname, c"inversesawtooth") {
        return GF_INVERSE_SAWTOOTH;
    } else if is!(funcname, c"noise") {
        return GF_NOISE;
    }

    ri_printf!(
        PRINT_WARNING,
        "WARNING: invalid genfunc name '%s' in shader '%s'\n",
        funcname.as_ptr(),
        shname.as_ptr()
    );
    GF_SIN
}

/// `token = COM_ParseExt(text, qfalse); if (token[0] == 0) { warn; return; }`
macro_rules! next_or_return {
    ($name:expr, $text:expr, $msg:literal) => {{
        let t = COM_ParseExt($text, false);
        if t.to_bytes().is_empty() {
            ri_printf!(PRINT_WARNING, $msg, $name.as_ptr());
            return;
        }
        t
    }};
}

fn ParseWaveForm(name: &[c_char], text: Text, wave: &mut waveForm_t) {
    let mut token = next_or_return!(name, text, "WARNING: missing waveform parm in shader '%s'\n");
    wave.func = NameToGenFunc(name, &token);

    // BASE, AMP, PHASE, FREQ
    token = next_or_return!(name, text, "WARNING: missing waveform parm in shader '%s'\n");
    wave.base = atof(&token) as f32;

    token = next_or_return!(name, text, "WARNING: missing waveform parm in shader '%s'\n");
    wave.amplitude = atof(&token) as f32;

    token = next_or_return!(name, text, "WARNING: missing waveform parm in shader '%s'\n");
    wave.phase = atof(&token) as f32;

    token = next_or_return!(name, text, "WARNING: missing waveform parm in shader '%s'\n");
    wave.frequency = atof(&token) as f32;
}

fn ParseTexMod(name: &[c_char], text: Text, stage: &mut shaderStage_t) {
    if stage.bundle[0].numTexMods == TR_MAX_TEXMODS {
        ri_error!(ERR_DROP, "ERROR: too many tcMod stages in shader '%s'\n", name.as_ptr());
    }

    stage.bundle[0].texMods.push(texModInfo_t::default());
    stage.bundle[0].numTexMods += 1;
    let tmi = stage.bundle[0].texMods.last_mut().unwrap();

    let mut token = COM_ParseExt(text, false);

    //
    // turb
    //
    if is!(token, c"turb") {
        token = next_or_return!(name, text, "WARNING: missing tcMod turb parms in shader '%s'\n");
        tmi.wave.base = atof(&token) as f32;
        token = next_or_return!(name, text, "WARNING: missing tcMod turb in shader '%s'\n");
        tmi.wave.amplitude = atof(&token) as f32;
        token = next_or_return!(name, text, "WARNING: missing tcMod turb in shader '%s'\n");
        tmi.wave.phase = atof(&token) as f32;
        token = next_or_return!(name, text, "WARNING: missing tcMod turb in shader '%s'\n");
        tmi.wave.frequency = atof(&token) as f32;

        tmi.type_ = TMOD_TURBULENT;
    }
    //
    // scale
    //
    else if is!(token, c"scale") {
        token = next_or_return!(name, text, "WARNING: missing scale parms in shader '%s'\n");
        tmi.scale[0] = atof(&token) as f32;

        token = next_or_return!(name, text, "WARNING: missing scale parms in shader '%s'\n");
        tmi.scale[1] = atof(&token) as f32;
        tmi.type_ = TMOD_SCALE;
    }
    //
    // scroll
    //
    else if is!(token, c"scroll") {
        token = next_or_return!(name, text, "WARNING: missing scale scroll parms in shader '%s'\n");
        tmi.scroll[0] = atof(&token) as f32;
        token = next_or_return!(name, text, "WARNING: missing scale scroll parms in shader '%s'\n");
        tmi.scroll[1] = atof(&token) as f32;
        tmi.type_ = TMOD_SCROLL;
    }
    //
    // stretch
    //
    else if is!(token, c"stretch") {
        token = next_or_return!(name, text, "WARNING: missing stretch parms in shader '%s'\n");
        tmi.wave.func = NameToGenFunc(name, &token);

        token = next_or_return!(name, text, "WARNING: missing stretch parms in shader '%s'\n");
        tmi.wave.base = atof(&token) as f32;

        token = next_or_return!(name, text, "WARNING: missing stretch parms in shader '%s'\n");
        tmi.wave.amplitude = atof(&token) as f32;

        token = next_or_return!(name, text, "WARNING: missing stretch parms in shader '%s'\n");
        tmi.wave.phase = atof(&token) as f32;

        token = next_or_return!(name, text, "WARNING: missing stretch parms in shader '%s'\n");
        tmi.wave.frequency = atof(&token) as f32;

        tmi.type_ = TMOD_STRETCH;
    }
    //
    // transform
    //
    else if is!(token, c"transform") {
        token = next_or_return!(name, text, "WARNING: missing transform parms in shader '%s'\n");
        tmi.matrix[0][0] = atof(&token) as f32;

        token = next_or_return!(name, text, "WARNING: missing transform parms in shader '%s'\n");
        tmi.matrix[0][1] = atof(&token) as f32;

        token = next_or_return!(name, text, "WARNING: missing transform parms in shader '%s'\n");
        tmi.matrix[1][0] = atof(&token) as f32;

        token = next_or_return!(name, text, "WARNING: missing transform parms in shader '%s'\n");
        tmi.matrix[1][1] = atof(&token) as f32;

        token = next_or_return!(name, text, "WARNING: missing transform parms in shader '%s'\n");
        tmi.translate[0] = atof(&token) as f32;

        token = next_or_return!(name, text, "WARNING: missing transform parms in shader '%s'\n");
        tmi.translate[1] = atof(&token) as f32;

        tmi.type_ = TMOD_TRANSFORM;
    }
    //
    // rotate
    //
    else if is!(token, c"rotate") {
        token = next_or_return!(name, text, "WARNING: missing tcMod rotate parms in shader '%s'\n");
        tmi.rotateSpeed = atof(&token) as f32;
        tmi.type_ = TMOD_ROTATE;
    }
    //
    // entityTranslate
    //
    else if is!(token, c"entityTranslate") {
        tmi.type_ = TMOD_ENTITY_TRANSLATE;
    } else {
        ri_printf!(PRINT_WARNING, "WARNING: unknown tcMod '%s' in shader '%s'\n", token.as_ptr(), name.as_ptr());
    }
}

/// strcat into a buffer of `size` bytes, stopping at its end (the C's
/// strcat has no bound)
fn strcat_bounded(dest: &mut Vec<c_char>, src: &CStr, size: usize) {
    for &b in src.to_bytes() {
        if dest.len() + 1 >= size {
            break;
        }
        dest.push(b as c_char);
    }
}

fn ParseStage(r: &mut Renderer, shader: &mut shader_t, stage: &mut shaderStage_t, text: Text) -> qboolean {
    let mut token: CString;
    let mut depthMaskBits: c_int = GLS_DEPTHMASK_TRUE as c_int;
    let mut blendSrcBits: c_int = 0;
    let mut blendDstBits: c_int = 0;
    let mut atestBits: c_int = 0;
    let mut depthFuncBits: c_int = 0;
    let mut depthMaskExplicit: qboolean = qfalse;

    stage.active = qtrue;

    loop {
        token = COM_ParseExt(text, true);
        if token.to_bytes().is_empty() {
            ri_printf!(PRINT_WARNING, "WARNING: no matching '}' found\n");
            return qfalse;
        }

        if c0(&token) == b'}' {
            break;
        }
        //
        // map <name>
        //
        else if is!(token, c"map") {
            token = COM_ParseExt(text, false);
            if token.to_bytes().is_empty() {
                ri_printf!(
                    PRINT_WARNING,
                    "WARNING: missing parameter for 'map' keyword in shader '%s'\n",
                    shader.name.as_ptr()
                );
                return qfalse;
            }

            if is!(token, c"$whiteimage") {
                stage.bundle[0].image[0] = Some(r.tr.whiteImage);
                continue;
            } else if is!(token, c"$lightmap") {
                stage.bundle[0].isLightmap = qtrue;
                if shader.lightmapIndex < 0 {
                    stage.bundle[0].image[0] = Some(r.tr.whiteImage);
                } else {
                    stage.bundle[0].image[0] = Some(r.tr.lightmaps[shader.lightmapIndex as usize]);
                }
                continue;
            } else {
                stage.bundle[0].image[0] = R_FindImageFile(
                    r,
                    &token,
                    (shader.noMipMaps == 0) as qboolean,
                    (shader.noPicMip == 0) as qboolean,
                    GL_REPEAT as c_int,
                );
                if stage.bundle[0].image[0].is_none() {
                    ri_printf!(
                        PRINT_WARNING,
                        "WARNING: R_FindImageFile could not find '%s' in shader '%s'\n",
                        token.as_ptr(),
                        shader.name.as_ptr()
                    );
                    return qfalse;
                }
            }
        }
        //
        // clampmap <name>
        //
        else if is!(token, c"clampmap") {
            token = COM_ParseExt(text, false);
            if token.to_bytes().is_empty() {
                ri_printf!(
                    PRINT_WARNING,
                    "WARNING: missing parameter for 'clampmap' keyword in shader '%s'\n",
                    shader.name.as_ptr()
                );
                return qfalse;
            }

            stage.bundle[0].image[0] = R_FindImageFile(
                r,
                &token,
                (shader.noMipMaps == 0) as qboolean,
                (shader.noPicMip == 0) as qboolean,
                GL_CLAMP as c_int,
            );
            if stage.bundle[0].image[0].is_none() {
                ri_printf!(
                    PRINT_WARNING,
                    "WARNING: R_FindImageFile could not find '%s' in shader '%s'\n",
                    token.as_ptr(),
                    shader.name.as_ptr()
                );
                return qfalse;
            }
        }
        //
        // animMap <frequency> <image1> .... <imageN>
        //
        else if is!(token, c"animMap") {
            token = COM_ParseExt(text, false);
            if token.to_bytes().is_empty() {
                ri_printf!(
                    PRINT_WARNING,
                    "WARNING: missing parameter for 'animMmap' keyword in shader '%s'\n",
                    shader.name.as_ptr()
                );
                return qfalse;
            }
            stage.bundle[0].imageAnimationSpeed = atof(&token) as f32;

            // parse up to MAX_IMAGE_ANIMATIONS animations
            loop {
                token = COM_ParseExt(text, false);
                if token.to_bytes().is_empty() {
                    break;
                }
                let num = stage.bundle[0].numImageAnimations;
                if num < MAX_IMAGE_ANIMATIONS {
                    stage.bundle[0].image[num as usize] = R_FindImageFile(
                        r,
                        &token,
                        (shader.noMipMaps == 0) as qboolean,
                        (shader.noPicMip == 0) as qboolean,
                        GL_REPEAT as c_int,
                    );
                    if stage.bundle[0].image[num as usize].is_none() {
                        ri_printf!(
                            PRINT_WARNING,
                            "WARNING: R_FindImageFile could not find '%s' in shader '%s'\n",
                            token.as_ptr(),
                            shader.name.as_ptr()
                        );
                        return qfalse;
                    }
                    stage.bundle[0].numImageAnimations += 1;
                }
            }
        } else if is!(token, c"videoMap") {
            token = COM_ParseExt(text, false);
            if token.to_bytes().is_empty() {
                ri_printf!(
                    PRINT_WARNING,
                    "WARNING: missing parameter for 'videoMmap' keyword in shader '%s'\n",
                    shader.name.as_ptr()
                );
                return qfalse;
            }
            stage.bundle[0].videoMapHandle =
                ri!(CIN_PlayCinematic(&token, 0, 0, 256, 256, (CIN_loop | CIN_silent | CIN_shader) as c_int));
            if stage.bundle[0].videoMapHandle != -1 {
                stage.bundle[0].isVideoMap = qtrue;
                // (the C indexes scratchImage unchecked)
                let h = stage.bundle[0].videoMapHandle;
                if h >= 0 && (h as usize) < r.tr.scratchImage.len() {
                    stage.bundle[0].image[0] = Some(r.tr.scratchImage[h as usize]);
                }
            }
        }
        //
        // alphafunc <func>
        //
        else if is!(token, c"alphaFunc") {
            token = COM_ParseExt(text, false);
            if token.to_bytes().is_empty() {
                ri_printf!(
                    PRINT_WARNING,
                    "WARNING: missing parameter for 'alphaFunc' keyword in shader '%s'\n",
                    shader.name.as_ptr()
                );
                return qfalse;
            }

            atestBits = NameToAFunc(&shader.name, &token) as c_int;
        }
        //
        // depthFunc <func>
        //
        else if is!(token, c"depthfunc") {
            token = COM_ParseExt(text, false);

            if token.to_bytes().is_empty() {
                ri_printf!(
                    PRINT_WARNING,
                    "WARNING: missing parameter for 'depthfunc' keyword in shader '%s'\n",
                    shader.name.as_ptr()
                );
                return qfalse;
            }

            if is!(token, c"lequal") {
                depthFuncBits = 0;
            } else if is!(token, c"equal") {
                depthFuncBits = GLS_DEPTHFUNC_EQUAL as c_int;
            } else {
                ri_printf!(
                    PRINT_WARNING,
                    "WARNING: unknown depthfunc '%s' in shader '%s'\n",
                    token.as_ptr(),
                    shader.name.as_ptr()
                );
                continue;
            }
        }
        //
        // detail
        //
        else if is!(token, c"detail") {
            stage.isDetail = qtrue;
        }
        //
        // blendfunc <srcFactor> <dstFactor>
        // or blendfunc <add|filter|blend>
        //
        else if is!(token, c"blendfunc") {
            token = COM_ParseExt(text, false);
            if token.to_bytes().is_empty() {
                ri_printf!(
                    PRINT_WARNING,
                    "WARNING: missing parm for blendFunc in shader '%s'\n",
                    shader.name.as_ptr()
                );
                continue;
            }
            // check for "simple" blends first
            if is!(token, c"add") {
                blendSrcBits = GLS_SRCBLEND_ONE as c_int;
                blendDstBits = GLS_DSTBLEND_ONE as c_int;
            } else if is!(token, c"filter") {
                blendSrcBits = GLS_SRCBLEND_DST_COLOR as c_int;
                blendDstBits = GLS_DSTBLEND_ZERO as c_int;
            } else if is!(token, c"blend") {
                blendSrcBits = GLS_SRCBLEND_SRC_ALPHA as c_int;
                blendDstBits = GLS_DSTBLEND_ONE_MINUS_SRC_ALPHA as c_int;
            } else {
                // complex double blends
                blendSrcBits = NameToSrcBlendMode(&shader.name, &token);

                token = COM_ParseExt(text, false);
                if token.to_bytes().is_empty() {
                    ri_printf!(
                        PRINT_WARNING,
                        "WARNING: missing parm for blendFunc in shader '%s'\n",
                        shader.name.as_ptr()
                    );
                    continue;
                }
                blendDstBits = NameToDstBlendMode(&shader.name, &token);
            }

            // clear depth mask for blended surfaces
            if depthMaskExplicit == 0 {
                depthMaskBits = 0;
            }
        }
        //
        // rgbGen
        //
        else if is!(token, c"rgbGen") {
            token = COM_ParseExt(text, false);
            if token.to_bytes().is_empty() {
                ri_printf!(
                    PRINT_WARNING,
                    "WARNING: missing parameters for rgbGen in shader '%s'\n",
                    shader.name.as_ptr()
                );
                continue;
            }

            if is!(token, c"wave") {
                ParseWaveForm(&shader.name, text, &mut stage.rgbWave);
                stage.rgbGen = CGEN_WAVEFORM;
            } else if is!(token, c"const") {
                // (uninitialised in the C if ParseVector fails)
                let mut color: vec3_t = [0.0; 3];

                ParseVector(&shader.name, text, 3, &mut color);
                stage.constantColor[0] = c_ftoi(255.0f32 * color[0]) as byte;
                stage.constantColor[1] = c_ftoi(255.0f32 * color[1]) as byte;
                stage.constantColor[2] = c_ftoi(255.0f32 * color[2]) as byte;

                stage.rgbGen = CGEN_CONST;
            } else if is!(token, c"identity") {
                stage.rgbGen = CGEN_IDENTITY;
            } else if is!(token, c"identityLighting") {
                stage.rgbGen = CGEN_IDENTITY_LIGHTING;
            } else if is!(token, c"entity") {
                stage.rgbGen = CGEN_ENTITY;
            } else if is!(token, c"oneMinusEntity") {
                stage.rgbGen = CGEN_ONE_MINUS_ENTITY;
            } else if is!(token, c"vertex") {
                stage.rgbGen = CGEN_VERTEX;
                if stage.alphaGen == 0 {
                    stage.alphaGen = AGEN_VERTEX;
                }
            } else if is!(token, c"exactVertex") {
                stage.rgbGen = CGEN_EXACT_VERTEX;
            } else if is!(token, c"lightingDiffuse") {
                stage.rgbGen = CGEN_LIGHTING_DIFFUSE;
            } else if is!(token, c"oneMinusVertex") {
                stage.rgbGen = CGEN_ONE_MINUS_VERTEX;
            } else {
                ri_printf!(
                    PRINT_WARNING,
                    "WARNING: unknown rgbGen parameter '%s' in shader '%s'\n",
                    token.as_ptr(),
                    shader.name.as_ptr()
                );
                continue;
            }
        }
        //
        // alphaGen
        //
        else if is!(token, c"alphaGen") {
            token = COM_ParseExt(text, false);
            if token.to_bytes().is_empty() {
                ri_printf!(
                    PRINT_WARNING,
                    "WARNING: missing parameters for alphaGen in shader '%s'\n",
                    shader.name.as_ptr()
                );
                continue;
            }

            if is!(token, c"wave") {
                ParseWaveForm(&shader.name, text, &mut stage.alphaWave);
                stage.alphaGen = AGEN_WAVEFORM;
            } else if is!(token, c"const") {
                token = COM_ParseExt(text, false);
                stage.constantColor[3] = c_dtoi(255.0 * atof(&token)) as byte;
                stage.alphaGen = AGEN_CONST;
            } else if is!(token, c"identity") {
                stage.alphaGen = AGEN_IDENTITY;
            } else if is!(token, c"entity") {
                stage.alphaGen = AGEN_ENTITY;
            } else if is!(token, c"oneMinusEntity") {
                stage.alphaGen = AGEN_ONE_MINUS_ENTITY;
            } else if is!(token, c"vertex") {
                stage.alphaGen = AGEN_VERTEX;
            } else if is!(token, c"lightingSpecular") {
                stage.alphaGen = AGEN_LIGHTING_SPECULAR;
            } else if is!(token, c"oneMinusVertex") {
                stage.alphaGen = AGEN_ONE_MINUS_VERTEX;
            } else if is!(token, c"portal") {
                stage.alphaGen = AGEN_PORTAL;
                token = COM_ParseExt(text, false);
                if token.to_bytes().is_empty() {
                    shader.portalRange = 256.0;
                    ri_printf!(
                        PRINT_WARNING,
                        "WARNING: missing range parameter for alphaGen portal in shader '%s', defaulting to 256\n",
                        shader.name.as_ptr()
                    );
                } else {
                    shader.portalRange = atof(&token) as f32;
                }
            } else {
                ri_printf!(
                    PRINT_WARNING,
                    "WARNING: unknown alphaGen parameter '%s' in shader '%s'\n",
                    token.as_ptr(),
                    shader.name.as_ptr()
                );
                continue;
            }
        }
        //
        // tcGen <function>
        //
        else if is!(token, c"texgen") || is!(token, c"tcGen") {
            token = COM_ParseExt(text, false);
            if token.to_bytes().is_empty() {
                ri_printf!(PRINT_WARNING, "WARNING: missing texgen parm in shader '%s'\n", shader.name.as_ptr());
                continue;
            }

            if is!(token, c"environment") {
                stage.bundle[0].tcGen = TCGEN_ENVIRONMENT_MAPPED;
            } else if is!(token, c"lightmap") {
                stage.bundle[0].tcGen = TCGEN_LIGHTMAP;
            } else if is!(token, c"texture") || is!(token, c"base") {
                stage.bundle[0].tcGen = TCGEN_TEXTURE;
            } else if is!(token, c"vector") {
                ParseVector(&shader.name, text, 3, &mut stage.bundle[0].tcGenVectors[0]);
                ParseVector(&shader.name, text, 3, &mut stage.bundle[0].tcGenVectors[1]);

                stage.bundle[0].tcGen = TCGEN_VECTOR;
            } else {
                ri_printf!(PRINT_WARNING, "WARNING: unknown texgen parm in shader '%s'\n", shader.name.as_ptr());
            }
        }
        //
        // tcMod <type> <...>
        //
        else if is!(token, c"tcMod") {
            const BUFFER_SIZE: usize = 1024;
            let mut buffer: Vec<c_char> = Vec::new();

            loop {
                token = COM_ParseExt(text, false);
                if token.to_bytes().is_empty() {
                    break;
                }
                // (unbounded strcat in the C)
                strcat_bounded(&mut buffer, &token, BUFFER_SIZE);
                strcat_bounded(&mut buffer, c" ", BUFFER_SIZE);
            }
            buffer.push(0);

            ParseTexMod(&shader.name, &mut Some(&buffer[..]), stage);

            continue;
        }
        //
        // depthmask
        //
        else if is!(token, c"depthwrite") {
            depthMaskBits = GLS_DEPTHMASK_TRUE as c_int;
            depthMaskExplicit = qtrue;

            continue;
        } else {
            ri_printf!(
                PRINT_WARNING,
                "WARNING: unknown parameter '%s' in shader '%s'\n",
                token.as_ptr(),
                shader.name.as_ptr()
            );
            return qfalse;
        }
    }

    //
    // if cgen isn't explicitly specified, use either identity or identitylighting
    //
    if stage.rgbGen == CGEN_BAD {
        if blendSrcBits == 0
            || blendSrcBits == GLS_SRCBLEND_ONE as c_int
            || blendSrcBits == GLS_SRCBLEND_SRC_ALPHA as c_int
        {
            stage.rgbGen = CGEN_IDENTITY_LIGHTING;
        } else {
            stage.rgbGen = CGEN_IDENTITY;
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
    if stage.alphaGen == CGEN_IDENTITY {
        if stage.rgbGen == CGEN_IDENTITY || stage.rgbGen == CGEN_LIGHTING_DIFFUSE {
            stage.alphaGen = AGEN_SKIP;
        }
    }

    //
    // compute state bits
    //
    stage.stateBits = (depthMaskBits | blendSrcBits | blendDstBits | atestBits | depthFuncBits) as c_uint;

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
fn ParseDeform(shader: &mut shader_t, text: Text) {
    let mut token = next_or_return!(shader.name, text, "WARNING: missing deform parm in shader '%s'\n");

    if shader.numDeforms == MAX_SHADER_DEFORMS {
        ri_printf!(PRINT_WARNING, "WARNING: MAX_SHADER_DEFORMS in '%s'\n", shader.name.as_ptr());
        return;
    }

    let ds = &mut shader.deforms[shader.numDeforms as usize];
    shader.numDeforms += 1;

    if is!(token, c"projectionShadow") {
        ds.deformation = DEFORM_PROJECTION_SHADOW;
        return;
    }

    if is!(token, c"autosprite") {
        ds.deformation = DEFORM_AUTOSPRITE;
        return;
    }

    if is!(token, c"autosprite2") {
        ds.deformation = DEFORM_AUTOSPRITE2;
        return;
    }

    if Q_stricmpn(&token, c"text", 4) == 0 {
        let mut n: c_int = token.to_bytes_with_nul()[4] as c_char as c_int - b'0' as c_int;
        if !(0..=7).contains(&n) {
            n = 0;
        }
        ds.deformation = (DEFORM_TEXT0 as c_int + n) as deform_t;
        return;
    }

    if is!(token, c"bulge") {
        token = next_or_return!(shader.name, text, "WARNING: missing deformVertexes bulge parm in shader '%s'\n");
        ds.bulgeWidth = atof(&token) as f32;

        token = next_or_return!(shader.name, text, "WARNING: missing deformVertexes bulge parm in shader '%s'\n");
        ds.bulgeHeight = atof(&token) as f32;

        token = next_or_return!(shader.name, text, "WARNING: missing deformVertexes bulge parm in shader '%s'\n");
        ds.bulgeSpeed = atof(&token) as f32;
        ds.deformation = DEFORM_BULGE;
        return;
    }

    if is!(token, c"wave") {
        token = next_or_return!(shader.name, text, "WARNING: missing deformVertexes parm in shader '%s'\n");

        if atof(&token) != 0.0 {
            ds.deformationSpread = (1.0f64 / atof(&token)) as f32;
        } else {
            ds.deformationSpread = 100.0f32;
            ri_printf!(
                PRINT_WARNING,
                "WARNING: illegal div value of 0 in deformVertexes command for shader '%s'\n",
                shader.name.as_ptr()
            );
        }

        ParseWaveForm(&shader.name, text, &mut ds.deformationWave);
        ds.deformation = DEFORM_WAVE;
        return;
    }

    if is!(token, c"normal") {
        token = next_or_return!(shader.name, text, "WARNING: missing deformVertexes parm in shader '%s'\n");
        ds.deformationWave.amplitude = atof(&token) as f32;

        token = next_or_return!(shader.name, text, "WARNING: missing deformVertexes parm in shader '%s'\n");
        ds.deformationWave.frequency = atof(&token) as f32;

        ds.deformation = DEFORM_NORMALS;
        return;
    }

    if is!(token, c"move") {
        for i in 0..3 {
            token = next_or_return!(shader.name, text, "WARNING: missing deformVertexes parm in shader '%s'\n");
            ds.moveVector[i] = atof(&token) as f32;
        }

        ParseWaveForm(&shader.name, text, &mut ds.deformationWave);
        ds.deformation = DEFORM_MOVE;
        return;
    }

    ri_printf!(
        PRINT_WARNING,
        "WARNING: unknown deformVertexes subtype '%s' found in shader '%s'\n",
        token.as_ptr(),
        shader.name.as_ptr()
    );
}

/// `token_suf.tga` in a MAX_QPATH buffer, as the C's Com_sprintf makes it
fn sky_path(token: &CStr, suf: &str) -> [c_char; MAX_QPATH as usize] {
    let mut pathname = [0 as c_char; MAX_QPATH as usize];
    let mut s = token.to_bytes().to_vec();
    s.push(b'_');
    s.extend_from_slice(suf.as_bytes());
    s.extend_from_slice(b".tga");
    Q_strncpyz(&mut pathname, &CString::new(s).unwrap_or_default());
    pathname
}

/// skyParms <outerbox> <cloudheight> <innerbox>
fn ParseSkyParms(r: &mut Renderer, shader: &mut shader_t, text: Text) {
    const suf: [&str; 6] = ["rt", "bk", "lf", "ft", "up", "dn"];

    // outerbox
    let mut token = next_or_return!(shader.name, text, "WARNING: 'skyParms' missing parameter in shader '%s'\n");
    if token.to_bytes() != b"-" {
        for i in 0..6 {
            let pathname = sky_path(&token, suf[i]);
            shader.sky.outerbox[i] = R_FindImageFile(r, cstr(&pathname), qtrue, qtrue, GL_CLAMP as c_int);
            if shader.sky.outerbox[i].is_none() {
                shader.sky.outerbox[i] = Some(r.tr.defaultImage);
            }
        }
    }

    // cloudheight
    token = next_or_return!(shader.name, text, "WARNING: 'skyParms' missing parameter in shader '%s'\n");
    shader.sky.cloudHeight = atof(&token) as f32;
    if shader.sky.cloudHeight == 0.0 {
        shader.sky.cloudHeight = 512.0;
    }
    R_InitSkyTexCoords(r, shader.sky.cloudHeight);

    // innerbox
    token = next_or_return!(shader.name, text, "WARNING: 'skyParms' missing parameter in shader '%s'\n");
    if token.to_bytes() != b"-" {
        for i in 0..6 {
            let pathname = sky_path(&token, suf[i]);
            shader.sky.innerbox[i] = R_FindImageFile(r, cstr(&pathname), qtrue, qtrue, GL_REPEAT as c_int);
            if shader.sky.innerbox[i].is_none() {
                shader.sky.innerbox[i] = Some(r.tr.defaultImage);
            }
        }
    }

    shader.isSky = qtrue;
}

pub(crate) fn ParseSort(shader: &mut shader_t, text: Text) {
    let token = next_or_return!(shader.name, text, "WARNING: missing sort parameter in shader '%s'\n");

    if is!(token, c"portal") {
        shader.sort = SS_PORTAL as f32;
    } else if is!(token, c"sky") {
        shader.sort = SS_ENVIRONMENT as f32;
    } else if is!(token, c"opaque") {
        shader.sort = SS_OPAQUE as f32;
    } else if is!(token, c"decal") {
        shader.sort = SS_DECAL as f32;
    } else if is!(token, c"seeThrough") {
        shader.sort = SS_SEE_THROUGH as f32;
    } else if is!(token, c"banner") {
        shader.sort = SS_BANNER as f32;
    } else if is!(token, c"additive") {
        shader.sort = SS_BLEND1 as f32;
    } else if is!(token, c"nearest") {
        shader.sort = SS_NEAREST as f32;
    } else if is!(token, c"underwater") {
        shader.sort = SS_UNDERWATER as f32;
    } else {
        shader.sort = atof(&token) as f32;
    }
}

// this table is also present in q3map, whose clearSolid column the
// renderer never read (#if 0 in ParseSurfaceParm)

macro_rules! ip {
    ($name:expr, $surf:expr, $contents:expr) => {
        infoParm_t { name: $name, surfaceFlags: $surf as c_int, contents: $contents as c_int }
    };
}

pub(crate) const infoParms: [infoParm_t; 32] = [
    // server relevant contents
    ip!(c"water", 0, CONTENTS_WATER),
    ip!(c"slime", 0, CONTENTS_SLIME), // mildly damaging
    ip!(c"lava", 0, CONTENTS_LAVA),   // very damaging
    ip!(c"playerclip", 0, CONTENTS_PLAYERCLIP),
    ip!(c"monsterclip", 0, CONTENTS_MONSTERCLIP),
    ip!(c"nodrop", 0, CONTENTS_NODROP), // don't drop items or leave bodies (death fog, lava, etc)
    ip!(c"nonsolid", SURF_NONSOLID, 0), // clears the solid flag
    // utility relevant attributes
    ip!(c"origin", 0, CONTENTS_ORIGIN),               // center of rotating brushes
    ip!(c"trans", 0, CONTENTS_TRANSLUCENT),           // don't eat contained surfaces
    ip!(c"detail", 0, CONTENTS_DETAIL),               // don't include in structural bsp
    ip!(c"structural", 0, CONTENTS_STRUCTURAL),       // force into structural bsp even if trnas
    ip!(c"areaportal", 0, CONTENTS_AREAPORTAL),       // divides areas
    ip!(c"clusterportal", 0, CONTENTS_CLUSTERPORTAL), // for bots
    ip!(c"donotenter", 0, CONTENTS_DONOTENTER),       // for bots
    ip!(c"fog", 0, CONTENTS_FOG),                     // carves surfaces entering
    ip!(c"sky", SURF_SKY, 0),                         // emit light from an environment map
    ip!(c"lightfilter", SURF_LIGHTFILTER, 0),         // filter light going through it
    ip!(c"alphashadow", SURF_ALPHASHADOW, 0),         // test light on a per-pixel basis
    ip!(c"hint", SURF_HINT, 0),                       // use as a primary splitter
    // server attributes
    ip!(c"slick", SURF_SLICK, 0),
    ip!(c"noimpact", SURF_NOIMPACT, 0), // don't make impact explosions or marks
    ip!(c"nomarks", SURF_NOMARKS, 0),   // don't make impact marks, but still explode
    ip!(c"ladder", SURF_LADDER, 0),
    ip!(c"nodamage", SURF_NODAMAGE, 0),
    ip!(c"metalsteps", SURF_METALSTEPS, 0),
    ip!(c"flesh", SURF_FLESH, 0),
    ip!(c"nosteps", SURF_NOSTEPS, 0),
    // drawsurf attributes
    ip!(c"nodraw", SURF_NODRAW, 0),         // don't generate a drawsurface (or a lightmap)
    ip!(c"pointlight", SURF_POINTLIGHT, 0), // sample lighting at vertexes
    ip!(c"nolightmap", SURF_NOLIGHTMAP, 0), // don't generate a lightmap
    ip!(c"nodlight", SURF_NODLIGHT, 0),     // don't ever add dynamic lights
    ip!(c"dust", SURF_DUST, 0),             // leave a dust trail when walking on this surface
];

/// surfaceparm <name>
fn ParseSurfaceParm(shader: &mut shader_t, text: Text) {
    let token = COM_ParseExt(text, false);
    for p in infoParms.iter() {
        if Q_stricmp(&token, p.name) == 0 {
            shader.surfaceFlags |= p.surfaceFlags;
            shader.contentFlags |= p.contents;
            break;
        }
    }
}

/// The current text pointer is at the explicit text definition of the
/// shader. Parse it into the working shader. Later functions will optimize
/// it.
fn ParseShader(r: &mut Renderer, w: &mut Work, text: Text) -> qboolean {
    let mut token: CString;
    let mut s: usize = 0;

    token = COM_ParseExt(text, true);
    if c0(&token) != b'{' {
        ri_printf!(
            PRINT_WARNING,
            "WARNING: expecting '{', found '%s' instead in shader '%s'\n",
            token.as_ptr(),
            w.shader.name.as_ptr()
        );
        return qfalse;
    }

    loop {
        token = COM_ParseExt(text, true);
        if token.to_bytes().is_empty() {
            ri_printf!(PRINT_WARNING, "WARNING: no concluding '}' in shader %s\n", w.shader.name.as_ptr());
            return qfalse;
        }

        // end of shader definition
        if c0(&token) == b'}' {
            break;
        }
        // stage definition
        else if c0(&token) == b'{' {
            // (no bound in the C: it writes past stages[])
            if s >= MAX_SHADER_STAGES as usize {
                ri_printf!(PRINT_WARNING, "WARNING: too many stages in shader %s\n", w.shader.name.as_ptr());
                return qfalse;
            }
            let mut stage = std::mem::take(&mut w.stages[s]);
            let ok = ParseStage(r, &mut w.shader, &mut stage, text);
            w.stages[s] = stage;
            if ok == 0 {
                return qfalse;
            }
            w.stages[s].active = qtrue;
            s += 1;
            continue;
        }
        // skip stuff that only the QuakeEdRadient needs
        else if Q_stricmpn(&token, c"qer", 3) == 0 {
            SkipRestOfLine(text);
            continue;
        }
        // sun parms: the colour and intensity are for q3map; the direction
        // lights entities when the map has no light grid
        else if is!(token, c"q3map_sun") {
            let mut a: f32;
            let mut b: f32;

            for _ in 0..4 {
                COM_ParseExt(text, false);
            }

            token = COM_ParseExt(text, false);
            a = atof(&token) as f32;
            a = ((a / 180.0f32) as f64 * M_PI) as f32;

            token = COM_ParseExt(text, false);
            b = atof(&token) as f32;
            b = ((b / 180.0f32) as f64 * M_PI) as f32;

            r.tr.sunDirection[0] = ((a as f64).cos() * (b as f64).cos()) as f32;
            r.tr.sunDirection[1] = ((a as f64).sin() * (b as f64).cos()) as f32;
            r.tr.sunDirection[2] = (b as f64).sin() as f32;
        } else if is!(token, c"deformVertexes") {
            ParseDeform(&mut w.shader, text);
            continue;
        } else if is!(token, c"tesssize") {
            SkipRestOfLine(text);
            continue;
        } else if is!(token, c"clampTime") {
            token = COM_ParseExt(text, false);
            if !token.to_bytes().is_empty() {
                w.shader.clampTime = atof(&token) as f32;
            }
        }
        // skip stuff that only the q3map needs
        else if Q_stricmpn(&token, c"q3map", 5) == 0 {
            SkipRestOfLine(text);
            continue;
        }
        // skip stuff that only q3map or the server needs
        else if is!(token, c"surfaceParm") {
            ParseSurfaceParm(&mut w.shader, text);
            continue;
        }
        // no mip maps
        else if is!(token, c"nomipmaps") {
            w.shader.noMipMaps = qtrue;
            w.shader.noPicMip = qtrue;
            continue;
        }
        // no picmip adjustment
        else if is!(token, c"nopicmip") {
            w.shader.noPicMip = qtrue;
            continue;
        }
        // polygonOffset
        else if is!(token, c"polygonOffset") {
            w.shader.polygonOffset = qtrue;
            continue;
        }
        // entityMergable, allowing sprite surfaces from multiple entities
        // to be merged into one batch.  This is a savings for smoke
        // puffs and blood, but can't be used for anything where the
        // shader calcs (not the surface function) reference the entity color or scroll
        else if is!(token, c"entityMergable") {
            w.shader.entityMergable = qtrue;
            continue;
        }
        // fogParms
        else if is!(token, c"fogParms") {
            if ParseVector(&w.shader.name, text, 3, &mut w.shader.fogParms.color) == 0 {
                return qfalse;
            }

            token = COM_ParseExt(text, false);
            if token.to_bytes().is_empty() {
                ri_printf!(
                    PRINT_WARNING,
                    "WARNING: missing parm for 'fogParms' keyword in shader '%s'\n",
                    w.shader.name.as_ptr()
                );
                continue;
            }
            w.shader.fogParms.depthForOpaque = atof(&token) as f32;

            // skip any old gradient directions
            SkipRestOfLine(text);
            continue;
        }
        // portal
        else if is!(token, c"portal") {
            w.shader.sort = SS_PORTAL as f32;
            continue;
        }
        // skyparms <cloudheight> <outerbox> <innerbox>
        else if is!(token, c"skyparms") {
            ParseSkyParms(r, &mut w.shader, text);
            continue;
        }
        // light <value> determines flaring in q3map, not needed here
        else if is!(token, c"light") {
            COM_ParseExt(text, false);
            continue;
        }
        // cull <face>
        else if is!(token, c"cull") {
            token = COM_ParseExt(text, false);
            if token.to_bytes().is_empty() {
                ri_printf!(PRINT_WARNING, "WARNING: missing cull parms in shader '%s'\n", w.shader.name.as_ptr());
                continue;
            }

            if is!(token, c"none") || is!(token, c"twosided") || is!(token, c"disable") {
                w.shader.cullType = CT_TWO_SIDED;
            } else if is!(token, c"back") || is!(token, c"backside") || is!(token, c"backsided") {
                w.shader.cullType = CT_BACK_SIDED;
            } else {
                ri_printf!(
                    PRINT_WARNING,
                    "WARNING: invalid cull parm '%s' in shader '%s'\n",
                    token.as_ptr(),
                    w.shader.name.as_ptr()
                );
            }
            continue;
        }
        // sort
        else if is!(token, c"sort") {
            ParseSort(&mut w.shader, text);
            continue;
        } else {
            ri_printf!(
                PRINT_WARNING,
                "WARNING: unknown general shader parameter '%s' in '%s'\n",
                token.as_ptr(),
                w.shader.name.as_ptr()
            );
            return qfalse;
        }
    }

    //
    // ignore shaders that don't have any stages, unless it is a sky or fog
    //
    if s == 0 && w.shader.isSky == 0 && (w.shader.contentFlags & CONTENTS_FOG) == 0 {
        return qfalse;
    }

    w.shader.explicitlyDefined = qtrue;

    qtrue
}

/*
========================================================================================

SHADER OPTIMIZATION AND FOGGING

========================================================================================
*/

/// See if we can use on of the simple fastpath stage functions,
/// otherwise set to the generic stage function
fn ComputeStageIteratorFunc(w: &mut Work) {
    w.shader.optimalStageIteratorFunc = Some(RB_StageIteratorGeneric);

    //
    // see if this should go into the sky path
    //
    if w.shader.isSky != 0 {
        w.shader.optimalStageIteratorFunc = Some(RB_StageIteratorSky);
        return;
    }

    if r_ignoreFastPath.get().integer() != 0 {
        return;
    }

    //
    // see if this can go into the vertex lit fast path
    //
    if w.shader.numUnfoggedPasses == 1 {
        if w.stages[0].rgbGen == CGEN_LIGHTING_DIFFUSE {
            if w.stages[0].alphaGen == AGEN_IDENTITY {
                if w.stages[0].bundle[0].tcGen == TCGEN_TEXTURE {
                    if w.shader.polygonOffset == 0 {
                        if w.shader.multitextureEnv == 0 {
                            if w.shader.numDeforms == 0 {
                                w.shader.optimalStageIteratorFunc = Some(RB_StageIteratorVertexLitTexture);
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
    if w.shader.numUnfoggedPasses == 1 {
        if (w.stages[0].rgbGen == CGEN_IDENTITY) && (w.stages[0].alphaGen == AGEN_IDENTITY) {
            if w.stages[0].bundle[0].tcGen == TCGEN_TEXTURE && w.stages[0].bundle[1].tcGen == TCGEN_LIGHTMAP {
                if w.shader.polygonOffset == 0 {
                    if w.shader.numDeforms == 0 {
                        if w.shader.multitextureEnv != 0 {
                            w.shader.optimalStageIteratorFunc = Some(RB_StageIteratorLightmappedMultitexture);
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

const collapse: [collapse_t; 9] = [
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

/// memcmp of two waveForms: their bytes (the fields are all 4 bytes, no padding)
fn wave_same(a: &waveForm_t, b: &waveForm_t) -> bool {
    a.func == b.func
        && a.base.to_bits() == b.base.to_bits()
        && a.amplitude.to_bits() == b.amplitude.to_bits()
        && a.phase.to_bits() == b.phase.to_bits()
        && a.frequency.to_bits() == b.frequency.to_bits()
}

/// Attempt to combine two stages into a single multitexture stage
/// FIXME: I think modulated add + modulated add collapses incorrectly
fn CollapseMultitexture(r: &Renderer, w: &mut Work) -> qboolean {
    let mut abits: c_int;
    let mut bbits: c_int;
    let mut i: usize;

    if !multitexture(r) {
        return qfalse;
    }

    // make sure both stages are active
    if w.stages[0].active == 0 || w.stages[1].active == 0 {
        return qfalse;
    }

    abits = w.stages[0].stateBits as c_int;
    bbits = w.stages[1].stateBits as c_int;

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
    if collapse[i].multitextureEnv == GL_ADD as c_int && r.glConfig.textureEnvAddAvailable == 0 {
        return qfalse;
    }

    // make sure waveforms have identical parameters
    if (w.stages[0].rgbGen != w.stages[1].rgbGen) || (w.stages[0].alphaGen != w.stages[1].alphaGen) {
        return qfalse;
    }

    // an add collapse can only have identity colors
    if collapse[i].multitextureEnv == GL_ADD as c_int && w.stages[0].rgbGen != CGEN_IDENTITY {
        return qfalse;
    }

    if w.stages[0].rgbGen == CGEN_WAVEFORM {
        if !wave_same(&w.stages[0].rgbWave, &w.stages[1].rgbWave) {
            return qfalse;
        }
    }
    if w.stages[0].alphaGen == CGEN_WAVEFORM {
        if !wave_same(&w.stages[0].alphaWave, &w.stages[1].alphaWave) {
            return qfalse;
        }
    }

    // make sure that lightmaps are in bundle 1 for 3dfx
    if w.stages[0].bundle[0].isLightmap != 0 {
        let tmpBundle: textureBundle_t = w.stages[0].bundle[0].clone();
        w.stages[0].bundle[0] = w.stages[1].bundle[0].clone();
        w.stages[0].bundle[1] = tmpBundle;
    } else {
        w.stages[0].bundle[1] = w.stages[1].bundle[0].clone();
    }

    // set the new blend state bits
    w.shader.multitextureEnv = collapse[i].multitextureEnv;
    w.stages[0].stateBits &= !(GLS_DSTBLEND_BITS | GLS_SRCBLEND_BITS);
    w.stages[0].stateBits |= collapse[i].multitextureBlend as c_uint;

    //
    // move down subsequent shaders
    //
    for k in 1..MAX_SHADER_STAGES as usize - 1 {
        w.stages[k] = w.stages[k + 1].clone();
    }
    w.stages[MAX_SHADER_STAGES as usize - 1] = shaderStage_t::default();

    qtrue
}

/// FixRenderCommandList
/// https://zerowing.idsoftware.com/bugzilla/show_bug.cgi?id=493
/// Arnout: this is a nasty issue. Shaders can be registered after drawsurfaces are generated
/// but before the frame is rendered. This will, for the duration of one frame, cause drawsurfaces
/// to be rendered with bad shaders. To fix this, need to go through all render commands and fix
/// sortedIndex.
fn FixRenderCommandList(r: &mut Renderer, newShader: c_int) {
    for cmd in r.backEndData.commands.cmds.iter() {
        match cmd {
            RenderCmd::SetColor(_) | RenderCmd::StretchPic { .. } | RenderCmd::DrawBuffer | RenderCmd::SwapBuffers => {}
            RenderCmd::DrawSurfs { first, num, .. } => {
                for i in 0..*num as usize {
                    let drawSurf = &mut r.backEndData.drawSurfs[*first + i];
                    // R_DecomposeSort
                    let fogNum = ((drawSurf.sort >> QSORT_FOGNUM_SHIFT) & 31) as c_int;
                    let entityNum = ((drawSurf.sort >> QSORT_ENTITYNUM_SHIFT) & 1023) as c_int;
                    let dlightMap = (drawSurf.sort & 3) as c_int;
                    let mut sortedIndex =
                        ((drawSurf.sort >> QSORT_SHADERNUM_SHIFT) & (MAX_SHADERS as c_uint - 1)) as c_int;
                    if sortedIndex >= newShader {
                        sortedIndex += 1;
                        drawSurf.sort = ((sortedIndex << QSORT_SHADERNUM_SHIFT)
                            | entityNum
                            | (fogNum << QSORT_FOGNUM_SHIFT)
                            | dlightMap) as c_uint;
                    }
                }
            }
            // the C's default: RC_END_OF_LIST, and the commands it does not list
            RenderCmd::Screenshot { .. } => return,
        }
    }
}

/// Positions the most recently created shader in the tr.sortedShaders[]
/// array so that the shader->sort key is sorted reletive to the other
/// shaders.
///
/// Sets shader->sortedIndex
fn SortNewShader(r: &mut Renderer) {
    let numShaders = r.tr.shaders.len();
    let newShader = numShaders - 1;
    let sort = r.tr.shaders[newShader].sort;

    let mut i = numShaders as c_int - 2;
    while i >= 0 {
        let at = r.tr.sortedShaders[i as usize];
        if r.tr.shaders[at].sort <= sort {
            break;
        }
        r.tr.sortedShaders[(i + 1) as usize] = at;
        r.tr.shaders[at].sortedIndex += 1;
        i -= 1;
    }

    // Arnout: fix rendercommandlist
    // https://zerowing.idsoftware.com/bugzilla/show_bug.cgi?id=493
    FixRenderCommandList(r, i + 1);

    r.tr.shaders[newShader].sortedIndex = i + 1;
    r.tr.sortedShaders[(i + 1) as usize] = newShader;
}

fn GeneratePermanentShader(r: &mut Renderer, w: &Work) -> ShaderId {
    if r.tr.shaders.len() == MAX_SHADERS as usize {
        ri_printf!(PRINT_WARNING, "WARNING: GeneratePermanentShader - MAX_SHADERS hit\n");
        return r.tr.defaultShader;
    }

    let mut newShader = w.shader.clone();

    if w.shader.sort <= SS_OPAQUE as f32 {
        newShader.fogPass = FP_EQUAL;
    } else if w.shader.contentFlags & CONTENTS_FOG != 0 {
        newShader.fogPass = FP_LE;
    }

    let id = r.tr.shaders.len();
    newShader.index = id as c_int;
    newShader.sortedIndex = id as c_int;

    let mut stages: Vec<shaderStage_t> = Vec::new();
    let mut i: usize = 0;
    while (i as c_int) < newShader.numUnfoggedPasses {
        if w.stages[i].active == 0 {
            break;
        }
        // (the texMods are owned by the stage's bundles: the clone copies
        // exactly numTexMods of them)
        stages.push(w.stages[i].clone());
        i += 1;
    }
    newShader.stages = Rc::from(stages);

    r.tr.shaders.push(newShader);
    r.tr.sortedShaders.push(id);

    SortNewShader(r);

    let hash = generateHashValue(cstr(&r.tr.shaders[id].name), FILE_HASH_SIZE);
    r.tr.shaders[id].next = r.shaders.hashTable[hash];
    r.shaders.hashTable[hash] = Some(id);

    id
}

/// If vertex lighting is enabled, only render a single
/// pass, trying to guess which is the correct one to best aproximate
/// what it is supposed to look like.
fn VertexLightingCollapse(w: &mut Work) {
    let mut rank: c_int;

    // if we aren't opaque, just use the first pass
    if w.shader.sort == SS_OPAQUE as f32 {
        // pick the best texture for the single pass
        let mut bestStage: usize = 0;
        let mut bestImageRank: c_int = -999999;

        for stage in 0..MAX_SHADER_STAGES as usize {
            let pStage = &w.stages[stage];

            if pStage.active == 0 {
                break;
            }
            rank = 0;

            if pStage.bundle[0].isLightmap != 0 {
                rank -= 100;
            }
            if pStage.bundle[0].tcGen != TCGEN_TEXTURE {
                rank -= 5;
            }
            if pStage.bundle[0].numTexMods != 0 {
                rank -= 5;
            }
            if pStage.rgbGen != CGEN_IDENTITY && pStage.rgbGen != CGEN_IDENTITY_LIGHTING {
                rank -= 3;
            }

            if rank > bestImageRank {
                bestImageRank = rank;
                bestStage = stage;
            }
        }

        w.stages[0].bundle[0] = w.stages[bestStage].bundle[0].clone();
        w.stages[0].stateBits &= !(GLS_DSTBLEND_BITS | GLS_SRCBLEND_BITS);
        w.stages[0].stateBits |= GLS_DEPTHMASK_TRUE;
        if w.shader.lightmapIndex == LIGHTMAP_NONE {
            w.stages[0].rgbGen = CGEN_LIGHTING_DIFFUSE;
        } else {
            w.stages[0].rgbGen = CGEN_EXACT_VERTEX;
        }
        w.stages[0].alphaGen = AGEN_SKIP;
    } else {
        // don't use a lightmap (tesla coils)
        if w.stages[0].bundle[0].isLightmap != 0 {
            w.stages[0] = w.stages[1].clone();
        }

        // if we were in a cross-fade cgen, hack it to normal
        if w.stages[0].rgbGen == CGEN_ONE_MINUS_ENTITY || w.stages[1].rgbGen == CGEN_ONE_MINUS_ENTITY {
            w.stages[0].rgbGen = CGEN_IDENTITY_LIGHTING;
        }
        if (w.stages[0].rgbGen == CGEN_WAVEFORM && w.stages[0].rgbWave.func == GF_SAWTOOTH)
            && (w.stages[1].rgbGen == CGEN_WAVEFORM && w.stages[1].rgbWave.func == GF_INVERSE_SAWTOOTH)
        {
            w.stages[0].rgbGen = CGEN_IDENTITY_LIGHTING;
        }
        if (w.stages[0].rgbGen == CGEN_WAVEFORM && w.stages[0].rgbWave.func == GF_INVERSE_SAWTOOTH)
            && (w.stages[1].rgbGen == CGEN_WAVEFORM && w.stages[1].rgbWave.func == GF_SAWTOOTH)
        {
            w.stages[0].rgbGen = CGEN_IDENTITY_LIGHTING;
        }
    }

    for stage in 1..MAX_SHADER_STAGES as usize {
        if w.stages[stage].active == 0 {
            break;
        }

        w.stages[stage] = shaderStage_t::default();
    }
}

/// Returns the new shader (an index in `tr.shaders`) with all the needed
/// info from the current working shader
fn FinishShader(r: &mut Renderer, w: &mut Work) -> ShaderId {
    let mut stage: usize;
    let mut hasLightmapStage: qboolean = qfalse;
    let vertexLightmap: qboolean = qfalse;

    //
    // set sky stuff appropriate
    //
    if w.shader.isSky != 0 {
        w.shader.sort = SS_ENVIRONMENT as f32;
    }

    //
    // set polygon offset
    //
    if w.shader.polygonOffset != 0 && w.shader.sort == 0.0 {
        w.shader.sort = SS_DECAL as f32;
    }

    //
    // set appropriate stage information
    //
    stage = 0;
    while stage < MAX_SHADER_STAGES as usize {
        if w.stages[stage].active == 0 {
            break;
        }

        // check for a missing texture
        if w.stages[stage].bundle[0].image[0].is_none() {
            ri_printf!(PRINT_WARNING, "Shader %s has a stage with no image\n", w.shader.name.as_ptr());
            w.stages[stage].active = qfalse;
            stage += 1;
            continue;
        }

        //
        // ditch this stage if it's detail and detail textures are disabled
        //
        if w.stages[stage].isDetail != 0 && r_detailTextures.get().integer() == 0 {
            if stage < (MAX_SHADER_STAGES as usize - 1) {
                for k in stage..MAX_SHADER_STAGES as usize - 1 {
                    w.stages[k] = w.stages[k + 1].clone();
                }
                w.stages[stage + 1] = shaderStage_t::default();
            }
            stage += 1;
            continue;
        }

        //
        // default texture coordinate generation
        //
        if w.stages[stage].bundle[0].isLightmap != 0 {
            if w.stages[stage].bundle[0].tcGen == TCGEN_BAD {
                w.stages[stage].bundle[0].tcGen = TCGEN_LIGHTMAP;
            }
            hasLightmapStage = qtrue;
        } else {
            if w.stages[stage].bundle[0].tcGen == TCGEN_BAD {
                w.stages[stage].bundle[0].tcGen = TCGEN_TEXTURE;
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
        if (w.stages[stage].stateBits & (GLS_SRCBLEND_BITS | GLS_DSTBLEND_BITS)) != 0
            && (w.stages[0].stateBits & (GLS_SRCBLEND_BITS | GLS_DSTBLEND_BITS)) != 0
        {
            let blendSrcBits = w.stages[stage].stateBits & GLS_SRCBLEND_BITS;
            let blendDstBits = w.stages[stage].stateBits & GLS_DSTBLEND_BITS;

            // fog color adjustment only works for blend modes that have a contribution
            // that aproaches 0 as the modulate values aproach 0 --
            // GL_ONE, GL_ONE
            // GL_ZERO, GL_ONE_MINUS_SRC_COLOR
            // GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA

            // modulate, additive
            if ((blendSrcBits == GLS_SRCBLEND_ONE) && (blendDstBits == GLS_DSTBLEND_ONE))
                || ((blendSrcBits == GLS_SRCBLEND_ZERO) && (blendDstBits == GLS_DSTBLEND_ONE_MINUS_SRC_COLOR))
            {
                w.stages[stage].adjustColorsForFog = ACFF_MODULATE_RGB;
            }
            // strict blend
            else if (blendSrcBits == GLS_SRCBLEND_SRC_ALPHA) && (blendDstBits == GLS_DSTBLEND_ONE_MINUS_SRC_ALPHA) {
                w.stages[stage].adjustColorsForFog = ACFF_MODULATE_ALPHA;
            }
            // premultiplied alpha
            else if (blendSrcBits == GLS_SRCBLEND_ONE) && (blendDstBits == GLS_DSTBLEND_ONE_MINUS_SRC_ALPHA) {
                w.stages[stage].adjustColorsForFog = ACFF_MODULATE_RGBA;
            } else {
                // we can't adjust this one correctly, so it won't be exactly correct in fog
            }

            // don't screw with sort order if this is a portal or environment
            if w.shader.sort == 0.0 {
                // see through item, like a grill or grate
                if w.stages[stage].stateBits & GLS_DEPTHMASK_TRUE != 0 {
                    w.shader.sort = SS_SEE_THROUGH as f32;
                } else {
                    w.shader.sort = SS_BLEND0 as f32;
                }
            }
        }
        stage += 1;
    }

    // there are times when you will need to manually apply a sort to
    // opaque alpha tested shaders that have later blend passes
    if w.shader.sort == 0.0 {
        w.shader.sort = SS_OPAQUE as f32;
    }

    //
    // if we are in r_vertexLight mode, never use a lightmap texture
    //
    if stage > 1 && r_vertexLight.get().integer() != 0 && r_uiFullScreen.get().integer() == 0 {
        VertexLightingCollapse(w);
        stage = 1;
        hasLightmapStage = qfalse;
    }

    //
    // look for multitexture potential
    //
    if stage > 1 && CollapseMultitexture(r, w) != 0 {
        stage -= 1;
    }

    if w.shader.lightmapIndex >= 0 && hasLightmapStage == 0 {
        if vertexLightmap != 0 {
            ri_printf!(
                PRINT_DEVELOPER,
                "WARNING: shader '%s' has VERTEX forced lightmap!\n",
                w.shader.name.as_ptr()
            );
        } else {
            ri_printf!(
                PRINT_DEVELOPER,
                "WARNING: shader '%s' has lightmap but no lightmap stage!\n",
                w.shader.name.as_ptr()
            );
            w.shader.lightmapIndex = LIGHTMAP_NONE;
        }
    }

    //
    // compute number of passes
    //
    w.shader.numUnfoggedPasses = stage as c_int;

    // fogonly shaders don't have any normal passes
    if stage == 0 {
        w.shader.sort = SS_FOG as f32;
    }

    // determine which stage iterator function is appropriate
    ComputeStageIteratorFunc(w);

    GeneratePermanentShader(r, w)
}

//========================================================================================

/// The offset in `text` of the cursor `p` (a cursor made by `&text[o..]`
/// and moved by the parser); None at the end of the text
fn cursor_offset(text: &[c_char], p: Option<&[c_char]>) -> Option<usize> {
    p.map(|p| text.len() - p.len())
}

/// Scans the combined text description of all the shader files for
/// the given shader name.
///
/// Returns the offset of the text after the shader's name (its definition),
/// None if not found
fn FindShaderInShaderText(r: &Renderer, shadername: &CStr) -> Option<usize> {
    let text = r.shaders.s_shaderText.as_ref()?;

    let hash = generateHashValue(shadername, MAX_SHADERTEXT_HASH);

    // (empty when no shader files were loaded)
    if let Some(list) = r.shaders.shaderTextHashTable.get(hash) {
        for &o in list {
            let mut p = Some(&text[o..]);
            let token = COM_ParseExt(&mut p, true);
            if Q_stricmp(&token, shadername) == 0 {
                return cursor_offset(text, p);
            }
        }
    }

    let mut p = Some(&text[..]);

    // look for label
    loop {
        let token = COM_ParseExt(&mut p, true);
        if token.to_bytes().is_empty() {
            break;
        }

        if Q_stricmp(&token, shadername) == 0 {
            return cursor_offset(text, p);
        } else {
            // skip the definition
            SkipBracedSection(&mut p);
        }
    }

    None
}

/// Will always return a valid shader, but it might be the
/// default shader if the real one can't be found.
pub fn R_FindShaderByName(r: &mut Renderer, name: &CStr) -> ShaderId {
    let mut strippedName = [0 as c_char; MAX_QPATH as usize];

    if name.to_bytes().is_empty() {
        // bk001205
        return r.tr.defaultShader;
    }
    if name.to_bytes().len() >= MAX_QPATH as usize {
        // would overflow strippedName
        return r.tr.defaultShader;
    }

    COM_StripExtension(name, &mut strippedName);

    let hash = generateHashValue(cstr(&strippedName), FILE_HASH_SIZE);

    //
    // see if the shader is already loaded
    //
    let mut sh = r.shaders.hashTable[hash];
    while let Some(id) = sh {
        // NOTE: if there was no shader or image available with the name strippedName
        // then a default shader is created with lightmapIndex == LIGHTMAP_NONE, so we
        // have to check all default shaders otherwise for every call to R_FindShader
        // with that same strippedName a new default shader is created.
        if Q_stricmp(cstr(&r.tr.shaders[id].name), cstr(&strippedName)) == 0 {
            // match found
            return id;
        }
        sh = r.tr.shaders[id].next;
    }

    r.tr.defaultShader
}

/// The default stages of an implicit shader (R_FindShader's, which the C
/// also writes out in RE_RegisterShaderFromImage, unused)
fn DefaultStages(r: &Renderer, w: &mut Work, image: ImageId) {
    if w.shader.lightmapIndex == LIGHTMAP_NONE {
        // dynamic colors at vertexes
        w.stages[0].bundle[0].image[0] = Some(image);
        w.stages[0].active = qtrue;
        w.stages[0].rgbGen = CGEN_LIGHTING_DIFFUSE;
        w.stages[0].stateBits = GLS_DEFAULT;
    } else if w.shader.lightmapIndex == LIGHTMAP_BY_VERTEX {
        // explicit colors at vertexes
        w.stages[0].bundle[0].image[0] = Some(image);
        w.stages[0].active = qtrue;
        w.stages[0].rgbGen = CGEN_EXACT_VERTEX;
        w.stages[0].alphaGen = AGEN_SKIP;
        w.stages[0].stateBits = GLS_DEFAULT;
    } else if w.shader.lightmapIndex == LIGHTMAP_2D {
        // GUI elements
        w.stages[0].bundle[0].image[0] = Some(image);
        w.stages[0].active = qtrue;
        w.stages[0].rgbGen = CGEN_VERTEX;
        w.stages[0].alphaGen = AGEN_VERTEX;
        w.stages[0].stateBits = GLS_DEPTHTEST_DISABLE | GLS_SRCBLEND_SRC_ALPHA | GLS_DSTBLEND_ONE_MINUS_SRC_ALPHA;
    } else if w.shader.lightmapIndex == LIGHTMAP_WHITEIMAGE {
        // fullbright level
        w.stages[0].bundle[0].image[0] = Some(r.tr.whiteImage);
        w.stages[0].active = qtrue;
        w.stages[0].rgbGen = CGEN_IDENTITY_LIGHTING;
        w.stages[0].stateBits = GLS_DEFAULT;

        w.stages[1].bundle[0].image[0] = Some(image);
        w.stages[1].active = qtrue;
        w.stages[1].rgbGen = CGEN_IDENTITY;
        w.stages[1].stateBits |= GLS_SRCBLEND_DST_COLOR | GLS_DSTBLEND_ZERO;
    } else {
        // two pass lightmap
        w.stages[0].bundle[0].image[0] = Some(r.tr.lightmaps[w.shader.lightmapIndex as usize]);
        w.stages[0].bundle[0].isLightmap = qtrue;
        w.stages[0].active = qtrue;
        w.stages[0].rgbGen = CGEN_IDENTITY; // lightmaps are scaled on creation
                                            // for identitylight
        w.stages[0].stateBits = GLS_DEFAULT;

        w.stages[1].bundle[0].image[0] = Some(image);
        w.stages[1].active = qtrue;
        w.stages[1].rgbGen = CGEN_IDENTITY;
        w.stages[1].stateBits |= GLS_SRCBLEND_DST_COLOR | GLS_DSTBLEND_ZERO;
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
pub fn R_FindShader(r: &mut Renderer, name: &CStr, mut lightmapIndex: c_int, mipRawImage: qboolean) -> ShaderId {
    let mut strippedName = [0 as c_char; MAX_QPATH as usize];
    let mut fileName = [0 as c_char; MAX_QPATH as usize];

    if name.to_bytes().is_empty() {
        return r.tr.defaultShader;
    }

    // use (fullbright) vertex lighting if the bsp file doesn't have
    // lightmaps
    if lightmapIndex >= 0 && lightmapIndex as usize >= r.tr.lightmaps.len() {
        lightmapIndex = LIGHTMAP_BY_VERTEX;
    }

    // (COM_StripExtension in the C, unbounded)
    COM_StripExtension(name, &mut strippedName);

    let hash = generateHashValue(cstr(&strippedName), FILE_HASH_SIZE);

    //
    // see if the shader is already loaded
    //
    let mut sh = r.shaders.hashTable[hash];
    while let Some(id) = sh {
        let s = &r.tr.shaders[id];
        // NOTE: if there was no shader or image available with the name strippedName
        // then a default shader is created with lightmapIndex == LIGHTMAP_NONE, so we
        // have to check all default shaders otherwise for every call to R_FindShader
        // with that same strippedName a new default shader is created.
        if (s.lightmapIndex == lightmapIndex || s.defaultShader != 0)
            && Q_stricmp(cstr(&s.name), cstr(&strippedName)) == 0
        {
            // match found
            return id;
        }
        sh = s.next;
    }

    // clear the working shader
    let mut w = Work::new();
    Q_strncpyz(&mut w.shader.name, cstr(&strippedName));
    w.shader.lightmapIndex = lightmapIndex;

    // FIXME: set these "need" values apropriately
    w.shader.needsNormal = qtrue;

    //
    // attempt to define shader from an explicit parameter file
    //
    if let Some(off) = FindShaderInShaderText(r, cstr(&strippedName)) {
        // enable this when building a pak file to get a global list
        // of all explicit shaders
        if r_printShaders.get().integer() != 0 {
            ri_printf!(PRINT_ALL, "*SHADER* %s\n", name.as_ptr());
        }

        // (the text is shared: ParseShader changes the renderer)
        let Some(shaderText) = r.shaders.s_shaderText.clone() else {
            return r.tr.defaultShader;
        };
        let mut p = Some(&shaderText[off..]);
        if ParseShader(r, &mut w, &mut p) == 0 {
            // had errors, so use default shader
            w.shader.defaultShader = qtrue;
        }
        return FinishShader(r, &mut w);
    }

    //
    // if not defined in the in-memory shader descriptions,
    // look for a single TGA, BMP, or PCX
    //
    Q_strncpyz(&mut fileName, name);
    COM_DefaultExtension(&mut fileName, c".tga");
    let image = R_FindImageFile(
        r,
        cstr(&fileName),
        mipRawImage,
        mipRawImage,
        if mipRawImage != 0 { GL_REPEAT as c_int } else { GL_CLAMP as c_int },
    );
    let Some(image) = image else {
        ri_printf!(PRINT_DEVELOPER, "Couldn't find image for shader %s\n", name.as_ptr());
        w.shader.defaultShader = qtrue;
        return FinishShader(r, &mut w);
    };

    //
    // create the default shading commands
    //
    DefaultStages(r, &mut w, image);

    FinishShader(r, &mut w)
}

/// This is the exported shader entry point for the rest of the system
/// It will always return an index that will be valid.
///
/// This should really only be used for explicit shaders, because there is no
/// way to ask for different implicit lighting modes (vertex, lightmap, etc)
pub fn RE_RegisterShaderLightMap(r: &mut Renderer, name: &CStr, lightmapIndex: c_int) -> qhandle_t {
    if name.to_bytes().len() >= MAX_QPATH as usize {
        com_printf!(cs!("Shader name exceeds MAX_QPATH\n"));
        return 0;
    }

    let sh = R_FindShader(r, name, lightmapIndex, qtrue);

    // we want to return 0 if the shader failed to
    // load for some reason, but R_FindShader should
    // still keep a name allocated for it, so if
    // something calls RE_RegisterShader again with
    // the same name, we don't try looking for it again
    if r.tr.shaders[sh].defaultShader != 0 {
        return 0;
    }

    r.tr.shaders[sh].index
}

/// This is the exported shader entry point for the rest of the system
/// It will always return an index that will be valid.
///
/// This should really only be used for explicit shaders, because there is no
/// way to ask for different implicit lighting modes (vertex, lightmap, etc)
pub(crate) fn RE_RegisterShader(r: &mut Renderer, name: &CStr) -> qhandle_t {
    if name.to_bytes().len() >= MAX_QPATH as usize {
        com_printf!(cs!("Shader name exceeds MAX_QPATH\n"));
        return 0;
    }

    let sh = R_FindShader(r, name, LIGHTMAP_2D, qtrue);

    // we want to return 0 if the shader failed to
    // load for some reason, but R_FindShader should
    // still keep a name allocated for it, so if
    // something calls RE_RegisterShader again with
    // the same name, we don't try looking for it again
    if r.tr.shaders[sh].defaultShader != 0 {
        return 0;
    }

    r.tr.shaders[sh].index
}

/// For menu graphics that should never be picmiped
pub(crate) fn RE_RegisterShaderNoMip(r: &mut Renderer, name: &CStr) -> qhandle_t {
    if name.to_bytes().len() >= MAX_QPATH as usize {
        com_printf!(cs!("Shader name exceeds MAX_QPATH\n"));
        return 0;
    }

    let sh = R_FindShader(r, name, LIGHTMAP_2D, qfalse);

    // we want to return 0 if the shader failed to
    // load for some reason, but R_FindShader should
    // still keep a name allocated for it, so if
    // something calls RE_RegisterShader again with
    // the same name, we don't try looking for it again
    if r.tr.shaders[sh].defaultShader != 0 {
        return 0;
    }

    r.tr.shaders[sh].index
}

/// When a handle is passed in by another module, this range checks
/// it and returns a valid (possibly default) shader to be used internally.
pub fn R_GetShaderByHandle(r: &mut Renderer, hShader: qhandle_t) -> ShaderId {
    if hShader < 0 {
        ri_printf!(PRINT_WARNING, "R_GetShaderByHandle: out of range hShader '%d'\n", hShader); // bk: FIXME name
        return r.tr.defaultShader;
    }
    if hShader as usize >= r.tr.shaders.len() {
        ri_printf!(PRINT_WARNING, "R_GetShaderByHandle: out of range hShader '%d'\n", hShader);
        return r.tr.defaultShader;
    }
    hShader as ShaderId
}

/// Dump information on all valid shaders to the console
/// A second parameter will cause it to print in sorted order
pub(crate) fn R_ShaderList_f(r: &mut Renderer) {
    ri_printf!(PRINT_ALL, "-----------------------\n");

    let mut count: c_int = 0;
    for i in 0..r.tr.shaders.len() {
        let id = if ri!(Cmd_Argc()) > 1 { r.tr.sortedShaders[i] } else { i };
        let shader_ = &r.tr.shaders[id];

        ri_printf!(PRINT_ALL, "%i ", shader_.numUnfoggedPasses);

        if shader_.lightmapIndex >= 0 {
            ri_printf!(PRINT_ALL, "L ");
        } else {
            ri_printf!(PRINT_ALL, "  ");
        }
        if shader_.multitextureEnv == GL_ADD as c_int {
            ri_printf!(PRINT_ALL, "MT(a) ");
        } else if shader_.multitextureEnv == GL_MODULATE as c_int {
            ri_printf!(PRINT_ALL, "MT(m) ");
        } else if shader_.multitextureEnv == GL_DECAL as c_int {
            ri_printf!(PRINT_ALL, "MT(d) ");
        } else {
            ri_printf!(PRINT_ALL, "      ");
        }
        if shader_.explicitlyDefined != 0 {
            ri_printf!(PRINT_ALL, "E ");
        } else {
            ri_printf!(PRINT_ALL, "  ");
        }

        let f = shader_.optimalStageIteratorFunc;
        if f == Some(RB_StageIteratorGeneric as fn(&mut Renderer)) {
            ri_printf!(PRINT_ALL, "gen ");
        } else if f == Some(RB_StageIteratorSky as fn(&mut Renderer)) {
            ri_printf!(PRINT_ALL, "sky ");
        } else if f == Some(RB_StageIteratorLightmappedMultitexture as fn(&mut Renderer)) {
            ri_printf!(PRINT_ALL, "lmmt");
        } else if f == Some(RB_StageIteratorVertexLitTexture as fn(&mut Renderer)) {
            ri_printf!(PRINT_ALL, "vlt ");
        } else {
            ri_printf!(PRINT_ALL, "    ");
        }

        if shader_.defaultShader != 0 {
            ri_printf!(PRINT_ALL, ": %s (DEFAULTED)\n", shader_.name.as_ptr());
        } else {
            ri_printf!(PRINT_ALL, ": %s\n", shader_.name.as_ptr());
        }
        count += 1;
    }
    ri_printf!(PRINT_ALL, "%i total shaders\n", count);
    ri_printf!(PRINT_ALL, "------------------\n");
}

const MAX_SHADER_FILES: usize = 4096;

/// Finds and loads all .shader files, combining them into
/// a single large text block that can be scanned for shader names
fn ScanAndLoadShaderFiles(r: &mut Renderer) {
    r.shaders.s_shaderText = None;
    r.shaders.shaderTextHashTable = Vec::new();

    // scan for shader files
    let shaderFiles = ri!(FS_ListFiles(c"scripts", c".shader"));

    if shaderFiles.is_empty() {
        ri_printf!(PRINT_WARNING, "WARNING: no shader files found\n");
        return;
    }

    let numShaders = shaderFiles.len().min(MAX_SHADER_FILES);

    // load and parse shader files
    let mut buffers: Vec<Vec<u8>> = Vec::with_capacity(numShaders);
    for i in 0..numShaders {
        let mut filename = [0 as c_char; MAX_QPATH as usize];
        let mut s = b"scripts/".to_vec();
        s.extend_from_slice(shaderFiles[i].to_bytes());
        Q_strncpyz(&mut filename, &CString::new(s).unwrap_or_default());
        ri_printf!(PRINT_ALL, "...loading '%s'\n", filename.as_ptr());
        match ri!(FS_ReadFile(cstr(&filename))) {
            Some(b) => buffers.push(b),
            None => ri_error!(ERR_DROP, "Couldn't load %s", filename.as_ptr()),
        }
    }

    // build single large buffer: the files in reverse order, each after a
    // newline and compressed; `starts[i]` is where file i's text begins
    let mut shaderText: Vec<c_char> = Vec::new();
    let mut starts = vec![0usize; numShaders];
    for i in (0..numShaders).rev() {
        shaderText.push(b'\n' as c_char);
        starts[i] = shaderText.len();
        // (strcat copies up to the file's first NUL)
        let mut file: Vec<c_char> = buffers[i].iter().take_while(|&&b| b != 0).map(|&b| b as c_char).collect();
        file.push(0);
        let n = COM_Compress(&mut file);
        file.truncate(n as usize);
        shaderText.extend_from_slice(&file);
    }
    shaderText.push(0);
    let shaderText: Rc<[c_char]> = Rc::from(shaderText);

    let mut table: Vec<Vec<usize>> = vec![Vec::new(); MAX_SHADERTEXT_HASH as usize];
    //
    for i in 0..numShaders {
        // pointer to the first shader file
        let mut p = Some(&shaderText[starts[i]..]);
        // look for label
        loop {
            let oldp = p;
            let token = COM_ParseExt(&mut p, true);
            if token.to_bytes().is_empty() {
                break;
            }

            let hash = generateHashValue(&token, MAX_SHADERTEXT_HASH);
            if let Some(o) = cursor_offset(&shaderText, oldp) {
                table[hash].push(o);
            }

            SkipBracedSection(&mut p);
            // if we passed the pointer to the next shader file
            if i < numShaders - 1 {
                if cursor_offset(&shaderText, p).is_some_and(|o| o > starts[i + 1]) {
                    break;
                }
            }
        }
    }

    r.shaders.shaderTextHashTable = table;
    r.shaders.s_shaderText = Some(shaderText);
}

fn CreateInternalShaders(r: &mut Renderer) {
    r.tr.shaders.clear();
    r.tr.sortedShaders.clear();

    // init the default shader
    let mut w = Work::new();

    Q_strncpyz(&mut w.shader.name, c"<default>");

    w.shader.lightmapIndex = LIGHTMAP_NONE;
    w.stages[0].bundle[0].image[0] = Some(r.tr.defaultImage);
    w.stages[0].active = qtrue;
    w.stages[0].stateBits = GLS_DEFAULT;
    r.tr.defaultShader = FinishShader(r, &mut w);

    // shadow shader is just a marker
    Q_strncpyz(&mut w.shader.name, c"<stencil shadow>");
    w.shader.sort = SS_STENCIL_SHADOW as f32;
    r.tr.shadowShader = FinishShader(r, &mut w);
}

fn CreateExternalShaders(r: &mut Renderer) {
    r.tr.projectionShadowShader = R_FindShader(r, c"projectionShadow", LIGHTMAP_NONE, qtrue);
}

pub(crate) fn R_InitShaders(r: &mut Renderer) {
    ri_printf!(PRINT_ALL, "Initializing Shaders\n");

    r.shaders.hashTable.fill(None);

    CreateInternalShaders(r);

    ScanAndLoadShaderFiles(r);

    CreateExternalShaders(r);
}

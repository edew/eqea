//! The renderer's C types and constants.
//!
//! Those id's headers share with the rest of the engine (q_shared.h,
//! qfiles.h, tr_types.h, tr_public.h, surfaceflags.h) come from
//! q3types, the one copy of every type that crosses a crate boundary. What is defined
//! here is the renderer's own: tr_local.h's types and constants, the GL
//! names its state is still written in, and the types some renderer .c files define for themselves.
//! Enums are plain constants. Written by bindgen once, maintained by hand
//! since.
#![allow(non_camel_case_types, non_snake_case, non_upper_case_globals, dead_code)]
#![allow(clippy::all)]

pub use q3shared::modules::RefImport;
pub use q3types::{
    byte, cplane_t, cvar_t, dbrush_t, dbrushside_t, dfog_t, dheader_t, dleaf_t, dmodel_t, dnode_t, dplane_t,
    drawVert_t, dshader_t, dsurface_t, fontInfo_t, glconfig_t, h_low, lump_t, mapSurfaceType_t, markFragment_t,
    md3Frame_t, md3Header_t, md3Shader_t, md3St_t, md3Surface_t, md3Tag_t, md3Triangle_t, md3XyzNormal_t,
    orientation_t, polyVert_t, qboolean, qfalse, qhandle_t, qtrue, refEntity_t, refdef_t, stereoFrame_t, vec2_t,
    vec3_t, vec4_t, vec_t, CIN_loop, CIN_shader, CIN_silent, RefExport, BSP_VERSION, CONTENTS_AREAPORTAL,
    CONTENTS_CLUSTERPORTAL, CONTENTS_DETAIL, CONTENTS_DONOTENTER, CONTENTS_FOG, CONTENTS_LAVA, CONTENTS_MONSTERCLIP,
    CONTENTS_NODROP, CONTENTS_ORIGIN, CONTENTS_PLAYERCLIP, CONTENTS_SLIME, CONTENTS_SOLID, CONTENTS_STRUCTURAL,
    CONTENTS_TRANSLUCENT, CONTENTS_WATER, CVAR_ARCHIVE, CVAR_CHEAT, CVAR_LATCH, CVAR_TEMP, ENTITYNUM_WORLD, GLYPH_END,
    GLYPH_START, LUMP_BRUSHES, LUMP_BRUSHSIDES, LUMP_DRAWINDEXES, LUMP_DRAWVERTS, LUMP_ENTITIES, LUMP_FOGS, LUMP_LEAFS,
    LUMP_LEAFSURFACES, LUMP_LIGHTGRID, LUMP_LIGHTMAPS, LUMP_MODELS, LUMP_NODES, LUMP_PLANES, LUMP_SHADERS,
    LUMP_SURFACES, LUMP_VISIBILITY, MAX_DLIGHTS, MAX_MAP_AREA_BYTES, MAX_OSPATH, MAX_QPATH, MAX_TOKEN_CHARS,
    MD3_MAX_LODS, MD3_MAX_SURFACES, MD3_VERSION, MD3_XYZ_SCALE, MST_FLARE, MST_PATCH, MST_PLANAR, MST_TRIANGLE_SOUP,
    PATH_SEP, PLANE_NON_AXIAL, PLANE_X, PLANE_Y, PLANE_Z, RDF_HYPERSPACE, RDF_NOWORLDMODEL, REF_API_VERSION,
    RF_DEPTHHACK, RF_FIRST_PERSON, RF_LIGHTING_ORIGIN, RF_NOSHADOW, RF_SHADOW_PLANE, RF_THIRD_PERSON, RF_WRAP_FRAMES,
    RT_BEAM, RT_LIGHTNING, RT_MAX_REF_ENTITY_TYPE, RT_MODEL, RT_PORTALSURFACE, RT_RAIL_CORE, RT_RAIL_RINGS, RT_SPRITE,
    SHADER_MAX_INDEXES, SHADER_MAX_VERTEXES, SIDE_BACK, SIDE_FRONT, SIDE_ON, SURF_ALPHASHADOW, SURF_DUST, SURF_FLESH,
    SURF_HINT, SURF_LADDER, SURF_LIGHTFILTER, SURF_METALSTEPS, SURF_NODAMAGE, SURF_NODLIGHT, SURF_NODRAW,
    SURF_NOIMPACT, SURF_NOLIGHTMAP, SURF_NOMARKS, SURF_NONSOLID, SURF_NOSTEPS, SURF_POINTLIGHT, SURF_SKY, SURF_SLICK,
    TC_NONE, TC_S3TC,
};

pub const GL_FRONT: u32 = 1028;
pub const GL_BACK: u32 = 1029;
pub const GL_LESS: u32 = 513;
pub const GL_EQUAL: u32 = 514;
pub const GL_LEQUAL: u32 = 515;
pub const GL_GREATER: u32 = 516;
pub const GL_NOTEQUAL: u32 = 517;
pub const GL_GEQUAL: u32 = 518;
pub const GL_ALWAYS: u32 = 519;
pub const GL_FRONT_AND_BACK: u32 = 1032;
pub const GL_ADD: u32 = 260;
pub const GL_ZERO: u32 = 0;
pub const GL_ONE: u32 = 1;
pub const GL_SRC_COLOR: u32 = 768;
pub const GL_ONE_MINUS_SRC_COLOR: u32 = 769;
pub const GL_SRC_ALPHA: u32 = 770;
pub const GL_ONE_MINUS_SRC_ALPHA: u32 = 771;
pub const GL_DST_ALPHA: u32 = 772;
pub const GL_ONE_MINUS_DST_ALPHA: u32 = 773;
pub const GL_DST_COLOR: u32 = 774;
pub const GL_ONE_MINUS_DST_COLOR: u32 = 775;
pub const GL_SRC_ALPHA_SATURATE: u32 = 776;
pub const GL_LINEAR: u32 = 9729;
pub const GL_STENCIL_INDEX: u32 = 6401;
pub const GL_KEEP: u32 = 7680;
pub const GL_REPLACE: u32 = 7681;
pub const GL_INCR: u32 = 7682;
pub const GL_DECR: u32 = 7683;
pub const GL_RGB: u32 = 6407;
pub const GL_RGBA: u32 = 6408;
pub const GL_MAX_TEXTURE_SIZE: u32 = 3379;
pub const GL_NEAREST_MIPMAP_NEAREST: u32 = 9984;
pub const GL_NEAREST_MIPMAP_LINEAR: u32 = 9986;
pub const GL_LINEAR_MIPMAP_NEAREST: u32 = 9985;
pub const GL_LINEAR_MIPMAP_LINEAR: u32 = 9987;
pub const GL_DECAL: u32 = 8449;
pub const GL_MODULATE: u32 = 8448;
pub const GL_NEAREST: u32 = 9728;
pub const GL_REPEAT: u32 = 10497;
pub const GL_CLAMP: u32 = 10496;
pub const GL_RENDERER: u32 = 7937;
pub const GL_VERSION: u32 = 7938;
pub const GL_EXTENSIONS: u32 = 7939;
pub const GL_DEPTH_BUFFER_BIT: u32 = 256;
pub const GL_STENCIL_BUFFER_BIT: u32 = 1024;
pub const GL_COLOR_BUFFER_BIT: u32 = 16384;
pub const GL_RGB5: u32 = 32848;
pub const GL_RGB8: u32 = 32849;
pub const GL_RGBA4: u32 = 32854;
pub const GL_RGBA8: u32 = 32856;
pub const GL_MAX_ACTIVE_TEXTURES_ARB: u32 = 34018;
pub const MAX_SHADERS: i32 = 16384;
pub const MAX_SHADER_STAGES: i32 = 8;
pub const TR_MAX_TEXMODS: i32 = 4;
pub const MAX_SHADER_DEFORMS: i32 = 3;
pub const MAX_IMAGE_ANIMATIONS: i32 = 8;
pub const NUM_TEXTURE_BUNDLES: i32 = 2;
pub const LIGHTMAP_2D: i32 = -4;
pub const LIGHTMAP_BY_VERTEX: i32 = -3;
pub const LIGHTMAP_WHITEIMAGE: i32 = -2;
pub const LIGHTMAP_NONE: i32 = -1;
pub const MAX_FACE_POINTS: i32 = 64;
pub const MAX_PATCH_SIZE: i32 = 32;
/// tr_local.h's (65): q3types' MAX_GRID_SIZE is cm_patch.h's (129), a
/// different macro of the same name
pub const MAX_GRID_SIZE: i32 = 65;
pub const VERTEXSIZE: i32 = 8;
pub const CONTENTS_NODE: i32 = -1;
pub const MAX_MOD_KNOWN: i32 = 1024;
pub const MAX_DRAWIMAGES: i32 = 2048;
pub const MAX_LIGHTMAPS: i32 = 256;
pub const MAX_SKINS: i32 = 1024;
pub const MAX_DRAWSURFS: i32 = 65536;
pub const DRAWSURF_MASK: i32 = 65535;
pub const QSORT_SHADERNUM_SHIFT: i32 = 17;
pub const QSORT_ENTITYNUM_SHIFT: i32 = 7;
pub const QSORT_FOGNUM_SHIFT: i32 = 2;
pub const FOG_TABLE_SIZE: i32 = 256;
pub const FUNCTABLE_SIZE: i32 = 1024;
pub const FUNCTABLE_SIZE2: i32 = 10;
pub const FUNCTABLE_MASK: i32 = 1023;
pub const CULL_IN: i32 = 0;
pub const CULL_CLIP: i32 = 1;
pub const CULL_OUT: i32 = 2;
pub const GLS_SRCBLEND_ZERO: u32 = 1;
pub const GLS_SRCBLEND_ONE: u32 = 2;
pub const GLS_SRCBLEND_DST_COLOR: u32 = 3;
pub const GLS_SRCBLEND_ONE_MINUS_DST_COLOR: u32 = 4;
pub const GLS_SRCBLEND_SRC_ALPHA: u32 = 5;
pub const GLS_SRCBLEND_ONE_MINUS_SRC_ALPHA: u32 = 6;
pub const GLS_SRCBLEND_DST_ALPHA: u32 = 7;
pub const GLS_SRCBLEND_ONE_MINUS_DST_ALPHA: u32 = 8;
pub const GLS_SRCBLEND_ALPHA_SATURATE: u32 = 9;
pub const GLS_SRCBLEND_BITS: u32 = 15;
pub const GLS_DSTBLEND_ZERO: u32 = 16;
pub const GLS_DSTBLEND_ONE: u32 = 32;
pub const GLS_DSTBLEND_SRC_COLOR: u32 = 48;
pub const GLS_DSTBLEND_ONE_MINUS_SRC_COLOR: u32 = 64;
pub const GLS_DSTBLEND_SRC_ALPHA: u32 = 80;
pub const GLS_DSTBLEND_ONE_MINUS_SRC_ALPHA: u32 = 96;
pub const GLS_DSTBLEND_DST_ALPHA: u32 = 112;
pub const GLS_DSTBLEND_ONE_MINUS_DST_ALPHA: u32 = 128;
pub const GLS_DSTBLEND_BITS: u32 = 240;
pub const GLS_DEPTHMASK_TRUE: u32 = 256;
pub const GLS_POLYMODE_LINE: u32 = 4096;
pub const GLS_DEPTHTEST_DISABLE: u32 = 65536;
pub const GLS_DEPTHFUNC_EQUAL: u32 = 131072;
pub const GLS_ATEST_GT_0: u32 = 268435456;
pub const GLS_ATEST_LT_80: u32 = 536870912;
pub const GLS_ATEST_GE_80: u32 = 1073741824;
pub const GLS_ATEST_BITS: u32 = 1879048192;
pub const GLS_DEFAULT: u32 = 256;
pub const MAX_RENDER_COMMANDS: i32 = 262144;
pub const MAX_POLYS: i32 = 600;
pub const MAX_POLYVERTS: i32 = 3000;
pub type GLenum = ::std::ffi::c_uint;
pub type GLbitfield = ::std::ffi::c_uint;
pub type GLint = ::std::ffi::c_int;
pub type GLuint = ::std::ffi::c_uint;
pub type glIndex_t = ::std::ffi::c_uint;
pub const SS_BAD: shaderSort_t = 0;
pub const SS_PORTAL: shaderSort_t = 1;
pub const SS_ENVIRONMENT: shaderSort_t = 2;
pub const SS_OPAQUE: shaderSort_t = 3;
pub const SS_DECAL: shaderSort_t = 4;
pub const SS_SEE_THROUGH: shaderSort_t = 5;
pub const SS_BANNER: shaderSort_t = 6;
pub const SS_FOG: shaderSort_t = 7;
pub const SS_UNDERWATER: shaderSort_t = 8;
pub const SS_BLEND0: shaderSort_t = 9;
pub const SS_BLEND1: shaderSort_t = 10;
pub const SS_STENCIL_SHADOW: shaderSort_t = 14;
pub const SS_NEAREST: shaderSort_t = 16;
pub type shaderSort_t = ::std::ffi::c_uint;
pub const GF_SIN: genFunc_t = 1;
pub const GF_SQUARE: genFunc_t = 2;
pub const GF_TRIANGLE: genFunc_t = 3;
pub const GF_SAWTOOTH: genFunc_t = 4;
pub const GF_INVERSE_SAWTOOTH: genFunc_t = 5;
pub const GF_NOISE: genFunc_t = 6;
pub type genFunc_t = ::std::ffi::c_uint;
pub const DEFORM_NONE: deform_t = 0;
pub const DEFORM_WAVE: deform_t = 1;
pub const DEFORM_NORMALS: deform_t = 2;
pub const DEFORM_BULGE: deform_t = 3;
pub const DEFORM_MOVE: deform_t = 4;
pub const DEFORM_PROJECTION_SHADOW: deform_t = 5;
pub const DEFORM_AUTOSPRITE: deform_t = 6;
pub const DEFORM_AUTOSPRITE2: deform_t = 7;
pub const DEFORM_TEXT0: deform_t = 8;
pub const DEFORM_TEXT1: deform_t = 9;
pub const DEFORM_TEXT2: deform_t = 10;
pub const DEFORM_TEXT3: deform_t = 11;
pub const DEFORM_TEXT4: deform_t = 12;
pub const DEFORM_TEXT5: deform_t = 13;
pub const DEFORM_TEXT6: deform_t = 14;
pub const DEFORM_TEXT7: deform_t = 15;
pub type deform_t = ::std::ffi::c_uint;
pub const AGEN_IDENTITY: alphaGen_t = 0;
pub const AGEN_SKIP: alphaGen_t = 1;
pub const AGEN_ENTITY: alphaGen_t = 2;
pub const AGEN_ONE_MINUS_ENTITY: alphaGen_t = 3;
pub const AGEN_VERTEX: alphaGen_t = 4;
pub const AGEN_ONE_MINUS_VERTEX: alphaGen_t = 5;
pub const AGEN_LIGHTING_SPECULAR: alphaGen_t = 6;
pub const AGEN_WAVEFORM: alphaGen_t = 7;
pub const AGEN_PORTAL: alphaGen_t = 8;
pub const AGEN_CONST: alphaGen_t = 9;
pub type alphaGen_t = ::std::ffi::c_uint;
pub const CGEN_BAD: colorGen_t = 0;
pub const CGEN_IDENTITY_LIGHTING: colorGen_t = 1;
pub const CGEN_IDENTITY: colorGen_t = 2;
pub const CGEN_ENTITY: colorGen_t = 3;
pub const CGEN_ONE_MINUS_ENTITY: colorGen_t = 4;
pub const CGEN_EXACT_VERTEX: colorGen_t = 5;
pub const CGEN_VERTEX: colorGen_t = 6;
pub const CGEN_ONE_MINUS_VERTEX: colorGen_t = 7;
pub const CGEN_WAVEFORM: colorGen_t = 8;
pub const CGEN_LIGHTING_DIFFUSE: colorGen_t = 9;
pub const CGEN_FOG: colorGen_t = 10;
pub const CGEN_CONST: colorGen_t = 11;
pub type colorGen_t = ::std::ffi::c_uint;
pub const TCGEN_BAD: texCoordGen_t = 0;
pub const TCGEN_IDENTITY: texCoordGen_t = 1;
pub const TCGEN_LIGHTMAP: texCoordGen_t = 2;
pub const TCGEN_TEXTURE: texCoordGen_t = 3;
pub const TCGEN_ENVIRONMENT_MAPPED: texCoordGen_t = 4;
pub const TCGEN_FOG: texCoordGen_t = 5;
pub const TCGEN_VECTOR: texCoordGen_t = 6;
pub type texCoordGen_t = ::std::ffi::c_uint;
pub const ACFF_NONE: acff_t = 0;
pub const ACFF_MODULATE_RGB: acff_t = 1;
pub const ACFF_MODULATE_RGBA: acff_t = 2;
pub const ACFF_MODULATE_ALPHA: acff_t = 3;
pub type acff_t = ::std::ffi::c_uint;
pub const TMOD_NONE: texMod_t = 0;
pub const TMOD_TRANSFORM: texMod_t = 1;
pub const TMOD_TURBULENT: texMod_t = 2;
pub const TMOD_SCROLL: texMod_t = 3;
pub const TMOD_SCALE: texMod_t = 4;
pub const TMOD_STRETCH: texMod_t = 5;
pub const TMOD_ROTATE: texMod_t = 6;
pub const TMOD_ENTITY_TRANSLATE: texMod_t = 7;
pub type texMod_t = ::std::ffi::c_uint;
pub const CT_FRONT_SIDED: cullType_t = 0;
pub const CT_BACK_SIDED: cullType_t = 1;
pub const CT_TWO_SIDED: cullType_t = 2;
pub type cullType_t = ::std::ffi::c_uint;
pub const FP_EQUAL: fogPass_t = 1;
pub const FP_LE: fogPass_t = 2;
pub type fogPass_t = ::std::ffi::c_uint;
pub const MOD_BAD: modtype_t = 0;
pub const MOD_BRUSH: modtype_t = 1;
pub const MOD_MESH: modtype_t = 2;
pub type modtype_t = ::std::ffi::c_uint;

// ---------------------------------------------------------------------------
// Handles. What the C pointed at is named by an index into its owner's Vec.

/// an index into `tr.images`
pub type ImageId = usize;
/// an index into `tr.shaders`: `shader_t.index`, the qhandle_t RegisterShader gives
pub type ShaderId = usize;
/// an index into `tr.models`: `model_t.index`, the qhandle_t RegisterModel gives
pub type ModelId = usize;
/// an index into `tr.skins`
pub type SkinId = usize;
/// an index into `world_t.surfaces`
pub type SurfId = usize;
/// an index into `world_t.nodes`
pub type NodeId = usize;
/// an index into `backEndData.entities`: what `tr.currentEntity` and
/// `backEnd.currentEntity` pointed at. 0..MAX_ENTITIES-1 are the frame's
/// entities, [`ENT_WORLD`] is the C's `tr.worldEntity`, [`ENT_2D`] its
/// `backEnd.entity2D`.
pub type EntIdx = usize;
/// `tr.worldEntity`'s slot in `backEndData.entities` (= ENTITYNUM_WORLD)
pub const ENT_WORLD: EntIdx = ENTITYNUM_WORLD as usize;
/// `backEnd.entity2D`'s slot in `backEndData.entities`
pub const ENT_2D: EntIdx = ENT_WORLD + 1;
/// the C's MAX_ENTITIES (1 << ENTITYNUM_BITS - 1 = 1023)
pub const MAX_ENTITIES: usize = ENT_WORLD;

/// tr_local.h's glstate_t: what the back end last set, so it sets only
/// what changes; and `gl`, the state the C kept in GL, which the draws
/// see. GL_Bind binds only when `currenttextures` says the image is not
/// bound, and R_CreateImage and R_DeleteTextures bind texture 0 behind its
/// back, as in the C.
#[derive(Clone, Copy)]
pub struct glstate_t {
    pub currenttextures: [::std::ffi::c_int; 2],
    pub currenttmu: ::std::ffi::c_int,
    pub finishCalled: qboolean,
    pub texEnv: [::std::ffi::c_int; 2],
    pub faceCulling: ::std::ffi::c_int,
    pub glStateBits: ::std::ffi::c_ulong,
    pub gl: crate::draw::Gl,
}

impl glstate_t {
    /// GL's state when the window is made
    pub const fn new() -> Self {
        glstate_t {
            currenttextures: [0; 2],
            currenttmu: 0,
            finishCalled: 0,
            texEnv: [0; 2],
            faceCulling: 0,
            glStateBits: 0,
            gl: crate::draw::Gl::new(),
        }
    }
}

use std::ffi::{c_char, c_int, c_uint};
use std::rc::Rc;
use q3zero::{zeroable, zeroed_default};

#[derive(Default, Copy, Clone)]
pub struct dlight_s {
    pub origin: vec3_t,
    pub color: vec3_t,
    pub radius: f32,
    pub transformed: vec3_t,
    pub additive: c_int,
}
pub type dlight_t = dlight_s;

#[derive(Copy, Clone)]
pub struct trRefEntity_t {
    pub e: refEntity_t,
    pub axisLength: f32,
    pub needDlights: qboolean,
    pub lightingCalculated: qboolean,
    pub lightDir: vec3_t,
    pub ambientLight: vec3_t,
    pub ambientLightInt: c_int,
    pub directedLight: vec3_t,
}
zeroed_default!(trRefEntity_t);

#[derive(Default, Copy, Clone)]
pub struct orientationr_t {
    pub origin: vec3_t,
    pub axis: [vec3_t; 3usize],
    pub viewOrigin: vec3_t,
    pub modelMatrix: [f32; 16usize],
}
zeroable!(orientationr_t);

#[derive(Clone)]
pub struct image_s {
    pub imgName: [c_char; 64usize],
    pub width: c_int,
    pub height: c_int,
    pub uploadWidth: c_int,
    pub uploadHeight: c_int,
    pub texnum: GLuint,
    pub frameUsed: c_int,
    pub internalFormat: c_int,
    pub TMU: c_int,
    pub mipmap: qboolean,
    pub allowPicmip: qboolean,
    pub wrapClampMode: c_int,
    /// the next image in tr_image.c's hash bucket
    pub next: Option<ImageId>,
}
impl Default for image_s {
    fn default() -> Self {
        image_s {
            imgName: [0; 64],
            width: 0,
            height: 0,
            uploadWidth: 0,
            uploadHeight: 0,
            texnum: 0,
            frameUsed: 0,
            internalFormat: 0,
            TMU: 0,
            mipmap: 0,
            allowPicmip: 0,
            wrapClampMode: 0,
            next: None,
        }
    }
}
pub type image_t = image_s;

#[derive(Copy, Clone)]
pub struct waveForm_t {
    pub func: genFunc_t,
    pub base: f32,
    pub amplitude: f32,
    pub phase: f32,
    pub frequency: f32,
}
zeroed_default!(waveForm_t);

#[derive(Copy, Clone)]
pub struct deformStage_t {
    pub deformation: deform_t,
    pub moveVector: vec3_t,
    pub deformationWave: waveForm_t,
    pub deformationSpread: f32,
    pub bulgeWidth: f32,
    pub bulgeHeight: f32,
    pub bulgeSpeed: f32,
}
zeroed_default!(deformStage_t);

#[derive(Copy, Clone)]
pub struct texModInfo_t {
    pub type_: texMod_t,
    pub wave: waveForm_t,
    pub matrix: [[f32; 2usize]; 2usize],
    pub translate: [f32; 2usize],
    pub scale: [f32; 2usize],
    pub scroll: [f32; 2usize],
    pub rotateSpeed: f32,
}
zeroed_default!(texModInfo_t);

#[derive(Clone, Default)]
pub struct textureBundle_t {
    /// `image[0]` is None for a bundle with no image
    pub image: [Option<ImageId>; 8usize],
    pub numImageAnimations: c_int,
    pub imageAnimationSpeed: f32,
    pub tcGen: texCoordGen_t,
    pub tcGenVectors: [vec3_t; 2usize],
    pub numTexMods: c_int,
    pub texMods: Vec<texModInfo_t>,
    pub videoMapHandle: c_int,
    pub isLightmap: qboolean,
    pub vertexLightmap: qboolean,
    pub isVideoMap: qboolean,
}

#[derive(Clone, Default)]
pub struct shaderStage_t {
    pub active: qboolean,
    pub bundle: [textureBundle_t; 2usize],
    pub rgbWave: waveForm_t,
    pub rgbGen: colorGen_t,
    pub alphaWave: waveForm_t,
    pub alphaGen: alphaGen_t,
    pub constantColor: [byte; 4usize],
    pub stateBits: c_uint,
    pub adjustColorsForFog: acff_t,
    pub isDetail: qboolean,
}

#[derive(Copy, Clone, Default)]
pub struct skyParms_t {
    pub cloudHeight: f32,
    pub outerbox: [Option<ImageId>; 6usize],
    pub innerbox: [Option<ImageId>; 6usize],
}

#[derive(Default, Copy, Clone)]
pub struct fogParms_t {
    pub color: vec3_t,
    pub depthForOpaque: f32,
}
zeroable!(fogParms_t);

/// What a finished shader draws with. `stages` is shared (an `Rc`) so the
/// back end can hold a shader's stages while it changes the renderer;
/// stages are never changed after FinishShader.
#[derive(Clone)]
pub struct shader_s {
    pub name: [c_char; 64usize],
    pub lightmapIndex: c_int,
    pub index: c_int,
    pub sortedIndex: c_int,
    pub sort: f32,
    pub defaultShader: qboolean,
    pub explicitlyDefined: qboolean,
    pub surfaceFlags: c_int,
    pub contentFlags: c_int,
    pub entityMergable: qboolean,
    pub isSky: qboolean,
    pub sky: skyParms_t,
    pub fogParms: fogParms_t,
    pub portalRange: f32,
    pub multitextureEnv: c_int,
    pub cullType: cullType_t,
    pub polygonOffset: qboolean,
    pub noMipMaps: qboolean,
    pub noPicMip: qboolean,
    pub fogPass: fogPass_t,
    pub needsNormal: qboolean,
    pub numDeforms: c_int,
    pub deforms: [deformStage_t; 3usize],
    pub numUnfoggedPasses: c_int,
    /// the active stages, in order (the C's `stages[]` up to the first NULL)
    pub stages: Rc<[shaderStage_t]>,
    pub optimalStageIteratorFunc: Option<fn(&mut crate::state::Renderer)>,
    pub clampTime: f32,
    pub timeOffset: f32,
    /// R_RemapShader's target
    pub remappedShader: Option<ShaderId>,
    /// the next shader in tr_shader.c's hash bucket
    pub next: Option<ShaderId>,
}
impl Default for shader_s {
    fn default() -> Self {
        shader_s {
            name: [0; 64],
            lightmapIndex: 0,
            index: 0,
            sortedIndex: 0,
            sort: 0.0,
            defaultShader: 0,
            explicitlyDefined: 0,
            surfaceFlags: 0,
            contentFlags: 0,
            entityMergable: 0,
            isSky: 0,
            sky: skyParms_t::default(),
            fogParms: fogParms_t::default(),
            portalRange: 0.0,
            multitextureEnv: 0,
            cullType: 0,
            polygonOffset: 0,
            noMipMaps: 0,
            noPicMip: 0,
            fogPass: 0,
            needsNormal: 0,
            numDeforms: 0,
            deforms: [deformStage_t::default(); 3],
            numUnfoggedPasses: 0,
            stages: Rc::from(Vec::new()),
            optimalStageIteratorFunc: None,
            clampTime: 0.0,
            timeOffset: 0.0,
            remappedShader: None,
            next: None,
        }
    }
}
pub type shader_t = shader_s;

/// The front end's refdef. The entity, dlight, poly and draw surface arrays
/// the C's pointers named are `Renderer::backEndData`'s (there is one, no
/// SMP): here only their counts.
#[derive(Copy, Clone)]
pub struct trRefdef_t {
    pub x: c_int,
    pub y: c_int,
    pub width: c_int,
    pub height: c_int,
    pub fov_x: f32,
    pub fov_y: f32,
    pub vieworg: vec3_t,
    pub viewaxis: [vec3_t; 3usize],
    pub time: c_int,
    pub rdflags: c_int,
    pub areamask: [byte; 32usize],
    pub areamaskModified: qboolean,
    pub floatTime: f32,
    pub text: [[c_char; 32usize]; 8usize],
    pub num_entities: c_int,
    pub num_dlights: c_int,
    pub numPolys: c_int,
    pub numDrawSurfs: c_int,
    /// where this scene's `entities`, `dlights`, `polys` and `drawSurfs`
    /// start in `backEndData`'s arrays (the C's `entities = &bed->entities[
    /// r_firstSceneEntity]`...): an entity number, dlight number or poly
    /// number, as the sort key and the dlight bits carry them, is relative
    pub firstEntity: usize,
    pub firstDlight: usize,
    pub firstPoly: usize,
    pub firstDrawSurf: usize,
}
zeroed_default!(trRefdef_t);

impl trRefdef_t {
    /// `refdef.entities[n]`'s slot in `backEndData.entities`
    #[inline]
    pub fn ent(&self, n: c_int) -> EntIdx {
        self.firstEntity + n as usize
    }
    /// `refdef.dlights[n]`'s slot in `backEndData.dlights`
    #[inline]
    pub fn dlight(&self, n: c_int) -> usize {
        self.firstDlight + n as usize
    }
    /// `refdef.polys[n]`'s slot in `backEndData.polys`
    #[inline]
    pub fn poly(&self, n: c_int) -> usize {
        self.firstPoly + n as usize
    }
    /// `refdef.drawSurfs[n]`'s slot in `backEndData.drawSurfs`
    #[inline]
    pub fn drawSurf(&self, n: c_int) -> usize {
        self.firstDrawSurf + n as usize
    }
}

#[derive(Copy, Clone)]
pub struct skinSurface_t {
    pub name: [c_char; 64usize],
    pub shader: ShaderId,
}
impl Default for skinSurface_t {
    fn default() -> Self {
        skinSurface_t { name: [0; 64], shader: 0 }
    }
}

/// a skin: `numSurfaces` is `surfaces.len()`
#[derive(Clone)]
pub struct skin_s {
    pub name: [c_char; 64usize],
    pub surfaces: Vec<skinSurface_t>,
}
impl Default for skin_s {
    fn default() -> Self {
        skin_s { name: [0; 64], surfaces: Vec::new() }
    }
}
pub type skin_t = skin_s;

#[derive(Copy, Clone)]
pub struct fog_t {
    pub originalBrushNumber: c_int,
    pub bounds: [vec3_t; 2usize],
    pub colorInt: c_uint,
    pub tcScale: f32,
    pub parms: fogParms_t,
    pub hasSurface: qboolean,
    pub surface: [f32; 4usize],
}
zeroed_default!(fog_t);

#[derive(Copy, Clone)]
pub struct viewParms_t {
    pub or: orientationr_t,
    pub world: orientationr_t,
    pub pvsOrigin: vec3_t,
    pub isPortal: qboolean,
    pub isMirror: qboolean,
    pub frameSceneNum: c_int,
    pub frameCount: c_int,
    pub portalPlane: cplane_t,
    pub viewportX: c_int,
    pub viewportY: c_int,
    pub viewportWidth: c_int,
    pub viewportHeight: c_int,
    pub fovX: f32,
    pub fovY: f32,
    pub projectionMatrix: [f32; 16usize],
    pub frustum: [cplane_t; 4usize],
    pub visBounds: [vec3_t; 2usize],
    pub zFar: f32,
}
zeroed_default!(viewParms_t);

// ---------------------------------------------------------------------------
// Surfaces. The C's `surfaceType_t *` (the first field of every surface
// struct, which made it a tagged pointer) is two types: [`SurfData`], a
// surface the world owns, and [`SurfRef`], what a draw surface names. The
// `surfaceType` field is the enum's variant. A struct's `numX` that was only
// the length of an array that followed it is the Vec's length.

/// a poly the scene gave the renderer (srfPoly_t): its vertices are
/// `backEndData.polyVerts[firstVert..firstVert + numVerts]`
#[derive(Default, Copy, Clone)]
pub struct srfPoly_t {
    pub hShader: qhandle_t,
    pub fogIndex: c_int,
    pub numVerts: c_int,
    pub firstVert: usize,
}
pub type srfPoly_s = srfPoly_t;

#[derive(Default, Copy, Clone)]
pub struct srfFlare_t {
    pub origin: vec3_t,
    pub normal: vec3_t,
    pub color: vec3_t,
}
pub type srfFlare_s = srfFlare_t;

/// a patch's grid (srfGridMesh_t): `verts` is width * height vertices
#[derive(Default, Clone)]
pub struct srfGridMesh_t {
    pub dlightBits: [c_int; 2usize],
    pub meshBounds: [vec3_t; 2usize],
    pub localOrigin: vec3_t,
    pub meshRadius: f32,
    pub lodOrigin: vec3_t,
    pub lodRadius: f32,
    pub lodFixed: c_int,
    pub lodStitched: c_int,
    pub width: c_int,
    pub height: c_int,
    pub widthLodError: Vec<f32>,
    pub heightLodError: Vec<f32>,
    pub verts: Vec<drawVert_t>,
}
pub type srfGridMesh_s = srfGridMesh_t;

/// a planar face (srfSurfaceFace_t): numPoints is `points.len()`,
/// numIndices `indices.len()`
#[derive(Default, Clone)]
pub struct srfSurfaceFace_t {
    pub plane: cplane_t,
    pub dlightBits: [c_int; 2usize],
    pub points: Vec<[f32; 8usize]>,
    pub indices: Vec<c_int>,
}

/// a triangle soup (srfTriangles_t): numVerts is `verts.len()`, numIndexes
/// `indexes.len()`
#[derive(Default, Clone)]
pub struct srfTriangles_t {
    pub dlightBits: [c_int; 2usize],
    pub bounds: [vec3_t; 2usize],
    pub localOrigin: vec3_t,
    pub radius: f32,
    pub indexes: Vec<c_int>,
    pub verts: Vec<drawVert_t>,
}

/// A surface the world owns (what `msurface_t.data` pointed at)
#[derive(Clone, Default)]
pub enum SurfData {
    #[default]
    Skip,
    Face(srfSurfaceFace_t),
    Grid(srfGridMesh_t),
    Triangles(srfTriangles_t),
    Flare(srfFlare_t),
}

impl SurfData {
    /// the surface's dlight bits (what a dlight set on it), if it has any
    pub fn dlightBits_mut(&mut self) -> Option<&mut [c_int; 2]> {
        match self {
            SurfData::Face(f) => Some(&mut f.dlightBits),
            SurfData::Grid(g) => Some(&mut g.dlightBits),
            SurfData::Triangles(t) => Some(&mut t.dlightBits),
            _ => None,
        }
    }
}

/// `drawSurf_t.surface`: the surface to draw, named
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub enum SurfRef {
    /// SF_BAD
    #[default]
    Bad,
    /// the surface `tr.world.surfaces[i].data`
    World(SurfId),
    /// the poly `backEndData.polys[i]`
    Poly(usize),
    /// the MD3 surface `surf` of lod `lod` of model `model`
    Md3 { model: ModelId, lod: u8, surf: u16 },
    /// SF_ENTITY (R_AddDrawSurf's `&entitySurface`): the entity's own
    Entity,
}

#[derive(Copy, Clone, Default)]
pub struct drawSurf_t {
    pub sort: c_uint,
    pub surface: SurfRef,
}
pub type drawSurf_s = drawSurf_t;

#[derive(Clone, Default)]
pub struct msurface_t {
    pub viewCount: c_int,
    pub shader: ShaderId,
    pub fogIndex: c_int,
    pub data: SurfData,
}
pub type msurface_s = msurface_t;

/// a BSP node or leaf (mnode_t). `parent`, `children` index `world_t.nodes`,
/// `plane` `world_t.planes`, `firstmarksurface` `world_t.marksurfaces`
/// (the leaf's surfaces are `nummarksurfaces` from there)
#[derive(Default, Copy, Clone)]
pub struct mnode_t {
    pub contents: c_int,
    pub visframe: c_int,
    pub mins: vec3_t,
    pub maxs: vec3_t,
    pub parent: Option<NodeId>,
    pub plane: usize,
    pub children: [NodeId; 2usize],
    pub cluster: c_int,
    pub area: c_int,
    pub firstmarksurface: usize,
    pub nummarksurfaces: c_int,
}
pub type mnode_s = mnode_t;

/// a brush model's surfaces: `world_t.surfaces[firstSurface..firstSurface + numSurfaces]`
#[derive(Default, Copy, Clone)]
pub struct bmodel_t {
    pub bounds: [vec3_t; 2usize],
    pub firstSurface: SurfId,
    pub numSurfaces: c_int,
}

/// tr_local.h's world_t, owning its arrays; what pointed into them is an
/// index.
#[derive(Default)]
pub struct world_t {
    pub name: std::ffi::CString,
    pub baseName: std::ffi::CString,
    pub shaders: Vec<dshader_t>,
    pub bmodels: Vec<bmodel_t>,
    pub planes: Vec<cplane_t>,
    /// the decision nodes, then the leafs (the first `numDecisionNodes`
    /// are decision nodes); numnodes is `nodes.len()`
    pub nodes: Vec<mnode_t>,
    pub numDecisionNodes: usize,
    pub surfaces: Vec<msurface_t>,
    pub marksurfaces: Vec<SurfId>,
    /// fog 0 is no fog
    pub fogs: Vec<fog_t>,
    pub lightGridOrigin: vec3_t,
    pub lightGridSize: vec3_t,
    pub lightGridInverseSize: vec3_t,
    pub lightGridBounds: [c_int; 3usize],
    /// empty for no light grid
    pub lightGridData: Vec<byte>,
    pub numClusters: c_int,
    pub clusterBytes: c_int,
    /// the C's `vis != NULL`: `visData` is loaded
    pub vis: bool,
    /// the visibility lump after its 8 byte header: cluster `c`'s row is
    /// `visData[c * clusterBytes..]`
    pub visData: Vec<byte>,
    pub novis: Vec<byte>,
    pub entityString: Vec<c_char>,
    /// where the next R_GetEntityToken's parse starts in `entityString`
    pub entityParsePoint: usize,
}

// ---------------------------------------------------------------------------
// Models

/// A loaded MD3 lod, parsed: md3Header_t and what its offsets named
#[derive(Clone, Default)]
pub struct Md3Surface {
    pub header: md3Surface_t,
    pub shaders: Vec<md3Shader_t>,
    pub triangles: Vec<md3Triangle_t>,
    pub st: Vec<md3St_t>,
    /// numFrames * numVerts
    pub xyzNormals: Vec<md3XyzNormal_t>,
}

#[derive(Clone, Default)]
pub struct Md3Model {
    pub header: md3Header_t,
    pub frames: Vec<md3Frame_t>,
    /// numFrames * numTags
    pub tags: Vec<md3Tag_t>,
    pub surfaces: Vec<Md3Surface>,
}

#[derive(Clone)]
pub struct model_t {
    pub name: [c_char; 64usize],
    pub type_: modtype_t,
    pub index: c_int,
    pub dataSize: c_int,
    pub bmodel: Option<bmodel_t>,
    /// shared (`Rc`) so the back end can draw a lod while it changes the renderer
    pub md3: [Option<Rc<Md3Model>>; 3usize],
    pub numLods: c_int,
}
impl Default for model_t {
    fn default() -> Self {
        model_t {
            name: [0; 64],
            type_: MOD_BAD,
            index: 0,
            dataSize: 0,
            bmodel: None,
            md3: [None, None, None],
            numLods: 0,
        }
    }
}
pub type model_s = model_t;

#[derive(Default, Copy, Clone)]
pub struct frontEndCounters_t {
    pub c_sphere_cull_patch_in: c_int,
    pub c_sphere_cull_patch_clip: c_int,
    pub c_sphere_cull_patch_out: c_int,
    pub c_box_cull_patch_in: c_int,
    pub c_box_cull_patch_clip: c_int,
    pub c_box_cull_patch_out: c_int,
    pub c_sphere_cull_md3_in: c_int,
    pub c_sphere_cull_md3_clip: c_int,
    pub c_sphere_cull_md3_out: c_int,
    pub c_box_cull_md3_in: c_int,
    pub c_box_cull_md3_clip: c_int,
    pub c_box_cull_md3_out: c_int,
    pub c_leafs: c_int,
    pub c_dlightSurfaces: c_int,
    pub c_dlightSurfacesCulled: c_int,
}
zeroable!(frontEndCounters_t);

#[derive(Default, Copy, Clone)]
pub struct backEndCounters_t {
    pub c_surfaces: c_int,
    pub c_shaders: c_int,
    pub c_vertexes: c_int,
    pub c_indexes: c_int,
    pub c_totalIndexes: c_int,
    pub c_overDraw: f32,
    pub c_dlightVertexes: c_int,
    pub c_dlightIndexes: c_int,
    pub msec: c_int,
}
zeroable!(backEndCounters_t);

#[derive(Copy, Clone)]
pub struct backEndState_t {
    pub refdef: trRefdef_t,
    pub viewParms: viewParms_t,
    pub or: orientationr_t,
    pub pc: backEndCounters_t,
    pub isHyperspace: qboolean,
    pub currentEntity: EntIdx,
    pub projection2D: qboolean,
    pub color2D: [byte; 4usize],
}
zeroed_default!(backEndState_t);

/// tr_local.h's trGlobals_t. `numImages`, `numShaders`, `numModels`,
/// `numSkins` are the Vecs' lengths; `world` is None when no map is loaded
/// (the C's NULL), the images, shaders, models and skins are indexed by
/// [`ImageId`], [`ShaderId`], [`ModelId`], [`SkinId`].
pub struct trGlobals_t {
    pub registered: qboolean,
    pub visCount: c_int,
    pub frameCount: c_int,
    pub viewCount: c_int,
    pub frameSceneNum: c_int,
    pub worldMapLoaded: qboolean,
    pub world: Option<Box<world_t>>,
    pub defaultImage: ImageId,
    pub scratchImage: [ImageId; 32usize],
    pub fogImage: ImageId,
    /// None until R_CreateBuiltinImages makes it (GL_Bind's r_nobind test)
    pub dlightImage: Option<ImageId>,
    pub whiteImage: ImageId,
    pub identityLightImage: ImageId,
    pub defaultShader: ShaderId,
    pub shadowShader: ShaderId,
    pub projectionShadowShader: ShaderId,
    /// the lightmap images (numLightmaps is the length)
    pub lightmaps: Vec<ImageId>,
    /// the entity being culled/drawn by the front end (the C's pointer)
    pub currentEntity: EntIdx,
    pub currentEntityNum: c_int,
    pub shiftedEntityNum: c_int,
    pub currentModel: Option<ModelId>,
    pub viewParms: viewParms_t,
    pub identityLight: f32,
    pub identityLightByte: c_int,
    pub overbrightBits: c_int,
    pub or: orientationr_t,
    pub refdef: trRefdef_t,
    pub viewCluster: c_int,
    pub sunDirection: vec3_t,
    pub pc: frontEndCounters_t,
    pub frontEndMsec: c_int,
    pub models: Vec<model_t>,
    pub images: Vec<image_t>,
    pub shaders: Vec<shader_t>,
    /// shader indexes in sort order (tr_shader.c's sortedShaders)
    pub sortedShaders: Vec<ShaderId>,
    pub skins: Vec<skin_t>,
    pub sinTable: [f32; 1024usize],
    pub squareTable: [f32; 1024usize],
    pub triangleTable: [f32; 1024usize],
    pub sawToothTable: [f32; 1024usize],
    pub inverseSawToothTable: [f32; 1024usize],
    pub fogTable: [f32; 256usize],
}

impl trGlobals_t {
    pub const fn new() -> Self {
        trGlobals_t {
            registered: 0,
            visCount: 0,
            frameCount: 0,
            viewCount: 0,
            frameSceneNum: 0,
            worldMapLoaded: 0,
            world: None,
            defaultImage: 0,
            scratchImage: [0; 32],
            fogImage: 0,
            dlightImage: None,
            whiteImage: 0,
            identityLightImage: 0,
            defaultShader: 0,
            shadowShader: 0,
            projectionShadowShader: 0,
            lightmaps: Vec::new(),
            currentEntity: ENT_WORLD,
            currentEntityNum: 0,
            shiftedEntityNum: 0,
            currentModel: None,
            viewParms: q3zero::zeroed(),
            identityLight: 0.0,
            identityLightByte: 0,
            overbrightBits: 0,
            or: q3zero::zeroed(),
            refdef: q3zero::zeroed(),
            viewCluster: 0,
            sunDirection: [0.0; 3],
            pc: q3zero::zeroed(),
            frontEndMsec: 0,
            models: Vec::new(),
            images: Vec::new(),
            shaders: Vec::new(),
            sortedShaders: Vec::new(),
            skins: Vec::new(),
            sinTable: [0.0; 1024],
            squareTable: [0.0; 1024],
            triangleTable: [0.0; 1024],
            sawToothTable: [0.0; 1024],
            inverseSawToothTable: [0.0; 1024],
            fogTable: [0.0; 256],
        }
    }
}

pub type color4ub_t = [byte; 4usize];

#[derive(Copy, Clone)]
pub struct stageVars {
    pub colors: [color4ub_t; 1000usize],
    pub texcoords: [[vec2_t; 1000usize]; 2usize],
}
zeroed_default!(stageVars);
pub type stageVars_t = stageVars;

/// 16-byte aligned (R_Init warns when tess.xyz is not, and gcc gives the C's
/// `tess` at least that): the size is a multiple of 16 already, so only
/// the alignment differs from the C type's
#[repr(C, align(16))]
#[derive(Copy, Clone)]
pub struct shaderCommands_s {
    pub indexes: [glIndex_t; 6000usize],
    pub xyz: [vec4_t; 1000usize],
    pub normal: [vec4_t; 1000usize],
    pub texCoords: [[vec2_t; 2usize]; 1000usize],
    pub vertexColors: [color4ub_t; 1000usize],
    pub vertexDlightBits: [c_int; 1000usize],
    pub svars: stageVars_t,
    pub constantColor255: [color4ub_t; 1000usize],
    /// the shader being built (RB_BeginSurface's); its stages are
    /// `tr.shaders[tess.shader].stages` (the C's `xstages`)
    pub shader: ShaderId,
    pub shaderTime: f32,
    pub fogNum: c_int,
    pub dlightBits: c_int,
    pub numIndexes: c_int,
    pub numVertexes: c_int,
    pub numPasses: c_int,
    pub currentStageIteratorFunc: Option<fn(&mut crate::state::Renderer)>,
}
zeroed_default!(shaderCommands_s);
pub type shaderCommands_t = shaderCommands_s;

// ---------------------------------------------------------------------------
// The render command list (what the front end tells the back end). The C
// wrote structs one after another into a byte array, each starting with its
// id, and the back end read them back by id: here a Vec of enum values.
// `used` still counts the C's bytes, so the list overflows (R_GetCommandBuffer
// returns None) at the same point.

/// one render command (the C's `*Command_t`)
#[derive(Clone)]
pub enum RenderCmd {
    SetColor([f32; 4usize]),
    StretchPic { shader: ShaderId, x: f32, y: f32, w: f32, h: f32, s1: f32, t1: f32, s2: f32, t2: f32 },
    /// draws `backEndData.drawSurfs[first..first + num]`
    DrawSurfs { refdef: trRefdef_t, viewParms: viewParms_t, first: usize, num: c_int },
    DrawBuffer,
    SwapBuffers,
    Screenshot { x: c_int, y: c_int, width: c_int, height: c_int, fileName: std::ffi::CString, jpeg: qboolean },
}

#[derive(Default)]
pub struct renderCommandList_t {
    pub cmds: Vec<RenderCmd>,
    /// the C's bytes used
    pub used: c_int,
}

/// What the front end hands the back end (backEndData[0]): the frame's
/// entities (slots [`ENT_WORLD`] and [`ENT_2D`] after them), dlights, polys
/// and draw surfaces, and the command list. R_Init sizes the Vecs.
pub struct backEndData_t {
    /// MAX_DRAWSURFS
    pub drawSurfs: Vec<drawSurf_t>,
    pub dlights: [dlight_t; 32usize],
    /// MAX_ENTITIES + 2
    pub entities: Vec<trRefEntity_t>,
    /// max_polys
    pub polys: Vec<srfPoly_t>,
    /// max_polyverts
    pub polyVerts: Vec<polyVert_t>,
    pub commands: renderCommandList_t,
}
impl backEndData_t {
    pub const fn new() -> Self {
        backEndData_t {
            drawSurfs: Vec::new(),
            dlights: [dlight_s {
                origin: [0.0; 3],
                color: [0.0; 3],
                radius: 0.0,
                transformed: [0.0; 3],
                additive: 0,
            }; 32],
            entities: Vec::new(),
            polys: Vec::new(),
            polyVerts: Vec::new(),
            commands: renderCommandList_t { cmds: Vec::new(), used: 0 },
        }
    }
}

// ---- defined in tr_init.c

#[derive(Copy, Clone)]
pub struct vidmode_t {
    pub description: &'static std::ffi::CStr,
    pub width: c_int,
    pub height: c_int,
    pub pixelAspect: f32,
}

// ---- defined in tr_image.c

#[derive(Copy, Clone)]
pub struct textureMode_t {
    pub name: &'static std::ffi::CStr,
    pub minimize: c_int,
    pub maximize: c_int,
}

// ---- defined in tr_shadows.c

#[derive(Default, Copy, Clone)]
pub struct edgeDef_t {
    pub i2: c_int,
    pub facing: c_int,
}

// ---- defined in tr_shader.c

#[derive(Copy, Clone)]
pub struct infoParm_t {
    pub name: &'static std::ffi::CStr,
    pub surfaceFlags: c_int,
    pub contents: c_int,
}
#[derive(Default, Copy, Clone)]
pub struct collapse_t {
    pub blendA: c_int,
    pub blendB: c_int,
    pub multitextureEnv: c_int,
    pub multitextureBlend: c_int,
}

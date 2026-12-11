//! The renderer's C types and constants.
//!
//! Those id's headers share with the rest of the engine (q_shared.h,
//! qfiles.h, tr_types.h, tr_public.h, surfaceflags.h) come from
//! q3types, the one copy of every type that crosses a crate boundary. What is defined
//! here is the renderer's own: tr_local.h's types and constants, qgl.h's GL
//! names, and the types some renderer .c files define for themselves.
//! Enums are plain constants. Written by bindgen once, maintained by hand
//! since.
#![allow(non_camel_case_types, non_snake_case, non_upper_case_globals, dead_code)]
#![allow(clippy::all)]

pub use q3types::{
    byte, cplane_t, cvar_t, dbrush_t, dbrushside_t, dfog_t, dheader_t, dleaf_t, dmodel_t, dnode_t, dplane_t,
    drawVert_t, dshader_t, dsurface_t, fontInfo_t, glconfig_t, h_low, lump_t, mapSurfaceType_t, markFragment_t,
    md3Frame_t, md3Header_t, md3Shader_t, md3St_t, md3Surface_t, md3Tag_t, md3Triangle_t, md3XyzNormal_t,
    orientation_t, polyVert_t, qboolean, qfalse, qhandle_t, qtrue, refEntity_t, refdef_t, refexport_t, refimport_t,
    stereoFrame_t, vec2_t, vec3_t, vec4_t, vec_t, CIN_loop, CIN_shader, CIN_silent, BSP_VERSION, CONTENTS_AREAPORTAL,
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
    SHADER_MAX_INDEXES, SHADER_MAX_VERTEXES, SIDE_BACK, SIDE_FRONT, SIDE_ON, STEREO_CENTER, STEREO_LEFT, STEREO_RIGHT,
    SURF_ALPHASHADOW, SURF_DUST, SURF_FLESH, SURF_HINT, SURF_LADDER, SURF_LIGHTFILTER, SURF_METALSTEPS, SURF_NODAMAGE,
    SURF_NODLIGHT, SURF_NODRAW, SURF_NOIMPACT, SURF_NOLIGHTMAP, SURF_NOMARKS, SURF_NONSOLID, SURF_NOSTEPS,
    SURF_POINTLIGHT, SURF_SKY, SURF_SLICK, TC_NONE, TC_S3TC,
};

pub const GL_FALSE: u32 = 0;
pub const GL_TRUE: u32 = 1;
pub const GL_UNSIGNED_BYTE: u32 = 5121;
pub const GL_FLOAT: u32 = 5126;
pub const GL_LINES: u32 = 1;
pub const GL_TRIANGLES: u32 = 4;
pub const GL_TRIANGLE_STRIP: u32 = 5;
pub const GL_QUADS: u32 = 7;
pub const GL_POLYGON: u32 = 9;
pub const GL_VERTEX_ARRAY: u32 = 32884;
pub const GL_COLOR_ARRAY: u32 = 32886;
pub const GL_TEXTURE_COORD_ARRAY: u32 = 32888;
pub const GL_MODELVIEW: u32 = 5888;
pub const GL_PROJECTION: u32 = 5889;
pub const GL_LINE: u32 = 6913;
pub const GL_FILL: u32 = 6914;
pub const GL_FRONT: u32 = 1028;
pub const GL_BACK: u32 = 1029;
pub const GL_CULL_FACE: u32 = 2884;
pub const GL_POLYGON_OFFSET_FILL: u32 = 32823;
pub const GL_LESS: u32 = 513;
pub const GL_EQUAL: u32 = 514;
pub const GL_LEQUAL: u32 = 515;
pub const GL_GREATER: u32 = 516;
pub const GL_NOTEQUAL: u32 = 517;
pub const GL_GEQUAL: u32 = 518;
pub const GL_ALWAYS: u32 = 519;
pub const GL_DEPTH_TEST: u32 = 2929;
pub const GL_DEPTH_COMPONENT: u32 = 6402;
pub const GL_FRONT_AND_BACK: u32 = 1032;
pub const GL_SMOOTH: u32 = 7425;
pub const GL_CLIP_PLANE0: u32 = 12288;
pub const GL_ADD: u32 = 260;
pub const GL_ALPHA_TEST: u32 = 3008;
pub const GL_BLEND: u32 = 3042;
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
pub const GL_STENCIL_TEST: u32 = 2960;
pub const GL_STENCIL_INDEX: u32 = 6401;
pub const GL_KEEP: u32 = 7680;
pub const GL_REPLACE: u32 = 7681;
pub const GL_INCR: u32 = 7682;
pub const GL_DECR: u32 = 7683;
pub const GL_BACK_LEFT: u32 = 1026;
pub const GL_BACK_RIGHT: u32 = 1027;
pub const GL_RGB: u32 = 6407;
pub const GL_RGBA: u32 = 6408;
pub const GL_MAX_TEXTURE_SIZE: u32 = 3379;
pub const GL_SCISSOR_TEST: u32 = 3089;
pub const GL_TEXTURE_ENV: u32 = 8960;
pub const GL_TEXTURE_ENV_MODE: u32 = 8704;
pub const GL_TEXTURE_2D: u32 = 3553;
pub const GL_TEXTURE_WRAP_S: u32 = 10242;
pub const GL_TEXTURE_WRAP_T: u32 = 10243;
pub const GL_TEXTURE_MAG_FILTER: u32 = 10240;
pub const GL_TEXTURE_MIN_FILTER: u32 = 10241;
pub const GL_TEXTURE_BORDER_COLOR: u32 = 4100;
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
pub const GL_NO_ERROR: u32 = 0;
pub const GL_INVALID_ENUM: u32 = 1280;
pub const GL_INVALID_VALUE: u32 = 1281;
pub const GL_INVALID_OPERATION: u32 = 1282;
pub const GL_STACK_OVERFLOW: u32 = 1283;
pub const GL_STACK_UNDERFLOW: u32 = 1284;
pub const GL_OUT_OF_MEMORY: u32 = 1285;
pub const GL_DEPTH_BUFFER_BIT: u32 = 256;
pub const GL_STENCIL_BUFFER_BIT: u32 = 1024;
pub const GL_COLOR_BUFFER_BIT: u32 = 16384;
pub const GL_RGB5: u32 = 32848;
pub const GL_RGB8: u32 = 32849;
pub const GL_RGBA4: u32 = 32854;
pub const GL_RGBA8: u32 = 32856;
pub const GL_TEXTURE0_ARB: u32 = 33984;
pub const GL_TEXTURE1_ARB: u32 = 33985;
pub const GL_MAX_ACTIVE_TEXTURES_ARB: u32 = 34018;
pub const GL_INDEX_TYPE: u32 = 5125;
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
/// tr_local.h's glstate_t: what the back end last set, so it sets only
/// what changes; and `bound`, the texture bound on each unit as the draws
/// see it. GL_Bind binds only when `currenttextures` says the image is not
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
    pub bound: [GLuint; 2],
    /// glColor's colour and unit 0's glTexCoord, for vertices without
    /// their own
    pub color: [f32; 4],
    pub texCoord: [f32; 2],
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
            bound: [0; 2],
            color: [1.0; 4],
            texCoord: [0.0; 2],
        }
    }
}

pub type GLenum = ::std::ffi::c_uint;
pub type GLboolean = ::std::ffi::c_uchar;
pub type GLbitfield = ::std::ffi::c_uint;
pub type GLvoid = ::std::ffi::c_void;
pub type GLint = ::std::ffi::c_int;
pub type GLubyte = ::std::ffi::c_uchar;
pub type GLuint = ::std::ffi::c_uint;
pub type GLsizei = ::std::ffi::c_int;
pub type GLfloat = f32;
pub type GLclampf = f32;
pub type GLdouble = f64;
pub type GLclampd = f64;
pub type glIndex_t = ::std::ffi::c_uint;
#[repr(C)]
#[derive(Default, Copy, Clone)]
pub struct dlight_s {
    pub origin: vec3_t,
    pub color: vec3_t,
    pub radius: f32,
    pub transformed: vec3_t,
    pub additive: ::std::ffi::c_int,
}
pub type dlight_t = dlight_s;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct trRefEntity_t {
    pub e: refEntity_t,
    pub axisLength: f32,
    pub needDlights: qboolean,
    pub lightingCalculated: qboolean,
    pub lightDir: vec3_t,
    pub ambientLight: vec3_t,
    pub ambientLightInt: ::std::ffi::c_int,
    pub directedLight: vec3_t,
}
impl Default for trRefEntity_t {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
#[repr(C)]
#[derive(Default, Copy, Clone)]
pub struct orientationr_t {
    pub origin: vec3_t,
    pub axis: [vec3_t; 3usize],
    pub viewOrigin: vec3_t,
    pub modelMatrix: [f32; 16usize],
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct image_s {
    pub imgName: [::std::ffi::c_char; 64usize],
    pub width: ::std::ffi::c_int,
    pub height: ::std::ffi::c_int,
    pub uploadWidth: ::std::ffi::c_int,
    pub uploadHeight: ::std::ffi::c_int,
    pub texnum: GLuint,
    pub frameUsed: ::std::ffi::c_int,
    pub internalFormat: ::std::ffi::c_int,
    pub TMU: ::std::ffi::c_int,
    pub mipmap: qboolean,
    pub allowPicmip: qboolean,
    pub wrapClampMode: ::std::ffi::c_int,
    pub next: *mut image_s,
}
impl Default for image_s {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type image_t = image_s;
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
#[repr(C)]
#[derive(Copy, Clone)]
pub struct waveForm_t {
    pub func: genFunc_t,
    pub base: f32,
    pub amplitude: f32,
    pub phase: f32,
    pub frequency: f32,
}
impl Default for waveForm_t {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub const TMOD_NONE: texMod_t = 0;
pub const TMOD_TRANSFORM: texMod_t = 1;
pub const TMOD_TURBULENT: texMod_t = 2;
pub const TMOD_SCROLL: texMod_t = 3;
pub const TMOD_SCALE: texMod_t = 4;
pub const TMOD_STRETCH: texMod_t = 5;
pub const TMOD_ROTATE: texMod_t = 6;
pub const TMOD_ENTITY_TRANSLATE: texMod_t = 7;
pub type texMod_t = ::std::ffi::c_uint;
#[repr(C)]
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
impl Default for deformStage_t {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
#[repr(C)]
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
impl Default for texModInfo_t {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct textureBundle_t {
    pub image: [*mut image_t; 8usize],
    pub numImageAnimations: ::std::ffi::c_int,
    pub imageAnimationSpeed: f32,
    pub tcGen: texCoordGen_t,
    pub tcGenVectors: [vec3_t; 2usize],
    pub numTexMods: ::std::ffi::c_int,
    pub texMods: *mut texModInfo_t,
    pub videoMapHandle: ::std::ffi::c_int,
    pub isLightmap: qboolean,
    pub vertexLightmap: qboolean,
    pub isVideoMap: qboolean,
}
impl Default for textureBundle_t {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct shaderStage_t {
    pub active: qboolean,
    pub bundle: [textureBundle_t; 2usize],
    pub rgbWave: waveForm_t,
    pub rgbGen: colorGen_t,
    pub alphaWave: waveForm_t,
    pub alphaGen: alphaGen_t,
    pub constantColor: [byte; 4usize],
    pub stateBits: ::std::ffi::c_uint,
    pub adjustColorsForFog: acff_t,
    pub isDetail: qboolean,
}
impl Default for shaderStage_t {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub const CT_FRONT_SIDED: cullType_t = 0;
pub const CT_BACK_SIDED: cullType_t = 1;
pub const CT_TWO_SIDED: cullType_t = 2;
pub type cullType_t = ::std::ffi::c_uint;
pub const FP_EQUAL: fogPass_t = 1;
pub const FP_LE: fogPass_t = 2;
pub type fogPass_t = ::std::ffi::c_uint;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct skyParms_t {
    pub cloudHeight: f32,
    pub outerbox: [*mut image_t; 6usize],
    pub innerbox: [*mut image_t; 6usize],
}
impl Default for skyParms_t {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
#[repr(C)]
#[derive(Default, Copy, Clone)]
pub struct fogParms_t {
    pub color: vec3_t,
    pub depthForOpaque: f32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct shader_s {
    pub name: [::std::ffi::c_char; 64usize],
    pub lightmapIndex: ::std::ffi::c_int,
    pub index: ::std::ffi::c_int,
    pub sortedIndex: ::std::ffi::c_int,
    pub sort: f32,
    pub defaultShader: qboolean,
    pub explicitlyDefined: qboolean,
    pub surfaceFlags: ::std::ffi::c_int,
    pub contentFlags: ::std::ffi::c_int,
    pub entityMergable: qboolean,
    pub isSky: qboolean,
    pub sky: skyParms_t,
    pub fogParms: fogParms_t,
    pub portalRange: f32,
    pub multitextureEnv: ::std::ffi::c_int,
    pub cullType: cullType_t,
    pub polygonOffset: qboolean,
    pub noMipMaps: qboolean,
    pub noPicMip: qboolean,
    pub fogPass: fogPass_t,
    pub needsNormal: qboolean,
    pub needsST1: qboolean,
    pub needsST2: qboolean,
    pub needsColor: qboolean,
    pub numDeforms: ::std::ffi::c_int,
    pub deforms: [deformStage_t; 3usize],
    pub numUnfoggedPasses: ::std::ffi::c_int,
    pub stages: [*mut shaderStage_t; 8usize],
    pub optimalStageIteratorFunc: ::std::option::Option<unsafe fn(&mut crate::tr_main::Renderer)>,
    pub clampTime: f32,
    pub timeOffset: f32,
    pub numStates: ::std::ffi::c_int,
    pub currentShader: *mut shader_s,
    pub parentShader: *mut shader_s,
    pub currentState: ::std::ffi::c_int,
    pub expireTime: ::std::ffi::c_long,
    pub remappedShader: *mut shader_s,
    pub shaderStates: [::std::ffi::c_int; 32usize],
    pub next: *mut shader_s,
}
impl Default for shader_s {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type shader_t = shader_s;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct trRefdef_t {
    pub x: ::std::ffi::c_int,
    pub y: ::std::ffi::c_int,
    pub width: ::std::ffi::c_int,
    pub height: ::std::ffi::c_int,
    pub fov_x: f32,
    pub fov_y: f32,
    pub vieworg: vec3_t,
    pub viewaxis: [vec3_t; 3usize],
    pub time: ::std::ffi::c_int,
    pub rdflags: ::std::ffi::c_int,
    pub areamask: [byte; 32usize],
    pub areamaskModified: qboolean,
    pub floatTime: f32,
    pub text: [[::std::ffi::c_char; 32usize]; 8usize],
    pub num_entities: ::std::ffi::c_int,
    pub entities: *mut trRefEntity_t,
    pub num_dlights: ::std::ffi::c_int,
    pub dlights: *mut dlight_s,
    pub numPolys: ::std::ffi::c_int,
    pub polys: *mut srfPoly_s,
    pub numDrawSurfs: ::std::ffi::c_int,
    pub drawSurfs: *mut drawSurf_s,
}
impl Default for trRefdef_t {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct skinSurface_t {
    pub name: [::std::ffi::c_char; 64usize],
    pub shader: *mut shader_t,
}
impl Default for skinSurface_t {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct skin_s {
    pub name: [::std::ffi::c_char; 64usize],
    pub numSurfaces: ::std::ffi::c_int,
    pub surfaces: [*mut skinSurface_t; 32usize],
}
impl Default for skin_s {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type skin_t = skin_s;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct fog_t {
    pub originalBrushNumber: ::std::ffi::c_int,
    pub bounds: [vec3_t; 2usize],
    pub colorInt: ::std::ffi::c_uint,
    pub tcScale: f32,
    pub parms: fogParms_t,
    pub hasSurface: qboolean,
    pub surface: [f32; 4usize],
}
impl Default for fog_t {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct viewParms_t {
    pub or: orientationr_t,
    pub world: orientationr_t,
    pub pvsOrigin: vec3_t,
    pub isPortal: qboolean,
    pub isMirror: qboolean,
    pub frameSceneNum: ::std::ffi::c_int,
    pub frameCount: ::std::ffi::c_int,
    pub portalPlane: cplane_t,
    pub viewportX: ::std::ffi::c_int,
    pub viewportY: ::std::ffi::c_int,
    pub viewportWidth: ::std::ffi::c_int,
    pub viewportHeight: ::std::ffi::c_int,
    pub fovX: f32,
    pub fovY: f32,
    pub projectionMatrix: [f32; 16usize],
    pub frustum: [cplane_t; 4usize],
    pub visBounds: [vec3_t; 2usize],
    pub zFar: f32,
}
impl Default for viewParms_t {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub const SF_BAD: surfaceType_t = 0;
pub const SF_SKIP: surfaceType_t = 1;
pub const SF_FACE: surfaceType_t = 2;
pub const SF_GRID: surfaceType_t = 3;
pub const SF_TRIANGLES: surfaceType_t = 4;
pub const SF_POLY: surfaceType_t = 5;
pub const SF_MD3: surfaceType_t = 6;
pub const SF_FLARE: surfaceType_t = 8;
pub const SF_ENTITY: surfaceType_t = 9;
pub const SF_DISPLAY_LIST: surfaceType_t = 10;
pub const SF_NUM_SURFACE_TYPES: surfaceType_t = 11;
pub type surfaceType_t = ::std::ffi::c_uint;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct drawSurf_s {
    pub sort: ::std::ffi::c_uint,
    pub surface: *mut surfaceType_t,
}
impl Default for drawSurf_s {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type drawSurf_t = drawSurf_s;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct srfPoly_s {
    pub surfaceType: surfaceType_t,
    pub hShader: qhandle_t,
    pub fogIndex: ::std::ffi::c_int,
    pub numVerts: ::std::ffi::c_int,
    pub verts: *mut polyVert_t,
}
impl Default for srfPoly_s {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type srfPoly_t = srfPoly_s;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct srfFlare_s {
    pub surfaceType: surfaceType_t,
    pub origin: vec3_t,
    pub normal: vec3_t,
    pub color: vec3_t,
}
impl Default for srfFlare_s {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type srfFlare_t = srfFlare_s;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct srfGridMesh_s {
    pub surfaceType: surfaceType_t,
    pub dlightBits: [::std::ffi::c_int; 2usize],
    pub meshBounds: [vec3_t; 2usize],
    pub localOrigin: vec3_t,
    pub meshRadius: f32,
    pub lodOrigin: vec3_t,
    pub lodRadius: f32,
    pub lodFixed: ::std::ffi::c_int,
    pub lodStitched: ::std::ffi::c_int,
    pub width: ::std::ffi::c_int,
    pub height: ::std::ffi::c_int,
    pub widthLodError: *mut f32,
    pub heightLodError: *mut f32,
    pub verts: [drawVert_t; 1usize],
}
impl Default for srfGridMesh_s {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type srfGridMesh_t = srfGridMesh_s;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct srfSurfaceFace_t {
    pub surfaceType: surfaceType_t,
    pub plane: cplane_t,
    pub dlightBits: [::std::ffi::c_int; 2usize],
    pub numPoints: ::std::ffi::c_int,
    pub numIndices: ::std::ffi::c_int,
    pub ofsIndices: ::std::ffi::c_int,
    pub points: [[f32; 8usize]; 1usize],
}
impl Default for srfSurfaceFace_t {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct srfTriangles_t {
    pub surfaceType: surfaceType_t,
    pub dlightBits: [::std::ffi::c_int; 2usize],
    pub bounds: [vec3_t; 2usize],
    pub localOrigin: vec3_t,
    pub radius: f32,
    pub numIndexes: ::std::ffi::c_int,
    pub indexes: *mut ::std::ffi::c_int,
    pub numVerts: ::std::ffi::c_int,
    pub verts: *mut drawVert_t,
}
impl Default for srfTriangles_t {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct msurface_s {
    pub viewCount: ::std::ffi::c_int,
    pub shader: *mut shader_s,
    pub fogIndex: ::std::ffi::c_int,
    pub data: *mut surfaceType_t,
}
impl Default for msurface_s {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type msurface_t = msurface_s;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct mnode_s {
    pub contents: ::std::ffi::c_int,
    pub visframe: ::std::ffi::c_int,
    pub mins: vec3_t,
    pub maxs: vec3_t,
    pub parent: *mut mnode_s,
    pub plane: *mut cplane_t,
    pub children: [*mut mnode_s; 2usize],
    pub cluster: ::std::ffi::c_int,
    pub area: ::std::ffi::c_int,
    pub firstmarksurface: *mut *mut msurface_t,
    pub nummarksurfaces: ::std::ffi::c_int,
}
impl Default for mnode_s {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type mnode_t = mnode_s;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct bmodel_t {
    pub bounds: [vec3_t; 2usize],
    pub firstSurface: *mut msurface_t,
    pub numSurfaces: ::std::ffi::c_int,
}
impl Default for bmodel_t {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
/// tr_local.h's world_t, owning its arrays. Each pointer in it (a node's
/// children, plane and mark surfaces, a mark surface, a bmodel's first
/// surface, a surface's data) points into these, which are not resized
/// after the load.
pub struct world_t {
    pub name: [::std::ffi::c_char; 64usize],
    pub baseName: [::std::ffi::c_char; 64usize],
    pub shaders: Vec<dshader_t>,
    pub bmodels: Vec<bmodel_t>,
    pub planes: Vec<cplane_t>,
    /// the decision nodes, then the leafs
    pub nodes: Vec<mnode_t>,
    pub surfaces: Vec<msurface_t>,
    pub marksurfaces: Vec<*mut msurface_t>,
    /// fog 0 is no fog
    pub fogs: Vec<fog_t>,
    pub lightGridOrigin: vec3_t,
    pub lightGridSize: vec3_t,
    pub lightGridInverseSize: vec3_t,
    pub lightGridBounds: [::std::ffi::c_int; 3usize],
    /// empty for no light grid
    pub lightGridData: Vec<byte>,
    pub numClusters: ::std::ffi::c_int,
    pub clusterBytes: ::std::ffi::c_int,
    /// the collision map's visibility (tr.externalVisData) or visData
    pub vis: *const byte,
    pub visData: Vec<byte>,
    pub novis: Vec<byte>,
    pub entityString: Vec<::std::ffi::c_char>,
    pub entityParsePoint: *mut ::std::ffi::c_char,
    /// the surfaces' variable-sized structs (srfSurfaceFace_t and the
    /// like) and the grids' lod error tables, zeroed as the hunk was
    pub surfaceData: Vec<Box<[u128]>>,
}
impl world_t {
    pub const EMPTY: world_t = world_t {
        name: [0; 64],
        baseName: [0; 64],
        shaders: Vec::new(),
        bmodels: Vec::new(),
        planes: Vec::new(),
        nodes: Vec::new(),
        surfaces: Vec::new(),
        marksurfaces: Vec::new(),
        fogs: Vec::new(),
        lightGridOrigin: [0.0; 3],
        lightGridSize: [0.0; 3],
        lightGridInverseSize: [0.0; 3],
        lightGridBounds: [0; 3],
        lightGridData: Vec::new(),
        numClusters: 0,
        clusterBytes: 0,
        vis: ::std::ptr::null(),
        visData: Vec::new(),
        novis: Vec::new(),
        entityString: Vec::new(),
        entityParsePoint: ::std::ptr::null_mut(),
        surfaceData: Vec::new(),
    };
}
pub const MOD_BAD: modtype_t = 0;
pub const MOD_BRUSH: modtype_t = 1;
pub const MOD_MESH: modtype_t = 2;
pub type modtype_t = ::std::ffi::c_uint;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct model_s {
    pub name: [::std::ffi::c_char; 64usize],
    pub type_: modtype_t,
    pub index: ::std::ffi::c_int,
    pub dataSize: ::std::ffi::c_int,
    pub bmodel: *mut bmodel_t,
    pub md3: [*mut md3Header_t; 3usize],
    pub numLods: ::std::ffi::c_int,
}
impl Default for model_s {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type model_t = model_s;
#[repr(C)]
#[derive(Default, Copy, Clone)]
pub struct frontEndCounters_t {
    pub c_sphere_cull_patch_in: ::std::ffi::c_int,
    pub c_sphere_cull_patch_clip: ::std::ffi::c_int,
    pub c_sphere_cull_patch_out: ::std::ffi::c_int,
    pub c_box_cull_patch_in: ::std::ffi::c_int,
    pub c_box_cull_patch_clip: ::std::ffi::c_int,
    pub c_box_cull_patch_out: ::std::ffi::c_int,
    pub c_sphere_cull_md3_in: ::std::ffi::c_int,
    pub c_sphere_cull_md3_clip: ::std::ffi::c_int,
    pub c_sphere_cull_md3_out: ::std::ffi::c_int,
    pub c_box_cull_md3_in: ::std::ffi::c_int,
    pub c_box_cull_md3_clip: ::std::ffi::c_int,
    pub c_box_cull_md3_out: ::std::ffi::c_int,
    pub c_leafs: ::std::ffi::c_int,
    pub c_dlightSurfaces: ::std::ffi::c_int,
    pub c_dlightSurfacesCulled: ::std::ffi::c_int,
}
#[repr(C)]
#[derive(Default, Copy, Clone)]
pub struct backEndCounters_t {
    pub c_surfaces: ::std::ffi::c_int,
    pub c_shaders: ::std::ffi::c_int,
    pub c_vertexes: ::std::ffi::c_int,
    pub c_indexes: ::std::ffi::c_int,
    pub c_totalIndexes: ::std::ffi::c_int,
    pub c_overDraw: f32,
    pub c_dlightVertexes: ::std::ffi::c_int,
    pub c_dlightIndexes: ::std::ffi::c_int,
    pub msec: ::std::ffi::c_int,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct backEndState_t {
    pub smpFrame: ::std::ffi::c_int,
    pub refdef: trRefdef_t,
    pub viewParms: viewParms_t,
    pub or: orientationr_t,
    pub pc: backEndCounters_t,
    pub isHyperspace: qboolean,
    pub currentEntity: *mut trRefEntity_t,
    pub projection2D: qboolean,
    pub color2D: [byte; 4usize],
    pub vertexes2D: qboolean,
    pub entity2D: trRefEntity_t,
}
impl Default for backEndState_t {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct trGlobals_t {
    pub registered: qboolean,
    pub visCount: ::std::ffi::c_int,
    pub frameCount: ::std::ffi::c_int,
    pub sceneCount: ::std::ffi::c_int,
    pub viewCount: ::std::ffi::c_int,
    pub smpFrame: ::std::ffi::c_int,
    pub frameSceneNum: ::std::ffi::c_int,
    pub worldMapLoaded: qboolean,
    pub world: *mut world_t,
    pub externalVisData: *const byte,
    pub defaultImage: *mut image_t,
    pub scratchImage: [*mut image_t; 32usize],
    pub fogImage: *mut image_t,
    pub dlightImage: *mut image_t,
    pub whiteImage: *mut image_t,
    pub identityLightImage: *mut image_t,
    pub defaultShader: *mut shader_t,
    pub shadowShader: *mut shader_t,
    pub projectionShadowShader: *mut shader_t,
    pub numLightmaps: ::std::ffi::c_int,
    pub lightmaps: [*mut image_t; 256usize],
    pub currentEntity: *mut trRefEntity_t,
    pub worldEntity: trRefEntity_t,
    pub currentEntityNum: ::std::ffi::c_int,
    pub shiftedEntityNum: ::std::ffi::c_int,
    pub currentModel: *mut model_t,
    pub viewParms: viewParms_t,
    pub identityLight: f32,
    pub identityLightByte: ::std::ffi::c_int,
    pub overbrightBits: ::std::ffi::c_int,
    pub or: orientationr_t,
    pub refdef: trRefdef_t,
    pub viewCluster: ::std::ffi::c_int,
    pub sunDirection: vec3_t,
    pub pc: frontEndCounters_t,
    pub frontEndMsec: ::std::ffi::c_int,
    pub models: [*mut model_t; 1024usize],
    pub numModels: ::std::ffi::c_int,
    pub numImages: ::std::ffi::c_int,
    pub images: [*mut image_t; 2048usize],
    pub numShaders: ::std::ffi::c_int,
    pub shaders: [*mut shader_t; 16384usize],
    pub sortedShaders: [*mut shader_t; 16384usize],
    pub numSkins: ::std::ffi::c_int,
    pub skins: [*mut skin_t; 1024usize],
    pub sinTable: [f32; 1024usize],
    pub squareTable: [f32; 1024usize],
    pub triangleTable: [f32; 1024usize],
    pub sawToothTable: [f32; 1024usize],
    pub inverseSawToothTable: [f32; 1024usize],
    pub fogTable: [f32; 256usize],
}
impl Default for trGlobals_t {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type color4ub_t = [byte; 4usize];
#[repr(C)]
#[derive(Copy, Clone)]
pub struct stageVars {
    pub colors: [color4ub_t; 1000usize],
    pub texcoords: [[vec2_t; 1000usize]; 2usize],
}
impl Default for stageVars {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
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
    pub vertexDlightBits: [::std::ffi::c_int; 1000usize],
    pub svars: stageVars_t,
    pub constantColor255: [color4ub_t; 1000usize],
    pub shader: *mut shader_t,
    pub shaderTime: f32,
    pub fogNum: ::std::ffi::c_int,
    pub dlightBits: ::std::ffi::c_int,
    pub numIndexes: ::std::ffi::c_int,
    pub numVertexes: ::std::ffi::c_int,
    pub numPasses: ::std::ffi::c_int,
    pub currentStageIteratorFunc: ::std::option::Option<unsafe fn(&mut crate::tr_main::Renderer)>,
    pub xstages: *mut *mut shaderStage_t,
}
impl Default for shaderCommands_s {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type shaderCommands_t = shaderCommands_s;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct renderCommandList_t {
    pub cmds: [byte; 262144usize],
    pub used: ::std::ffi::c_int,
}
impl Default for renderCommandList_t {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
#[repr(C)]
#[derive(Default, Copy, Clone)]
pub struct setColorCommand_t {
    pub commandId: ::std::ffi::c_int,
    pub color: [f32; 4usize],
}
#[repr(C)]
#[derive(Default, Copy, Clone)]
pub struct drawBufferCommand_t {
    pub commandId: ::std::ffi::c_int,
    pub buffer: ::std::ffi::c_int,
}
#[repr(C)]
#[derive(Default, Copy, Clone)]
pub struct swapBuffersCommand_t {
    pub commandId: ::std::ffi::c_int,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct stretchPicCommand_t {
    pub commandId: ::std::ffi::c_int,
    pub shader: *mut shader_t,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub s1: f32,
    pub t1: f32,
    pub s2: f32,
    pub t2: f32,
}
impl Default for stretchPicCommand_t {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct drawSurfsCommand_t {
    pub commandId: ::std::ffi::c_int,
    pub refdef: trRefdef_t,
    pub viewParms: viewParms_t,
    pub drawSurfs: *mut drawSurf_t,
    pub numDrawSurfs: ::std::ffi::c_int,
}
impl Default for drawSurfsCommand_t {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct screenshotCommand_t {
    pub commandId: ::std::ffi::c_int,
    pub x: ::std::ffi::c_int,
    pub y: ::std::ffi::c_int,
    pub width: ::std::ffi::c_int,
    pub height: ::std::ffi::c_int,
    pub fileName: *mut ::std::ffi::c_char,
    pub jpeg: qboolean,
}
impl Default for screenshotCommand_t {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub const RC_END_OF_LIST: renderCommand_t = 0;
pub const RC_SET_COLOR: renderCommand_t = 1;
pub const RC_STRETCH_PIC: renderCommand_t = 2;
pub const RC_DRAW_SURFS: renderCommand_t = 3;
pub const RC_DRAW_BUFFER: renderCommand_t = 4;
pub const RC_SWAP_BUFFERS: renderCommand_t = 5;
pub const RC_SCREENSHOT: renderCommand_t = 6;
pub type renderCommand_t = ::std::ffi::c_uint;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct backEndData_t {
    pub drawSurfs: [drawSurf_t; 65536usize],
    pub dlights: [dlight_t; 32usize],
    pub entities: [trRefEntity_t; 1023usize],
    pub polys: *mut srfPoly_t,
    pub polyVerts: *mut polyVert_t,
    pub commands: renderCommandList_t,
}
impl Default for backEndData_t {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}

// ---- defined in tr_font.c

#[repr(C)]
pub struct __BindgenUnionField<T>(::std::marker::PhantomData<T>);
impl<T> __BindgenUnionField<T> {
    #[inline]
    pub const fn new() -> Self {
        __BindgenUnionField(::std::marker::PhantomData)
    }
    #[inline]
    pub const unsafe fn as_ref(&self) -> &T {
        unsafe { ::std::mem::transmute(self) }
    }
    #[inline]
    pub const unsafe fn as_mut(&mut self) -> &mut T {
        unsafe { ::std::mem::transmute(self) }
    }
}
impl<T> ::std::default::Default for __BindgenUnionField<T> {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}
impl<T> ::std::clone::Clone for __BindgenUnionField<T> {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> ::std::marker::Copy for __BindgenUnionField<T> {}
impl<T> ::std::fmt::Debug for __BindgenUnionField<T> {
    fn fmt(&self, fmt: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
        fmt.write_str("__BindgenUnionField")
    }
}
impl<T> ::std::hash::Hash for __BindgenUnionField<T> {
    fn hash<H: ::std::hash::Hasher>(&self, _state: &mut H) {}
}
impl<T> ::std::cmp::PartialEq for __BindgenUnionField<T> {
    fn eq(&self, _other: &__BindgenUnionField<T>) -> bool {
        true
    }
}
impl<T> ::std::cmp::Eq for __BindgenUnionField<T> {}
#[repr(C)]
pub struct poor {
    pub fred: __BindgenUnionField<[byte; 4usize]>,
    pub ffred: __BindgenUnionField<f32>,
    pub bindgen_union_field: u32,
}
impl Default for poor {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}

// ---- defined in tr_init.c

#[repr(C)]
#[derive(Copy, Clone)]
pub struct vidmode_s {
    pub description: *const ::std::ffi::c_char,
    pub width: ::std::ffi::c_int,
    pub height: ::std::ffi::c_int,
    pub pixelAspect: f32,
}
impl Default for vidmode_s {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type vidmode_t = vidmode_s;

// ---- defined in tr_image.c

#[repr(C)]
#[derive(Copy, Clone)]
pub struct textureMode_t {
    pub name: *mut ::std::ffi::c_char,
    pub minimize: ::std::ffi::c_int,
    pub maximize: ::std::ffi::c_int,
}
impl Default for textureMode_t {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}

// ---- defined in tr_shadows.c

#[repr(C)]
#[derive(Default, Copy, Clone)]
pub struct edgeDef_t {
    pub i2: ::std::ffi::c_int,
    pub facing: ::std::ffi::c_int,
}

// ---- defined in tr_shader.c

#[repr(C)]
#[derive(Copy, Clone)]
pub struct infoParm_t {
    pub name: *mut ::std::ffi::c_char,
    pub clearSolid: ::std::ffi::c_int,
    pub surfaceFlags: ::std::ffi::c_int,
    pub contents: ::std::ffi::c_int,
}
impl Default for infoParm_t {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
#[repr(C)]
#[derive(Default, Copy, Clone)]
pub struct collapse_t {
    pub blendA: ::std::ffi::c_int,
    pub blendB: ::std::ffi::c_int,
    pub multitextureEnv: ::std::ffi::c_int,
    pub multitextureBlend: ::std::ffi::c_int,
}

//! The renderer's C types and constants.
//!
//! Those id's headers share with the rest of the engine (q_shared.h,
//! qfiles.h, tr_types.h, tr_public.h, surfaceflags.h, glstate_t) come from
//! q3types, the one copy of every type that crosses a crate boundary; the
//! JPEG library's (jpeglib.h, for SaveJPG) from q3jpeg. What is defined
//! here is the renderer's own: tr_local.h's types and constants, qgl.h's GL
//! names, and the types some renderer .c files define for themselves.
//! Enums are plain constants. Written by bindgen once, maintained by hand
//! since; the layout tests (tests/, against q3ref-renderer's layout.c)
//! compare each struct's size and field offsets with the C compiler's.
#![allow(
    non_camel_case_types,
    non_snake_case,
    non_upper_case_globals,
    dead_code
)]
#![allow(clippy::all)]

pub use q3types::{
    BSP_VERSION, CIN_loop, CIN_shader, CIN_silent, CONTENTS_AREAPORTAL, CONTENTS_CLUSTERPORTAL,
    CONTENTS_DETAIL, CONTENTS_DONOTENTER, CONTENTS_FOG, CONTENTS_LAVA, CONTENTS_MONSTERCLIP,
    CONTENTS_NODROP, CONTENTS_ORIGIN, CONTENTS_PLAYERCLIP, CONTENTS_SLIME, CONTENTS_SOLID,
    CONTENTS_STRUCTURAL, CONTENTS_TRANSLUCENT, CONTENTS_WATER, CVAR_ARCHIVE, CVAR_CHEAT,
    CVAR_LATCH, CVAR_TEMP, ENTITYNUM_WORLD, ERR_DISCONNECT, ERR_DROP, ERR_FATAL,
    ERR_SERVERDISCONNECT, FILE, GLYPHS_PER_FONT, GLYPH_END, GLYPH_START, LUMP_BRUSHES,
    LUMP_BRUSHSIDES, LUMP_DRAWINDEXES, LUMP_DRAWVERTS, LUMP_ENTITIES, LUMP_FOGS, LUMP_LEAFS,
    LUMP_LEAFSURFACES, LUMP_LIGHTGRID, LUMP_LIGHTMAPS, LUMP_MODELS, LUMP_NODES, LUMP_PLANES,
    LUMP_SHADERS, LUMP_SURFACES, LUMP_VISIBILITY, MAX_DLIGHTS, MAX_MAP_AREA_BYTES, MAX_OSPATH,
    MAX_QPATH, MAX_TOKEN_CHARS, MD3_MAX_LODS, MD3_MAX_SURFACES, MD3_VERSION, MD3_XYZ_SCALE,
    MD4_MAX_BONES, MD4_VERSION, MST_FLARE, MST_PATCH, MST_PLANAR, MST_TRIANGLE_SOUP, PATH_SEP,
    PLANE_NON_AXIAL, PLANE_X, PLANE_Y, PLANE_Z, PRINT_ALL, PRINT_DEVELOPER, PRINT_ERROR,
    PRINT_WARNING, RDF_HYPERSPACE, RDF_NOWORLDMODEL, REF_API_VERSION, RF_DEPTHHACK,
    RF_FIRST_PERSON, RF_LIGHTING_ORIGIN, RF_MINLIGHT, RF_NOSHADOW, RF_SHADOW_PLANE,
    RF_THIRD_PERSON, RF_WRAP_FRAMES, RT_BEAM, RT_LIGHTNING, RT_MAX_REF_ENTITY_TYPE, RT_MODEL,
    RT_PORTALSURFACE, RT_RAIL_CORE, RT_RAIL_RINGS, RT_SPRITE, SHADER_MAX_INDEXES,
    SHADER_MAX_VERTEXES, SIDE_BACK, SIDE_FRONT, SIDE_ON, STEREO_CENTER, STEREO_LEFT,
    STEREO_RIGHT, SURF_ALPHASHADOW, SURF_DUST, SURF_FLESH, SURF_HINT, SURF_LADDER,
    SURF_LIGHTFILTER, SURF_METALSTEPS, SURF_NODAMAGE, SURF_NODLIGHT, SURF_NODRAW,
    SURF_NOIMPACT, SURF_NOLIGHTMAP, SURF_NOMARKS, SURF_NONSOLID, SURF_NOSTEPS, SURF_POINTLIGHT,
    SURF_SKY, SURF_SLICK, TC_NONE, TC_S3TC, TargaHeader, _TargaHeader, byte, cplane_s,
    cplane_t, cvar_s, cvar_t, dbrush_t, dbrushside_t, dfog_t, dheader_t, dleaf_t, dmodel_t,
    dnode_t, dplane_t, drawVert_t, dshader_t, dsurface_t, e_status, errorParm_t, fileHandle_t,
    fontInfo_t, glDriverType_t, glHardwareType_t, glconfig_t, glstate_t, glyphInfo_t, h_low,
    ha_pref, lump_t, mapSurfaceType_t, markFragment_t, md3Frame_s, md3Frame_t, md3Header_t,
    md3Shader_t, md3St_t, md3Surface_t, md3Tag_s, md3Tag_t, md3Triangle_t, md3XyzNormal_t,
    md4Bone_t, md4Frame_t, md4Header_t, md4LOD_t, md4Surface_t, md4Triangle_t, md4Vertex_t,
    md4Weight_t, orientation_t, pcx_t, polyVert_t, printParm_t, qboolean, qfalse, qhandle_t,
    qtrue, refEntityType_t, refEntity_t, refdef_t, refexport_t, refimport_t, stereoFrame_t,
    textureCompression_t, vec2_t, vec3_t, vec4_t, vec_t, xcommand_t,
};

pub use q3jpeg::jpeglib::{
    FALSE, JBLOCK, JBLOCKARRAY, JBLOCKROW, JCOEF, JCS_RGB, JDIMENSION, JERR_BAD_STATE,
    JHUFF_TBL, JOCTET, JPOOL_PERMANENT, JQUANT_TBL, JSAMPARRAY, JSAMPIMAGE, JSAMPLE, JSAMPROW,
    JWRN_TOO_MUCH_DATA, J_BUF_MODE, J_COLOR_SPACE, J_DCT_METHOD, J_MESSAGE_CODE, TRUE, UINT16,
    UINT8, boolean, j_common_ptr, j_compress_ptr, jpeg_c_coef_controller,
    jpeg_c_main_controller, jpeg_c_prep_controller, jpeg_color_converter, jpeg_common_struct,
    jpeg_comp_master, jpeg_component_info, jpeg_compress_struct, jpeg_destination_mgr,
    jpeg_downsampler, jpeg_entropy_encoder, jpeg_error_mgr, jpeg_forward_dct,
    jpeg_marker_writer, jpeg_memory_mgr, jpeg_progress_mgr, jpeg_scan_info,
    jvirt_barray_control, jvirt_barray_ptr, jvirt_sarray_control, jvirt_sarray_ptr,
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
pub const CSTATE_START: i32 = 100;
pub const CSTATE_SCANNING: i32 = 101;
pub const CSTATE_RAW_OK: i32 = 102;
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
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of dlight_s"][::std::mem::size_of::<dlight_s>() - 44usize];
    ["Alignment of dlight_s"][::std::mem::align_of::<dlight_s>() - 4usize];
    ["Offset of field: dlight_s::origin"][::std::mem::offset_of!(dlight_s, origin) - 0usize];
    ["Offset of field: dlight_s::color"][::std::mem::offset_of!(dlight_s, color) - 12usize];
    ["Offset of field: dlight_s::radius"][::std::mem::offset_of!(dlight_s, radius) - 24usize];
    ["Offset of field: dlight_s::transformed"]
        [::std::mem::offset_of!(dlight_s, transformed) - 28usize];
    ["Offset of field: dlight_s::additive"][::std::mem::offset_of!(dlight_s, additive) - 40usize];
};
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
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of trRefEntity_t"][::std::mem::size_of::<trRefEntity_t>() - 192usize];
    ["Alignment of trRefEntity_t"][::std::mem::align_of::<trRefEntity_t>() - 4usize];
    ["Offset of field: trRefEntity_t::e"][::std::mem::offset_of!(trRefEntity_t, e) - 0usize];
    ["Offset of field: trRefEntity_t::axisLength"]
        [::std::mem::offset_of!(trRefEntity_t, axisLength) - 140usize];
    ["Offset of field: trRefEntity_t::needDlights"]
        [::std::mem::offset_of!(trRefEntity_t, needDlights) - 144usize];
    ["Offset of field: trRefEntity_t::lightingCalculated"]
        [::std::mem::offset_of!(trRefEntity_t, lightingCalculated) - 148usize];
    ["Offset of field: trRefEntity_t::lightDir"]
        [::std::mem::offset_of!(trRefEntity_t, lightDir) - 152usize];
    ["Offset of field: trRefEntity_t::ambientLight"]
        [::std::mem::offset_of!(trRefEntity_t, ambientLight) - 164usize];
    ["Offset of field: trRefEntity_t::ambientLightInt"]
        [::std::mem::offset_of!(trRefEntity_t, ambientLightInt) - 176usize];
    ["Offset of field: trRefEntity_t::directedLight"]
        [::std::mem::offset_of!(trRefEntity_t, directedLight) - 180usize];
};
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
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of orientationr_t"][::std::mem::size_of::<orientationr_t>() - 124usize];
    ["Alignment of orientationr_t"][::std::mem::align_of::<orientationr_t>() - 4usize];
    ["Offset of field: orientationr_t::origin"]
        [::std::mem::offset_of!(orientationr_t, origin) - 0usize];
    ["Offset of field: orientationr_t::axis"]
        [::std::mem::offset_of!(orientationr_t, axis) - 12usize];
    ["Offset of field: orientationr_t::viewOrigin"]
        [::std::mem::offset_of!(orientationr_t, viewOrigin) - 48usize];
    ["Offset of field: orientationr_t::modelMatrix"]
        [::std::mem::offset_of!(orientationr_t, modelMatrix) - 60usize];
};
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
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of image_s"][::std::mem::size_of::<image_s>() - 120usize];
    ["Alignment of image_s"][::std::mem::align_of::<image_s>() - 8usize];
    ["Offset of field: image_s::imgName"][::std::mem::offset_of!(image_s, imgName) - 0usize];
    ["Offset of field: image_s::width"][::std::mem::offset_of!(image_s, width) - 64usize];
    ["Offset of field: image_s::height"][::std::mem::offset_of!(image_s, height) - 68usize];
    ["Offset of field: image_s::uploadWidth"]
        [::std::mem::offset_of!(image_s, uploadWidth) - 72usize];
    ["Offset of field: image_s::uploadHeight"]
        [::std::mem::offset_of!(image_s, uploadHeight) - 76usize];
    ["Offset of field: image_s::texnum"][::std::mem::offset_of!(image_s, texnum) - 80usize];
    ["Offset of field: image_s::frameUsed"][::std::mem::offset_of!(image_s, frameUsed) - 84usize];
    ["Offset of field: image_s::internalFormat"]
        [::std::mem::offset_of!(image_s, internalFormat) - 88usize];
    ["Offset of field: image_s::TMU"][::std::mem::offset_of!(image_s, TMU) - 92usize];
    ["Offset of field: image_s::mipmap"][::std::mem::offset_of!(image_s, mipmap) - 96usize];
    ["Offset of field: image_s::allowPicmip"]
        [::std::mem::offset_of!(image_s, allowPicmip) - 100usize];
    ["Offset of field: image_s::wrapClampMode"]
        [::std::mem::offset_of!(image_s, wrapClampMode) - 104usize];
    ["Offset of field: image_s::next"][::std::mem::offset_of!(image_s, next) - 112usize];
};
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
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of waveForm_t"][::std::mem::size_of::<waveForm_t>() - 20usize];
    ["Alignment of waveForm_t"][::std::mem::align_of::<waveForm_t>() - 4usize];
    ["Offset of field: waveForm_t::func"][::std::mem::offset_of!(waveForm_t, func) - 0usize];
    ["Offset of field: waveForm_t::base"][::std::mem::offset_of!(waveForm_t, base) - 4usize];
    ["Offset of field: waveForm_t::amplitude"]
        [::std::mem::offset_of!(waveForm_t, amplitude) - 8usize];
    ["Offset of field: waveForm_t::phase"][::std::mem::offset_of!(waveForm_t, phase) - 12usize];
    ["Offset of field: waveForm_t::frequency"]
        [::std::mem::offset_of!(waveForm_t, frequency) - 16usize];
};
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
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of deformStage_t"][::std::mem::size_of::<deformStage_t>() - 52usize];
    ["Alignment of deformStage_t"][::std::mem::align_of::<deformStage_t>() - 4usize];
    ["Offset of field: deformStage_t::deformation"]
        [::std::mem::offset_of!(deformStage_t, deformation) - 0usize];
    ["Offset of field: deformStage_t::moveVector"]
        [::std::mem::offset_of!(deformStage_t, moveVector) - 4usize];
    ["Offset of field: deformStage_t::deformationWave"]
        [::std::mem::offset_of!(deformStage_t, deformationWave) - 16usize];
    ["Offset of field: deformStage_t::deformationSpread"]
        [::std::mem::offset_of!(deformStage_t, deformationSpread) - 36usize];
    ["Offset of field: deformStage_t::bulgeWidth"]
        [::std::mem::offset_of!(deformStage_t, bulgeWidth) - 40usize];
    ["Offset of field: deformStage_t::bulgeHeight"]
        [::std::mem::offset_of!(deformStage_t, bulgeHeight) - 44usize];
    ["Offset of field: deformStage_t::bulgeSpeed"]
        [::std::mem::offset_of!(deformStage_t, bulgeSpeed) - 48usize];
};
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
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of texModInfo_t"][::std::mem::size_of::<texModInfo_t>() - 68usize];
    ["Alignment of texModInfo_t"][::std::mem::align_of::<texModInfo_t>() - 4usize];
    ["Offset of field: texModInfo_t::type_"][::std::mem::offset_of!(texModInfo_t, type_) - 0usize];
    ["Offset of field: texModInfo_t::wave"][::std::mem::offset_of!(texModInfo_t, wave) - 4usize];
    ["Offset of field: texModInfo_t::matrix"]
        [::std::mem::offset_of!(texModInfo_t, matrix) - 24usize];
    ["Offset of field: texModInfo_t::translate"]
        [::std::mem::offset_of!(texModInfo_t, translate) - 40usize];
    ["Offset of field: texModInfo_t::scale"][::std::mem::offset_of!(texModInfo_t, scale) - 48usize];
    ["Offset of field: texModInfo_t::scroll"]
        [::std::mem::offset_of!(texModInfo_t, scroll) - 56usize];
    ["Offset of field: texModInfo_t::rotateSpeed"]
        [::std::mem::offset_of!(texModInfo_t, rotateSpeed) - 64usize];
};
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
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of textureBundle_t"][::std::mem::size_of::<textureBundle_t>() - 128usize];
    ["Alignment of textureBundle_t"][::std::mem::align_of::<textureBundle_t>() - 8usize];
    ["Offset of field: textureBundle_t::image"]
        [::std::mem::offset_of!(textureBundle_t, image) - 0usize];
    ["Offset of field: textureBundle_t::numImageAnimations"]
        [::std::mem::offset_of!(textureBundle_t, numImageAnimations) - 64usize];
    ["Offset of field: textureBundle_t::imageAnimationSpeed"]
        [::std::mem::offset_of!(textureBundle_t, imageAnimationSpeed) - 68usize];
    ["Offset of field: textureBundle_t::tcGen"]
        [::std::mem::offset_of!(textureBundle_t, tcGen) - 72usize];
    ["Offset of field: textureBundle_t::tcGenVectors"]
        [::std::mem::offset_of!(textureBundle_t, tcGenVectors) - 76usize];
    ["Offset of field: textureBundle_t::numTexMods"]
        [::std::mem::offset_of!(textureBundle_t, numTexMods) - 100usize];
    ["Offset of field: textureBundle_t::texMods"]
        [::std::mem::offset_of!(textureBundle_t, texMods) - 104usize];
    ["Offset of field: textureBundle_t::videoMapHandle"]
        [::std::mem::offset_of!(textureBundle_t, videoMapHandle) - 112usize];
    ["Offset of field: textureBundle_t::isLightmap"]
        [::std::mem::offset_of!(textureBundle_t, isLightmap) - 116usize];
    ["Offset of field: textureBundle_t::vertexLightmap"]
        [::std::mem::offset_of!(textureBundle_t, vertexLightmap) - 120usize];
    ["Offset of field: textureBundle_t::isVideoMap"]
        [::std::mem::offset_of!(textureBundle_t, isVideoMap) - 124usize];
};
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
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of shaderStage_t"][::std::mem::size_of::<shaderStage_t>() - 328usize];
    ["Alignment of shaderStage_t"][::std::mem::align_of::<shaderStage_t>() - 8usize];
    ["Offset of field: shaderStage_t::active"]
        [::std::mem::offset_of!(shaderStage_t, active) - 0usize];
    ["Offset of field: shaderStage_t::bundle"]
        [::std::mem::offset_of!(shaderStage_t, bundle) - 8usize];
    ["Offset of field: shaderStage_t::rgbWave"]
        [::std::mem::offset_of!(shaderStage_t, rgbWave) - 264usize];
    ["Offset of field: shaderStage_t::rgbGen"]
        [::std::mem::offset_of!(shaderStage_t, rgbGen) - 284usize];
    ["Offset of field: shaderStage_t::alphaWave"]
        [::std::mem::offset_of!(shaderStage_t, alphaWave) - 288usize];
    ["Offset of field: shaderStage_t::alphaGen"]
        [::std::mem::offset_of!(shaderStage_t, alphaGen) - 308usize];
    ["Offset of field: shaderStage_t::constantColor"]
        [::std::mem::offset_of!(shaderStage_t, constantColor) - 312usize];
    ["Offset of field: shaderStage_t::stateBits"]
        [::std::mem::offset_of!(shaderStage_t, stateBits) - 316usize];
    ["Offset of field: shaderStage_t::adjustColorsForFog"]
        [::std::mem::offset_of!(shaderStage_t, adjustColorsForFog) - 320usize];
    ["Offset of field: shaderStage_t::isDetail"]
        [::std::mem::offset_of!(shaderStage_t, isDetail) - 324usize];
};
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
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of skyParms_t"][::std::mem::size_of::<skyParms_t>() - 104usize];
    ["Alignment of skyParms_t"][::std::mem::align_of::<skyParms_t>() - 8usize];
    ["Offset of field: skyParms_t::cloudHeight"]
        [::std::mem::offset_of!(skyParms_t, cloudHeight) - 0usize];
    ["Offset of field: skyParms_t::outerbox"]
        [::std::mem::offset_of!(skyParms_t, outerbox) - 8usize];
    ["Offset of field: skyParms_t::innerbox"]
        [::std::mem::offset_of!(skyParms_t, innerbox) - 56usize];
};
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
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of fogParms_t"][::std::mem::size_of::<fogParms_t>() - 16usize];
    ["Alignment of fogParms_t"][::std::mem::align_of::<fogParms_t>() - 4usize];
    ["Offset of field: fogParms_t::color"][::std::mem::offset_of!(fogParms_t, color) - 0usize];
    ["Offset of field: fogParms_t::depthForOpaque"]
        [::std::mem::offset_of!(fogParms_t, depthForOpaque) - 12usize];
};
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
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of shader_s"][::std::mem::size_of::<shader_s>() - 696usize];
    ["Alignment of shader_s"][::std::mem::align_of::<shader_s>() - 8usize];
    ["Offset of field: shader_s::name"][::std::mem::offset_of!(shader_s, name) - 0usize];
    ["Offset of field: shader_s::lightmapIndex"]
        [::std::mem::offset_of!(shader_s, lightmapIndex) - 64usize];
    ["Offset of field: shader_s::index"][::std::mem::offset_of!(shader_s, index) - 68usize];
    ["Offset of field: shader_s::sortedIndex"]
        [::std::mem::offset_of!(shader_s, sortedIndex) - 72usize];
    ["Offset of field: shader_s::sort"][::std::mem::offset_of!(shader_s, sort) - 76usize];
    ["Offset of field: shader_s::defaultShader"]
        [::std::mem::offset_of!(shader_s, defaultShader) - 80usize];
    ["Offset of field: shader_s::explicitlyDefined"]
        [::std::mem::offset_of!(shader_s, explicitlyDefined) - 84usize];
    ["Offset of field: shader_s::surfaceFlags"]
        [::std::mem::offset_of!(shader_s, surfaceFlags) - 88usize];
    ["Offset of field: shader_s::contentFlags"]
        [::std::mem::offset_of!(shader_s, contentFlags) - 92usize];
    ["Offset of field: shader_s::entityMergable"]
        [::std::mem::offset_of!(shader_s, entityMergable) - 96usize];
    ["Offset of field: shader_s::isSky"][::std::mem::offset_of!(shader_s, isSky) - 100usize];
    ["Offset of field: shader_s::sky"][::std::mem::offset_of!(shader_s, sky) - 104usize];
    ["Offset of field: shader_s::fogParms"][::std::mem::offset_of!(shader_s, fogParms) - 208usize];
    ["Offset of field: shader_s::portalRange"]
        [::std::mem::offset_of!(shader_s, portalRange) - 224usize];
    ["Offset of field: shader_s::multitextureEnv"]
        [::std::mem::offset_of!(shader_s, multitextureEnv) - 228usize];
    ["Offset of field: shader_s::cullType"][::std::mem::offset_of!(shader_s, cullType) - 232usize];
    ["Offset of field: shader_s::polygonOffset"]
        [::std::mem::offset_of!(shader_s, polygonOffset) - 236usize];
    ["Offset of field: shader_s::noMipMaps"]
        [::std::mem::offset_of!(shader_s, noMipMaps) - 240usize];
    ["Offset of field: shader_s::noPicMip"][::std::mem::offset_of!(shader_s, noPicMip) - 244usize];
    ["Offset of field: shader_s::fogPass"][::std::mem::offset_of!(shader_s, fogPass) - 248usize];
    ["Offset of field: shader_s::needsNormal"]
        [::std::mem::offset_of!(shader_s, needsNormal) - 252usize];
    ["Offset of field: shader_s::needsST1"][::std::mem::offset_of!(shader_s, needsST1) - 256usize];
    ["Offset of field: shader_s::needsST2"][::std::mem::offset_of!(shader_s, needsST2) - 260usize];
    ["Offset of field: shader_s::needsColor"]
        [::std::mem::offset_of!(shader_s, needsColor) - 264usize];
    ["Offset of field: shader_s::numDeforms"]
        [::std::mem::offset_of!(shader_s, numDeforms) - 268usize];
    ["Offset of field: shader_s::deforms"][::std::mem::offset_of!(shader_s, deforms) - 272usize];
    ["Offset of field: shader_s::numUnfoggedPasses"]
        [::std::mem::offset_of!(shader_s, numUnfoggedPasses) - 428usize];
    ["Offset of field: shader_s::stages"][::std::mem::offset_of!(shader_s, stages) - 432usize];
    ["Offset of field: shader_s::optimalStageIteratorFunc"]
        [::std::mem::offset_of!(shader_s, optimalStageIteratorFunc) - 496usize];
    ["Offset of field: shader_s::clampTime"]
        [::std::mem::offset_of!(shader_s, clampTime) - 504usize];
    ["Offset of field: shader_s::timeOffset"]
        [::std::mem::offset_of!(shader_s, timeOffset) - 508usize];
    ["Offset of field: shader_s::numStates"]
        [::std::mem::offset_of!(shader_s, numStates) - 512usize];
    ["Offset of field: shader_s::currentShader"]
        [::std::mem::offset_of!(shader_s, currentShader) - 520usize];
    ["Offset of field: shader_s::parentShader"]
        [::std::mem::offset_of!(shader_s, parentShader) - 528usize];
    ["Offset of field: shader_s::currentState"]
        [::std::mem::offset_of!(shader_s, currentState) - 536usize];
    ["Offset of field: shader_s::expireTime"]
        [::std::mem::offset_of!(shader_s, expireTime) - 544usize];
    ["Offset of field: shader_s::remappedShader"]
        [::std::mem::offset_of!(shader_s, remappedShader) - 552usize];
    ["Offset of field: shader_s::shaderStates"]
        [::std::mem::offset_of!(shader_s, shaderStates) - 560usize];
    ["Offset of field: shader_s::next"][::std::mem::offset_of!(shader_s, next) - 688usize];
};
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
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of trRefdef_t"][::std::mem::size_of::<trRefdef_t>() - 440usize];
    ["Alignment of trRefdef_t"][::std::mem::align_of::<trRefdef_t>() - 8usize];
    ["Offset of field: trRefdef_t::x"][::std::mem::offset_of!(trRefdef_t, x) - 0usize];
    ["Offset of field: trRefdef_t::y"][::std::mem::offset_of!(trRefdef_t, y) - 4usize];
    ["Offset of field: trRefdef_t::width"][::std::mem::offset_of!(trRefdef_t, width) - 8usize];
    ["Offset of field: trRefdef_t::height"][::std::mem::offset_of!(trRefdef_t, height) - 12usize];
    ["Offset of field: trRefdef_t::fov_x"][::std::mem::offset_of!(trRefdef_t, fov_x) - 16usize];
    ["Offset of field: trRefdef_t::fov_y"][::std::mem::offset_of!(trRefdef_t, fov_y) - 20usize];
    ["Offset of field: trRefdef_t::vieworg"][::std::mem::offset_of!(trRefdef_t, vieworg) - 24usize];
    ["Offset of field: trRefdef_t::viewaxis"]
        [::std::mem::offset_of!(trRefdef_t, viewaxis) - 36usize];
    ["Offset of field: trRefdef_t::time"][::std::mem::offset_of!(trRefdef_t, time) - 72usize];
    ["Offset of field: trRefdef_t::rdflags"][::std::mem::offset_of!(trRefdef_t, rdflags) - 76usize];
    ["Offset of field: trRefdef_t::areamask"]
        [::std::mem::offset_of!(trRefdef_t, areamask) - 80usize];
    ["Offset of field: trRefdef_t::areamaskModified"]
        [::std::mem::offset_of!(trRefdef_t, areamaskModified) - 112usize];
    ["Offset of field: trRefdef_t::floatTime"]
        [::std::mem::offset_of!(trRefdef_t, floatTime) - 116usize];
    ["Offset of field: trRefdef_t::text"][::std::mem::offset_of!(trRefdef_t, text) - 120usize];
    ["Offset of field: trRefdef_t::num_entities"]
        [::std::mem::offset_of!(trRefdef_t, num_entities) - 376usize];
    ["Offset of field: trRefdef_t::entities"]
        [::std::mem::offset_of!(trRefdef_t, entities) - 384usize];
    ["Offset of field: trRefdef_t::num_dlights"]
        [::std::mem::offset_of!(trRefdef_t, num_dlights) - 392usize];
    ["Offset of field: trRefdef_t::dlights"]
        [::std::mem::offset_of!(trRefdef_t, dlights) - 400usize];
    ["Offset of field: trRefdef_t::numPolys"]
        [::std::mem::offset_of!(trRefdef_t, numPolys) - 408usize];
    ["Offset of field: trRefdef_t::polys"][::std::mem::offset_of!(trRefdef_t, polys) - 416usize];
    ["Offset of field: trRefdef_t::numDrawSurfs"]
        [::std::mem::offset_of!(trRefdef_t, numDrawSurfs) - 424usize];
    ["Offset of field: trRefdef_t::drawSurfs"]
        [::std::mem::offset_of!(trRefdef_t, drawSurfs) - 432usize];
};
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
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of skinSurface_t"][::std::mem::size_of::<skinSurface_t>() - 72usize];
    ["Alignment of skinSurface_t"][::std::mem::align_of::<skinSurface_t>() - 8usize];
    ["Offset of field: skinSurface_t::name"][::std::mem::offset_of!(skinSurface_t, name) - 0usize];
    ["Offset of field: skinSurface_t::shader"]
        [::std::mem::offset_of!(skinSurface_t, shader) - 64usize];
};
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
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of skin_s"][::std::mem::size_of::<skin_s>() - 328usize];
    ["Alignment of skin_s"][::std::mem::align_of::<skin_s>() - 8usize];
    ["Offset of field: skin_s::name"][::std::mem::offset_of!(skin_s, name) - 0usize];
    ["Offset of field: skin_s::numSurfaces"][::std::mem::offset_of!(skin_s, numSurfaces) - 64usize];
    ["Offset of field: skin_s::surfaces"][::std::mem::offset_of!(skin_s, surfaces) - 72usize];
};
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
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of fog_t"][::std::mem::size_of::<fog_t>() - 72usize];
    ["Alignment of fog_t"][::std::mem::align_of::<fog_t>() - 4usize];
    ["Offset of field: fog_t::originalBrushNumber"]
        [::std::mem::offset_of!(fog_t, originalBrushNumber) - 0usize];
    ["Offset of field: fog_t::bounds"][::std::mem::offset_of!(fog_t, bounds) - 4usize];
    ["Offset of field: fog_t::colorInt"][::std::mem::offset_of!(fog_t, colorInt) - 28usize];
    ["Offset of field: fog_t::tcScale"][::std::mem::offset_of!(fog_t, tcScale) - 32usize];
    ["Offset of field: fog_t::parms"][::std::mem::offset_of!(fog_t, parms) - 36usize];
    ["Offset of field: fog_t::hasSurface"][::std::mem::offset_of!(fog_t, hasSurface) - 52usize];
    ["Offset of field: fog_t::surface"][::std::mem::offset_of!(fog_t, surface) - 56usize];
};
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
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of viewParms_t"][::std::mem::size_of::<viewParms_t>() - 492usize];
    ["Alignment of viewParms_t"][::std::mem::align_of::<viewParms_t>() - 4usize];
    ["Offset of field: viewParms_t::or"][::std::mem::offset_of!(viewParms_t, or) - 0usize];
    ["Offset of field: viewParms_t::world"][::std::mem::offset_of!(viewParms_t, world) - 124usize];
    ["Offset of field: viewParms_t::pvsOrigin"]
        [::std::mem::offset_of!(viewParms_t, pvsOrigin) - 248usize];
    ["Offset of field: viewParms_t::isPortal"]
        [::std::mem::offset_of!(viewParms_t, isPortal) - 260usize];
    ["Offset of field: viewParms_t::isMirror"]
        [::std::mem::offset_of!(viewParms_t, isMirror) - 264usize];
    ["Offset of field: viewParms_t::frameSceneNum"]
        [::std::mem::offset_of!(viewParms_t, frameSceneNum) - 268usize];
    ["Offset of field: viewParms_t::frameCount"]
        [::std::mem::offset_of!(viewParms_t, frameCount) - 272usize];
    ["Offset of field: viewParms_t::portalPlane"]
        [::std::mem::offset_of!(viewParms_t, portalPlane) - 276usize];
    ["Offset of field: viewParms_t::viewportX"]
        [::std::mem::offset_of!(viewParms_t, viewportX) - 296usize];
    ["Offset of field: viewParms_t::viewportY"]
        [::std::mem::offset_of!(viewParms_t, viewportY) - 300usize];
    ["Offset of field: viewParms_t::viewportWidth"]
        [::std::mem::offset_of!(viewParms_t, viewportWidth) - 304usize];
    ["Offset of field: viewParms_t::viewportHeight"]
        [::std::mem::offset_of!(viewParms_t, viewportHeight) - 308usize];
    ["Offset of field: viewParms_t::fovX"][::std::mem::offset_of!(viewParms_t, fovX) - 312usize];
    ["Offset of field: viewParms_t::fovY"][::std::mem::offset_of!(viewParms_t, fovY) - 316usize];
    ["Offset of field: viewParms_t::projectionMatrix"]
        [::std::mem::offset_of!(viewParms_t, projectionMatrix) - 320usize];
    ["Offset of field: viewParms_t::frustum"]
        [::std::mem::offset_of!(viewParms_t, frustum) - 384usize];
    ["Offset of field: viewParms_t::visBounds"]
        [::std::mem::offset_of!(viewParms_t, visBounds) - 464usize];
    ["Offset of field: viewParms_t::zFar"][::std::mem::offset_of!(viewParms_t, zFar) - 488usize];
};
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
pub const SF_MD4: surfaceType_t = 7;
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
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of drawSurf_s"][::std::mem::size_of::<drawSurf_s>() - 16usize];
    ["Alignment of drawSurf_s"][::std::mem::align_of::<drawSurf_s>() - 8usize];
    ["Offset of field: drawSurf_s::sort"][::std::mem::offset_of!(drawSurf_s, sort) - 0usize];
    ["Offset of field: drawSurf_s::surface"][::std::mem::offset_of!(drawSurf_s, surface) - 8usize];
};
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
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of srfPoly_s"][::std::mem::size_of::<srfPoly_s>() - 24usize];
    ["Alignment of srfPoly_s"][::std::mem::align_of::<srfPoly_s>() - 8usize];
    ["Offset of field: srfPoly_s::surfaceType"]
        [::std::mem::offset_of!(srfPoly_s, surfaceType) - 0usize];
    ["Offset of field: srfPoly_s::hShader"][::std::mem::offset_of!(srfPoly_s, hShader) - 4usize];
    ["Offset of field: srfPoly_s::fogIndex"][::std::mem::offset_of!(srfPoly_s, fogIndex) - 8usize];
    ["Offset of field: srfPoly_s::numVerts"][::std::mem::offset_of!(srfPoly_s, numVerts) - 12usize];
    ["Offset of field: srfPoly_s::verts"][::std::mem::offset_of!(srfPoly_s, verts) - 16usize];
};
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
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of srfFlare_s"][::std::mem::size_of::<srfFlare_s>() - 40usize];
    ["Alignment of srfFlare_s"][::std::mem::align_of::<srfFlare_s>() - 4usize];
    ["Offset of field: srfFlare_s::surfaceType"]
        [::std::mem::offset_of!(srfFlare_s, surfaceType) - 0usize];
    ["Offset of field: srfFlare_s::origin"][::std::mem::offset_of!(srfFlare_s, origin) - 4usize];
    ["Offset of field: srfFlare_s::normal"][::std::mem::offset_of!(srfFlare_s, normal) - 16usize];
    ["Offset of field: srfFlare_s::color"][::std::mem::offset_of!(srfFlare_s, color) - 28usize];
};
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
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of srfGridMesh_s"][::std::mem::size_of::<srfGridMesh_s>() - 152usize];
    ["Alignment of srfGridMesh_s"][::std::mem::align_of::<srfGridMesh_s>() - 8usize];
    ["Offset of field: srfGridMesh_s::surfaceType"]
        [::std::mem::offset_of!(srfGridMesh_s, surfaceType) - 0usize];
    ["Offset of field: srfGridMesh_s::dlightBits"]
        [::std::mem::offset_of!(srfGridMesh_s, dlightBits) - 4usize];
    ["Offset of field: srfGridMesh_s::meshBounds"]
        [::std::mem::offset_of!(srfGridMesh_s, meshBounds) - 12usize];
    ["Offset of field: srfGridMesh_s::localOrigin"]
        [::std::mem::offset_of!(srfGridMesh_s, localOrigin) - 36usize];
    ["Offset of field: srfGridMesh_s::meshRadius"]
        [::std::mem::offset_of!(srfGridMesh_s, meshRadius) - 48usize];
    ["Offset of field: srfGridMesh_s::lodOrigin"]
        [::std::mem::offset_of!(srfGridMesh_s, lodOrigin) - 52usize];
    ["Offset of field: srfGridMesh_s::lodRadius"]
        [::std::mem::offset_of!(srfGridMesh_s, lodRadius) - 64usize];
    ["Offset of field: srfGridMesh_s::lodFixed"]
        [::std::mem::offset_of!(srfGridMesh_s, lodFixed) - 68usize];
    ["Offset of field: srfGridMesh_s::lodStitched"]
        [::std::mem::offset_of!(srfGridMesh_s, lodStitched) - 72usize];
    ["Offset of field: srfGridMesh_s::width"]
        [::std::mem::offset_of!(srfGridMesh_s, width) - 76usize];
    ["Offset of field: srfGridMesh_s::height"]
        [::std::mem::offset_of!(srfGridMesh_s, height) - 80usize];
    ["Offset of field: srfGridMesh_s::widthLodError"]
        [::std::mem::offset_of!(srfGridMesh_s, widthLodError) - 88usize];
    ["Offset of field: srfGridMesh_s::heightLodError"]
        [::std::mem::offset_of!(srfGridMesh_s, heightLodError) - 96usize];
    ["Offset of field: srfGridMesh_s::verts"]
        [::std::mem::offset_of!(srfGridMesh_s, verts) - 104usize];
};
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
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of srfSurfaceFace_t"][::std::mem::size_of::<srfSurfaceFace_t>() - 76usize];
    ["Alignment of srfSurfaceFace_t"][::std::mem::align_of::<srfSurfaceFace_t>() - 4usize];
    ["Offset of field: srfSurfaceFace_t::surfaceType"]
        [::std::mem::offset_of!(srfSurfaceFace_t, surfaceType) - 0usize];
    ["Offset of field: srfSurfaceFace_t::plane"]
        [::std::mem::offset_of!(srfSurfaceFace_t, plane) - 4usize];
    ["Offset of field: srfSurfaceFace_t::dlightBits"]
        [::std::mem::offset_of!(srfSurfaceFace_t, dlightBits) - 24usize];
    ["Offset of field: srfSurfaceFace_t::numPoints"]
        [::std::mem::offset_of!(srfSurfaceFace_t, numPoints) - 32usize];
    ["Offset of field: srfSurfaceFace_t::numIndices"]
        [::std::mem::offset_of!(srfSurfaceFace_t, numIndices) - 36usize];
    ["Offset of field: srfSurfaceFace_t::ofsIndices"]
        [::std::mem::offset_of!(srfSurfaceFace_t, ofsIndices) - 40usize];
    ["Offset of field: srfSurfaceFace_t::points"]
        [::std::mem::offset_of!(srfSurfaceFace_t, points) - 44usize];
};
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
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of srfTriangles_t"][::std::mem::size_of::<srfTriangles_t>() - 80usize];
    ["Alignment of srfTriangles_t"][::std::mem::align_of::<srfTriangles_t>() - 8usize];
    ["Offset of field: srfTriangles_t::surfaceType"]
        [::std::mem::offset_of!(srfTriangles_t, surfaceType) - 0usize];
    ["Offset of field: srfTriangles_t::dlightBits"]
        [::std::mem::offset_of!(srfTriangles_t, dlightBits) - 4usize];
    ["Offset of field: srfTriangles_t::bounds"]
        [::std::mem::offset_of!(srfTriangles_t, bounds) - 12usize];
    ["Offset of field: srfTriangles_t::localOrigin"]
        [::std::mem::offset_of!(srfTriangles_t, localOrigin) - 36usize];
    ["Offset of field: srfTriangles_t::radius"]
        [::std::mem::offset_of!(srfTriangles_t, radius) - 48usize];
    ["Offset of field: srfTriangles_t::numIndexes"]
        [::std::mem::offset_of!(srfTriangles_t, numIndexes) - 52usize];
    ["Offset of field: srfTriangles_t::indexes"]
        [::std::mem::offset_of!(srfTriangles_t, indexes) - 56usize];
    ["Offset of field: srfTriangles_t::numVerts"]
        [::std::mem::offset_of!(srfTriangles_t, numVerts) - 64usize];
    ["Offset of field: srfTriangles_t::verts"]
        [::std::mem::offset_of!(srfTriangles_t, verts) - 72usize];
};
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
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of msurface_s"][::std::mem::size_of::<msurface_s>() - 32usize];
    ["Alignment of msurface_s"][::std::mem::align_of::<msurface_s>() - 8usize];
    ["Offset of field: msurface_s::viewCount"]
        [::std::mem::offset_of!(msurface_s, viewCount) - 0usize];
    ["Offset of field: msurface_s::shader"][::std::mem::offset_of!(msurface_s, shader) - 8usize];
    ["Offset of field: msurface_s::fogIndex"]
        [::std::mem::offset_of!(msurface_s, fogIndex) - 16usize];
    ["Offset of field: msurface_s::data"][::std::mem::offset_of!(msurface_s, data) - 24usize];
};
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
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of mnode_s"][::std::mem::size_of::<mnode_s>() - 88usize];
    ["Alignment of mnode_s"][::std::mem::align_of::<mnode_s>() - 8usize];
    ["Offset of field: mnode_s::contents"][::std::mem::offset_of!(mnode_s, contents) - 0usize];
    ["Offset of field: mnode_s::visframe"][::std::mem::offset_of!(mnode_s, visframe) - 4usize];
    ["Offset of field: mnode_s::mins"][::std::mem::offset_of!(mnode_s, mins) - 8usize];
    ["Offset of field: mnode_s::maxs"][::std::mem::offset_of!(mnode_s, maxs) - 20usize];
    ["Offset of field: mnode_s::parent"][::std::mem::offset_of!(mnode_s, parent) - 32usize];
    ["Offset of field: mnode_s::plane"][::std::mem::offset_of!(mnode_s, plane) - 40usize];
    ["Offset of field: mnode_s::children"][::std::mem::offset_of!(mnode_s, children) - 48usize];
    ["Offset of field: mnode_s::cluster"][::std::mem::offset_of!(mnode_s, cluster) - 64usize];
    ["Offset of field: mnode_s::area"][::std::mem::offset_of!(mnode_s, area) - 68usize];
    ["Offset of field: mnode_s::firstmarksurface"]
        [::std::mem::offset_of!(mnode_s, firstmarksurface) - 72usize];
    ["Offset of field: mnode_s::nummarksurfaces"]
        [::std::mem::offset_of!(mnode_s, nummarksurfaces) - 80usize];
};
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
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of bmodel_t"][::std::mem::size_of::<bmodel_t>() - 40usize];
    ["Alignment of bmodel_t"][::std::mem::align_of::<bmodel_t>() - 8usize];
    ["Offset of field: bmodel_t::bounds"][::std::mem::offset_of!(bmodel_t, bounds) - 0usize];
    ["Offset of field: bmodel_t::firstSurface"]
        [::std::mem::offset_of!(bmodel_t, firstSurface) - 24usize];
    ["Offset of field: bmodel_t::numSurfaces"]
        [::std::mem::offset_of!(bmodel_t, numSurfaces) - 32usize];
};
impl Default for bmodel_t {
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
pub struct world_t {
    pub name: [::std::ffi::c_char; 64usize],
    pub baseName: [::std::ffi::c_char; 64usize],
    pub dataSize: ::std::ffi::c_int,
    pub numShaders: ::std::ffi::c_int,
    pub shaders: *mut dshader_t,
    pub bmodels: *mut bmodel_t,
    pub numplanes: ::std::ffi::c_int,
    pub planes: *mut cplane_t,
    pub numnodes: ::std::ffi::c_int,
    pub numDecisionNodes: ::std::ffi::c_int,
    pub nodes: *mut mnode_t,
    pub numsurfaces: ::std::ffi::c_int,
    pub surfaces: *mut msurface_t,
    pub nummarksurfaces: ::std::ffi::c_int,
    pub marksurfaces: *mut *mut msurface_t,
    pub numfogs: ::std::ffi::c_int,
    pub fogs: *mut fog_t,
    pub lightGridOrigin: vec3_t,
    pub lightGridSize: vec3_t,
    pub lightGridInverseSize: vec3_t,
    pub lightGridBounds: [::std::ffi::c_int; 3usize],
    pub lightGridData: *mut byte,
    pub numClusters: ::std::ffi::c_int,
    pub clusterBytes: ::std::ffi::c_int,
    pub vis: *const byte,
    pub novis: *mut byte,
    pub entityString: *mut ::std::ffi::c_char,
    pub entityParsePoint: *mut ::std::ffi::c_char,
}
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of world_t"][::std::mem::size_of::<world_t>() - 328usize];
    ["Alignment of world_t"][::std::mem::align_of::<world_t>() - 8usize];
    ["Offset of field: world_t::name"][::std::mem::offset_of!(world_t, name) - 0usize];
    ["Offset of field: world_t::baseName"][::std::mem::offset_of!(world_t, baseName) - 64usize];
    ["Offset of field: world_t::dataSize"][::std::mem::offset_of!(world_t, dataSize) - 128usize];
    ["Offset of field: world_t::numShaders"]
        [::std::mem::offset_of!(world_t, numShaders) - 132usize];
    ["Offset of field: world_t::shaders"][::std::mem::offset_of!(world_t, shaders) - 136usize];
    ["Offset of field: world_t::bmodels"][::std::mem::offset_of!(world_t, bmodels) - 144usize];
    ["Offset of field: world_t::numplanes"][::std::mem::offset_of!(world_t, numplanes) - 152usize];
    ["Offset of field: world_t::planes"][::std::mem::offset_of!(world_t, planes) - 160usize];
    ["Offset of field: world_t::numnodes"][::std::mem::offset_of!(world_t, numnodes) - 168usize];
    ["Offset of field: world_t::numDecisionNodes"]
        [::std::mem::offset_of!(world_t, numDecisionNodes) - 172usize];
    ["Offset of field: world_t::nodes"][::std::mem::offset_of!(world_t, nodes) - 176usize];
    ["Offset of field: world_t::numsurfaces"]
        [::std::mem::offset_of!(world_t, numsurfaces) - 184usize];
    ["Offset of field: world_t::surfaces"][::std::mem::offset_of!(world_t, surfaces) - 192usize];
    ["Offset of field: world_t::nummarksurfaces"]
        [::std::mem::offset_of!(world_t, nummarksurfaces) - 200usize];
    ["Offset of field: world_t::marksurfaces"]
        [::std::mem::offset_of!(world_t, marksurfaces) - 208usize];
    ["Offset of field: world_t::numfogs"][::std::mem::offset_of!(world_t, numfogs) - 216usize];
    ["Offset of field: world_t::fogs"][::std::mem::offset_of!(world_t, fogs) - 224usize];
    ["Offset of field: world_t::lightGridOrigin"]
        [::std::mem::offset_of!(world_t, lightGridOrigin) - 232usize];
    ["Offset of field: world_t::lightGridSize"]
        [::std::mem::offset_of!(world_t, lightGridSize) - 244usize];
    ["Offset of field: world_t::lightGridInverseSize"]
        [::std::mem::offset_of!(world_t, lightGridInverseSize) - 256usize];
    ["Offset of field: world_t::lightGridBounds"]
        [::std::mem::offset_of!(world_t, lightGridBounds) - 268usize];
    ["Offset of field: world_t::lightGridData"]
        [::std::mem::offset_of!(world_t, lightGridData) - 280usize];
    ["Offset of field: world_t::numClusters"]
        [::std::mem::offset_of!(world_t, numClusters) - 288usize];
    ["Offset of field: world_t::clusterBytes"]
        [::std::mem::offset_of!(world_t, clusterBytes) - 292usize];
    ["Offset of field: world_t::vis"][::std::mem::offset_of!(world_t, vis) - 296usize];
    ["Offset of field: world_t::novis"][::std::mem::offset_of!(world_t, novis) - 304usize];
    ["Offset of field: world_t::entityString"]
        [::std::mem::offset_of!(world_t, entityString) - 312usize];
    ["Offset of field: world_t::entityParsePoint"]
        [::std::mem::offset_of!(world_t, entityParsePoint) - 320usize];
};
impl Default for world_t {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub const MOD_BAD: modtype_t = 0;
pub const MOD_BRUSH: modtype_t = 1;
pub const MOD_MESH: modtype_t = 2;
pub const MOD_MD4: modtype_t = 3;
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
    pub md4: *mut md4Header_t,
    pub numLods: ::std::ffi::c_int,
}
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of model_s"][::std::mem::size_of::<model_s>() - 128usize];
    ["Alignment of model_s"][::std::mem::align_of::<model_s>() - 8usize];
    ["Offset of field: model_s::name"][::std::mem::offset_of!(model_s, name) - 0usize];
    ["Offset of field: model_s::type_"][::std::mem::offset_of!(model_s, type_) - 64usize];
    ["Offset of field: model_s::index"][::std::mem::offset_of!(model_s, index) - 68usize];
    ["Offset of field: model_s::dataSize"][::std::mem::offset_of!(model_s, dataSize) - 72usize];
    ["Offset of field: model_s::bmodel"][::std::mem::offset_of!(model_s, bmodel) - 80usize];
    ["Offset of field: model_s::md3"][::std::mem::offset_of!(model_s, md3) - 88usize];
    ["Offset of field: model_s::md4"][::std::mem::offset_of!(model_s, md4) - 112usize];
    ["Offset of field: model_s::numLods"][::std::mem::offset_of!(model_s, numLods) - 120usize];
};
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
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of frontEndCounters_t"][::std::mem::size_of::<frontEndCounters_t>() - 60usize];
    ["Alignment of frontEndCounters_t"][::std::mem::align_of::<frontEndCounters_t>() - 4usize];
    ["Offset of field: frontEndCounters_t::c_sphere_cull_patch_in"]
        [::std::mem::offset_of!(frontEndCounters_t, c_sphere_cull_patch_in) - 0usize];
    ["Offset of field: frontEndCounters_t::c_sphere_cull_patch_clip"]
        [::std::mem::offset_of!(frontEndCounters_t, c_sphere_cull_patch_clip) - 4usize];
    ["Offset of field: frontEndCounters_t::c_sphere_cull_patch_out"]
        [::std::mem::offset_of!(frontEndCounters_t, c_sphere_cull_patch_out) - 8usize];
    ["Offset of field: frontEndCounters_t::c_box_cull_patch_in"]
        [::std::mem::offset_of!(frontEndCounters_t, c_box_cull_patch_in) - 12usize];
    ["Offset of field: frontEndCounters_t::c_box_cull_patch_clip"]
        [::std::mem::offset_of!(frontEndCounters_t, c_box_cull_patch_clip) - 16usize];
    ["Offset of field: frontEndCounters_t::c_box_cull_patch_out"]
        [::std::mem::offset_of!(frontEndCounters_t, c_box_cull_patch_out) - 20usize];
    ["Offset of field: frontEndCounters_t::c_sphere_cull_md3_in"]
        [::std::mem::offset_of!(frontEndCounters_t, c_sphere_cull_md3_in) - 24usize];
    ["Offset of field: frontEndCounters_t::c_sphere_cull_md3_clip"]
        [::std::mem::offset_of!(frontEndCounters_t, c_sphere_cull_md3_clip) - 28usize];
    ["Offset of field: frontEndCounters_t::c_sphere_cull_md3_out"]
        [::std::mem::offset_of!(frontEndCounters_t, c_sphere_cull_md3_out) - 32usize];
    ["Offset of field: frontEndCounters_t::c_box_cull_md3_in"]
        [::std::mem::offset_of!(frontEndCounters_t, c_box_cull_md3_in) - 36usize];
    ["Offset of field: frontEndCounters_t::c_box_cull_md3_clip"]
        [::std::mem::offset_of!(frontEndCounters_t, c_box_cull_md3_clip) - 40usize];
    ["Offset of field: frontEndCounters_t::c_box_cull_md3_out"]
        [::std::mem::offset_of!(frontEndCounters_t, c_box_cull_md3_out) - 44usize];
    ["Offset of field: frontEndCounters_t::c_leafs"]
        [::std::mem::offset_of!(frontEndCounters_t, c_leafs) - 48usize];
    ["Offset of field: frontEndCounters_t::c_dlightSurfaces"]
        [::std::mem::offset_of!(frontEndCounters_t, c_dlightSurfaces) - 52usize];
    ["Offset of field: frontEndCounters_t::c_dlightSurfacesCulled"]
        [::std::mem::offset_of!(frontEndCounters_t, c_dlightSurfacesCulled) - 56usize];
};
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
    pub c_flareAdds: ::std::ffi::c_int,
    pub c_flareTests: ::std::ffi::c_int,
    pub c_flareRenders: ::std::ffi::c_int,
    pub msec: ::std::ffi::c_int,
}
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of backEndCounters_t"][::std::mem::size_of::<backEndCounters_t>() - 48usize];
    ["Alignment of backEndCounters_t"][::std::mem::align_of::<backEndCounters_t>() - 4usize];
    ["Offset of field: backEndCounters_t::c_surfaces"]
        [::std::mem::offset_of!(backEndCounters_t, c_surfaces) - 0usize];
    ["Offset of field: backEndCounters_t::c_shaders"]
        [::std::mem::offset_of!(backEndCounters_t, c_shaders) - 4usize];
    ["Offset of field: backEndCounters_t::c_vertexes"]
        [::std::mem::offset_of!(backEndCounters_t, c_vertexes) - 8usize];
    ["Offset of field: backEndCounters_t::c_indexes"]
        [::std::mem::offset_of!(backEndCounters_t, c_indexes) - 12usize];
    ["Offset of field: backEndCounters_t::c_totalIndexes"]
        [::std::mem::offset_of!(backEndCounters_t, c_totalIndexes) - 16usize];
    ["Offset of field: backEndCounters_t::c_overDraw"]
        [::std::mem::offset_of!(backEndCounters_t, c_overDraw) - 20usize];
    ["Offset of field: backEndCounters_t::c_dlightVertexes"]
        [::std::mem::offset_of!(backEndCounters_t, c_dlightVertexes) - 24usize];
    ["Offset of field: backEndCounters_t::c_dlightIndexes"]
        [::std::mem::offset_of!(backEndCounters_t, c_dlightIndexes) - 28usize];
    ["Offset of field: backEndCounters_t::c_flareAdds"]
        [::std::mem::offset_of!(backEndCounters_t, c_flareAdds) - 32usize];
    ["Offset of field: backEndCounters_t::c_flareTests"]
        [::std::mem::offset_of!(backEndCounters_t, c_flareTests) - 36usize];
    ["Offset of field: backEndCounters_t::c_flareRenders"]
        [::std::mem::offset_of!(backEndCounters_t, c_flareRenders) - 40usize];
    ["Offset of field: backEndCounters_t::msec"]
        [::std::mem::offset_of!(backEndCounters_t, msec) - 44usize];
};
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
    pub skyRenderedThisView: qboolean,
    pub projection2D: qboolean,
    pub color2D: [byte; 4usize],
    pub vertexes2D: qboolean,
    pub entity2D: trRefEntity_t,
}
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of backEndState_t"][::std::mem::size_of::<backEndState_t>() - 1336usize];
    ["Alignment of backEndState_t"][::std::mem::align_of::<backEndState_t>() - 8usize];
    ["Offset of field: backEndState_t::smpFrame"]
        [::std::mem::offset_of!(backEndState_t, smpFrame) - 0usize];
    ["Offset of field: backEndState_t::refdef"]
        [::std::mem::offset_of!(backEndState_t, refdef) - 8usize];
    ["Offset of field: backEndState_t::viewParms"]
        [::std::mem::offset_of!(backEndState_t, viewParms) - 448usize];
    ["Offset of field: backEndState_t::or"][::std::mem::offset_of!(backEndState_t, or) - 940usize];
    ["Offset of field: backEndState_t::pc"][::std::mem::offset_of!(backEndState_t, pc) - 1064usize];
    ["Offset of field: backEndState_t::isHyperspace"]
        [::std::mem::offset_of!(backEndState_t, isHyperspace) - 1112usize];
    ["Offset of field: backEndState_t::currentEntity"]
        [::std::mem::offset_of!(backEndState_t, currentEntity) - 1120usize];
    ["Offset of field: backEndState_t::skyRenderedThisView"]
        [::std::mem::offset_of!(backEndState_t, skyRenderedThisView) - 1128usize];
    ["Offset of field: backEndState_t::projection2D"]
        [::std::mem::offset_of!(backEndState_t, projection2D) - 1132usize];
    ["Offset of field: backEndState_t::color2D"]
        [::std::mem::offset_of!(backEndState_t, color2D) - 1136usize];
    ["Offset of field: backEndState_t::vertexes2D"]
        [::std::mem::offset_of!(backEndState_t, vertexes2D) - 1140usize];
    ["Offset of field: backEndState_t::entity2D"]
        [::std::mem::offset_of!(backEndState_t, entity2D) - 1144usize];
};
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
    pub flareImage: *mut image_t,
    pub whiteImage: *mut image_t,
    pub identityLightImage: *mut image_t,
    pub defaultShader: *mut shader_t,
    pub shadowShader: *mut shader_t,
    pub projectionShadowShader: *mut shader_t,
    pub flareShader: *mut shader_t,
    pub sunShader: *mut shader_t,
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
    pub sunLight: vec3_t,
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
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of trGlobals_t"][::std::mem::size_of::<trGlobals_t>() - 320272usize];
    ["Alignment of trGlobals_t"][::std::mem::align_of::<trGlobals_t>() - 8usize];
    ["Offset of field: trGlobals_t::registered"]
        [::std::mem::offset_of!(trGlobals_t, registered) - 0usize];
    ["Offset of field: trGlobals_t::visCount"]
        [::std::mem::offset_of!(trGlobals_t, visCount) - 4usize];
    ["Offset of field: trGlobals_t::frameCount"]
        [::std::mem::offset_of!(trGlobals_t, frameCount) - 8usize];
    ["Offset of field: trGlobals_t::sceneCount"]
        [::std::mem::offset_of!(trGlobals_t, sceneCount) - 12usize];
    ["Offset of field: trGlobals_t::viewCount"]
        [::std::mem::offset_of!(trGlobals_t, viewCount) - 16usize];
    ["Offset of field: trGlobals_t::smpFrame"]
        [::std::mem::offset_of!(trGlobals_t, smpFrame) - 20usize];
    ["Offset of field: trGlobals_t::frameSceneNum"]
        [::std::mem::offset_of!(trGlobals_t, frameSceneNum) - 24usize];
    ["Offset of field: trGlobals_t::worldMapLoaded"]
        [::std::mem::offset_of!(trGlobals_t, worldMapLoaded) - 28usize];
    ["Offset of field: trGlobals_t::world"][::std::mem::offset_of!(trGlobals_t, world) - 32usize];
    ["Offset of field: trGlobals_t::externalVisData"]
        [::std::mem::offset_of!(trGlobals_t, externalVisData) - 40usize];
    ["Offset of field: trGlobals_t::defaultImage"]
        [::std::mem::offset_of!(trGlobals_t, defaultImage) - 48usize];
    ["Offset of field: trGlobals_t::scratchImage"]
        [::std::mem::offset_of!(trGlobals_t, scratchImage) - 56usize];
    ["Offset of field: trGlobals_t::fogImage"]
        [::std::mem::offset_of!(trGlobals_t, fogImage) - 312usize];
    ["Offset of field: trGlobals_t::dlightImage"]
        [::std::mem::offset_of!(trGlobals_t, dlightImage) - 320usize];
    ["Offset of field: trGlobals_t::flareImage"]
        [::std::mem::offset_of!(trGlobals_t, flareImage) - 328usize];
    ["Offset of field: trGlobals_t::whiteImage"]
        [::std::mem::offset_of!(trGlobals_t, whiteImage) - 336usize];
    ["Offset of field: trGlobals_t::identityLightImage"]
        [::std::mem::offset_of!(trGlobals_t, identityLightImage) - 344usize];
    ["Offset of field: trGlobals_t::defaultShader"]
        [::std::mem::offset_of!(trGlobals_t, defaultShader) - 352usize];
    ["Offset of field: trGlobals_t::shadowShader"]
        [::std::mem::offset_of!(trGlobals_t, shadowShader) - 360usize];
    ["Offset of field: trGlobals_t::projectionShadowShader"]
        [::std::mem::offset_of!(trGlobals_t, projectionShadowShader) - 368usize];
    ["Offset of field: trGlobals_t::flareShader"]
        [::std::mem::offset_of!(trGlobals_t, flareShader) - 376usize];
    ["Offset of field: trGlobals_t::sunShader"]
        [::std::mem::offset_of!(trGlobals_t, sunShader) - 384usize];
    ["Offset of field: trGlobals_t::numLightmaps"]
        [::std::mem::offset_of!(trGlobals_t, numLightmaps) - 392usize];
    ["Offset of field: trGlobals_t::lightmaps"]
        [::std::mem::offset_of!(trGlobals_t, lightmaps) - 400usize];
    ["Offset of field: trGlobals_t::currentEntity"]
        [::std::mem::offset_of!(trGlobals_t, currentEntity) - 2448usize];
    ["Offset of field: trGlobals_t::worldEntity"]
        [::std::mem::offset_of!(trGlobals_t, worldEntity) - 2456usize];
    ["Offset of field: trGlobals_t::currentEntityNum"]
        [::std::mem::offset_of!(trGlobals_t, currentEntityNum) - 2648usize];
    ["Offset of field: trGlobals_t::shiftedEntityNum"]
        [::std::mem::offset_of!(trGlobals_t, shiftedEntityNum) - 2652usize];
    ["Offset of field: trGlobals_t::currentModel"]
        [::std::mem::offset_of!(trGlobals_t, currentModel) - 2656usize];
    ["Offset of field: trGlobals_t::viewParms"]
        [::std::mem::offset_of!(trGlobals_t, viewParms) - 2664usize];
    ["Offset of field: trGlobals_t::identityLight"]
        [::std::mem::offset_of!(trGlobals_t, identityLight) - 3156usize];
    ["Offset of field: trGlobals_t::identityLightByte"]
        [::std::mem::offset_of!(trGlobals_t, identityLightByte) - 3160usize];
    ["Offset of field: trGlobals_t::overbrightBits"]
        [::std::mem::offset_of!(trGlobals_t, overbrightBits) - 3164usize];
    ["Offset of field: trGlobals_t::or"][::std::mem::offset_of!(trGlobals_t, or) - 3168usize];
    ["Offset of field: trGlobals_t::refdef"]
        [::std::mem::offset_of!(trGlobals_t, refdef) - 3296usize];
    ["Offset of field: trGlobals_t::viewCluster"]
        [::std::mem::offset_of!(trGlobals_t, viewCluster) - 3736usize];
    ["Offset of field: trGlobals_t::sunLight"]
        [::std::mem::offset_of!(trGlobals_t, sunLight) - 3740usize];
    ["Offset of field: trGlobals_t::sunDirection"]
        [::std::mem::offset_of!(trGlobals_t, sunDirection) - 3752usize];
    ["Offset of field: trGlobals_t::pc"][::std::mem::offset_of!(trGlobals_t, pc) - 3764usize];
    ["Offset of field: trGlobals_t::frontEndMsec"]
        [::std::mem::offset_of!(trGlobals_t, frontEndMsec) - 3824usize];
    ["Offset of field: trGlobals_t::models"]
        [::std::mem::offset_of!(trGlobals_t, models) - 3832usize];
    ["Offset of field: trGlobals_t::numModels"]
        [::std::mem::offset_of!(trGlobals_t, numModels) - 12024usize];
    ["Offset of field: trGlobals_t::numImages"]
        [::std::mem::offset_of!(trGlobals_t, numImages) - 12028usize];
    ["Offset of field: trGlobals_t::images"]
        [::std::mem::offset_of!(trGlobals_t, images) - 12032usize];
    ["Offset of field: trGlobals_t::numShaders"]
        [::std::mem::offset_of!(trGlobals_t, numShaders) - 28416usize];
    ["Offset of field: trGlobals_t::shaders"]
        [::std::mem::offset_of!(trGlobals_t, shaders) - 28424usize];
    ["Offset of field: trGlobals_t::sortedShaders"]
        [::std::mem::offset_of!(trGlobals_t, sortedShaders) - 159496usize];
    ["Offset of field: trGlobals_t::numSkins"]
        [::std::mem::offset_of!(trGlobals_t, numSkins) - 290568usize];
    ["Offset of field: trGlobals_t::skins"]
        [::std::mem::offset_of!(trGlobals_t, skins) - 290576usize];
    ["Offset of field: trGlobals_t::sinTable"]
        [::std::mem::offset_of!(trGlobals_t, sinTable) - 298768usize];
    ["Offset of field: trGlobals_t::squareTable"]
        [::std::mem::offset_of!(trGlobals_t, squareTable) - 302864usize];
    ["Offset of field: trGlobals_t::triangleTable"]
        [::std::mem::offset_of!(trGlobals_t, triangleTable) - 306960usize];
    ["Offset of field: trGlobals_t::sawToothTable"]
        [::std::mem::offset_of!(trGlobals_t, sawToothTable) - 311056usize];
    ["Offset of field: trGlobals_t::inverseSawToothTable"]
        [::std::mem::offset_of!(trGlobals_t, inverseSawToothTable) - 315152usize];
    ["Offset of field: trGlobals_t::fogTable"]
        [::std::mem::offset_of!(trGlobals_t, fogTable) - 319248usize];
};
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
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of stageVars"][::std::mem::size_of::<stageVars>() - 20000usize];
    ["Alignment of stageVars"][::std::mem::align_of::<stageVars>() - 4usize];
    ["Offset of field: stageVars::colors"][::std::mem::offset_of!(stageVars, colors) - 0usize];
    ["Offset of field: stageVars::texcoords"]
        [::std::mem::offset_of!(stageVars, texcoords) - 4000usize];
};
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
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of shaderCommands_s"][::std::mem::size_of::<shaderCommands_s>() - 104048usize];
    ["Alignment of shaderCommands_s"][::std::mem::align_of::<shaderCommands_s>() - 16usize];
    ["Offset of field: shaderCommands_s::indexes"]
        [::std::mem::offset_of!(shaderCommands_s, indexes) - 0usize];
    ["Offset of field: shaderCommands_s::xyz"]
        [::std::mem::offset_of!(shaderCommands_s, xyz) - 24000usize];
    ["Offset of field: shaderCommands_s::normal"]
        [::std::mem::offset_of!(shaderCommands_s, normal) - 40000usize];
    ["Offset of field: shaderCommands_s::texCoords"]
        [::std::mem::offset_of!(shaderCommands_s, texCoords) - 56000usize];
    ["Offset of field: shaderCommands_s::vertexColors"]
        [::std::mem::offset_of!(shaderCommands_s, vertexColors) - 72000usize];
    ["Offset of field: shaderCommands_s::vertexDlightBits"]
        [::std::mem::offset_of!(shaderCommands_s, vertexDlightBits) - 76000usize];
    ["Offset of field: shaderCommands_s::svars"]
        [::std::mem::offset_of!(shaderCommands_s, svars) - 80000usize];
    ["Offset of field: shaderCommands_s::constantColor255"]
        [::std::mem::offset_of!(shaderCommands_s, constantColor255) - 100000usize];
    ["Offset of field: shaderCommands_s::shader"]
        [::std::mem::offset_of!(shaderCommands_s, shader) - 104000usize];
    ["Offset of field: shaderCommands_s::shaderTime"]
        [::std::mem::offset_of!(shaderCommands_s, shaderTime) - 104008usize];
    ["Offset of field: shaderCommands_s::fogNum"]
        [::std::mem::offset_of!(shaderCommands_s, fogNum) - 104012usize];
    ["Offset of field: shaderCommands_s::dlightBits"]
        [::std::mem::offset_of!(shaderCommands_s, dlightBits) - 104016usize];
    ["Offset of field: shaderCommands_s::numIndexes"]
        [::std::mem::offset_of!(shaderCommands_s, numIndexes) - 104020usize];
    ["Offset of field: shaderCommands_s::numVertexes"]
        [::std::mem::offset_of!(shaderCommands_s, numVertexes) - 104024usize];
    ["Offset of field: shaderCommands_s::numPasses"]
        [::std::mem::offset_of!(shaderCommands_s, numPasses) - 104028usize];
    ["Offset of field: shaderCommands_s::currentStageIteratorFunc"]
        [::std::mem::offset_of!(shaderCommands_s, currentStageIteratorFunc) - 104032usize];
    ["Offset of field: shaderCommands_s::xstages"]
        [::std::mem::offset_of!(shaderCommands_s, xstages) - 104040usize];
};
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
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of renderCommandList_t"][::std::mem::size_of::<renderCommandList_t>() - 262148usize];
    ["Alignment of renderCommandList_t"][::std::mem::align_of::<renderCommandList_t>() - 4usize];
    ["Offset of field: renderCommandList_t::cmds"]
        [::std::mem::offset_of!(renderCommandList_t, cmds) - 0usize];
    ["Offset of field: renderCommandList_t::used"]
        [::std::mem::offset_of!(renderCommandList_t, used) - 262144usize];
};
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
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of setColorCommand_t"][::std::mem::size_of::<setColorCommand_t>() - 20usize];
    ["Alignment of setColorCommand_t"][::std::mem::align_of::<setColorCommand_t>() - 4usize];
    ["Offset of field: setColorCommand_t::commandId"]
        [::std::mem::offset_of!(setColorCommand_t, commandId) - 0usize];
    ["Offset of field: setColorCommand_t::color"]
        [::std::mem::offset_of!(setColorCommand_t, color) - 4usize];
};
#[repr(C)]
#[derive(Default, Copy, Clone)]
pub struct drawBufferCommand_t {
    pub commandId: ::std::ffi::c_int,
    pub buffer: ::std::ffi::c_int,
}
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of drawBufferCommand_t"][::std::mem::size_of::<drawBufferCommand_t>() - 8usize];
    ["Alignment of drawBufferCommand_t"][::std::mem::align_of::<drawBufferCommand_t>() - 4usize];
    ["Offset of field: drawBufferCommand_t::commandId"]
        [::std::mem::offset_of!(drawBufferCommand_t, commandId) - 0usize];
    ["Offset of field: drawBufferCommand_t::buffer"]
        [::std::mem::offset_of!(drawBufferCommand_t, buffer) - 4usize];
};
#[repr(C)]
#[derive(Default, Copy, Clone)]
pub struct swapBuffersCommand_t {
    pub commandId: ::std::ffi::c_int,
}
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of swapBuffersCommand_t"][::std::mem::size_of::<swapBuffersCommand_t>() - 4usize];
    ["Alignment of swapBuffersCommand_t"][::std::mem::align_of::<swapBuffersCommand_t>() - 4usize];
    ["Offset of field: swapBuffersCommand_t::commandId"]
        [::std::mem::offset_of!(swapBuffersCommand_t, commandId) - 0usize];
};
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
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of stretchPicCommand_t"][::std::mem::size_of::<stretchPicCommand_t>() - 48usize];
    ["Alignment of stretchPicCommand_t"][::std::mem::align_of::<stretchPicCommand_t>() - 8usize];
    ["Offset of field: stretchPicCommand_t::commandId"]
        [::std::mem::offset_of!(stretchPicCommand_t, commandId) - 0usize];
    ["Offset of field: stretchPicCommand_t::shader"]
        [::std::mem::offset_of!(stretchPicCommand_t, shader) - 8usize];
    ["Offset of field: stretchPicCommand_t::x"]
        [::std::mem::offset_of!(stretchPicCommand_t, x) - 16usize];
    ["Offset of field: stretchPicCommand_t::y"]
        [::std::mem::offset_of!(stretchPicCommand_t, y) - 20usize];
    ["Offset of field: stretchPicCommand_t::w"]
        [::std::mem::offset_of!(stretchPicCommand_t, w) - 24usize];
    ["Offset of field: stretchPicCommand_t::h"]
        [::std::mem::offset_of!(stretchPicCommand_t, h) - 28usize];
    ["Offset of field: stretchPicCommand_t::s1"]
        [::std::mem::offset_of!(stretchPicCommand_t, s1) - 32usize];
    ["Offset of field: stretchPicCommand_t::t1"]
        [::std::mem::offset_of!(stretchPicCommand_t, t1) - 36usize];
    ["Offset of field: stretchPicCommand_t::s2"]
        [::std::mem::offset_of!(stretchPicCommand_t, s2) - 40usize];
    ["Offset of field: stretchPicCommand_t::t2"]
        [::std::mem::offset_of!(stretchPicCommand_t, t2) - 44usize];
};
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
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of drawSurfsCommand_t"][::std::mem::size_of::<drawSurfsCommand_t>() - 960usize];
    ["Alignment of drawSurfsCommand_t"][::std::mem::align_of::<drawSurfsCommand_t>() - 8usize];
    ["Offset of field: drawSurfsCommand_t::commandId"]
        [::std::mem::offset_of!(drawSurfsCommand_t, commandId) - 0usize];
    ["Offset of field: drawSurfsCommand_t::refdef"]
        [::std::mem::offset_of!(drawSurfsCommand_t, refdef) - 8usize];
    ["Offset of field: drawSurfsCommand_t::viewParms"]
        [::std::mem::offset_of!(drawSurfsCommand_t, viewParms) - 448usize];
    ["Offset of field: drawSurfsCommand_t::drawSurfs"]
        [::std::mem::offset_of!(drawSurfsCommand_t, drawSurfs) - 944usize];
    ["Offset of field: drawSurfsCommand_t::numDrawSurfs"]
        [::std::mem::offset_of!(drawSurfsCommand_t, numDrawSurfs) - 952usize];
};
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
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of screenshotCommand_t"][::std::mem::size_of::<screenshotCommand_t>() - 40usize];
    ["Alignment of screenshotCommand_t"][::std::mem::align_of::<screenshotCommand_t>() - 8usize];
    ["Offset of field: screenshotCommand_t::commandId"]
        [::std::mem::offset_of!(screenshotCommand_t, commandId) - 0usize];
    ["Offset of field: screenshotCommand_t::x"]
        [::std::mem::offset_of!(screenshotCommand_t, x) - 4usize];
    ["Offset of field: screenshotCommand_t::y"]
        [::std::mem::offset_of!(screenshotCommand_t, y) - 8usize];
    ["Offset of field: screenshotCommand_t::width"]
        [::std::mem::offset_of!(screenshotCommand_t, width) - 12usize];
    ["Offset of field: screenshotCommand_t::height"]
        [::std::mem::offset_of!(screenshotCommand_t, height) - 16usize];
    ["Offset of field: screenshotCommand_t::fileName"]
        [::std::mem::offset_of!(screenshotCommand_t, fileName) - 24usize];
    ["Offset of field: screenshotCommand_t::jpeg"]
        [::std::mem::offset_of!(screenshotCommand_t, jpeg) - 32usize];
};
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
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of backEndData_t"][::std::mem::size_of::<backEndData_t>() - 1508568usize];
    ["Alignment of backEndData_t"][::std::mem::align_of::<backEndData_t>() - 8usize];
    ["Offset of field: backEndData_t::drawSurfs"]
        [::std::mem::offset_of!(backEndData_t, drawSurfs) - 0usize];
    ["Offset of field: backEndData_t::dlights"]
        [::std::mem::offset_of!(backEndData_t, dlights) - 1048576usize];
    ["Offset of field: backEndData_t::entities"]
        [::std::mem::offset_of!(backEndData_t, entities) - 1049984usize];
    ["Offset of field: backEndData_t::polys"]
        [::std::mem::offset_of!(backEndData_t, polys) - 1246400usize];
    ["Offset of field: backEndData_t::polyVerts"]
        [::std::mem::offset_of!(backEndData_t, polyVerts) - 1246408usize];
    ["Offset of field: backEndData_t::commands"]
        [::std::mem::offset_of!(backEndData_t, commands) - 1246416usize];
};
impl Default for backEndData_t {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}

// ---- defined in tr_flares.c

#[repr(C)]
pub struct flare_s {
    pub next: *mut flare_s,
    pub addedFrame: ::std::ffi::c_int,
    pub inPortal: qboolean,
    pub frameSceneNum: ::std::ffi::c_int,
    pub surface: *mut ::std::ffi::c_void,
    pub fogNum: ::std::ffi::c_int,
    pub fadeTime: ::std::ffi::c_int,
    pub visible: qboolean,
    pub drawIntensity: f32,
    pub windowX: ::std::ffi::c_int,
    pub windowY: ::std::ffi::c_int,
    pub eyeZ: f32,
    pub color: vec3_t,
}
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of flare_s"][::std::mem::size_of::<flare_s>() - 72usize];
    ["Alignment of flare_s"][::std::mem::align_of::<flare_s>() - 8usize];
    ["Offset of field: flare_s::next"][::std::mem::offset_of!(flare_s, next) - 0usize];
    ["Offset of field: flare_s::addedFrame"][::std::mem::offset_of!(flare_s, addedFrame) - 8usize];
    ["Offset of field: flare_s::inPortal"][::std::mem::offset_of!(flare_s, inPortal) - 12usize];
    ["Offset of field: flare_s::frameSceneNum"]
        [::std::mem::offset_of!(flare_s, frameSceneNum) - 16usize];
    ["Offset of field: flare_s::surface"][::std::mem::offset_of!(flare_s, surface) - 24usize];
    ["Offset of field: flare_s::fogNum"][::std::mem::offset_of!(flare_s, fogNum) - 32usize];
    ["Offset of field: flare_s::fadeTime"][::std::mem::offset_of!(flare_s, fadeTime) - 36usize];
    ["Offset of field: flare_s::visible"][::std::mem::offset_of!(flare_s, visible) - 40usize];
    ["Offset of field: flare_s::drawIntensity"]
        [::std::mem::offset_of!(flare_s, drawIntensity) - 44usize];
    ["Offset of field: flare_s::windowX"][::std::mem::offset_of!(flare_s, windowX) - 48usize];
    ["Offset of field: flare_s::windowY"][::std::mem::offset_of!(flare_s, windowY) - 52usize];
    ["Offset of field: flare_s::eyeZ"][::std::mem::offset_of!(flare_s, eyeZ) - 56usize];
    ["Offset of field: flare_s::color"][::std::mem::offset_of!(flare_s, color) - 60usize];
};
impl Default for flare_s {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type flare_t = flare_s;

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
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of poor"][::std::mem::size_of::<poor>() - 4usize];
    ["Alignment of poor"][::std::mem::align_of::<poor>() - 4usize];
    ["Offset of field: poor::fred"][::std::mem::offset_of!(poor, fred) - 0usize];
    ["Offset of field: poor::ffred"][::std::mem::offset_of!(poor, ffred) - 0usize];
};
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
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of vidmode_s"][::std::mem::size_of::<vidmode_s>() - 24usize];
    ["Alignment of vidmode_s"][::std::mem::align_of::<vidmode_s>() - 8usize];
    ["Offset of field: vidmode_s::description"]
        [::std::mem::offset_of!(vidmode_s, description) - 0usize];
    ["Offset of field: vidmode_s::width"][::std::mem::offset_of!(vidmode_s, width) - 8usize];
    ["Offset of field: vidmode_s::height"][::std::mem::offset_of!(vidmode_s, height) - 12usize];
    ["Offset of field: vidmode_s::pixelAspect"]
        [::std::mem::offset_of!(vidmode_s, pixelAspect) - 16usize];
};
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
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of textureMode_t"][::std::mem::size_of::<textureMode_t>() - 16usize];
    ["Alignment of textureMode_t"][::std::mem::align_of::<textureMode_t>() - 8usize];
    ["Offset of field: textureMode_t::name"][::std::mem::offset_of!(textureMode_t, name) - 0usize];
    ["Offset of field: textureMode_t::minimize"]
        [::std::mem::offset_of!(textureMode_t, minimize) - 8usize];
    ["Offset of field: textureMode_t::maximize"]
        [::std::mem::offset_of!(textureMode_t, maximize) - 12usize];
};
impl Default for textureMode_t {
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
pub struct BMPHeader_t {
    pub id: [::std::ffi::c_char; 2usize],
    pub fileSize: ::std::ffi::c_uint,
    pub reserved0: ::std::ffi::c_uint,
    pub bitmapDataOffset: ::std::ffi::c_uint,
    pub bitmapHeaderSize: ::std::ffi::c_uint,
    pub width: ::std::ffi::c_uint,
    pub height: ::std::ffi::c_uint,
    pub planes: ::std::ffi::c_ushort,
    pub bitsPerPixel: ::std::ffi::c_ushort,
    pub compression: ::std::ffi::c_uint,
    pub bitmapDataSize: ::std::ffi::c_uint,
    pub hRes: ::std::ffi::c_uint,
    pub vRes: ::std::ffi::c_uint,
    pub colors: ::std::ffi::c_uint,
    pub importantColors: ::std::ffi::c_uint,
    pub palette: [[::std::ffi::c_uchar; 4usize]; 256usize],
}
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of BMPHeader_t"][::std::mem::size_of::<BMPHeader_t>() - 1080usize];
    ["Alignment of BMPHeader_t"][::std::mem::align_of::<BMPHeader_t>() - 4usize];
    ["Offset of field: BMPHeader_t::id"][::std::mem::offset_of!(BMPHeader_t, id) - 0usize];
    ["Offset of field: BMPHeader_t::fileSize"]
        [::std::mem::offset_of!(BMPHeader_t, fileSize) - 4usize];
    ["Offset of field: BMPHeader_t::reserved0"]
        [::std::mem::offset_of!(BMPHeader_t, reserved0) - 8usize];
    ["Offset of field: BMPHeader_t::bitmapDataOffset"]
        [::std::mem::offset_of!(BMPHeader_t, bitmapDataOffset) - 12usize];
    ["Offset of field: BMPHeader_t::bitmapHeaderSize"]
        [::std::mem::offset_of!(BMPHeader_t, bitmapHeaderSize) - 16usize];
    ["Offset of field: BMPHeader_t::width"][::std::mem::offset_of!(BMPHeader_t, width) - 20usize];
    ["Offset of field: BMPHeader_t::height"][::std::mem::offset_of!(BMPHeader_t, height) - 24usize];
    ["Offset of field: BMPHeader_t::planes"][::std::mem::offset_of!(BMPHeader_t, planes) - 28usize];
    ["Offset of field: BMPHeader_t::bitsPerPixel"]
        [::std::mem::offset_of!(BMPHeader_t, bitsPerPixel) - 30usize];
    ["Offset of field: BMPHeader_t::compression"]
        [::std::mem::offset_of!(BMPHeader_t, compression) - 32usize];
    ["Offset of field: BMPHeader_t::bitmapDataSize"]
        [::std::mem::offset_of!(BMPHeader_t, bitmapDataSize) - 36usize];
    ["Offset of field: BMPHeader_t::hRes"][::std::mem::offset_of!(BMPHeader_t, hRes) - 40usize];
    ["Offset of field: BMPHeader_t::vRes"][::std::mem::offset_of!(BMPHeader_t, vRes) - 44usize];
    ["Offset of field: BMPHeader_t::colors"][::std::mem::offset_of!(BMPHeader_t, colors) - 48usize];
    ["Offset of field: BMPHeader_t::importantColors"]
        [::std::mem::offset_of!(BMPHeader_t, importantColors) - 52usize];
    ["Offset of field: BMPHeader_t::palette"]
        [::std::mem::offset_of!(BMPHeader_t, palette) - 56usize];
};
impl Default for BMPHeader_t {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
#[repr(C)]
pub struct my_destination_mgr {
    pub pub_: jpeg_destination_mgr,
    pub outfile: *mut byte,
    pub size: ::std::ffi::c_int,
    /// term_destination's count of the bytes written (the C's static
    /// hackSize)
    pub written: ::std::ffi::c_int,
    /// where the bytes past the end of `outfile` go (SaveJPG's)
    pub sink: *mut [u8; 4096],
}
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of my_destination_mgr"][::std::mem::size_of::<my_destination_mgr>() - 64usize];
    ["Alignment of my_destination_mgr"][::std::mem::align_of::<my_destination_mgr>() - 8usize];
    ["Offset of field: my_destination_mgr::pub_"]
        [::std::mem::offset_of!(my_destination_mgr, pub_) - 0usize];
    ["Offset of field: my_destination_mgr::outfile"]
        [::std::mem::offset_of!(my_destination_mgr, outfile) - 40usize];
    ["Offset of field: my_destination_mgr::size"]
        [::std::mem::offset_of!(my_destination_mgr, size) - 48usize];
};
impl Default for my_destination_mgr {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type my_dest_ptr = *mut my_destination_mgr;

// ---- defined in tr_shadows.c

#[repr(C)]
#[derive(Default, Copy, Clone)]
pub struct edgeDef_t {
    pub i2: ::std::ffi::c_int,
    pub facing: ::std::ffi::c_int,
}
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of edgeDef_t"][::std::mem::size_of::<edgeDef_t>() - 8usize];
    ["Alignment of edgeDef_t"][::std::mem::align_of::<edgeDef_t>() - 4usize];
    ["Offset of field: edgeDef_t::i2"][::std::mem::offset_of!(edgeDef_t, i2) - 0usize];
    ["Offset of field: edgeDef_t::facing"][::std::mem::offset_of!(edgeDef_t, facing) - 4usize];
};

// ---- defined in tr_shader.c

#[repr(C)]
#[derive(Copy, Clone)]
pub struct infoParm_t {
    pub name: *mut ::std::ffi::c_char,
    pub clearSolid: ::std::ffi::c_int,
    pub surfaceFlags: ::std::ffi::c_int,
    pub contents: ::std::ffi::c_int,
}
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of infoParm_t"][::std::mem::size_of::<infoParm_t>() - 24usize];
    ["Alignment of infoParm_t"][::std::mem::align_of::<infoParm_t>() - 8usize];
    ["Offset of field: infoParm_t::name"][::std::mem::offset_of!(infoParm_t, name) - 0usize];
    ["Offset of field: infoParm_t::clearSolid"]
        [::std::mem::offset_of!(infoParm_t, clearSolid) - 8usize];
    ["Offset of field: infoParm_t::surfaceFlags"]
        [::std::mem::offset_of!(infoParm_t, surfaceFlags) - 12usize];
    ["Offset of field: infoParm_t::contents"]
        [::std::mem::offset_of!(infoParm_t, contents) - 16usize];
};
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
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of collapse_t"][::std::mem::size_of::<collapse_t>() - 16usize];
    ["Alignment of collapse_t"][::std::mem::align_of::<collapse_t>() - 4usize];
    ["Offset of field: collapse_t::blendA"][::std::mem::offset_of!(collapse_t, blendA) - 0usize];
    ["Offset of field: collapse_t::blendB"][::std::mem::offset_of!(collapse_t, blendB) - 4usize];
    ["Offset of field: collapse_t::multitextureEnv"]
        [::std::mem::offset_of!(collapse_t, multitextureEnv) - 8usize];
    ["Offset of field: collapse_t::multitextureBlend"]
        [::std::mem::offset_of!(collapse_t, multitextureBlend) - 12usize];
};

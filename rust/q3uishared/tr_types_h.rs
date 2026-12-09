//! code/cgame/tr_types.h: the renderer types the modules share with the
//! engine (refEntity_t, refdef_t, glconfig_t, ...). One copy for the four
//! module builds (q3cgame, q3cgame-mp, q3ui, q3ui-mp), which include it by
//! `#[path]`.
//!
//! Generated from the C header with bindgen 0.73 (once, then kept here as
//! source), so the layouts are the C's; rust/q3ref-cgame checks them
//! against the C. C enums are `c_int` constants.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

pub const MAX_DLIGHTS: i32 = 32;
pub const MAX_ENTITIES: i32 = 1023;
pub const RF_MINLIGHT: i32 = 1;
pub const RF_THIRD_PERSON: i32 = 2;
pub const RF_FIRST_PERSON: i32 = 4;
pub const RF_DEPTHHACK: i32 = 8;
pub const RF_NOSHADOW: i32 = 64;
pub const RF_LIGHTING_ORIGIN: i32 = 128;
pub const RF_SHADOW_PLANE: i32 = 256;
pub const RF_WRAP_FRAMES: i32 = 512;
pub const RDF_NOWORLDMODEL: i32 = 1;
pub const RDF_HYPERSPACE: i32 = 4;
pub const MAX_RENDER_STRINGS: i32 = 8;
pub const MAX_RENDER_STRING_LENGTH: i32 = 32;
pub const _3DFX_DRIVER_NAME: &[u8; 19] = b"libMesaVoodooGL.so\0";
pub const OPENGL_DRIVER_NAME: &[u8; 11] = b"libGL.so.1\0";
#[repr(C)]
#[derive(Copy, Clone)]
pub struct polyVert_t {
    pub xyz: vec3_t,
    pub st: [f32; 2usize],
    pub modulate: [byte; 4usize],
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct poly_s {
    pub hShader: qhandle_t,
    pub numVerts: c_int,
    pub verts: *mut polyVert_t,
}
pub type poly_t = poly_s;
pub const RT_MODEL: refEntityType_t = 0;
pub const RT_POLY: refEntityType_t = 1;
pub const RT_SPRITE: refEntityType_t = 2;
pub const RT_BEAM: refEntityType_t = 3;
pub const RT_RAIL_CORE: refEntityType_t = 4;
pub const RT_RAIL_RINGS: refEntityType_t = 5;
pub const RT_LIGHTNING: refEntityType_t = 6;
/// doesn't draw anything, just info for portals
pub const RT_PORTALSURFACE: refEntityType_t = 7;
pub const RT_MAX_REF_ENTITY_TYPE: refEntityType_t = 8;
pub type refEntityType_t = c_int;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct refEntity_t {
    pub reType: refEntityType_t,
    pub renderfx: c_int,
    /// opaque type outside refresh
    pub hModel: qhandle_t,
    /// so multi-part models can be lit identically (RF_LIGHTING_ORIGIN)
    pub lightingOrigin: vec3_t,
    /// projection shadows go here, stencils go slightly lower
    pub shadowPlane: f32,
    /// rotation vectors
    pub axis: [vec3_t; 3usize],
    /// axis are not normalized, i.e. they have scale
    pub nonNormalizedAxes: qboolean,
    /// also used as MODEL_BEAM's "from"
    pub origin: [f32; 3usize],
    /// also used as MODEL_BEAM's diameter
    pub frame: c_int,
    /// also used as MODEL_BEAM's "to"
    pub oldorigin: [f32; 3usize],
    pub oldframe: c_int,
    /// 0.0 = current, 1.0 = old
    pub backlerp: f32,
    /// inline skin index
    pub skinNum: c_int,
    /// NULL for default skin
    pub customSkin: qhandle_t,
    /// use one image for the entire thing
    pub customShader: qhandle_t,
    /// colors used by rgbgen entity shaders
    pub shaderRGBA: [byte; 4usize],
    /// texture coordinates used by tcMod entity modifiers
    pub shaderTexCoord: [f32; 2usize],
    /// subtracted from refdef time to control effect start times
    pub shaderTime: f32,
    /// extra sprite information
    pub radius: f32,
    pub rotation: f32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct refdef_t {
    pub x: c_int,
    pub y: c_int,
    pub width: c_int,
    pub height: c_int,
    pub fov_x: f32,
    pub fov_y: f32,
    pub vieworg: vec3_t,
    /// transformation matrix
    pub viewaxis: [vec3_t; 3usize],
    /// time in milliseconds for shader effects and other time dependent rendering issues
    pub time: c_int,
    /// RDF_NOWORLDMODEL, etc
    pub rdflags: c_int,
    /// 1 bits will prevent the associated area from rendering at all
    pub areamask: [byte; 32usize],
    /// text messages for deform text shaders
    pub text: [[c_char; 32usize]; 8usize],
}
pub const STEREO_CENTER: stereoFrame_t = 0;
pub const STEREO_LEFT: stereoFrame_t = 1;
pub const STEREO_RIGHT: stereoFrame_t = 2;
pub type stereoFrame_t = c_int;
pub const TC_NONE: textureCompression_t = 0;
pub const TC_S3TC: textureCompression_t = 1;
/// glconfig_t
///
/// Contains variables specific to the OpenGL configuration
/// being run right now.  These are constant once the OpenGL
/// subsystem is initialized.
pub type textureCompression_t = c_int;
/// driver is integrated with window system
pub const GLDRV_ICD: glDriverType_t = 0;
/// driver is a non-3Dfx standalone driver
pub const GLDRV_STANDALONE: glDriverType_t = 1;
/// driver is a 3Dfx standalone driver
pub const GLDRV_VOODOO: glDriverType_t = 2;
pub type glDriverType_t = c_int;
/// where everthing works the way it should
pub const GLHW_GENERIC: glHardwareType_t = 0;
/// Voodoo Banshee or Voodoo3, relevant since if this is
pub const GLHW_3DFX_2D3D: glHardwareType_t = 1;
/// where you can't interpolate alpha
pub const GLHW_RIVA128: glHardwareType_t = 2;
/// where you can't modulate alpha on alpha textures
pub const GLHW_RAGEPRO: glHardwareType_t = 3;
/// where you don't have src*dst
pub const GLHW_PERMEDIA2: glHardwareType_t = 4;
pub type glHardwareType_t = c_int;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct glconfig_t {
    pub renderer_string: [c_char; 1024usize],
    pub vendor_string: [c_char; 1024usize],
    pub version_string: [c_char; 1024usize],
    pub extensions_string: [c_char; 8192usize],
    /// queried from GL
    pub maxTextureSize: c_int,
    /// multitexture ability
    pub maxActiveTextures: c_int,
    pub colorBits: c_int,
    pub depthBits: c_int,
    pub stencilBits: c_int,
    pub driverType: glDriverType_t,
    pub hardwareType: glHardwareType_t,
    pub deviceSupportsGamma: qboolean,
    pub textureCompression: textureCompression_t,
    pub textureEnvAddAvailable: qboolean,
    pub vidWidth: c_int,
    pub vidHeight: c_int,
    /// aspect is the screen's physical width / height, which may be different
    /// than scrWidth / scrHeight if the pixels are non-square
    /// normal screens should be 4/3, but wide aspect monitors may be 16/9
    pub windowAspect: f32,
    pub displayFrequency: c_int,
    /// synonymous with "does rendering consume the entire screen?", therefore
    /// a Voodoo or Voodoo2 will have this set to TRUE, as will a Win32 ICD that
    /// used CDS.
    pub isFullscreen: qboolean,
    pub stereoEnabled: qboolean,
    /// dual processor
    pub smpActive: qboolean,
}

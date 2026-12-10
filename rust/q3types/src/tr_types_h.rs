//! the types and constants of `cgame/tr_types.h` (under code/).
//! Generated once from id's header by bindgen; edited by hand since.

use crate::*;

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
#[derive(Debug, Default, Copy, Clone)]
pub struct polyVert_t {
    pub xyz: vec3_t,
    pub st: [f32; 2usize],
    pub modulate: [byte; 4usize],
}
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct poly_s {
    pub hShader: qhandle_t,
    pub numVerts: ::core::ffi::c_int,
    pub verts: *mut polyVert_t,
}
impl Default for poly_s {
    fn default() -> Self {
        let mut s = ::core::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::core::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type poly_t = poly_s;
pub const RT_MODEL: refEntityType_t = 0;
pub const RT_POLY: refEntityType_t = 1;
pub const RT_SPRITE: refEntityType_t = 2;
pub const RT_BEAM: refEntityType_t = 3;
pub const RT_RAIL_CORE: refEntityType_t = 4;
pub const RT_RAIL_RINGS: refEntityType_t = 5;
pub const RT_LIGHTNING: refEntityType_t = 6;
pub const RT_PORTALSURFACE: refEntityType_t = 7;
pub const RT_MAX_REF_ENTITY_TYPE: refEntityType_t = 8;
pub type refEntityType_t = ::core::ffi::c_uint;
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct refEntity_t {
    pub reType: refEntityType_t,
    pub renderfx: ::core::ffi::c_int,
    pub hModel: qhandle_t,
    pub lightingOrigin: vec3_t,
    pub shadowPlane: f32,
    pub axis: [vec3_t; 3usize],
    pub nonNormalizedAxes: qboolean,
    pub origin: [f32; 3usize],
    pub frame: ::core::ffi::c_int,
    pub oldorigin: [f32; 3usize],
    pub oldframe: ::core::ffi::c_int,
    pub backlerp: f32,
    pub skinNum: ::core::ffi::c_int,
    pub customSkin: qhandle_t,
    pub customShader: qhandle_t,
    pub shaderRGBA: [byte; 4usize],
    pub shaderTexCoord: [f32; 2usize],
    pub shaderTime: f32,
    pub radius: f32,
    pub rotation: f32,
}
impl Default for refEntity_t {
    fn default() -> Self {
        let mut s = ::core::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::core::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct refdef_t {
    pub x: ::core::ffi::c_int,
    pub y: ::core::ffi::c_int,
    pub width: ::core::ffi::c_int,
    pub height: ::core::ffi::c_int,
    pub fov_x: f32,
    pub fov_y: f32,
    pub vieworg: vec3_t,
    pub viewaxis: [vec3_t; 3usize],
    pub time: ::core::ffi::c_int,
    pub rdflags: ::core::ffi::c_int,
    pub areamask: [byte; 32usize],
    pub text: [[::core::ffi::c_char; 32usize]; 8usize],
}
pub const STEREO_CENTER: stereoFrame_t = 0;
pub const STEREO_LEFT: stereoFrame_t = 1;
pub const STEREO_RIGHT: stereoFrame_t = 2;
pub type stereoFrame_t = ::core::ffi::c_uint;
pub const TC_NONE: textureCompression_t = 0;
pub const TC_S3TC: textureCompression_t = 1;
pub type textureCompression_t = ::core::ffi::c_uint;
pub const GLDRV_ICD: glDriverType_t = 0;
pub const GLDRV_STANDALONE: glDriverType_t = 1;
pub const GLDRV_VOODOO: glDriverType_t = 2;
pub type glDriverType_t = ::core::ffi::c_uint;
pub const GLHW_GENERIC: glHardwareType_t = 0;
pub const GLHW_3DFX_2D3D: glHardwareType_t = 1;
pub const GLHW_RIVA128: glHardwareType_t = 2;
pub const GLHW_RAGEPRO: glHardwareType_t = 3;
pub const GLHW_PERMEDIA2: glHardwareType_t = 4;
pub type glHardwareType_t = ::core::ffi::c_uint;
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct glconfig_t {
    pub renderer_string: [::core::ffi::c_char; 1024usize],
    pub vendor_string: [::core::ffi::c_char; 1024usize],
    pub version_string: [::core::ffi::c_char; 1024usize],
    pub extensions_string: [::core::ffi::c_char; 8192usize],
    pub maxTextureSize: ::core::ffi::c_int,
    pub maxActiveTextures: ::core::ffi::c_int,
    pub colorBits: ::core::ffi::c_int,
    pub depthBits: ::core::ffi::c_int,
    pub stencilBits: ::core::ffi::c_int,
    pub driverType: glDriverType_t,
    pub hardwareType: glHardwareType_t,
    pub deviceSupportsGamma: qboolean,
    pub textureCompression: textureCompression_t,
    pub textureEnvAddAvailable: qboolean,
    pub vidWidth: ::core::ffi::c_int,
    pub vidHeight: ::core::ffi::c_int,
    pub windowAspect: f32,
    pub displayFrequency: ::core::ffi::c_int,
    pub isFullscreen: qboolean,
    pub stereoEnabled: qboolean,
    pub smpActive: qboolean,
}
impl Default for glconfig_t {
    fn default() -> Self {
        let mut s = ::core::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::core::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}

//! the types and constants of `qcommon/qfiles.h` (under code/).
//! Generated once from id's header by bindgen; edited by hand since.

use crate::*;

pub const SHADER_MAX_VERTEXES: i32 = 1000;
pub const SHADER_MAX_INDEXES: i32 = 6000;
pub const VM_MAGIC: i32 = 309466180;
pub const MD3_VERSION: i32 = 15;
pub const MD3_MAX_LODS: i32 = 3;
pub const MD3_MAX_TRIANGLES: i32 = 8192;
pub const MD3_MAX_VERTS: i32 = 4096;
pub const MD3_MAX_SHADERS: i32 = 256;
pub const MD3_MAX_FRAMES: i32 = 1024;
pub const MD3_MAX_SURFACES: i32 = 32;
pub const MD3_MAX_TAGS: i32 = 16;
pub const MD3_XYZ_SCALE: f64 = 0.015625;
pub const MD4_VERSION: i32 = 1;
pub const MD4_MAX_BONES: i32 = 128;
pub const BSP_VERSION: i32 = 46;
pub const MAX_MAP_MODELS: i32 = 1024;
pub const MAX_MAP_BRUSHES: i32 = 32768;
pub const MAX_MAP_ENTITIES: i32 = 2048;
pub const MAX_MAP_ENTSTRING: i32 = 262144;
pub const MAX_MAP_SHADERS: i32 = 1024;
pub const MAX_MAP_AREAS: i32 = 256;
pub const MAX_MAP_FOGS: i32 = 256;
pub const MAX_MAP_PLANES: i32 = 131072;
pub const MAX_MAP_NODES: i32 = 131072;
pub const MAX_MAP_BRUSHSIDES: i32 = 131072;
pub const MAX_MAP_LEAFS: i32 = 131072;
pub const MAX_MAP_LEAFFACES: i32 = 131072;
pub const MAX_MAP_LEAFBRUSHES: i32 = 262144;
pub const MAX_MAP_PORTALS: i32 = 131072;
pub const MAX_MAP_LIGHTING: i32 = 8388608;
pub const MAX_MAP_LIGHTGRID: i32 = 8388608;
pub const MAX_MAP_VISIBILITY: i32 = 2097152;
pub const MAX_MAP_DRAW_SURFS: i32 = 131072;
pub const MAX_MAP_DRAW_VERTS: i32 = 524288;
pub const MAX_MAP_DRAW_INDEXES: i32 = 524288;
pub const MAX_KEY: i32 = 32;
pub const MAX_VALUE: i32 = 1024;
pub const ANGLE_UP: i32 = -1;
pub const ANGLE_DOWN: i32 = -2;
pub const LIGHTMAP_WIDTH: i32 = 128;
pub const LIGHTMAP_HEIGHT: i32 = 128;
pub const MAX_WORLD_COORD: i32 = 131072;
pub const MIN_WORLD_COORD: i32 = -131072;
pub const WORLD_SIZE: i32 = 262144;
pub const LUMP_ENTITIES: i32 = 0;
pub const LUMP_SHADERS: i32 = 1;
pub const LUMP_PLANES: i32 = 2;
pub const LUMP_NODES: i32 = 3;
pub const LUMP_LEAFS: i32 = 4;
pub const LUMP_LEAFSURFACES: i32 = 5;
pub const LUMP_LEAFBRUSHES: i32 = 6;
pub const LUMP_MODELS: i32 = 7;
pub const LUMP_BRUSHES: i32 = 8;
pub const LUMP_BRUSHSIDES: i32 = 9;
pub const LUMP_DRAWVERTS: i32 = 10;
pub const LUMP_DRAWINDEXES: i32 = 11;
pub const LUMP_FOGS: i32 = 12;
pub const LUMP_SURFACES: i32 = 13;
pub const LUMP_LIGHTMAPS: i32 = 14;
pub const LUMP_LIGHTGRID: i32 = 15;
pub const LUMP_VISIBILITY: i32 = 16;
pub const HEADER_LUMPS: i32 = 17;
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct vmHeader_t {
    pub vmMagic: ::core::ffi::c_int,
    pub instructionCount: ::core::ffi::c_int,
    pub codeOffset: ::core::ffi::c_int,
    pub codeLength: ::core::ffi::c_int,
    pub dataOffset: ::core::ffi::c_int,
    pub dataLength: ::core::ffi::c_int,
    pub litLength: ::core::ffi::c_int,
    pub bssLength: ::core::ffi::c_int,
}
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct pcx_t {
    pub manufacturer: ::core::ffi::c_char,
    pub version: ::core::ffi::c_char,
    pub encoding: ::core::ffi::c_char,
    pub bits_per_pixel: ::core::ffi::c_char,
    pub xmin: ::core::ffi::c_ushort,
    pub ymin: ::core::ffi::c_ushort,
    pub xmax: ::core::ffi::c_ushort,
    pub ymax: ::core::ffi::c_ushort,
    pub hres: ::core::ffi::c_ushort,
    pub vres: ::core::ffi::c_ushort,
    pub palette: [::core::ffi::c_uchar; 48usize],
    pub reserved: ::core::ffi::c_char,
    pub color_planes: ::core::ffi::c_char,
    pub bytes_per_line: ::core::ffi::c_ushort,
    pub palette_type: ::core::ffi::c_ushort,
    pub filler: [::core::ffi::c_char; 58usize],
    pub data: ::core::ffi::c_uchar,
}
impl Default for pcx_t {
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
pub struct _TargaHeader {
    pub id_length: ::core::ffi::c_uchar,
    pub colormap_type: ::core::ffi::c_uchar,
    pub image_type: ::core::ffi::c_uchar,
    pub colormap_index: ::core::ffi::c_ushort,
    pub colormap_length: ::core::ffi::c_ushort,
    pub colormap_size: ::core::ffi::c_uchar,
    pub x_origin: ::core::ffi::c_ushort,
    pub y_origin: ::core::ffi::c_ushort,
    pub width: ::core::ffi::c_ushort,
    pub height: ::core::ffi::c_ushort,
    pub pixel_size: ::core::ffi::c_uchar,
    pub attributes: ::core::ffi::c_uchar,
}
pub type TargaHeader = _TargaHeader;
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct md3Frame_s {
    pub bounds: [vec3_t; 2usize],
    pub localOrigin: vec3_t,
    pub radius: f32,
    pub name: [::core::ffi::c_char; 16usize],
}
pub type md3Frame_t = md3Frame_s;
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct md3Tag_s {
    pub name: [::core::ffi::c_char; 64usize],
    pub origin: vec3_t,
    pub axis: [vec3_t; 3usize],
}
impl Default for md3Tag_s {
    fn default() -> Self {
        let mut s = ::core::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::core::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type md3Tag_t = md3Tag_s;
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct md3Surface_t {
    pub ident: ::core::ffi::c_int,
    pub name: [::core::ffi::c_char; 64usize],
    pub flags: ::core::ffi::c_int,
    pub numFrames: ::core::ffi::c_int,
    pub numShaders: ::core::ffi::c_int,
    pub numVerts: ::core::ffi::c_int,
    pub numTriangles: ::core::ffi::c_int,
    pub ofsTriangles: ::core::ffi::c_int,
    pub ofsShaders: ::core::ffi::c_int,
    pub ofsSt: ::core::ffi::c_int,
    pub ofsXyzNormals: ::core::ffi::c_int,
    pub ofsEnd: ::core::ffi::c_int,
}
impl Default for md3Surface_t {
    fn default() -> Self {
        let mut s = ::core::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::core::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct md3Shader_t {
    pub name: [::core::ffi::c_char; 64usize],
    pub shaderIndex: ::core::ffi::c_int,
}
impl Default for md3Shader_t {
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
pub struct md3Triangle_t {
    pub indexes: [::core::ffi::c_int; 3usize],
}
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct md3St_t {
    pub st: [f32; 2usize],
}
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct md3XyzNormal_t {
    pub xyz: [::core::ffi::c_short; 3usize],
    pub normal: ::core::ffi::c_short,
}
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct md3Header_t {
    pub ident: ::core::ffi::c_int,
    pub version: ::core::ffi::c_int,
    pub name: [::core::ffi::c_char; 64usize],
    pub flags: ::core::ffi::c_int,
    pub numFrames: ::core::ffi::c_int,
    pub numTags: ::core::ffi::c_int,
    pub numSurfaces: ::core::ffi::c_int,
    pub numSkins: ::core::ffi::c_int,
    pub ofsFrames: ::core::ffi::c_int,
    pub ofsTags: ::core::ffi::c_int,
    pub ofsSurfaces: ::core::ffi::c_int,
    pub ofsEnd: ::core::ffi::c_int,
}
impl Default for md3Header_t {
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
pub struct md4Weight_t {
    pub boneIndex: ::core::ffi::c_int,
    pub boneWeight: f32,
    pub offset: vec3_t,
}
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct md4Vertex_t {
    pub normal: vec3_t,
    pub texCoords: vec2_t,
    pub numWeights: ::core::ffi::c_int,
    pub weights: [md4Weight_t; 1usize],
}
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct md4Triangle_t {
    pub indexes: [::core::ffi::c_int; 3usize],
}
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct md4Surface_t {
    pub ident: ::core::ffi::c_int,
    pub name: [::core::ffi::c_char; 64usize],
    pub shader: [::core::ffi::c_char; 64usize],
    pub shaderIndex: ::core::ffi::c_int,
    pub ofsHeader: ::core::ffi::c_int,
    pub numVerts: ::core::ffi::c_int,
    pub ofsVerts: ::core::ffi::c_int,
    pub numTriangles: ::core::ffi::c_int,
    pub ofsTriangles: ::core::ffi::c_int,
    pub numBoneReferences: ::core::ffi::c_int,
    pub ofsBoneReferences: ::core::ffi::c_int,
    pub ofsEnd: ::core::ffi::c_int,
}
impl Default for md4Surface_t {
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
pub struct md4Bone_t {
    pub matrix: [[f32; 4usize]; 3usize],
}
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct md4Frame_t {
    pub bounds: [vec3_t; 2usize],
    pub localOrigin: vec3_t,
    pub radius: f32,
    pub bones: [md4Bone_t; 1usize],
}
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct md4LOD_t {
    pub numSurfaces: ::core::ffi::c_int,
    pub ofsSurfaces: ::core::ffi::c_int,
    pub ofsEnd: ::core::ffi::c_int,
}
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct md4Header_t {
    pub ident: ::core::ffi::c_int,
    pub version: ::core::ffi::c_int,
    pub name: [::core::ffi::c_char; 64usize],
    pub numFrames: ::core::ffi::c_int,
    pub numBones: ::core::ffi::c_int,
    pub ofsBoneNames: ::core::ffi::c_int,
    pub ofsFrames: ::core::ffi::c_int,
    pub numLODs: ::core::ffi::c_int,
    pub ofsLODs: ::core::ffi::c_int,
    pub ofsEnd: ::core::ffi::c_int,
}
impl Default for md4Header_t {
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
pub struct lump_t {
    pub fileofs: ::core::ffi::c_int,
    pub filelen: ::core::ffi::c_int,
}
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct dheader_t {
    pub ident: ::core::ffi::c_int,
    pub version: ::core::ffi::c_int,
    pub lumps: [lump_t; 17usize],
}
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct dmodel_t {
    pub mins: [f32; 3usize],
    pub maxs: [f32; 3usize],
    pub firstSurface: ::core::ffi::c_int,
    pub numSurfaces: ::core::ffi::c_int,
    pub firstBrush: ::core::ffi::c_int,
    pub numBrushes: ::core::ffi::c_int,
}
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct dshader_t {
    pub shader: [::core::ffi::c_char; 64usize],
    pub surfaceFlags: ::core::ffi::c_int,
    pub contentFlags: ::core::ffi::c_int,
}
impl Default for dshader_t {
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
pub struct dplane_t {
    pub normal: [f32; 3usize],
    pub dist: f32,
}
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct dnode_t {
    pub planeNum: ::core::ffi::c_int,
    pub children: [::core::ffi::c_int; 2usize],
    pub mins: [::core::ffi::c_int; 3usize],
    pub maxs: [::core::ffi::c_int; 3usize],
}
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct dleaf_t {
    pub cluster: ::core::ffi::c_int,
    pub area: ::core::ffi::c_int,
    pub mins: [::core::ffi::c_int; 3usize],
    pub maxs: [::core::ffi::c_int; 3usize],
    pub firstLeafSurface: ::core::ffi::c_int,
    pub numLeafSurfaces: ::core::ffi::c_int,
    pub firstLeafBrush: ::core::ffi::c_int,
    pub numLeafBrushes: ::core::ffi::c_int,
}
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct dbrushside_t {
    pub planeNum: ::core::ffi::c_int,
    pub shaderNum: ::core::ffi::c_int,
}
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct dbrush_t {
    pub firstSide: ::core::ffi::c_int,
    pub numSides: ::core::ffi::c_int,
    pub shaderNum: ::core::ffi::c_int,
}
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct dfog_t {
    pub shader: [::core::ffi::c_char; 64usize],
    pub brushNum: ::core::ffi::c_int,
    pub visibleSide: ::core::ffi::c_int,
}
impl Default for dfog_t {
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
pub struct drawVert_t {
    pub xyz: vec3_t,
    pub st: [f32; 2usize],
    pub lightmap: [f32; 2usize],
    pub normal: vec3_t,
    pub color: [byte; 4usize],
}
pub const MST_BAD: mapSurfaceType_t = 0;
pub const MST_PLANAR: mapSurfaceType_t = 1;
pub const MST_PATCH: mapSurfaceType_t = 2;
pub const MST_TRIANGLE_SOUP: mapSurfaceType_t = 3;
pub const MST_FLARE: mapSurfaceType_t = 4;
pub type mapSurfaceType_t = ::core::ffi::c_uint;
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct dsurface_t {
    pub shaderNum: ::core::ffi::c_int,
    pub fogNum: ::core::ffi::c_int,
    pub surfaceType: ::core::ffi::c_int,
    pub firstVert: ::core::ffi::c_int,
    pub numVerts: ::core::ffi::c_int,
    pub firstIndex: ::core::ffi::c_int,
    pub numIndexes: ::core::ffi::c_int,
    pub lightmapNum: ::core::ffi::c_int,
    pub lightmapX: ::core::ffi::c_int,
    pub lightmapY: ::core::ffi::c_int,
    pub lightmapWidth: ::core::ffi::c_int,
    pub lightmapHeight: ::core::ffi::c_int,
    pub lightmapOrigin: vec3_t,
    pub lightmapVecs: [vec3_t; 3usize],
    pub patchWidth: ::core::ffi::c_int,
    pub patchHeight: ::core::ffi::c_int,
}

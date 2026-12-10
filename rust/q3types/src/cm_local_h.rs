//! the types and constants of `qcommon/cm_(local|patch|polylib).h` (under code/).
//! Generated once from id's header by bindgen; edited by hand since.

use crate::*;

pub const MAX_POINTS_ON_WINDING: i32 = 64;
pub const SIDE_FRONT: i32 = 0;
pub const SIDE_BACK: i32 = 1;
pub const SIDE_ON: i32 = 2;
pub const SIDE_CROSS: i32 = 3;
pub const CLIP_EPSILON: f64 = 0.1;
pub const MAX_MAP_BOUNDS: i32 = 65535;
pub const ON_EPSILON: f64 = 0.1;
pub const MAX_SUBMODELS: i32 = 256;
pub const BOX_MODEL_HANDLE: i32 = 255;
pub const CAPSULE_MODEL_HANDLE: i32 = 254;
pub const SURFACE_CLIP_EPSILON: f64 = 0.125;
pub const MAX_FACETS: i32 = 1024;
pub const MAX_PATCH_PLANES: i32 = 2048;
pub const MAX_GRID_SIZE: i32 = 129;
pub const SUBDIVIDE_DISTANCE: i32 = 16;
pub const PLANE_TRI_EPSILON: f64 = 0.1;
pub const WRAP_POINT_EPSILON: f64 = 0.1;
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct winding_t {
    pub numpoints: ::core::ffi::c_int,
    pub p: [vec3_t; 4usize],
}
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct cNode_t {
    pub plane: *mut cplane_t,
    pub children: [::core::ffi::c_int; 2usize],
}
impl Default for cNode_t {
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
pub struct cLeaf_t {
    pub cluster: ::core::ffi::c_int,
    pub area: ::core::ffi::c_int,
    pub firstLeafBrush: ::core::ffi::c_int,
    pub numLeafBrushes: ::core::ffi::c_int,
    pub firstLeafSurface: ::core::ffi::c_int,
    pub numLeafSurfaces: ::core::ffi::c_int,
}
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct cmodel_s {
    pub mins: vec3_t,
    pub maxs: vec3_t,
    pub leaf: cLeaf_t,
}
pub type cmodel_t = cmodel_s;
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct cbrushside_t {
    pub plane: *mut cplane_t,
    pub surfaceFlags: ::core::ffi::c_int,
    pub shaderNum: ::core::ffi::c_int,
}
impl Default for cbrushside_t {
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
pub struct cbrush_t {
    pub shaderNum: ::core::ffi::c_int,
    pub contents: ::core::ffi::c_int,
    pub bounds: [vec3_t; 2usize],
    pub numsides: ::core::ffi::c_int,
    pub sides: *mut cbrushside_t,
    pub checkcount: ::core::ffi::c_int,
}
impl Default for cbrush_t {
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
pub struct cPatch_t {
    pub checkcount: ::core::ffi::c_int,
    pub surfaceFlags: ::core::ffi::c_int,
    pub contents: ::core::ffi::c_int,
    pub pc: *mut patchCollide_s,
}
impl Default for cPatch_t {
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
pub struct cArea_t {
    pub floodnum: ::core::ffi::c_int,
    pub floodvalid: ::core::ffi::c_int,
}
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct clipMap_t {
    pub name: [::core::ffi::c_char; 64usize],
    pub numShaders: ::core::ffi::c_int,
    pub shaders: *mut dshader_t,
    pub numBrushSides: ::core::ffi::c_int,
    pub brushsides: *mut cbrushside_t,
    pub numPlanes: ::core::ffi::c_int,
    pub planes: *mut cplane_t,
    pub numNodes: ::core::ffi::c_int,
    pub nodes: *mut cNode_t,
    pub numLeafs: ::core::ffi::c_int,
    pub leafs: *mut cLeaf_t,
    pub numLeafBrushes: ::core::ffi::c_int,
    pub leafbrushes: *mut ::core::ffi::c_int,
    pub numLeafSurfaces: ::core::ffi::c_int,
    pub leafsurfaces: *mut ::core::ffi::c_int,
    pub numSubModels: ::core::ffi::c_int,
    pub cmodels: *mut cmodel_t,
    pub numBrushes: ::core::ffi::c_int,
    pub brushes: *mut cbrush_t,
    pub numClusters: ::core::ffi::c_int,
    pub clusterBytes: ::core::ffi::c_int,
    pub visibility: *mut byte,
    pub vised: qboolean,
    pub numEntityChars: ::core::ffi::c_int,
    pub entityString: *mut ::core::ffi::c_char,
    pub numAreas: ::core::ffi::c_int,
    pub areas: *mut cArea_t,
    pub areaPortals: *mut ::core::ffi::c_int,
    pub numSurfaces: ::core::ffi::c_int,
    pub surfaces: *mut *mut cPatch_t,
    pub floodvalid: ::core::ffi::c_int,
    pub checkcount: ::core::ffi::c_int,
}
impl Default for clipMap_t {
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
pub struct sphere_t {
    pub use_: qboolean,
    pub radius: f32,
    pub halfheight: f32,
    pub offset: vec3_t,
}
impl Default for sphere_t {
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
pub struct traceWork_t {
    pub start: vec3_t,
    pub end: vec3_t,
    pub size: [vec3_t; 2usize],
    pub offsets: [vec3_t; 8usize],
    pub maxOffset: f32,
    pub extents: vec3_t,
    pub bounds: [vec3_t; 2usize],
    pub modelOrigin: vec3_t,
    pub contents: ::core::ffi::c_int,
    pub isPoint: qboolean,
    pub trace: trace_t,
    pub sphere: sphere_t,
}
impl Default for traceWork_t {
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
pub struct leafList_s {
    pub count: ::core::ffi::c_int,
    pub maxcount: ::core::ffi::c_int,
    pub overflowed: qboolean,
    pub list: *mut ::core::ffi::c_int,
    pub bounds: [vec3_t; 2usize],
    pub lastLeaf: ::core::ffi::c_int,
    pub storeLeafs: ::core::option::Option<
        unsafe extern "C" fn(ll: *mut leafList_s, nodenum: ::core::ffi::c_int),
    >,
}
impl Default for leafList_s {
    fn default() -> Self {
        let mut s = ::core::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::core::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type leafList_t = leafList_s;
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct patchPlane_t {
    pub plane: [f32; 4usize],
    pub signbits: ::core::ffi::c_int,
}
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct facet_t {
    pub surfacePlane: ::core::ffi::c_int,
    pub numBorders: ::core::ffi::c_int,
    pub borderPlanes: [::core::ffi::c_int; 26usize],
    pub borderInward: [::core::ffi::c_int; 26usize],
    pub borderNoAdjust: [qboolean; 26usize],
}
impl Default for facet_t {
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
pub struct patchCollide_s {
    pub bounds: [vec3_t; 2usize],
    pub numPlanes: ::core::ffi::c_int,
    pub planes: *mut patchPlane_t,
    pub numFacets: ::core::ffi::c_int,
    pub facets: *mut facet_t,
}
impl Default for patchCollide_s {
    fn default() -> Self {
        let mut s = ::core::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::core::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type patchCollide_t = patchCollide_s;
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct cGrid_t {
    pub width: ::core::ffi::c_int,
    pub height: ::core::ffi::c_int,
    pub wrapWidth: qboolean,
    pub wrapHeight: qboolean,
    pub points: [[vec3_t; 129usize]; 129usize],
}
impl Default for cGrid_t {
    fn default() -> Self {
        let mut s = ::core::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::core::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}

//! the types and constants of `botlib/aasfile.h` (under code/).
//! Generated once from id's header by bindgen; edited by hand since.

use crate::*;

pub const AASVERSION_OLD: i32 = 4;
pub const AASVERSION: i32 = 5;
pub const PRESENCE_NONE: i32 = 1;
pub const PRESENCE_NORMAL: i32 = 2;
pub const PRESENCE_CROUCH: i32 = 4;
pub const MAX_TRAVELTYPES: i32 = 32;
pub const TRAVEL_INVALID: i32 = 1;
pub const TRAVEL_WALK: i32 = 2;
pub const TRAVEL_CROUCH: i32 = 3;
pub const TRAVEL_BARRIERJUMP: i32 = 4;
pub const TRAVEL_JUMP: i32 = 5;
pub const TRAVEL_LADDER: i32 = 6;
pub const TRAVEL_WALKOFFLEDGE: i32 = 7;
pub const TRAVEL_SWIM: i32 = 8;
pub const TRAVEL_WATERJUMP: i32 = 9;
pub const TRAVEL_TELEPORT: i32 = 10;
pub const TRAVEL_ELEVATOR: i32 = 11;
pub const TRAVEL_ROCKETJUMP: i32 = 12;
pub const TRAVEL_BFGJUMP: i32 = 13;
pub const TRAVEL_GRAPPLEHOOK: i32 = 14;
pub const TRAVEL_DOUBLEJUMP: i32 = 15;
pub const TRAVEL_RAMPJUMP: i32 = 16;
pub const TRAVEL_STRAFEJUMP: i32 = 17;
pub const TRAVEL_JUMPPAD: i32 = 18;
pub const TRAVEL_FUNCBOB: i32 = 19;
pub const TRAVELTYPE_MASK: i32 = 16777215;
pub const TRAVELFLAG_NOTTEAM1: i32 = 16777216;
pub const TRAVELFLAG_NOTTEAM2: i32 = 33554432;
pub const FACE_SOLID: i32 = 1;
pub const FACE_LADDER: i32 = 2;
pub const FACE_GROUND: i32 = 4;
pub const FACE_GAP: i32 = 8;
pub const FACE_LIQUID: i32 = 16;
pub const FACE_LIQUIDSURFACE: i32 = 32;
pub const FACE_BRIDGE: i32 = 64;
pub const AREACONTENTS_WATER: i32 = 1;
pub const AREACONTENTS_LAVA: i32 = 2;
pub const AREACONTENTS_SLIME: i32 = 4;
pub const AREACONTENTS_CLUSTERPORTAL: i32 = 8;
pub const AREACONTENTS_TELEPORTAL: i32 = 16;
pub const AREACONTENTS_ROUTEPORTAL: i32 = 32;
pub const AREACONTENTS_TELEPORTER: i32 = 64;
pub const AREACONTENTS_JUMPPAD: i32 = 128;
pub const AREACONTENTS_DONOTENTER: i32 = 256;
pub const AREACONTENTS_VIEWPORTAL: i32 = 512;
pub const AREACONTENTS_MOVER: i32 = 1024;
pub const AREACONTENTS_NOTTEAM1: i32 = 2048;
pub const AREACONTENTS_NOTTEAM2: i32 = 4096;
pub const AREACONTENTS_MODELNUMSHIFT: i32 = 24;
pub const AREACONTENTS_MAXMODELNUM: i32 = 255;
pub const AREACONTENTS_MODELNUM: i64 = 4278190080;
pub const AREA_GROUNDED: i32 = 1;
pub const AREA_LADDER: i32 = 2;
pub const AREA_LIQUID: i32 = 4;
pub const AREA_DISABLED: i32 = 8;
pub const AREA_BRIDGE: i32 = 16;
pub const AAS_LUMPS: i32 = 14;
pub const AASLUMP_BBOXES: i32 = 0;
pub const AASLUMP_VERTEXES: i32 = 1;
pub const AASLUMP_PLANES: i32 = 2;
pub const AASLUMP_EDGES: i32 = 3;
pub const AASLUMP_EDGEINDEX: i32 = 4;
pub const AASLUMP_FACES: i32 = 5;
pub const AASLUMP_FACEINDEX: i32 = 6;
pub const AASLUMP_AREAS: i32 = 7;
pub const AASLUMP_AREASETTINGS: i32 = 8;
pub const AASLUMP_REACHABILITY: i32 = 9;
pub const AASLUMP_NODES: i32 = 10;
pub const AASLUMP_PORTALS: i32 = 11;
pub const AASLUMP_PORTALINDEX: i32 = 12;
pub const AASLUMP_CLUSTERS: i32 = 13;
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct aas_bbox_s {
    pub presencetype: ::core::ffi::c_int,
    pub flags: ::core::ffi::c_int,
    pub mins: vec3_t,
    pub maxs: vec3_t,
}
pub type aas_bbox_t = aas_bbox_s;
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct aas_reachability_s {
    pub areanum: ::core::ffi::c_int,
    pub facenum: ::core::ffi::c_int,
    pub edgenum: ::core::ffi::c_int,
    pub start: vec3_t,
    pub end: vec3_t,
    pub traveltype: ::core::ffi::c_int,
    pub traveltime: ::core::ffi::c_ushort,
}
pub type aas_reachability_t = aas_reachability_s;
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct aas_areasettings_s {
    pub contents: ::core::ffi::c_int,
    pub areaflags: ::core::ffi::c_int,
    pub presencetype: ::core::ffi::c_int,
    pub cluster: ::core::ffi::c_int,
    pub clusterareanum: ::core::ffi::c_int,
    pub numreachableareas: ::core::ffi::c_int,
    pub firstreachablearea: ::core::ffi::c_int,
}
pub type aas_areasettings_t = aas_areasettings_s;
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct aas_portal_s {
    pub areanum: ::core::ffi::c_int,
    pub frontcluster: ::core::ffi::c_int,
    pub backcluster: ::core::ffi::c_int,
    pub clusterareanum: [::core::ffi::c_int; 2usize],
}
pub type aas_portal_t = aas_portal_s;
pub type aas_portalindex_t = ::core::ffi::c_int;
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct aas_cluster_s {
    pub numareas: ::core::ffi::c_int,
    pub numreachabilityareas: ::core::ffi::c_int,
    pub numportals: ::core::ffi::c_int,
    pub firstportal: ::core::ffi::c_int,
}
pub type aas_cluster_t = aas_cluster_s;
pub type aas_vertex_t = vec3_t;
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct aas_plane_s {
    pub normal: vec3_t,
    pub dist: f32,
    pub type_: ::core::ffi::c_int,
}
pub type aas_plane_t = aas_plane_s;
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct aas_edge_s {
    pub v: [::core::ffi::c_int; 2usize],
}
pub type aas_edge_t = aas_edge_s;
pub type aas_edgeindex_t = ::core::ffi::c_int;
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct aas_face_s {
    pub planenum: ::core::ffi::c_int,
    pub faceflags: ::core::ffi::c_int,
    pub numedges: ::core::ffi::c_int,
    pub firstedge: ::core::ffi::c_int,
    pub frontarea: ::core::ffi::c_int,
    pub backarea: ::core::ffi::c_int,
}
pub type aas_face_t = aas_face_s;
pub type aas_faceindex_t = ::core::ffi::c_int;
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct aas_area_s {
    pub areanum: ::core::ffi::c_int,
    pub numfaces: ::core::ffi::c_int,
    pub firstface: ::core::ffi::c_int,
    pub mins: vec3_t,
    pub maxs: vec3_t,
    pub center: vec3_t,
}
pub type aas_area_t = aas_area_s;
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct aas_node_s {
    pub planenum: ::core::ffi::c_int,
    pub children: [::core::ffi::c_int; 2usize],
}
pub type aas_node_t = aas_node_s;
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct aas_lump_t {
    pub fileofs: ::core::ffi::c_int,
    pub filelen: ::core::ffi::c_int,
}
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct aas_header_s {
    pub ident: ::core::ffi::c_int,
    pub version: ::core::ffi::c_int,
    pub bspchecksum: ::core::ffi::c_int,
    pub lumps: [aas_lump_t; 14usize],
}
pub type aas_header_t = aas_header_s;

// the file's records, read from its bytes (be_aas_file.rs)
q3zero::any_bytes!(
    aas_bbox_s,
    aas_reachability_s,
    aas_areasettings_s,
    aas_portal_s,
    aas_cluster_s,
    aas_plane_s,
    aas_edge_s,
    aas_face_s,
    aas_area_s,
    aas_node_s,
    aas_lump_t,
    aas_header_s,
);

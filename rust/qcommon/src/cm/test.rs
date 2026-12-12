//! cm_test.c: point and box queries against the BSP tree, the PVS and the
//! area portals.

use q3shared::error::ComResult;
use q3shared::{c, com_err};
use std::ffi::c_int;

use super::load::{clip_handle_to_model, cm, cm_noAreas, cms};
use super::*;
use crate::common::ERR_DROP;
use crate::sys::byte;

/// The leaf containing the point, below node `num`
pub fn CM_PointLeafnum_r(cm: &clipMap_t, p: &vec3_t, mut num: c_int) -> c_int {
    while num >= 0 {
        let node = &cm.nodes[num as usize];
        let plane = cm.node_plane(node);

        let d = if plane.type_ < 3 { p[plane.type_ as usize] - plane.dist } else { dot(&plane.normal, p) - plane.dist };
        num = if d < 0.0 { node.children[1] } else { node.children[0] };
    }

    let mut cms = cms();
    cms.c_pointcontents = cms.c_pointcontents.wrapping_add(1); // optimize counter

    -1 - num
}

pub fn CM_PointLeafnum(p: &vec3_t) -> c_int {
    let cm = cm();
    if cm.nodes.is_empty() {
        // map not loaded
        return 0;
    }
    CM_PointLeafnum_r(&cm, p, 0)
}

// LEAF LISTING

/// cm_local.h's leafList_t: the leafs a box touches, into `list`
/// (`maxcount` is its length). Its storeLeafs is always CM_StoreLeafs.
pub struct LeafList<'a> {
    pub list: &'a mut [c_int],
    pub count: c_int,
    pub overflowed: bool,
    pub bounds: [vec3_t; 2],
    pub lastLeaf: c_int,
}

impl<'a> LeafList<'a> {
    pub fn new(list: &'a mut [c_int], mins: &vec3_t, maxs: &vec3_t) -> Self {
        LeafList { list, count: 0, overflowed: false, bounds: [*mins, *maxs], lastLeaf: 0 }
    }

    /// CM_StoreLeafs
    pub fn store(&mut self, cm: &clipMap_t, nodenum: c_int) {
        let leaf_num = -1 - nodenum;

        // store the lastLeaf even if the list is overflowed
        if cm.leafs[leaf_num as usize].cluster != -1 {
            self.lastLeaf = leaf_num;
        }

        if self.count as usize >= self.list.len() {
            self.overflowed = true;
            return;
        }
        self.list[self.count as usize] = leaf_num;
        self.count += 1;
    }
}

/// Fills in a list of all the leafs touched.
pub fn CM_BoxLeafnums_r(cm: &clipMap_t, ll: &mut LeafList, mut nodenum: c_int) {
    loop {
        if nodenum < 0 {
            ll.store(cm, nodenum);
            return;
        }

        let node = &cm.nodes[nodenum as usize];
        let plane = cm.node_plane(node);
        let s = BoxOnPlaneSide(&ll.bounds[0], &ll.bounds[1], plane);
        if s == 1 {
            nodenum = node.children[0];
        } else if s == 2 {
            nodenum = node.children[1];
        } else {
            // go down both
            CM_BoxLeafnums_r(cm, ll, node.children[0]);
            nodenum = node.children[1];
        }
    }
}

/// The count of leafs touched, and the last leaf with a cluster
pub fn CM_BoxLeafnums(mins: &vec3_t, maxs: &vec3_t, list: &mut [c_int]) -> (c_int, c_int) {
    let mut cm = cm();
    cm.checkcount = cm.checkcount.wrapping_add(1);
    let mut ll = LeafList::new(list, mins, maxs);
    CM_BoxLeafnums_r(&cm, &mut ll, 0);
    (ll.count, ll.lastLeaf)
}

pub fn CM_PointContents(p: &vec3_t, model: c_int) -> ComResult<c_int> {
    let cm = cm();
    if cm.nodes.is_empty() {
        // map not loaded
        return Ok(0);
    }

    let leaf = if model != 0 {
        clip_handle_to_model(&cm, model)?.leaf
    } else {
        let leafnum = CM_PointLeafnum_r(&cm, p, 0);
        cm.leafs[leafnum as usize]
    };

    let mut contents = 0;
    for k in 0..leaf.numLeafBrushes {
        let b = &cm.brushes[cm.leaf_brush_num(&leaf, k)];

        // see if the point is in the brush
        let sides = cm.brush_sides(b);
        let mut i = 0;
        while i < sides.len() {
            let plane = cm.side_plane(&sides[i]);
            let d = dot(p, &plane.normal);
            // FIXME test for Cash
            //			if ( d >= b->sides[i].plane->dist ) {
            if d > plane.dist {
                break;
            }
            i += 1;
        }

        if i == sides.len() {
            contents |= b.contents;
        }
    }

    Ok(contents)
}

/// Handles offseting and rotation of the end points for moving and
/// rotating entities.
pub fn CM_TransformedPointContents(p: &vec3_t, model: c_int, origin: &vec3_t, angles: &vec3_t) -> ComResult<c_int> {
    // subtract origin offset
    let mut p_l = sub(p, origin);

    // rotate start and end into the models frame of reference
    if model != BOX_MODEL_HANDLE && (angles[0] != 0.0 || angles[1] != 0.0 || angles[2] != 0.0) {
        let mut forward = [0f32; 3];
        let mut right = [0f32; 3];
        let mut up = [0f32; 3];
        AngleVectors(angles, Some(&mut forward), Some(&mut right), Some(&mut up));

        let temp = p_l;
        p_l[0] = dot(&temp, &forward);
        p_l[1] = -dot(&temp, &right);
        p_l[2] = dot(&temp, &up);
    }

    CM_PointContents(&p_l, model)
}

// PVS

/// The cluster's row of the visibility (all 255s when there is none): the C
/// returns a pointer to it, clusterBytes of which are read.
pub fn CM_ClusterPVS(cluster: c_int) -> Vec<byte> {
    let cm = cm();
    let row = cm.clusterBytes.max(0) as usize;
    let start = if cluster < 0 || cluster >= cm.numClusters || cm.vised == 0 {
        0
    } else {
        (cluster * cm.clusterBytes) as usize
    };
    let end = (start + row).min(cm.visibility.len());
    cm.visibility[start.min(end)..end].to_vec()
}

// AREAPORTALS

pub fn CM_FloodArea_r(cm: &mut clipMap_t, area_num: c_int, floodnum: c_int) -> ComResult<()> {
    let floodvalid = cm.floodvalid;
    let area = &mut cm.areas[area_num as usize];

    if area.floodvalid == floodvalid {
        if area.floodnum == floodnum {
            return Ok(());
        }
        return com_err!(ERR_DROP, c!("FloodArea_r: reflooded"));
    }

    area.floodnum = floodnum;
    area.floodvalid = floodvalid;
    let n = cm.numAreas as usize;
    let row = area_num as usize * n;
    for i in 0..n {
        if cm.areaPortals[row + i] > 0 {
            CM_FloodArea_r(cm, i as c_int, floodnum)?;
        }
    }
    Ok(())
}

pub fn CM_FloodAreaConnections(cm: &mut clipMap_t) -> ComResult<()> {
    // all current floods are now invalid
    cm.floodvalid = cm.floodvalid.wrapping_add(1);
    let mut floodnum = 0;

    for i in 0..cm.numAreas {
        if cm.areas[i as usize].floodvalid == cm.floodvalid {
            continue; // already flooded into
        }
        floodnum += 1;
        CM_FloodArea_r(cm, i, floodnum)?;
    }
    Ok(())
}

pub fn CM_AdjustAreaPortalState(area1: c_int, area2: c_int, open: c_int) -> ComResult<()> {
    if area1 < 0 || area2 < 0 {
        return Ok(());
    }

    let mut cm = cm();
    if area1 >= cm.numAreas || area2 >= cm.numAreas {
        return com_err!(ERR_DROP, c!("CM_ChangeAreaPortalState: bad area number"));
    }

    let n = cm.numAreas;
    let (i12, i21) = ((area1 * n + area2) as usize, (area2 * n + area1) as usize);
    if open != 0 {
        cm.areaPortals[i12] = cm.areaPortals[i12].wrapping_add(1);
        cm.areaPortals[i21] = cm.areaPortals[i21].wrapping_add(1);
    } else {
        cm.areaPortals[i12] = cm.areaPortals[i12].wrapping_sub(1);
        cm.areaPortals[i21] = cm.areaPortals[i21].wrapping_sub(1);
        if cm.areaPortals[i21] < 0 {
            return com_err!(ERR_DROP, c!("CM_AdjustAreaPortalState: negative reference count"),);
        }
    }

    CM_FloodAreaConnections(&mut cm)?;
    Ok(())
}

pub fn CM_AreasConnected(area1: c_int, area2: c_int) -> ComResult<c_int> {
    if cm_noAreas.get().integer() != 0 {
        return Ok(1);
    }

    if area1 < 0 || area2 < 0 {
        return Ok(0);
    }

    let cm = cm();
    if area1 >= cm.numAreas || area2 >= cm.numAreas {
        return com_err!(ERR_DROP, c!("area >= cm.numAreas"));
    }

    Ok((cm.areas[area1 as usize].floodnum == cm.areas[area2 as usize].floodnum) as c_int)
}

/// Writes a bit vector of all the areas that are in the same flood as the
/// area parameter. Returns the number of bytes needed to hold all the bits.
///
/// The bits are OR'd in, so you can CM_WriteAreaBits from multiple
/// viewpoints and get the union of all visible areas.
///
/// This is used to cull non-visible entities from snapshots.
pub fn CM_WriteAreaBits(buffer: &mut [byte], area: c_int) -> c_int {
    let cm = cm();
    let bytes = (cm.numAreas.wrapping_add(7)) >> 3;

    if cm_noAreas.get().integer() != 0 || area == -1 {
        // for debugging, send everything
        buffer[..bytes.max(0) as usize].fill(255);
    } else {
        let floodnum = cm.areas[area as usize].floodnum;
        for i in 0..cm.numAreas {
            if cm.areas[i as usize].floodnum == floodnum {
                buffer[(i >> 3) as usize] |= 1 << (i & 7);
            }
        }
    }

    bytes
}

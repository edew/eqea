//! cm_test.c: point and box queries against the BSP tree, the PVS and the
//! area portals.

use std::ffi::{c_int, c_void};
use std::ptr::write_bytes;

use super::load::{c_pointcontents, cm, cm_noAreas, CM_ClipHandleToModel};
use super::*;
use crate::c;
use crate::engine::{Com_Error, ERR_DROP};
use crate::sys::{byte, cLeaf_t, cbrush_t, leafList_t};

#[no_mangle]
pub unsafe extern "C" fn CM_PointLeafnum_r(p: *const f32, mut num: c_int) -> c_int {
    let p = v3(p);
    while num >= 0 {
        let node = cm.nodes.add(num as usize);
        let plane = (*node).plane;

        let d = if (*plane).type_ < 3 {
            p[(*plane).type_ as usize] - (*plane).dist
        } else {
            dot(&(*plane).normal, p) - (*plane).dist
        };
        num = if d < 0.0 {
            (*node).children[1]
        } else {
            (*node).children[0]
        };
    }

    c_pointcontents = c_pointcontents.wrapping_add(1); // optimize counter

    -1 - num
}

#[no_mangle]
pub unsafe extern "C" fn CM_PointLeafnum(p: *const f32) -> c_int {
    if cm.numNodes == 0 {
        // map not loaded
        return 0;
    }
    CM_PointLeafnum_r(p, 0)
}

// LEAF LISTING

#[no_mangle]
pub unsafe extern "C" fn CM_StoreLeafs(ll: *mut leafList_t, nodenum: c_int) {
    let leaf_num = -1 - nodenum;

    // store the lastLeaf even if the list is overflowed
    if (*cm.leafs.offset(leaf_num as isize)).cluster != -1 {
        (*ll).lastLeaf = leaf_num;
    }

    if (*ll).count >= (*ll).maxcount {
        (*ll).overflowed = 1;
        return;
    }
    *(*ll).list.add((*ll).count as usize) = leaf_num;
    (*ll).count += 1;
}

#[no_mangle]
pub unsafe extern "C" fn CM_StoreBrushes(ll: *mut leafList_t, nodenum: c_int) {
    let leafnum = -1 - nodenum;
    let leaf = cm.leafs.offset(leafnum as isize);

    for k in 0..(*leaf).numLeafBrushes {
        let brushnum = *cm
            .leafbrushes
            .wrapping_offset((*leaf).firstLeafBrush.wrapping_add(k) as isize);
        let b = cm.brushes.offset(brushnum as isize);
        if (*b).checkcount == cm.checkcount {
            continue; // already checked this brush in another leaf
        }
        (*b).checkcount = cm.checkcount;
        let mut i = 0;
        while i < 3 {
            if (*b).bounds[0][i] >= (*ll).bounds[1][i] || (*b).bounds[1][i] <= (*ll).bounds[0][i] {
                break;
            }
            i += 1;
        }
        if i != 3 {
            continue;
        }
        if (*ll).count >= (*ll).maxcount {
            (*ll).overflowed = 1;
            return;
        }
        *((*ll).list as *mut *mut cbrush_t).add((*ll).count as usize) = b;
        (*ll).count += 1;
    }
}

/// Fills in a list of all the leafs touched.
#[no_mangle]
pub unsafe extern "C" fn CM_BoxLeafnums_r(ll: *mut leafList_t, mut nodenum: c_int) {
    loop {
        if nodenum < 0 {
            ((*ll).storeLeafs.unwrap())(ll, nodenum);
            return;
        }

        let node = cm.nodes.add(nodenum as usize);
        let plane = (*node).plane;
        let s = BoxOnPlaneSide(
            (*ll).bounds[0].as_mut_ptr(),
            (*ll).bounds[1].as_mut_ptr(),
            plane,
        );
        if s == 1 {
            nodenum = (*node).children[0];
        } else if s == 2 {
            nodenum = (*node).children[1];
        } else {
            // go down both
            CM_BoxLeafnums_r(ll, (*node).children[0]);
            nodenum = (*node).children[1];
        }
    }
}

unsafe fn leaf_list(
    mins: *const f32,
    maxs: *const f32,
    list: *mut c_int,
    listsize: c_int,
    store: unsafe extern "C" fn(*mut leafList_t, c_int),
) -> leafList_t {
    cm.checkcount = cm.checkcount.wrapping_add(1);
    let mut ll: leafList_t = std::mem::zeroed();
    ll.bounds[0] = *v3(mins);
    ll.bounds[1] = *v3(maxs);
    ll.count = 0;
    ll.maxcount = listsize;
    ll.list = list;
    ll.storeLeafs = Some(store);
    ll.lastLeaf = 0;
    ll.overflowed = 0;
    CM_BoxLeafnums_r(&mut ll, 0);
    ll
}

#[no_mangle]
pub unsafe extern "C" fn CM_BoxLeafnums(
    mins: *const f32,
    maxs: *const f32,
    list: *mut c_int,
    listsize: c_int,
    last_leaf: *mut c_int,
) -> c_int {
    let ll = leaf_list(mins, maxs, list, listsize, CM_StoreLeafs);
    *last_leaf = ll.lastLeaf;
    ll.count
}

#[no_mangle]
pub unsafe extern "C" fn CM_BoxBrushes(
    mins: *const f32,
    maxs: *const f32,
    list: *mut *mut cbrush_t,
    listsize: c_int,
) -> c_int {
    leaf_list(mins, maxs, list as *mut c_int, listsize, CM_StoreBrushes).count
}

#[no_mangle]
pub unsafe extern "C" fn CM_PointContents(p: *const f32, model: c_int) -> c_int {
    if cm.numNodes == 0 {
        // map not loaded
        return 0;
    }

    let leaf: *mut cLeaf_t = if model != 0 {
        let clipm = CM_ClipHandleToModel(model);
        &mut (*clipm).leaf
    } else {
        let leafnum = CM_PointLeafnum_r(p, 0);
        cm.leafs.offset(leafnum as isize)
    };
    let p = v3(p);

    let mut contents = 0;
    for k in 0..(*leaf).numLeafBrushes {
        let brushnum = *cm
            .leafbrushes
            .wrapping_offset((*leaf).firstLeafBrush.wrapping_add(k) as isize);
        let b = cm.brushes.offset(brushnum as isize);

        // see if the point is in the brush
        let mut i = 0;
        while i < (*b).numsides {
            let plane = (*(*b).sides.add(i as usize)).plane;
            let d = dot(p, &(*plane).normal);
            // FIXME test for Cash
            //			if ( d >= b->sides[i].plane->dist ) {
            if d > (*plane).dist {
                break;
            }
            i += 1;
        }

        if i == (*b).numsides {
            contents |= (*b).contents;
        }
    }

    contents
}

/// Handles offseting and rotation of the end points for moving and
/// rotating entities.
#[no_mangle]
pub unsafe extern "C" fn CM_TransformedPointContents(
    p: *const f32,
    model: c_int,
    origin: *const f32,
    angles: *const f32,
) -> c_int {
    // subtract origin offset
    let mut p_l = sub(v3(p), v3(origin));

    // rotate start and end into the models frame of reference
    let a = v3(angles);
    if model != BOX_MODEL_HANDLE && (a[0] != 0.0 || a[1] != 0.0 || a[2] != 0.0) {
        let mut forward = [0f32; 3];
        let mut right = [0f32; 3];
        let mut up = [0f32; 3];
        AngleVectors(
            angles,
            forward.as_mut_ptr(),
            right.as_mut_ptr(),
            up.as_mut_ptr(),
        );

        let temp = p_l;
        p_l[0] = dot(&temp, &forward);
        p_l[1] = -dot(&temp, &right);
        p_l[2] = dot(&temp, &up);
    }

    CM_PointContents(p_l.as_ptr(), model)
}

// PVS

#[no_mangle]
pub unsafe extern "C" fn CM_ClusterPVS(cluster: c_int) -> *mut byte {
    if cluster < 0 || cluster >= cm.numClusters || cm.vised == 0 {
        return cm.visibility;
    }
    cm.visibility
        .wrapping_offset(cluster.wrapping_mul(cm.clusterBytes) as isize)
}

// AREAPORTALS

#[no_mangle]
pub unsafe extern "C" fn CM_FloodArea_r(area_num: c_int, floodnum: c_int) {
    let area = cm.areas.add(area_num as usize);

    if (*area).floodvalid == cm.floodvalid {
        if (*area).floodnum == floodnum {
            return;
        }
        Com_Error(ERR_DROP, c!("FloodArea_r: reflooded"));
    }

    (*area).floodnum = floodnum;
    (*area).floodvalid = cm.floodvalid;
    let con = cm
        .areaPortals
        .add(area_num.wrapping_mul(cm.numAreas) as usize);
    for i in 0..cm.numAreas {
        if *con.add(i as usize) > 0 {
            CM_FloodArea_r(i, floodnum);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn CM_FloodAreaConnections() {
    // all current floods are now invalid
    cm.floodvalid = cm.floodvalid.wrapping_add(1);
    let mut floodnum = 0;

    for i in 0..cm.numAreas {
        let area = cm.areas.add(i as usize);
        if (*area).floodvalid == cm.floodvalid {
            continue; // already flooded into
        }
        floodnum += 1;
        CM_FloodArea_r(i, floodnum);
    }
}

#[no_mangle]
pub unsafe extern "C" fn CM_AdjustAreaPortalState(area1: c_int, area2: c_int, open: c_int) {
    if area1 < 0 || area2 < 0 {
        return;
    }

    if area1 >= cm.numAreas || area2 >= cm.numAreas {
        Com_Error(ERR_DROP, c!("CM_ChangeAreaPortalState: bad area number"));
    }

    let a12 = cm.areaPortals.add((area1 * cm.numAreas + area2) as usize);
    let a21 = cm.areaPortals.add((area2 * cm.numAreas + area1) as usize);
    if open != 0 {
        *a12 = (*a12).wrapping_add(1);
        *a21 = (*a21).wrapping_add(1);
    } else {
        *a12 = (*a12).wrapping_sub(1);
        *a21 = (*a21).wrapping_sub(1);
        if *a21 < 0 {
            Com_Error(
                ERR_DROP,
                c!("CM_AdjustAreaPortalState: negative reference count"),
            );
        }
    }

    CM_FloodAreaConnections();
}

#[no_mangle]
pub unsafe extern "C" fn CM_AreasConnected(area1: c_int, area2: c_int) -> c_int {
    if (*cm_noAreas).integer != 0 {
        return 1;
    }

    if area1 < 0 || area2 < 0 {
        return 0;
    }

    if area1 >= cm.numAreas || area2 >= cm.numAreas {
        Com_Error(ERR_DROP, c!("area >= cm.numAreas"));
    }

    ((*cm.areas.add(area1 as usize)).floodnum == (*cm.areas.add(area2 as usize)).floodnum) as c_int
}

/// Writes a bit vector of all the areas that are in the same flood as the
/// area parameter. Returns the number of bytes needed to hold all the bits.
///
/// The bits are OR'd in, so you can CM_WriteAreaBits from multiple
/// viewpoints and get the union of all visible areas.
///
/// This is used to cull non-visible entities from snapshots.
#[no_mangle]
pub unsafe extern "C" fn CM_WriteAreaBits(buffer: *mut byte, area: c_int) -> c_int {
    let bytes = (cm.numAreas.wrapping_add(7)) >> 3;

    if (*cm_noAreas).integer != 0 || area == -1 {
        // for debugging, send everything
        write_bytes(
            buffer as *mut c_void as *mut u8,
            255,
            bytes as isize as usize,
        );
    } else {
        let floodnum = (*cm.areas.offset(area as isize)).floodnum;
        for i in 0..cm.numAreas {
            if (*cm.areas.add(i as usize)).floodnum == floodnum || area == -1 {
                *buffer.add((i >> 3) as usize) |= 1 << (i & 7);
            }
        }
    }

    bytes
}

//! tr_world.c: the world and brush model surfaces of a view — PVS marking,
//! frustum culling down the BSP, back-face culling of planar faces,
//! dynamic light culling, and R_inPVS.
//!
//! Found in the C:
//! - R_inPVS indexes the PVS row with the second point's cluster without
//!   checking it: a point in solid or outside the map has cluster -1, and
//!   the C reads `vis[-1]` (before the row CM_ClusterPVS returned). The
//!   port stops there: such a point is not in the PVS (qfalse).
//! - R_AddWorldSurfaces computes `(1 << num_dlights) - 1` with num_dlights
//!   up to 32: an int shift by 32 is undefined; x86 masks the count, so
//!   with 32 dlights the C passes 0 (no dlight lights the world). The port
//!   does the same with wrapping_shl.
//! - R_MarkLeaves indexes refdef.areamask (32 bytes) with a leaf's area
//!   from the BSP unchecked; the port reads the same byte through a raw
//!   pointer (inside `tr` for any area a map can hold).
//! - R_ClusterPVS returns `tr.world->novis` when `tr.world` is NULL (a NULL
//!   dereference); its only caller has already checked tr.world, so the
//!   port keeps the C's shape.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
use crate::shared::*;
use crate::tr_init::{r_drawworld, r_facePlaneCull, r_lockpvs, r_nocull, r_nocurves, r_novis, r_showcluster};
use crate::tr_light::R_DlightBmodel;
use crate::tr_main::Renderer;
use crate::tr_main::{R_AddDrawSurf, R_CullLocalBox, R_CullLocalPointAndRadius, R_CullPointAndRadius};
use crate::tr_model::R_GetModelByHandle;
use q3shared::q_math::{BoxOnPlaneSide, ClearBounds};

/// R_CullTriSurf: returns true if the grid is completely culled away.
unsafe fn R_CullTriSurf(r: &mut Renderer, cv: *mut srfTriangles_t) -> qboolean {
    let boxCull = R_CullLocalBox(r, (*cv).bounds.as_mut_ptr());

    if boxCull == CULL_OUT {
        return qtrue;
    }
    qfalse
}

/// R_CullGrid: returns true if the grid is completely culled away.
unsafe fn R_CullGrid(r: &mut Renderer, cv: *mut srfGridMesh_t) -> qboolean {
    let sphereCull: c_int;
    let boxCull: c_int;

    if r_nocurves.get().integer() != 0 {
        return qtrue;
    }

    if r.tr.currentEntityNum != ENTITYNUM_WORLD {
        sphereCull = R_CullLocalPointAndRadius(r, (*cv).localOrigin.as_mut_ptr(), (*cv).meshRadius);
    } else {
        sphereCull = R_CullPointAndRadius(r, (*cv).localOrigin.as_mut_ptr(), (*cv).meshRadius);
    }

    // check for trivial reject
    if sphereCull == CULL_OUT {
        r.tr.pc.c_sphere_cull_patch_out += 1;
        return qtrue;
    }
    // check bounding box if necessary
    else if sphereCull == CULL_CLIP {
        r.tr.pc.c_sphere_cull_patch_clip += 1;

        boxCull = R_CullLocalBox(r, (*cv).meshBounds.as_mut_ptr());

        if boxCull == CULL_OUT {
            r.tr.pc.c_box_cull_patch_out += 1;
            return qtrue;
        } else if boxCull == CULL_IN {
            r.tr.pc.c_box_cull_patch_in += 1;
        } else {
            r.tr.pc.c_box_cull_patch_clip += 1;
        }
    } else {
        r.tr.pc.c_sphere_cull_patch_in += 1;
    }

    qfalse
}

/// R_CullSurface: tries to back face cull surfaces before they are lighted
/// or added to the sorting list. This will also allow mirrors on both
/// sides of a model without recursion.
unsafe fn R_CullSurface(r: &mut Renderer, surface: *mut surfaceType_t, shader: *mut shader_t) -> qboolean {
    if r_nocull.get().integer() != 0 {
        return qfalse;
    }

    if *surface == SF_GRID {
        return R_CullGrid(r, surface as *mut srfGridMesh_t);
    }

    if *surface == SF_TRIANGLES {
        return R_CullTriSurf(r, surface as *mut srfTriangles_t);
    }

    if *surface != SF_FACE {
        return qfalse;
    }

    if (*shader).cullType == CT_TWO_SIDED {
        return qfalse;
    }

    // face culling
    if r_facePlaneCull.get().integer() == 0 {
        return qfalse;
    }

    let sface = surface as *mut srfSurfaceFace_t;
    let d = DotProduct(&r.tr.or.viewOrigin, &(*sface).plane.normal);

    // don't cull exactly on the plane, because there are levels of rounding
    // through the BSP, ICD, and hardware that may cause pixel gaps if an
    // epsilon isn't allowed here
    if (*shader).cullType == CT_FRONT_SIDED {
        if d < (*sface).plane.dist - 8.0f32 {
            return qtrue;
        }
    } else {
        if d > (*sface).plane.dist + 8.0f32 {
            return qtrue;
        }
    }

    qfalse
}

unsafe fn R_DlightFace(r: &mut Renderer, face: *mut srfSurfaceFace_t, mut dlightBits: c_int) -> c_int {
    for i in 0..r.tr.refdef.num_dlights {
        if dlightBits & (1 << i) == 0 {
            continue;
        }
        let dl = r.tr.refdef.dlights.offset(i as isize);
        let d = DotProduct(&(*dl).origin, &(*face).plane.normal) - (*face).plane.dist;
        if d < -(*dl).radius || d > (*dl).radius {
            // dlight doesn't reach the plane
            dlightBits &= !(1 << i);
        }
    }

    if dlightBits == 0 {
        r.tr.pc.c_dlightSurfacesCulled += 1;
    }

    (*face).dlightBits[0] = dlightBits;
    dlightBits
}

unsafe fn R_DlightGrid(r: &mut Renderer, grid: *mut srfGridMesh_t, mut dlightBits: c_int) -> c_int {
    for i in 0..r.tr.refdef.num_dlights {
        if dlightBits & (1 << i) == 0 {
            continue;
        }
        let dl = r.tr.refdef.dlights.offset(i as isize);
        let mb = &(*grid).meshBounds;
        if (*dl).origin[0] - (*dl).radius > mb[1][0]
            || (*dl).origin[0] + (*dl).radius < mb[0][0]
            || (*dl).origin[1] - (*dl).radius > mb[1][1]
            || (*dl).origin[1] + (*dl).radius < mb[0][1]
            || (*dl).origin[2] - (*dl).radius > mb[1][2]
            || (*dl).origin[2] + (*dl).radius < mb[0][2]
        {
            // dlight doesn't reach the bounds
            dlightBits &= !(1 << i);
        }
    }

    if dlightBits == 0 {
        r.tr.pc.c_dlightSurfacesCulled += 1;
    }

    (*grid).dlightBits[0] = dlightBits;
    dlightBits
}

unsafe fn R_DlightTrisurf(surf: *mut srfTriangles_t, dlightBits: c_int) -> c_int {
    // FIXME: more dlight culling to trisurfs...
    (*surf).dlightBits[0] = dlightBits;
    dlightBits
}

/// R_DlightSurface: the given surface is going to be drawn, and it touches
/// a leaf that is touched by one or more dlights, so try to throw out more
/// dlights if possible.
unsafe fn R_DlightSurface(r: &mut Renderer, surf: *mut msurface_t, mut dlightBits: c_int) -> c_int {
    if *(*surf).data == SF_FACE {
        dlightBits = R_DlightFace(r, (*surf).data as *mut srfSurfaceFace_t, dlightBits);
    } else if *(*surf).data == SF_GRID {
        dlightBits = R_DlightGrid(r, (*surf).data as *mut srfGridMesh_t, dlightBits);
    } else if *(*surf).data == SF_TRIANGLES {
        dlightBits = R_DlightTrisurf((*surf).data as *mut srfTriangles_t, dlightBits);
    } else {
        dlightBits = 0;
    }

    if dlightBits != 0 {
        r.tr.pc.c_dlightSurfaces += 1;
    }

    dlightBits
}

unsafe fn R_AddWorldSurface(r: &mut Renderer, surf: *mut msurface_t, mut dlightBits: c_int) {
    if (*surf).viewCount == r.tr.viewCount {
        return; // already in this view
    }

    (*surf).viewCount = r.tr.viewCount;
    // FIXME: bmodel fog?

    // try to cull before dlighting or adding
    if R_CullSurface(r, (*surf).data, (*surf).shader) != 0 {
        return;
    }

    // check for dlighting
    if dlightBits != 0 {
        dlightBits = R_DlightSurface(r, surf, dlightBits);
        dlightBits = (dlightBits != 0) as c_int;
    }

    R_AddDrawSurf(r, (*surf).data, (*surf).shader, (*surf).fogIndex, dlightBits);
}

/*
=============================================================

    BRUSH MODELS

=============================================================
*/

pub(crate) unsafe fn R_AddBrushModelSurfaces(r: &mut Renderer, ent: *mut trRefEntity_t) {
    let pModel = R_GetModelByHandle(r, (*ent).e.hModel);

    let bmodel = (*pModel).bmodel;

    let clip = R_CullLocalBox(r, (*bmodel).bounds.as_mut_ptr());
    if clip == CULL_OUT {
        return;
    }

    R_DlightBmodel(r, bmodel);

    for i in 0..(*bmodel).numSurfaces {
        R_AddWorldSurface(r, (*bmodel).firstSurface.offset(i as isize), (*r.tr.currentEntity).needDlights as c_int);
    }
}

/*
=============================================================

    WORLD MODEL

=============================================================
*/

unsafe fn R_RecursiveWorldNode(r: &mut Renderer, mut node: *mut mnode_t, mut planeBits: c_int, mut dlightBits: c_int) {
    loop {
        let mut newDlights = [0 as c_int; 2];

        // if the node wasn't marked as potentially visible, exit
        if (*node).visframe != r.tr.visCount {
            return;
        }

        // if the bounding volume is outside the frustum, nothing
        // inside can be visible OPTIMIZE: don't do this all the way to leafs?

        if r_nocull.get().integer() == 0 {
            for (bit, f) in [(1, 0usize), (2, 1), (4, 2), (8, 3)] {
                if planeBits & bit != 0 {
                    let side = BoxOnPlaneSide(
                        (*node).mins.as_mut_ptr(),
                        (*node).maxs.as_mut_ptr(),
                        addr_of_mut!(r.tr.viewParms.frustum[f]),
                    );
                    if side == 2 {
                        return; // culled
                    }
                    if side == 1 {
                        planeBits &= !bit; // all descendants will also be in front
                    }
                }
            }
        }

        if (*node).contents != -1 {
            break;
        }

        // node is just a decision point, so go down both sides
        // since we don't care about sort orders, just go positive to negative

        // determine which dlights are needed
        newDlights[0] = 0;
        newDlights[1] = 0;
        if dlightBits != 0 {
            for i in 0..r.tr.refdef.num_dlights {
                if dlightBits & (1 << i) != 0 {
                    let dl = r.tr.refdef.dlights.offset(i as isize);
                    let dist = DotProduct(&(*dl).origin, &(*(*node).plane).normal) - (*(*node).plane).dist;

                    if dist > -(*dl).radius {
                        newDlights[0] |= 1 << i;
                    }
                    if dist < (*dl).radius {
                        newDlights[1] |= 1 << i;
                    }
                }
            }
        }

        // recurse down the children, front side first
        R_RecursiveWorldNode(r, (*node).children[0], planeBits, newDlights[0]);

        // tail recurse
        node = (*node).children[1];
        dlightBits = newDlights[1];
    }

    {
        // leaf node, so add mark surfaces
        r.tr.pc.c_leafs += 1;

        let vb = &mut r.tr.viewParms.visBounds;
        // add to z buffer bounds
        if (*node).mins[0] < vb[0][0] {
            vb[0][0] = (*node).mins[0];
        }
        if (*node).mins[1] < vb[0][1] {
            vb[0][1] = (*node).mins[1];
        }
        if (*node).mins[2] < vb[0][2] {
            vb[0][2] = (*node).mins[2];
        }

        if (*node).maxs[0] > vb[1][0] {
            vb[1][0] = (*node).maxs[0];
        }
        if (*node).maxs[1] > vb[1][1] {
            vb[1][1] = (*node).maxs[1];
        }
        if (*node).maxs[2] > vb[1][2] {
            vb[1][2] = (*node).maxs[2];
        }

        // add the individual surfaces
        let mut mark = (*node).firstmarksurface;
        let mut c = (*node).nummarksurfaces;
        while c != 0 {
            c = c.wrapping_sub(1);
            // the surface may have already been added if it
            // spans multiple leafs
            let surf = *mark;
            R_AddWorldSurface(r, surf, dlightBits);
            mark = mark.add(1);
        }
    }
}

unsafe fn R_PointInLeaf(r: &mut Renderer, p: *const vec_t) -> *mut mnode_t {
    if r.tr.world.is_null() {
        ri_error!(ERR_DROP, "R_PointInLeaf: bad model");
    }

    let mut node = (*r.tr.world).nodes.as_mut_ptr();
    loop {
        if (*node).contents != -1 {
            break;
        }
        let plane = (*node).plane;
        let d = DotProduct(p, &(*plane).normal) - (*plane).dist;
        if d > 0.0 {
            node = (*node).children[0];
        } else {
            node = (*node).children[1];
        }
    }

    node
}

unsafe fn R_ClusterPVS(r: &mut Renderer, cluster: c_int) -> *const byte {
    if r.tr.world.is_null() || (*r.tr.world).vis.is_null() || cluster < 0 || cluster >= (*r.tr.world).numClusters {
        return (*r.tr.world).novis.as_ptr();
    }

    (*r.tr.world).vis.offset(cluster as isize * (*r.tr.world).clusterBytes as isize)
}

pub(crate) unsafe fn R_inPVS(r: &mut Renderer, p1: *const vec_t, p2: *const vec_t) -> qboolean {
    let mut leaf = R_PointInLeaf(r, p1);
    let vis = CM_ClusterPVS((*leaf).cluster);
    leaf = R_PointInLeaf(r, p2);

    // the C reads vis[-1] for a negative cluster (see the module doc)
    if (*leaf).cluster < 0 {
        return qfalse;
    }
    if *vis.offset(((*leaf).cluster >> 3) as isize) as c_int & (1 << ((*leaf).cluster & 7)) == 0 {
        return qfalse;
    }
    qtrue
}

/// R_MarkLeaves: mark the leaves and nodes that are in the PVS for the
/// current cluster
unsafe fn R_MarkLeaves(r: &mut Renderer) {
    // lockpvs lets designers walk around to determine the
    // extent of the current pvs
    if r_lockpvs.get().integer() != 0 {
        return;
    }

    // current viewcluster
    let mut leaf = R_PointInLeaf(r, r.tr.viewParms.pvsOrigin.as_ptr());
    let mut cluster = (*leaf).cluster;

    // if the cluster is the same and the area visibility matrix
    // hasn't changed, we don't need to mark everything again

    // if r_showcluster was just turned on, remark everything
    if r.tr.viewCluster == cluster && r.tr.refdef.areamaskModified == 0 && !r_showcluster.get().modified() {
        return;
    }

    if r_showcluster.get().modified() || r_showcluster.get().integer() != 0 {
        r_showcluster.get().set_modified(false);
        if r_showcluster.get().integer() != 0 {
            ri_printf!(PRINT_ALL, "cluster:%i  area:%i\n", cluster, (*leaf).area);
        }
    }

    r.tr.visCount += 1;
    r.tr.viewCluster = cluster;

    if r_novis.get().integer() != 0 || r.tr.viewCluster == -1 {
        for i in 0..((*r.tr.world).nodes.len() as c_int) {
            let n = (*r.tr.world).nodes.as_mut_ptr().offset(i as isize);
            if (*n).contents != CONTENTS_SOLID {
                (*n).visframe = r.tr.visCount;
            }
        }
        return;
    }

    let vis = R_ClusterPVS(r, r.tr.viewCluster);

    leaf = (*r.tr.world).nodes.as_mut_ptr();
    for _ in 0..((*r.tr.world).nodes.len() as c_int) {
        cluster = (*leaf).cluster;
        if cluster < 0 || cluster >= (*r.tr.world).numClusters {
            leaf = leaf.add(1);
            continue;
        }

        // check general pvs
        if *vis.offset((cluster >> 3) as isize) as c_int & (1 << (cluster & 7)) == 0 {
            leaf = leaf.add(1);
            continue;
        }

        // check for door connection
        let area = (*leaf).area;
        if *r.tr.refdef.areamask.as_ptr().offset((area >> 3) as isize) as c_int & (1 << (area & 7)) != 0 {
            leaf = leaf.add(1);
            continue; // not visible
        }

        let mut parent = leaf;
        loop {
            if (*parent).visframe == r.tr.visCount {
                break;
            }
            (*parent).visframe = r.tr.visCount;
            parent = (*parent).parent;
            if parent.is_null() {
                break;
            }
        }
        leaf = leaf.add(1);
    }
}

pub(crate) unsafe fn R_AddWorldSurfaces(r: &mut Renderer) {
    if r_drawworld.get().integer() == 0 {
        return;
    }

    if r.tr.refdef.rdflags & RDF_NOWORLDMODEL != 0 {
        return;
    }

    r.tr.currentEntityNum = ENTITYNUM_WORLD;
    r.tr.shiftedEntityNum = r.tr.currentEntityNum << QSORT_ENTITYNUM_SHIFT;

    // determine which leaves are in the PVS / areamask
    R_MarkLeaves(r);

    // clear out the visible min/max
    ClearBounds(r.tr.viewParms.visBounds[0].as_mut_ptr(), r.tr.viewParms.visBounds[1].as_mut_ptr());

    // perform frustum culling and add all the potentially visible surfaces
    if r.tr.refdef.num_dlights > 32 {
        r.tr.refdef.num_dlights = 32;
    }
    // with 32 dlights the C shifts an int by 32 (undefined): x86 masks the
    // count to 0, so (1 << 32) - 1 is 0 and no dlight reaches the world;
    // wrapping_shl masks the same way
    let nodes = (*r.tr.world).nodes.as_mut_ptr();
    R_RecursiveWorldNode(r, nodes, 15, (1 as c_int).wrapping_shl(r.tr.refdef.num_dlights as u32) - 1);
}

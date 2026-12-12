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
//!   from the BSP unchecked; the port treats an area past the mask as open
//!   (the C reads whatever follows the mask in `tr`).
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

/// the world (a map is loaded whenever a view draws it)
#[inline]
fn world(r: &Renderer) -> &world_t {
    r.tr.world.as_ref().unwrap()
}

/// R_CullTriSurf: returns true if the grid is completely culled away.
fn R_CullTriSurf(r: &mut Renderer, bounds: &[vec3_t; 2]) -> qboolean {
    let boxCull = R_CullLocalBox(r, bounds);

    if boxCull == CULL_OUT {
        return qtrue;
    }
    qfalse
}

/// R_CullGrid: returns true if the grid is completely culled away.
fn R_CullGrid(r: &mut Renderer, localOrigin: &vec3_t, meshRadius: f32, meshBounds: &[vec3_t; 2]) -> qboolean {
    let sphereCull: c_int;
    let boxCull: c_int;

    if r_nocurves.get().integer() != 0 {
        return qtrue;
    }

    if r.tr.currentEntityNum != ENTITYNUM_WORLD {
        sphereCull = R_CullLocalPointAndRadius(r, localOrigin, meshRadius);
    } else {
        sphereCull = R_CullPointAndRadius(r, localOrigin, meshRadius);
    }

    // check for trivial reject
    if sphereCull == CULL_OUT {
        r.tr.pc.c_sphere_cull_patch_out += 1;
        return qtrue;
    }
    // check bounding box if necessary
    else if sphereCull == CULL_CLIP {
        r.tr.pc.c_sphere_cull_patch_clip += 1;

        boxCull = R_CullLocalBox(r, meshBounds);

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
fn R_CullSurface(r: &mut Renderer, surf: SurfId) -> qboolean {
    if r_nocull.get().integer() != 0 {
        return qfalse;
    }

    let shader = world(r).surfaces[surf].shader;
    match &world(r).surfaces[surf].data {
        SurfData::Grid(g) => {
            let (o, rad, b) = (g.localOrigin, g.meshRadius, g.meshBounds);
            return R_CullGrid(r, &o, rad, &b);
        }
        SurfData::Triangles(t) => {
            let b = t.bounds;
            return R_CullTriSurf(r, &b);
        }
        SurfData::Face(_) => {}
        _ => return qfalse,
    }

    let cullType = r.tr.shaders[shader].cullType;
    if cullType == CT_TWO_SIDED {
        return qfalse;
    }

    // face culling
    if r_facePlaneCull.get().integer() == 0 {
        return qfalse;
    }

    let SurfData::Face(sface) = &world(r).surfaces[surf].data else { return qfalse };
    let d = DotProduct(&r.tr.or.viewOrigin, &sface.plane.normal);

    // don't cull exactly on the plane, because there are levels of rounding
    // through the BSP, ICD, and hardware that may cause pixel gaps if an
    // epsilon isn't allowed here
    if cullType == CT_FRONT_SIDED {
        if d < sface.plane.dist - 8.0f32 {
            return qtrue;
        }
    } else {
        if d > sface.plane.dist + 8.0f32 {
            return qtrue;
        }
    }

    qfalse
}

fn R_DlightFace(r: &mut Renderer, surf: SurfId, mut dlightBits: c_int) -> c_int {
    let SurfData::Face(face) = &mut r.tr.world.as_mut().unwrap().surfaces[surf].data else { return dlightBits };
    for i in 0..r.tr.refdef.num_dlights {
        if dlightBits & (1 << i) == 0 {
            continue;
        }
        let dl = &r.backEndData.dlights[r.tr.refdef.dlight(i)];
        let d = DotProduct(&dl.origin, &face.plane.normal) - face.plane.dist;
        if d < -dl.radius || d > dl.radius {
            // dlight doesn't reach the plane
            dlightBits &= !(1 << i);
        }
    }

    if dlightBits == 0 {
        r.tr.pc.c_dlightSurfacesCulled += 1;
    }

    face.dlightBits[0] = dlightBits;
    dlightBits
}

fn R_DlightGrid(r: &mut Renderer, surf: SurfId, mut dlightBits: c_int) -> c_int {
    let SurfData::Grid(grid) = &mut r.tr.world.as_mut().unwrap().surfaces[surf].data else { return dlightBits };
    for i in 0..r.tr.refdef.num_dlights {
        if dlightBits & (1 << i) == 0 {
            continue;
        }
        let dl = &r.backEndData.dlights[r.tr.refdef.dlight(i)];
        let mb = &grid.meshBounds;
        if dl.origin[0] - dl.radius > mb[1][0]
            || dl.origin[0] + dl.radius < mb[0][0]
            || dl.origin[1] - dl.radius > mb[1][1]
            || dl.origin[1] + dl.radius < mb[0][1]
            || dl.origin[2] - dl.radius > mb[1][2]
            || dl.origin[2] + dl.radius < mb[0][2]
        {
            // dlight doesn't reach the bounds
            dlightBits &= !(1 << i);
        }
    }

    if dlightBits == 0 {
        r.tr.pc.c_dlightSurfacesCulled += 1;
    }

    grid.dlightBits[0] = dlightBits;
    dlightBits
}

fn R_DlightTrisurf(surf: &mut srfTriangles_t, dlightBits: c_int) -> c_int {
    // FIXME: more dlight culling to trisurfs...
    surf.dlightBits[0] = dlightBits;
    dlightBits
}

/// R_DlightSurface: the given surface is going to be drawn, and it touches
/// a leaf that is touched by one or more dlights, so try to throw out more
/// dlights if possible.
fn R_DlightSurface(r: &mut Renderer, surf: SurfId, mut dlightBits: c_int) -> c_int {
    match &r.tr.world.as_ref().unwrap().surfaces[surf].data {
        SurfData::Face(_) => dlightBits = R_DlightFace(r, surf, dlightBits),
        SurfData::Grid(_) => dlightBits = R_DlightGrid(r, surf, dlightBits),
        SurfData::Triangles(_) => {
            let SurfData::Triangles(t) = &mut r.tr.world.as_mut().unwrap().surfaces[surf].data else { return 0 };
            dlightBits = R_DlightTrisurf(t, dlightBits);
        }
        _ => dlightBits = 0,
    }

    if dlightBits != 0 {
        r.tr.pc.c_dlightSurfaces += 1;
    }

    dlightBits
}

fn R_AddWorldSurface(r: &mut Renderer, surf: SurfId, mut dlightBits: c_int) {
    let viewCount = r.tr.viewCount;
    let s = &mut r.tr.world.as_mut().unwrap().surfaces[surf];
    if s.viewCount == viewCount {
        return; // already in this view
    }

    s.viewCount = viewCount;
    // FIXME: bmodel fog?
    let (shader, fogIndex) = (s.shader, s.fogIndex);

    // try to cull before dlighting or adding
    if R_CullSurface(r, surf) != 0 {
        return;
    }

    // check for dlighting
    if dlightBits != 0 {
        dlightBits = R_DlightSurface(r, surf, dlightBits);
        dlightBits = (dlightBits != 0) as c_int;
    }

    R_AddDrawSurf(r, SurfRef::World(surf), shader, fogIndex, dlightBits);
}

/*
=============================================================

    BRUSH MODELS

=============================================================
*/

pub(crate) fn R_AddBrushModelSurfaces(r: &mut Renderer, ent: EntIdx) {
    let hModel = r.backEndData.entities[ent].e.hModel;
    let pModel = R_GetModelByHandle(r, hModel);

    let bmodel = r.tr.models[pModel].bmodel.unwrap();

    let clip = R_CullLocalBox(r, &bmodel.bounds);
    if clip == CULL_OUT {
        return;
    }

    R_DlightBmodel(r, &bmodel);

    for i in 0..bmodel.numSurfaces {
        let needDlights = r.backEndData.entities[r.tr.currentEntity].needDlights as c_int;
        R_AddWorldSurface(r, bmodel.firstSurface + i as usize, needDlights);
    }
}

/*
=============================================================

    WORLD MODEL

=============================================================
*/

fn R_RecursiveWorldNode(r: &mut Renderer, mut node: NodeId, mut planeBits: c_int, mut dlightBits: c_int) {
    let n = loop {
        let mut newDlights = [0 as c_int; 2];
        let n = world(r).nodes[node];

        // if the node wasn't marked as potentially visible, exit
        if n.visframe != r.tr.visCount {
            return;
        }

        // if the bounding volume is outside the frustum, nothing
        // inside can be visible OPTIMIZE: don't do this all the way to leafs?

        if r_nocull.get().integer() == 0 {
            for (bit, f) in [(1, 0usize), (2, 1), (4, 2), (8, 3)] {
                if planeBits & bit != 0 {
                    let side = BoxOnPlaneSide(&n.mins, &n.maxs, &r.tr.viewParms.frustum[f]);
                    if side == 2 {
                        return; // culled
                    }
                    if side == 1 {
                        planeBits &= !bit; // all descendants will also be in front
                    }
                }
            }
        }

        if n.contents != -1 {
            break n;
        }

        // node is just a decision point, so go down both sides
        // since we don't care about sort orders, just go positive to negative

        // determine which dlights are needed
        newDlights[0] = 0;
        newDlights[1] = 0;
        if dlightBits != 0 {
            let plane = world(r).planes[n.plane];
            for i in 0..r.tr.refdef.num_dlights {
                if dlightBits & (1 << i) != 0 {
                    let dl = &r.backEndData.dlights[r.tr.refdef.dlight(i)];
                    let dist = DotProduct(&dl.origin, &plane.normal) - plane.dist;

                    if dist > -dl.radius {
                        newDlights[0] |= 1 << i;
                    }
                    if dist < dl.radius {
                        newDlights[1] |= 1 << i;
                    }
                }
            }
        }

        // recurse down the children, front side first
        R_RecursiveWorldNode(r, n.children[0], planeBits, newDlights[0]);

        // tail recurse
        node = n.children[1];
        dlightBits = newDlights[1];
    };

    {
        // leaf node, so add mark surfaces
        r.tr.pc.c_leafs += 1;

        let vb = &mut r.tr.viewParms.visBounds;
        // add to z buffer bounds
        if n.mins[0] < vb[0][0] {
            vb[0][0] = n.mins[0];
        }
        if n.mins[1] < vb[0][1] {
            vb[0][1] = n.mins[1];
        }
        if n.mins[2] < vb[0][2] {
            vb[0][2] = n.mins[2];
        }

        if n.maxs[0] > vb[1][0] {
            vb[1][0] = n.maxs[0];
        }
        if n.maxs[1] > vb[1][1] {
            vb[1][1] = n.maxs[1];
        }
        if n.maxs[2] > vb[1][2] {
            vb[1][2] = n.maxs[2];
        }

        // add the individual surfaces
        let mut mark = n.firstmarksurface;
        let mut c = n.nummarksurfaces;
        while c != 0 {
            c = c.wrapping_sub(1);
            // the surface may have already been added if it
            // spans multiple leafs
            let surf = world(r).marksurfaces[mark];
            R_AddWorldSurface(r, surf, dlightBits);
            mark += 1;
        }
    }
}

fn R_PointInLeaf(r: &Renderer, p: &[f32]) -> NodeId {
    let Some(world) = r.tr.world.as_ref() else {
        ri_error!(ERR_DROP, "R_PointInLeaf: bad model");
    };

    let mut node = 0;
    loop {
        let n = &world.nodes[node];
        if n.contents != -1 {
            break;
        }
        let plane = &world.planes[n.plane];
        let d = DotProduct(&first3(p), &plane.normal) - plane.dist;
        if d > 0.0 {
            node = n.children[0];
        } else {
            node = n.children[1];
        }
    }

    node
}

fn R_ClusterPVS(r: &Renderer, cluster: c_int) -> &[byte] {
    let world = world(r);
    if !world.vis || cluster < 0 || cluster >= world.numClusters {
        return &world.novis;
    }

    &world.visData[(cluster as usize * world.clusterBytes as usize)..]
}

pub(crate) fn R_inPVS(r: &Renderer, p1: &vec3_t, p2: &vec3_t) -> qboolean {
    let mut leaf = R_PointInLeaf(r, p1);
    let vis = CM_ClusterPVS(world(r).nodes[leaf].cluster);
    leaf = R_PointInLeaf(r, p2);
    let cluster = world(r).nodes[leaf].cluster;

    // the C reads vis[-1] for a negative cluster (see the module doc)
    if cluster < 0 {
        return qfalse;
    }
    if vis[(cluster >> 3) as usize] as c_int & (1 << (cluster & 7)) == 0 {
        return qfalse;
    }
    qtrue
}

/// R_MarkLeaves: mark the leaves and nodes that are in the PVS for the
/// current cluster
fn R_MarkLeaves(r: &mut Renderer) {
    // lockpvs lets designers walk around to determine the
    // extent of the current pvs
    if r_lockpvs.get().integer() != 0 {
        return;
    }

    // current viewcluster
    let mut leaf = R_PointInLeaf(r, &r.tr.viewParms.pvsOrigin);
    let mut cluster = world(r).nodes[leaf].cluster;

    // if the cluster is the same and the area visibility matrix
    // hasn't changed, we don't need to mark everything again

    // if r_showcluster was just turned on, remark everything
    if r.tr.viewCluster == cluster && r.tr.refdef.areamaskModified == 0 && !r_showcluster.get().modified() {
        return;
    }

    if r_showcluster.get().modified() || r_showcluster.get().integer() != 0 {
        r_showcluster.get().set_modified(false);
        if r_showcluster.get().integer() != 0 {
            ri_printf!(PRINT_ALL, "cluster:%i  area:%i\n", cluster, world(r).nodes[leaf].area);
        }
    }

    r.tr.visCount += 1;
    r.tr.viewCluster = cluster;
    let visCount = r.tr.visCount;

    if r_novis.get().integer() != 0 || r.tr.viewCluster == -1 {
        for n in r.tr.world.as_mut().unwrap().nodes.iter_mut() {
            if n.contents != CONTENTS_SOLID {
                n.visframe = visCount;
            }
        }
        return;
    }

    let vis = R_ClusterPVS(r, r.tr.viewCluster).to_vec();

    let world = r.tr.world.as_mut().unwrap();
    leaf = 0;
    for _ in 0..(world.nodes.len() as c_int) {
        cluster = world.nodes[leaf].cluster;
        if cluster < 0 || cluster >= world.numClusters {
            leaf += 1;
            continue;
        }

        // check general pvs
        if vis[(cluster >> 3) as usize] as c_int & (1 << (cluster & 7)) == 0 {
            leaf += 1;
            continue;
        }

        // check for door connection
        let area = world.nodes[leaf].area;
        let mask = r.tr.refdef.areamask.get((area >> 3) as usize).copied().unwrap_or(0);
        if mask as c_int & (1 << (area & 7)) != 0 {
            leaf += 1;
            continue; // not visible
        }

        let mut parent = leaf;
        loop {
            if world.nodes[parent].visframe == visCount {
                break;
            }
            world.nodes[parent].visframe = visCount;
            match world.nodes[parent].parent {
                Some(p) => parent = p,
                None => break,
            }
        }
        leaf += 1;
    }
}

pub(crate) fn R_AddWorldSurfaces(r: &mut Renderer) {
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
    let [mins, maxs] = &mut r.tr.viewParms.visBounds;
    ClearBounds(mins, maxs);

    // perform frustum culling and add all the potentially visible surfaces
    if r.tr.refdef.num_dlights > 32 {
        r.tr.refdef.num_dlights = 32;
    }
    // with 32 dlights the C shifts an int by 32 (undefined): x86 masks the
    // count to 0, so (1 << 32) - 1 is 0 and no dlight reaches the world;
    // wrapping_shl masks the same way
    R_RecursiveWorldNode(r, 0, 15, (1 as c_int).wrapping_shl(r.tr.refdef.num_dlights as u32) - 1);
}

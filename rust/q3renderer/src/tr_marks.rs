//! tr_marks.c: polygon projection on the world polygons (R_MarkFragments,
//! for decals: bullet marks, shadows, scorches).
//!
//! Found in the C:
//! - R_ChopPolyBehindPlane writes up to two output points per input point
//!   into a 64-entry array, bounded only by refusing inputs of 62 points
//!   or more. Clipping a convex polygon adds at most one point, so the
//!   bound holds for the triangles and faces fed in here; the port also
//!   stops writing at the array's end, which no convex input reaches.
//! - R_AddMarkFragments never checks maxFragments: R_MarkFragments stops
//!   once the count reaches it, but with maxFragments 0 (or negative) the
//!   C writes fragments past the caller's buffer. The port refuses to add
//!   a fragment past maxFragments.
//! - R_MarkFragments with a negative numPoints indexes normals[] and
//!   dists[] at negative positions; the port treats it as 0 (the C's
//!   other reads, `points[0]`, are of the caller's array, as in the C).
//! - R_MarkFragments dereferences tr.world without checking it (with no
//!   world loaded the C crashes); the port returns 0 fragments.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
use crate::shared::*;
use q3shared::q_math::{AddPointToBounds, BoxOnPlaneSide, ClearBounds, VectorNormalize2};

const MAX_VERTS_ON_POLY: usize = 64;

const MARKER_OFFSET: c_int = 0; // 1

const SIDE_FRONT: c_int = 0;
const SIDE_BACK: c_int = 1;
const SIDE_ON: c_int = 2;

type ClipPoly = [vec3_t; MAX_VERTS_ON_POLY];

/// R_ChopPolyBehindPlane: out must have space for two more vertexes than in
fn R_ChopPolyBehindPlane(
    numInPoints: c_int,
    inPoints: &ClipPoly,
    numOutPoints: &mut c_int,
    outPoints: &mut ClipPoly,
    normal: &vec3_t,
    dist: vec_t,
    epsilon: vec_t,
) {
    let mut dists = [0f32; MAX_VERTS_ON_POLY + 4];
    let mut sides = [0 as c_int; MAX_VERTS_ON_POLY + 4];
    let mut counts = [0 as c_int; 3];
    let mut dot: f32;

    // don't clip if it might overflow
    if numInPoints >= MAX_VERTS_ON_POLY as c_int - 2 {
        *numOutPoints = 0;
        return;
    }

    counts[0] = 0;
    counts[1] = 0;
    counts[2] = 0;

    // determine sides for each point
    let mut i: usize = 0;
    while (i as c_int) < numInPoints {
        dot = DotProduct(&inPoints[i], normal);
        dot -= dist;
        dists[i] = dot;
        if dot > epsilon {
            sides[i] = SIDE_FRONT;
        } else if dot < -epsilon {
            sides[i] = SIDE_BACK;
        } else {
            sides[i] = SIDE_ON;
        }
        counts[sides[i] as usize] += 1;
        i += 1;
    }
    sides[i] = sides[0];
    dists[i] = dists[0];

    *numOutPoints = 0;

    if counts[0] == 0 {
        return;
    }
    if counts[1] == 0 {
        *numOutPoints = numInPoints;
        outPoints[..numInPoints as usize].copy_from_slice(&inPoints[..numInPoints as usize]);
        return;
    }

    for i in 0..numInPoints as usize {
        let p1 = inPoints[i];
        // the bound the C does not check (see the module doc)
        if *numOutPoints as usize >= MAX_VERTS_ON_POLY {
            return;
        }
        let mut clip = *numOutPoints as usize;

        if sides[i] == SIDE_ON {
            VectorCopy(&p1, &mut outPoints[clip]);
            *numOutPoints += 1;
            continue;
        }

        if sides[i] == SIDE_FRONT {
            VectorCopy(&p1, &mut outPoints[clip]);
            *numOutPoints += 1;
            if *numOutPoints as usize >= MAX_VERTS_ON_POLY {
                return;
            }
            clip = *numOutPoints as usize;
        }

        if sides[i + 1] == SIDE_ON || sides[i + 1] == sides[i] {
            continue;
        }

        // generate a split point
        let p2 = inPoints[(i + 1) % numInPoints as usize];

        let d = dists[i] - dists[i + 1];
        if d == 0.0 {
            dot = 0.0;
        } else {
            dot = dists[i] / d;
        }

        // clip xyz

        for j in 0..3 {
            outPoints[clip][j] = p1[j] + dot * (p2[j] - p1[j]);
        }

        *numOutPoints += 1;
    }
}

/// R_BoxSurfaces_r: the world surfaces (up to `listsize`) in the leafs the
/// box touches, appended to `list` once each
pub(crate) fn R_BoxSurfaces_r(
    world: &mut world_t,
    shaders: &[shader_t],
    viewCount: c_int,
    mut node: NodeId,
    mins: &vec3_t,
    maxs: &vec3_t,
    list: &mut Vec<SurfId>,
    listsize: usize,
    dir: &vec3_t,
) {
    let mut s: c_int;

    // do the tail recursion in a loop
    while world.nodes[node].contents == -1 {
        s = BoxOnPlaneSide(mins, maxs, &world.planes[world.nodes[node].plane]);
        if s == 1 {
            node = world.nodes[node].children[0];
        } else if s == 2 {
            node = world.nodes[node].children[1];
        } else {
            let child = world.nodes[node].children[0];
            R_BoxSurfaces_r(world, shaders, viewCount, child, mins, maxs, list, listsize, dir);
            node = world.nodes[node].children[1];
        }
    }

    // add the individual surfaces
    let mut mark = world.nodes[node].firstmarksurface;
    let mut c = world.nodes[node].nummarksurfaces;
    while c != 0 {
        c = c.wrapping_sub(1);
        //
        if list.len() >= listsize {
            break;
        }
        //
        let surf = world.marksurfaces[mark];
        let shader = &shaders[world.surfaces[surf].shader];
        // check if the surface has NOIMPACT or NOMARKS set
        if (shader.surfaceFlags & (SURF_NOIMPACT | SURF_NOMARKS)) != 0 || (shader.contentFlags & CONTENTS_FOG) != 0 {
            world.surfaces[surf].viewCount = viewCount;
        }
        // extra check for surfaces to avoid list overflows
        else if let SurfData::Face(face) = &world.surfaces[surf].data {
            // the face plane should go through the box
            s = BoxOnPlaneSide(mins, maxs, &face.plane);
            if s == 1 || s == 2 {
                world.surfaces[surf].viewCount = viewCount;
            } else if (DotProduct(&face.plane.normal, dir) as f64) > -0.5 {
                // don't add faces that make sharp angles with the projection direction
                world.surfaces[surf].viewCount = viewCount;
            }
        } else if !matches!(world.surfaces[surf].data, SurfData::Grid(_)) {
            world.surfaces[surf].viewCount = viewCount;
        }
        // check the viewCount because the surface may have
        // already been added if it spans multiple leafs
        if world.surfaces[surf].viewCount != viewCount {
            world.surfaces[surf].viewCount = viewCount;
            list.push(surf);
        }
        mark += 1;
    }
}

pub(crate) fn R_AddMarkFragments(
    mut numClipPoints: c_int,
    clipPoints: &mut [ClipPoly; 2],
    normals: &[vec3_t],
    dists: &[f32],
    pointBuffer: &mut [vec3_t],
    fragmentBuffer: &mut [markFragment_t],
    returnedPoints: &mut c_int,
    returnedFragments: &mut c_int,
) {
    let maxPoints = pointBuffer.len() as c_int;
    let maxFragments = fragmentBuffer.len() as c_int;
    // chop the surface by all the bounding planes of the to be projected polygon
    let mut pingPong: usize = 0;

    for i in 0..normals.len() {
        let (a, b) = clipPoints.split_at_mut(1);
        let (src, dst) = if pingPong == 0 { (&a[0], &mut b[0]) } else { (&b[0], &mut a[0]) };
        R_ChopPolyBehindPlane(numClipPoints, src, &mut numClipPoints, dst, &normals[i], dists[i], 0.5);
        pingPong ^= 1;
        if numClipPoints == 0 {
            break;
        }
    }
    // completely clipped away?
    if numClipPoints == 0 {
        return;
    }

    // add this fragment to the returned list
    if numClipPoints + *returnedPoints > maxPoints {
        return; // not enough space for this polygon
    }
    // the bound the C does not check (see the module doc)
    if *returnedFragments >= maxFragments {
        return;
    }

    let mf = &mut fragmentBuffer[*returnedFragments as usize];
    mf.firstPoint = *returnedPoints;
    mf.numPoints = numClipPoints;
    pointBuffer[*returnedPoints as usize..(*returnedPoints + numClipPoints) as usize]
        .copy_from_slice(&clipPoints[pingPong][..numClipPoints as usize]);

    *returnedPoints += numClipPoints;
    *returnedFragments += 1;
}

/// R_MarkFragments: projects the polygon `points` along `projection` onto
/// the world; the fragments' points go to `pointBuffer` and the fragments
/// to `fragmentBuffer` (their lengths are the C's maxPoints and
/// maxFragments)
pub(crate) fn R_MarkFragments(
    r: &mut Renderer,
    points: &[vec3_t],
    projection: &vec3_t,
    pointBuffer: &mut [vec3_t],
    fragmentBuffer: &mut [markFragment_t],
) -> c_int {
    let mut surfaces: Vec<SurfId> = Vec::with_capacity(64);
    let mut mins = [0f32; 3];
    let mut maxs = [0f32; 3];
    let mut returnedFragments: c_int;
    let mut returnedPoints: c_int;
    let mut normals = [[0f32; 3]; MAX_VERTS_ON_POLY + 2];
    let mut dists = [0f32; MAX_VERTS_ON_POLY + 2];
    let mut clipPoints = [[[0f32; 3]; MAX_VERTS_ON_POLY]; 2];
    let mut numClipPoints: c_int;
    let mut normal = [0f32; 3];
    let mut projectionDir = [0f32; 3];
    let mut v1 = [0f32; 3];
    let mut v2 = [0f32; 3];
    let maxFragments = fragmentBuffer.len() as c_int;

    // with no world the C dereferences NULL (see the module doc)
    // (and with no points it reads points[0] of the caller's array)
    if r.tr.world.is_none() || points.is_empty() {
        return 0;
    }

    //increment view count for double check prevention
    r.tr.viewCount += 1;

    //
    VectorNormalize2(projection, &mut projectionDir);
    // find all the brushes that are to be considered
    ClearBounds(&mut mins, &mut maxs);
    for p in points {
        let mut temp = [0f32; 3];

        AddPointToBounds(p, &mut mins, &mut maxs);
        VectorAdd(p, projection, &mut temp);
        AddPointToBounds(&temp, &mut mins, &mut maxs);
        // make sure we get all the leafs (also the one(s) in front of the hit surface)
        VectorMA(p, -20.0f32, &projectionDir, &mut temp);
        AddPointToBounds(&temp, &mut mins, &mut maxs);
    }

    let np = points.len().min(MAX_VERTS_ON_POLY);
    // create the bounding planes for the to be projected polygon
    for i in 0..np {
        VectorSubtract(&points[(i + 1) % np], &points[i], &mut v1);
        VectorAdd(&points[i], projection, &mut v2);
        let t = v2;
        VectorSubtract(&points[i], &t, &mut v2);
        CrossProduct(&v1, &v2, &mut normals[i]);
        VectorNormalizeFast(&mut normals[i]);
        dists[i] = DotProduct(&normals[i], &points[i]);
    }
    // add near and far clipping planes for projection
    VectorCopy(&projectionDir, &mut normals[np]);
    dists[np] = DotProduct(&normals[np], &points[0]) - 32.0f32;
    VectorCopy(&projectionDir, &mut normals[np + 1]);
    VectorInverse(&mut normals[np + 1]);
    dists[np + 1] = DotProduct(&normals[np + 1], &points[0]) - 20.0f32;
    let numPlanes = np + 2;
    let normals = &normals[..numPlanes];
    let dists = &dists[..numPlanes];

    let viewCount = r.tr.viewCount;
    let world = r.tr.world.as_deref_mut().unwrap();
    R_BoxSurfaces_r(world, &r.tr.shaders, viewCount, 0, &mins, &maxs, &mut surfaces, 64, &projectionDir);
    let world = r.tr.world.as_deref().unwrap();
    //assert(numsurfaces <= 64);
    //assert(numsurfaces != 64);

    returnedPoints = 0;
    returnedFragments = 0;

    for &sid in &surfaces {
        match &world.surfaces[sid].data {
            SurfData::Grid(cv) => {
                for m in 0..cv.height - 1 {
                    for n in 0..cv.width - 1 {
                        // We triangulate the grid and chop all triangles within
                        // the bounding planes of the to be projected polygon.
                        // LOD is not taken into account, not such a big deal though.
                        //
                        // To avoid issues when LOD applied to "hollow curves" (like
                        // the ones around many jump pads) we now just add a 2 unit
                        // offset to the triangle vertices.
                        // The offset is added in the vertex normal vector direction
                        // so all triangles will still fit together.
                        // The 2 unit offset should avoid pretty much all LOD problems.

                        numClipPoints = 3;

                        let w = cv.width as usize;
                        let i0 = m as usize * w + n as usize;
                        let dv = &cv.verts[i0];
                        let dvw = &cv.verts[i0 + w];
                        let dv1 = &cv.verts[i0 + 1];
                        let dvw1 = &cv.verts[i0 + w + 1];
                        let off = MARKER_OFFSET as f32;

                        let cp = &mut clipPoints[0];
                        VectorCopy(&dv.xyz, &mut cp[0]);
                        let t = cp[0];
                        VectorMA(&t, off, &dv.normal, &mut cp[0]);
                        VectorCopy(&dvw.xyz, &mut cp[1]);
                        let t = cp[1];
                        VectorMA(&t, off, &dvw.normal, &mut cp[1]);
                        VectorCopy(&dv1.xyz, &mut cp[2]);
                        let t = cp[2];
                        VectorMA(&t, off, &dv1.normal, &mut cp[2]);
                        // check the normal of this triangle
                        VectorSubtract(&cp[0], &cp[1], &mut v1);
                        VectorSubtract(&cp[2], &cp[1], &mut v2);
                        CrossProduct(&v1, &v2, &mut normal);
                        VectorNormalizeFast(&mut normal);
                        if (DotProduct(&normal, &projectionDir) as f64) < -0.1 {
                            // add the fragments of this triangle
                            R_AddMarkFragments(
                                numClipPoints,
                                &mut clipPoints,
                                normals,
                                dists,
                                pointBuffer,
                                fragmentBuffer,
                                &mut returnedPoints,
                                &mut returnedFragments,
                            );

                            if returnedFragments == maxFragments {
                                return returnedFragments; // not enough space for more fragments
                            }
                        }

                        let cp = &mut clipPoints[0];
                        VectorCopy(&dv1.xyz, &mut cp[0]);
                        let t = cp[0];
                        VectorMA(&t, off, &dv1.normal, &mut cp[0]);
                        VectorCopy(&dvw.xyz, &mut cp[1]);
                        let t = cp[1];
                        VectorMA(&t, off, &dvw.normal, &mut cp[1]);
                        VectorCopy(&dvw1.xyz, &mut cp[2]);
                        let t = cp[2];
                        VectorMA(&t, off, &dvw1.normal, &mut cp[2]);
                        // check the normal of this triangle
                        VectorSubtract(&cp[0], &cp[1], &mut v1);
                        VectorSubtract(&cp[2], &cp[1], &mut v2);
                        CrossProduct(&v1, &v2, &mut normal);
                        VectorNormalizeFast(&mut normal);
                        if (DotProduct(&normal, &projectionDir) as f64) < -0.05 {
                            // add the fragments of this triangle
                            R_AddMarkFragments(
                                numClipPoints,
                                &mut clipPoints,
                                normals,
                                dists,
                                pointBuffer,
                                fragmentBuffer,
                                &mut returnedPoints,
                                &mut returnedFragments,
                            );

                            if returnedFragments == maxFragments {
                                return returnedFragments; // not enough space for more fragments
                            }
                        }
                    }
                }
            }
            SurfData::Face(surf) => {
                // check the normal of this face
                if (DotProduct(&surf.plane.normal, &projectionDir) as f64) > -0.5 {
                    continue;
                }

                for tri in surf.indices.chunks_exact(3) {
                    for j in 0..3 {
                        let v = &surf.points[tri[j] as usize];
                        VectorMA(&first3(v), MARKER_OFFSET as f32, &surf.plane.normal, &mut clipPoints[0][j]);
                    }
                    // add the fragments of this face
                    R_AddMarkFragments(
                        3,
                        &mut clipPoints,
                        normals,
                        dists,
                        pointBuffer,
                        fragmentBuffer,
                        &mut returnedPoints,
                        &mut returnedFragments,
                    );
                    if returnedFragments == maxFragments {
                        return returnedFragments; // not enough space for more fragments
                    }
                }
            }
            // ignore all other world surfaces
            // might be cool to also project polygons on a triangle soup
            // however this will probably create huge amounts of extra polys
            // even more than the projection onto curves
            _ => {}
        }
    }
    returnedFragments
}

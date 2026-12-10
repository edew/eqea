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
use crate::tr_main::Renderer;

use q3shared::q_math::{AddPointToBounds, BoxOnPlaneSide, ClearBounds, VectorNormalize2};

const MAX_VERTS_ON_POLY: usize = 64;

const MARKER_OFFSET: c_int = 0; // 1

const SIDE_FRONT: c_int = 0;
const SIDE_BACK: c_int = 1;
const SIDE_ON: c_int = 2;

/// R_ChopPolyBehindPlane: out must have space for two more vertexes than in
unsafe fn R_ChopPolyBehindPlane(
    numInPoints: c_int,
    inPoints: *mut vec3_t,
    numOutPoints: *mut c_int,
    outPoints: *mut vec3_t,
    normal: *mut vec_t,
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
        dot = DotProduct(inPoints.add(i) as *mut f32, normal);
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
        Com_Memcpy(
            outPoints as *mut c_void,
            inPoints as *const c_void,
            numInPoints as usize * size_of::<vec3_t>(),
        );
        return;
    }

    for i in 0..numInPoints as usize {
        let p1 = inPoints.add(i) as *mut f32;
        // the bound the C does not check (see the module doc)
        if *numOutPoints as usize >= MAX_VERTS_ON_POLY {
            return;
        }
        let mut clip = outPoints.add(*numOutPoints as usize) as *mut f32;

        if sides[i] == SIDE_ON {
            VectorCopy(p1, clip);
            *numOutPoints += 1;
            continue;
        }

        if sides[i] == SIDE_FRONT {
            VectorCopy(p1, clip);
            *numOutPoints += 1;
            if *numOutPoints as usize >= MAX_VERTS_ON_POLY {
                return;
            }
            clip = outPoints.add(*numOutPoints as usize) as *mut f32;
        }

        if sides[i + 1] == SIDE_ON || sides[i + 1] == sides[i] {
            continue;
        }

        // generate a split point
        let p2 = inPoints.add((i + 1) % numInPoints as usize) as *mut f32;

        let d = dists[i] - dists[i + 1];
        if d == 0.0 {
            dot = 0.0;
        } else {
            dot = dists[i] / d;
        }

        // clip xyz

        for j in 0..3 {
            *clip.add(j) = *p1.add(j) + dot * (*p2.add(j) - *p1.add(j));
        }

        *numOutPoints += 1;
    }
}

pub(crate) unsafe fn R_BoxSurfaces_r(
    r: &mut Renderer,
    mut node: *mut mnode_t,
    mins: *mut vec_t,
    maxs: *mut vec_t,
    list: *mut *mut surfaceType_t,
    listsize: c_int,
    listlength: *mut c_int,
    dir: *mut vec_t,
) {
    let mut s: c_int;

    // do the tail recursion in a loop
    while (*node).contents == -1 {
        s = BoxOnPlaneSide(mins, maxs, (*node).plane);
        if s == 1 {
            node = (*node).children[0];
        } else if s == 2 {
            node = (*node).children[1];
        } else {
            R_BoxSurfaces_r(r, (*node).children[0], mins, maxs, list, listsize, listlength, dir);
            node = (*node).children[1];
        }
    }

    // add the individual surfaces
    let mut mark = (*node).firstmarksurface;
    let mut c = (*node).nummarksurfaces;
    while c != 0 {
        c = c.wrapping_sub(1);
        //
        if *listlength >= listsize {
            break;
        }
        //
        let surf = *mark;
        // check if the surface has NOIMPACT or NOMARKS set
        if ((*(*surf).shader).surfaceFlags & (SURF_NOIMPACT | SURF_NOMARKS)) != 0
            || ((*(*surf).shader).contentFlags & CONTENTS_FOG) != 0
        {
            (*surf).viewCount = r.tr.viewCount;
        }
        // extra check for surfaces to avoid list overflows
        else if *(*surf).data == SF_FACE {
            // the face plane should go through the box
            let face = (*surf).data as *mut srfSurfaceFace_t;
            s = BoxOnPlaneSide(mins, maxs, addr_of_mut!((*face).plane));
            if s == 1 || s == 2 {
                (*surf).viewCount = r.tr.viewCount;
            } else if (DotProduct(&(*face).plane.normal, dir) as f64) > -0.5 {
                // don't add faces that make sharp angles with the projection direction
                (*surf).viewCount = r.tr.viewCount;
            }
        } else if *(*surf).data != SF_GRID {
            (*surf).viewCount = r.tr.viewCount;
        }
        // check the viewCount because the surface may have
        // already been added if it spans multiple leafs
        if (*surf).viewCount != r.tr.viewCount {
            (*surf).viewCount = r.tr.viewCount;
            *list.offset(*listlength as isize) = (*surf).data;
            *listlength += 1;
        }
        mark = mark.add(1);
    }
}

pub(crate) unsafe fn R_AddMarkFragments(
    mut numClipPoints: c_int,
    clipPoints: *mut [vec3_t; MAX_VERTS_ON_POLY],
    numPlanes: c_int,
    normals: *mut vec3_t,
    dists: *mut f32,
    maxPoints: c_int,
    pointBuffer: *mut vec_t,
    maxFragments: c_int,
    fragmentBuffer: *mut markFragment_t,
    returnedPoints: *mut c_int,
    returnedFragments: *mut c_int,
    _mins: *mut vec_t,
    _maxs: *mut vec_t,
) {
    // chop the surface by all the bounding planes of the to be projected polygon
    let mut pingPong: usize = 0;

    for i in 0..numPlanes as usize {
        R_ChopPolyBehindPlane(
            numClipPoints,
            (*clipPoints.add(pingPong)).as_mut_ptr(),
            &mut numClipPoints,
            (*clipPoints.add(1 - pingPong)).as_mut_ptr(),
            (*normals.add(i)).as_mut_ptr(),
            *dists.add(i),
            0.5,
        );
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

    let mf = fragmentBuffer.offset(*returnedFragments as isize);
    (*mf).firstPoint = *returnedPoints;
    (*mf).numPoints = numClipPoints;
    Com_Memcpy(
        pointBuffer.offset(*returnedPoints as isize * 3) as *mut c_void,
        (*clipPoints.add(pingPong)).as_ptr() as *const c_void,
        numClipPoints as usize * size_of::<vec3_t>(),
    );

    *returnedPoints += numClipPoints;
    *returnedFragments += 1;
}

pub(crate) unsafe fn R_MarkFragments(
    r: &mut Renderer,
    mut numPoints: c_int,
    points: *const vec3_t,
    projection: *const vec_t,
    maxPoints: c_int,
    pointBuffer: *mut vec_t,
    maxFragments: c_int,
    fragmentBuffer: *mut markFragment_t,
) -> c_int {
    let mut surfaces: [*mut surfaceType_t; 64] = [null_mut(); 64];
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

    // with no world the C dereferences NULL (see the module doc)
    if r.tr.world.is_null() {
        return 0;
    }

    //increment view count for double check prevention
    r.tr.viewCount += 1;

    let pt = |i: usize| points.add(i) as *mut f32;

    //
    VectorNormalize2(projection, projectionDir.as_mut_ptr());
    // find all the brushes that are to be considered
    ClearBounds(mins.as_mut_ptr(), maxs.as_mut_ptr());
    for i in 0..numPoints.max(0) as usize {
        let mut temp = [0f32; 3];

        AddPointToBounds(pt(i), mins.as_mut_ptr(), maxs.as_mut_ptr());
        VectorAdd(pt(i), projection, &mut temp);
        AddPointToBounds(temp.as_ptr(), mins.as_mut_ptr(), maxs.as_mut_ptr());
        // make sure we get all the leafs (also the one(s) in front of the hit surface)
        VectorMA(pt(i), -20.0f32, &projectionDir, &mut temp);
        AddPointToBounds(temp.as_ptr(), mins.as_mut_ptr(), maxs.as_mut_ptr());
    }

    if numPoints > MAX_VERTS_ON_POLY as c_int {
        numPoints = MAX_VERTS_ON_POLY as c_int;
    }
    // the C indexes normals[numPoints] with a negative count (module doc)
    if numPoints < 0 {
        numPoints = 0;
    }
    let np = numPoints as usize;
    // create the bounding planes for the to be projected polygon
    for i in 0..np {
        VectorSubtract(pt((i + 1) % np), pt(i), &mut v1);
        VectorAdd(pt(i), projection, &mut v2);
        VectorSubtract(pt(i), v2.as_mut_ptr(), v2.as_mut_ptr());
        CrossProduct(&v1, &v2, &mut normals[i]);
        VectorNormalizeFast(&mut normals[i]);
        dists[i] = DotProduct(&normals[i], pt(i));
    }
    // add near and far clipping planes for projection
    VectorCopy(&projectionDir, &mut normals[np]);
    dists[np] = DotProduct(&normals[np], pt(0)) - 32.0f32;
    VectorCopy(&projectionDir, &mut normals[np + 1]);
    VectorInverse(&mut normals[np + 1]);
    dists[np + 1] = DotProduct(&normals[np + 1], pt(0)) - 20.0f32;
    let numPlanes = numPoints + 2;

    let mut numsurfaces: c_int = 0;
    R_BoxSurfaces_r(
        r,
        (*r.tr.world).nodes,
        mins.as_mut_ptr(),
        maxs.as_mut_ptr(),
        surfaces.as_mut_ptr(),
        64,
        &mut numsurfaces,
        projectionDir.as_mut_ptr(),
    );
    //assert(numsurfaces <= 64);
    //assert(numsurfaces != 64);

    returnedPoints = 0;
    returnedFragments = 0;

    for i in 0..numsurfaces as usize {
        if *surfaces[i] == SF_GRID {
            let cv = surfaces[i] as *mut srfGridMesh_t;
            for m in 0..(*cv).height - 1 {
                for n in 0..(*cv).width - 1 {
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

                    let w = (*cv).width as isize;
                    let dv = (*cv).verts.as_mut_ptr().offset(m as isize * w + n as isize);
                    let cp = &mut clipPoints[0];
                    let off = MARKER_OFFSET as f32;

                    VectorCopy(&(*dv).xyz, &mut cp[0]);
                    VectorMA(cp[0].as_mut_ptr(), off, &(*dv).normal, cp[0].as_mut_ptr());
                    VectorCopy(&(*dv.offset(w)).xyz, &mut cp[1]);
                    VectorMA(cp[1].as_mut_ptr(), off, &(*dv.offset(w)).normal, cp[1].as_mut_ptr());
                    VectorCopy(&(*dv.add(1)).xyz, &mut cp[2]);
                    VectorMA(cp[2].as_mut_ptr(), off, &(*dv.add(1)).normal, cp[2].as_mut_ptr());
                    // check the normal of this triangle
                    VectorSubtract(&cp[0], &cp[1], &mut v1);
                    VectorSubtract(&cp[2], &cp[1], &mut v2);
                    CrossProduct(&v1, &v2, &mut normal);
                    VectorNormalizeFast(&mut normal);
                    if (DotProduct(&normal, &projectionDir) as f64) < -0.1 {
                        // add the fragments of this triangle
                        R_AddMarkFragments(
                            numClipPoints,
                            clipPoints.as_mut_ptr(),
                            numPlanes,
                            normals.as_mut_ptr(),
                            dists.as_mut_ptr(),
                            maxPoints,
                            pointBuffer,
                            maxFragments,
                            fragmentBuffer,
                            &mut returnedPoints,
                            &mut returnedFragments,
                            mins.as_mut_ptr(),
                            maxs.as_mut_ptr(),
                        );

                        if returnedFragments == maxFragments {
                            return returnedFragments; // not enough space for more fragments
                        }
                    }

                    let cp = &mut clipPoints[0];
                    VectorCopy(&(*dv.add(1)).xyz, &mut cp[0]);
                    VectorMA(cp[0].as_mut_ptr(), off, &(*dv.add(1)).normal, cp[0].as_mut_ptr());
                    VectorCopy(&(*dv.offset(w)).xyz, &mut cp[1]);
                    VectorMA(cp[1].as_mut_ptr(), off, &(*dv.offset(w)).normal, cp[1].as_mut_ptr());
                    VectorCopy(&(*dv.offset(w + 1)).xyz, &mut cp[2]);
                    VectorMA(cp[2].as_mut_ptr(), off, &(*dv.offset(w + 1)).normal, cp[2].as_mut_ptr());
                    // check the normal of this triangle
                    VectorSubtract(&cp[0], &cp[1], &mut v1);
                    VectorSubtract(&cp[2], &cp[1], &mut v2);
                    CrossProduct(&v1, &v2, &mut normal);
                    VectorNormalizeFast(&mut normal);
                    if (DotProduct(&normal, &projectionDir) as f64) < -0.05 {
                        // add the fragments of this triangle
                        R_AddMarkFragments(
                            numClipPoints,
                            clipPoints.as_mut_ptr(),
                            numPlanes,
                            normals.as_mut_ptr(),
                            dists.as_mut_ptr(),
                            maxPoints,
                            pointBuffer,
                            maxFragments,
                            fragmentBuffer,
                            &mut returnedPoints,
                            &mut returnedFragments,
                            mins.as_mut_ptr(),
                            maxs.as_mut_ptr(),
                        );

                        if returnedFragments == maxFragments {
                            return returnedFragments; // not enough space for more fragments
                        }
                    }
                }
            }
        } else if *surfaces[i] == SF_FACE {
            let surf = surfaces[i] as *mut srfSurfaceFace_t;
            // check the normal of this face
            if (DotProduct(&(*surf).plane.normal, &projectionDir) as f64) > -0.5 {
                continue;
            }

            let indexes = (surf as *mut byte).offset((*surf).ofsIndices as isize) as *mut c_int;
            let mut k: c_int = 0;
            while k < (*surf).numIndices {
                for j in 0..3 {
                    let v = ((*surf).points.as_mut_ptr() as *mut f32)
                        .offset(VERTEXSIZE as isize * *indexes.offset((k + j) as isize) as isize);
                    VectorMA(v, MARKER_OFFSET as f32, &(*surf).plane.normal, &mut clipPoints[0][j as usize]);
                }
                // add the fragments of this face
                R_AddMarkFragments(
                    3,
                    clipPoints.as_mut_ptr(),
                    numPlanes,
                    normals.as_mut_ptr(),
                    dists.as_mut_ptr(),
                    maxPoints,
                    pointBuffer,
                    maxFragments,
                    fragmentBuffer,
                    &mut returnedPoints,
                    &mut returnedFragments,
                    mins.as_mut_ptr(),
                    maxs.as_mut_ptr(),
                );
                if returnedFragments == maxFragments {
                    return returnedFragments; // not enough space for more fragments
                }
                k += 3;
            }
            continue;
        } else {
            // ignore all other world surfaces
            // might be cool to also project polygons on a triangle soup
            // however this will probably create huge amounts of extra polys
            // even more than the projection onto curves
            continue;
        }
    }
    returnedFragments
}

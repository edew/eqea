//! tr_main.c: main control flow for each frame — culling, the view and
//! projection set-up, portals and mirrors, the draw surface sort
//! (qsortFast) and R_RenderView. Defines the renderer's globals `tr` and
//! `ri`.
//!
//! Found in the C: nothing undefined on the paths the port keeps. (The
//! upstream SWAP_DRAW_SURF swapped two ints; this tree's C, which the port
//! follows, swaps whole drawSurf_t, 16 bytes on x86-64.)
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
use crate::shared::*;
use crate::tr_animation::R_AddAnimSurfaces;
use crate::tr_backend::{GL_Bind, GL_Cull, GL_State};
use crate::tr_cmds::{R_AddDrawSurfCmd, R_SyncRenderThread};
use crate::tr_init::{
    r_debugSurface, r_drawentities, r_fastsky, r_nocull, r_noportals, r_portalOnly, r_znear,
};
use crate::tr_mesh::R_AddMD3Surfaces;
use crate::tr_model::R_GetModelByHandle;
use crate::tr_scene::R_AddPolygonSurfaces;
use crate::tr_shade::{RB_BeginSurface, tess};
use crate::tr_shader::R_GetShaderByHandle;
use crate::tr_surface::rb_surfaceTable;
use crate::tr_world::{R_AddBrushModelSurfaces, R_AddWorldSurfaces};
use q3shared::q_math::{AxisCopy, PerpendicularVector, PlaneFromPoints, RotatePointAroundVector, vec3_origin};

#[no_mangle]
pub static mut tr: trGlobals_t = unsafe { zeroed() };

static s_flipMatrix: [f32; 16] = [
    // convert from our coordinate system (looking down X)
    // to OpenGL's coordinate system (looking down -Z)
    0.0, 0.0, -1.0, 0.0, //
    -1.0, 0.0, 0.0, 0.0, //
    0.0, 1.0, 0.0, 0.0, //
    0.0, 0.0, 0.0, 1.0,
];

#[no_mangle]
pub static mut ri: refimport_t = unsafe { zeroed() };

// entities that will have procedurally generated surfaces will just
// point at this for their sorting surface
pub(crate) static mut entitySurface: surfaceType_t = SF_ENTITY;

/// R_CullLocalBox: returns CULL_IN, CULL_CLIP, or CULL_OUT
#[no_mangle]
pub unsafe extern "C" fn R_CullLocalBox(bounds: *mut vec3_t) -> c_int {
    let mut transformed = [[0f32; 3]; 8];
    let mut dists = [0f32; 8];
    let mut v = [0f32; 3];

    if (*r_nocull).integer != 0 {
        return CULL_CLIP;
    }

    // transform into world space
    for i in 0..8usize {
        v[0] = (*bounds.add(i & 1))[0];
        v[1] = (*bounds.add((i >> 1) & 1))[1];
        v[2] = (*bounds.add((i >> 2) & 1))[2];

        VectorCopy(&tr.or.origin, transformed[i].as_mut_ptr());
        VectorMA(transformed[i].as_mut_ptr(), v[0], &tr.or.axis[0], transformed[i].as_mut_ptr());
        VectorMA(transformed[i].as_mut_ptr(), v[1], &tr.or.axis[1], transformed[i].as_mut_ptr());
        VectorMA(transformed[i].as_mut_ptr(), v[2], &tr.or.axis[2], transformed[i].as_mut_ptr());
    }

    // check against frustum planes
    let mut anyBack = 0;
    for i in 0..4 {
        let frust = addr_of_mut!(tr.viewParms.frustum[i]);

        let mut front = 0;
        let mut back = 0;
        for j in 0..8 {
            dists[j] = DotProduct(&transformed[j], &(*frust).normal);
            if dists[j] > (*frust).dist {
                front = 1;
                if back != 0 {
                    break; // a point is in front
                }
            } else {
                back = 1;
            }
        }
        if front == 0 {
            // all points were behind one of the planes
            return CULL_OUT;
        }
        anyBack |= back;
    }

    if anyBack == 0 {
        return CULL_IN; // completely inside frustum
    }

    CULL_CLIP // partially clipped
}

#[no_mangle]
pub unsafe extern "C" fn R_CullLocalPointAndRadius(pt: *mut vec_t, radius: f32) -> c_int {
    let mut transformed = [0f32; 3];

    R_LocalPointToWorld(pt, transformed.as_mut_ptr());

    R_CullPointAndRadius(transformed.as_mut_ptr(), radius)
}

#[no_mangle]
pub unsafe extern "C" fn R_CullPointAndRadius(pt: *mut vec_t, radius: f32) -> c_int {
    let mut mightBeClipped = qfalse;

    if (*r_nocull).integer != 0 {
        return CULL_CLIP;
    }

    // check against frustum planes
    for i in 0..4 {
        let frust = addr_of_mut!(tr.viewParms.frustum[i]);

        let dist = DotProduct(pt, &(*frust).normal) - (*frust).dist;
        if dist < -radius {
            return CULL_OUT;
        } else if dist <= radius {
            mightBeClipped = qtrue;
        }
    }

    if mightBeClipped != 0 {
        return CULL_CLIP;
    }

    CULL_IN // completely inside frustum
}

pub(crate) unsafe fn R_LocalNormalToWorld(local: *mut vec_t, world: *mut vec_t) {
    let l = |k: usize| *local.add(k);
    let a = &tr.or.axis;
    *world = l(0) * a[0][0] + l(1) * a[1][0] + l(2) * a[2][0];
    *world.add(1) = l(0) * a[0][1] + l(1) * a[1][1] + l(2) * a[2][1];
    *world.add(2) = l(0) * a[0][2] + l(1) * a[1][2] + l(2) * a[2][2];
}

pub(crate) unsafe fn R_LocalPointToWorld(local: *mut vec_t, world: *mut vec_t) {
    let l = |k: usize| *local.add(k);
    let a = &tr.or.axis;
    let o = &tr.or.origin;
    *world = l(0) * a[0][0] + l(1) * a[1][0] + l(2) * a[2][0] + o[0];
    *world.add(1) = l(0) * a[0][1] + l(1) * a[1][1] + l(2) * a[2][1] + o[1];
    *world.add(2) = l(0) * a[0][2] + l(1) * a[1][2] + l(2) * a[2][2] + o[2];
}

#[no_mangle]
pub unsafe extern "C" fn R_TransformModelToClip(
    src: *const vec_t,
    modelMatrix: *const f32,
    projectionMatrix: *const f32,
    eye: *mut vec_t,
    dst: *mut vec_t,
) {
    let m = |k: usize| *modelMatrix.add(k);
    let p = |k: usize| *projectionMatrix.add(k);
    for i in 0..4 {
        *eye.add(i) =
            *src * m(i) + *src.add(1) * m(i + 4) + *src.add(2) * m(i + 2 * 4) + 1.0f32 * m(i + 3 * 4);
    }

    for i in 0..4 {
        *dst.add(i) = *eye * p(i) + *eye.add(1) * p(i + 4) + *eye.add(2) * p(i + 2 * 4) + *eye.add(3) * p(i + 3 * 4);
    }
}

#[no_mangle]
pub unsafe extern "C" fn R_TransformClipToWindow(
    clip: *const vec_t,
    view: *const viewParms_t,
    normalized: *mut vec_t,
    window: *mut vec_t,
) {
    *normalized = *clip / *clip.add(3);
    *normalized.add(1) = *clip.add(1) / *clip.add(3);
    *normalized.add(2) = (*clip.add(2) + *clip.add(3)) / (2.0f32 * *clip.add(3));

    *window = 0.5f32 * (1.0f32 + *normalized) * (*view).viewportWidth as f32;
    *window.add(1) = 0.5f32 * (1.0f32 + *normalized.add(1)) * (*view).viewportHeight as f32;
    *window.add(2) = *normalized.add(2);

    *window = c_dtoi(*window as f64 + 0.5) as f32;
    *window.add(1) = c_dtoi(*window.add(1) as f64 + 0.5) as f32;
}

pub(crate) unsafe fn myGlMultMatrix(a: *const f32, b: *const f32, out: *mut f32) {
    let a = |k: usize| *a.add(k);
    let b = |k: usize| *b.add(k);
    for i in 0..4 {
        for j in 0..4 {
            *out.add(i * 4 + j) =
                a(i * 4) * b(j) + a(i * 4 + 1) * b(4 + j) + a(i * 4 + 2) * b(2 * 4 + j) + a(i * 4 + 3) * b(3 * 4 + j);
        }
    }
}

/// R_RotateForEntity: generates an orientation for an entity and viewParms.
/// Does NOT produce any GL calls. Called by both the front end and the back
/// end.
#[no_mangle]
pub unsafe extern "C" fn R_RotateForEntity(
    ent: *const trRefEntity_t,
    viewParms: *const viewParms_t,
    or: *mut orientationr_t,
) {
    let mut glMatrix = [0f32; 16];
    let mut delta = [0f32; 3];
    let axisLength: f32;

    if (*ent).e.reType != RT_MODEL {
        *or = (*viewParms).world;
        return;
    }

    VectorCopy(&(*ent).e.origin, &mut (*or).origin);

    VectorCopy(&(*ent).e.axis[0], &mut (*or).axis[0]);
    VectorCopy(&(*ent).e.axis[1], &mut (*or).axis[1]);
    VectorCopy(&(*ent).e.axis[2], &mut (*or).axis[2]);

    glMatrix[0] = (*or).axis[0][0];
    glMatrix[4] = (*or).axis[1][0];
    glMatrix[8] = (*or).axis[2][0];
    glMatrix[12] = (*or).origin[0];

    glMatrix[1] = (*or).axis[0][1];
    glMatrix[5] = (*or).axis[1][1];
    glMatrix[9] = (*or).axis[2][1];
    glMatrix[13] = (*or).origin[1];

    glMatrix[2] = (*or).axis[0][2];
    glMatrix[6] = (*or).axis[1][2];
    glMatrix[10] = (*or).axis[2][2];
    glMatrix[14] = (*or).origin[2];

    glMatrix[3] = 0.0;
    glMatrix[7] = 0.0;
    glMatrix[11] = 0.0;
    glMatrix[15] = 1.0;

    myGlMultMatrix(glMatrix.as_ptr(), (*viewParms).world.modelMatrix.as_ptr(), (*or).modelMatrix.as_mut_ptr());

    // calculate the viewer origin in the model's space
    // needed for fog, specular, and environment mapping
    VectorSubtract(&(*viewParms).or.origin, &(*or).origin, &mut delta);

    // compensate for scale in the axes if necessary
    if (*ent).e.nonNormalizedAxes != 0 {
        let l = VectorLength(&(*ent).e.axis[0]);
        if l == 0.0 {
            axisLength = 0.0;
        } else {
            axisLength = 1.0f32 / l;
        }
    } else {
        axisLength = 1.0f32;
    }

    (*or).viewOrigin[0] = DotProduct(&delta, &(*or).axis[0]) * axisLength;
    (*or).viewOrigin[1] = DotProduct(&delta, &(*or).axis[1]) * axisLength;
    (*or).viewOrigin[2] = DotProduct(&delta, &(*or).axis[2]) * axisLength;
}

/// R_RotateForViewer: sets up the modelview matrix for a given viewParm
pub(crate) unsafe fn R_RotateForViewer() {
    let mut viewerMatrix = [0f32; 16];
    let mut origin = [0f32; 3];

    Com_Memset(addr_of_mut!(tr.or) as *mut c_void, 0, size_of::<orientationr_t>());
    tr.or.axis[0][0] = 1.0;
    tr.or.axis[1][1] = 1.0;
    tr.or.axis[2][2] = 1.0;
    VectorCopy(&tr.viewParms.or.origin, &mut tr.or.viewOrigin);

    // transform by the camera placement
    VectorCopy(&tr.viewParms.or.origin, &mut origin);

    let ax = &tr.viewParms.or.axis;
    viewerMatrix[0] = ax[0][0];
    viewerMatrix[4] = ax[0][1];
    viewerMatrix[8] = ax[0][2];
    viewerMatrix[12] = -origin[0] * viewerMatrix[0] + -origin[1] * viewerMatrix[4] + -origin[2] * viewerMatrix[8];

    viewerMatrix[1] = ax[1][0];
    viewerMatrix[5] = ax[1][1];
    viewerMatrix[9] = ax[1][2];
    viewerMatrix[13] = -origin[0] * viewerMatrix[1] + -origin[1] * viewerMatrix[5] + -origin[2] * viewerMatrix[9];

    viewerMatrix[2] = ax[2][0];
    viewerMatrix[6] = ax[2][1];
    viewerMatrix[10] = ax[2][2];
    viewerMatrix[14] = -origin[0] * viewerMatrix[2] + -origin[1] * viewerMatrix[6] + -origin[2] * viewerMatrix[10];

    viewerMatrix[3] = 0.0;
    viewerMatrix[7] = 0.0;
    viewerMatrix[11] = 0.0;
    viewerMatrix[15] = 1.0;

    // convert from our coordinate system (looking down X)
    // to OpenGL's coordinate system (looking down -Z)
    myGlMultMatrix(viewerMatrix.as_ptr(), s_flipMatrix.as_ptr(), tr.or.modelMatrix.as_mut_ptr());

    tr.viewParms.world = tr.or;
}

unsafe fn SetFarClip() {
    let mut farthestCornerDistance: f32;

    // if not rendering the world (icons, menus, etc)
    // set a 2k far clip plane
    if tr.refdef.rdflags & RDF_NOWORLDMODEL != 0 {
        tr.viewParms.zFar = 2048.0;
        return;
    }

    //
    // set far clipping planes dynamically
    //
    farthestCornerDistance = 0.0;
    for i in 0..8 {
        let mut v = [0f32; 3];
        let mut vecTo = [0f32; 3];

        if i & 1 != 0 {
            v[0] = tr.viewParms.visBounds[0][0];
        } else {
            v[0] = tr.viewParms.visBounds[1][0];
        }

        if i & 2 != 0 {
            v[1] = tr.viewParms.visBounds[0][1];
        } else {
            v[1] = tr.viewParms.visBounds[1][1];
        }

        if i & 4 != 0 {
            v[2] = tr.viewParms.visBounds[0][2];
        } else {
            v[2] = tr.viewParms.visBounds[1][2];
        }

        VectorSubtract(&v, &tr.viewParms.or.origin, &mut vecTo);

        let distance = vecTo[0] * vecTo[0] + vecTo[1] * vecTo[1] + vecTo[2] * vecTo[2];

        if distance > farthestCornerDistance {
            farthestCornerDistance = distance;
        }
    }
    tr.viewParms.zFar = (farthestCornerDistance as f64).sqrt() as f32;
}

pub(crate) unsafe fn R_SetupProjection() {
    // dynamically compute far clip plane distance
    SetFarClip();

    //
    // set up projection matrix
    //
    let zNear = (*r_znear).value;
    let zFar = tr.viewParms.zFar;

    let ymax = (zNear as f64 * (tr.refdef.fov_y as f64 * M_PI / 360.0f32 as f64).tan()) as f32;
    let ymin = -ymax;

    let xmax = (zNear as f64 * (tr.refdef.fov_x as f64 * M_PI / 360.0f32 as f64).tan()) as f32;
    let xmin = -xmax;

    let width = xmax - xmin;
    let height = ymax - ymin;
    let depth = zFar - zNear;

    let m = &mut tr.viewParms.projectionMatrix;
    m[0] = 2.0f32 * zNear / width;
    m[4] = 0.0;
    m[8] = (xmax + xmin) / width; // normally 0
    m[12] = 0.0;

    m[1] = 0.0;
    m[5] = 2.0f32 * zNear / height;
    m[9] = (ymax + ymin) / height; // normally 0
    m[13] = 0.0;

    m[2] = 0.0;
    m[6] = 0.0;
    m[10] = -(zFar + zNear) / depth;
    m[14] = -2.0f32 * zFar * zNear / depth;

    m[3] = 0.0;
    m[7] = 0.0;
    m[11] = -1.0;
    m[15] = 0.0;
}

/// R_SetupFrustum: set up the culling frustum planes for the current view
pub(crate) unsafe fn R_SetupFrustum() {
    let vp = addr_of_mut!(tr.viewParms);

    let mut ang = (((*vp).fovX / 180.0f32) as f64 * M_PI * 0.5f32 as f64) as f32;
    let mut xs = (ang as f64).sin() as f32;
    let mut xc = (ang as f64).cos() as f32;

    VectorScale(&(*vp).or.axis[0], xs, &mut (*vp).frustum[0].normal);
    VectorMA(
        (*vp).frustum[0].normal.as_mut_ptr(),
        xc,
        &(*vp).or.axis[1],
        (*vp).frustum[0].normal.as_mut_ptr(),
    );

    VectorScale(&(*vp).or.axis[0], xs, &mut (*vp).frustum[1].normal);
    VectorMA(
        (*vp).frustum[1].normal.as_mut_ptr(),
        -xc,
        &(*vp).or.axis[1],
        (*vp).frustum[1].normal.as_mut_ptr(),
    );

    ang = (((*vp).fovY / 180.0f32) as f64 * M_PI * 0.5f32 as f64) as f32;
    xs = (ang as f64).sin() as f32;
    xc = (ang as f64).cos() as f32;

    VectorScale(&(*vp).or.axis[0], xs, &mut (*vp).frustum[2].normal);
    VectorMA(
        (*vp).frustum[2].normal.as_mut_ptr(),
        xc,
        &(*vp).or.axis[2],
        (*vp).frustum[2].normal.as_mut_ptr(),
    );

    VectorScale(&(*vp).or.axis[0], xs, &mut (*vp).frustum[3].normal);
    VectorMA(
        (*vp).frustum[3].normal.as_mut_ptr(),
        -xc,
        &(*vp).or.axis[2],
        (*vp).frustum[3].normal.as_mut_ptr(),
    );

    for i in 0..4 {
        (*vp).frustum[i].type_ = PLANE_NON_AXIAL as byte;
        (*vp).frustum[i].dist = DotProduct(&(*vp).or.origin, &(*vp).frustum[i].normal);
        SetPlaneSignbits(addr_of_mut!((*vp).frustum[i]));
    }
}

pub(crate) unsafe fn R_MirrorPoint(
    in_: *mut vec_t,
    surface: *mut orientation_t,
    camera: *mut orientation_t,
    out: *mut vec_t,
) {
    let mut local = [0f32; 3];
    let mut transformed = [0f32; 3];

    VectorSubtract(in_, &(*surface).origin, &mut local);

    VectorClear(&mut transformed);
    for i in 0..3 {
        let d = DotProduct(&local, &(*surface).axis[i]);
        VectorMA(transformed.as_mut_ptr(), d, &(*camera).axis[i], transformed.as_mut_ptr());
    }

    VectorAdd(&transformed, &(*camera).origin, out);
}

pub(crate) unsafe fn R_MirrorVector(
    in_: *mut vec_t,
    surface: *mut orientation_t,
    camera: *mut orientation_t,
    out: *mut vec_t,
) {
    VectorClear(out);
    for i in 0..3 {
        let d = DotProduct(in_, &(*surface).axis[i]);
        VectorMA(out, d, &(*camera).axis[i], out);
    }
}

pub(crate) unsafe fn R_PlaneForSurface(surfType: *mut surfaceType_t, plane: *mut cplane_t) {
    let mut plane4 = [0f32; 4];

    if surfType.is_null() {
        Com_Memset(plane as *mut c_void, 0, size_of::<cplane_t>());
        (*plane).normal[0] = 1.0;
        return;
    }
    match *surfType {
        SF_FACE => {
            *plane = (*(surfType as *mut srfSurfaceFace_t)).plane;
        }
        SF_TRIANGLES => {
            let tri = surfType as *mut srfTriangles_t;
            let v1 = (*tri).verts.offset(*(*tri).indexes as isize);
            let v2 = (*tri).verts.offset(*(*tri).indexes.add(1) as isize);
            let v3 = (*tri).verts.offset(*(*tri).indexes.add(2) as isize);
            PlaneFromPoints(plane4.as_mut_ptr(), (*v1).xyz.as_ptr(), (*v2).xyz.as_ptr(), (*v3).xyz.as_ptr());
            VectorCopy(&plane4, &mut (*plane).normal);
            (*plane).dist = plane4[3];
        }
        SF_POLY => {
            let poly = surfType as *mut srfPoly_t;
            let verts = (*poly).verts;
            PlaneFromPoints(
                plane4.as_mut_ptr(),
                (*verts).xyz.as_ptr(),
                (*verts.add(1)).xyz.as_ptr(),
                (*verts.add(2)).xyz.as_ptr(),
            );
            VectorCopy(&plane4, &mut (*plane).normal);
            (*plane).dist = plane4[3];
        }
        _ => {
            Com_Memset(plane as *mut c_void, 0, size_of::<cplane_t>());
            (*plane).normal[0] = 1.0;
        }
    }
}

/// R_GetPortalOrientations: entityNum is the entity that the portal
/// surface is a part of, which may be moving and rotating. Returns qtrue
/// if it should be mirrored.
pub(crate) unsafe fn R_GetPortalOrientations(
    drawSurf: *mut drawSurf_t,
    entityNum: c_int,
    surface: *mut orientation_t,
    camera: *mut orientation_t,
    pvsOrigin: *mut vec_t,
    mirror: *mut qboolean,
) -> qboolean {
    let mut originalPlane: cplane_t = zeroed();
    let mut plane: cplane_t = zeroed();
    let mut d: f32;
    let mut transformed = [0f32; 3];

    // create plane axis for the portal we are seeing
    R_PlaneForSurface((*drawSurf).surface, &mut originalPlane);

    // rotate the plane if necessary
    if entityNum != ENTITYNUM_WORLD {
        tr.currentEntityNum = entityNum;
        tr.currentEntity = tr.refdef.entities.offset(entityNum as isize);

        // get the orientation of the entity
        R_RotateForEntity(tr.currentEntity, addr_of!(tr.viewParms), addr_of_mut!(tr.or));

        // rotate the plane, but keep the non-rotated version for matching
        // against the portalSurface entities
        R_LocalNormalToWorld(originalPlane.normal.as_mut_ptr(), plane.normal.as_mut_ptr());
        plane.dist = originalPlane.dist + DotProduct(&plane.normal, &tr.or.origin);

        // translate the original plane
        originalPlane.dist = originalPlane.dist + DotProduct(&originalPlane.normal, &tr.or.origin);
    } else {
        plane = originalPlane;
    }

    VectorCopy(&plane.normal, &mut (*surface).axis[0]);
    PerpendicularVector((*surface).axis[1].as_mut_ptr(), (*surface).axis[0].as_ptr());
    CrossProduct(&(*surface).axis[0], &(*surface).axis[1], (*surface).axis[2].as_mut_ptr());

    // locate the portal entity closest to this plane.
    // origin will be the origin of the portal, origin2 will be
    // the origin of the camera
    for i in 0..tr.refdef.num_entities {
        let e = tr.refdef.entities.offset(i as isize);
        if (*e).e.reType != RT_PORTALSURFACE {
            continue;
        }

        d = DotProduct(&(*e).e.origin, &originalPlane.normal) - originalPlane.dist;
        if d > 64.0 || d < -64.0 {
            continue;
        }

        // get the pvsOrigin from the entity
        VectorCopy(&(*e).e.oldorigin, pvsOrigin);

        // if the entity is just a mirror, don't use as a camera point
        if (*e).e.oldorigin[0] == (*e).e.origin[0]
            && (*e).e.oldorigin[1] == (*e).e.origin[1]
            && (*e).e.oldorigin[2] == (*e).e.origin[2]
        {
            VectorScale(&plane.normal, plane.dist, &mut (*surface).origin);
            VectorCopy(&(*surface).origin, &mut (*camera).origin);
            VectorSubtract(addr_of!(vec3_origin) as *const f32, &(*surface).axis[0], &mut (*camera).axis[0]);
            VectorCopy(&(*surface).axis[1], &mut (*camera).axis[1]);
            VectorCopy(&(*surface).axis[2], &mut (*camera).axis[2]);

            *mirror = qtrue;
            return qtrue;
        }

        // project the origin onto the surface plane to get
        // an origin point we can rotate around
        d = DotProduct(&(*e).e.origin, &plane.normal) - plane.dist;
        VectorMA(&(*e).e.origin, -d, &(*surface).axis[0], &mut (*surface).origin);

        // now get the camera origin and orientation
        VectorCopy(&(*e).e.oldorigin, &mut (*camera).origin);
        AxisCopy((*e).e.axis.as_mut_ptr(), (*camera).axis.as_mut_ptr());
        VectorSubtract(
            addr_of!(vec3_origin) as *const f32,
            (*camera).axis[0].as_mut_ptr(),
            (*camera).axis[0].as_mut_ptr(),
        );
        VectorSubtract(
            addr_of!(vec3_origin) as *const f32,
            (*camera).axis[1].as_mut_ptr(),
            (*camera).axis[1].as_mut_ptr(),
        );

        // optionally rotate
        if (*e).e.oldframe != 0 {
            // if a speed is specified
            if (*e).e.frame != 0 {
                // continuous rotate
                d = (tr.refdef.time as f32 / 1000.0f32) * (*e).e.frame as f32;
                VectorCopy(&(*camera).axis[1], &mut transformed);
                RotatePointAroundVector(
                    (*camera).axis[1].as_mut_ptr(),
                    (*camera).axis[0].as_ptr(),
                    transformed.as_ptr(),
                    d,
                );
                CrossProduct(&(*camera).axis[0], &(*camera).axis[1], (*camera).axis[2].as_mut_ptr());
            } else {
                // bobbing rotate, with skinNum being the rotation offset
                d = ((tr.refdef.time as f32 * 0.003f32) as f64).sin() as f32;
                d = (*e).e.skinNum as f32 + d * 4.0f32;
                VectorCopy(&(*camera).axis[1], &mut transformed);
                RotatePointAroundVector(
                    (*camera).axis[1].as_mut_ptr(),
                    (*camera).axis[0].as_ptr(),
                    transformed.as_ptr(),
                    d,
                );
                CrossProduct(&(*camera).axis[0], &(*camera).axis[1], (*camera).axis[2].as_mut_ptr());
            }
        } else if (*e).e.skinNum != 0 {
            d = (*e).e.skinNum as f32;
            VectorCopy(&(*camera).axis[1], &mut transformed);
            RotatePointAroundVector(
                (*camera).axis[1].as_mut_ptr(),
                (*camera).axis[0].as_ptr(),
                transformed.as_ptr(),
                d,
            );
            CrossProduct(&(*camera).axis[0], &(*camera).axis[1], (*camera).axis[2].as_mut_ptr());
        }
        *mirror = qfalse;
        return qtrue;
    }

    // if we didn't locate a portal entity, don't render anything.
    // We don't want to just treat it as a mirror, because without a
    // portal entity the server won't have communicated a proper entity set
    // in the snapshot

    // unfortunately, with local movement prediction it is easily possible
    // to see a surface before the server has communicated the matching
    // portal surface entity, so we don't want to print anything here...

    qfalse
}

unsafe fn IsMirror(drawSurf: *const drawSurf_t, entityNum: c_int) -> qboolean {
    let mut originalPlane: cplane_t = zeroed();
    let mut plane: cplane_t = zeroed();

    // create plane axis for the portal we are seeing
    R_PlaneForSurface((*drawSurf).surface, &mut originalPlane);

    // rotate the plane if necessary
    if entityNum != ENTITYNUM_WORLD {
        tr.currentEntityNum = entityNum;
        tr.currentEntity = tr.refdef.entities.offset(entityNum as isize);

        // get the orientation of the entity
        R_RotateForEntity(tr.currentEntity, addr_of!(tr.viewParms), addr_of_mut!(tr.or));

        // rotate the plane, but keep the non-rotated version for matching
        // against the portalSurface entities
        R_LocalNormalToWorld(originalPlane.normal.as_mut_ptr(), plane.normal.as_mut_ptr());
        plane.dist = originalPlane.dist + DotProduct(&plane.normal, &tr.or.origin);

        // translate the original plane
        originalPlane.dist = originalPlane.dist + DotProduct(&originalPlane.normal, &tr.or.origin);
    } else {
        plane = originalPlane;
    }
    let _ = plane;

    // locate the portal entity closest to this plane.
    // origin will be the origin of the portal, origin2 will be
    // the origin of the camera
    for i in 0..tr.refdef.num_entities {
        let e = tr.refdef.entities.offset(i as isize);
        if (*e).e.reType != RT_PORTALSURFACE {
            continue;
        }

        let d = DotProduct(&(*e).e.origin, &originalPlane.normal) - originalPlane.dist;
        if d > 64.0 || d < -64.0 {
            continue;
        }

        // if the entity is just a mirror, don't use as a camera point
        if (*e).e.oldorigin[0] == (*e).e.origin[0]
            && (*e).e.oldorigin[1] == (*e).e.origin[1]
            && (*e).e.oldorigin[2] == (*e).e.origin[2]
        {
            return qtrue;
        }

        return qfalse;
    }
    qfalse
}

/// SurfIsOffscreen: determines if a surface is completely offscreen.
unsafe fn SurfIsOffscreen(drawSurf: *const drawSurf_t) -> qboolean {
    let mut shortest: f32 = 100000000.0;
    let mut entityNum: c_int = 0;
    let mut numTriangles: c_int;
    let mut shader: *mut shader_t = null_mut();
    let mut fogNum: c_int = 0;
    let mut dlighted: c_int = 0;
    let mut clip = [0f32; 4];
    let mut eye = [0f32; 4];
    let mut pointOr: c_uint = 0;
    let mut pointAnd: c_uint = !0u32;

    R_RotateForViewer();

    R_DecomposeSort((*drawSurf).sort, &mut entityNum, &mut shader, &mut fogNum, &mut dlighted);
    RB_BeginSurface(shader, fogNum);
    (rb_surfaceTable[*(*drawSurf).surface as usize].unwrap())((*drawSurf).surface as *mut c_void);

    // assert( tess.numVertexes < 128 ): compiled out (NDEBUG)

    for i in 0..tess.numVertexes as usize {
        let mut pointFlags: c_uint = 0;

        R_TransformModelToClip(
            tess.xyz[i].as_ptr(),
            tr.or.modelMatrix.as_ptr(),
            tr.viewParms.projectionMatrix.as_ptr(),
            eye.as_mut_ptr(),
            clip.as_mut_ptr(),
        );

        for j in 0..3 {
            if clip[j] >= clip[3] {
                pointFlags |= 1 << (j * 2);
            } else if clip[j] <= -clip[3] {
                pointFlags |= 1 << (j * 2 + 1);
            }
        }
        pointAnd &= pointFlags;
        pointOr |= pointFlags;
    }
    let _ = pointOr;

    // trivially reject
    if pointAnd != 0 {
        return qtrue;
    }

    // determine if this surface is backfaced and also determine the distance
    // to the nearest vertex so we can cull based on portal range.  Culling
    // based on vertex distance isn't 100% correct (we should be checking for
    // range to the surface), but it's good enough for the types of portals
    // we have in the game right now.
    numTriangles = tess.numIndexes / 3;

    let mut i = 0;
    while i < tess.numIndexes {
        let mut normal = [0f32; 3];

        let idx = tess.indexes[i as usize] as usize;
        VectorSubtract(&tess.xyz[idx], &tr.viewParms.or.origin, &mut normal);

        let len = VectorLengthSquared(&normal); // lose the sqrt
        if len < shortest {
            shortest = len;
        }

        let dot = DotProduct(&normal, &tess.normal[idx]);
        if dot >= 0.0 {
            numTriangles -= 1;
        }
        i += 3;
    }
    if numTriangles == 0 {
        return qtrue;
    }

    // mirrors can early out at this point, since we don't do a fade over distance
    // with them (although we could)
    if IsMirror(drawSurf, entityNum) != 0 {
        return qfalse;
    }

    if shortest > (*tess.shader).portalRange * (*tess.shader).portalRange {
        return qtrue;
    }

    qfalse
}

/// R_MirrorViewBySurface: returns qtrue if another view has been rendered
pub(crate) unsafe fn R_MirrorViewBySurface(drawSurf: *mut drawSurf_t, entityNum: c_int) -> qboolean {
    let mut surface: orientation_t = zeroed();
    let mut camera: orientation_t = zeroed();

    // don't recursively mirror
    if tr.viewParms.isPortal != 0 {
        ri_printf!(PRINT_DEVELOPER, "WARNING: recursive mirror/portal found\n");
        return qfalse;
    }

    if (*r_noportals).integer != 0 || (*r_fastsky).integer == 1 {
        return qfalse;
    }

    // trivially reject portal/mirror
    if SurfIsOffscreen(drawSurf) != 0 {
        return qfalse;
    }

    // save old viewParms so we can return to it after the mirror view
    let oldParms: viewParms_t = tr.viewParms;

    let mut newParms: viewParms_t = tr.viewParms;
    newParms.isPortal = qtrue;
    if R_GetPortalOrientations(
        drawSurf,
        entityNum,
        &mut surface,
        &mut camera,
        newParms.pvsOrigin.as_mut_ptr(),
        &mut newParms.isMirror,
    ) == 0
    {
        return qfalse; // bad portal, no portalentity
    }

    R_MirrorPoint(
        oldParms.or.origin.as_ptr() as *mut f32,
        &mut surface,
        &mut camera,
        newParms.or.origin.as_mut_ptr(),
    );

    VectorSubtract(addr_of!(vec3_origin) as *const f32, &camera.axis[0], &mut newParms.portalPlane.normal);
    newParms.portalPlane.dist = DotProduct(&camera.origin, &newParms.portalPlane.normal);

    R_MirrorVector(
        oldParms.or.axis[0].as_ptr() as *mut f32,
        &mut surface,
        &mut camera,
        newParms.or.axis[0].as_mut_ptr(),
    );
    R_MirrorVector(
        oldParms.or.axis[1].as_ptr() as *mut f32,
        &mut surface,
        &mut camera,
        newParms.or.axis[1].as_mut_ptr(),
    );
    R_MirrorVector(
        oldParms.or.axis[2].as_ptr() as *mut f32,
        &mut surface,
        &mut camera,
        newParms.or.axis[2].as_mut_ptr(),
    );

    // OPTIMIZE: restrict the viewport on the mirrored view

    // render the mirror view
    R_RenderView(&mut newParms);

    tr.viewParms = oldParms;

    qtrue
}

/// R_SpriteFogNum: see if a sprite is inside a fog volume
pub(crate) unsafe fn R_SpriteFogNum(ent: *mut trRefEntity_t) -> c_int {
    if tr.refdef.rdflags & RDF_NOWORLDMODEL != 0 {
        return 0;
    }

    for i in 1..(*tr.world).numfogs {
        let fog = (*tr.world).fogs.offset(i as isize);
        let mut j = 0;
        while j < 3 {
            if (*ent).e.origin[j] - (*ent).e.radius >= (*fog).bounds[1][j] {
                break;
            }
            if (*ent).e.origin[j] + (*ent).e.radius <= (*fog).bounds[0][j] {
                break;
            }
            j += 1;
        }
        if j == 3 {
            return i;
        }
    }

    0
}

/*
==========================================================================================

DRAWSURF SORTING

==========================================================================================
*/

/// SWAP_DRAW_SURF(a, b): swaps two whole drawSurf_t
#[inline]
unsafe fn SWAP_DRAW_SURF(a: *mut u8, b: *mut u8) {
    let temp: drawSurf_t = *(a as *mut drawSurf_t);
    *(a as *mut drawSurf_t) = *(b as *mut drawSurf_t);
    *(b as *mut drawSurf_t) = temp;
}

// this parameter defines the cutoff between using quick sort and
// insertion sort for arrays; arrays with lengths shorter or equal to the
// below value use insertion sort
const CUTOFF: c_uint = 8; // testing shows that this is good value

unsafe fn shortsort(lo: *mut drawSurf_t, mut hi: *mut drawSurf_t) {
    while hi > lo {
        let mut max = lo;
        let mut p = lo.add(1);
        while p <= hi {
            if (*p).sort > (*max).sort {
                max = p;
            }
            p = p.add(1);
        }
        SWAP_DRAW_SURF(max as *mut u8, hi as *mut u8);
        hi = hi.wrapping_sub(1);
    }
}

/// qsortFast: sort the array between lo and hi (inclusive). Lifted from
/// the microsoft lib source in the C; the same algorithm, comparisons and
/// swaps, so equal keys end up in the same order.
pub(crate) unsafe fn qsortFast(base: *mut c_void, num: c_uint, width: c_uint) {
    let mut lo: *mut u8;
    let mut hi: *mut u8; // ends of sub-array currently sorting
    let mut mid: *mut u8; // points to middle of subarray
    let mut loguy: *mut u8;
    let mut higuy: *mut u8; // traveling pointers for partition step
    let mut size: c_uint; // size of the sub-array
    let mut lostk: [*mut u8; 30] = [null_mut(); 30];
    let mut histk: [*mut u8; 30] = [null_mut(); 30];
    let mut stkptr: c_int; // stack for saving sub-array to be processed
    let w = width as usize;

    // Note: the number of stack entries required is no more than
    // 1 + log2(size), so 30 is sufficient for any array

    if num < 2 || width == 0 {
        return; // nothing to do
    }

    stkptr = 0; // initialize stack

    lo = base as *mut u8;
    hi = (base as *mut u8).add(w * (num - 1) as usize); // initialize limits

    // this entry point is for pseudo-recursion calling: setting
    // lo and hi and jumping to here is like recursion, but stkptr is
    // preserved, locals aren't, so we preserve stuff on the stack
    'recurse: loop {
        size = ((hi as usize - lo as usize) / w + 1) as c_uint; // number of el's to sort

        // below a certain size, it is faster to use a O(n^2) sorting method
        if size <= CUTOFF {
            shortsort(lo as *mut drawSurf_t, hi as *mut drawSurf_t);
        } else {
            // First we pick a partititioning element: the middle one.
            mid = lo.add((size / 2) as usize * w); // find middle element
            SWAP_DRAW_SURF(mid, lo); // swap it to beginning of array

            // We now wish to partition the array into three pieces, one
            // consisiting of elements <= partition element, one of elements
            // equal to the parition element, and one of element >= to it.

            loguy = lo;
            higuy = hi.add(w);

            // Note that higuy decreases and loguy increases on every iteration,
            // so loop must terminate.
            loop {
                // lo <= loguy < hi, lo < higuy <= hi + 1,
                // A[i] <= A[lo] for lo <= i <= loguy,
                // A[i] >= A[lo] for higuy <= i <= hi

                loop {
                    loguy = loguy.wrapping_add(w);
                    if !(loguy <= hi && (*(loguy as *mut drawSurf_t)).sort <= (*(lo as *mut drawSurf_t)).sort) {
                        break;
                    }
                }

                // lo < loguy <= hi+1, A[i] <= A[lo] for lo <= i < loguy,
                // either loguy > hi or A[loguy] > A[lo]

                loop {
                    higuy = higuy.wrapping_sub(w);
                    if !(higuy > lo && (*(higuy as *mut drawSurf_t)).sort >= (*(lo as *mut drawSurf_t)).sort) {
                        break;
                    }
                }

                // lo-1 <= higuy <= hi, A[i] >= A[lo] for higuy < i <= hi,
                // either higuy <= lo or A[higuy] < A[lo]

                if higuy < loguy {
                    break;
                }

                // if loguy > hi or higuy <= lo, then we would have exited, so
                // A[loguy] > A[lo], A[higuy] < A[lo],
                // loguy < hi, highy > lo

                SWAP_DRAW_SURF(loguy, higuy);

                // A[loguy] < A[lo], A[higuy] > A[lo]; so condition at top
                // of loop is re-established
            }

            //     A[i] >= A[lo] for higuy < i <= hi,
            //     A[i] <= A[lo] for lo <= i < loguy,
            //     higuy < loguy, lo <= higuy <= hi
            // implying:
            //     A[i] >= A[lo] for loguy <= i <= hi,
            //     A[i] <= A[lo] for lo <= i <= higuy,
            //     A[i] = A[lo] for higuy < i < loguy

            SWAP_DRAW_SURF(lo, higuy); // put partition element in place

            // OK, now we have the following:
            //    A[i] >= A[higuy] for loguy <= i <= hi,
            //    A[i] <= A[higuy] for lo <= i < higuy
            //    A[i] = A[lo] for higuy <= i < loguy

            // We've finished the partition, now we want to sort the subarrays
            // [lo, higuy-1] and [loguy, hi].
            // We do the smaller one first to minimize stack usage.
            // We only sort arrays of length 2 or more.

            // the C's `higuy - 1 - lo >= hi - loguy`: byte differences
            if higuy as isize - 1 - lo as isize >= hi as isize - loguy as isize {
                if lo.wrapping_add(w) < higuy {
                    lostk[stkptr as usize] = lo;
                    histk[stkptr as usize] = higuy.wrapping_sub(w);
                    stkptr += 1;
                } // save big recursion for later

                if loguy < hi {
                    lo = loguy;
                    continue 'recurse; // do small recursion
                }
            } else {
                if loguy < hi {
                    lostk[stkptr as usize] = loguy;
                    histk[stkptr as usize] = hi;
                    stkptr += 1; // save big recursion for later
                }

                if lo.wrapping_add(w) < higuy {
                    hi = higuy.wrapping_sub(w);
                    continue 'recurse; // do small recursion
                }
            }
        }

        // We have sorted the array, except for any pending sorts on the stack.
        // Check if there are any, and do them.

        stkptr -= 1;
        if stkptr >= 0 {
            lo = lostk[stkptr as usize];
            hi = histk[stkptr as usize];
            continue 'recurse; // pop subarray from stack
        } else {
            return; // all subarrays done
        }
    }
}

//==========================================================================================

#[no_mangle]
pub unsafe extern "C" fn R_AddDrawSurf(
    surface: *mut surfaceType_t,
    shader: *mut shader_t,
    fogIndex: c_int,
    dlightMap: c_int,
) {
    // instead of checking for overflow, we just mask the index
    // so it wraps around
    let index = tr.refdef.numDrawSurfs & DRAWSURF_MASK;
    // the sort data is packed into a single 32 bit value so it can be
    // compared quickly during the qsorting process
    let ds = tr.refdef.drawSurfs.offset(index as isize);
    (*ds).sort = (((*shader).sortedIndex << QSORT_SHADERNUM_SHIFT)
        | tr.shiftedEntityNum
        | (fogIndex << QSORT_FOGNUM_SHIFT)
        | dlightMap) as c_uint;
    (*ds).surface = surface;
    tr.refdef.numDrawSurfs = tr.refdef.numDrawSurfs.wrapping_add(1);
}

#[no_mangle]
pub unsafe extern "C" fn R_DecomposeSort(
    sort: c_uint,
    entityNum: *mut c_int,
    shader: *mut *mut shader_t,
    fogNum: *mut c_int,
    dlightMap: *mut c_int,
) {
    *fogNum = ((sort >> QSORT_FOGNUM_SHIFT) & 31) as c_int;
    *shader = tr.sortedShaders[((sort >> QSORT_SHADERNUM_SHIFT) & (MAX_SHADERS as c_uint - 1)) as usize];
    *entityNum = ((sort >> QSORT_ENTITYNUM_SHIFT) & 1023) as c_int;
    *dlightMap = (sort & 3) as c_int;
}

pub(crate) unsafe fn R_SortDrawSurfs(drawSurfs: *mut drawSurf_t, mut numDrawSurfs: c_int) {
    let mut shader: *mut shader_t = null_mut();
    let mut fogNum: c_int = 0;
    let mut entityNum: c_int = 0;
    let mut dlighted: c_int = 0;

    // it is possible for some views to not have any surfaces
    if numDrawSurfs < 1 {
        // we still need to add it for hyperspace cases
        R_AddDrawSurfCmd(drawSurfs, numDrawSurfs);
        return;
    }

    // if we overflowed MAX_DRAWSURFS, the drawsurfs
    // wrapped around in the buffer and we will be missing
    // the first surfaces, not the last ones
    if numDrawSurfs > MAX_DRAWSURFS {
        numDrawSurfs = MAX_DRAWSURFS;
    }

    // sort the drawsurfs by sort type, then orientation, then shader
    qsortFast(drawSurfs as *mut c_void, numDrawSurfs as c_uint, size_of::<drawSurf_t>() as c_uint);

    // check for any pass through drawing, which
    // may cause another view to be rendered first
    for i in 0..numDrawSurfs {
        R_DecomposeSort(
            (*drawSurfs.offset(i as isize)).sort,
            &mut entityNum,
            &mut shader,
            &mut fogNum,
            &mut dlighted,
        );

        if (*shader).sort > SS_PORTAL as f32 {
            break;
        }

        // no shader should ever have this sort type
        if (*shader).sort == SS_BAD as f32 {
            ri_error!(ERR_DROP, "Shader '%s'with sort == SS_BAD", (*shader).name.as_ptr());
        }

        // if the mirror was completely clipped away, we may need to check another surface
        if R_MirrorViewBySurface(drawSurfs.offset(i as isize), entityNum) != 0 {
            // this is a debug option to see exactly what is being mirrored
            if (*r_portalOnly).integer != 0 {
                return;
            }
            break; // only one mirror view at a time
        }
    }

    R_AddDrawSurfCmd(drawSurfs, numDrawSurfs);
}

pub(crate) unsafe fn R_AddEntitySurfaces() {
    if (*r_drawentities).integer == 0 {
        return;
    }

    tr.currentEntityNum = 0;
    while tr.currentEntityNum < tr.refdef.num_entities {
        let ent = tr.refdef.entities.offset(tr.currentEntityNum as isize);
        tr.currentEntity = ent;

        (*ent).needDlights = qfalse;

        // preshift the value we are going to OR into the drawsurf sort
        tr.shiftedEntityNum = tr.currentEntityNum << QSORT_ENTITYNUM_SHIFT;

        //
        // the weapon model must be handled special --
        // we don't want the hacked weapon position showing in
        // mirrors, because the true body position will already be drawn
        //
        if ((*ent).e.renderfx & RF_FIRST_PERSON) != 0 && tr.viewParms.isPortal != 0 {
            tr.currentEntityNum += 1;
            continue;
        }

        // simple generated models, like sprites and beams, are not culled
        match (*ent).e.reType {
            RT_PORTALSURFACE => {} // don't draw anything
            RT_SPRITE | RT_BEAM | RT_LIGHTNING | RT_RAIL_CORE | RT_RAIL_RINGS => {
                // self blood sprites, talk balloons, etc should not be drawn in the primary
                // view.  We can't just do this check for all entities, because md3
                // entities may still want to cast shadows from them
                if ((*ent).e.renderfx & RF_THIRD_PERSON) != 0 && tr.viewParms.isPortal == 0 {
                    tr.currentEntityNum += 1;
                    continue;
                }
                let shader = R_GetShaderByHandle((*ent).e.customShader);
                R_AddDrawSurf(addr_of_mut!(entitySurface), shader, R_SpriteFogNum(ent), 0);
            }

            RT_MODEL => {
                // we must set up parts of tr.or for model culling
                R_RotateForEntity(ent, addr_of!(tr.viewParms), addr_of_mut!(tr.or));

                tr.currentModel = R_GetModelByHandle((*ent).e.hModel);
                if tr.currentModel.is_null() {
                    R_AddDrawSurf(addr_of_mut!(entitySurface), tr.defaultShader, 0, 0);
                } else {
                    match (*tr.currentModel).type_ {
                        MOD_MESH => R_AddMD3Surfaces(ent),
                        MOD_MD4 => R_AddAnimSurfaces(ent),
                        MOD_BRUSH => R_AddBrushModelSurfaces(ent),
                        MOD_BAD => {
                            // null model axis
                            if !(((*ent).e.renderfx & RF_THIRD_PERSON) != 0 && tr.viewParms.isPortal == 0) {
                                let _shader = R_GetShaderByHandle((*ent).e.customShader);
                                R_AddDrawSurf(addr_of_mut!(entitySurface), tr.defaultShader, 0, 0);
                            }
                        }
                        _ => {
                            ri_error!(ERR_DROP, "R_AddEntitySurfaces: Bad modeltype");
                        }
                    }
                }
            }
            _ => {
                ri_error!(ERR_DROP, "R_AddEntitySurfaces: Bad reType");
            }
        }
        tr.currentEntityNum += 1;
    }
}

pub(crate) unsafe fn R_GenerateDrawSurfs() {
    R_AddWorldSurfaces();

    R_AddPolygonSurfaces();

    // set the projection matrix with the minimum zfar
    // now that we have the world bounded
    // this needs to be done before entities are
    // added, because they use the projection
    // matrix for lod calculation
    R_SetupProjection();

    R_AddEntitySurfaces();
}

#[no_mangle]
pub unsafe extern "C" fn R_DebugPolygon(color: c_int, numPoints: c_int, points: *mut f32) {
    GL_State((GLS_DEPTHMASK_TRUE | GLS_SRCBLEND_ONE | GLS_DSTBLEND_ONE) as c_ulong);

    // draw solid shade

    qgl!(qglColor3f((color & 1) as f32, ((color >> 1) & 1) as f32, ((color >> 2) & 1) as f32));
    qgl!(qglBegin(GL_POLYGON));
    for i in 0..numPoints {
        qgl!(qglVertex3fv(points.offset(i as isize * 3)));
    }
    qgl!(qglEnd());

    // draw wireframe outline
    GL_State((GLS_POLYMODE_LINE | GLS_DEPTHMASK_TRUE | GLS_SRCBLEND_ONE | GLS_DSTBLEND_ONE) as c_ulong);
    qgl!(qglDepthRange(0.0, 0.0));
    qgl!(qglColor3f(1.0, 1.0, 1.0));
    qgl!(qglBegin(GL_POLYGON));
    for i in 0..numPoints {
        qgl!(qglVertex3fv(points.offset(i as isize * 3)));
    }
    qgl!(qglEnd());
    qgl!(qglDepthRange(0.0, 1.0));
}

/// R_DebugGraphics: visualization aid for movement clipping debugging
pub(crate) unsafe fn R_DebugGraphics() {
    if (*r_debugSurface).integer == 0 {
        return;
    }

    // the render thread can't make callbacks to the main thread
    R_SyncRenderThread();

    GL_Bind(tr.whiteImage);
    GL_Cull(CT_FRONT_SIDED as c_int);
    ri!(CM_DrawDebugSurface(Some(R_DebugPolygon)));
}

/// R_RenderView: a view may be either the actual camera view, or a mirror
/// / remote location
#[no_mangle]
pub unsafe extern "C" fn R_RenderView(parms: *mut viewParms_t) {
    if (*parms).viewportWidth <= 0 || (*parms).viewportHeight <= 0 {
        return;
    }

    tr.viewCount += 1;

    tr.viewParms = *parms;
    tr.viewParms.frameSceneNum = tr.frameSceneNum;
    tr.viewParms.frameCount = tr.frameCount;

    let firstDrawSurf = tr.refdef.numDrawSurfs;

    tr.viewCount += 1;

    // set viewParms.world
    R_RotateForViewer();

    R_SetupFrustum();

    R_GenerateDrawSurfs();

    R_SortDrawSurfs(
        tr.refdef.drawSurfs.offset(firstDrawSurf as isize),
        tr.refdef.numDrawSurfs - firstDrawSurf,
    );

    // draw main system development information (surface outlines, etc)
    R_DebugGraphics();
}

//! tr_main.c: main control flow for each frame — culling, the view and
//! projection set-up, portals and mirrors, the draw surface sort
//! (qsortFast) and R_RenderView.
//!
//! Found in the C: nothing undefined on the paths the port keeps. (The
//! upstream SWAP_DRAW_SURF swapped two ints; this tree's C, which the port
//! follows, swaps whole drawSurf_t: qsortFast swaps whole elements.)
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
use crate::draw::{draw_prim, set_color, vertex, Prim};
use crate::shared::*;
use crate::tr_backend::{GL_Bind, GL_Cull, GL_State};
use crate::tr_cmds::{R_AddDrawSurfCmd, R_SyncRenderThread};
use crate::tr_init::{r_debugSurface, r_drawentities, r_fastsky, r_nocull, r_noportals, r_portalOnly, r_znear};
use crate::tr_mesh::R_AddMD3Surfaces;
use crate::tr_model::R_GetModelByHandle;
use crate::tr_scene::R_AddPolygonSurfaces;
use crate::tr_shade::RB_BeginSurface;
use crate::tr_shader::R_GetShaderByHandle;
use crate::tr_surface::rb_surface;
use crate::tr_world::{R_AddBrushModelSurfaces, R_AddWorldSurfaces};
use q3shared::q_math::{AxisCopy, PerpendicularVector, PlaneFromPoints, RotatePointAroundVector, SetPlaneSignbits};


static s_flipMatrix: [f32; 16] = [
    // convert from our coordinate system (looking down X)
    // to OpenGL's coordinate system (looking down -Z)
    0.0, 0.0, -1.0, 0.0, //
    -1.0, 0.0, 0.0, 0.0, //
    0.0, 1.0, 0.0, 0.0, //
    0.0, 0.0, 0.0, 1.0,
];

pub use crate::state::Renderer;

/// `vec3_origin - v`, as VectorSubtract(vec3_origin, v, out) computes it
#[inline]
fn from_origin(v: &[f32]) -> vec3_t {
    [0.0 - v[0], 0.0 - v[1], 0.0 - v[2]]
}

/// R_CullLocalBox: returns CULL_IN, CULL_CLIP, or CULL_OUT
pub(crate) fn R_CullLocalBox(r: &Renderer, bounds: &[vec3_t; 2]) -> c_int {
    let mut transformed = [[0f32; 3]; 8];
    let mut dists = [0f32; 8];
    let mut v = [0f32; 3];

    if r_nocull.get().integer() != 0 {
        return CULL_CLIP;
    }

    // transform into world space
    for i in 0..8usize {
        v[0] = bounds[i & 1][0];
        v[1] = bounds[(i >> 1) & 1][1];
        v[2] = bounds[(i >> 2) & 1][2];

        let mut t = r.tr.or.origin;
        for k in 0..3 {
            let u = t;
            VectorMA(&u, v[k], &r.tr.or.axis[k], &mut t);
        }
        transformed[i] = t;
    }

    // check against frustum planes
    let mut anyBack = 0;
    for i in 0..4 {
        let frust = &r.tr.viewParms.frustum[i];

        let mut front = 0;
        let mut back = 0;
        for j in 0..8 {
            dists[j] = DotProduct(&transformed[j], &frust.normal);
            if dists[j] > frust.dist {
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

pub(crate) fn R_CullLocalPointAndRadius(r: &Renderer, pt: &[f32], radius: f32) -> c_int {
    let transformed = R_LocalPointToWorld(r, pt);

    R_CullPointAndRadius(r, &transformed, radius)
}

pub(crate) fn R_CullPointAndRadius(r: &Renderer, pt: &[f32], radius: f32) -> c_int {
    let mut mightBeClipped = qfalse;

    if r_nocull.get().integer() != 0 {
        return CULL_CLIP;
    }

    // check against frustum planes
    for i in 0..4 {
        let frust = &r.tr.viewParms.frustum[i];

        let dist = DotProduct(&first3(pt), &frust.normal) - frust.dist;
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

pub(crate) fn R_LocalNormalToWorld(r: &Renderer, local: &[f32]) -> vec3_t {
    let a = &r.tr.or.axis;
    [
        local[0] * a[0][0] + local[1] * a[1][0] + local[2] * a[2][0],
        local[0] * a[0][1] + local[1] * a[1][1] + local[2] * a[2][1],
        local[0] * a[0][2] + local[1] * a[1][2] + local[2] * a[2][2],
    ]
}

pub(crate) fn R_LocalPointToWorld(r: &Renderer, local: &[f32]) -> vec3_t {
    let a = &r.tr.or.axis;
    let o = &r.tr.or.origin;
    [
        local[0] * a[0][0] + local[1] * a[1][0] + local[2] * a[2][0] + o[0],
        local[0] * a[0][1] + local[1] * a[1][1] + local[2] * a[2][1] + o[1],
        local[0] * a[0][2] + local[1] * a[1][2] + local[2] * a[2][2] + o[2],
    ]
}

/// R_TransformModelToClip: returns the eye and clip coordinates of `src`
pub(crate) fn R_TransformModelToClip(
    src: &[f32],
    modelMatrix: &[f32; 16],
    projectionMatrix: &[f32; 16],
) -> ([f32; 4], [f32; 4]) {
    let m = modelMatrix;
    let p = projectionMatrix;
    let mut eye = [0f32; 4];
    let mut dst = [0f32; 4];
    for i in 0..4 {
        eye[i] = src[0] * m[i] + src[1] * m[i + 4] + src[2] * m[i + 2 * 4] + 1.0f32 * m[i + 3 * 4];
    }

    for i in 0..4 {
        dst[i] = eye[0] * p[i] + eye[1] * p[i + 4] + eye[2] * p[i + 2 * 4] + eye[3] * p[i + 3 * 4];
    }
    (eye, dst)
}

/// myGlMultMatrix: `a * b`
pub(crate) fn myGlMultMatrix(a: &[f32; 16], b: &[f32; 16]) -> [f32; 16] {
    let mut out = [0f32; 16];
    for i in 0..4 {
        for j in 0..4 {
            out[i * 4 + j] =
                a[i * 4] * b[j] + a[i * 4 + 1] * b[4 + j] + a[i * 4 + 2] * b[2 * 4 + j] + a[i * 4 + 3] * b[3 * 4 + j];
        }
    }
    out
}

/// R_RotateForEntity: generates an orientation for an entity and viewParms.
/// Does NOT produce any GL calls. Called by both the front end and the back
/// end.
pub(crate) fn R_RotateForEntity(ent: &trRefEntity_t, viewParms: &viewParms_t, or: &mut orientationr_t) {
    let mut glMatrix = [0f32; 16];
    let mut delta = [0f32; 3];
    let axisLength: f32;

    if ent.e.reType != RT_MODEL {
        *or = viewParms.world;
        return;
    }

    VectorCopy(&ent.e.origin, &mut or.origin);

    VectorCopy(&ent.e.axis[0], &mut or.axis[0]);
    VectorCopy(&ent.e.axis[1], &mut or.axis[1]);
    VectorCopy(&ent.e.axis[2], &mut or.axis[2]);

    glMatrix[0] = or.axis[0][0];
    glMatrix[4] = or.axis[1][0];
    glMatrix[8] = or.axis[2][0];
    glMatrix[12] = or.origin[0];

    glMatrix[1] = or.axis[0][1];
    glMatrix[5] = or.axis[1][1];
    glMatrix[9] = or.axis[2][1];
    glMatrix[13] = or.origin[1];

    glMatrix[2] = or.axis[0][2];
    glMatrix[6] = or.axis[1][2];
    glMatrix[10] = or.axis[2][2];
    glMatrix[14] = or.origin[2];

    glMatrix[3] = 0.0;
    glMatrix[7] = 0.0;
    glMatrix[11] = 0.0;
    glMatrix[15] = 1.0;

    or.modelMatrix = myGlMultMatrix(&glMatrix, &viewParms.world.modelMatrix);

    // calculate the viewer origin in the model's space
    // needed for fog, specular, and environment mapping
    VectorSubtract(&viewParms.or.origin, &or.origin, &mut delta);

    // compensate for scale in the axes if necessary
    if ent.e.nonNormalizedAxes != 0 {
        let l = VectorLength(&ent.e.axis[0]);
        if l == 0.0 {
            axisLength = 0.0;
        } else {
            axisLength = 1.0f32 / l;
        }
    } else {
        axisLength = 1.0f32;
    }

    or.viewOrigin[0] = DotProduct(&delta, &or.axis[0]) * axisLength;
    or.viewOrigin[1] = DotProduct(&delta, &or.axis[1]) * axisLength;
    or.viewOrigin[2] = DotProduct(&delta, &or.axis[2]) * axisLength;
}

/// R_RotateForViewer: sets up the modelview matrix for a given viewParm
pub(crate) fn R_RotateForViewer(r: &mut Renderer) {
    let mut viewerMatrix = [0f32; 16];

    r.tr.or = orientationr_t::default();
    r.tr.or.axis[0][0] = 1.0;
    r.tr.or.axis[1][1] = 1.0;
    r.tr.or.axis[2][2] = 1.0;
    r.tr.or.viewOrigin = r.tr.viewParms.or.origin;

    // transform by the camera placement
    let origin = r.tr.viewParms.or.origin;

    let ax = &r.tr.viewParms.or.axis;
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
    r.tr.or.modelMatrix = myGlMultMatrix(&viewerMatrix, &s_flipMatrix);

    r.tr.viewParms.world = r.tr.or;
}

fn SetFarClip(r: &mut Renderer) {
    let mut farthestCornerDistance: f32;

    // if not rendering the world (icons, menus, etc)
    // set a 2k far clip plane
    if r.tr.refdef.rdflags & RDF_NOWORLDMODEL != 0 {
        r.tr.viewParms.zFar = 2048.0;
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
            v[0] = r.tr.viewParms.visBounds[0][0];
        } else {
            v[0] = r.tr.viewParms.visBounds[1][0];
        }

        if i & 2 != 0 {
            v[1] = r.tr.viewParms.visBounds[0][1];
        } else {
            v[1] = r.tr.viewParms.visBounds[1][1];
        }

        if i & 4 != 0 {
            v[2] = r.tr.viewParms.visBounds[0][2];
        } else {
            v[2] = r.tr.viewParms.visBounds[1][2];
        }

        VectorSubtract(&v, &r.tr.viewParms.or.origin, &mut vecTo);

        let distance = vecTo[0] * vecTo[0] + vecTo[1] * vecTo[1] + vecTo[2] * vecTo[2];

        if distance > farthestCornerDistance {
            farthestCornerDistance = distance;
        }
    }
    r.tr.viewParms.zFar = (farthestCornerDistance as f64).sqrt() as f32;
}

pub(crate) fn R_SetupProjection(r: &mut Renderer) {
    // dynamically compute far clip plane distance
    SetFarClip(r);

    //
    // set up projection matrix
    //
    let zNear = r_znear.get().value();
    let zFar = r.tr.viewParms.zFar;

    let ymax = (zNear as f64 * q3core::libm::tan(r.tr.refdef.fov_y as f64 * M_PI / 360.0f32 as f64)) as f32;
    let ymin = -ymax;

    let xmax = (zNear as f64 * q3core::libm::tan(r.tr.refdef.fov_x as f64 * M_PI / 360.0f32 as f64)) as f32;
    let xmin = -xmax;

    let width = xmax - xmin;
    let height = ymax - ymin;
    let depth = zFar - zNear;

    let m = &mut r.tr.viewParms.projectionMatrix;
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
pub(crate) fn R_SetupFrustum(r: &mut Renderer) {
    let vp = &mut r.tr.viewParms;
    let axis = vp.or.axis;

    let mut ang = ((vp.fovX / 180.0f32) as f64 * M_PI * 0.5f32 as f64) as f32;
    let mut xs = q3core::libm::sin(ang as f64) as f32;
    let mut xc = q3core::libm::cos(ang as f64) as f32;

    VectorScale(&axis[0], xs, &mut vp.frustum[0].normal);
    let n = vp.frustum[0].normal;
    VectorMA(&n, xc, &axis[1], &mut vp.frustum[0].normal);

    VectorScale(&axis[0], xs, &mut vp.frustum[1].normal);
    let n = vp.frustum[1].normal;
    VectorMA(&n, -xc, &axis[1], &mut vp.frustum[1].normal);

    ang = ((vp.fovY / 180.0f32) as f64 * M_PI * 0.5f32 as f64) as f32;
    xs = q3core::libm::sin(ang as f64) as f32;
    xc = q3core::libm::cos(ang as f64) as f32;

    VectorScale(&axis[0], xs, &mut vp.frustum[2].normal);
    let n = vp.frustum[2].normal;
    VectorMA(&n, xc, &axis[2], &mut vp.frustum[2].normal);

    VectorScale(&axis[0], xs, &mut vp.frustum[3].normal);
    let n = vp.frustum[3].normal;
    VectorMA(&n, -xc, &axis[2], &mut vp.frustum[3].normal);

    for i in 0..4 {
        vp.frustum[i].type_ = PLANE_NON_AXIAL as byte;
        vp.frustum[i].dist = DotProduct(&vp.or.origin, &vp.frustum[i].normal);
        SetPlaneSignbits(&mut vp.frustum[i]);
    }
}

pub(crate) fn R_MirrorPoint(in_: &[f32], surface: &orientation_t, camera: &orientation_t) -> vec3_t {
    let mut local = [0f32; 3];
    let mut transformed = [0f32; 3];

    VectorSubtract(&first3(in_), &surface.origin, &mut local);

    VectorClear(&mut transformed);
    for i in 0..3 {
        let d = DotProduct(&local, &surface.axis[i]);
        let t = transformed;
        VectorMA(&t, d, &camera.axis[i], &mut transformed);
    }

    let mut out = [0f32; 3];
    VectorAdd(&transformed, &camera.origin, &mut out);
    out
}

pub(crate) fn R_MirrorVector(in_: &[f32], surface: &orientation_t, camera: &orientation_t) -> vec3_t {
    let mut out = [0f32; 3];
    for i in 0..3 {
        let d = DotProduct(&first3(in_), &surface.axis[i]);
        let o = out;
        VectorMA(&o, d, &camera.axis[i], &mut out);
    }
    out
}

/// R_PlaneForSurface: the plane of a surface (zeroed with normal (1,0,0)
/// for a surface type without one)
pub(crate) fn R_PlaneForSurface(r: &Renderer, surfType: SurfRef) -> cplane_t {
    let mut plane4 = [0f32; 4];
    let mut plane: cplane_t = cplane_t::default();

    match surfType {
        SurfRef::World(s) => match &r.tr.world.as_ref().unwrap().surfaces[s].data {
            SurfData::Face(face) => {
                plane = face.plane;
            }
            SurfData::Triangles(tri) => {
                let v1 = &tri.verts[tri.indexes[0] as usize];
                let v2 = &tri.verts[tri.indexes[1] as usize];
                let v3 = &tri.verts[tri.indexes[2] as usize];
                let _ = PlaneFromPoints(&mut plane4, &v1.xyz, &v2.xyz, &v3.xyz);
                VectorCopy(&first3(&plane4), &mut plane.normal);
                plane.dist = plane4[3];
            }
            _ => {
                plane.normal[0] = 1.0;
            }
        },
        SurfRef::Poly(p) => {
            let first = r.backEndData.polys[p].firstVert;
            let verts = &r.backEndData.polyVerts;
            let _ = PlaneFromPoints(&mut plane4, &verts[first].xyz, &verts[first + 1].xyz, &verts[first + 2].xyz);
            VectorCopy(&first3(&plane4), &mut plane.normal);
            plane.dist = plane4[3];
        }
        _ => {
            plane.normal[0] = 1.0;
        }
    }
    plane
}

/// R_GetPortalOrientations: entityNum is the entity that the portal
/// surface is a part of, which may be moving and rotating. Returns the
/// surface and camera orientations, the pvsOrigin, and whether it is a
/// mirror, or None if there is no portal entity.
pub(crate) fn R_GetPortalOrientations(
    r: &mut Renderer,
    drawSurf: &drawSurf_t,
    entityNum: c_int,
) -> Option<(orientation_t, orientation_t, vec3_t, qboolean)> {
    let mut originalPlane: cplane_t;
    let mut plane: cplane_t = cplane_t::default();
    let mut d: f32;
    let mut transformed = [0f32; 3];
    let mut surface = orientation_t::default();
    let mut camera = orientation_t::default();
    let mut pvsOrigin = [0f32; 3];

    // create plane axis for the portal we are seeing
    originalPlane = R_PlaneForSurface(r, drawSurf.surface);

    // rotate the plane if necessary
    if entityNum != ENTITYNUM_WORLD {
        r.tr.currentEntityNum = entityNum;
        r.tr.currentEntity = r.tr.refdef.ent(entityNum);

        // get the orientation of the entity
        R_RotateForEntity(&r.backEndData.entities[r.tr.currentEntity], &r.tr.viewParms, &mut r.tr.or);

        // rotate the plane, but keep the non-rotated version for matching
        // against the portalSurface entities
        plane.normal = R_LocalNormalToWorld(r, &originalPlane.normal);
        plane.dist = originalPlane.dist + DotProduct(&plane.normal, &r.tr.or.origin);

        // translate the original plane
        originalPlane.dist = originalPlane.dist + DotProduct(&originalPlane.normal, &r.tr.or.origin);
    } else {
        plane = originalPlane;
    }

    VectorCopy(&plane.normal, &mut surface.axis[0]);
    let a0 = surface.axis[0];
    PerpendicularVector(&mut surface.axis[1], &a0);
    let a1 = surface.axis[1];
    CrossProduct(&a0, &a1, &mut surface.axis[2]);

    // locate the portal entity closest to this plane.
    // origin will be the origin of the portal, origin2 will be
    // the origin of the camera
    for i in 0..r.tr.refdef.num_entities {
        let e = &r.backEndData.entities[r.tr.refdef.ent(i)].e;
        if e.reType != RT_PORTALSURFACE {
            continue;
        }

        d = DotProduct(&e.origin, &originalPlane.normal) - originalPlane.dist;
        if d > 64.0 || d < -64.0 {
            continue;
        }

        // get the pvsOrigin from the entity
        VectorCopy(&e.oldorigin, &mut pvsOrigin);

        // if the entity is just a mirror, don't use as a camera point
        if e.oldorigin[0] == e.origin[0] && e.oldorigin[1] == e.origin[1] && e.oldorigin[2] == e.origin[2] {
            VectorScale(&plane.normal, plane.dist, &mut surface.origin);
            VectorCopy(&surface.origin, &mut camera.origin);
            camera.axis[0] = from_origin(&surface.axis[0]);
            VectorCopy(&surface.axis[1], &mut camera.axis[1]);
            VectorCopy(&surface.axis[2], &mut camera.axis[2]);

            return Some((surface, camera, pvsOrigin, qtrue));
        }

        // project the origin onto the surface plane to get
        // an origin point we can rotate around
        d = DotProduct(&e.origin, &plane.normal) - plane.dist;
        VectorMA(&e.origin, -d, &surface.axis[0], &mut surface.origin);

        // now get the camera origin and orientation
        VectorCopy(&e.oldorigin, &mut camera.origin);
        AxisCopy(&e.axis, &mut camera.axis);
        camera.axis[0] = from_origin(&camera.axis[0]);
        camera.axis[1] = from_origin(&camera.axis[1]);

        // optionally rotate
        if e.oldframe != 0 {
            // if a speed is specified
            if e.frame != 0 {
                // continuous rotate
                d = (r.tr.refdef.time as f32 / 1000.0f32) * e.frame as f32;
                VectorCopy(&camera.axis[1], &mut transformed);
                let a0 = camera.axis[0];
                RotatePointAroundVector(&mut camera.axis[1], &a0, &transformed, d);
                let a1 = camera.axis[1];
                CrossProduct(&a0, &a1, &mut camera.axis[2]);
            } else {
                // bobbing rotate, with skinNum being the rotation offset
                d = q3core::libm::sin((r.tr.refdef.time as f32 * 0.003f32) as f64) as f32;
                d = e.skinNum as f32 + d * 4.0f32;
                VectorCopy(&camera.axis[1], &mut transformed);
                let a0 = camera.axis[0];
                RotatePointAroundVector(&mut camera.axis[1], &a0, &transformed, d);
                let a1 = camera.axis[1];
                CrossProduct(&a0, &a1, &mut camera.axis[2]);
            }
        } else if e.skinNum != 0 {
            d = e.skinNum as f32;
            VectorCopy(&camera.axis[1], &mut transformed);
            let a0 = camera.axis[0];
            RotatePointAroundVector(&mut camera.axis[1], &a0, &transformed, d);
            let a1 = camera.axis[1];
            CrossProduct(&a0, &a1, &mut camera.axis[2]);
        }
        return Some((surface, camera, pvsOrigin, qfalse));
    }

    // if we didn't locate a portal entity, don't render anything.
    // We don't want to just treat it as a mirror, because without a
    // portal entity the server won't have communicated a proper entity set
    // in the snapshot

    // unfortunately, with local movement prediction it is easily possible
    // to see a surface before the server has communicated the matching
    // portal surface entity, so we don't want to print anything here...

    None
}

fn IsMirror(r: &mut Renderer, drawSurf: &drawSurf_t, entityNum: c_int) -> qboolean {
    let mut originalPlane: cplane_t;
    let mut plane: cplane_t = cplane_t::default();

    // create plane axis for the portal we are seeing
    originalPlane = R_PlaneForSurface(r, drawSurf.surface);

    // rotate the plane if necessary
    if entityNum != ENTITYNUM_WORLD {
        r.tr.currentEntityNum = entityNum;
        r.tr.currentEntity = r.tr.refdef.ent(entityNum);

        // get the orientation of the entity
        R_RotateForEntity(&r.backEndData.entities[r.tr.currentEntity], &r.tr.viewParms, &mut r.tr.or);

        // rotate the plane, but keep the non-rotated version for matching
        // against the portalSurface entities
        plane.normal = R_LocalNormalToWorld(r, &originalPlane.normal);
        plane.dist = originalPlane.dist + DotProduct(&plane.normal, &r.tr.or.origin);

        // translate the original plane
        originalPlane.dist = originalPlane.dist + DotProduct(&originalPlane.normal, &r.tr.or.origin);
    } else {
        plane = originalPlane;
    }
    let _ = plane;

    // locate the portal entity closest to this plane.
    // origin will be the origin of the portal, origin2 will be
    // the origin of the camera
    for i in 0..r.tr.refdef.num_entities {
        let e = &r.backEndData.entities[r.tr.refdef.ent(i)].e;
        if e.reType != RT_PORTALSURFACE {
            continue;
        }

        let d = DotProduct(&e.origin, &originalPlane.normal) - originalPlane.dist;
        if d > 64.0 || d < -64.0 {
            continue;
        }

        // if the entity is just a mirror, don't use as a camera point
        if e.oldorigin[0] == e.origin[0] && e.oldorigin[1] == e.origin[1] && e.oldorigin[2] == e.origin[2] {
            return qtrue;
        }

        return qfalse;
    }
    qfalse
}

/// SurfIsOffscreen: determines if a surface is completely offscreen.
fn SurfIsOffscreen(r: &mut Renderer, drawSurf: &drawSurf_t) -> qboolean {
    let mut shortest: f32 = 100000000.0;
    let mut numTriangles: c_int;
    let mut pointOr: c_uint = 0;
    let mut pointAnd: c_uint = !0u32;

    R_RotateForViewer(r);

    let (entityNum, shader, fogNum, _dlighted) = R_DecomposeSort(r, drawSurf.sort);
    RB_BeginSurface(r, shader, fogNum);
    rb_surface(r, drawSurf.surface);

    // assert( tess.numVertexes < 128 ): compiled out (NDEBUG)

    for i in 0..r.tess.numVertexes as usize {
        let mut pointFlags: c_uint = 0;

        let (_eye, clip) =
            R_TransformModelToClip(&r.tess.xyz[i], &r.tr.or.modelMatrix, &r.tr.viewParms.projectionMatrix);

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
    numTriangles = r.tess.numIndexes / 3;

    let mut i = 0;
    while i < r.tess.numIndexes {
        let mut normal = [0f32; 3];

        let idx = r.tess.indexes[i as usize] as usize;
        VectorSubtract(&first3(&r.tess.xyz[idx]), &r.tr.viewParms.or.origin, &mut normal);

        let len = VectorLengthSquared(&normal); // lose the sqrt
        if len < shortest {
            shortest = len;
        }

        let dot = DotProduct(&normal, &first3(&r.tess.normal[idx]));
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
    if IsMirror(r, drawSurf, entityNum) != 0 {
        return qfalse;
    }

    let portalRange = r.tr.shaders[r.tess.shader].portalRange;
    if shortest > portalRange * portalRange {
        return qtrue;
    }

    qfalse
}

/// R_MirrorViewBySurface: returns qtrue if another view has been rendered
pub(crate) fn R_MirrorViewBySurface(r: &mut Renderer, drawSurf: &drawSurf_t, entityNum: c_int) -> qboolean {
    // don't recursively mirror
    if r.tr.viewParms.isPortal != 0 {
        ri_printf!(PRINT_DEVELOPER, "WARNING: recursive mirror/portal found\n");
        return qfalse;
    }

    if r_noportals.get().integer() != 0 || r_fastsky.get().integer() == 1 {
        return qfalse;
    }

    // trivially reject portal/mirror
    if SurfIsOffscreen(r, drawSurf) != 0 {
        return qfalse;
    }

    // save old viewParms so we can return to it after the mirror view
    let oldParms: viewParms_t = r.tr.viewParms;

    let mut newParms: viewParms_t = r.tr.viewParms;
    newParms.isPortal = qtrue;
    let Some((surface, camera, pvsOrigin, mirror)) = R_GetPortalOrientations(r, drawSurf, entityNum) else {
        return qfalse; // bad portal, no portalentity
    };
    newParms.pvsOrigin = pvsOrigin;
    newParms.isMirror = mirror;

    newParms.or.origin = R_MirrorPoint(&oldParms.or.origin, &surface, &camera);

    newParms.portalPlane.normal = from_origin(&camera.axis[0]);
    newParms.portalPlane.dist = DotProduct(&camera.origin, &newParms.portalPlane.normal);

    newParms.or.axis[0] = R_MirrorVector(&oldParms.or.axis[0], &surface, &camera);
    newParms.or.axis[1] = R_MirrorVector(&oldParms.or.axis[1], &surface, &camera);
    newParms.or.axis[2] = R_MirrorVector(&oldParms.or.axis[2], &surface, &camera);

    // OPTIMIZE: restrict the viewport on the mirrored view

    // render the mirror view
    R_RenderView(r, &newParms);

    r.tr.viewParms = oldParms;

    qtrue
}

/// R_SpriteFogNum: see if a sprite is inside a fog volume
pub(crate) fn R_SpriteFogNum(r: &Renderer, ent: EntIdx) -> c_int {
    if r.tr.refdef.rdflags & RDF_NOWORLDMODEL != 0 {
        return 0;
    }

    let ent = &r.backEndData.entities[ent];
    let world = r.tr.world.as_ref().unwrap();
    for i in 1..(world.fogs.len() as c_int) {
        let fog = &world.fogs[i as usize];
        let mut j = 0;
        while j < 3 {
            if ent.e.origin[j] - ent.e.radius >= fog.bounds[1][j] {
                break;
            }
            if ent.e.origin[j] + ent.e.radius <= fog.bounds[0][j] {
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

// this parameter defines the cutoff between using quick sort and
// insertion sort for arrays; arrays with lengths shorter or equal to the
// below value use insertion sort
const CUTOFF: isize = 8; // testing shows that this is good value

fn shortsort(a: &mut [drawSurf_t], lo: isize, mut hi: isize) {
    while hi > lo {
        let mut max = lo;
        let mut p = lo + 1;
        while p <= hi {
            if a[p as usize].sort > a[max as usize].sort {
                max = p;
            }
            p += 1;
        }
        a.swap(max as usize, hi as usize);
        hi -= 1;
    }
}

/// qsortFast: sort the array. Lifted from the microsoft lib source in the
/// C; the same algorithm, comparisons and swaps, so equal keys end up in
/// the same order.
pub(crate) fn qsortFast(a: &mut [drawSurf_t]) {
    let mut lo: isize;
    let mut hi: isize; // ends of sub-array currently sorting
    let mut mid: isize; // points to middle of subarray
    let mut loguy: isize;
    let mut higuy: isize; // traveling pointers for partition step
    let mut size: isize; // size of the sub-array
    let mut lostk = [0isize; 30];
    let mut histk = [0isize; 30];
    let mut stkptr: isize; // stack for saving sub-array to be processed

    // Note: the number of stack entries required is no more than
    // 1 + log2(size), so 30 is sufficient for any array

    if a.len() < 2 {
        return; // nothing to do
    }

    stkptr = 0; // initialize stack

    lo = 0;
    hi = a.len() as isize - 1; // initialize limits

    // this entry point is for pseudo-recursion calling: setting
    // lo and hi and jumping to here is like recursion, but stkptr is
    // preserved, locals aren't, so we preserve stuff on the stack
    'recurse: loop {
        size = hi - lo + 1; // number of el's to sort

        // below a certain size, it is faster to use a O(n^2) sorting method
        if size <= CUTOFF {
            shortsort(a, lo, hi);
        } else {
            // First we pick a partititioning element: the middle one.
            mid = lo + size / 2; // find middle element
            a.swap(mid as usize, lo as usize); // swap it to beginning of array

            // We now wish to partition the array into three pieces, one
            // consisiting of elements <= partition element, one of elements
            // equal to the parition element, and one of element >= to it.

            loguy = lo;
            higuy = hi + 1;

            // Note that higuy decreases and loguy increases on every iteration,
            // so loop must terminate.
            loop {
                // lo <= loguy < hi, lo < higuy <= hi + 1,
                // A[i] <= A[lo] for lo <= i <= loguy,
                // A[i] >= A[lo] for higuy <= i <= hi

                loop {
                    loguy += 1;
                    if !(loguy <= hi && a[loguy as usize].sort <= a[lo as usize].sort) {
                        break;
                    }
                }

                // lo < loguy <= hi+1, A[i] <= A[lo] for lo <= i < loguy,
                // either loguy > hi or A[loguy] > A[lo]

                loop {
                    higuy -= 1;
                    if !(higuy > lo && a[higuy as usize].sort >= a[lo as usize].sort) {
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

                a.swap(loguy as usize, higuy as usize);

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

            a.swap(lo as usize, higuy as usize); // put partition element in place

            // OK, now we have the following:
            //    A[i] >= A[higuy] for loguy <= i <= hi,
            //    A[i] <= A[higuy] for lo <= i < higuy
            //    A[i] = A[lo] for higuy <= i < loguy

            // We've finished the partition, now we want to sort the subarrays
            // [lo, higuy-1] and [loguy, hi].
            // We do the smaller one first to minimize stack usage.
            // We only sort arrays of length 2 or more.

            // the C's `higuy - 1 - lo >= hi - loguy` on char pointers, in
            // elements (the element is wider than one byte)
            if higuy - lo > hi - loguy {
                if lo + 1 < higuy {
                    lostk[stkptr as usize] = lo;
                    histk[stkptr as usize] = higuy - 1;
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

                if lo + 1 < higuy {
                    hi = higuy - 1;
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

pub(crate) fn R_AddDrawSurf(r: &mut Renderer, surface: SurfRef, shader: ShaderId, fogIndex: c_int, dlightMap: c_int) {
    // instead of checking for overflow, we just mask the index
    // so it wraps around
    let index = r.tr.refdef.numDrawSurfs & DRAWSURF_MASK;
    // the sort data is packed into a single 32 bit value so it can be
    // compared quickly during the qsorting process
    let sortedIndex = r.tr.shaders[shader].sortedIndex;
    let ds = r.tr.refdef.drawSurf(index);
    r.backEndData.drawSurfs[ds].sort =
        ((sortedIndex << QSORT_SHADERNUM_SHIFT) | r.tr.shiftedEntityNum | (fogIndex << QSORT_FOGNUM_SHIFT) | dlightMap)
            as c_uint;
    r.backEndData.drawSurfs[ds].surface = surface;
    r.tr.refdef.numDrawSurfs = r.tr.refdef.numDrawSurfs.wrapping_add(1);
}

/// R_DecomposeSort: (entityNum, shader, fogNum, dlightMap)
pub(crate) fn R_DecomposeSort(r: &Renderer, sort: c_uint) -> (c_int, ShaderId, c_int, c_int) {
    let fogNum = ((sort >> QSORT_FOGNUM_SHIFT) & 31) as c_int;
    let shader = r.tr.sortedShaders[((sort >> QSORT_SHADERNUM_SHIFT) & (MAX_SHADERS as c_uint - 1)) as usize];
    let entityNum = ((sort >> QSORT_ENTITYNUM_SHIFT) & 1023) as c_int;
    let dlightMap = (sort & 3) as c_int;
    (entityNum, shader, fogNum, dlightMap)
}

/// R_SortDrawSurfs: sorts `backEndData.drawSurfs[first..first + numDrawSurfs]`
pub(crate) fn R_SortDrawSurfs(r: &mut Renderer, first: usize, mut numDrawSurfs: c_int) {
    // it is possible for some views to not have any surfaces
    if numDrawSurfs < 1 {
        // we still need to add it for hyperspace cases
        R_AddDrawSurfCmd(r, first, numDrawSurfs);
        return;
    }

    // if we overflowed MAX_DRAWSURFS, the drawsurfs
    // wrapped around in the buffer and we will be missing
    // the first surfaces, not the last ones
    if numDrawSurfs > MAX_DRAWSURFS {
        numDrawSurfs = MAX_DRAWSURFS;
    }

    // sort the drawsurfs by sort type, then orientation, then shader
    qsortFast(&mut r.backEndData.drawSurfs[first..first + numDrawSurfs as usize]);

    // check for any pass through drawing, which
    // may cause another view to be rendered first
    for i in 0..numDrawSurfs {
        let ds = r.backEndData.drawSurfs[first + i as usize];
        let (entityNum, shader, _fogNum, _dlighted) = R_DecomposeSort(r, ds.sort);

        let (sort, name) = (r.tr.shaders[shader].sort, r.tr.shaders[shader].name);
        if sort > SS_PORTAL as f32 {
            break;
        }

        // no shader should ever have this sort type
        if sort == SS_BAD as f32 {
            ri_error!(ERR_DROP, "Shader '%s'with sort == SS_BAD", name);
        }

        // if the mirror was completely clipped away, we may need to check another surface
        if R_MirrorViewBySurface(r, &ds, entityNum) != 0 {
            // this is a debug option to see exactly what is being mirrored
            if r_portalOnly.get().integer() != 0 {
                return;
            }
            break; // only one mirror view at a time
        }
    }

    R_AddDrawSurfCmd(r, first, numDrawSurfs);
}

pub(crate) fn R_AddEntitySurfaces(r: &mut Renderer) {
    if r_drawentities.get().integer() == 0 {
        return;
    }

    r.tr.currentEntityNum = 0;
    while r.tr.currentEntityNum < r.tr.refdef.num_entities {
        let ent = r.tr.refdef.ent(r.tr.currentEntityNum);
        r.tr.currentEntity = ent;

        r.backEndData.entities[ent].needDlights = qfalse;
        let e = r.backEndData.entities[ent].e;

        // preshift the value we are going to OR into the drawsurf sort
        r.tr.shiftedEntityNum = r.tr.currentEntityNum << QSORT_ENTITYNUM_SHIFT;

        //
        // the weapon model must be handled special --
        // we don't want the hacked weapon position showing in
        // mirrors, because the true body position will already be drawn
        //
        if (e.renderfx & RF_FIRST_PERSON) != 0 && r.tr.viewParms.isPortal != 0 {
            r.tr.currentEntityNum += 1;
            continue;
        }

        // simple generated models, like sprites and beams, are not culled
        match e.reType {
            RT_PORTALSURFACE => {} // don't draw anything
            RT_SPRITE | RT_BEAM | RT_LIGHTNING | RT_RAIL_CORE | RT_RAIL_RINGS => {
                // self blood sprites, talk balloons, etc should not be drawn in the primary
                // view.  We can't just do this check for all entities, because md3
                // entities may still want to cast shadows from them
                if (e.renderfx & RF_THIRD_PERSON) != 0 && r.tr.viewParms.isPortal == 0 {
                    r.tr.currentEntityNum += 1;
                    continue;
                }
                let shader = R_GetShaderByHandle(r, e.customShader);
                let fogNum = R_SpriteFogNum(r, ent);
                R_AddDrawSurf(r, SurfRef::Entity, shader, fogNum, 0);
            }

            RT_MODEL => {
                // we must set up parts of tr.or for model culling
                R_RotateForEntity(&r.backEndData.entities[ent], &r.tr.viewParms, &mut r.tr.or);

                let model = R_GetModelByHandle(r, e.hModel);
                r.tr.currentModel = Some(model);
                match r.tr.models[model].type_ {
                    MOD_MESH => R_AddMD3Surfaces(r, ent),
                    MOD_BRUSH => R_AddBrushModelSurfaces(r, ent),
                    MOD_BAD => {
                        // null model axis
                        if !((e.renderfx & RF_THIRD_PERSON) != 0 && r.tr.viewParms.isPortal == 0) {
                            let _shader = R_GetShaderByHandle(r, e.customShader);
                            R_AddDrawSurf(r, SurfRef::Entity, r.tr.defaultShader, 0, 0);
                        }
                    }
                    _ => {
                        ri_error!(ERR_DROP, "R_AddEntitySurfaces: Bad modeltype");
                    }
                }
            }
            _ => {
                ri_error!(ERR_DROP, "R_AddEntitySurfaces: Bad reType");
            }
        }
        r.tr.currentEntityNum += 1;
    }
}

pub(crate) fn R_GenerateDrawSurfs(r: &mut Renderer) {
    R_AddWorldSurfaces(r);

    R_AddPolygonSurfaces(r);

    // set the projection matrix with the minimum zfar
    // now that we have the world bounded
    // this needs to be done before entities are
    // added, because they use the projection
    // matrix for lod calculation
    R_SetupProjection(r);

    R_AddEntitySurfaces(r);
}

pub(crate) fn R_DebugPolygon(r: &mut Renderer, color: c_int, points: &[vec3_t]) {
    GL_State(r, (GLS_DEPTHMASK_TRUE | GLS_SRCBLEND_ONE | GLS_DSTBLEND_ONE) as c_ulong);

    // draw solid shade

    set_color(&mut r.glState.gl, (color & 1) as f32, ((color >> 1) & 1) as f32, ((color >> 2) & 1) as f32, 1.0);
    let polygon = |g: &crate::draw::Gl| -> Vec<crate::draw::Vertex> { points.iter().map(|&p| vertex(g, p)).collect() };
    let v = polygon(&r.glState.gl);
    draw_prim(&r.glState.gl, Prim::Polygon, &v);

    // draw wireframe outline
    GL_State(r, (GLS_POLYMODE_LINE | GLS_DEPTHMASK_TRUE | GLS_SRCBLEND_ONE | GLS_DSTBLEND_ONE) as c_ulong);
    r.glState.gl.depth_range = (0.0, 0.0);
    set_color(&mut r.glState.gl, 1.0, 1.0, 1.0, 1.0);
    let v = polygon(&r.glState.gl);
    draw_prim(&r.glState.gl, Prim::Polygon, &v);
    r.glState.gl.depth_range = (0.0, 1.0);
}

/// R_DebugGraphics: visualization aid for movement clipping debugging
pub(crate) fn R_DebugGraphics(r: &mut Renderer) {
    if r_debugSurface.get().integer() == 0 {
        return;
    }

    // the render thread can't make callbacks to the main thread
    R_SyncRenderThread(r);

    GL_Bind(r, Some(r.tr.whiteImage));
    GL_Cull(r, CT_FRONT_SIDED as c_int);
    for (color, points) in crate::scene_stream::debug_surface(r) {
        R_DebugPolygon(r, color, &points);
    }
}

/// R_RenderView: a view may be either the actual camera view, or a mirror
/// / remote location
pub(crate) fn R_RenderView(r: &mut Renderer, parms: &viewParms_t) {
    if parms.viewportWidth <= 0 || parms.viewportHeight <= 0 {
        return;
    }

    r.tr.viewCount += 1;

    r.tr.viewParms = *parms;
    r.tr.viewParms.frameSceneNum = r.tr.frameSceneNum;
    r.tr.viewParms.frameCount = r.tr.frameCount;

    let firstDrawSurf = r.tr.refdef.numDrawSurfs;

    r.tr.viewCount += 1;

    // set viewParms.world
    R_RotateForViewer(r);

    R_SetupFrustum(r);

    R_GenerateDrawSurfs(r);

    let first = r.tr.refdef.drawSurf(firstDrawSurf);
    R_SortDrawSurfs(r, first, r.tr.refdef.numDrawSurfs - firstDrawSurf);

    // draw main system development information (surface outlines, etc)
    R_DebugGraphics(r);
}

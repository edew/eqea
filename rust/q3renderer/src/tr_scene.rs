//! tr_scene.c: building a scene (entities, dynamic lights, polys) in the
//! back end's frame data, and RE_RenderScene, which sets up the first view
//! of a scene and renders it.
//!
//! Found in the C: nothing undefined on the paths the port keeps.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
use crate::shared::*;
use crate::tr_main::Renderer;

use crate::tr_init::{r_dynamiclight, r_norefresh, r_vertexLight};
use crate::tr_main::{R_AddDrawSurf, R_RenderView};
use crate::tr_shader::R_GetShaderByHandle;
use q3shared::q_math::AddPointToBounds;

/// tr_scene.c's file statics, in the [`Renderer`](crate::tr_main::Renderer).
#[derive(Clone)]
pub struct SceneState {
    pub(crate) r_firstSceneDrawSurf: c_int,
    pub(crate) r_numdlights: c_int,
    pub(crate) r_firstSceneDlight: c_int,
    pub(crate) r_numentities: c_int,
    pub(crate) r_firstSceneEntity: c_int,
    pub(crate) r_numpolys: c_int,
    pub(crate) r_firstScenePoly: c_int,
    pub(crate) r_numpolyverts: c_int,
}

impl SceneState {
    pub(crate) const fn new() -> Self {
        SceneState {
            r_firstSceneDrawSurf: 0,
            r_numdlights: 0,
            r_firstSceneDlight: 0,
            r_numentities: 0,
            r_firstSceneEntity: 0,
            r_numpolys: 0,
            r_firstScenePoly: 0,
            r_numpolyverts: 0,
        }
    }
}

/// Start the next frame's commands and scenes. (With no render thread
/// there is one set of buffers.)
pub(crate) fn R_ToggleSmpFrame(r: &mut Renderer) {
    r.backEndData.commands.used = 0;

    r.scene.r_firstSceneDrawSurf = 0;

    r.scene.r_numdlights = 0;
    r.scene.r_firstSceneDlight = 0;

    r.scene.r_numentities = 0;
    r.scene.r_firstSceneEntity = 0;

    r.scene.r_numpolys = 0;
    r.scene.r_firstScenePoly = 0;

    r.scene.r_numpolyverts = 0;
}

pub(crate) fn RE_ClearScene(r: &mut Renderer) {
    r.scene.r_firstSceneDlight = r.scene.r_numdlights;
    r.scene.r_firstSceneEntity = r.scene.r_numentities;
    r.scene.r_firstScenePoly = r.scene.r_numpolys;
}

/*
===========================================================================

DISCRETE POLYS

===========================================================================
*/

/// R_AddPolygonSurfaces: adds all the scene's polys into this view's
/// drawsurf list
pub(crate) fn R_AddPolygonSurfaces(r: &mut Renderer) {
    r.tr.currentEntityNum = ENTITYNUM_WORLD;
    r.tr.shiftedEntityNum = r.tr.currentEntityNum << QSORT_ENTITYNUM_SHIFT;

    for i in 0..r.tr.refdef.numPolys {
        let p = r.tr.refdef.poly(i);
        let (hShader, fogIndex) = (r.backEndData.polys[p].hShader, r.backEndData.polys[p].fogIndex);
        let sh = R_GetShaderByHandle(r, hShader);
        R_AddDrawSurf(r, SurfRef::Poly(p), sh, fogIndex, qfalse as c_int);
    }
}

/// RE_AddPolyToScene: `numPolys` polys of `verts.len()` vertices each, in
/// `verts` one after another
pub(crate) fn RE_AddPolyToScene(r: &mut Renderer, hShader: qhandle_t, verts: &[polyVert_t], numPolys: c_int) {
    let numVerts = verts.len() as c_int;
    let mut fogIndex: c_int;
    let mut bounds = [[0f32; 3]; 2];

    if r.tr.registered == 0 {
        return;
    }

    if hShader == 0 {
        ri_printf!(PRINT_WARNING, "WARNING: RE_AddPolyToScene: NULL poly shader\n");
        return;
    }

    for j in 0..numPolys {
        if r.scene.r_numpolyverts + numVerts > r.init.max_polyverts || r.scene.r_numpolys >= r.init.max_polys {
            // NOTE TTimo this was initially a PRINT_WARNING
            // but it happens a lot with high fighting scenes and particles
            // since we don't plan on changing the const and making for room for those effects
            // simply cut this message to developer only
            ri_printf!(PRINT_DEVELOPER, "WARNING: RE_AddPolyToScene: r_max_polys or r_max_polyverts reached\n");
            return;
        }

        let p = r.scene.r_numpolys as usize;
        let first = r.scene.r_numpolyverts as usize;
        let bed = &mut r.backEndData;
        bed.polys[p] = srfPoly_t { hShader, fogIndex: 0, numVerts, firstVert: first };

        let n = numVerts as usize;
        let src = verts.get(n.wrapping_mul(j as usize)..).and_then(|v| v.get(..n)).unwrap_or(&[]);
        bed.polyVerts[first..first + src.len()].copy_from_slice(src);

        // done.
        r.scene.r_numpolys += 1;
        r.scene.r_numpolyverts += numVerts;

        // if no world is loaded
        let Some(world) = r.tr.world.as_ref() else {
            r.backEndData.polys[p].fogIndex = 0;
            continue;
        };
        // see if it is in a fog volume
        if world.fogs.len() == 1 {
            fogIndex = 0;
        } else {
            // find which fog volume the poly is in
            let pv = &r.backEndData.polyVerts[first..first + n];
            bounds[0] = pv[0].xyz;
            bounds[1] = pv[0].xyz;
            for v in &pv[1..] {
                let [mins, maxs] = &mut bounds;
                AddPointToBounds(&v.xyz, mins, maxs);
            }
            fogIndex = 1;
            while (fogIndex as usize) < world.fogs.len() {
                let fog = &world.fogs[fogIndex as usize];
                if bounds[1][0] >= fog.bounds[0][0]
                    && bounds[1][1] >= fog.bounds[0][1]
                    && bounds[1][2] >= fog.bounds[0][2]
                    && bounds[0][0] <= fog.bounds[1][0]
                    && bounds[0][1] <= fog.bounds[1][1]
                    && bounds[0][2] <= fog.bounds[1][2]
                {
                    break;
                }
                fogIndex += 1;
            }
            if fogIndex as usize == world.fogs.len() {
                fogIndex = 0;
            }
        }
        r.backEndData.polys[p].fogIndex = fogIndex;
    }
}

//=================================================================================

pub(crate) fn RE_AddRefEntityToScene(r: &mut Renderer, ent: &refEntity_t) {
    if r.tr.registered == 0 {
        return;
    }
    // https://zerowing.idsoftware.com/bugzilla/show_bug.cgi?id=402
    if r.scene.r_numentities >= ENTITYNUM_WORLD {
        return;
    }
    // reType is unsigned, so the C's `< 0` test is always false
    if ent.reType >= RT_MAX_REF_ENTITY_TYPE {
        ri_error!(ERR_DROP, "RE_AddRefEntityToScene: bad reType %i", ent.reType as c_int);
    }

    let e = &mut r.backEndData.entities[r.scene.r_numentities as usize];
    e.e = *ent;
    e.lightingCalculated = qfalse;

    r.scene.r_numentities += 1;
}

pub(crate) fn RE_AddDynamicLightToScene(
    r: &mut Renderer,
    org: &vec3_t,
    intensity: f32,
    red: f32,
    g: f32,
    b: f32,
    additive: c_int,
) {
    if r.tr.registered == 0 {
        return;
    }
    if r.scene.r_numdlights >= MAX_DLIGHTS {
        return;
    }
    if intensity <= 0.0 {
        return;
    }
    let dl = &mut r.backEndData.dlights[r.scene.r_numdlights as usize];
    r.scene.r_numdlights += 1;
    VectorCopy(org, &mut dl.origin);
    dl.radius = intensity;
    dl.color[0] = red;
    dl.color[1] = g;
    dl.color[2] = b;
    dl.additive = additive;
}

pub(crate) fn RE_AddLightToScene(r: &mut Renderer, org: &vec3_t, intensity: f32, red: f32, g: f32, b: f32) {
    RE_AddDynamicLightToScene(r, org, intensity, red, g, b, qfalse as c_int);
}

pub(crate) fn RE_AddAdditiveLightToScene(r: &mut Renderer, org: &vec3_t, intensity: f32, red: f32, g: f32, b: f32) {
    RE_AddDynamicLightToScene(r, org, intensity, red, g, b, qtrue as c_int);
}

/// RE_RenderScene: draw a 3D view into a part of the window, then return
/// to 2D drawing. Rendering a scene may require multiple views to be
/// rendered to handle mirrors.
pub(crate) fn RE_RenderScene(r: &mut Renderer, fd: &refdef_t) {
    let mut parms: viewParms_t;

    if r.tr.registered == 0 {
        return;
    }

    if r_norefresh.get().integer() != 0 {
        return;
    }

    let startTime = ri!(Milliseconds());

    if r.tr.world.is_none() && (fd.rdflags & RDF_NOWORLDMODEL) == 0 {
        ri_error!(ERR_DROP, "R_RenderScene: NULL worldmodel");
    }

    r.tr.refdef.text = fd.text;

    r.tr.refdef.x = fd.x;
    r.tr.refdef.y = fd.y;
    r.tr.refdef.width = fd.width;
    r.tr.refdef.height = fd.height;
    r.tr.refdef.fov_x = fd.fov_x;
    r.tr.refdef.fov_y = fd.fov_y;

    VectorCopy(&fd.vieworg, &mut r.tr.refdef.vieworg);
    VectorCopy(&fd.viewaxis[0], &mut r.tr.refdef.viewaxis[0]);
    VectorCopy(&fd.viewaxis[1], &mut r.tr.refdef.viewaxis[1]);
    VectorCopy(&fd.viewaxis[2], &mut r.tr.refdef.viewaxis[2]);

    r.tr.refdef.time = fd.time;
    r.tr.refdef.rdflags = fd.rdflags;

    // copy the areamask data over and note if it has changed, which
    // will force a reset of the visible leafs even if the view hasn't moved
    r.tr.refdef.areamaskModified = qfalse;
    if r.tr.refdef.rdflags & RDF_NOWORLDMODEL == 0 {
        // compare the area bits
        let mut areaDiff = false;
        for i in 0..(MAX_MAP_AREA_BYTES / 4) as usize {
            let d = &mut r.tr.refdef.areamask[i * 4..i * 4 + 4];
            let s = &fd.areamask[i * 4..i * 4 + 4];
            areaDiff |= d != s;
            d.copy_from_slice(s);
        }

        if areaDiff {
            // a door just opened or something
            r.tr.refdef.areamaskModified = qtrue;
        }
    }

    // derived info

    r.tr.refdef.floatTime = r.tr.refdef.time as f32 * 0.001f32;

    r.tr.refdef.numDrawSurfs = r.scene.r_firstSceneDrawSurf;
    r.tr.refdef.firstDrawSurf = 0;

    r.tr.refdef.num_entities = r.scene.r_numentities - r.scene.r_firstSceneEntity;
    r.tr.refdef.firstEntity = r.scene.r_firstSceneEntity as usize;

    r.tr.refdef.num_dlights = r.scene.r_numdlights - r.scene.r_firstSceneDlight;
    r.tr.refdef.firstDlight = r.scene.r_firstSceneDlight as usize;

    r.tr.refdef.numPolys = r.scene.r_numpolys - r.scene.r_firstScenePoly;
    r.tr.refdef.firstPoly = r.scene.r_firstScenePoly as usize;

    // turn off dynamic lighting globally by clearing all the
    // dlights if it needs to be disabled or if vertex lighting is enabled
    if r_dynamiclight.get().integer() == 0 || r_vertexLight.get().integer() == 1 {
        r.tr.refdef.num_dlights = 0;
    }

    // a single frame may have multiple scenes draw inside it --
    // a 3D game view, 3D status bar renderings, 3D menus, etc.
    // They need to be distinguished by the light flare code, because
    // the visibility state for a given surface may be different in
    // each scene / view.
    r.tr.frameSceneNum += 1;

    // setup view parms for the initial view
    //
    // set up viewport
    // The refdef takes 0-at-the-top y coordinates, so
    // convert to GL's 0-at-the-bottom space
    //
    parms = viewParms_t::default();
    parms.viewportX = r.tr.refdef.x;
    parms.viewportY = r.glConfig.vidHeight - (r.tr.refdef.y + r.tr.refdef.height);
    parms.viewportWidth = r.tr.refdef.width;
    parms.viewportHeight = r.tr.refdef.height;
    parms.isPortal = qfalse;

    parms.fovX = r.tr.refdef.fov_x;
    parms.fovY = r.tr.refdef.fov_y;

    VectorCopy(&fd.vieworg, &mut parms.or.origin);
    VectorCopy(&fd.viewaxis[0], &mut parms.or.axis[0]);
    VectorCopy(&fd.viewaxis[1], &mut parms.or.axis[1]);
    VectorCopy(&fd.viewaxis[2], &mut parms.or.axis[2]);

    VectorCopy(&fd.vieworg, &mut parms.pvsOrigin);

    R_RenderView(r, &mut parms);

    // the next scene rendered in this frame will tack on after this one
    r.scene.r_firstSceneDrawSurf = r.tr.refdef.numDrawSurfs;
    r.scene.r_firstSceneEntity = r.scene.r_numentities;
    r.scene.r_firstSceneDlight = r.scene.r_numdlights;
    r.scene.r_firstScenePoly = r.scene.r_numpolys;

    r.tr.frontEndMsec += ri!(Milliseconds()) - startTime;
}

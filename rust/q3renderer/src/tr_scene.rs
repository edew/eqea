//! tr_scene.c: building a scene (entities, dynamic lights, polys) in the
//! back end's frame data, and RE_RenderScene, which sets up the first view
//! of a scene and renders it.
//!
//! Found in the C: nothing undefined on the paths the port keeps.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
use crate::shared::*;

#[no_mangle]
pub static mut r_firstSceneDrawSurf: c_int = 0;

#[no_mangle]
pub static mut r_numdlights: c_int = 0;
#[no_mangle]
pub static mut r_firstSceneDlight: c_int = 0;

#[no_mangle]
pub static mut r_numentities: c_int = 0;
#[no_mangle]
pub static mut r_firstSceneEntity: c_int = 0;

#[no_mangle]
pub static mut r_numpolys: c_int = 0;
#[no_mangle]
pub static mut r_firstScenePoly: c_int = 0;

#[no_mangle]
pub static mut r_numpolyverts: c_int = 0;

#[no_mangle]
pub unsafe extern "C" fn R_ToggleSmpFrame() {
    if (*r_smp).integer != 0 {
        // use the other buffers next frame, because another CPU
        // may still be rendering into the current ones
        tr.smpFrame ^= 1;
    } else {
        tr.smpFrame = 0;
    }

    (*backEndData[tr.smpFrame as usize]).commands.used = 0;

    r_firstSceneDrawSurf = 0;

    r_numdlights = 0;
    r_firstSceneDlight = 0;

    r_numentities = 0;
    r_firstSceneEntity = 0;

    r_numpolys = 0;
    r_firstScenePoly = 0;

    r_numpolyverts = 0;
}

#[no_mangle]
pub unsafe extern "C" fn RE_ClearScene() {
    r_firstSceneDlight = r_numdlights;
    r_firstSceneEntity = r_numentities;
    r_firstScenePoly = r_numpolys;
}

/*
===========================================================================

DISCRETE POLYS

===========================================================================
*/

/// R_AddPolygonSurfaces: adds all the scene's polys into this view's
/// drawsurf list
#[no_mangle]
pub unsafe extern "C" fn R_AddPolygonSurfaces() {
    tr.currentEntityNum = ENTITYNUM_WORLD;
    tr.shiftedEntityNum = tr.currentEntityNum << QSORT_ENTITYNUM_SHIFT;

    let mut poly = tr.refdef.polys;
    for _ in 0..tr.refdef.numPolys {
        let sh = R_GetShaderByHandle((*poly).hShader);
        R_AddDrawSurf(poly as *mut surfaceType_t, sh, (*poly).fogIndex, qfalse as c_int);
        poly = poly.add(1);
    }
}

#[no_mangle]
pub unsafe extern "C" fn RE_AddPolyToScene(hShader: qhandle_t, numVerts: c_int, verts: *const polyVert_t, numPolys: c_int) {
    let mut fogIndex: c_int;
    let mut bounds = [[0f32; 3]; 2];

    if tr.registered == 0 {
        return;
    }

    if hShader == 0 {
        ri_printf!(PRINT_WARNING, "WARNING: RE_AddPolyToScene: NULL poly shader\n");
        return;
    }

    for j in 0..numPolys {
        if r_numpolyverts + numVerts > max_polyverts || r_numpolys >= max_polys {
            // NOTE TTimo this was initially a PRINT_WARNING
            // but it happens a lot with high fighting scenes and particles
            // since we don't plan on changing the const and making for room for those effects
            // simply cut this message to developer only
            ri_printf!(PRINT_DEVELOPER, "WARNING: RE_AddPolyToScene: r_max_polys or r_max_polyverts reached\n");
            return;
        }

        let bed = backEndData[tr.smpFrame as usize];
        let poly = (*bed).polys.offset(r_numpolys as isize);
        (*poly).surfaceType = SF_POLY;
        (*poly).hShader = hShader;
        (*poly).numVerts = numVerts;
        (*poly).verts = (*bed).polyVerts.offset(r_numpolyverts as isize);

        Com_Memcpy(
            (*poly).verts as *mut c_void,
            verts.offset(numVerts.wrapping_mul(j) as isize) as *const c_void,
            numVerts as usize * size_of::<polyVert_t>(),
        );

        if glConfig.hardwareType == GLHW_RAGEPRO {
            (*(*poly).verts).modulate[0] = 255;
            (*(*poly).verts).modulate[1] = 255;
            (*(*poly).verts).modulate[2] = 255;
            (*(*poly).verts).modulate[3] = 255;
        }
        // done.
        r_numpolys += 1;
        r_numpolyverts += numVerts;

        // if no world is loaded
        if tr.world.is_null() {
            fogIndex = 0;
        }
        // see if it is in a fog volume
        else if (*tr.world).numfogs == 1 {
            fogIndex = 0;
        } else {
            // find which fog volume the poly is in
            VectorCopy(&(*(*poly).verts).xyz, &mut bounds[0]);
            VectorCopy(&(*(*poly).verts).xyz, &mut bounds[1]);
            for i in 1..(*poly).numVerts {
                AddPointToBounds(
                    (*(*poly).verts.offset(i as isize)).xyz.as_ptr(),
                    bounds[0].as_mut_ptr(),
                    bounds[1].as_mut_ptr(),
                );
            }
            fogIndex = 1;
            while fogIndex < (*tr.world).numfogs {
                let fog = (*tr.world).fogs.offset(fogIndex as isize);
                if bounds[1][0] >= (*fog).bounds[0][0]
                    && bounds[1][1] >= (*fog).bounds[0][1]
                    && bounds[1][2] >= (*fog).bounds[0][2]
                    && bounds[0][0] <= (*fog).bounds[1][0]
                    && bounds[0][1] <= (*fog).bounds[1][1]
                    && bounds[0][2] <= (*fog).bounds[1][2]
                {
                    break;
                }
                fogIndex += 1;
            }
            if fogIndex == (*tr.world).numfogs {
                fogIndex = 0;
            }
        }
        (*poly).fogIndex = fogIndex;
    }
}

//=================================================================================

#[no_mangle]
pub unsafe extern "C" fn RE_AddRefEntityToScene(ent: *const refEntity_t) {
    if tr.registered == 0 {
        return;
    }
    // https://zerowing.idsoftware.com/bugzilla/show_bug.cgi?id=402
    if r_numentities >= ENTITYNUM_WORLD {
        return;
    }
    // reType is unsigned, so the C's `< 0` test is always false
    if (*ent).reType >= RT_MAX_REF_ENTITY_TYPE {
        ri_error!(ERR_DROP, "RE_AddRefEntityToScene: bad reType %i", (*ent).reType as c_int);
    }

    let e = addr_of_mut!((*backEndData[tr.smpFrame as usize]).entities[r_numentities as usize]);
    (*e).e = *ent;
    (*e).lightingCalculated = qfalse;

    r_numentities += 1;
}

#[no_mangle]
pub unsafe extern "C" fn RE_AddDynamicLightToScene(
    org: *const vec_t,
    intensity: f32,
    r: f32,
    g: f32,
    b: f32,
    additive: c_int,
) {
    if tr.registered == 0 {
        return;
    }
    if r_numdlights >= MAX_DLIGHTS {
        return;
    }
    if intensity <= 0.0 {
        return;
    }
    // these cards don't have the correct blend mode
    if glConfig.hardwareType == GLHW_RIVA128 || glConfig.hardwareType == GLHW_PERMEDIA2 {
        return;
    }
    let dl = addr_of_mut!((*backEndData[tr.smpFrame as usize]).dlights[r_numdlights as usize]);
    r_numdlights += 1;
    VectorCopy(org, &mut (*dl).origin);
    (*dl).radius = intensity;
    (*dl).color[0] = r;
    (*dl).color[1] = g;
    (*dl).color[2] = b;
    (*dl).additive = additive;
}

#[no_mangle]
pub unsafe extern "C" fn RE_AddLightToScene(org: *const vec_t, intensity: f32, r: f32, g: f32, b: f32) {
    RE_AddDynamicLightToScene(org, intensity, r, g, b, qfalse as c_int);
}

#[no_mangle]
pub unsafe extern "C" fn RE_AddAdditiveLightToScene(org: *const vec_t, intensity: f32, r: f32, g: f32, b: f32) {
    RE_AddDynamicLightToScene(org, intensity, r, g, b, qtrue as c_int);
}

/// RE_RenderScene: draw a 3D view into a part of the window, then return
/// to 2D drawing. Rendering a scene may require multiple views to be
/// rendered to handle mirrors.
#[no_mangle]
pub unsafe extern "C" fn RE_RenderScene(fd: *const refdef_t) {
    let mut parms: viewParms_t;

    if tr.registered == 0 {
        return;
    }
    GLimp_LogComment(cs!("====== RE_RenderScene =====\n") as *mut c_char);

    if (*r_norefresh).integer != 0 {
        return;
    }

    let startTime = ri!(Milliseconds());

    if tr.world.is_null() && ((*fd).rdflags & RDF_NOWORLDMODEL) == 0 {
        ri_error!(ERR_DROP, "R_RenderScene: NULL worldmodel");
    }

    Com_Memcpy(
        tr.refdef.text.as_mut_ptr() as *mut c_void,
        (*fd).text.as_ptr() as *const c_void,
        size_of::<[[c_char; 32]; 8]>(),
    );

    tr.refdef.x = (*fd).x;
    tr.refdef.y = (*fd).y;
    tr.refdef.width = (*fd).width;
    tr.refdef.height = (*fd).height;
    tr.refdef.fov_x = (*fd).fov_x;
    tr.refdef.fov_y = (*fd).fov_y;

    VectorCopy(&(*fd).vieworg, &mut tr.refdef.vieworg);
    VectorCopy(&(*fd).viewaxis[0], &mut tr.refdef.viewaxis[0]);
    VectorCopy(&(*fd).viewaxis[1], &mut tr.refdef.viewaxis[1]);
    VectorCopy(&(*fd).viewaxis[2], &mut tr.refdef.viewaxis[2]);

    tr.refdef.time = (*fd).time;
    tr.refdef.rdflags = (*fd).rdflags;

    // copy the areamask data over and note if it has changed, which
    // will force a reset of the visible leafs even if the view hasn't moved
    tr.refdef.areamaskModified = qfalse;
    if tr.refdef.rdflags & RDF_NOWORLDMODEL == 0 {
        // compare the area bits
        let mut areaDiff: c_int = 0;
        let dst = tr.refdef.areamask.as_mut_ptr() as *mut c_int;
        let src = (*fd).areamask.as_ptr() as *const c_int;
        for i in 0..(MAX_MAP_AREA_BYTES / 4) as usize {
            areaDiff |= dst.add(i).read_unaligned() ^ src.add(i).read_unaligned();
            dst.add(i).write_unaligned(src.add(i).read_unaligned());
        }

        if areaDiff != 0 {
            // a door just opened or something
            tr.refdef.areamaskModified = qtrue;
        }
    }

    // derived info

    tr.refdef.floatTime = tr.refdef.time as f32 * 0.001f32;

    let bed = backEndData[tr.smpFrame as usize];
    tr.refdef.numDrawSurfs = r_firstSceneDrawSurf;
    tr.refdef.drawSurfs = (*bed).drawSurfs.as_mut_ptr();

    tr.refdef.num_entities = r_numentities - r_firstSceneEntity;
    tr.refdef.entities = (*bed).entities.as_mut_ptr().offset(r_firstSceneEntity as isize);

    tr.refdef.num_dlights = r_numdlights - r_firstSceneDlight;
    tr.refdef.dlights = (*bed).dlights.as_mut_ptr().offset(r_firstSceneDlight as isize);

    tr.refdef.numPolys = r_numpolys - r_firstScenePoly;
    tr.refdef.polys = (*bed).polys.offset(r_firstScenePoly as isize);

    // turn off dynamic lighting globally by clearing all the
    // dlights if it needs to be disabled or if vertex lighting is enabled
    if (*r_dynamiclight).integer == 0 || (*r_vertexLight).integer == 1 || glConfig.hardwareType == GLHW_PERMEDIA2 {
        tr.refdef.num_dlights = 0;
    }

    // a single frame may have multiple scenes draw inside it --
    // a 3D game view, 3D status bar renderings, 3D menus, etc.
    // They need to be distinguished by the light flare code, because
    // the visibility state for a given surface may be different in
    // each scene / view.
    tr.frameSceneNum += 1;
    tr.sceneCount += 1;

    // setup view parms for the initial view
    //
    // set up viewport
    // The refdef takes 0-at-the-top y coordinates, so
    // convert to GL's 0-at-the-bottom space
    //
    parms = zeroed();
    Com_Memset(addr_of_mut!(parms) as *mut c_void, 0, size_of::<viewParms_t>());
    parms.viewportX = tr.refdef.x;
    parms.viewportY = glConfig.vidHeight - (tr.refdef.y + tr.refdef.height);
    parms.viewportWidth = tr.refdef.width;
    parms.viewportHeight = tr.refdef.height;
    parms.isPortal = qfalse;

    parms.fovX = tr.refdef.fov_x;
    parms.fovY = tr.refdef.fov_y;

    VectorCopy(&(*fd).vieworg, &mut parms.or.origin);
    VectorCopy(&(*fd).viewaxis[0], &mut parms.or.axis[0]);
    VectorCopy(&(*fd).viewaxis[1], &mut parms.or.axis[1]);
    VectorCopy(&(*fd).viewaxis[2], &mut parms.or.axis[2]);

    VectorCopy(&(*fd).vieworg, &mut parms.pvsOrigin);

    R_RenderView(&mut parms);

    // the next scene rendered in this frame will tack on after this one
    r_firstSceneDrawSurf = tr.refdef.numDrawSurfs;
    r_firstSceneEntity = r_numentities;
    r_firstSceneDlight = r_numdlights;
    r_firstScenePoly = r_numpolys;

    tr.frontEndMsec += ri!(Milliseconds()) - startTime;
}

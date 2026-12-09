//! tr_shade.c: the back end's shader application: the tess struct the
//! surfaces are tessellated into, and the stage iterators that compute
//! colors and texture coordinates per stage and draw them (generic,
//! vertex lit, lightmapped multitexture), plus dynamic light and fog
//! passes and the r_showtris / r_shownormals debug drawing.
//!
//! `tess` is 16-byte aligned (R_Init warns when tess.xyz is not): types.rs
//! gives shaderCommands_t that alignment.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
use crate::shared::*;
use crate::tr_backend::{GL_Bind, GL_Cull, GL_SelectTexture, GL_State, GL_TexEnv, backEnd};
use crate::tr_init::{
    glState, r_debugSort, r_lightmap, r_logFile, r_offsetFactor, r_offsetUnits, r_primitives,
    r_shownormals, r_showtris, r_uiFullScreen, r_vertexLight,
};
use crate::tr_main::tr;
use crate::tr_shade_calc::{
    RB_CalcAlphaFromEntity, RB_CalcAlphaFromOneMinusEntity, RB_CalcColorFromEntity,
    RB_CalcColorFromOneMinusEntity, RB_CalcDiffuseColor, RB_CalcEnvironmentTexCoords,
    RB_CalcFogTexCoords, RB_CalcModulateAlphasByFog, RB_CalcModulateColorsByFog,
    RB_CalcModulateRGBAsByFog, RB_CalcRotateTexCoords, RB_CalcScaleTexCoords,
    RB_CalcScrollTexCoords, RB_CalcSpecularAlpha, RB_CalcStretchTexCoords,
    RB_CalcTransformTexCoords, RB_CalcTurbulentTexCoords, RB_CalcWaveAlpha, RB_CalcWaveColor,
    RB_DeformTessGeometry,
};
use crate::tr_shadows::RB_ShadowTessEnd;
use q3shared::q_math::Q_fabs;
use q3shared::q_shared::va_ as va;

/*

  THIS ENTIRE FILE IS BACK END

  This file deals with applying shaders to surface data in the tess struct.
*/

/*
================
R_ArrayElementDiscrete

This is just for OpenGL conformance testing, it should never be the fastest
================
*/
unsafe extern "C" fn R_ArrayElementDiscrete(index: GLint) {
    let index = index as usize;
    qgl!(qglColor4ubv(tess.svars.colors[index].as_ptr()));
    if glState.currenttmu != 0 {
        qgl!(qglMultiTexCoord2fARB(
            0,
            tess.svars.texcoords[0][index][0],
            tess.svars.texcoords[0][index][1]
        ));
        qgl!(qglMultiTexCoord2fARB(
            1,
            tess.svars.texcoords[1][index][0],
            tess.svars.texcoords[1][index][1]
        ));
    } else {
        qgl!(qglTexCoord2fv(tess.svars.texcoords[0][index].as_ptr()));
    }
    qgl!(qglVertex3fv(tess.xyz[index].as_ptr()));
}

/*
===================
R_DrawStripElements

===================
*/
static mut c_vertexes: c_int = 0; // for seeing how long our average strips are
static mut c_begins: c_int = 0;

unsafe fn R_DrawStripElements(
    numIndexes: c_int,
    indexes: *const glIndex_t,
    element: Option<unsafe extern "C" fn(GLint)>,
) {
    let element = |i: glIndex_t| (element.unwrap())(i as GLint);
    let mut last: [c_int; 3] = [-1, -1, -1];
    let mut even: qboolean;

    c_begins = c_begins.wrapping_add(1);

    if numIndexes <= 0 {
        return;
    }

    qgl!(qglBegin(GL_TRIANGLE_STRIP));

    // prime the strip
    element(*indexes);
    element(*indexes.add(1));
    element(*indexes.add(2));
    c_vertexes = c_vertexes.wrapping_add(3);

    last[0] = *indexes as c_int;
    last[1] = *indexes.add(1) as c_int;
    last[2] = *indexes.add(2) as c_int;

    even = qfalse;

    let mut i: c_int = 3;
    while i < numIndexes {
        let ix = |k: c_int| *indexes.add((i + k) as usize);
        // odd numbered triangle in potential strip
        if even == 0 {
            // check previous triangle to see if we're continuing a strip
            if ix(0) == last[2] as glIndex_t && ix(1) == last[1] as glIndex_t {
                element(ix(2));
                c_vertexes = c_vertexes.wrapping_add(1);
                even = qtrue;
            }
            // otherwise we're done with this strip so finish it and start
            // a new one
            else {
                qgl!(qglEnd());

                qgl!(qglBegin(GL_TRIANGLE_STRIP));
                c_begins = c_begins.wrapping_add(1);

                element(ix(0));
                element(ix(1));
                element(ix(2));

                c_vertexes = c_vertexes.wrapping_add(3);

                even = qfalse;
            }
        } else {
            // check previous triangle to see if we're continuing a strip
            if last[2] as glIndex_t == ix(1) && last[0] as glIndex_t == ix(0) {
                element(ix(2));
                c_vertexes = c_vertexes.wrapping_add(1);

                even = qfalse;
            }
            // otherwise we're done with this strip so finish it and start
            // a new one
            else {
                qgl!(qglEnd());

                qgl!(qglBegin(GL_TRIANGLE_STRIP));
                c_begins = c_begins.wrapping_add(1);

                element(ix(0));
                element(ix(1));
                element(ix(2));
                c_vertexes = c_vertexes.wrapping_add(3);

                even = qfalse;
            }
        }

        // cache the last three vertices
        last[0] = ix(0) as c_int;
        last[1] = ix(1) as c_int;
        last[2] = ix(2) as c_int;
        i += 3;
    }

    qgl!(qglEnd());
}

/*
==================
R_DrawElements

Optionally performs our own glDrawElements that looks for strip conditions
instead of using the single glDrawElements call that may be inefficient
without compiled vertex arrays.
==================
*/
unsafe fn R_DrawElements(numIndexes: c_int, indexes: *const glIndex_t) {
    let mut primitives = (*r_primitives).integer;

    // default is to use triangles if compiled vertex arrays are present
    if primitives == 0 {
        if qglLockArraysEXT.is_some() {
            primitives = 2;
        } else {
            primitives = 1;
        }
    }

    if primitives == 2 {
        qgl!(qglDrawElements(GL_TRIANGLES, numIndexes, GL_INDEX_TYPE, indexes as *const c_void));
        return;
    }

    if primitives == 1 {
        R_DrawStripElements(numIndexes, indexes, qglArrayElement);
        return;
    }

    if primitives == 3 {
        R_DrawStripElements(numIndexes, indexes, Some(R_ArrayElementDiscrete));
        return;
    }

    // anything else will cause no drawing
}

/*
=============================================================

SURFACE SHADERS

=============================================================
*/

/// tr_shade.c's `shaderCommands_t tess` (16-byte aligned, as
/// shaderCommands_t is here); the tests read it by name
#[no_mangle]
pub static mut tess: shaderCommands_t = unsafe { zeroed() };

static mut setArraysOnce: qboolean = qfalse;

/*
=================
R_BindAnimatedImage

=================
*/
unsafe fn R_BindAnimatedImage(bundle: *mut textureBundle_t) {
    if (*bundle).isVideoMap != 0 {
        ri!(CIN_RunCinematic((*bundle).videoMapHandle));
        ri!(CIN_UploadCinematic((*bundle).videoMapHandle));
        return;
    }

    if (*bundle).numImageAnimations <= 1 {
        GL_Bind((*bundle).image[0]);
        return;
    }

    // it is necessary to do this messy calc to make sure animations line up
    // exactly with waveforms of the same frequency
    let mut index = myftol(tess.shaderTime * (*bundle).imageAnimationSpeed * FUNCTABLE_SIZE as f32);
    index >>= FUNCTABLE_SIZE2;

    if index < 0 {
        index = 0; // may happen with shader time offsets
    }
    index %= (*bundle).numImageAnimations;

    GL_Bind((*bundle).image[index as usize]);
}

/*
================
DrawTris

Draws triangle outlines for debugging
================
*/
unsafe fn DrawTris(input: *mut shaderCommands_t) {
    GL_Bind(tr.whiteImage);
    qgl!(qglColor3f(1.0, 1.0, 1.0));

    GL_State((GLS_POLYMODE_LINE | GLS_DEPTHMASK_TRUE) as c_ulong);
    qgl!(qglDepthRange(0.0, 0.0));

    qgl!(qglDisableClientState(GL_COLOR_ARRAY));
    qgl!(qglDisableClientState(GL_TEXTURE_COORD_ARRAY));

    qgl!(qglVertexPointer(3, GL_FLOAT, 16, (*input).xyz.as_ptr() as *const c_void)); // padded for SIMD

    if qglLockArraysEXT.is_some() {
        qgl!(qglLockArraysEXT(0, (*input).numVertexes));
        GLimp_LogComment(cs!("glLockArraysEXT\n") as *mut c_char);
    }

    R_DrawElements((*input).numIndexes, (*input).indexes.as_ptr());

    if qglUnlockArraysEXT.is_some() {
        qgl!(qglUnlockArraysEXT());
        GLimp_LogComment(cs!("glUnlockArraysEXT\n") as *mut c_char);
    }
    qgl!(qglDepthRange(0.0, 1.0));
}

/*
================
DrawNormals

Draws vertex normals for debugging
================
*/
unsafe fn DrawNormals(input: *mut shaderCommands_t) {
    let mut temp: vec3_t = [0.0; 3];

    GL_Bind(tr.whiteImage);
    qgl!(qglColor3f(1.0, 1.0, 1.0));
    qgl!(qglDepthRange(0.0, 0.0)); // never occluded
    GL_State((GLS_POLYMODE_LINE | GLS_DEPTHMASK_TRUE) as c_ulong);

    qgl!(qglBegin(GL_LINES));
    for i in 0..(*input).numVertexes as usize {
        qgl!(qglVertex3fv((*input).xyz[i].as_ptr()));
        VectorMA(&(*input).xyz[i], 2.0, &(*input).normal[i], &mut temp);
        qgl!(qglVertex3fv(temp.as_ptr()));
    }
    qgl!(qglEnd());

    qgl!(qglDepthRange(0.0, 1.0));
}

/*
==============
RB_BeginSurface

We must set some things up before beginning any tesselation,
because a surface may be forced to perform a RB_End due
to overflow.
==============
*/
#[no_mangle]
pub unsafe extern "C" fn RB_BeginSurface(shader: *mut shader_t, fogNum: c_int) {
    let state: *mut shader_t = if !(*shader).remappedShader.is_null() { (*shader).remappedShader } else { shader };

    tess.numIndexes = 0;
    tess.numVertexes = 0;
    tess.shader = state;
    tess.fogNum = fogNum;
    tess.dlightBits = 0; // will be OR'd in by surface functions
    tess.xstages = (*state).stages.as_mut_ptr();
    tess.numPasses = (*state).numUnfoggedPasses;
    tess.currentStageIteratorFunc = (*state).optimalStageIteratorFunc;

    tess.shaderTime = backEnd.refdef.floatTime - (*tess.shader).timeOffset;
    if (*tess.shader).clampTime != 0.0 && tess.shaderTime >= (*tess.shader).clampTime {
        tess.shaderTime = (*tess.shader).clampTime;
    }
}

/*
===================
DrawMultitextured

output = t0 * t1 or t0 + t1

t0 = most upstream according to spec
t1 = most downstream according to spec
===================
*/
unsafe fn DrawMultitextured(input: *mut shaderCommands_t, stage: c_int) {
    let pStage: *mut shaderStage_t = *tess.xstages.add(stage as usize);

    GL_State((*pStage).stateBits as c_ulong);

    // this is an ugly hack to work around a GeForce driver
    // bug with multitexture and clip planes
    if backEnd.viewParms.isPortal != 0 {
        qgl!(qglPolygonMode(GL_FRONT_AND_BACK, GL_FILL));
    }

    //
    // base
    //
    GL_SelectTexture(0);
    qgl!(qglTexCoordPointer(2, GL_FLOAT, 0, (*input).svars.texcoords[0].as_ptr() as *const c_void));
    R_BindAnimatedImage(addr_of_mut!((*pStage).bundle[0]));

    //
    // lightmap/secondary pass
    //
    GL_SelectTexture(1);
    qgl!(qglEnable(GL_TEXTURE_2D));
    qgl!(qglEnableClientState(GL_TEXTURE_COORD_ARRAY));

    if (*r_lightmap).integer != 0 {
        GL_TexEnv(GL_REPLACE as c_int);
    } else {
        GL_TexEnv((*tess.shader).multitextureEnv);
    }

    qgl!(qglTexCoordPointer(2, GL_FLOAT, 0, (*input).svars.texcoords[1].as_ptr() as *const c_void));

    R_BindAnimatedImage(addr_of_mut!((*pStage).bundle[1]));

    R_DrawElements((*input).numIndexes, (*input).indexes.as_ptr());

    //
    // disable texturing on TEXTURE1, then select TEXTURE0
    //
    //qglDisableClientState( GL_TEXTURE_COORD_ARRAY );
    qgl!(qglDisable(GL_TEXTURE_2D));

    GL_SelectTexture(0);
}

/*
===================
ProjectDlightTexture

Perform dynamic lighting with another rendering pass
===================
*/
unsafe fn ProjectDlightTexture() {
    let mut origin: vec3_t = [0.0; 3];
    let mut clipBits = [0 as byte; SHADER_MAX_VERTEXES as usize];
    let mut texCoordsArray = [[0f32; 2]; SHADER_MAX_VERTEXES as usize];
    let mut colorArray = [[0 as byte; 4]; SHADER_MAX_VERTEXES as usize];
    let mut hitIndexes = [0 as c_uint; SHADER_MAX_INDEXES as usize];
    let mut numIndexes: c_int;
    let mut scale: f32;
    let mut radius: f32;
    let mut floatColor: vec3_t = [0.0; 3];
    let mut modulate: f32;

    if backEnd.refdef.num_dlights == 0 {
        return;
    }

    for l in 0..backEnd.refdef.num_dlights {
        if (tess.dlightBits & (1 << l)) == 0 {
            continue; // this surface definately doesn't have any of this light
        }

        let dl: *mut dlight_t = backEnd.refdef.dlights.add(l as usize);
        VectorCopy(&(*dl).transformed, &mut origin);
        radius = (*dl).radius;
        scale = 1.0f32 / radius;

        floatColor[0] = (*dl).color[0] * 255.0f32;
        floatColor[1] = (*dl).color[1] * 255.0f32;
        floatColor[2] = (*dl).color[2] * 255.0f32;
        for i in 0..tess.numVertexes as usize {
            let mut dist: vec3_t = [0.0; 3];
            let mut clip: c_int;
            let texCoords = &mut texCoordsArray[i];
            let colors = &mut colorArray[i];

            backEnd.pc.c_dlightVertexes = backEnd.pc.c_dlightVertexes.wrapping_add(1);

            VectorSubtract(&origin, &tess.xyz[i], &mut dist);
            texCoords[0] = 0.5f32 + dist[0] * scale;
            texCoords[1] = 0.5f32 + dist[1] * scale;

            clip = 0;
            if texCoords[0] < 0.0f32 {
                clip |= 1;
            } else if texCoords[0] > 1.0f32 {
                clip |= 2;
            }
            if texCoords[1] < 0.0f32 {
                clip |= 4;
            } else if texCoords[1] > 1.0f32 {
                clip |= 8;
            }
            // modulate the strength based on the height and color
            if dist[2] > radius {
                clip |= 16;
                modulate = 0.0f32;
            } else if dist[2] < -radius {
                clip |= 32;
                modulate = 0.0f32;
            } else {
                dist[2] = Q_fabs(dist[2]);
                if dist[2] < radius * 0.5f32 {
                    modulate = 1.0f32;
                } else {
                    modulate = 2.0f32 * (radius - dist[2]) * scale;
                }
            }
            clipBits[i] = clip as byte;

            colors[0] = myftol(floatColor[0] * modulate) as byte;
            colors[1] = myftol(floatColor[1] * modulate) as byte;
            colors[2] = myftol(floatColor[2] * modulate) as byte;
            colors[3] = 255;
        }

        // build a list of triangles that need light
        numIndexes = 0;
        let mut i = 0;
        while i < tess.numIndexes as usize {
            let a = tess.indexes[i];
            let b = tess.indexes[i + 1];
            let c = tess.indexes[i + 2];
            if (clipBits[a as usize] & clipBits[b as usize] & clipBits[c as usize]) != 0 {
                i += 3;
                continue; // not lighted
            }
            hitIndexes[numIndexes as usize] = a;
            hitIndexes[numIndexes as usize + 1] = b;
            hitIndexes[numIndexes as usize + 2] = c;
            numIndexes += 3;
            i += 3;
        }

        if numIndexes == 0 {
            continue;
        }

        qgl!(qglEnableClientState(GL_TEXTURE_COORD_ARRAY));
        qgl!(qglTexCoordPointer(2, GL_FLOAT, 0, texCoordsArray.as_ptr() as *const c_void));

        qgl!(qglEnableClientState(GL_COLOR_ARRAY));
        qgl!(qglColorPointer(4, GL_UNSIGNED_BYTE, 0, colorArray.as_ptr() as *const c_void));

        GL_Bind(tr.dlightImage);
        // include GLS_DEPTHFUNC_EQUAL so alpha tested surfaces don't add light
        // where they aren't rendered
        if (*dl).additive != 0 {
            GL_State((GLS_SRCBLEND_ONE | GLS_DSTBLEND_ONE | GLS_DEPTHFUNC_EQUAL) as c_ulong);
        } else {
            GL_State((GLS_SRCBLEND_DST_COLOR | GLS_DSTBLEND_ONE | GLS_DEPTHFUNC_EQUAL) as c_ulong);
        }
        R_DrawElements(numIndexes, hitIndexes.as_ptr());
        backEnd.pc.c_totalIndexes = backEnd.pc.c_totalIndexes.wrapping_add(numIndexes);
        backEnd.pc.c_dlightIndexes = backEnd.pc.c_dlightIndexes.wrapping_add(numIndexes);
    }
}

/*
===================
RB_FogPass

Blends a fog texture on top of everything else
===================
*/
unsafe fn RB_FogPass() {
    qgl!(qglEnableClientState(GL_COLOR_ARRAY));
    qgl!(qglColorPointer(4, GL_UNSIGNED_BYTE, 0, tess.svars.colors.as_ptr() as *const c_void));

    qgl!(qglEnableClientState(GL_TEXTURE_COORD_ARRAY));
    qgl!(qglTexCoordPointer(2, GL_FLOAT, 0, tess.svars.texcoords[0].as_ptr() as *const c_void));

    let fog: *mut fog_t = (*tr.world).fogs.add(tess.fogNum as usize);

    for i in 0..tess.numVertexes as usize {
        tess.svars.colors[i] = (*fog).colorInt.to_ne_bytes();
    }

    RB_CalcFogTexCoords(tess.svars.texcoords[0].as_mut_ptr() as *mut f32);

    GL_Bind(tr.fogImage);

    if (*tess.shader).fogPass == FP_EQUAL {
        GL_State((GLS_SRCBLEND_SRC_ALPHA | GLS_DSTBLEND_ONE_MINUS_SRC_ALPHA | GLS_DEPTHFUNC_EQUAL) as c_ulong);
    } else {
        GL_State((GLS_SRCBLEND_SRC_ALPHA | GLS_DSTBLEND_ONE_MINUS_SRC_ALPHA) as c_ulong);
    }

    R_DrawElements(tess.numIndexes, tess.indexes.as_ptr());
}

/// `(unsigned char)(f)` as x86-64 converts a float
#[inline]
fn f2b(f: f32) -> byte {
    c_ftoi(f) as byte
}

/*
===============
ComputeColors
===============
*/
unsafe fn ComputeColors(pStage: *mut shaderStage_t) {
    let colors = tess.svars.colors.as_mut_ptr() as *mut u8;
    let n = tess.numVertexes as usize;

    //
    // rgbGen
    //
    match (*pStage).rgbGen {
        CGEN_IDENTITY => {
            Com_Memset(colors as *mut c_void, 0xff, (tess.numVertexes * 4) as usize);
        }
        CGEN_LIGHTING_DIFFUSE => {
            RB_CalcDiffuseColor(colors);
        }
        CGEN_EXACT_VERTEX => {
            Com_Memcpy(
                colors as *mut c_void,
                tess.vertexColors.as_ptr() as *const c_void,
                n * size_of::<color4ub_t>(),
            );
        }
        CGEN_CONST => {
            for i in 0..n {
                tess.svars.colors[i] = (*pStage).constantColor;
            }
        }
        CGEN_VERTEX => {
            if tr.identityLight == 1.0 {
                Com_Memcpy(
                    colors as *mut c_void,
                    tess.vertexColors.as_ptr() as *const c_void,
                    n * size_of::<color4ub_t>(),
                );
            } else {
                for i in 0..n {
                    tess.svars.colors[i][0] = f2b(tess.vertexColors[i][0] as f32 * tr.identityLight);
                    tess.svars.colors[i][1] = f2b(tess.vertexColors[i][1] as f32 * tr.identityLight);
                    tess.svars.colors[i][2] = f2b(tess.vertexColors[i][2] as f32 * tr.identityLight);
                    tess.svars.colors[i][3] = tess.vertexColors[i][3];
                }
            }
        }
        CGEN_ONE_MINUS_VERTEX => {
            if tr.identityLight == 1.0 {
                for i in 0..n {
                    tess.svars.colors[i][0] = (255 - tess.vertexColors[i][0] as c_int) as byte;
                    tess.svars.colors[i][1] = (255 - tess.vertexColors[i][1] as c_int) as byte;
                    tess.svars.colors[i][2] = (255 - tess.vertexColors[i][2] as c_int) as byte;
                }
            } else {
                for i in 0..n {
                    tess.svars.colors[i][0] =
                        f2b((255 - tess.vertexColors[i][0] as c_int) as f32 * tr.identityLight);
                    tess.svars.colors[i][1] =
                        f2b((255 - tess.vertexColors[i][1] as c_int) as f32 * tr.identityLight);
                    tess.svars.colors[i][2] =
                        f2b((255 - tess.vertexColors[i][2] as c_int) as f32 * tr.identityLight);
                }
            }
        }
        CGEN_FOG => {
            let fog: *mut fog_t = (*tr.world).fogs.add(tess.fogNum as usize);

            for i in 0..n {
                tess.svars.colors[i] = (*fog).colorInt.to_ne_bytes();
            }
        }
        CGEN_WAVEFORM => {
            RB_CalcWaveColor(addr_of!((*pStage).rgbWave), colors);
        }
        CGEN_ENTITY => {
            RB_CalcColorFromEntity(colors);
        }
        CGEN_ONE_MINUS_ENTITY => {
            RB_CalcColorFromOneMinusEntity(colors);
        }
        _ => {
            // default: and CGEN_IDENTITY_LIGHTING
            Com_Memset(colors as *mut c_void, tr.identityLightByte, (tess.numVertexes * 4) as usize);
        }
    }

    //
    // alphaGen
    //
    match (*pStage).alphaGen {
        AGEN_SKIP => {}
        AGEN_IDENTITY => {
            if (*pStage).rgbGen != CGEN_IDENTITY {
                if ((*pStage).rgbGen == CGEN_VERTEX && tr.identityLight != 1.0) || (*pStage).rgbGen != CGEN_VERTEX {
                    for i in 0..n {
                        tess.svars.colors[i][3] = 0xff;
                    }
                }
            }
        }
        AGEN_CONST => {
            if (*pStage).rgbGen != CGEN_CONST {
                for i in 0..n {
                    tess.svars.colors[i][3] = (*pStage).constantColor[3];
                }
            }
        }
        AGEN_WAVEFORM => {
            RB_CalcWaveAlpha(addr_of!((*pStage).alphaWave), colors);
        }
        AGEN_LIGHTING_SPECULAR => {
            RB_CalcSpecularAlpha(colors);
        }
        AGEN_ENTITY => {
            RB_CalcAlphaFromEntity(colors);
        }
        AGEN_ONE_MINUS_ENTITY => {
            RB_CalcAlphaFromOneMinusEntity(colors);
        }
        AGEN_VERTEX => {
            if (*pStage).rgbGen != CGEN_VERTEX {
                for i in 0..n {
                    tess.svars.colors[i][3] = tess.vertexColors[i][3];
                }
            }
        }
        AGEN_ONE_MINUS_VERTEX => {
            for i in 0..n {
                tess.svars.colors[i][3] = (255 - tess.vertexColors[i][3] as c_int) as byte;
            }
        }
        AGEN_PORTAL => {
            let mut alpha: byte;

            for i in 0..n {
                let mut len: f32;
                let mut v: vec3_t = [0.0; 3];

                VectorSubtract(&tess.xyz[i], &backEnd.viewParms.or.origin, &mut v);
                len = VectorLength(&v);

                len /= (*tess.shader).portalRange;

                if len < 0.0 {
                    alpha = 0;
                } else if len > 1.0 {
                    alpha = 0xff;
                } else {
                    alpha = f2b(len * 0xff as f32);
                }

                tess.svars.colors[i][3] = alpha;
            }
        }
        _ => {}
    }

    //
    // fog adjustment for colors to fade out as fog increases
    //
    if tess.fogNum != 0 {
        match (*pStage).adjustColorsForFog {
            ACFF_MODULATE_RGB => RB_CalcModulateColorsByFog(colors),
            ACFF_MODULATE_ALPHA => RB_CalcModulateAlphasByFog(colors),
            ACFF_MODULATE_RGBA => RB_CalcModulateRGBAsByFog(colors),
            _ => {} // ACFF_NONE
        }
    }
}

/*
===============
ComputeTexCoords
===============
*/
unsafe fn ComputeTexCoords(pStage: *mut shaderStage_t) {
    for b in 0..NUM_TEXTURE_BUNDLES as usize {
        let bundle: *mut textureBundle_t = addr_of_mut!((*pStage).bundle[b]);
        let dst = tess.svars.texcoords[b].as_mut_ptr() as *mut f32;

        //
        // generate the texture coordinates
        //
        match (*bundle).tcGen {
            TCGEN_IDENTITY => {
                Com_Memset(dst as *mut c_void, 0, size_of::<f32>() * 2 * tess.numVertexes as usize);
            }
            TCGEN_TEXTURE => {
                for i in 0..tess.numVertexes as usize {
                    tess.svars.texcoords[b][i][0] = tess.texCoords[i][0][0];
                    tess.svars.texcoords[b][i][1] = tess.texCoords[i][0][1];
                }
            }
            TCGEN_LIGHTMAP => {
                for i in 0..tess.numVertexes as usize {
                    tess.svars.texcoords[b][i][0] = tess.texCoords[i][1][0];
                    tess.svars.texcoords[b][i][1] = tess.texCoords[i][1][1];
                }
            }
            TCGEN_VECTOR => {
                for i in 0..tess.numVertexes as usize {
                    tess.svars.texcoords[b][i][0] = DotProduct(&tess.xyz[i], &(*bundle).tcGenVectors[0]);
                    tess.svars.texcoords[b][i][1] = DotProduct(&tess.xyz[i], &(*bundle).tcGenVectors[1]);
                }
            }
            TCGEN_FOG => {
                RB_CalcFogTexCoords(dst);
            }
            TCGEN_ENVIRONMENT_MAPPED => {
                RB_CalcEnvironmentTexCoords(dst);
            }
            TCGEN_BAD => {
                return;
            }
            _ => {}
        }

        //
        // alter texture coordinates
        //
        let mut tm: c_int = 0;
        while tm < (*bundle).numTexMods {
            let texMod: *mut texModInfo_t = (*bundle).texMods.add(tm as usize);
            match (*texMod).type_ {
                TMOD_NONE => {
                    tm = TR_MAX_TEXMODS; // break out of for loop
                }
                TMOD_TURBULENT => {
                    RB_CalcTurbulentTexCoords(addr_of!((*texMod).wave), dst);
                }
                TMOD_ENTITY_TRANSLATE => {
                    RB_CalcScrollTexCoords((*backEnd.currentEntity).e.shaderTexCoord.as_ptr(), dst);
                }
                TMOD_SCROLL => {
                    RB_CalcScrollTexCoords((*texMod).scroll.as_ptr(), dst);
                }
                TMOD_SCALE => {
                    RB_CalcScaleTexCoords((*texMod).scale.as_ptr(), dst);
                }
                TMOD_STRETCH => {
                    RB_CalcStretchTexCoords(addr_of!((*texMod).wave), dst);
                }
                TMOD_TRANSFORM => {
                    RB_CalcTransformTexCoords(texMod, dst);
                }
                TMOD_ROTATE => {
                    RB_CalcRotateTexCoords((*texMod).rotateSpeed, dst);
                }
                _ => {
                    ri_error!(
                        ERR_DROP,
                        "ERROR: unknown texmod '%d' in shader '%s'\n",
                        (*texMod).type_,
                        (*tess.shader).name.as_ptr()
                    );
                }
            }
            tm += 1;
        }
    }
}

/*
** RB_IterateStagesGeneric
*/
unsafe fn RB_IterateStagesGeneric(input: *mut shaderCommands_t) {
    for stage in 0..MAX_SHADER_STAGES {
        let pStage: *mut shaderStage_t = *tess.xstages.add(stage as usize);

        if pStage.is_null() {
            break;
        }

        ComputeColors(pStage);
        ComputeTexCoords(pStage);

        if setArraysOnce == 0 {
            qgl!(qglEnableClientState(GL_COLOR_ARRAY));
            qgl!(qglColorPointer(4, GL_UNSIGNED_BYTE, 0, (*input).svars.colors.as_ptr() as *const c_void));
        }

        //
        // do multitexture
        //
        if !(*pStage).bundle[1].image[0].is_null() {
            DrawMultitextured(input, stage);
        } else {
            if setArraysOnce == 0 {
                qgl!(qglTexCoordPointer(2, GL_FLOAT, 0, (*input).svars.texcoords[0].as_ptr() as *const c_void));
            }

            //
            // set state
            //
            if (*pStage).bundle[0].vertexLightmap != 0
                && (*r_vertexLight).integer != 0
                && (*r_uiFullScreen).integer == 0
                && (*r_lightmap).integer != 0
            {
                GL_Bind(tr.whiteImage);
            } else {
                R_BindAnimatedImage(addr_of_mut!((*pStage).bundle[0]));
            }

            GL_State((*pStage).stateBits as c_ulong);

            //
            // draw
            //
            R_DrawElements((*input).numIndexes, (*input).indexes.as_ptr());
        }
        // allow skipping out to show just lightmaps during development
        if (*r_lightmap).integer != 0
            && ((*pStage).bundle[0].isLightmap != 0
                || (*pStage).bundle[1].isLightmap != 0
                || (*pStage).bundle[0].vertexLightmap != 0)
        {
            break;
        }
    }
}

/*
** RB_StageIteratorGeneric
*/
#[no_mangle]
pub unsafe extern "C" fn RB_StageIteratorGeneric() {
    let input: *mut shaderCommands_t = addr_of_mut!(tess);

    RB_DeformTessGeometry();

    //
    // log this call
    //
    if (*r_logFile).integer != 0 {
        // don't just call LogComment, or we will get
        // a call to va() every frame!
        GLimp_LogComment(va(
            cs!("--- RB_StageIteratorGeneric( %s ) ---\n") as *mut c_char,
            (*tess.shader).name.as_ptr(),
        ));
    }

    //
    // set face culling appropriately
    //
    GL_Cull((*(*input).shader).cullType as c_int);

    // set polygon offset if necessary
    if (*(*input).shader).polygonOffset != 0 {
        qgl!(qglEnable(GL_POLYGON_OFFSET_FILL));
        qgl!(qglPolygonOffset((*r_offsetFactor).value, (*r_offsetUnits).value));
    }

    //
    // if there is only a single pass then we can enable color
    // and texture arrays before we compile, otherwise we need
    // to avoid compiling those arrays since they will change
    // during multipass rendering
    //
    if tess.numPasses > 1 || (*(*input).shader).multitextureEnv != 0 {
        setArraysOnce = qfalse;
        qgl!(qglDisableClientState(GL_COLOR_ARRAY));
        qgl!(qglDisableClientState(GL_TEXTURE_COORD_ARRAY));
    } else {
        setArraysOnce = qtrue;

        qgl!(qglEnableClientState(GL_COLOR_ARRAY));
        qgl!(qglColorPointer(4, GL_UNSIGNED_BYTE, 0, tess.svars.colors.as_ptr() as *const c_void));

        qgl!(qglEnableClientState(GL_TEXTURE_COORD_ARRAY));
        qgl!(qglTexCoordPointer(2, GL_FLOAT, 0, tess.svars.texcoords[0].as_ptr() as *const c_void));
    }

    //
    // lock XYZ
    //
    qgl!(qglVertexPointer(3, GL_FLOAT, 16, (*input).xyz.as_ptr() as *const c_void)); // padded for SIMD
    if qglLockArraysEXT.is_some() {
        qgl!(qglLockArraysEXT(0, (*input).numVertexes));
        GLimp_LogComment(cs!("glLockArraysEXT\n") as *mut c_char);
    }

    //
    // enable color and texcoord arrays after the lock if necessary
    //
    if setArraysOnce == 0 {
        qgl!(qglEnableClientState(GL_TEXTURE_COORD_ARRAY));
        qgl!(qglEnableClientState(GL_COLOR_ARRAY));
    }

    //
    // call shader function
    //
    RB_IterateStagesGeneric(input);

    //
    // now do any dynamic lighting needed
    //
    if tess.dlightBits != 0
        && (*tess.shader).sort <= SS_OPAQUE as f32
        && ((*tess.shader).surfaceFlags & (SURF_NODLIGHT | SURF_SKY)) == 0
    {
        ProjectDlightTexture();
    }

    //
    // now do fog
    //
    if tess.fogNum != 0 && (*tess.shader).fogPass != 0 {
        RB_FogPass();
    }

    //
    // unlock arrays
    //
    if qglUnlockArraysEXT.is_some() {
        qgl!(qglUnlockArraysEXT());
        GLimp_LogComment(cs!("glUnlockArraysEXT\n") as *mut c_char);
    }

    //
    // reset polygon offset
    //
    if (*(*input).shader).polygonOffset != 0 {
        qgl!(qglDisable(GL_POLYGON_OFFSET_FILL));
    }
}

/*
** RB_StageIteratorVertexLitTexture
*/
#[no_mangle]
pub unsafe extern "C" fn RB_StageIteratorVertexLitTexture() {
    let input: *mut shaderCommands_t = addr_of_mut!(tess);

    let shader: *mut shader_t = (*input).shader;

    //
    // compute colors
    //
    RB_CalcDiffuseColor(tess.svars.colors.as_mut_ptr() as *mut u8);

    //
    // log this call
    //
    if (*r_logFile).integer != 0 {
        // don't just call LogComment, or we will get
        // a call to va() every frame!
        GLimp_LogComment(va(
            cs!("--- RB_StageIteratorVertexLitTexturedUnfogged( %s ) ---\n") as *mut c_char,
            (*tess.shader).name.as_ptr(),
        ));
    }

    //
    // set face culling appropriately
    //
    GL_Cull((*(*input).shader).cullType as c_int);

    //
    // set arrays and lock
    //
    qgl!(qglEnableClientState(GL_COLOR_ARRAY));
    qgl!(qglEnableClientState(GL_TEXTURE_COORD_ARRAY));

    qgl!(qglColorPointer(4, GL_UNSIGNED_BYTE, 0, tess.svars.colors.as_ptr() as *const c_void));
    qgl!(qglTexCoordPointer(2, GL_FLOAT, 16, tess.texCoords[0][0].as_ptr() as *const c_void));
    qgl!(qglVertexPointer(3, GL_FLOAT, 16, (*input).xyz.as_ptr() as *const c_void));

    if qglLockArraysEXT.is_some() {
        qgl!(qglLockArraysEXT(0, (*input).numVertexes));
        GLimp_LogComment(cs!("glLockArraysEXT\n") as *mut c_char);
    }

    //
    // call special shade routine
    //
    R_BindAnimatedImage(addr_of_mut!((**tess.xstages).bundle[0]));
    GL_State((**tess.xstages).stateBits as c_ulong);
    R_DrawElements((*input).numIndexes, (*input).indexes.as_ptr());

    //
    // now do any dynamic lighting needed
    //
    if tess.dlightBits != 0 && (*tess.shader).sort <= SS_OPAQUE as f32 {
        ProjectDlightTexture();
    }

    //
    // now do fog
    //
    if tess.fogNum != 0 && (*tess.shader).fogPass != 0 {
        RB_FogPass();
    }

    //
    // unlock arrays
    //
    if qglUnlockArraysEXT.is_some() {
        qgl!(qglUnlockArraysEXT());
        GLimp_LogComment(cs!("glUnlockArraysEXT\n") as *mut c_char);
    }
    let _ = shader;
}

//define	REPLACE_MODE

#[no_mangle]
pub unsafe extern "C" fn RB_StageIteratorLightmappedMultitexture() {
    let input: *mut shaderCommands_t = addr_of_mut!(tess);

    //
    // log this call
    //
    if (*r_logFile).integer != 0 {
        // don't just call LogComment, or we will get
        // a call to va() every frame!
        GLimp_LogComment(va(
            cs!("--- RB_StageIteratorLightmappedMultitexture( %s ) ---\n") as *mut c_char,
            (*tess.shader).name.as_ptr(),
        ));
    }

    //
    // set face culling appropriately
    //
    GL_Cull((*(*input).shader).cullType as c_int);

    //
    // set color, pointers, and lock
    //
    GL_State(GLS_DEFAULT as c_ulong);
    qgl!(qglVertexPointer(3, GL_FLOAT, 16, (*input).xyz.as_ptr() as *const c_void));

    qgl!(qglEnableClientState(GL_COLOR_ARRAY));
    qgl!(qglColorPointer(4, GL_UNSIGNED_BYTE, 0, tess.constantColor255.as_ptr() as *const c_void));

    //
    // select base stage
    //
    GL_SelectTexture(0);

    qgl!(qglEnableClientState(GL_TEXTURE_COORD_ARRAY));
    R_BindAnimatedImage(addr_of_mut!((**tess.xstages).bundle[0]));
    qgl!(qglTexCoordPointer(2, GL_FLOAT, 16, tess.texCoords[0][0].as_ptr() as *const c_void));

    //
    // configure second stage
    //
    GL_SelectTexture(1);
    qgl!(qglEnable(GL_TEXTURE_2D));
    if (*r_lightmap).integer != 0 {
        GL_TexEnv(GL_REPLACE as c_int);
    } else {
        GL_TexEnv(GL_MODULATE as c_int);
    }
    R_BindAnimatedImage(addr_of_mut!((**tess.xstages).bundle[1]));
    qgl!(qglEnableClientState(GL_TEXTURE_COORD_ARRAY));
    qgl!(qglTexCoordPointer(2, GL_FLOAT, 16, tess.texCoords[0][1].as_ptr() as *const c_void));

    //
    // lock arrays
    //
    if qglLockArraysEXT.is_some() {
        qgl!(qglLockArraysEXT(0, (*input).numVertexes));
        GLimp_LogComment(cs!("glLockArraysEXT\n") as *mut c_char);
    }

    R_DrawElements((*input).numIndexes, (*input).indexes.as_ptr());

    //
    // disable texturing on TEXTURE1, then select TEXTURE0
    //
    qgl!(qglDisable(GL_TEXTURE_2D));
    qgl!(qglDisableClientState(GL_TEXTURE_COORD_ARRAY));

    GL_SelectTexture(0);

    //
    // now do any dynamic lighting needed
    //
    if tess.dlightBits != 0 && (*tess.shader).sort <= SS_OPAQUE as f32 {
        ProjectDlightTexture();
    }

    //
    // now do fog
    //
    if tess.fogNum != 0 && (*tess.shader).fogPass != 0 {
        RB_FogPass();
    }

    //
    // unlock arrays
    //
    if qglUnlockArraysEXT.is_some() {
        qgl!(qglUnlockArraysEXT());
        GLimp_LogComment(cs!("glUnlockArraysEXT\n") as *mut c_char);
    }
}

/*
** RB_EndSurface
*/
#[no_mangle]
pub unsafe extern "C" fn RB_EndSurface() {
    let input: *mut shaderCommands_t = addr_of_mut!(tess);

    if (*input).numIndexes == 0 {
        return;
    }

    if (*input).indexes[SHADER_MAX_INDEXES as usize - 1] != 0 {
        ri_error!(ERR_DROP, "RB_EndSurface() - SHADER_MAX_INDEXES hit");
    }
    if (*input).xyz[SHADER_MAX_VERTEXES as usize - 1][0] != 0.0 {
        ri_error!(ERR_DROP, "RB_EndSurface() - SHADER_MAX_VERTEXES hit");
    }

    if tess.shader == tr.shadowShader {
        RB_ShadowTessEnd();
        return;
    }

    // for debugging of sort order issues, stop rendering after a given sort value
    if (*r_debugSort).integer != 0 && ((*r_debugSort).integer as f32) < (*tess.shader).sort {
        return;
    }

    //
    // update performance counters
    //
    backEnd.pc.c_shaders = backEnd.pc.c_shaders.wrapping_add(1);
    backEnd.pc.c_vertexes = backEnd.pc.c_vertexes.wrapping_add(tess.numVertexes);
    backEnd.pc.c_indexes = backEnd.pc.c_indexes.wrapping_add(tess.numIndexes);
    backEnd.pc.c_totalIndexes = backEnd.pc.c_totalIndexes.wrapping_add(tess.numIndexes.wrapping_mul(tess.numPasses));

    //
    // call off to shader specific tess end function
    //
    (tess.currentStageIteratorFunc.unwrap())();

    //
    // draw debugging stuff
    //
    if (*r_showtris).integer != 0 {
        DrawTris(input);
    }
    if (*r_shownormals).integer != 0 {
        DrawNormals(input);
    }
    // clear shader so we can tell we don't have any unclosed surfaces
    tess.numIndexes = 0;

    GLimp_LogComment(cs!("----------\n") as *mut c_char);
}

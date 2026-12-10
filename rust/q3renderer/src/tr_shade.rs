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
use crate::tr_main::Renderer;
use crate::tr_backend::{GL_Bind, GL_Cull, GL_SelectTexture, GL_State, GL_TexEnv};
use crate::tr_init::{
    glState, r_debugSort, r_lightmap, r_logFile, r_offsetFactor, r_offsetUnits, r_primitives,
    r_shownormals, r_showtris, r_uiFullScreen, r_vertexLight,
};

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

/// tr_shade.c's file statics, in the [`Renderer`](crate::tr_main::Renderer).
pub struct ShadeState {
    /// for seeing how long our average strips are
    pub(crate) c_vertexes: c_int,
    pub(crate) c_begins: c_int,
    pub(crate) setArraysOnce: qboolean,
}

impl ShadeState {
    pub(crate) const fn new() -> Self {
        ShadeState {
            c_vertexes: 0,
            c_begins: 0,
            setArraysOnce: qfalse,
        }
    }
}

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
unsafe fn R_ArrayElementDiscrete(r: &mut Renderer, index: GLint) {
    let index = index as usize;
    qgl().Color4ubv(r.tess.svars.colors[index].as_ptr());
    if glState.currenttmu != 0 {
        qgl().MultiTexCoord2fARB(
            0,
            r.tess.svars.texcoords[0][index][0],
            r.tess.svars.texcoords[0][index][1]
        );
        qgl().MultiTexCoord2fARB(
            1,
            r.tess.svars.texcoords[1][index][0],
            r.tess.svars.texcoords[1][index][1]
        );
    } else {
        qgl().TexCoord2fv(r.tess.svars.texcoords[0][index].as_ptr());
    }
    qgl().Vertex3fv(r.tess.xyz[index].as_ptr());
}

/*
===================
R_DrawStripElements

===================
*/

unsafe fn R_DrawStripElements(
    r: &mut Renderer,
    numIndexes: c_int,
    indexes: *const glIndex_t,
    element: unsafe fn(&mut Renderer, GLint),
) {
    let element = |r: &mut Renderer, i: glIndex_t| element(r, i as GLint);
    let mut last: [c_int; 3] = [-1, -1, -1];
    let mut even: qboolean;

    r.shade.c_begins = r.shade.c_begins.wrapping_add(1);

    if numIndexes <= 0 {
        return;
    }

    qgl().Begin(GL_TRIANGLE_STRIP);

    // prime the strip
    element(r, *indexes);
    element(r, *indexes.add(1));
    element(r, *indexes.add(2));
    r.shade.c_vertexes = r.shade.c_vertexes.wrapping_add(3);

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
                element(r, ix(2));
                r.shade.c_vertexes = r.shade.c_vertexes.wrapping_add(1);
                even = qtrue;
            }
            // otherwise we're done with this strip so finish it and start
            // a new one
            else {
                qgl().End();

                qgl().Begin(GL_TRIANGLE_STRIP);
                r.shade.c_begins = r.shade.c_begins.wrapping_add(1);

                element(r, ix(0));
                element(r, ix(1));
                element(r, ix(2));

                r.shade.c_vertexes = r.shade.c_vertexes.wrapping_add(3);

                even = qfalse;
            }
        } else {
            // check previous triangle to see if we're continuing a strip
            if last[2] as glIndex_t == ix(1) && last[0] as glIndex_t == ix(0) {
                element(r, ix(2));
                r.shade.c_vertexes = r.shade.c_vertexes.wrapping_add(1);

                even = qfalse;
            }
            // otherwise we're done with this strip so finish it and start
            // a new one
            else {
                qgl().End();

                qgl().Begin(GL_TRIANGLE_STRIP);
                r.shade.c_begins = r.shade.c_begins.wrapping_add(1);

                element(r, ix(0));
                element(r, ix(1));
                element(r, ix(2));
                r.shade.c_vertexes = r.shade.c_vertexes.wrapping_add(3);

                even = qfalse;
            }
        }

        // cache the last three vertices
        last[0] = ix(0) as c_int;
        last[1] = ix(1) as c_int;
        last[2] = ix(2) as c_int;
        i += 3;
    }

    qgl().End();
}

/*
==================
R_DrawElements

Optionally performs our own glDrawElements that looks for strip conditions
instead of using the single glDrawElements call that may be inefficient
without compiled vertex arrays.
==================
*/
unsafe fn R_DrawElements(r: &mut Renderer, numIndexes: c_int, indexes: *const glIndex_t) {
    let mut primitives = r_primitives.get().integer();

    // default is to use triangles if compiled vertex arrays are present
    if primitives == 0 {
        if qgl().compiled_vertex_arrays() {
            primitives = 2;
        } else {
            primitives = 1;
        }
    }

    if primitives == 2 {
        qgl().DrawElements(GL_TRIANGLES, numIndexes, GL_INDEX_TYPE, indexes as *const c_void);
        return;
    }

    if primitives == 1 {
        R_DrawStripElements(r, numIndexes, indexes, |_, i| qgl().ArrayElement(i));
        return;
    }

    if primitives == 3 {
        R_DrawStripElements(r, numIndexes, indexes, R_ArrayElementDiscrete);
        return;
    }

    // anything else will cause no drawing
}

/*
=============================================================

SURFACE SHADERS

=============================================================
*/

/*
=================
R_BindAnimatedImage

=================
*/
unsafe fn R_BindAnimatedImage(r: &mut Renderer, bundle: *mut textureBundle_t) {
    if (*bundle).isVideoMap != 0 {
        ri!(CIN_RunCinematic((*bundle).videoMapHandle));
        ri!(CIN_UploadCinematic((*bundle).videoMapHandle));
        return;
    }

    if (*bundle).numImageAnimations <= 1 {
        GL_Bind(r, (*bundle).image[0]);
        return;
    }

    // it is necessary to do this messy calc to make sure animations line up
    // exactly with waveforms of the same frequency
    let mut index = myftol(r.tess.shaderTime * (*bundle).imageAnimationSpeed * FUNCTABLE_SIZE as f32);
    index >>= FUNCTABLE_SIZE2;

    if index < 0 {
        index = 0; // may happen with shader time offsets
    }
    index %= (*bundle).numImageAnimations;

    GL_Bind(r, (*bundle).image[index as usize]);
}

/*
================
DrawTris

Draws triangle outlines for debugging
================
*/
unsafe fn DrawTris(r: &mut Renderer, input: *mut shaderCommands_t) {
    GL_Bind(r, r.tr.whiteImage);
    qgl().Color3f(1.0, 1.0, 1.0);

    GL_State((GLS_POLYMODE_LINE | GLS_DEPTHMASK_TRUE) as c_ulong);
    qgl().DepthRange(0.0, 0.0);

    qgl().DisableClientState(GL_COLOR_ARRAY);
    qgl().DisableClientState(GL_TEXTURE_COORD_ARRAY);

    qgl().VertexPointer(3, GL_FLOAT, 16, (*input).xyz.as_ptr() as *const c_void); // padded for SIMD

    if qgl().compiled_vertex_arrays() {
        qgl().LockArraysEXT(0, (*input).numVertexes);
        GLimp_LogComment(cs!("glLockArraysEXT\n") as *mut c_char);
    }

    R_DrawElements(r, (*input).numIndexes, (*input).indexes.as_ptr());

    if qgl().compiled_vertex_arrays() {
        qgl().UnlockArraysEXT();
        GLimp_LogComment(cs!("glUnlockArraysEXT\n") as *mut c_char);
    }
    qgl().DepthRange(0.0, 1.0);
}

/*
================
DrawNormals

Draws vertex normals for debugging
================
*/
unsafe fn DrawNormals(r: &mut Renderer, input: *mut shaderCommands_t) {
    let mut temp: vec3_t = [0.0; 3];

    GL_Bind(r, r.tr.whiteImage);
    qgl().Color3f(1.0, 1.0, 1.0);
    qgl().DepthRange(0.0, 0.0); // never occluded
    GL_State((GLS_POLYMODE_LINE | GLS_DEPTHMASK_TRUE) as c_ulong);

    qgl().Begin(GL_LINES);
    for i in 0..(*input).numVertexes as usize {
        qgl().Vertex3fv((*input).xyz[i].as_ptr());
        VectorMA(&(*input).xyz[i], 2.0, &(*input).normal[i], &mut temp);
        qgl().Vertex3fv(temp.as_ptr());
    }
    qgl().End();

    qgl().DepthRange(0.0, 1.0);
}

/*
==============
RB_BeginSurface

We must set some things up before beginning any tesselation,
because a surface may be forced to perform a RB_End due
to overflow.
==============
*/
pub(crate) unsafe fn RB_BeginSurface(r: &mut Renderer, shader: *mut shader_t, fogNum: c_int) {
    let state: *mut shader_t = if !(*shader).remappedShader.is_null() { (*shader).remappedShader } else { shader };

    r.tess.numIndexes = 0;
    r.tess.numVertexes = 0;
    r.tess.shader = state;
    r.tess.fogNum = fogNum;
    r.tess.dlightBits = 0; // will be OR'd in by surface functions
    r.tess.xstages = (*state).stages.as_mut_ptr();
    r.tess.numPasses = (*state).numUnfoggedPasses;
    r.tess.currentStageIteratorFunc = (*state).optimalStageIteratorFunc;

    r.tess.shaderTime = r.backEnd.refdef.floatTime - (*r.tess.shader).timeOffset;
    if (*r.tess.shader).clampTime != 0.0 && r.tess.shaderTime >= (*r.tess.shader).clampTime {
        r.tess.shaderTime = (*r.tess.shader).clampTime;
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
unsafe fn DrawMultitextured(r: &mut Renderer, input: *mut shaderCommands_t, stage: c_int) {
    let pStage: *mut shaderStage_t = *r.tess.xstages.add(stage as usize);

    GL_State((*pStage).stateBits as c_ulong);

    // this is an ugly hack to work around a GeForce driver
    // bug with multitexture and clip planes
    if r.backEnd.viewParms.isPortal != 0 {
        qgl().PolygonMode(GL_FRONT_AND_BACK, GL_FILL);
    }

    //
    // base
    //
    GL_SelectTexture(0);
    qgl().TexCoordPointer(2, GL_FLOAT, 0, (*input).svars.texcoords[0].as_ptr() as *const c_void);
    R_BindAnimatedImage(r, addr_of_mut!((*pStage).bundle[0]));

    //
    // lightmap/secondary pass
    //
    GL_SelectTexture(1);
    qgl().Enable(GL_TEXTURE_2D);
    qgl().EnableClientState(GL_TEXTURE_COORD_ARRAY);

    if r_lightmap.get().integer() != 0 {
        GL_TexEnv(GL_REPLACE as c_int);
    } else {
        GL_TexEnv((*r.tess.shader).multitextureEnv);
    }

    qgl().TexCoordPointer(2, GL_FLOAT, 0, (*input).svars.texcoords[1].as_ptr() as *const c_void);

    R_BindAnimatedImage(r, addr_of_mut!((*pStage).bundle[1]));

    R_DrawElements(r, (*input).numIndexes, (*input).indexes.as_ptr());

    //
    // disable texturing on TEXTURE1, then select TEXTURE0
    //
    //qglDisableClientState( GL_TEXTURE_COORD_ARRAY );
    qgl().Disable(GL_TEXTURE_2D);

    GL_SelectTexture(0);
}

/*
===================
ProjectDlightTexture

Perform dynamic lighting with another rendering pass
===================
*/
unsafe fn ProjectDlightTexture(r: &mut Renderer) {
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

    if r.backEnd.refdef.num_dlights == 0 {
        return;
    }

    for l in 0..r.backEnd.refdef.num_dlights {
        if (r.tess.dlightBits & (1 << l)) == 0 {
            continue; // this surface definately doesn't have any of this light
        }

        let dl: *mut dlight_t = r.backEnd.refdef.dlights.add(l as usize);
        VectorCopy(&(*dl).transformed, &mut origin);
        radius = (*dl).radius;
        scale = 1.0f32 / radius;

        floatColor[0] = (*dl).color[0] * 255.0f32;
        floatColor[1] = (*dl).color[1] * 255.0f32;
        floatColor[2] = (*dl).color[2] * 255.0f32;
        for i in 0..r.tess.numVertexes as usize {
            let mut dist: vec3_t = [0.0; 3];
            let mut clip: c_int;
            let texCoords = &mut texCoordsArray[i];
            let colors = &mut colorArray[i];

            r.backEnd.pc.c_dlightVertexes = r.backEnd.pc.c_dlightVertexes.wrapping_add(1);

            VectorSubtract(&origin, &r.tess.xyz[i], &mut dist);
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
        while i < r.tess.numIndexes as usize {
            let a = r.tess.indexes[i];
            let b = r.tess.indexes[i + 1];
            let c = r.tess.indexes[i + 2];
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

        qgl().EnableClientState(GL_TEXTURE_COORD_ARRAY);
        qgl().TexCoordPointer(2, GL_FLOAT, 0, texCoordsArray.as_ptr() as *const c_void);

        qgl().EnableClientState(GL_COLOR_ARRAY);
        qgl().ColorPointer(4, GL_UNSIGNED_BYTE, 0, colorArray.as_ptr() as *const c_void);

        GL_Bind(r, r.tr.dlightImage);
        // include GLS_DEPTHFUNC_EQUAL so alpha tested surfaces don't add light
        // where they aren't rendered
        if (*dl).additive != 0 {
            GL_State((GLS_SRCBLEND_ONE | GLS_DSTBLEND_ONE | GLS_DEPTHFUNC_EQUAL) as c_ulong);
        } else {
            GL_State((GLS_SRCBLEND_DST_COLOR | GLS_DSTBLEND_ONE | GLS_DEPTHFUNC_EQUAL) as c_ulong);
        }
        R_DrawElements(r, numIndexes, hitIndexes.as_ptr());
        r.backEnd.pc.c_totalIndexes = r.backEnd.pc.c_totalIndexes.wrapping_add(numIndexes);
        r.backEnd.pc.c_dlightIndexes = r.backEnd.pc.c_dlightIndexes.wrapping_add(numIndexes);
    }
}

/*
===================
RB_FogPass

Blends a fog texture on top of everything else
===================
*/
unsafe fn RB_FogPass(r: &mut Renderer) {
    qgl().EnableClientState(GL_COLOR_ARRAY);
    qgl().ColorPointer(4, GL_UNSIGNED_BYTE, 0, r.tess.svars.colors.as_ptr() as *const c_void);

    qgl().EnableClientState(GL_TEXTURE_COORD_ARRAY);
    qgl().TexCoordPointer(2, GL_FLOAT, 0, r.tess.svars.texcoords[0].as_ptr() as *const c_void);

    let fog: *mut fog_t = (*r.tr.world).fogs.add(r.tess.fogNum as usize);

    for i in 0..r.tess.numVertexes as usize {
        r.tess.svars.colors[i] = (*fog).colorInt.to_ne_bytes();
    }

    let st = r.tess.svars.texcoords[0].as_mut_ptr() as *mut f32;
    RB_CalcFogTexCoords(r, st);

    GL_Bind(r, r.tr.fogImage);

    if (*r.tess.shader).fogPass == FP_EQUAL {
        GL_State((GLS_SRCBLEND_SRC_ALPHA | GLS_DSTBLEND_ONE_MINUS_SRC_ALPHA | GLS_DEPTHFUNC_EQUAL) as c_ulong);
    } else {
        GL_State((GLS_SRCBLEND_SRC_ALPHA | GLS_DSTBLEND_ONE_MINUS_SRC_ALPHA) as c_ulong);
    }

    R_DrawElements(r, r.tess.numIndexes, r.tess.indexes.as_ptr());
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
unsafe fn ComputeColors(r: &mut Renderer, pStage: *mut shaderStage_t) {
    let colors = r.tess.svars.colors.as_mut_ptr() as *mut u8;
    let n = r.tess.numVertexes as usize;

    //
    // rgbGen
    //
    match (*pStage).rgbGen {
        CGEN_IDENTITY => {
            Com_Memset(colors as *mut c_void, 0xff, (r.tess.numVertexes * 4) as usize);
        }
        CGEN_LIGHTING_DIFFUSE => {
            RB_CalcDiffuseColor(r, colors);
        }
        CGEN_EXACT_VERTEX => {
            Com_Memcpy(
                colors as *mut c_void,
                r.tess.vertexColors.as_ptr() as *const c_void,
                n * size_of::<color4ub_t>(),
            );
        }
        CGEN_CONST => {
            for i in 0..n {
                r.tess.svars.colors[i] = (*pStage).constantColor;
            }
        }
        CGEN_VERTEX => {
            if r.tr.identityLight == 1.0 {
                Com_Memcpy(
                    colors as *mut c_void,
                    r.tess.vertexColors.as_ptr() as *const c_void,
                    n * size_of::<color4ub_t>(),
                );
            } else {
                for i in 0..n {
                    r.tess.svars.colors[i][0] = f2b(r.tess.vertexColors[i][0] as f32 * r.tr.identityLight);
                    r.tess.svars.colors[i][1] = f2b(r.tess.vertexColors[i][1] as f32 * r.tr.identityLight);
                    r.tess.svars.colors[i][2] = f2b(r.tess.vertexColors[i][2] as f32 * r.tr.identityLight);
                    r.tess.svars.colors[i][3] = r.tess.vertexColors[i][3];
                }
            }
        }
        CGEN_ONE_MINUS_VERTEX => {
            if r.tr.identityLight == 1.0 {
                for i in 0..n {
                    r.tess.svars.colors[i][0] = (255 - r.tess.vertexColors[i][0] as c_int) as byte;
                    r.tess.svars.colors[i][1] = (255 - r.tess.vertexColors[i][1] as c_int) as byte;
                    r.tess.svars.colors[i][2] = (255 - r.tess.vertexColors[i][2] as c_int) as byte;
                }
            } else {
                for i in 0..n {
                    r.tess.svars.colors[i][0] =
                        f2b((255 - r.tess.vertexColors[i][0] as c_int) as f32 * r.tr.identityLight);
                    r.tess.svars.colors[i][1] =
                        f2b((255 - r.tess.vertexColors[i][1] as c_int) as f32 * r.tr.identityLight);
                    r.tess.svars.colors[i][2] =
                        f2b((255 - r.tess.vertexColors[i][2] as c_int) as f32 * r.tr.identityLight);
                }
            }
        }
        CGEN_FOG => {
            let fog: *mut fog_t = (*r.tr.world).fogs.add(r.tess.fogNum as usize);

            for i in 0..n {
                r.tess.svars.colors[i] = (*fog).colorInt.to_ne_bytes();
            }
        }
        CGEN_WAVEFORM => {
            RB_CalcWaveColor(r, addr_of!((*pStage).rgbWave), colors);
        }
        CGEN_ENTITY => {
            RB_CalcColorFromEntity(r, colors);
        }
        CGEN_ONE_MINUS_ENTITY => {
            RB_CalcColorFromOneMinusEntity(r, colors);
        }
        _ => {
            // default: and CGEN_IDENTITY_LIGHTING
            Com_Memset(colors as *mut c_void, r.tr.identityLightByte, (r.tess.numVertexes * 4) as usize);
        }
    }

    //
    // alphaGen
    //
    match (*pStage).alphaGen {
        AGEN_SKIP => {}
        AGEN_IDENTITY => {
            if (*pStage).rgbGen != CGEN_IDENTITY {
                if ((*pStage).rgbGen == CGEN_VERTEX && r.tr.identityLight != 1.0) || (*pStage).rgbGen != CGEN_VERTEX {
                    for i in 0..n {
                        r.tess.svars.colors[i][3] = 0xff;
                    }
                }
            }
        }
        AGEN_CONST => {
            if (*pStage).rgbGen != CGEN_CONST {
                for i in 0..n {
                    r.tess.svars.colors[i][3] = (*pStage).constantColor[3];
                }
            }
        }
        AGEN_WAVEFORM => {
            RB_CalcWaveAlpha(r, addr_of!((*pStage).alphaWave), colors);
        }
        AGEN_LIGHTING_SPECULAR => {
            RB_CalcSpecularAlpha(r, colors);
        }
        AGEN_ENTITY => {
            RB_CalcAlphaFromEntity(r, colors);
        }
        AGEN_ONE_MINUS_ENTITY => {
            RB_CalcAlphaFromOneMinusEntity(r, colors);
        }
        AGEN_VERTEX => {
            if (*pStage).rgbGen != CGEN_VERTEX {
                for i in 0..n {
                    r.tess.svars.colors[i][3] = r.tess.vertexColors[i][3];
                }
            }
        }
        AGEN_ONE_MINUS_VERTEX => {
            for i in 0..n {
                r.tess.svars.colors[i][3] = (255 - r.tess.vertexColors[i][3] as c_int) as byte;
            }
        }
        AGEN_PORTAL => {
            let mut alpha: byte;

            for i in 0..n {
                let mut len: f32;
                let mut v: vec3_t = [0.0; 3];

                VectorSubtract(&r.tess.xyz[i], &r.backEnd.viewParms.or.origin, &mut v);
                len = VectorLength(&v);

                len /= (*r.tess.shader).portalRange;

                if len < 0.0 {
                    alpha = 0;
                } else if len > 1.0 {
                    alpha = 0xff;
                } else {
                    alpha = f2b(len * 0xff as f32);
                }

                r.tess.svars.colors[i][3] = alpha;
            }
        }
        _ => {}
    }

    //
    // fog adjustment for colors to fade out as fog increases
    //
    if r.tess.fogNum != 0 {
        match (*pStage).adjustColorsForFog {
            ACFF_MODULATE_RGB => RB_CalcModulateColorsByFog(r, colors),
            ACFF_MODULATE_ALPHA => RB_CalcModulateAlphasByFog(r, colors),
            ACFF_MODULATE_RGBA => RB_CalcModulateRGBAsByFog(r, colors),
            _ => {} // ACFF_NONE
        }
    }
}

/*
===============
ComputeTexCoords
===============
*/
unsafe fn ComputeTexCoords(r: &mut Renderer, pStage: *mut shaderStage_t) {
    for b in 0..NUM_TEXTURE_BUNDLES as usize {
        let bundle: *mut textureBundle_t = addr_of_mut!((*pStage).bundle[b]);
        let dst = r.tess.svars.texcoords[b].as_mut_ptr() as *mut f32;

        //
        // generate the texture coordinates
        //
        match (*bundle).tcGen {
            TCGEN_IDENTITY => {
                Com_Memset(dst as *mut c_void, 0, size_of::<f32>() * 2 * r.tess.numVertexes as usize);
            }
            TCGEN_TEXTURE => {
                for i in 0..r.tess.numVertexes as usize {
                    r.tess.svars.texcoords[b][i][0] = r.tess.texCoords[i][0][0];
                    r.tess.svars.texcoords[b][i][1] = r.tess.texCoords[i][0][1];
                }
            }
            TCGEN_LIGHTMAP => {
                for i in 0..r.tess.numVertexes as usize {
                    r.tess.svars.texcoords[b][i][0] = r.tess.texCoords[i][1][0];
                    r.tess.svars.texcoords[b][i][1] = r.tess.texCoords[i][1][1];
                }
            }
            TCGEN_VECTOR => {
                for i in 0..r.tess.numVertexes as usize {
                    r.tess.svars.texcoords[b][i][0] = DotProduct(&r.tess.xyz[i], &(*bundle).tcGenVectors[0]);
                    r.tess.svars.texcoords[b][i][1] = DotProduct(&r.tess.xyz[i], &(*bundle).tcGenVectors[1]);
                }
            }
            TCGEN_FOG => {
                RB_CalcFogTexCoords(r, dst);
            }
            TCGEN_ENVIRONMENT_MAPPED => {
                RB_CalcEnvironmentTexCoords(r, dst);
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
                    RB_CalcTurbulentTexCoords(r, addr_of!((*texMod).wave), dst);
                }
                TMOD_ENTITY_TRANSLATE => {
                    RB_CalcScrollTexCoords(r, (*r.backEnd.currentEntity).e.shaderTexCoord.as_ptr(), dst);
                }
                TMOD_SCROLL => {
                    RB_CalcScrollTexCoords(r, (*texMod).scroll.as_ptr(), dst);
                }
                TMOD_SCALE => {
                    RB_CalcScaleTexCoords(r, (*texMod).scale.as_ptr(), dst);
                }
                TMOD_STRETCH => {
                    RB_CalcStretchTexCoords(r, addr_of!((*texMod).wave), dst);
                }
                TMOD_TRANSFORM => {
                    RB_CalcTransformTexCoords(r, texMod, dst);
                }
                TMOD_ROTATE => {
                    RB_CalcRotateTexCoords(r, (*texMod).rotateSpeed, dst);
                }
                _ => {
                    ri_error!(
                        ERR_DROP,
                        "ERROR: unknown texmod '%d' in shader '%s'\n",
                        (*texMod).type_,
                        (*r.tess.shader).name.as_ptr()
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
unsafe fn RB_IterateStagesGeneric(r: &mut Renderer, input: *mut shaderCommands_t) {
    for stage in 0..MAX_SHADER_STAGES {
        let pStage: *mut shaderStage_t = *r.tess.xstages.add(stage as usize);

        if pStage.is_null() {
            break;
        }

        ComputeColors(r, pStage);
        ComputeTexCoords(r, pStage);

        if r.shade.setArraysOnce == 0 {
            qgl().EnableClientState(GL_COLOR_ARRAY);
            qgl().ColorPointer(4, GL_UNSIGNED_BYTE, 0, (*input).svars.colors.as_ptr() as *const c_void);
        }

        //
        // do multitexture
        //
        if !(*pStage).bundle[1].image[0].is_null() {
            DrawMultitextured(r, input, stage);
        } else {
            if r.shade.setArraysOnce == 0 {
                qgl().TexCoordPointer(2, GL_FLOAT, 0, (*input).svars.texcoords[0].as_ptr() as *const c_void);
            }

            //
            // set state
            //
            if (*pStage).bundle[0].vertexLightmap != 0
                && r_vertexLight.get().integer() != 0
                && r_uiFullScreen.get().integer() == 0
                && r_lightmap.get().integer() != 0
            {
                GL_Bind(r, r.tr.whiteImage);
            } else {
                R_BindAnimatedImage(r, addr_of_mut!((*pStage).bundle[0]));
            }

            GL_State((*pStage).stateBits as c_ulong);

            //
            // draw
            //
            R_DrawElements(r, (*input).numIndexes, (*input).indexes.as_ptr());
        }
        // allow skipping out to show just lightmaps during development
        if r_lightmap.get().integer() != 0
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
pub unsafe fn RB_StageIteratorGeneric(r: &mut Renderer) {
    let input: *mut shaderCommands_t = addr_of_mut!(r.tess);

    RB_DeformTessGeometry(r);

    //
    // log this call
    //
    if r_logFile.get().integer() != 0 {
        // don't just call LogComment, or we will get
        // a call to va() every frame!
        GLimp_LogComment(va!(
            cs!("--- RB_StageIteratorGeneric( %s ) ---\n") as *mut c_char,
            (*r.tess.shader).name.as_ptr(),
        ));
    }

    //
    // set face culling appropriately
    //
    GL_Cull(r, (*(*input).shader).cullType as c_int);

    // set polygon offset if necessary
    if (*(*input).shader).polygonOffset != 0 {
        qgl().Enable(GL_POLYGON_OFFSET_FILL);
        qgl().PolygonOffset(r_offsetFactor.get().value(), r_offsetUnits.get().value());
    }

    //
    // if there is only a single pass then we can enable color
    // and texture arrays before we compile, otherwise we need
    // to avoid compiling those arrays since they will change
    // during multipass rendering
    //
    if r.tess.numPasses > 1 || (*(*input).shader).multitextureEnv != 0 {
        r.shade.setArraysOnce = qfalse;
        qgl().DisableClientState(GL_COLOR_ARRAY);
        qgl().DisableClientState(GL_TEXTURE_COORD_ARRAY);
    } else {
        r.shade.setArraysOnce = qtrue;

        qgl().EnableClientState(GL_COLOR_ARRAY);
        qgl().ColorPointer(4, GL_UNSIGNED_BYTE, 0, r.tess.svars.colors.as_ptr() as *const c_void);

        qgl().EnableClientState(GL_TEXTURE_COORD_ARRAY);
        qgl().TexCoordPointer(2, GL_FLOAT, 0, r.tess.svars.texcoords[0].as_ptr() as *const c_void);
    }

    //
    // lock XYZ
    //
    qgl().VertexPointer(3, GL_FLOAT, 16, (*input).xyz.as_ptr() as *const c_void); // padded for SIMD
    if qgl().compiled_vertex_arrays() {
        qgl().LockArraysEXT(0, (*input).numVertexes);
        GLimp_LogComment(cs!("glLockArraysEXT\n") as *mut c_char);
    }

    //
    // enable color and texcoord arrays after the lock if necessary
    //
    if r.shade.setArraysOnce == 0 {
        qgl().EnableClientState(GL_TEXTURE_COORD_ARRAY);
        qgl().EnableClientState(GL_COLOR_ARRAY);
    }

    //
    // call shader function
    //
    RB_IterateStagesGeneric(r, input);

    //
    // now do any dynamic lighting needed
    //
    if r.tess.dlightBits != 0
        && (*r.tess.shader).sort <= SS_OPAQUE as f32
        && ((*r.tess.shader).surfaceFlags & (SURF_NODLIGHT | SURF_SKY)) == 0
    {
        ProjectDlightTexture(r);
    }

    //
    // now do fog
    //
    if r.tess.fogNum != 0 && (*r.tess.shader).fogPass != 0 {
        RB_FogPass(r);
    }

    //
    // unlock arrays
    //
    if qgl().compiled_vertex_arrays() {
        qgl().UnlockArraysEXT();
        GLimp_LogComment(cs!("glUnlockArraysEXT\n") as *mut c_char);
    }

    //
    // reset polygon offset
    //
    if (*(*input).shader).polygonOffset != 0 {
        qgl().Disable(GL_POLYGON_OFFSET_FILL);
    }
}

/*
** RB_StageIteratorVertexLitTexture
*/
pub unsafe fn RB_StageIteratorVertexLitTexture(r: &mut Renderer) {
    let input: *mut shaderCommands_t = addr_of_mut!(r.tess);

    let shader: *mut shader_t = (*input).shader;

    //
    // compute colors
    //
    let colors = r.tess.svars.colors.as_mut_ptr() as *mut u8;
    RB_CalcDiffuseColor(r, colors);

    //
    // log this call
    //
    if r_logFile.get().integer() != 0 {
        // don't just call LogComment, or we will get
        // a call to va() every frame!
        GLimp_LogComment(va!(
            cs!("--- RB_StageIteratorVertexLitTexturedUnfogged( %s ) ---\n") as *mut c_char,
            (*r.tess.shader).name.as_ptr(),
        ));
    }

    //
    // set face culling appropriately
    //
    GL_Cull(r, (*(*input).shader).cullType as c_int);

    //
    // set arrays and lock
    //
    qgl().EnableClientState(GL_COLOR_ARRAY);
    qgl().EnableClientState(GL_TEXTURE_COORD_ARRAY);

    qgl().ColorPointer(4, GL_UNSIGNED_BYTE, 0, r.tess.svars.colors.as_ptr() as *const c_void);
    qgl().TexCoordPointer(2, GL_FLOAT, 16, r.tess.texCoords[0][0].as_ptr() as *const c_void);
    qgl().VertexPointer(3, GL_FLOAT, 16, (*input).xyz.as_ptr() as *const c_void);

    if qgl().compiled_vertex_arrays() {
        qgl().LockArraysEXT(0, (*input).numVertexes);
        GLimp_LogComment(cs!("glLockArraysEXT\n") as *mut c_char);
    }

    //
    // call special shade routine
    //
    let bundle = addr_of_mut!((**r.tess.xstages).bundle[0]);
    R_BindAnimatedImage(r, bundle);
    GL_State((**r.tess.xstages).stateBits as c_ulong);
    R_DrawElements(r, (*input).numIndexes, (*input).indexes.as_ptr());

    //
    // now do any dynamic lighting needed
    //
    if r.tess.dlightBits != 0 && (*r.tess.shader).sort <= SS_OPAQUE as f32 {
        ProjectDlightTexture(r);
    }

    //
    // now do fog
    //
    if r.tess.fogNum != 0 && (*r.tess.shader).fogPass != 0 {
        RB_FogPass(r);
    }

    //
    // unlock arrays
    //
    if qgl().compiled_vertex_arrays() {
        qgl().UnlockArraysEXT();
        GLimp_LogComment(cs!("glUnlockArraysEXT\n") as *mut c_char);
    }
    let _ = shader;
}

//define	REPLACE_MODE

pub unsafe fn RB_StageIteratorLightmappedMultitexture(r: &mut Renderer) {
    let input: *mut shaderCommands_t = addr_of_mut!(r.tess);

    //
    // log this call
    //
    if r_logFile.get().integer() != 0 {
        // don't just call LogComment, or we will get
        // a call to va() every frame!
        GLimp_LogComment(va!(
            cs!("--- RB_StageIteratorLightmappedMultitexture( %s ) ---\n") as *mut c_char,
            (*r.tess.shader).name.as_ptr(),
        ));
    }

    //
    // set face culling appropriately
    //
    GL_Cull(r, (*(*input).shader).cullType as c_int);

    //
    // set color, pointers, and lock
    //
    GL_State(GLS_DEFAULT as c_ulong);
    qgl().VertexPointer(3, GL_FLOAT, 16, (*input).xyz.as_ptr() as *const c_void);

    qgl().EnableClientState(GL_COLOR_ARRAY);
    qgl().ColorPointer(4, GL_UNSIGNED_BYTE, 0, r.tess.constantColor255.as_ptr() as *const c_void);

    //
    // select base stage
    //
    GL_SelectTexture(0);

    qgl().EnableClientState(GL_TEXTURE_COORD_ARRAY);
    let bundle = addr_of_mut!((**r.tess.xstages).bundle[0]);
    R_BindAnimatedImage(r, bundle);
    qgl().TexCoordPointer(2, GL_FLOAT, 16, r.tess.texCoords[0][0].as_ptr() as *const c_void);

    //
    // configure second stage
    //
    GL_SelectTexture(1);
    qgl().Enable(GL_TEXTURE_2D);
    if r_lightmap.get().integer() != 0 {
        GL_TexEnv(GL_REPLACE as c_int);
    } else {
        GL_TexEnv(GL_MODULATE as c_int);
    }
    let bundle = addr_of_mut!((**r.tess.xstages).bundle[1]);
    R_BindAnimatedImage(r, bundle);
    qgl().EnableClientState(GL_TEXTURE_COORD_ARRAY);
    qgl().TexCoordPointer(2, GL_FLOAT, 16, r.tess.texCoords[0][1].as_ptr() as *const c_void);

    //
    // lock arrays
    //
    if qgl().compiled_vertex_arrays() {
        qgl().LockArraysEXT(0, (*input).numVertexes);
        GLimp_LogComment(cs!("glLockArraysEXT\n") as *mut c_char);
    }

    R_DrawElements(r, (*input).numIndexes, (*input).indexes.as_ptr());

    //
    // disable texturing on TEXTURE1, then select TEXTURE0
    //
    qgl().Disable(GL_TEXTURE_2D);
    qgl().DisableClientState(GL_TEXTURE_COORD_ARRAY);

    GL_SelectTexture(0);

    //
    // now do any dynamic lighting needed
    //
    if r.tess.dlightBits != 0 && (*r.tess.shader).sort <= SS_OPAQUE as f32 {
        ProjectDlightTexture(r);
    }

    //
    // now do fog
    //
    if r.tess.fogNum != 0 && (*r.tess.shader).fogPass != 0 {
        RB_FogPass(r);
    }

    //
    // unlock arrays
    //
    if qgl().compiled_vertex_arrays() {
        qgl().UnlockArraysEXT();
        GLimp_LogComment(cs!("glUnlockArraysEXT\n") as *mut c_char);
    }
}

/*
** RB_EndSurface
*/
pub(crate) unsafe fn RB_EndSurface(r: &mut Renderer) {
    let input: *mut shaderCommands_t = addr_of_mut!(r.tess);

    if (*input).numIndexes == 0 {
        return;
    }

    if (*input).indexes[SHADER_MAX_INDEXES as usize - 1] != 0 {
        ri_error!(ERR_DROP, "RB_EndSurface() - SHADER_MAX_INDEXES hit");
    }
    if (*input).xyz[SHADER_MAX_VERTEXES as usize - 1][0] != 0.0 {
        ri_error!(ERR_DROP, "RB_EndSurface() - SHADER_MAX_VERTEXES hit");
    }

    if r.tess.shader == r.tr.shadowShader {
        RB_ShadowTessEnd(r);
        return;
    }

    // for debugging of sort order issues, stop rendering after a given sort value
    if r_debugSort.get().integer() != 0 && (r_debugSort.get().integer() as f32) < (*r.tess.shader).sort {
        return;
    }

    //
    // update performance counters
    //
    r.backEnd.pc.c_shaders = r.backEnd.pc.c_shaders.wrapping_add(1);
    r.backEnd.pc.c_vertexes = r.backEnd.pc.c_vertexes.wrapping_add(r.tess.numVertexes);
    r.backEnd.pc.c_indexes = r.backEnd.pc.c_indexes.wrapping_add(r.tess.numIndexes);
    r.backEnd.pc.c_totalIndexes = r.backEnd.pc.c_totalIndexes.wrapping_add(r.tess.numIndexes.wrapping_mul(r.tess.numPasses));

    //
    // call off to shader specific tess end function
    //
    (r.tess.currentStageIteratorFunc.unwrap())(r);

    //
    // draw debugging stuff
    //
    if r_showtris.get().integer() != 0 {
        DrawTris(r, input);
    }
    if r_shownormals.get().integer() != 0 {
        DrawNormals(r, input);
    }
    // clear shader so we can tell we don't have any unclosed surfaces
    r.tess.numIndexes = 0;

    GLimp_LogComment(cs!("----------\n") as *mut c_char);
}

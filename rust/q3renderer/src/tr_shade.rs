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
use crate::draw::{color_ub, draw_elements, draw_prim, set_color, texture_2d, vertex, Prim, Vertex};
use crate::shared::*;
use crate::tr_backend::{GL_Bind, GL_Cull, GL_SelectTexture, GL_State, GL_TexEnv, RB_UploadCinematic};
use crate::tr_init::{
    r_debugSort, r_lightmap, r_offsetFactor, r_offsetUnits, r_shownormals, r_showtris, r_uiFullScreen, r_vertexLight,
};

use crate::tr_shade_calc::{
    RB_CalcAlphaFromEntity, RB_CalcAlphaFromOneMinusEntity, RB_CalcColorFromEntity, RB_CalcColorFromOneMinusEntity,
    RB_CalcDiffuseColor, RB_CalcEnvironmentTexCoords, RB_CalcFogTexCoords, RB_CalcModulateAlphasByFog,
    RB_CalcModulateColorsByFog, RB_CalcModulateRGBAsByFog, RB_CalcRotateTexCoords, RB_CalcScaleTexCoords,
    RB_CalcScrollTexCoords, RB_CalcSpecularAlpha, RB_CalcStretchTexCoords, RB_CalcTransformTexCoords,
    RB_CalcTurbulentTexCoords, RB_CalcWaveAlpha, RB_CalcWaveColor, RB_DeformTessGeometry,
};
use crate::tr_shadows::RB_ShadowTessEnd;
use q3shared::q_math::Q_fabs;

/*

  THIS ENTIRE FILE IS BACK END

  This file deals with applying shaders to surface data in the tess struct.
*/

/// R_DrawElements: one glDrawElements of tess's first `numIndexes`
/// indexes, whose vertex i has `color(i)` and unit 0's and 1's
/// coordinates `tc(i)`
fn R_DrawElements(
    r: &Renderer,
    numIndexes: c_int,
    color: impl Fn(usize) -> [f32; 4],
    tc: impl Fn(usize) -> ([f32; 2], [f32; 2]),
) {
    let tess = &r.tess;
    let indexes = &tess.indexes[..numIndexes as usize];
    draw_elements(&r.glState.gl, tess.numVertexes as usize, indexes, |i| {
        let p = &tess.xyz[i];
        let (tc0, tc1) = tc(i);
        Vertex { pos: [p[0], p[1], p[2]], color: color(i), tc0, tc1 }
    });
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
fn R_BindAnimatedImage(r: &mut Renderer, bundle: &textureBundle_t) {
    if bundle.isVideoMap != 0 {
        if !r.stream.replaying {
            let _ = ri!(CIN_RunCinematic(bundle.videoMapHandle));
        }
        RB_UploadCinematic(r, bundle.videoMapHandle);
        return;
    }

    if bundle.numImageAnimations <= 1 {
        GL_Bind(r, bundle.image[0]);
        return;
    }

    // it is necessary to do this messy calc to make sure animations line up
    // exactly with waveforms of the same frequency
    let mut index = myftol(r.tess.shaderTime * bundle.imageAnimationSpeed * FUNCTABLE_SIZE as f32);
    index >>= FUNCTABLE_SIZE2;

    if index < 0 {
        index = 0; // may happen with shader time offsets
    }
    index %= bundle.numImageAnimations;

    GL_Bind(r, bundle.image[index as usize]);
}

/*
================
DrawTris

Draws triangle outlines for debugging
================
*/
fn DrawTris(r: &mut Renderer) {
    GL_Bind(r, Some(r.tr.whiteImage));
    set_color(&mut r.glState.gl, 1.0, 1.0, 1.0, 1.0);

    GL_State(r, (GLS_POLYMODE_LINE | GLS_DEPTHMASK_TRUE) as c_ulong);
    r.glState.gl.depth_range = (0.0, 0.0);

    // no colour or texture coordinate arrays: the current ones
    let (color, texCoord) = (r.glState.gl.color, r.glState.gl.texCoord);
    R_DrawElements(r, r.tess.numIndexes, |_| color, |_| (texCoord, [0.0; 2]));

    r.glState.gl.depth_range = (0.0, 1.0);
}

/*
================
DrawNormals

Draws vertex normals for debugging
================
*/
fn DrawNormals(r: &mut Renderer) {
    let mut temp: vec3_t = [0.0; 3];

    GL_Bind(r, Some(r.tr.whiteImage));
    set_color(&mut r.glState.gl, 1.0, 1.0, 1.0, 1.0);
    r.glState.gl.depth_range = (0.0, 0.0); // never occluded
    GL_State(r, (GLS_POLYMODE_LINE | GLS_DEPTHMASK_TRUE) as c_ulong);

    let mut lines = Vec::with_capacity(2 * r.tess.numVertexes as usize);
    for i in 0..r.tess.numVertexes as usize {
        let p = &r.tess.xyz[i];
        lines.push(vertex(&r.glState.gl, [p[0], p[1], p[2]]));
        VectorMA(&first3(&r.tess.xyz[i]), 2.0, &first3(&r.tess.normal[i]), &mut temp);
        lines.push(vertex(&r.glState.gl, temp));
    }
    draw_prim(&r.glState.gl, Prim::Lines, &lines);

    r.glState.gl.depth_range = (0.0, 1.0);
}

/*
==============
RB_BeginSurface

We must set some things up before beginning any tesselation,
because a surface may be forced to perform a RB_End due
to overflow.
==============
*/
pub(crate) fn RB_BeginSurface(r: &mut Renderer, shader: ShaderId, fogNum: c_int) {
    let state = r.tr.shaders[shader].remappedShader.unwrap_or(shader);
    let st = &r.tr.shaders[state];

    r.tess.numIndexes = 0;
    r.tess.numVertexes = 0;
    r.tess.shader = state;
    r.tess.fogNum = fogNum;
    r.tess.dlightBits = 0; // will be OR'd in by surface functions
    r.tess.numPasses = st.numUnfoggedPasses;
    r.tess.currentStageIteratorFunc = st.optimalStageIteratorFunc;

    r.tess.shaderTime = r.backEnd.refdef.floatTime - st.timeOffset;
    if st.clampTime != 0.0 && r.tess.shaderTime >= st.clampTime {
        r.tess.shaderTime = st.clampTime;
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
fn DrawMultitextured(r: &mut Renderer, pStage: &shaderStage_t) {
    GL_State(r, pStage.stateBits as c_ulong);

    // this is an ugly hack to work around a GeForce driver
    // bug with multitexture and clip planes
    if r.backEnd.viewParms.isPortal != 0 {
        r.glState.gl.polygon_line = false;
    }

    //
    // base
    //
    GL_SelectTexture(r, 0);
    R_BindAnimatedImage(r, &pStage.bundle[0]);

    //
    // lightmap/secondary pass
    //
    GL_SelectTexture(r, 1);
    texture_2d(&mut r.glState, true);

    if r_lightmap.get().integer() != 0 {
        GL_TexEnv(r, GL_REPLACE as c_int);
    } else {
        GL_TexEnv(r, r.tr.shaders[r.tess.shader].multitextureEnv);
    }

    R_BindAnimatedImage(r, &pStage.bundle[1]);

    let sv = &r.tess.svars;
    R_DrawElements(r, r.tess.numIndexes, |i| color_ub(sv.colors[i]), |i| (sv.texcoords[0][i], sv.texcoords[1][i]));

    //
    // disable texturing on TEXTURE1, then select TEXTURE0
    //
    texture_2d(&mut r.glState, false);

    GL_SelectTexture(r, 0);
}

/*
===================
ProjectDlightTexture

Perform dynamic lighting with another rendering pass
===================
*/
fn ProjectDlightTexture(r: &mut Renderer) {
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

        let dl: dlight_t = r.backEndData.dlights[r.backEnd.refdef.dlight(l)];
        VectorCopy(&dl.transformed, &mut origin);
        radius = dl.radius;
        scale = 1.0f32 / radius;

        floatColor[0] = dl.color[0] * 255.0f32;
        floatColor[1] = dl.color[1] * 255.0f32;
        floatColor[2] = dl.color[2] * 255.0f32;
        for i in 0..r.tess.numVertexes as usize {
            let mut dist: vec3_t = [0.0; 3];
            let mut clip: c_int;
            let texCoords = &mut texCoordsArray[i];
            let colors = &mut colorArray[i];

            r.backEnd.pc.c_dlightVertexes = r.backEnd.pc.c_dlightVertexes.wrapping_add(1);

            VectorSubtract(&origin, &first3(&r.tess.xyz[i]), &mut dist);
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

        GL_Bind(r, r.tr.dlightImage);
        // include GLS_DEPTHFUNC_EQUAL so alpha tested surfaces don't add light
        // where they aren't rendered
        if dl.additive != 0 {
            GL_State(r, (GLS_SRCBLEND_ONE | GLS_DSTBLEND_ONE | GLS_DEPTHFUNC_EQUAL) as c_ulong);
        } else {
            GL_State(r, (GLS_SRCBLEND_DST_COLOR | GLS_DSTBLEND_ONE | GLS_DEPTHFUNC_EQUAL) as c_ulong);
        }
        let xyz = &r.tess.xyz;
        draw_elements(&r.glState.gl, r.tess.numVertexes as usize, &hitIndexes[..numIndexes as usize], |i| {
            let p = &xyz[i];
            Vertex { pos: [p[0], p[1], p[2]], color: color_ub(colorArray[i]), tc0: texCoordsArray[i], tc1: [0.0; 2] }
        });
        r.backEnd.pc.c_totalIndexes = r.backEnd.pc.c_totalIndexes.wrapping_add(numIndexes);
        r.backEnd.pc.c_dlightIndexes = r.backEnd.pc.c_dlightIndexes.wrapping_add(numIndexes);
    }
}

/// the world's fog `fogNum` (tess.fogNum)
fn tess_fog(r: &Renderer) -> fog_t {
    r.tr.world.as_ref().expect("fog without a world").fogs[r.tess.fogNum as usize]
}

/*
===================
RB_FogPass

Blends a fog texture on top of everything else
===================
*/
fn RB_FogPass(r: &mut Renderer) {
    let fog = tess_fog(r);

    for i in 0..r.tess.numVertexes as usize {
        r.tess.svars.colors[i] = fog.colorInt.to_ne_bytes();
    }

    RB_CalcFogTexCoords(r, 0);

    GL_Bind(r, Some(r.tr.fogImage));

    if r.tr.shaders[r.tess.shader].fogPass == FP_EQUAL {
        GL_State(r, (GLS_SRCBLEND_SRC_ALPHA | GLS_DSTBLEND_ONE_MINUS_SRC_ALPHA | GLS_DEPTHFUNC_EQUAL) as c_ulong);
    } else {
        GL_State(r, (GLS_SRCBLEND_SRC_ALPHA | GLS_DSTBLEND_ONE_MINUS_SRC_ALPHA) as c_ulong);
    }

    R_DrawStage(r);
}

/// R_DrawElements of all of tess with the stage's colours and unit 0's
/// coordinates, svars.colors and svars.texcoords[0]
fn R_DrawStage(r: &Renderer) {
    let sv = &r.tess.svars;
    R_DrawElements(r, r.tess.numIndexes, |i| color_ub(sv.colors[i]), |i| (sv.texcoords[0][i], [0.0; 2]));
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
fn ComputeColors(r: &mut Renderer, pStage: &shaderStage_t) {
    let n = r.tess.numVertexes as usize;

    //
    // rgbGen
    //
    match pStage.rgbGen {
        CGEN_IDENTITY => {
            r.tess.svars.colors[..n].fill([0xff; 4]);
        }
        CGEN_LIGHTING_DIFFUSE => {
            RB_CalcDiffuseColor(r);
        }
        CGEN_EXACT_VERTEX => {
            r.tess.svars.colors[..n].copy_from_slice(&r.tess.vertexColors[..n]);
        }
        CGEN_CONST => {
            for i in 0..n {
                r.tess.svars.colors[i] = pStage.constantColor;
            }
        }
        CGEN_VERTEX => {
            if r.tr.identityLight == 1.0 {
                r.tess.svars.colors[..n].copy_from_slice(&r.tess.vertexColors[..n]);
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
            let fog = tess_fog(r);

            for i in 0..n {
                r.tess.svars.colors[i] = fog.colorInt.to_ne_bytes();
            }
        }
        CGEN_WAVEFORM => {
            RB_CalcWaveColor(r, &pStage.rgbWave);
        }
        CGEN_ENTITY => {
            RB_CalcColorFromEntity(r);
        }
        CGEN_ONE_MINUS_ENTITY => {
            RB_CalcColorFromOneMinusEntity(r);
        }
        _ => {
            // default: and CGEN_IDENTITY_LIGHTING
            r.tess.svars.colors[..n].fill([r.tr.identityLightByte as byte; 4]);
        }
    }

    //
    // alphaGen
    //
    match pStage.alphaGen {
        AGEN_SKIP => {}
        AGEN_IDENTITY => {
            if pStage.rgbGen != CGEN_IDENTITY {
                if (pStage.rgbGen == CGEN_VERTEX && r.tr.identityLight != 1.0) || pStage.rgbGen != CGEN_VERTEX {
                    for i in 0..n {
                        r.tess.svars.colors[i][3] = 0xff;
                    }
                }
            }
        }
        AGEN_CONST => {
            if pStage.rgbGen != CGEN_CONST {
                for i in 0..n {
                    r.tess.svars.colors[i][3] = pStage.constantColor[3];
                }
            }
        }
        AGEN_WAVEFORM => {
            RB_CalcWaveAlpha(r, &pStage.alphaWave);
        }
        AGEN_LIGHTING_SPECULAR => {
            RB_CalcSpecularAlpha(r);
        }
        AGEN_ENTITY => {
            RB_CalcAlphaFromEntity(r);
        }
        AGEN_ONE_MINUS_ENTITY => {
            RB_CalcAlphaFromOneMinusEntity(r);
        }
        AGEN_VERTEX => {
            if pStage.rgbGen != CGEN_VERTEX {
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
            let portalRange = r.tr.shaders[r.tess.shader].portalRange;

            for i in 0..n {
                let mut len: f32;
                let mut v: vec3_t = [0.0; 3];

                VectorSubtract(&first3(&r.tess.xyz[i]), &r.backEnd.viewParms.or.origin, &mut v);
                len = VectorLength(&v);

                len /= portalRange;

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
        match pStage.adjustColorsForFog {
            ACFF_MODULATE_RGB => RB_CalcModulateColorsByFog(r),
            ACFF_MODULATE_ALPHA => RB_CalcModulateAlphasByFog(r),
            ACFF_MODULATE_RGBA => RB_CalcModulateRGBAsByFog(r),
            _ => {} // ACFF_NONE
        }
    }
}

/*
===============
ComputeTexCoords
===============
*/
fn ComputeTexCoords(r: &mut Renderer, pStage: &shaderStage_t) {
    for b in 0..NUM_TEXTURE_BUNDLES as usize {
        let bundle = &pStage.bundle[b];
        let n = r.tess.numVertexes as usize;

        //
        // generate the texture coordinates
        //
        match bundle.tcGen {
            TCGEN_IDENTITY => {
                r.tess.svars.texcoords[b][..n].fill([0.0; 2]);
            }
            TCGEN_TEXTURE => {
                for i in 0..n {
                    r.tess.svars.texcoords[b][i][0] = r.tess.texCoords[i][0][0];
                    r.tess.svars.texcoords[b][i][1] = r.tess.texCoords[i][0][1];
                }
            }
            TCGEN_LIGHTMAP => {
                for i in 0..n {
                    r.tess.svars.texcoords[b][i][0] = r.tess.texCoords[i][1][0];
                    r.tess.svars.texcoords[b][i][1] = r.tess.texCoords[i][1][1];
                }
            }
            TCGEN_VECTOR => {
                for i in 0..n {
                    r.tess.svars.texcoords[b][i][0] = DotProduct(&first3(&r.tess.xyz[i]), &bundle.tcGenVectors[0]);
                    r.tess.svars.texcoords[b][i][1] = DotProduct(&first3(&r.tess.xyz[i]), &bundle.tcGenVectors[1]);
                }
            }
            TCGEN_FOG => {
                RB_CalcFogTexCoords(r, b);
            }
            TCGEN_ENVIRONMENT_MAPPED => {
                RB_CalcEnvironmentTexCoords(r, b);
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
        while tm < bundle.numTexMods {
            let texMod = &bundle.texMods[tm as usize];
            match texMod.type_ {
                TMOD_NONE => {
                    tm = TR_MAX_TEXMODS; // break out of for loop
                }
                TMOD_TURBULENT => {
                    RB_CalcTurbulentTexCoords(r, &texMod.wave, b);
                }
                TMOD_ENTITY_TRANSLATE => {
                    let st = r.ent(r.backEnd.currentEntity).e.shaderTexCoord;
                    RB_CalcScrollTexCoords(r, &st, b);
                }
                TMOD_SCROLL => {
                    RB_CalcScrollTexCoords(r, &texMod.scroll, b);
                }
                TMOD_SCALE => {
                    RB_CalcScaleTexCoords(r, &texMod.scale, b);
                }
                TMOD_STRETCH => {
                    RB_CalcStretchTexCoords(r, &texMod.wave, b);
                }
                TMOD_TRANSFORM => {
                    RB_CalcTransformTexCoords(r, texMod, b);
                }
                TMOD_ROTATE => {
                    RB_CalcRotateTexCoords(r, texMod.rotateSpeed, b);
                }
                _ => {
                    ri_error!(
                        ERR_DROP,
                        "ERROR: unknown texmod '%d' in shader '%s'\n",
                        texMod.type_,
                        r.tr.shaders[r.tess.shader].name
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
fn RB_IterateStagesGeneric(r: &mut Renderer) {
    let stages = r.tr.shaders[r.tess.shader].stages.clone();
    for stage in 0..MAX_SHADER_STAGES as usize {
        let Some(pStage) = stages.get(stage) else {
            break;
        };

        ComputeColors(r, pStage);
        ComputeTexCoords(r, pStage);

        //
        // do multitexture
        //
        if pStage.bundle[1].image[0].is_some() {
            DrawMultitextured(r, pStage);
        } else {
            //
            // set state
            //
            if pStage.bundle[0].vertexLightmap != 0
                && r_vertexLight.get().integer() != 0
                && r_uiFullScreen.get().integer() == 0
                && r_lightmap.get().integer() != 0
            {
                GL_Bind(r, Some(r.tr.whiteImage));
            } else {
                R_BindAnimatedImage(r, &pStage.bundle[0]);
            }

            GL_State(r, pStage.stateBits as c_ulong);

            //
            // draw
            //
            R_DrawStage(r);
        }
        // allow skipping out to show just lightmaps during development
        if r_lightmap.get().integer() != 0
            && (pStage.bundle[0].isLightmap != 0 || pStage.bundle[1].isLightmap != 0 || pStage.bundle[0].vertexLightmap != 0)
        {
            break;
        }
    }
}

/*
** RB_StageIteratorGeneric
*/
pub fn RB_StageIteratorGeneric(r: &mut Renderer) {
    RB_DeformTessGeometry(r);

    //
    // set face culling appropriately
    //
    let (cullType, polygonOffset) = {
        let s = &r.tr.shaders[r.tess.shader];
        (s.cullType, s.polygonOffset)
    };
    GL_Cull(r, cullType as c_int);

    // set polygon offset if necessary
    if polygonOffset != 0 {
        r.glState.gl.offset_fill = true;
        r.glState.gl.offset = (r_offsetFactor.get().value(), r_offsetUnits.get().value());
    }

    //
    // call shader function
    //
    RB_IterateStagesGeneric(r);

    //
    // now do any dynamic lighting needed
    //
    let (sort, surfaceFlags, fogPass) = {
        let s = &r.tr.shaders[r.tess.shader];
        (s.sort, s.surfaceFlags, s.fogPass)
    };
    if r.tess.dlightBits != 0 && sort <= SS_OPAQUE as f32 && (surfaceFlags & (SURF_NODLIGHT | SURF_SKY)) == 0 {
        ProjectDlightTexture(r);
    }

    //
    // now do fog
    //
    if r.tess.fogNum != 0 && fogPass != 0 {
        RB_FogPass(r);
    }

    //
    // reset polygon offset
    //
    if polygonOffset != 0 {
        r.glState.gl.offset_fill = false;
    }
}

/*
** RB_StageIteratorVertexLitTexture
*/
pub fn RB_StageIteratorVertexLitTexture(r: &mut Renderer) {
    //
    // compute colors
    //
    RB_CalcDiffuseColor(r);

    //
    // set face culling appropriately
    //
    let stages = r.tr.shaders[r.tess.shader].stages.clone();
    GL_Cull(r, r.tr.shaders[r.tess.shader].cullType as c_int);

    //
    // call special shade routine
    //
    R_BindAnimatedImage(r, &stages[0].bundle[0]);
    GL_State(r, stages[0].stateBits as c_ulong);
    // the stage's colours, the surface's texture coordinates
    let tess = &r.tess;
    R_DrawElements(r, tess.numIndexes, |i| color_ub(tess.svars.colors[i]), |i| (tess.texCoords[i][0], [0.0; 2]));

    //
    // now do any dynamic lighting needed
    //
    if r.tess.dlightBits != 0 && r.tr.shaders[r.tess.shader].sort <= SS_OPAQUE as f32 {
        ProjectDlightTexture(r);
    }

    //
    // now do fog
    //
    if r.tess.fogNum != 0 && r.tr.shaders[r.tess.shader].fogPass != 0 {
        RB_FogPass(r);
    }
}

//define	REPLACE_MODE

pub fn RB_StageIteratorLightmappedMultitexture(r: &mut Renderer) {
    //
    // set face culling appropriately
    //
    let stages = r.tr.shaders[r.tess.shader].stages.clone();
    GL_Cull(r, r.tr.shaders[r.tess.shader].cullType as c_int);

    //
    // set color and pointers
    //
    GL_State(r, GLS_DEFAULT as c_ulong);

    //
    // select base stage
    //
    GL_SelectTexture(r, 0);

    R_BindAnimatedImage(r, &stages[0].bundle[0]);

    //
    // configure second stage
    //
    GL_SelectTexture(r, 1);
    texture_2d(&mut r.glState, true);
    if r_lightmap.get().integer() != 0 {
        GL_TexEnv(r, GL_REPLACE as c_int);
    } else {
        GL_TexEnv(r, GL_MODULATE as c_int);
    }
    R_BindAnimatedImage(r, &stages[0].bundle[1]);

    // constantColor255, and the surface's texture and lightmap coordinates
    let tess = &r.tess;
    R_DrawElements(
        r,
        tess.numIndexes,
        |i| color_ub(tess.constantColor255[i]),
        |i| (tess.texCoords[i][0], tess.texCoords[i][1]),
    );

    //
    // disable texturing on TEXTURE1, then select TEXTURE0
    //
    texture_2d(&mut r.glState, false);

    GL_SelectTexture(r, 0);

    //
    // now do any dynamic lighting needed
    //
    if r.tess.dlightBits != 0 && r.tr.shaders[r.tess.shader].sort <= SS_OPAQUE as f32 {
        ProjectDlightTexture(r);
    }

    //
    // now do fog
    //
    if r.tess.fogNum != 0 && r.tr.shaders[r.tess.shader].fogPass != 0 {
        RB_FogPass(r);
    }
}

/*
** RB_EndSurface
*/
pub(crate) fn RB_EndSurface(r: &mut Renderer) {
    if r.tess.numIndexes == 0 {
        return;
    }

    if r.tess.indexes[SHADER_MAX_INDEXES as usize - 1] != 0 {
        ri_error!(ERR_DROP, "RB_EndSurface() - SHADER_MAX_INDEXES hit");
    }
    if r.tess.xyz[SHADER_MAX_VERTEXES as usize - 1][0] != 0.0 {
        ri_error!(ERR_DROP, "RB_EndSurface() - SHADER_MAX_VERTEXES hit");
    }

    if r.tess.shader == r.tr.shadowShader {
        RB_ShadowTessEnd(r);
        return;
    }

    // for debugging of sort order issues, stop rendering after a given sort value
    if r_debugSort.get().integer() != 0 && (r_debugSort.get().integer() as f32) < r.tr.shaders[r.tess.shader].sort {
        return;
    }

    //
    // update performance counters
    //
    r.backEnd.pc.c_shaders = r.backEnd.pc.c_shaders.wrapping_add(1);
    r.backEnd.pc.c_vertexes = r.backEnd.pc.c_vertexes.wrapping_add(r.tess.numVertexes);
    r.backEnd.pc.c_indexes = r.backEnd.pc.c_indexes.wrapping_add(r.tess.numIndexes);
    r.backEnd.pc.c_totalIndexes =
        r.backEnd.pc.c_totalIndexes.wrapping_add(r.tess.numIndexes.wrapping_mul(r.tess.numPasses));

    //
    // call off to shader specific tess end function
    //
    (r.tess.currentStageIteratorFunc.unwrap())(r);

    //
    // draw debugging stuff
    //
    if r_showtris.get().integer() != 0 {
        DrawTris(r);
    }
    if r_shownormals.get().integer() != 0 {
        DrawNormals(r);
    }
    // clear shader so we can tell we don't have any unclosed surfaces
    r.tess.numIndexes = 0;
}

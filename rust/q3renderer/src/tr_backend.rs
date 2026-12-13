//! tr_backend.c: the back end: GL state caching (GL_Bind, GL_State,
//! GL_Cull, GL_TexEnv, GL_SelectTexture), drawing the sorted surface list
//! of a view, 2D (stretch pics, cinematics, RB_ShowImages), buffer swaps,
//! and the loop that executes the render command queue.
//!
//! Found in the C:
//! - GL_Bind with a NULL image warns and binds tr.defaultImage's texture,
//!   but then writes `image->frameUsed` through the NULL pointer when the
//!   bound texture changes. The port skips that write.
//! - RE_StretchRaw's power-of-two loops shift `1 << i` past 31 for cols or
//!   rows above 2^30 (undefined; on x86 the shift wraps and the loop never
//!   ends). The port stops at i = 31, where 1 << 31 (INT_MIN) is not the
//!   size, so it gives the C's "size not a power of 2" error.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
use crate::draw::{
    clear, clip_plane, draw_prim, mul, ortho, read_pixels, set_color, set_texcoord, vertex, Gl, Prim, IDENTITY,
};
use crate::shared::*;
use crate::tr_cmds::R_SyncRenderThread;
use crate::tr_image::{bind_texture, bound_texture, tex_image, tex_wrap};
use crate::tr_init::{
    r_clear, r_fastsky, r_finish, r_measureOverdraw, r_nobind, r_shadows, r_showImages, r_speeds,
    RB_TakeScreenshotCmd,
};
use crate::tr_light::R_TransformDlights;
use crate::tr_main::{R_DecomposeSort, R_RotateForEntity};
use crate::tr_shade::{RB_BeginSurface, RB_EndSurface};
use crate::tr_shadows::RB_ShadowFinish;
use crate::tr_surface::rb_surface;

static s_flipMatrix: [f32; 16] = [
    // convert from our coordinate system (looking down X)
    // to OpenGL's coordinate system (looking down -Z)
    0.0, 0.0, -1.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

/*
** GL_Bind
*/
pub(crate) fn GL_Bind(r: &mut Renderer, image: Option<ImageId>) {
    let mut texnum: c_int;

    match image {
        None => {
            ri_printf!(PRINT_WARNING, "GL_Bind: NULL image\n");
            texnum = r.tr.images[r.tr.defaultImage].texnum as c_int;
        }
        Some(i) => texnum = r.tr.images[i].texnum as c_int,
    }

    if r_nobind.get().integer() != 0 {
        if let Some(d) = r.tr.dlightImage {
            // performance evaluation option
            texnum = r.tr.images[d].texnum as c_int;
        }
    }

    let tmu = r.glState.currenttmu as usize;
    if r.glState.currenttextures[tmu] != texnum {
        // a NULL image is written through in the C (see the module doc)
        if let Some(i) = image {
            r.tr.images[i].frameUsed = r.tr.frameCount;
        }
        r.glState.currenttextures[tmu] = texnum;
        bind_texture(r, texnum as GLuint);
    }
}

/*
** GL_SelectTexture
*/
pub(crate) fn GL_SelectTexture(r: &mut Renderer, unit: c_int) {
    if r.glState.currenttmu == unit {
        return;
    }

    if unit != 0 && unit != 1 {
        ri_error!(ERR_DROP, "GL_SelectTexture: unit = %i", unit);
    }

    r.glState.currenttmu = unit;
}

/*
** GL_Cull
*/
pub(crate) fn GL_Cull(r: &mut Renderer, cullType: c_int) {
    if r.glState.faceCulling == cullType {
        return;
    }

    r.glState.faceCulling = cullType;

    let g = &mut r.glState.gl;
    if cullType == CT_TWO_SIDED as c_int {
        g.cull = false;
    } else {
        g.cull = true;
        // mirrors have the culling order reversed
        let back = (cullType == CT_BACK_SIDED as c_int) != (r.backEnd.viewParms.isMirror != 0);
        g.cull_face = if back { Face::Back } else { Face::Front };
    }
}

/*
** GL_TexEnv
*/
pub(crate) fn GL_TexEnv(r: &mut Renderer, env: c_int) {
    let tmu = r.glState.currenttmu as usize;
    if env == r.glState.texEnv[tmu] {
        return;
    }

    r.glState.texEnv[tmu] = env;

    r.glState.gl.units[tmu].env = match env as GLenum {
        GL_MODULATE => TexEnv::Modulate,
        GL_REPLACE => TexEnv::Replace,
        GL_DECAL => TexEnv::Decal,
        GL_ADD => TexEnv::Add,
        _ => {
            ri_error!(ERR_DROP, "GL_TexEnv: invalid env '%d' passed\n", env);
        }
    };
}

/*
** GL_State
**
** This routine is responsible for setting the most commonly changed state
** in Q3.
*/
pub(crate) fn GL_State(r: &mut Renderer, stateBits: c_ulong) {
    let diff: c_ulong = stateBits ^ r.glState.glStateBits;

    if diff == 0 {
        return;
    }

    //
    // check depthFunc bits
    //
    if diff & GLS_DEPTHFUNC_EQUAL as c_ulong != 0 {
        r.glState.gl.depth_func =
            if stateBits & GLS_DEPTHFUNC_EQUAL as c_ulong != 0 { CompareFunction::Equal } else { CompareFunction::LessEqual };
    }

    //
    // check blend bits
    //
    if diff & (GLS_SRCBLEND_BITS | GLS_DSTBLEND_BITS) as c_ulong != 0 {
        let srcFactor: BlendFactor;
        let dstFactor: BlendFactor;

        if stateBits & (GLS_SRCBLEND_BITS | GLS_DSTBLEND_BITS) as c_ulong != 0 {
            match (stateBits & GLS_SRCBLEND_BITS as c_ulong) as u32 {
                GLS_SRCBLEND_ZERO => srcFactor = BlendFactor::Zero,
                GLS_SRCBLEND_ONE => srcFactor = BlendFactor::One,
                GLS_SRCBLEND_DST_COLOR => srcFactor = BlendFactor::Dst,
                GLS_SRCBLEND_ONE_MINUS_DST_COLOR => srcFactor = BlendFactor::OneMinusDst,
                GLS_SRCBLEND_SRC_ALPHA => srcFactor = BlendFactor::SrcAlpha,
                GLS_SRCBLEND_ONE_MINUS_SRC_ALPHA => srcFactor = BlendFactor::OneMinusSrcAlpha,
                // The GL visual Quake asks for has no alpha bits, so the
                // destination's alpha reads as 1; the frame q3vk draws into
                // has alpha, so the factors that read it get their constants.
                GLS_SRCBLEND_DST_ALPHA => srcFactor = BlendFactor::One,
                GLS_SRCBLEND_ONE_MINUS_DST_ALPHA => srcFactor = BlendFactor::Zero,
                // min(As, 1 - Ad) with Ad = 1
                GLS_SRCBLEND_ALPHA_SATURATE => srcFactor = BlendFactor::Zero,
                _ => {
                    ri_error!(ERR_DROP, "GL_State: invalid src blend state bits\n");
                }
            }

            match (stateBits & GLS_DSTBLEND_BITS as c_ulong) as u32 {
                GLS_DSTBLEND_ZERO => dstFactor = BlendFactor::Zero,
                GLS_DSTBLEND_ONE => dstFactor = BlendFactor::One,
                GLS_DSTBLEND_SRC_COLOR => dstFactor = BlendFactor::Src,
                GLS_DSTBLEND_ONE_MINUS_SRC_COLOR => dstFactor = BlendFactor::OneMinusSrc,
                GLS_DSTBLEND_SRC_ALPHA => dstFactor = BlendFactor::SrcAlpha,
                GLS_DSTBLEND_ONE_MINUS_SRC_ALPHA => dstFactor = BlendFactor::OneMinusSrcAlpha,
                GLS_DSTBLEND_DST_ALPHA => dstFactor = BlendFactor::One,
                GLS_DSTBLEND_ONE_MINUS_DST_ALPHA => dstFactor = BlendFactor::Zero,
                _ => {
                    ri_error!(ERR_DROP, "GL_State: invalid dst blend state bits\n");
                }
            }

            (r.glState.gl.blend, r.glState.gl.blend_src, r.glState.gl.blend_dst) = (true, srcFactor, dstFactor);
        } else {
            r.glState.gl.blend = false;
        }
    }

    //
    // check depthmask
    //
    if diff & GLS_DEPTHMASK_TRUE as c_ulong != 0 {
        r.glState.gl.depth_mask = stateBits & GLS_DEPTHMASK_TRUE as c_ulong != 0;
    }

    //
    // fill/line mode
    //
    if diff & GLS_POLYMODE_LINE as c_ulong != 0 {
        r.glState.gl.polygon_line = stateBits & GLS_POLYMODE_LINE as c_ulong != 0;
    }

    //
    // depthtest
    //
    if diff & GLS_DEPTHTEST_DISABLE as c_ulong != 0 {
        r.glState.gl.depth_test = stateBits & GLS_DEPTHTEST_DISABLE as c_ulong == 0;
    }

    //
    // alpha test
    //
    if diff & GLS_ATEST_BITS as c_ulong != 0 {
        match (stateBits & GLS_ATEST_BITS as c_ulong) as u32 {
            0 => r.glState.gl.alpha_test = false,
            GLS_ATEST_GT_0 => (r.glState.gl.alpha_test, r.glState.gl.alpha_func, r.glState.gl.alpha_ref) = (true, CompareFunction::Greater, 0.0),
            GLS_ATEST_LT_80 => (r.glState.gl.alpha_test, r.glState.gl.alpha_func, r.glState.gl.alpha_ref) = (true, CompareFunction::Less, 0.5),
            GLS_ATEST_GE_80 => (r.glState.gl.alpha_test, r.glState.gl.alpha_func, r.glState.gl.alpha_ref) = (true, CompareFunction::GreaterEqual, 0.5),
            _ => {
                // assert( 0 ), compiled out (NDEBUG)
            }
        }
    }

    r.glState.glStateBits = stateBits;
}

/*
================
RB_Hyperspace

A player has predicted a teleport, but hasn't arrived yet
================
*/
fn RB_Hyperspace(r: &mut Renderer) {
    if r.backEnd.isHyperspace == 0 {
        // do initialization shit
    }

    let c: f32 = (r.backEnd.refdef.time & 255) as f32 / 255.0f32;
    r.glState.gl.clear_color = [c, c, c, 1.0];
    clear(&r.glState.gl, GL_COLOR_BUFFER_BIT);

    r.backEnd.isHyperspace = qtrue;
}

fn SetViewportAndScissor(r: &mut Renderer) {
    let g = &mut r.glState.gl;
    g.projection = r.backEnd.viewParms.projectionMatrix;

    // set the window clipping
    let v = &r.backEnd.viewParms;
    g.viewport = [v.viewportX, v.viewportY, v.viewportWidth, v.viewportHeight];
    g.scissor = g.viewport;
}

/*
=================
RB_BeginDrawingView

Any mirrored or portaled views have already been drawn, so prepare
to actually render the visible surfaces for this view
=================
*/
pub(crate) fn RB_BeginDrawingView(r: &mut Renderer) {
    // sync with gl if needed
    if r_finish.get().integer() == 1 && r.glState.finishCalled == 0 {
        q3vk::finish();
        r.glState.finishCalled = qtrue;
    }
    if r_finish.get().integer() == 0 {
        r.glState.finishCalled = qtrue;
    }

    // we will need to change the projection matrix before drawing
    // 2D images again
    r.backEnd.projection2D = qfalse;

    //
    // set the modelview matrix for the viewer
    //
    SetViewportAndScissor(r);

    // ensures that depth writes are enabled for the depth clear
    GL_State(r, GLS_DEFAULT as c_ulong);
    // clear relevant buffers
    let mut clearBits: GLbitfield = GL_DEPTH_BUFFER_BIT;

    if r_measureOverdraw.get().integer() != 0 || r_shadows.get().integer() == 2 {
        clearBits |= GL_STENCIL_BUFFER_BIT;
    }
    if r_fastsky.get().integer() != 0 && (r.backEnd.refdef.rdflags & RDF_NOWORLDMODEL) == 0 {
        clearBits |= GL_COLOR_BUFFER_BIT; // FIXME: only if sky shaders have been used
        r.glState.gl.clear_color = [0.0, 0.0, 0.0, 1.0]; // FIXME: get color of sky
    }
    clear(&r.glState.gl, clearBits);

    if (r.backEnd.refdef.rdflags & RDF_HYPERSPACE) != 0 {
        RB_Hyperspace(r);
        return;
    } else {
        r.backEnd.isHyperspace = qfalse;
    }

    r.glState.faceCulling = -1; // force face culling to set next time

    // clip to the plane of the portal
    if r.backEnd.viewParms.isPortal != 0 {
        let mut plane = [0f32; 4];
        let mut plane2 = [0f64; 4];

        plane[0] = r.backEnd.viewParms.portalPlane.normal[0];
        plane[1] = r.backEnd.viewParms.portalPlane.normal[1];
        plane[2] = r.backEnd.viewParms.portalPlane.normal[2];
        plane[3] = r.backEnd.viewParms.portalPlane.dist;

        let plane3 = first3(&plane);
        plane2[0] = DotProduct(&r.backEnd.viewParms.or.axis[0], &plane3) as f64;
        plane2[1] = DotProduct(&r.backEnd.viewParms.or.axis[1], &plane3) as f64;
        plane2[2] = DotProduct(&r.backEnd.viewParms.or.axis[2], &plane3) as f64;
        plane2[3] = (DotProduct(&plane3, &r.backEnd.viewParms.or.origin) - plane[3]) as f64;

        r.glState.gl.modelview = s_flipMatrix;
        clip_plane(&mut r.glState.gl, plane2);
    } else {
        r.glState.gl.clip_plane = None;
    }
}

/*
==================
RB_RenderDrawSurfList

draws `backEndData.drawSurfs[first..first + numDrawSurfs]`
==================
*/
pub(crate) fn RB_RenderDrawSurfList(r: &mut Renderer, first: usize, numDrawSurfs: c_int) {
    let mut shader: ShaderId = 0;
    let mut oldShader: Option<ShaderId>;
    let mut fogNum: c_int = 0;
    let mut oldFogNum: c_int;
    let mut entityNum: c_int = 0;
    let mut oldEntityNum: c_int;
    let mut dlighted: c_int = 0;
    let mut oldDlighted: c_int;
    let mut depthRange: qboolean;
    let mut oldDepthRange: qboolean;
    let mut oldSort: c_uint;

    // save original time for entity shader offsets
    let originalTime: f32 = r.backEnd.refdef.floatTime;

    // clear the z buffer, set the modelview, etc
    RB_BeginDrawingView(r);

    // draw everything
    oldEntityNum = -1;
    r.backEnd.currentEntity = ENT_WORLD;
    oldShader = None;
    oldFogNum = -1;
    oldDepthRange = qfalse;
    oldDlighted = qfalse as c_int;
    oldSort = -1i32 as c_uint;
    depthRange = qfalse;

    r.backEnd.pc.c_surfaces = r.backEnd.pc.c_surfaces.wrapping_add(numDrawSurfs);

    let mut i = 0;
    while i < numDrawSurfs {
        let drawSurf = r.backEndData.drawSurfs[first + i as usize];
        if drawSurf.sort == oldSort {
            // fast path, same as previous sort
            rb_surface(r, drawSurf.surface);
            i += 1;
            continue;
        }
        oldSort = drawSurf.sort;
        (entityNum, shader, fogNum, dlighted) = R_DecomposeSort(r, drawSurf.sort);

        //
        // change the tess parameters if needed
        // a "entityMergable" shader is a shader that can have surfaces from seperate
        // entities merged into a single batch, like smoke and blood puff sprites
        if Some(shader) != oldShader
            || fogNum != oldFogNum
            || dlighted != oldDlighted
            || (entityNum != oldEntityNum && r.tr.shaders[shader].entityMergable == 0)
        {
            if oldShader.is_some() {
                RB_EndSurface(r);
            }
            RB_BeginSurface(r, shader, fogNum);
            oldShader = Some(shader);
            oldFogNum = fogNum;
            oldDlighted = dlighted;
        }

        //
        // change the modelview matrix if needed
        //
        if entityNum != oldEntityNum {
            depthRange = qfalse;

            if entityNum != ENTITYNUM_WORLD {
                let ce = r.backEnd.refdef.ent(entityNum);
                r.backEnd.currentEntity = ce;
                r.backEnd.refdef.floatTime = originalTime - r.backEndData.entities[ce].e.shaderTime;
                // we have to reset the shaderTime as well otherwise image animations start
                // from the wrong frame
                r.tess.shaderTime = r.backEnd.refdef.floatTime - r.tr.shaders[r.tess.shader].timeOffset;

                // set up the transformation matrix
                R_RotateForEntity(&r.backEndData.entities[ce], &r.backEnd.viewParms, &mut r.backEnd.or);

                // set up the dynamic lighting if needed
                if r.backEndData.entities[ce].needDlights != 0 {
                    let d0 = r.backEnd.refdef.dlight(0);
                    R_TransformDlights(
                        r.backEnd.refdef.num_dlights,
                        &mut r.backEndData.dlights[d0..],
                        &r.backEnd.or,
                    );
                }

                if (r.backEndData.entities[ce].e.renderfx & RF_DEPTHHACK) != 0 {
                    // hack the depth range to prevent view model from poking into walls
                    depthRange = qtrue;
                }
            } else {
                r.backEnd.currentEntity = ENT_WORLD;
                r.backEnd.refdef.floatTime = originalTime;
                r.backEnd.or = r.backEnd.viewParms.world;
                // we have to reset the shaderTime as well otherwise image animations on
                // the world (like water) continue with the wrong frame
                r.tess.shaderTime = r.backEnd.refdef.floatTime - r.tr.shaders[r.tess.shader].timeOffset;
                let d0 = r.backEnd.refdef.dlight(0);
                R_TransformDlights(r.backEnd.refdef.num_dlights, &mut r.backEndData.dlights[d0..], &r.backEnd.or);
            }

            r.glState.gl.modelview = r.backEnd.or.modelMatrix;

            //
            // change depthrange if needed
            //
            if oldDepthRange != depthRange {
                r.glState.gl.depth_range = if depthRange != 0 { (0.0, 0.3) } else { (0.0, 1.0) };
                oldDepthRange = depthRange;
            }

            oldEntityNum = entityNum;
        }

        // add the triangles for this surface
        rb_surface(r, drawSurf.surface);
        i += 1;
    }

    r.backEnd.refdef.floatTime = originalTime;

    // draw the contents of the last shader batch
    if oldShader.is_some() {
        RB_EndSurface(r);
    }

    // go back to the world modelview matrix
    r.glState.gl.modelview = r.backEnd.viewParms.world.modelMatrix;
    if depthRange != 0 {
        r.glState.gl.depth_range = (0.0, 1.0);
    }

    // darken down any stencil shadows
    RB_ShadowFinish(r);
}

/*
============================================================================

RENDER BACK END THREAD FUNCTIONS

============================================================================
*/

/*
================
RB_SetGL2D

================
*/
pub(crate) fn RB_SetGL2D(r: &mut Renderer) {
    r.backEnd.projection2D = qtrue;

    // set 2D virtual screen size
    let g = &mut r.glState.gl;
    g.viewport = [0, 0, r.glConfig.vidWidth, r.glConfig.vidHeight];
    g.scissor = g.viewport;
    g.projection =
        mul(&IDENTITY, &ortho(0.0, r.glConfig.vidWidth as f64, r.glConfig.vidHeight as f64, 0.0, 0.0, 1.0));
    g.modelview = IDENTITY;

    GL_State(r, (GLS_DEPTHTEST_DISABLE | GLS_SRCBLEND_SRC_ALPHA | GLS_DSTBLEND_ONE_MINUS_SRC_ALPHA) as c_ulong);

    r.glState.gl.cull = false;
    r.glState.gl.clip_plane = None;

    // set time for 2D shaders
    r.backEnd.refdef.time = crate::scene_stream::time_ms(r);
    r.backEnd.refdef.floatTime = r.backEnd.refdef.time as f32 * 0.001f32;
}

/// The scratch image upload shared by RE_StretchRaw and RE_UploadCinematic
fn upload_scratch(r: &mut Renderer, cols: c_int, rows: c_int, data: &[byte], client: c_int, dirty: qboolean) {
    let img = &mut r.tr.images[r.tr.scratchImage[client as usize]];
    // if the scratchImage isn't in the format we want, specify it as a new texture
    if cols != img.width || rows != img.height {
        img.uploadWidth = cols;
        img.width = cols;
        img.uploadHeight = rows;
        img.height = rows;
        tex_image(r, 0, GL_RGB8 as c_int, cols, rows, data);
        let t = bound_texture(r);
        q3vk::tex_filter(t, q3vk::FilterMode::Linear, None, q3vk::FilterMode::Linear);
        tex_wrap(r, GL_CLAMP as c_int);
    } else {
        if dirty != 0 {
            // otherwise, just subimage upload it so that drivers can tell we are going to be changing
            // it and don't try and do a texture compression
            if cols > 0 && rows > 0 {
                let rgba = &data[..(cols * rows * 4) as usize];
                q3vk::tex_sub_image(bound_texture(r), 0, 0, cols as u32, rows as u32, rgba);
            }
        }
    }
}

/*
=============
RE_StretchRaw

FIXME: not exactly backend
Stretches a raw 32 bit power of 2 bitmap image over the given screen rectangle.
Used for cinematics.
=============
*/
pub(crate) fn RE_StretchRaw(
    r: &mut Renderer,
    x: c_int,
    y: c_int,
    w: c_int,
    h: c_int,
    cols: c_int,
    rows: c_int,
    data: &[byte],
    client: c_int,
    dirty: qboolean,
) {
    let mut i: c_int;
    let mut j: c_int;
    let mut start: c_int;
    let mut end: c_int;

    if r.tr.registered == 0 {
        return;
    }
    R_SyncRenderThread(r);

    // we definately want to sync every frame for the cinematics
    q3vk::finish();

    end = 0;
    start = end;
    if r_speeds.get().integer() != 0 {
        start = ri!(Milliseconds());
    }

    // make sure rows and cols are powers of 2
    // (stopped at 1 << 31: see the module doc)
    i = 0;
    while i < 31 && 1i32.wrapping_shl(i as u32) < cols {
        i += 1;
    }
    j = 0;
    while j < 31 && 1i32.wrapping_shl(j as u32) < rows {
        j += 1;
    }
    if 1i32.wrapping_shl(i as u32) != cols || 1i32.wrapping_shl(j as u32) != rows {
        ri_error!(ERR_DROP, "Draw_StretchRaw: size not a power of 2: %i by %i", cols, rows);
    }

    GL_Bind(r, Some(r.tr.scratchImage[client as usize]));

    upload_scratch(r, cols, rows, data, client, dirty);

    if r_speeds.get().integer() != 0 {
        end = ri!(Milliseconds());
        ri_printf!(PRINT_ALL, "qglTexSubImage2D %i, %i: %i msec\n", cols, rows, end.wrapping_sub(start));
    }

    RB_SetGL2D(r);

    set_color(&mut r.glState.gl, r.tr.identityLight, r.tr.identityLight, r.tr.identityLight, 1.0);

    let (s0, t0) = (0.5f32 / cols as f32, 0.5f32 / rows as f32);
    let (s1, t1) = ((cols as f32 - 0.5f32) / cols as f32, (rows as f32 - 0.5f32) / rows as f32);
    let (x0, y0, x1, y1) = (x as f32, y as f32, x.wrapping_add(w) as f32, y.wrapping_add(h) as f32);
    draw_quad(&mut r.glState.gl, [[x0, y0, s0, t0], [x1, y0, s1, t0], [x1, y1, s1, t1], [x0, y1, s0, t1]]);
}

/// re.UploadCinematic: the video frame the client's CIN_UploadCinematic
/// gives (it cannot call this itself: the back end holds the renderer
/// while it asks)
pub(crate) fn RE_UploadCinematic(
    r: &mut Renderer,
    _w: c_int,
    _h: c_int,
    cols: c_int,
    rows: c_int,
    data: &[byte],
    client: c_int,
    dirty: qboolean,
) {
    GL_Bind(r, Some(r.tr.scratchImage[client as usize]));

    upload_scratch(r, cols, rows, data, client, dirty);
}

/// ri.CIN_UploadCinematic(handle), and the upload the client asks for:
/// what R_BindAnimatedImage calls for a video map
pub(crate) fn RB_UploadCinematic(r: &mut Renderer, handle: c_int) {
    if let Some(u) = crate::scene_stream::cinematic_upload(r, handle) {
        RE_UploadCinematic(r, u.w, u.h, u.cols, u.rows, &u.data, u.client, u.dirty as qboolean);
    }
}

/// A 2D quad of corners x, y, s, t, in the current colour
fn draw_quad(g: &mut Gl, corners: [[f32; 4]; 4]) {
    let v = corners.map(|[x, y, s, t]| {
        set_texcoord(g, s, t);
        vertex(g, [x, y, 0.0])
    });
    draw_prim(g, Prim::Quads, &v);
}

/*
=============
RB_SetColor

=============
*/
pub(crate) fn RB_SetColor(r: &mut Renderer, color: &[f32; 4]) {
    r.backEnd.color2D[0] = c_ftoi(color[0] * 255.0) as byte;
    r.backEnd.color2D[1] = c_ftoi(color[1] * 255.0) as byte;
    r.backEnd.color2D[2] = c_ftoi(color[2] * 255.0) as byte;
    r.backEnd.color2D[3] = c_ftoi(color[3] * 255.0) as byte;
}

/*
=============
RB_StretchPic
=============
*/
pub(crate) fn RB_StretchPic(
    r: &mut Renderer,
    shader: ShaderId,
    cx: f32,
    cy: f32,
    cw: f32,
    ch: f32,
    s1: f32,
    t1: f32,
    s2: f32,
    t2: f32,
) {
    if r.backEnd.projection2D == 0 {
        RB_SetGL2D(r);
    }

    // (the C's tess.shader starts out NULL, so the first 2D shader always begins)
    if shader != r.tess.shader || r.tess.currentStageIteratorFunc.is_none() {
        if r.tess.numIndexes != 0 {
            RB_EndSurface(r);
        }
        r.backEnd.currentEntity = ENT_2D;
        RB_BeginSurface(r, shader, 0);
    }

    RB_CHECKOVERFLOW!(r, 4, 6);
    let numVerts = r.tess.numVertexes;
    let numIndexes = r.tess.numIndexes;

    r.tess.numVertexes += 4;
    r.tess.numIndexes += 6;

    let nv = numVerts as usize;
    let ni = numIndexes as usize;
    r.tess.indexes[ni] = (numVerts + 3) as glIndex_t;
    r.tess.indexes[ni + 1] = (numVerts + 0) as glIndex_t;
    r.tess.indexes[ni + 2] = (numVerts + 2) as glIndex_t;
    r.tess.indexes[ni + 3] = (numVerts + 2) as glIndex_t;
    r.tess.indexes[ni + 4] = (numVerts + 0) as glIndex_t;
    r.tess.indexes[ni + 5] = (numVerts + 1) as glIndex_t;

    let color = r.backEnd.color2D;
    r.tess.vertexColors[nv + 3] = color;
    r.tess.vertexColors[nv + 2] = color;
    r.tess.vertexColors[nv + 1] = color;
    r.tess.vertexColors[nv] = color;

    r.tess.xyz[nv][0] = cx;
    r.tess.xyz[nv][1] = cy;
    r.tess.xyz[nv][2] = 0.0;

    r.tess.texCoords[nv][0][0] = s1;
    r.tess.texCoords[nv][0][1] = t1;

    r.tess.xyz[nv + 1][0] = cx + cw;
    r.tess.xyz[nv + 1][1] = cy;
    r.tess.xyz[nv + 1][2] = 0.0;

    r.tess.texCoords[nv + 1][0][0] = s2;
    r.tess.texCoords[nv + 1][0][1] = t1;

    r.tess.xyz[nv + 2][0] = cx + cw;
    r.tess.xyz[nv + 2][1] = cy + ch;
    r.tess.xyz[nv + 2][2] = 0.0;

    r.tess.texCoords[nv + 2][0][0] = s2;
    r.tess.texCoords[nv + 2][0][1] = t2;

    r.tess.xyz[nv + 3][0] = cx;
    r.tess.xyz[nv + 3][1] = cy + ch;
    r.tess.xyz[nv + 3][2] = 0.0;

    r.tess.texCoords[nv + 3][0][0] = s1;
    r.tess.texCoords[nv + 3][0][1] = t2;
}

/*
=============
RB_DrawSurfs

=============
*/
pub(crate) fn RB_DrawSurfs(r: &mut Renderer, refdef: &trRefdef_t, viewParms: &viewParms_t, first: usize, num: c_int) {
    // finish any 2D drawing if needed
    if r.tess.numIndexes != 0 {
        RB_EndSurface(r);
    }

    r.backEnd.refdef = *refdef;
    r.backEnd.viewParms = *viewParms;

    RB_RenderDrawSurfList(r, first, num);
}

/*
=============
RB_DrawBuffer

=============
*/
pub(crate) fn RB_DrawBuffer(r: &mut Renderer) {
    // (glDrawBuffer: there is only the back buffer)

    // clear screen for debugging
    if r_clear.get().integer() != 0 {
        r.glState.gl.clear_color = [1.0, 0.0, 0.5, 1.0];
        clear(&r.glState.gl, GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
    }
}

/*
===============
RB_ShowImages

Draw all the images to the screen, on top of whatever
was there.  This is used to test for texture thrashing.

Also called by RE_EndRegistration
===============
*/
pub(crate) fn RB_ShowImages(r: &mut Renderer) {
    if r.backEnd.projection2D == 0 {
        RB_SetGL2D(r);
    }

    clear(&r.glState.gl, GL_COLOR_BUFFER_BIT);

    q3vk::finish();

    let start = ri!(Milliseconds());

    for i in 0..r.tr.images.len() as c_int {
        let mut w = (r.glConfig.vidWidth / 20) as f32;
        let mut h = (r.glConfig.vidHeight / 15) as f32;
        let x = (i % 20) as f32 * w;
        let y = (i / 20) as f32 * h;

        // show in proportional size in mode 2
        if r_showImages.get().integer() == 2 {
            w *= r.tr.images[i as usize].uploadWidth as f32 / 512.0f32;
            h *= r.tr.images[i as usize].uploadHeight as f32 / 512.0f32;
        }

        GL_Bind(r, Some(i as usize));
        draw_quad(
            &mut r.glState.gl,
            [[x, y, 0.0, 0.0], [x + w, y, 1.0, 0.0], [x + w, y + h, 1.0, 1.0], [x, y + h, 0.0, 1.0]],
        );
    }

    q3vk::finish();

    let end = ri!(Milliseconds());
    ri_printf!(PRINT_ALL, "%i msec to draw all images\n", end.wrapping_sub(start));
}

/*
=============
RB_SwapBuffers

=============
*/
pub(crate) fn RB_SwapBuffers(r: &mut Renderer) {
    // finish any 2D drawing if needed
    if r.tess.numIndexes != 0 {
        RB_EndSurface(r);
    }

    // texture swapping test
    if r_showImages.get().integer() != 0 {
        RB_ShowImages(r);
    }

    // we measure overdraw by reading back the stencil buffer and
    // counting up the number of increments that have happened
    if r_measureOverdraw.get().integer() != 0 {
        let mut sum: c_long = 0;

        let mut readback: Vec<u8> = vec![0; (r.glConfig.vidWidth * r.glConfig.vidHeight) as usize];
        read_pixels(&r.glState.gl, 0, 0, r.glConfig.vidWidth, r.glConfig.vidHeight, GL_STENCIL_INDEX, &mut readback);

        let mut i = 0;
        while i < r.glConfig.vidWidth.wrapping_mul(r.glConfig.vidHeight) {
            sum = sum.wrapping_add(readback[i as usize] as c_long);
            i += 1;
        }

        r.backEnd.pc.c_overDraw += sum as f32;
    }

    if r.glState.finishCalled == 0 {
        q3vk::finish();
    }

    GLimp_EndFrame();

    r.backEnd.projection2D = qfalse;
}

/*
====================
RB_SkipRenderCommands

What a replay catching up to the time it goes live at does in place of
RB_ExecuteRenderCommands: nothing is drawn, and what drawing would have
left in the engine's state is: the clock reads (the journal holds them), the
2D clock, whether the projection is 2D, and the 2D colour. (Back-end state
that only drawing reads, as the GL mirror's draw state, is left as it was: the
next frame drawn sets it again.)
====================
*/
pub(crate) fn RB_SkipRenderCommands(r: &mut Renderer, cmds: &[RenderCmd]) -> Vec<i32> {
    let t1 = ri!(Milliseconds());
    // the 2D clock of each frame the list starts: what drawing it later reads again
    let mut times = Vec::new();

    for cmd in cmds {
        match cmd {
            RenderCmd::SetColor(color) => RB_SetColor(r, color),
            RenderCmd::StretchPic { .. } => {
                if r.backEnd.projection2D == 0 {
                    RB_SetGL2D(r);
                    times.push(r.backEnd.refdef.time);
                }
            }
            RenderCmd::DrawSurfs { refdef, viewParms, .. } => {
                r.backEnd.refdef = *refdef;
                r.backEnd.viewParms = *viewParms;
                r.backEnd.projection2D = qfalse;
            }
            RenderCmd::DrawBuffer => {}
            RenderCmd::SwapBuffers => r.backEnd.projection2D = qfalse,
            // (a frame that takes a picture is drawn)
            RenderCmd::Screenshot { .. } => {}
        }
    }

    let t2 = ri!(Milliseconds());
    r.backEnd.pc.msec = t2.wrapping_sub(t1);
    times
}

/*
====================
RB_ExecuteRenderCommands

Called synchronously: there is no render thread.
====================
*/
pub(crate) fn RB_ExecuteRenderCommands(r: &mut Renderer, cmds: &[RenderCmd]) {
    let t1 = if r.lookbehind.drawing { 0 } else { ri!(Milliseconds()) };

    for cmd in cmds {
        match cmd {
            RenderCmd::SetColor(color) => RB_SetColor(r, color),
            &RenderCmd::StretchPic { shader, x, y, w, h, s1, t1, s2, t2 } => {
                RB_StretchPic(r, shader, x, y, w, h, s1, t1, s2, t2)
            }
            RenderCmd::DrawSurfs { refdef, viewParms, first, num } => RB_DrawSurfs(r, refdef, viewParms, *first, *num),
            RenderCmd::DrawBuffer => RB_DrawBuffer(r),
            RenderCmd::SwapBuffers => RB_SwapBuffers(r),
            RenderCmd::Screenshot { x, y, width, height, fileName, jpeg } => {
                RB_TakeScreenshotCmd(r, *x, *y, *width, *height, fileName, *jpeg)
            }
        }
    }

    // the end of the list
    let t2 = if r.lookbehind.drawing { 0 } else { ri!(Milliseconds()) };
    r.backEnd.pc.msec = t2.wrapping_sub(t1);
}

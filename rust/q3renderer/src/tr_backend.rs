//! tr_backend.c: the back end: GL state caching (GL_Bind, GL_State,
//! GL_Cull, GL_TexEnv, GL_SelectTexture), drawing the sorted surface list
//! of a view, 2D (stretch pics, cinematics, RB_ShowImages), buffer swaps,
//! and the loop that executes the render command queue.
//!
//! As patched in this tree (upstream-patches/renderer/02):
//! RB_ExecuteRenderCommands skips the pointer-alignment padding
//! R_GetCommandBuffer puts before each command.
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
use crate::shared::*;

#[no_mangle]
pub static mut backEndData: [*mut backEndData_t; 2] = [null_mut(); 2];
#[no_mangle]
pub static mut backEnd: backEndState_t = unsafe { zeroed() };

static mut s_flipMatrix: [f32; 16] = [
    // convert from our coordinate system (looking down X)
    // to OpenGL's coordinate system (looking down -Z)
    0.0, 0.0, -1.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

/*
** GL_Bind
*/
#[no_mangle]
pub unsafe extern "C" fn GL_Bind(image: *mut image_t) {
    let mut texnum: c_int;

    if image.is_null() {
        ri_printf!(PRINT_WARNING, "GL_Bind: NULL image\n");
        texnum = (*tr.defaultImage).texnum as c_int;
    } else {
        texnum = (*image).texnum as c_int;
    }

    if (*r_nobind).integer != 0 && !tr.dlightImage.is_null() {
        // performance evaluation option
        texnum = (*tr.dlightImage).texnum as c_int;
    }

    if glState.currenttextures[glState.currenttmu as usize] != texnum {
        // a NULL image is written through in the C (see the module doc)
        if !image.is_null() {
            (*image).frameUsed = tr.frameCount;
        }
        glState.currenttextures[glState.currenttmu as usize] = texnum;
        qgl!(qglBindTexture(GL_TEXTURE_2D, texnum as GLuint));
    }
}

/*
** GL_SelectTexture
*/
#[no_mangle]
pub unsafe extern "C" fn GL_SelectTexture(unit: c_int) {
    if glState.currenttmu == unit {
        return;
    }

    if unit == 0 {
        qgl!(qglActiveTextureARB(GL_TEXTURE0_ARB));
        GLimp_LogComment(cs!("glActiveTextureARB( GL_TEXTURE0_ARB )\n") as *mut c_char);
        qgl!(qglClientActiveTextureARB(GL_TEXTURE0_ARB));
        GLimp_LogComment(cs!("glClientActiveTextureARB( GL_TEXTURE0_ARB )\n") as *mut c_char);
    } else if unit == 1 {
        qgl!(qglActiveTextureARB(GL_TEXTURE1_ARB));
        GLimp_LogComment(cs!("glActiveTextureARB( GL_TEXTURE1_ARB )\n") as *mut c_char);
        qgl!(qglClientActiveTextureARB(GL_TEXTURE1_ARB));
        GLimp_LogComment(cs!("glClientActiveTextureARB( GL_TEXTURE1_ARB )\n") as *mut c_char);
    } else {
        ri_error!(ERR_DROP, "GL_SelectTexture: unit = %i", unit);
    }

    glState.currenttmu = unit;
}

/*
** GL_BindMultitexture
*/
#[no_mangle]
pub unsafe extern "C" fn GL_BindMultitexture(image0: *mut image_t, _env0: GLuint, image1: *mut image_t, _env1: GLuint) {
    let mut texnum0 = (*image0).texnum as c_int;
    let mut texnum1 = (*image1).texnum as c_int;

    if (*r_nobind).integer != 0 && !tr.dlightImage.is_null() {
        // performance evaluation option
        texnum1 = (*tr.dlightImage).texnum as c_int;
        texnum0 = texnum1;
    }

    if glState.currenttextures[1] != texnum1 {
        GL_SelectTexture(1);
        (*image1).frameUsed = tr.frameCount;
        glState.currenttextures[1] = texnum1;
        qgl!(qglBindTexture(GL_TEXTURE_2D, texnum1 as GLuint));
    }
    if glState.currenttextures[0] != texnum0 {
        GL_SelectTexture(0);
        (*image0).frameUsed = tr.frameCount;
        glState.currenttextures[0] = texnum0;
        qgl!(qglBindTexture(GL_TEXTURE_2D, texnum0 as GLuint));
    }
}

/*
** GL_Cull
*/
#[no_mangle]
pub unsafe extern "C" fn GL_Cull(cullType: c_int) {
    if glState.faceCulling == cullType {
        return;
    }

    glState.faceCulling = cullType;

    if cullType == CT_TWO_SIDED as c_int {
        qgl!(qglDisable(GL_CULL_FACE));
    } else {
        qgl!(qglEnable(GL_CULL_FACE));

        if cullType == CT_BACK_SIDED as c_int {
            if backEnd.viewParms.isMirror != 0 {
                qgl!(qglCullFace(GL_FRONT));
            } else {
                qgl!(qglCullFace(GL_BACK));
            }
        } else {
            if backEnd.viewParms.isMirror != 0 {
                qgl!(qglCullFace(GL_BACK));
            } else {
                qgl!(qglCullFace(GL_FRONT));
            }
        }
    }
}

/*
** GL_TexEnv
*/
#[no_mangle]
pub unsafe extern "C" fn GL_TexEnv(env: c_int) {
    if env == glState.texEnv[glState.currenttmu as usize] {
        return;
    }

    glState.texEnv[glState.currenttmu as usize] = env;

    match env as GLenum {
        GL_MODULATE => qgl!(qglTexEnvf(GL_TEXTURE_ENV, GL_TEXTURE_ENV_MODE, GL_MODULATE as f32)),
        GL_REPLACE => qgl!(qglTexEnvf(GL_TEXTURE_ENV, GL_TEXTURE_ENV_MODE, GL_REPLACE as f32)),
        GL_DECAL => qgl!(qglTexEnvf(GL_TEXTURE_ENV, GL_TEXTURE_ENV_MODE, GL_DECAL as f32)),
        GL_ADD => qgl!(qglTexEnvf(GL_TEXTURE_ENV, GL_TEXTURE_ENV_MODE, GL_ADD as f32)),
        _ => {
            ri_error!(ERR_DROP, "GL_TexEnv: invalid env '%d' passed\n", env);
        }
    }
}

/*
** GL_State
**
** This routine is responsible for setting the most commonly changed state
** in Q3.
*/
#[no_mangle]
pub unsafe extern "C" fn GL_State(stateBits: c_ulong) {
    let diff: c_ulong = stateBits ^ glState.glStateBits;

    if diff == 0 {
        return;
    }

    //
    // check depthFunc bits
    //
    if diff & GLS_DEPTHFUNC_EQUAL as c_ulong != 0 {
        if stateBits & GLS_DEPTHFUNC_EQUAL as c_ulong != 0 {
            qgl!(qglDepthFunc(GL_EQUAL));
        } else {
            qgl!(qglDepthFunc(GL_LEQUAL));
        }
    }

    //
    // check blend bits
    //
    if diff & (GLS_SRCBLEND_BITS | GLS_DSTBLEND_BITS) as c_ulong != 0 {
        let srcFactor: GLenum;
        let dstFactor: GLenum;

        if stateBits & (GLS_SRCBLEND_BITS | GLS_DSTBLEND_BITS) as c_ulong != 0 {
            match (stateBits & GLS_SRCBLEND_BITS as c_ulong) as u32 {
                GLS_SRCBLEND_ZERO => srcFactor = GL_ZERO,
                GLS_SRCBLEND_ONE => srcFactor = GL_ONE,
                GLS_SRCBLEND_DST_COLOR => srcFactor = GL_DST_COLOR,
                GLS_SRCBLEND_ONE_MINUS_DST_COLOR => srcFactor = GL_ONE_MINUS_DST_COLOR,
                GLS_SRCBLEND_SRC_ALPHA => srcFactor = GL_SRC_ALPHA,
                GLS_SRCBLEND_ONE_MINUS_SRC_ALPHA => srcFactor = GL_ONE_MINUS_SRC_ALPHA,
                GLS_SRCBLEND_DST_ALPHA => srcFactor = GL_DST_ALPHA,
                GLS_SRCBLEND_ONE_MINUS_DST_ALPHA => srcFactor = GL_ONE_MINUS_DST_ALPHA,
                GLS_SRCBLEND_ALPHA_SATURATE => srcFactor = GL_SRC_ALPHA_SATURATE,
                _ => {
                    ri_error!(ERR_DROP, "GL_State: invalid src blend state bits\n");
                }
            }

            match (stateBits & GLS_DSTBLEND_BITS as c_ulong) as u32 {
                GLS_DSTBLEND_ZERO => dstFactor = GL_ZERO,
                GLS_DSTBLEND_ONE => dstFactor = GL_ONE,
                GLS_DSTBLEND_SRC_COLOR => dstFactor = GL_SRC_COLOR,
                GLS_DSTBLEND_ONE_MINUS_SRC_COLOR => dstFactor = GL_ONE_MINUS_SRC_COLOR,
                GLS_DSTBLEND_SRC_ALPHA => dstFactor = GL_SRC_ALPHA,
                GLS_DSTBLEND_ONE_MINUS_SRC_ALPHA => dstFactor = GL_ONE_MINUS_SRC_ALPHA,
                GLS_DSTBLEND_DST_ALPHA => dstFactor = GL_DST_ALPHA,
                GLS_DSTBLEND_ONE_MINUS_DST_ALPHA => dstFactor = GL_ONE_MINUS_DST_ALPHA,
                _ => {
                    ri_error!(ERR_DROP, "GL_State: invalid dst blend state bits\n");
                }
            }

            qgl!(qglEnable(GL_BLEND));
            qgl!(qglBlendFunc(srcFactor, dstFactor));
        } else {
            qgl!(qglDisable(GL_BLEND));
        }
    }

    //
    // check depthmask
    //
    if diff & GLS_DEPTHMASK_TRUE as c_ulong != 0 {
        if stateBits & GLS_DEPTHMASK_TRUE as c_ulong != 0 {
            qgl!(qglDepthMask(GL_TRUE as GLboolean));
        } else {
            qgl!(qglDepthMask(GL_FALSE as GLboolean));
        }
    }

    //
    // fill/line mode
    //
    if diff & GLS_POLYMODE_LINE as c_ulong != 0 {
        if stateBits & GLS_POLYMODE_LINE as c_ulong != 0 {
            qgl!(qglPolygonMode(GL_FRONT_AND_BACK, GL_LINE));
        } else {
            qgl!(qglPolygonMode(GL_FRONT_AND_BACK, GL_FILL));
        }
    }

    //
    // depthtest
    //
    if diff & GLS_DEPTHTEST_DISABLE as c_ulong != 0 {
        if stateBits & GLS_DEPTHTEST_DISABLE as c_ulong != 0 {
            qgl!(qglDisable(GL_DEPTH_TEST));
        } else {
            qgl!(qglEnable(GL_DEPTH_TEST));
        }
    }

    //
    // alpha test
    //
    if diff & GLS_ATEST_BITS as c_ulong != 0 {
        match (stateBits & GLS_ATEST_BITS as c_ulong) as u32 {
            0 => qgl!(qglDisable(GL_ALPHA_TEST)),
            GLS_ATEST_GT_0 => {
                qgl!(qglEnable(GL_ALPHA_TEST));
                qgl!(qglAlphaFunc(GL_GREATER, 0.0f32));
            }
            GLS_ATEST_LT_80 => {
                qgl!(qglEnable(GL_ALPHA_TEST));
                qgl!(qglAlphaFunc(GL_LESS, 0.5f32));
            }
            GLS_ATEST_GE_80 => {
                qgl!(qglEnable(GL_ALPHA_TEST));
                qgl!(qglAlphaFunc(GL_GEQUAL, 0.5f32));
            }
            _ => {
                // assert( 0 ), compiled out (NDEBUG)
            }
        }
    }

    glState.glStateBits = stateBits;
}

/*
================
RB_Hyperspace

A player has predicted a teleport, but hasn't arrived yet
================
*/
unsafe fn RB_Hyperspace() {
    if backEnd.isHyperspace == 0 {
        // do initialization shit
    }

    let c: f32 = (backEnd.refdef.time & 255) as f32 / 255.0f32;
    qgl!(qglClearColor(c, c, c, 1.0));
    qgl!(qglClear(GL_COLOR_BUFFER_BIT));

    backEnd.isHyperspace = qtrue;
}

unsafe fn SetViewportAndScissor() {
    qgl!(qglMatrixMode(GL_PROJECTION));
    qgl!(qglLoadMatrixf(backEnd.viewParms.projectionMatrix.as_ptr()));
    qgl!(qglMatrixMode(GL_MODELVIEW));

    // set the window clipping
    qgl!(qglViewport(
        backEnd.viewParms.viewportX,
        backEnd.viewParms.viewportY,
        backEnd.viewParms.viewportWidth,
        backEnd.viewParms.viewportHeight
    ));
    qgl!(qglScissor(
        backEnd.viewParms.viewportX,
        backEnd.viewParms.viewportY,
        backEnd.viewParms.viewportWidth,
        backEnd.viewParms.viewportHeight
    ));
}

/*
=================
RB_BeginDrawingView

Any mirrored or portaled views have already been drawn, so prepare
to actually render the visible surfaces for this view
=================
*/
#[no_mangle]
pub unsafe extern "C" fn RB_BeginDrawingView() {
    // sync with gl if needed
    if (*r_finish).integer == 1 && glState.finishCalled == 0 {
        qgl!(qglFinish());
        glState.finishCalled = qtrue;
    }
    if (*r_finish).integer == 0 {
        glState.finishCalled = qtrue;
    }

    // we will need to change the projection matrix before drawing
    // 2D images again
    backEnd.projection2D = qfalse;

    //
    // set the modelview matrix for the viewer
    //
    SetViewportAndScissor();

    // ensures that depth writes are enabled for the depth clear
    GL_State(GLS_DEFAULT as c_ulong);
    // clear relevant buffers
    let mut clearBits: GLbitfield = GL_DEPTH_BUFFER_BIT;

    if (*r_measureOverdraw).integer != 0 || (*r_shadows).integer == 2 {
        clearBits |= GL_STENCIL_BUFFER_BIT;
    }
    if (*r_fastsky).integer != 0 && (backEnd.refdef.rdflags & RDF_NOWORLDMODEL) == 0 {
        clearBits |= GL_COLOR_BUFFER_BIT; // FIXME: only if sky shaders have been used
        qgl!(qglClearColor(0.0f32, 0.0f32, 0.0f32, 1.0f32)); // FIXME: get color of sky
    }
    qgl!(qglClear(clearBits));

    if (backEnd.refdef.rdflags & RDF_HYPERSPACE) != 0 {
        RB_Hyperspace();
        return;
    } else {
        backEnd.isHyperspace = qfalse;
    }

    glState.faceCulling = -1; // force face culling to set next time

    // we will only draw a sun if there was sky rendered in this view
    backEnd.skyRenderedThisView = qfalse;

    // clip to the plane of the portal
    if backEnd.viewParms.isPortal != 0 {
        let mut plane = [0f32; 4];
        let mut plane2 = [0f64; 4];

        plane[0] = backEnd.viewParms.portalPlane.normal[0];
        plane[1] = backEnd.viewParms.portalPlane.normal[1];
        plane[2] = backEnd.viewParms.portalPlane.normal[2];
        plane[3] = backEnd.viewParms.portalPlane.dist;

        plane2[0] = DotProduct(&backEnd.viewParms.or.axis[0], &plane) as f64;
        plane2[1] = DotProduct(&backEnd.viewParms.or.axis[1], &plane) as f64;
        plane2[2] = DotProduct(&backEnd.viewParms.or.axis[2], &plane) as f64;
        plane2[3] = (DotProduct(&plane, &backEnd.viewParms.or.origin) - plane[3]) as f64;

        qgl!(qglLoadMatrixf(addr_of!(s_flipMatrix) as *const f32));
        qgl!(qglClipPlane(GL_CLIP_PLANE0, plane2.as_ptr()));
        qgl!(qglEnable(GL_CLIP_PLANE0));
    } else {
        qgl!(qglDisable(GL_CLIP_PLANE0));
    }
}

/// `rb_surfaceTable[ *surface ]( surface )`
#[inline]
unsafe fn rb_surface(surface: *mut surfaceType_t) {
    (rb_surfaceTable[*surface as usize].unwrap())(surface as *mut c_void);
}

/*
==================
RB_RenderDrawSurfList
==================
*/
#[no_mangle]
pub unsafe extern "C" fn RB_RenderDrawSurfList(drawSurfs: *mut drawSurf_t, numDrawSurfs: c_int) {
    let mut shader: *mut shader_t = null_mut();
    let mut oldShader: *mut shader_t;
    let mut fogNum: c_int = 0;
    let mut oldFogNum: c_int;
    let mut entityNum: c_int = 0;
    let mut oldEntityNum: c_int;
    let mut dlighted: c_int = 0;
    let mut oldDlighted: c_int;
    let mut depthRange: qboolean;
    let mut oldDepthRange: qboolean;
    let mut drawSurf: *mut drawSurf_t;
    let mut oldSort: c_uint;

    // save original time for entity shader offsets
    let originalTime: f32 = backEnd.refdef.floatTime;

    // clear the z buffer, set the modelview, etc
    RB_BeginDrawingView();

    // draw everything
    oldEntityNum = -1;
    backEnd.currentEntity = addr_of_mut!(tr.worldEntity);
    oldShader = null_mut();
    oldFogNum = -1;
    oldDepthRange = qfalse;
    oldDlighted = qfalse as c_int;
    oldSort = -1i32 as c_uint;
    depthRange = qfalse;

    backEnd.pc.c_surfaces = backEnd.pc.c_surfaces.wrapping_add(numDrawSurfs);

    drawSurf = drawSurfs;
    let mut i = 0;
    while i < numDrawSurfs {
        if (*drawSurf).sort == oldSort {
            // fast path, same as previous sort
            rb_surface((*drawSurf).surface);
            i += 1;
            drawSurf = drawSurf.add(1);
            continue;
        }
        oldSort = (*drawSurf).sort;
        R_DecomposeSort((*drawSurf).sort, &mut entityNum, &mut shader, &mut fogNum, &mut dlighted);

        //
        // change the tess parameters if needed
        // a "entityMergable" shader is a shader that can have surfaces from seperate
        // entities merged into a single batch, like smoke and blood puff sprites
        if shader != oldShader
            || fogNum != oldFogNum
            || dlighted != oldDlighted
            || (entityNum != oldEntityNum && (*shader).entityMergable == 0)
        {
            if !oldShader.is_null() {
                RB_EndSurface();
            }
            RB_BeginSurface(shader, fogNum);
            oldShader = shader;
            oldFogNum = fogNum;
            oldDlighted = dlighted;
        }

        //
        // change the modelview matrix if needed
        //
        if entityNum != oldEntityNum {
            depthRange = qfalse;

            if entityNum != ENTITYNUM_WORLD {
                backEnd.currentEntity = backEnd.refdef.entities.add(entityNum as usize);
                backEnd.refdef.floatTime = originalTime - (*backEnd.currentEntity).e.shaderTime;
                // we have to reset the shaderTime as well otherwise image animations start
                // from the wrong frame
                tess.shaderTime = backEnd.refdef.floatTime - (*tess.shader).timeOffset;

                // set up the transformation matrix
                R_RotateForEntity(backEnd.currentEntity, addr_of!(backEnd.viewParms), addr_of_mut!(backEnd.or));

                // set up the dynamic lighting if needed
                if (*backEnd.currentEntity).needDlights != 0 {
                    R_TransformDlights(backEnd.refdef.num_dlights, backEnd.refdef.dlights, addr_of_mut!(backEnd.or));
                }

                if ((*backEnd.currentEntity).e.renderfx & RF_DEPTHHACK) != 0 {
                    // hack the depth range to prevent view model from poking into walls
                    depthRange = qtrue;
                }
            } else {
                backEnd.currentEntity = addr_of_mut!(tr.worldEntity);
                backEnd.refdef.floatTime = originalTime;
                backEnd.or = backEnd.viewParms.world;
                // we have to reset the shaderTime as well otherwise image animations on
                // the world (like water) continue with the wrong frame
                tess.shaderTime = backEnd.refdef.floatTime - (*tess.shader).timeOffset;
                R_TransformDlights(backEnd.refdef.num_dlights, backEnd.refdef.dlights, addr_of_mut!(backEnd.or));
            }

            qgl!(qglLoadMatrixf(backEnd.or.modelMatrix.as_ptr()));

            //
            // change depthrange if needed
            //
            if oldDepthRange != depthRange {
                if depthRange != 0 {
                    qgl!(qglDepthRange(0.0, 0.3));
                } else {
                    qgl!(qglDepthRange(0.0, 1.0));
                }
                oldDepthRange = depthRange;
            }

            oldEntityNum = entityNum;
        }

        // add the triangles for this surface
        rb_surface((*drawSurf).surface);
        i += 1;
        drawSurf = drawSurf.add(1);
    }

    backEnd.refdef.floatTime = originalTime;

    // draw the contents of the last shader batch
    if !oldShader.is_null() {
        RB_EndSurface();
    }

    // go back to the world modelview matrix
    qgl!(qglLoadMatrixf(backEnd.viewParms.world.modelMatrix.as_ptr()));
    if depthRange != 0 {
        qgl!(qglDepthRange(0.0, 1.0));
    }

    // darken down any stencil shadows
    RB_ShadowFinish();

    // add light flares on lights that aren't obscured
    RB_RenderFlares();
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
#[no_mangle]
pub unsafe extern "C" fn RB_SetGL2D() {
    backEnd.projection2D = qtrue;

    // set 2D virtual screen size
    qgl!(qglViewport(0, 0, glConfig.vidWidth, glConfig.vidHeight));
    qgl!(qglScissor(0, 0, glConfig.vidWidth, glConfig.vidHeight));
    qgl!(qglMatrixMode(GL_PROJECTION));
    qgl!(qglLoadIdentity());
    qgl!(qglOrtho(0.0, glConfig.vidWidth as f64, glConfig.vidHeight as f64, 0.0, 0.0, 1.0));
    qgl!(qglMatrixMode(GL_MODELVIEW));
    qgl!(qglLoadIdentity());

    GL_State((GLS_DEPTHTEST_DISABLE | GLS_SRCBLEND_SRC_ALPHA | GLS_DSTBLEND_ONE_MINUS_SRC_ALPHA) as c_ulong);

    qgl!(qglDisable(GL_CULL_FACE));
    qgl!(qglDisable(GL_CLIP_PLANE0));

    // set time for 2D shaders
    backEnd.refdef.time = ri!(Milliseconds());
    backEnd.refdef.floatTime = backEnd.refdef.time as f32 * 0.001f32;
}

/// The scratch image upload shared by RE_StretchRaw and RE_UploadCinematic
unsafe fn upload_scratch(cols: c_int, rows: c_int, data: *const byte, client: c_int, dirty: qboolean) {
    let img = tr.scratchImage[client as usize];
    // if the scratchImage isn't in the format we want, specify it as a new texture
    if cols != (*img).width || rows != (*img).height {
        (*img).uploadWidth = cols;
        (*img).width = cols;
        (*img).uploadHeight = rows;
        (*img).height = rows;
        qgl!(qglTexImage2D(
            GL_TEXTURE_2D,
            0,
            GL_RGB8 as GLint,
            cols,
            rows,
            0,
            GL_RGBA,
            GL_UNSIGNED_BYTE,
            data as *const c_void
        ));
        qgl!(qglTexParameterf(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR as f32));
        qgl!(qglTexParameterf(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR as f32));
        qgl!(qglTexParameterf(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP as f32));
        qgl!(qglTexParameterf(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP as f32));
    } else {
        if dirty != 0 {
            // otherwise, just subimage upload it so that drivers can tell we are going to be changing
            // it and don't try and do a texture compression
            qgl!(qglTexSubImage2D(
                GL_TEXTURE_2D,
                0,
                0,
                0,
                cols,
                rows,
                GL_RGBA,
                GL_UNSIGNED_BYTE,
                data as *const c_void
            ));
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
#[no_mangle]
pub unsafe extern "C" fn RE_StretchRaw(
    x: c_int,
    y: c_int,
    w: c_int,
    h: c_int,
    cols: c_int,
    rows: c_int,
    data: *const byte,
    client: c_int,
    dirty: qboolean,
) {
    let mut i: c_int;
    let mut j: c_int;
    let mut start: c_int;
    let mut end: c_int;

    if tr.registered == 0 {
        return;
    }
    R_SyncRenderThread();

    // we definately want to sync every frame for the cinematics
    qgl!(qglFinish());

    end = 0;
    start = end;
    if (*r_speeds).integer != 0 {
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

    GL_Bind(tr.scratchImage[client as usize]);

    upload_scratch(cols, rows, data, client, dirty);

    if (*r_speeds).integer != 0 {
        end = ri!(Milliseconds());
        ri_printf!(PRINT_ALL, "qglTexSubImage2D %i, %i: %i msec\n", cols, rows, end.wrapping_sub(start));
    }

    RB_SetGL2D();

    qgl!(qglColor3f(tr.identityLight, tr.identityLight, tr.identityLight));

    qgl!(qglBegin(GL_QUADS));
    qgl!(qglTexCoord2f(0.5f32 / cols as f32, 0.5f32 / rows as f32));
    qgl!(qglVertex2f(x as f32, y as f32));
    qgl!(qglTexCoord2f((cols as f32 - 0.5f32) / cols as f32, 0.5f32 / rows as f32));
    qgl!(qglVertex2f(x.wrapping_add(w) as f32, y as f32));
    qgl!(qglTexCoord2f((cols as f32 - 0.5f32) / cols as f32, (rows as f32 - 0.5f32) / rows as f32));
    qgl!(qglVertex2f(x.wrapping_add(w) as f32, y.wrapping_add(h) as f32));
    qgl!(qglTexCoord2f(0.5f32 / cols as f32, (rows as f32 - 0.5f32) / rows as f32));
    qgl!(qglVertex2f(x as f32, y.wrapping_add(h) as f32));
    qgl!(qglEnd());
}

#[no_mangle]
pub unsafe extern "C" fn RE_UploadCinematic(
    _w: c_int,
    _h: c_int,
    cols: c_int,
    rows: c_int,
    data: *const byte,
    client: c_int,
    dirty: qboolean,
) {
    GL_Bind(tr.scratchImage[client as usize]);

    upload_scratch(cols, rows, data, client, dirty);
}

/*
=============
RB_SetColor

=============
*/
#[no_mangle]
pub unsafe extern "C" fn RB_SetColor(data: *const c_void) -> *const c_void {
    let cmd = data as *const setColorCommand_t;

    backEnd.color2D[0] = c_ftoi((*cmd).color[0] * 255.0) as byte;
    backEnd.color2D[1] = c_ftoi((*cmd).color[1] * 255.0) as byte;
    backEnd.color2D[2] = c_ftoi((*cmd).color[2] * 255.0) as byte;
    backEnd.color2D[3] = c_ftoi((*cmd).color[3] * 255.0) as byte;

    cmd.add(1) as *const c_void
}

/*
=============
RB_StretchPic
=============
*/
#[no_mangle]
pub unsafe extern "C" fn RB_StretchPic(data: *const c_void) -> *const c_void {
    let cmd = data as *const stretchPicCommand_t;

    if backEnd.projection2D == 0 {
        RB_SetGL2D();
    }

    let shader = (*cmd).shader;
    if shader != tess.shader {
        if tess.numIndexes != 0 {
            RB_EndSurface();
        }
        backEnd.currentEntity = addr_of_mut!(backEnd.entity2D);
        RB_BeginSurface(shader, 0);
    }

    RB_CHECKOVERFLOW!(4, 6);
    let numVerts = tess.numVertexes;
    let numIndexes = tess.numIndexes;

    tess.numVertexes += 4;
    tess.numIndexes += 6;

    let nv = numVerts as usize;
    let ni = numIndexes as usize;
    tess.indexes[ni] = (numVerts + 3) as glIndex_t;
    tess.indexes[ni + 1] = (numVerts + 0) as glIndex_t;
    tess.indexes[ni + 2] = (numVerts + 2) as glIndex_t;
    tess.indexes[ni + 3] = (numVerts + 2) as glIndex_t;
    tess.indexes[ni + 4] = (numVerts + 0) as glIndex_t;
    tess.indexes[ni + 5] = (numVerts + 1) as glIndex_t;

    let color = backEnd.color2D;
    tess.vertexColors[nv + 3] = color;
    tess.vertexColors[nv + 2] = color;
    tess.vertexColors[nv + 1] = color;
    tess.vertexColors[nv] = color;

    tess.xyz[nv][0] = (*cmd).x;
    tess.xyz[nv][1] = (*cmd).y;
    tess.xyz[nv][2] = 0.0;

    tess.texCoords[nv][0][0] = (*cmd).s1;
    tess.texCoords[nv][0][1] = (*cmd).t1;

    tess.xyz[nv + 1][0] = (*cmd).x + (*cmd).w;
    tess.xyz[nv + 1][1] = (*cmd).y;
    tess.xyz[nv + 1][2] = 0.0;

    tess.texCoords[nv + 1][0][0] = (*cmd).s2;
    tess.texCoords[nv + 1][0][1] = (*cmd).t1;

    tess.xyz[nv + 2][0] = (*cmd).x + (*cmd).w;
    tess.xyz[nv + 2][1] = (*cmd).y + (*cmd).h;
    tess.xyz[nv + 2][2] = 0.0;

    tess.texCoords[nv + 2][0][0] = (*cmd).s2;
    tess.texCoords[nv + 2][0][1] = (*cmd).t2;

    tess.xyz[nv + 3][0] = (*cmd).x;
    tess.xyz[nv + 3][1] = (*cmd).y + (*cmd).h;
    tess.xyz[nv + 3][2] = 0.0;

    tess.texCoords[nv + 3][0][0] = (*cmd).s1;
    tess.texCoords[nv + 3][0][1] = (*cmd).t2;

    cmd.add(1) as *const c_void
}

/*
=============
RB_DrawSurfs

=============
*/
#[no_mangle]
pub unsafe extern "C" fn RB_DrawSurfs(data: *const c_void) -> *const c_void {
    // finish any 2D drawing if needed
    if tess.numIndexes != 0 {
        RB_EndSurface();
    }

    let cmd = data as *const drawSurfsCommand_t;

    backEnd.refdef = (*cmd).refdef;
    backEnd.viewParms = (*cmd).viewParms;

    RB_RenderDrawSurfList((*cmd).drawSurfs, (*cmd).numDrawSurfs);

    cmd.add(1) as *const c_void
}

/*
=============
RB_DrawBuffer

=============
*/
#[no_mangle]
pub unsafe extern "C" fn RB_DrawBuffer(data: *const c_void) -> *const c_void {
    let cmd = data as *const drawBufferCommand_t;

    qgl!(qglDrawBuffer((*cmd).buffer as GLenum));

    // clear screen for debugging
    if (*r_clear).integer != 0 {
        qgl!(qglClearColor(1.0, 0.0, 0.5, 1.0));
        qgl!(qglClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT));
    }

    cmd.add(1) as *const c_void
}

/*
===============
RB_ShowImages

Draw all the images to the screen, on top of whatever
was there.  This is used to test for texture thrashing.

Also called by RE_EndRegistration
===============
*/
#[no_mangle]
pub unsafe extern "C" fn RB_ShowImages() {
    if backEnd.projection2D == 0 {
        RB_SetGL2D();
    }

    qgl!(qglClear(GL_COLOR_BUFFER_BIT));

    qgl!(qglFinish());

    let start = ri!(Milliseconds());

    for i in 0..tr.numImages {
        let image = tr.images[i as usize];

        let mut w = (glConfig.vidWidth / 20) as f32;
        let mut h = (glConfig.vidHeight / 15) as f32;
        let x = (i % 20) as f32 * w;
        let y = (i / 20) as f32 * h;

        // show in proportional size in mode 2
        if (*r_showImages).integer == 2 {
            w *= (*image).uploadWidth as f32 / 512.0f32;
            h *= (*image).uploadHeight as f32 / 512.0f32;
        }

        GL_Bind(image);
        qgl!(qglBegin(GL_QUADS));
        qgl!(qglTexCoord2f(0.0, 0.0));
        qgl!(qglVertex2f(x, y));
        qgl!(qglTexCoord2f(1.0, 0.0));
        qgl!(qglVertex2f(x + w, y));
        qgl!(qglTexCoord2f(1.0, 1.0));
        qgl!(qglVertex2f(x + w, y + h));
        qgl!(qglTexCoord2f(0.0, 1.0));
        qgl!(qglVertex2f(x, y + h));
        qgl!(qglEnd());
    }

    qgl!(qglFinish());

    let end = ri!(Milliseconds());
    ri_printf!(PRINT_ALL, "%i msec to draw all images\n", end.wrapping_sub(start));
}

/*
=============
RB_SwapBuffers

=============
*/
#[no_mangle]
pub unsafe extern "C" fn RB_SwapBuffers(data: *const c_void) -> *const c_void {
    // finish any 2D drawing if needed
    if tess.numIndexes != 0 {
        RB_EndSurface();
    }

    // texture swapping test
    if (*r_showImages).integer != 0 {
        RB_ShowImages();
    }

    let cmd = data as *const swapBuffersCommand_t;

    // we measure overdraw by reading back the stencil buffer and
    // counting up the number of increments that have happened
    if (*r_measureOverdraw).integer != 0 {
        let mut sum: c_long = 0;

        let n = glConfig.vidWidth.wrapping_mul(glConfig.vidHeight);
        let stencilReadback = ri!(Hunk_AllocateTempMemory(n)) as *mut u8;
        qgl!(qglReadPixels(
            0,
            0,
            glConfig.vidWidth,
            glConfig.vidHeight,
            GL_STENCIL_INDEX,
            GL_UNSIGNED_BYTE,
            stencilReadback as *mut c_void
        ));

        let mut i = 0;
        while i < glConfig.vidWidth.wrapping_mul(glConfig.vidHeight) {
            sum = sum.wrapping_add(*stencilReadback.add(i as usize) as c_long);
            i += 1;
        }

        backEnd.pc.c_overDraw += sum as f32;
        ri!(Hunk_FreeTempMemory(stencilReadback as *mut c_void));
    }

    if glState.finishCalled == 0 {
        qgl!(qglFinish());
    }

    GLimp_LogComment(cs!("***************** RB_SwapBuffers *****************\n\n\n") as *mut c_char);

    GLimp_EndFrame();

    backEnd.projection2D = qfalse;

    cmd.add(1) as *const c_void
}

/*
====================
RB_ExecuteRenderCommands

This function will be called synchronously if running without
smp extensions, or asynchronously by another thread.
====================
*/
#[no_mangle]
pub unsafe extern "C" fn RB_ExecuteRenderCommands(mut data: *const c_void) {
    let t1 = ri!(Milliseconds());

    if (*r_smp).integer == 0 || data == (*backEndData[0]).commands.cmds.as_ptr() as *const c_void {
        backEnd.smpFrame = 0;
    } else {
        backEnd.smpFrame = 1;
    }

    loop {
        // see R_GetCommandBuffer
        data = PAD(data as usize, size_of::<*mut c_void>()) as *const c_void;
        match *(data as *const c_int) as renderCommand_t {
            RC_SET_COLOR => data = RB_SetColor(data),
            RC_STRETCH_PIC => data = RB_StretchPic(data),
            RC_DRAW_SURFS => data = RB_DrawSurfs(data),
            RC_DRAW_BUFFER => data = RB_DrawBuffer(data),
            RC_SWAP_BUFFERS => data = RB_SwapBuffers(data),
            RC_SCREENSHOT => data = RB_TakeScreenshotCmd(data),
            _ => {
                // RC_END_OF_LIST and anything else:
                // stop rendering on this thread
                let t2 = ri!(Milliseconds());
                backEnd.pc.msec = t2.wrapping_sub(t1);
                return;
            }
        }
    }
}

/*
================
RB_RenderThread
================
*/
#[no_mangle]
pub unsafe extern "C" fn RB_RenderThread() {
    // wait for either a rendering command or a quit command
    loop {
        // sleep until we have work to do
        let data = GLimp_RendererSleep() as *const c_void;

        if data.is_null() {
            return; // all done, renderer is shutting down
        }

        std::ptr::write_volatile(addr_of_mut!(renderThreadActive), qtrue);

        RB_ExecuteRenderCommands(data);

        std::ptr::write_volatile(addr_of_mut!(renderThreadActive), qfalse);
    }
}

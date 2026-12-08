//! tr_cmds.c: the front end's render command queue (R_GetCommandBuffer and
//! the commands it fills: set color, stretch pic, draw surfs, draw buffer,
//! swap buffers), issuing it to the back end (directly, or to the render
//! thread with r_smp), and the r_speeds performance counters.
//!
//! As patched in this tree (upstream-patches/renderer/04): every command
//! is padded to pointer alignment, and RB_ExecuteRenderCommands skips the
//! same padding.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
use crate::shared::*;

#[no_mangle]
pub static mut renderCommandList: *mut renderCommandList_t = null_mut();

#[no_mangle]
pub static mut renderThreadActive: qboolean = qfalse;

/*
=====================
R_PerformanceCounters
=====================
*/
#[no_mangle]
pub unsafe extern "C" fn R_PerformanceCounters() {
    if (*r_speeds).integer == 0 {
        // clear the counters even if we aren't printing
        Com_Memset(addr_of_mut!(tr.pc) as *mut c_void, 0, size_of::<frontEndCounters_t>());
        Com_Memset(addr_of_mut!(backEnd.pc) as *mut c_void, 0, size_of::<backEndCounters_t>());
        return;
    }

    if (*r_speeds).integer == 1 {
        ri_printf!(
            PRINT_ALL,
            "%i/%i shaders/surfs %i leafs %i verts %i/%i tris %.2f mtex %.2f dc\n",
            backEnd.pc.c_shaders,
            backEnd.pc.c_surfaces,
            tr.pc.c_leafs,
            backEnd.pc.c_vertexes,
            backEnd.pc.c_indexes / 3,
            backEnd.pc.c_totalIndexes / 3,
            (R_SumOfUsedImages() as f32 / 1000000.0f32) as f64,
            (backEnd.pc.c_overDraw / glConfig.vidWidth.wrapping_mul(glConfig.vidHeight) as f32) as f64
        );
    } else if (*r_speeds).integer == 2 {
        ri_printf!(
            PRINT_ALL,
            "(patch) %i sin %i sclip  %i sout %i bin %i bclip %i bout\n",
            tr.pc.c_sphere_cull_patch_in,
            tr.pc.c_sphere_cull_patch_clip,
            tr.pc.c_sphere_cull_patch_out,
            tr.pc.c_box_cull_patch_in,
            tr.pc.c_box_cull_patch_clip,
            tr.pc.c_box_cull_patch_out
        );
        ri_printf!(
            PRINT_ALL,
            "(md3) %i sin %i sclip  %i sout %i bin %i bclip %i bout\n",
            tr.pc.c_sphere_cull_md3_in,
            tr.pc.c_sphere_cull_md3_clip,
            tr.pc.c_sphere_cull_md3_out,
            tr.pc.c_box_cull_md3_in,
            tr.pc.c_box_cull_md3_clip,
            tr.pc.c_box_cull_md3_out
        );
    } else if (*r_speeds).integer == 3 {
        ri_printf!(PRINT_ALL, "viewcluster: %i\n", tr.viewCluster);
    } else if (*r_speeds).integer == 4 {
        if backEnd.pc.c_dlightVertexes != 0 {
            ri_printf!(
                PRINT_ALL,
                "dlight srf:%i  culled:%i  verts:%i  tris:%i\n",
                tr.pc.c_dlightSurfaces,
                tr.pc.c_dlightSurfacesCulled,
                backEnd.pc.c_dlightVertexes,
                backEnd.pc.c_dlightIndexes / 3
            );
        }
    } else if (*r_speeds).integer == 5 {
        ri_printf!(PRINT_ALL, "zFar: %.0f\n", tr.viewParms.zFar as f64);
    } else if (*r_speeds).integer == 6 {
        ri_printf!(
            PRINT_ALL,
            "flare adds:%i tests:%i renders:%i\n",
            backEnd.pc.c_flareAdds,
            backEnd.pc.c_flareTests,
            backEnd.pc.c_flareRenders
        );
    }

    Com_Memset(addr_of_mut!(tr.pc) as *mut c_void, 0, size_of::<frontEndCounters_t>());
    Com_Memset(addr_of_mut!(backEnd.pc) as *mut c_void, 0, size_of::<backEndCounters_t>());
}

/*
====================
R_InitCommandBuffers
====================
*/
#[no_mangle]
pub unsafe extern "C" fn R_InitCommandBuffers() {
    glConfig.smpActive = qfalse;
    if (*r_smp).integer != 0 {
        ri_printf!(PRINT_ALL, "Trying SMP acceleration...\n");
        if GLimp_SpawnRenderThread(Some(RB_RenderThread)) != 0 {
            ri_printf!(PRINT_ALL, "...succeeded.\n");
            glConfig.smpActive = qtrue;
        } else {
            ri_printf!(PRINT_ALL, "...failed.\n");
        }
    }
}

/*
====================
R_ShutdownCommandBuffers
====================
*/
#[no_mangle]
pub unsafe extern "C" fn R_ShutdownCommandBuffers() {
    // kill the rendering thread
    if glConfig.smpActive != 0 {
        GLimp_WakeRenderer(null_mut());
        glConfig.smpActive = qfalse;
    }
}

/*
====================
R_IssueRenderCommands
====================
*/
#[no_mangle]
pub static mut c_blockedOnRender: c_int = 0;
#[no_mangle]
pub static mut c_blockedOnMain: c_int = 0;

#[no_mangle]
pub unsafe extern "C" fn R_IssueRenderCommands(runPerformanceCounters: qboolean) {
    let cmdList: *mut renderCommandList_t = addr_of_mut!((*backEndData[tr.smpFrame as usize]).commands);
    // add an end-of-list command
    ((*cmdList).cmds.as_mut_ptr().add((*cmdList).used as usize) as *mut c_int).write_unaligned(RC_END_OF_LIST as c_int);

    // clear it out, in case this is a sync and not a buffer flip
    (*cmdList).used = 0;

    if glConfig.smpActive != 0 {
        // if the render thread is not idle, wait for it
        if std::ptr::read_volatile(addr_of!(renderThreadActive)) != 0 {
            c_blockedOnRender = c_blockedOnRender.wrapping_add(1);
            if (*r_showSmp).integer != 0 {
                ri_printf!(PRINT_ALL, "R");
            }
        } else {
            c_blockedOnMain = c_blockedOnMain.wrapping_add(1);
            if (*r_showSmp).integer != 0 {
                ri_printf!(PRINT_ALL, ".");
            }
        }

        // sleep until the renderer has completed
        GLimp_FrontEndSleep();
    }

    // at this point, the back end thread is idle, so it is ok
    // to look at it's performance counters
    if runPerformanceCounters != 0 {
        R_PerformanceCounters();
    }

    // actually start the commands going
    if (*r_skipBackEnd).integer == 0 {
        // let it start on the new batch
        if glConfig.smpActive == 0 {
            RB_ExecuteRenderCommands((*cmdList).cmds.as_ptr() as *const c_void);
        } else {
            GLimp_WakeRenderer(cmdList as *mut c_void);
        }
    }
}

/*
====================
R_SyncRenderThread

Issue any pending commands and wait for them to complete.
After exiting, the render thread will have completed its work
and will remain idle and the main thread is free to issue
OpenGL calls until R_IssueRenderCommands is called.
====================
*/
#[no_mangle]
pub unsafe extern "C" fn R_SyncRenderThread() {
    if tr.registered == 0 {
        return;
    }
    R_IssueRenderCommands(qfalse);

    if glConfig.smpActive == 0 {
        return;
    }
    GLimp_FrontEndSleep();
}

// R_GetCommandBuffer pads relative to cmds, RB_ExecuteRenderCommands to an
// absolute address, so cmds must itself be pointer-aligned (backEndData is
// allocated on the hunk, which is).
const _: () = assert!(
    (std::mem::offset_of!(backEndData_t, commands) + std::mem::offset_of!(renderCommandList_t, cmds))
        % size_of::<*mut c_void>()
        == 0
);

/*
============
R_GetCommandBuffer

make sure there is enough command space, waiting on the
render thread if needed.
============
*/
#[no_mangle]
pub unsafe extern "C" fn R_GetCommandBuffer(mut bytes: c_int) -> *mut c_void {
    let cmdList: *mut renderCommandList_t = addr_of_mut!((*backEndData[tr.smpFrame as usize]).commands);
    // Keep every command aligned for its pointers; RB_ExecuteRenderCommands
    // skips the same padding. This relies on cmds itself being aligned.
    bytes = PAD(bytes as usize, size_of::<*mut c_void>()) as c_int;

    // always leave room for the end of list command
    if (*cmdList).used.wrapping_add(bytes).wrapping_add(4) > MAX_RENDER_COMMANDS {
        if bytes > MAX_RENDER_COMMANDS - 4 {
            ri_error!(ERR_FATAL, "R_GetCommandBuffer: bad size %i", bytes);
        }
        // if we run out of room, just start dropping commands
        return null_mut();
    }

    (*cmdList).used += bytes;

    (*cmdList).cmds.as_mut_ptr().add(((*cmdList).used - bytes) as usize) as *mut c_void
}

/*
=============
R_AddDrawSurfCmd

=============
*/
#[no_mangle]
pub unsafe extern "C" fn R_AddDrawSurfCmd(drawSurfs: *mut drawSurf_t, numDrawSurfs: c_int) {
    let cmd = R_GetCommandBuffer(size_of::<drawSurfsCommand_t>() as c_int) as *mut drawSurfsCommand_t;
    if cmd.is_null() {
        return;
    }
    (*cmd).commandId = RC_DRAW_SURFS as c_int;

    (*cmd).drawSurfs = drawSurfs;
    (*cmd).numDrawSurfs = numDrawSurfs;

    (*cmd).refdef = tr.refdef;
    (*cmd).viewParms = tr.viewParms;
}

/*
=============
RE_SetColor

Passing NULL will set the color to white
=============
*/
static mut colorWhite: [f32; 4] = [1.0, 1.0, 1.0, 1.0];

#[no_mangle]
pub unsafe extern "C" fn RE_SetColor(mut rgba: *const f32) {
    if tr.registered == 0 {
        return;
    }
    let cmd = R_GetCommandBuffer(size_of::<setColorCommand_t>() as c_int) as *mut setColorCommand_t;
    if cmd.is_null() {
        return;
    }
    (*cmd).commandId = RC_SET_COLOR as c_int;
    if rgba.is_null() {
        rgba = addr_of!(colorWhite) as *const f32;
    }

    (*cmd).color[0] = *rgba;
    (*cmd).color[1] = *rgba.add(1);
    (*cmd).color[2] = *rgba.add(2);
    (*cmd).color[3] = *rgba.add(3);
}

/*
=============
RE_StretchPic
=============
*/
#[no_mangle]
pub unsafe extern "C" fn RE_StretchPic(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    s1: f32,
    t1: f32,
    s2: f32,
    t2: f32,
    hShader: qhandle_t,
) {
    if tr.registered == 0 {
        return;
    }
    let cmd = R_GetCommandBuffer(size_of::<stretchPicCommand_t>() as c_int) as *mut stretchPicCommand_t;
    if cmd.is_null() {
        return;
    }
    (*cmd).commandId = RC_STRETCH_PIC as c_int;
    (*cmd).shader = R_GetShaderByHandle(hShader);
    (*cmd).x = x;
    (*cmd).y = y;
    (*cmd).w = w;
    (*cmd).h = h;
    (*cmd).s1 = s1;
    (*cmd).t1 = t1;
    (*cmd).s2 = s2;
    (*cmd).t2 = t2;
}

/*
====================
RE_BeginFrame

If running in stereo, RE_BeginFrame will be called twice
for each RE_EndFrame
====================
*/
#[no_mangle]
pub unsafe extern "C" fn RE_BeginFrame(stereoFrame: stereoFrame_t) {
    if tr.registered == 0 {
        return;
    }
    glState.finishCalled = qfalse;

    tr.frameCount = tr.frameCount.wrapping_add(1);
    tr.frameSceneNum = 0;

    //
    // do overdraw measurement
    //
    if (*r_measureOverdraw).integer != 0 {
        if glConfig.stencilBits < 4 {
            ri_printf!(
                PRINT_ALL,
                "Warning: not enough stencil bits to measure overdraw: %d\n",
                glConfig.stencilBits
            );
            ri!(Cvar_Set(cs!("r_measureOverdraw"), cs!("0")));
            (*r_measureOverdraw).modified = qfalse;
        } else if (*r_shadows).integer == 2 {
            ri_printf!(PRINT_ALL, "Warning: stencil shadows and overdraw measurement are mutually exclusive\n");
            ri!(Cvar_Set(cs!("r_measureOverdraw"), cs!("0")));
            (*r_measureOverdraw).modified = qfalse;
        } else {
            R_SyncRenderThread();
            qgl!(qglEnable(GL_STENCIL_TEST));
            qgl!(qglStencilMask(!0u32));
            qgl!(qglClearStencil(0));
            qgl!(qglStencilFunc(GL_ALWAYS, 0, !0u32));
            qgl!(qglStencilOp(GL_KEEP, GL_INCR, GL_INCR));
        }
        (*r_measureOverdraw).modified = qfalse;
    } else {
        // this is only reached if it was on and is now off
        if (*r_measureOverdraw).modified != 0 {
            R_SyncRenderThread();
            qgl!(qglDisable(GL_STENCIL_TEST));
        }
        (*r_measureOverdraw).modified = qfalse;
    }

    //
    // texturemode stuff
    //
    if (*r_textureMode).modified != 0 {
        R_SyncRenderThread();
        GL_TextureMode((*r_textureMode).string);
        (*r_textureMode).modified = qfalse;
    }

    //
    // gamma stuff
    //
    if (*r_gamma).modified != 0 {
        (*r_gamma).modified = qfalse;

        R_SyncRenderThread();
        R_SetColorMappings();
    }

    // check for errors
    if (*r_ignoreGLErrors).integer == 0 {
        R_SyncRenderThread();
        let err = qgl!(qglGetError());
        if err != GL_NO_ERROR {
            ri_error!(ERR_FATAL, "RE_BeginFrame() - glGetError() failed (0x%x)!\n", err);
        }
    }

    //
    // draw buffer stuff
    //
    let cmd = R_GetCommandBuffer(size_of::<drawBufferCommand_t>() as c_int) as *mut drawBufferCommand_t;
    if cmd.is_null() {
        return;
    }
    (*cmd).commandId = RC_DRAW_BUFFER as c_int;

    if glConfig.stereoEnabled != 0 {
        if stereoFrame == STEREO_LEFT {
            (*cmd).buffer = GL_BACK_LEFT as c_int;
        } else if stereoFrame == STEREO_RIGHT {
            (*cmd).buffer = GL_BACK_RIGHT as c_int;
        } else {
            ri_error!(ERR_FATAL, "RE_BeginFrame: Stereo is enabled, but stereoFrame was %i", stereoFrame);
        }
    } else {
        if stereoFrame != STEREO_CENTER {
            ri_error!(ERR_FATAL, "RE_BeginFrame: Stereo is disabled, but stereoFrame was %i", stereoFrame);
        }
        if Q_stricmp((*r_drawBuffer).string, cs!("GL_FRONT")) == 0 {
            (*cmd).buffer = GL_FRONT as c_int;
        } else {
            (*cmd).buffer = GL_BACK as c_int;
        }
    }
}

/*
=============
RE_EndFrame

Returns the number of msec spent in the back end
=============
*/
#[no_mangle]
pub unsafe extern "C" fn RE_EndFrame(frontEndMsec: *mut c_int, backEndMsec: *mut c_int) {
    if tr.registered == 0 {
        return;
    }
    let cmd = R_GetCommandBuffer(size_of::<swapBuffersCommand_t>() as c_int) as *mut swapBuffersCommand_t;
    if cmd.is_null() {
        return;
    }
    (*cmd).commandId = RC_SWAP_BUFFERS as c_int;

    R_IssueRenderCommands(qtrue);

    // use the other buffers next frame, because another CPU
    // may still be rendering into the current ones
    R_ToggleSmpFrame();

    if !frontEndMsec.is_null() {
        *frontEndMsec = tr.frontEndMsec;
    }
    tr.frontEndMsec = 0;
    if !backEndMsec.is_null() {
        *backEndMsec = backEnd.pc.msec;
    }
    backEnd.pc.msec = 0;
}

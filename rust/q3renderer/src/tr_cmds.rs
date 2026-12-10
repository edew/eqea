//! tr_cmds.c: the front end's render command queue (R_GetCommandBuffer and
//! the commands it fills: set color, stretch pic, draw surfs, draw buffer,
//! swap buffers), issuing it to the back end, and the r_speeds
//! performance counters. There is no render thread (r_smp is registered
//! for configs that set it, and does nothing).
//!
//! As patched in this tree (upstream-patches/renderer/04): every command
//! is padded to pointer alignment, and RB_ExecuteRenderCommands skips the
//! same padding.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
use crate::shared::*;
use crate::tr_main::Renderer;
use crate::tr_backend::{RB_ExecuteRenderCommands};
use crate::tr_image::{GL_TextureMode, R_SetColorMappings, R_SumOfUsedImages};
use crate::tr_init::{
    glConfig, glState, r_drawBuffer, r_gamma, r_ignoreGLErrors, r_measureOverdraw, r_shadows,
    r_skipBackEnd, r_speeds, r_textureMode,
};

use crate::tr_scene::R_ToggleSmpFrame;
use crate::tr_shader::R_GetShaderByHandle;
use q3shared::q_shared::Q_stricmp;

/*
=====================
R_PerformanceCounters
=====================
*/
pub(crate) unsafe fn R_PerformanceCounters(r: &mut Renderer) {
    if r_speeds.get().integer() == 0 {
        // clear the counters even if we aren't printing
        Com_Memset(addr_of_mut!(r.tr.pc) as *mut c_void, 0, size_of::<frontEndCounters_t>());
        Com_Memset(addr_of_mut!(r.backEnd.pc) as *mut c_void, 0, size_of::<backEndCounters_t>());
        return;
    }

    if r_speeds.get().integer() == 1 {
        ri_printf!(
            PRINT_ALL,
            "%i/%i shaders/surfs %i leafs %i verts %i/%i tris %.2f mtex %.2f dc\n",
            r.backEnd.pc.c_shaders,
            r.backEnd.pc.c_surfaces,
            r.tr.pc.c_leafs,
            r.backEnd.pc.c_vertexes,
            r.backEnd.pc.c_indexes / 3,
            r.backEnd.pc.c_totalIndexes / 3,
            (R_SumOfUsedImages(r) as f32 / 1000000.0f32) as f64,
            (r.backEnd.pc.c_overDraw / glConfig.vidWidth.wrapping_mul(glConfig.vidHeight) as f32) as f64
        );
    } else if r_speeds.get().integer() == 2 {
        ri_printf!(
            PRINT_ALL,
            "(patch) %i sin %i sclip  %i sout %i bin %i bclip %i bout\n",
            r.tr.pc.c_sphere_cull_patch_in,
            r.tr.pc.c_sphere_cull_patch_clip,
            r.tr.pc.c_sphere_cull_patch_out,
            r.tr.pc.c_box_cull_patch_in,
            r.tr.pc.c_box_cull_patch_clip,
            r.tr.pc.c_box_cull_patch_out
        );
        ri_printf!(
            PRINT_ALL,
            "(md3) %i sin %i sclip  %i sout %i bin %i bclip %i bout\n",
            r.tr.pc.c_sphere_cull_md3_in,
            r.tr.pc.c_sphere_cull_md3_clip,
            r.tr.pc.c_sphere_cull_md3_out,
            r.tr.pc.c_box_cull_md3_in,
            r.tr.pc.c_box_cull_md3_clip,
            r.tr.pc.c_box_cull_md3_out
        );
    } else if r_speeds.get().integer() == 3 {
        ri_printf!(PRINT_ALL, "viewcluster: %i\n", r.tr.viewCluster);
    } else if r_speeds.get().integer() == 4 {
        if r.backEnd.pc.c_dlightVertexes != 0 {
            ri_printf!(
                PRINT_ALL,
                "dlight srf:%i  culled:%i  verts:%i  tris:%i\n",
                r.tr.pc.c_dlightSurfaces,
                r.tr.pc.c_dlightSurfacesCulled,
                r.backEnd.pc.c_dlightVertexes,
                r.backEnd.pc.c_dlightIndexes / 3
            );
        }
    } else if r_speeds.get().integer() == 5 {
        ri_printf!(PRINT_ALL, "zFar: %.0f\n", r.tr.viewParms.zFar as f64);
    } else if r_speeds.get().integer() == 6 {
        ri_printf!(
            PRINT_ALL,
            "flare adds:%i tests:%i renders:%i\n",
            r.backEnd.pc.c_flareAdds,
            r.backEnd.pc.c_flareTests,
            r.backEnd.pc.c_flareRenders
        );
    }

    Com_Memset(addr_of_mut!(r.tr.pc) as *mut c_void, 0, size_of::<frontEndCounters_t>());
    Com_Memset(addr_of_mut!(r.backEnd.pc) as *mut c_void, 0, size_of::<backEndCounters_t>());
}

/*
====================
R_IssueRenderCommands
====================
*/
pub(crate) unsafe fn R_IssueRenderCommands(r: &mut Renderer, runPerformanceCounters: qboolean) {
    let cmdList: *mut renderCommandList_t = addr_of_mut!((*r.backEndData[0]).commands);
    // add an end-of-list command
    ((*cmdList).cmds.as_mut_ptr().add((*cmdList).used as usize) as *mut c_int).write_unaligned(RC_END_OF_LIST as c_int);

    // clear it out, in case this is a sync and not a buffer flip
    (*cmdList).used = 0;

    if runPerformanceCounters != 0 {
        R_PerformanceCounters(r);
    }

    // actually start the commands going
    if r_skipBackEnd.get().integer() == 0 {
        RB_ExecuteRenderCommands(r, (*cmdList).cmds.as_ptr() as *const c_void);
    }
}

/*
====================
R_SyncRenderThread

Issue any pending commands (there is no render thread to wait for).
====================
*/
pub(crate) unsafe fn R_SyncRenderThread(r: &mut Renderer) {
    if r.tr.registered == 0 {
        return;
    }
    R_IssueRenderCommands(r, qfalse);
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

make sure there is enough command space.
============
*/
pub(crate) unsafe fn R_GetCommandBuffer(r: &mut Renderer, mut bytes: c_int) -> *mut c_void {
    let cmdList: *mut renderCommandList_t = addr_of_mut!((*r.backEndData[0]).commands);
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
pub(crate) unsafe fn R_AddDrawSurfCmd(r: &mut Renderer, drawSurfs: *mut drawSurf_t, numDrawSurfs: c_int) {
    let cmd = R_GetCommandBuffer(r, size_of::<drawSurfsCommand_t>() as c_int) as *mut drawSurfsCommand_t;
    if cmd.is_null() {
        return;
    }
    (*cmd).commandId = RC_DRAW_SURFS as c_int;

    (*cmd).drawSurfs = drawSurfs;
    (*cmd).numDrawSurfs = numDrawSurfs;

    (*cmd).refdef = r.tr.refdef;
    (*cmd).viewParms = r.tr.viewParms;
}

/*
=============
RE_SetColor

Passing NULL will set the color to white
=============
*/
static colorWhite: [f32; 4] = [1.0, 1.0, 1.0, 1.0];

pub(crate) unsafe fn RE_SetColor(r: &mut Renderer, mut rgba: *const f32) {
    if r.tr.registered == 0 {
        return;
    }
    let cmd = R_GetCommandBuffer(r, size_of::<setColorCommand_t>() as c_int) as *mut setColorCommand_t;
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
pub(crate) unsafe fn RE_StretchPic(
    r: &mut Renderer,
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
    if r.tr.registered == 0 {
        return;
    }
    let cmd = R_GetCommandBuffer(r, size_of::<stretchPicCommand_t>() as c_int) as *mut stretchPicCommand_t;
    if cmd.is_null() {
        return;
    }
    (*cmd).commandId = RC_STRETCH_PIC as c_int;
    (*cmd).shader = R_GetShaderByHandle(r, hShader);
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
pub(crate) unsafe fn RE_BeginFrame(r: &mut Renderer, stereoFrame: stereoFrame_t) {
    if r.tr.registered == 0 {
        return;
    }
    glState.finishCalled = qfalse;

    r.tr.frameCount = r.tr.frameCount.wrapping_add(1);
    r.tr.frameSceneNum = 0;

    //
    // do overdraw measurement
    //
    if r_measureOverdraw.get().integer() != 0 {
        if glConfig.stencilBits < 4 {
            ri_printf!(
                PRINT_ALL,
                "Warning: not enough stencil bits to measure overdraw: %d\n",
                glConfig.stencilBits
            );
            ri!(Cvar_Set(cs!("r_measureOverdraw"), cs!("0")));
            r_measureOverdraw.get().set_modified(false);
        } else if r_shadows.get().integer() == 2 {
            ri_printf!(PRINT_ALL, "Warning: stencil shadows and overdraw measurement are mutually exclusive\n");
            ri!(Cvar_Set(cs!("r_measureOverdraw"), cs!("0")));
            r_measureOverdraw.get().set_modified(false);
        } else {
            R_SyncRenderThread(r);
            qgl().Enable(GL_STENCIL_TEST);
            qgl().StencilMask(!0u32);
            qgl().ClearStencil(0);
            qgl().StencilFunc(GL_ALWAYS, 0, !0u32);
            qgl().StencilOp(GL_KEEP, GL_INCR, GL_INCR);
        }
        r_measureOverdraw.get().set_modified(false);
    } else {
        // this is only reached if it was on and is now off
        if r_measureOverdraw.get().modified() {
            R_SyncRenderThread(r);
            qgl().Disable(GL_STENCIL_TEST);
        }
        r_measureOverdraw.get().set_modified(false);
    }

    //
    // texturemode stuff
    //
    if r_textureMode.get().modified() {
        R_SyncRenderThread(r);
        GL_TextureMode(r, r_textureMode.get().string_ptr());
        r_textureMode.get().set_modified(false);
    }

    //
    // gamma stuff
    //
    if r_gamma.get().modified() {
        r_gamma.get().set_modified(false);

        R_SyncRenderThread(r);
        R_SetColorMappings(r);
    }

    // check for errors
    if r_ignoreGLErrors.get().integer() == 0 {
        R_SyncRenderThread(r);
        let err = qgl().GetError();
        if err != GL_NO_ERROR {
            ri_error!(ERR_FATAL, "RE_BeginFrame() - glGetError() failed (0x%x)!\n", err);
        }
    }

    //
    // draw buffer stuff
    //
    let cmd = R_GetCommandBuffer(r, size_of::<drawBufferCommand_t>() as c_int) as *mut drawBufferCommand_t;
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
        if Q_stricmp(r_drawBuffer.get().string_ptr(), cs!("GL_FRONT")) == 0 {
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
pub(crate) unsafe fn RE_EndFrame(r: &mut Renderer, frontEndMsec: *mut c_int, backEndMsec: *mut c_int) {
    if r.tr.registered == 0 {
        return;
    }
    let cmd = R_GetCommandBuffer(r, size_of::<swapBuffersCommand_t>() as c_int) as *mut swapBuffersCommand_t;
    if cmd.is_null() {
        return;
    }
    (*cmd).commandId = RC_SWAP_BUFFERS as c_int;

    R_IssueRenderCommands(r, qtrue);

    R_ToggleSmpFrame(r);

    if !frontEndMsec.is_null() {
        *frontEndMsec = r.tr.frontEndMsec;
    }
    r.tr.frontEndMsec = 0;
    if !backEndMsec.is_null() {
        *backEndMsec = r.backEnd.pc.msec;
    }
    r.backEnd.pc.msec = 0;
}

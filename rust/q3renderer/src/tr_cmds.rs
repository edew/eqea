//! tr_cmds.c: the front end's render command queue (R_GetCommandBuffer and
//! the commands it fills: set color, stretch pic, draw surfs, draw buffer,
//! swap buffers), issuing it to the back end, and the r_speeds
//! performance counters. There is no render thread (r_smp is registered
//! for configs that set it, and does nothing).
//!
//! The commands are `RenderCmd` values in a Vec. `used` counts the bytes the
//! C's structs took (each padded to pointer alignment, as this fork pads
//! them), so a frame overflows at the same point.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
use crate::shared::*;
use crate::tr_backend::{RB_ExecuteRenderCommands, RB_SkipRenderCommands};
use crate::tr_image::{GL_TextureMode, R_SetColorMappings, R_SumOfUsedImages};
use crate::tr_init::{
    r_gamma, r_measureOverdraw, r_shadows, r_skipBackEnd, r_speeds, r_textureMode,
};
use crate::tr_main::Renderer;

use crate::tr_scene::R_ToggleSmpFrame;
use crate::tr_shader::R_GetShaderByHandle;

/*
=====================
R_PerformanceCounters
=====================
*/
pub(crate) fn R_PerformanceCounters(r: &mut Renderer) {
    if r_speeds.get().integer() == 0 {
        // clear the counters even if we aren't printing
        r.tr.pc = frontEndCounters_t::default();
        r.backEnd.pc = backEndCounters_t::default();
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
            (r.backEnd.pc.c_overDraw / r.glConfig.vidWidth.wrapping_mul(r.glConfig.vidHeight) as f32) as f64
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
    }

    r.tr.pc = frontEndCounters_t::default();
    r.backEnd.pc = backEndCounters_t::default();
}

/*
====================
R_IssueRenderCommands
====================
*/
pub(crate) fn R_IssueRenderCommands(r: &mut Renderer, runPerformanceCounters: qboolean) {
    // clear it out, in case this is a sync and not a buffer flip
    let mut cmds = std::mem::take(&mut r.backEndData.commands.cmds);
    r.backEndData.commands.used = 0;

    if runPerformanceCounters != 0 {
        R_PerformanceCounters(r);
    }

    // actually start the commands going. A replay catching up to the time it
    // goes live at draws nothing: nothing is seen of the frames before, and
    // the front end has done all it does. (A shader that plays a cinematic
    // asks the engine for its frame when it is drawn, so there every frame
    // is drawn.) What is asked for is a picture, of the frame before: that
    // is drawn, and then the frame that asks.
    if r_skipBackEnd.get().integer() == 0 {
        let catching_up = q3shared::CATCHING_UP.load(std::sync::atomic::Ordering::Relaxed) && !r.shaders.video_maps;
        if !catching_up {
            r.lookbehind.last = None;
            RB_ExecuteRenderCommands(r, &cmds);
        } else if cmds.iter().any(|c| matches!(c, RenderCmd::Screenshot { .. })) {
            if let Some(mut last) = r.lookbehind.last.take() {
                // (the engine's clock is not read again: the journal has no reads for this)
                std::mem::swap(&mut r.backEndData, &mut last.0);
                r.lookbehind.drawing = true;
                r.lookbehind.times.reverse();
                RB_ExecuteRenderCommands(r, &last.1);
                r.lookbehind.drawing = false;
                r.lookbehind.times.clear();
                std::mem::swap(&mut r.backEndData, &mut last.0);
            }
            RB_ExecuteRenderCommands(r, &cmds);
        } else {
            let times = RB_SkipRenderCommands(r, &cmds);
            if cmds.iter().any(|c| matches!(c, RenderCmd::SwapBuffers)) {
                r.lookbehind.times = times;
                match r.lookbehind.last.as_mut() {
                    Some(last) => {
                        last.0.clone_from(&r.backEndData);
                        last.1.clone_from(&cmds);
                    }
                    None => r.lookbehind.last = Some(Box::new((r.backEndData.clone(), cmds.clone()))),
                }
            }
        }
    }
    cmds.clear();
    r.backEndData.commands.cmds = cmds;
}

/*
====================
R_SyncRenderThread

Issue any pending commands (there is no render thread to wait for).
====================
*/
pub(crate) fn R_SyncRenderThread(r: &mut Renderer) {
    if r.tr.registered == 0 {
        return;
    }
    R_IssueRenderCommands(r, qfalse);
}

/// The size in bytes of the C's struct for `cmd` (tr_local.h's
/// `*Command_t`, x86-64), padded to pointer alignment.
fn command_size(cmd: &RenderCmd) -> c_int {
    match cmd {
        RenderCmd::SetColor(_) => 24,
        RenderCmd::StretchPic { .. } => 48,
        RenderCmd::DrawSurfs { .. } => 960,
        RenderCmd::DrawBuffer => 8,
        RenderCmd::SwapBuffers => 8,
        RenderCmd::Screenshot { .. } => 40,
    }
}

/*
============
R_AddCommand (the C's R_GetCommandBuffer and the fill-in after it)

Queues `cmd`; if there is not enough command space, drops it and returns
false (the C's NULL).
============
*/
pub(crate) fn R_AddCommand(r: &mut Renderer, cmd: RenderCmd) -> bool {
    let cmdList = &mut r.backEndData.commands;
    let bytes = command_size(&cmd);

    // always leave room for the end of list command
    if cmdList.used.wrapping_add(bytes).wrapping_add(4) > MAX_RENDER_COMMANDS {
        // if we run out of room, just start dropping commands
        return false;
    }

    cmdList.used += bytes;
    cmdList.cmds.push(cmd);
    true
}

/*
=============
R_AddDrawSurfCmd

queues the draw surfaces `backEndData.drawSurfs[first..first + numDrawSurfs]`
=============
*/
pub(crate) fn R_AddDrawSurfCmd(r: &mut Renderer, first: usize, numDrawSurfs: c_int) {
    let cmd = RenderCmd::DrawSurfs { refdef: r.tr.refdef, viewParms: r.tr.viewParms, first, num: numDrawSurfs };
    R_AddCommand(r, cmd);
}

/*
=============
RE_SetColor

Passing NULL will set the color to white
=============
*/
pub(crate) fn RE_SetColor(r: &mut Renderer, rgba: Option<&vec4_t>) {
    if r.tr.registered == 0 {
        return;
    }
    let rgba = rgba.copied().unwrap_or([1.0, 1.0, 1.0, 1.0]);
    R_AddCommand(r, RenderCmd::SetColor(rgba));
}

/*
=============
RE_StretchPic
=============
*/
pub(crate) fn RE_StretchPic(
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
    let shader = R_GetShaderByHandle(r, hShader);
    R_AddCommand(r, RenderCmd::StretchPic { shader, x, y, w, h, s1, t1, s2, t2 });
}

/*
====================
RE_BeginFrame

stereoFrame is always STEREO_CENTER: glConfig.stereoEnabled is never set
====================
*/
pub(crate) fn RE_BeginFrame(r: &mut Renderer, _stereoFrame: stereoFrame_t) {
    if r.tr.registered == 0 {
        return;
    }
    r.glState.finishCalled = qfalse;

    r.tr.frameCount = r.tr.frameCount.wrapping_add(1);
    r.tr.frameSceneNum = 0;

    //
    // do overdraw measurement
    //
    if r_measureOverdraw.get().integer() != 0 {
        if r_shadows.get().integer() == 2 {
            ri_printf!(PRINT_ALL, "Warning: stencil shadows and overdraw measurement are mutually exclusive\n");
            ri!(Cvar_Set(c"r_measureOverdraw", Some(c"0")));
            r_measureOverdraw.get().set_modified(false);
        } else {
            R_SyncRenderThread(r);
            let g = &mut r.glState.gl;
            g.stencil_test = true;
            g.stencil_write_mask = !0;
            (g.stencil_func, g.stencil_ref, g.stencil_value_mask) = (CompareFunction::Always, 0, !0);
            g.stencil_ops = (StencilOperation::Keep, StencilOperation::IncrementClamp, StencilOperation::IncrementClamp);
        }
        r_measureOverdraw.get().set_modified(false);
    } else {
        // this is only reached if it was on and is now off
        if r_measureOverdraw.get().modified() {
            R_SyncRenderThread(r);
            r.glState.gl.stencil_test = false;
        }
        r_measureOverdraw.get().set_modified(false);
    }

    //
    // texturemode stuff
    //
    if r_textureMode.get().modified() {
        R_SyncRenderThread(r);
        GL_TextureMode(r, &r_textureMode.get().string());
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

    //
    // draw buffer stuff
    //
    R_AddCommand(r, RenderCmd::DrawBuffer);
}

/*
=============
RE_EndFrame

Returns the number of msec spent in the back end
=============
*/
pub(crate) fn RE_EndFrame(r: &mut Renderer, frontEndMsec: Option<&mut c_int>, backEndMsec: Option<&mut c_int>) {
    if r.tr.registered == 0 {
        return;
    }
    if !R_AddCommand(r, RenderCmd::SwapBuffers) {
        return;
    }

    R_IssueRenderCommands(r, qtrue);

    R_ToggleSmpFrame(r);

    if let Some(m) = frontEndMsec {
        *m = r.tr.frontEndMsec;
    }
    r.tr.frontEndMsec = 0;
    if let Some(m) = backEndMsec {
        *m = r.backEnd.pc.msec;
    }
    r.backEnd.pc.msec = 0;
}

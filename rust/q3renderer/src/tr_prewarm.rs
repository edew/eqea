//! Pipelines built at map load: the ones the loaded shaders will draw with,
//! made when registration ends, so no frame waits for the driver to
//! compile one.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
use crate::draw::draw_state;
use crate::shared::*;

/// Make the pipelines the loaded shaders draw with (their stages, in each
/// face culling a draw can have), the dynamic lights' and the fog's, and
/// the 2D pictures', so that none is made while a frame is being drawn
pub(crate) fn prepare_pipelines(r: &mut Renderer) {
    use crate::tr_backend::GL_State;
    let saved = (r.glState.gl, r.glState.glStateBits);
    let mut states: Vec<(c_ulong, bool, bool)> = Vec::new();
    for sh in &r.tr.shaders {
        for stage in sh.stages.iter() {
            let polygon_offset = sh.polygonOffset != 0;
            // cull types: two sided, or one side of a face (a mirror flips it)
            let culls = if sh.cullType == CT_TWO_SIDED { &[false][..] } else { &[true][..] };
            for &cull in culls {
                states.push((stage.stateBits as c_ulong, cull, polygon_offset));
            }
        }
    }
    // dynamic lights, fog and the 2D pictures
    for bits in [
        GLS_SRCBLEND_ONE | GLS_DSTBLEND_ONE | GLS_DEPTHFUNC_EQUAL,
        GLS_SRCBLEND_DST_COLOR | GLS_DSTBLEND_ONE | GLS_DEPTHFUNC_EQUAL,
        GLS_DEFAULT | GLS_DEPTHFUNC_EQUAL,
        GLS_SRCBLEND_SRC_ALPHA | GLS_DSTBLEND_ONE_MINUS_SRC_ALPHA,
        GLS_SRCBLEND_SRC_ALPHA | GLS_DSTBLEND_ONE_MINUS_SRC_ALPHA | GLS_DEPTHTEST_DISABLE,
        GLS_DEFAULT,
    ] {
        states.push((bits as c_ulong, true, false));
        states.push((bits as c_ulong, false, false));
    }
    states.sort_unstable();
    states.dedup();
    let before = std::time::Instant::now();
    for (bits, cull, offset) in states {
        for face in if cull { &[Face::Front, Face::Back][..] } else { &[Face::Back][..] } {
            // every field the bits set is set: they differ from all
            r.glState.glStateBits = !bits;
            GL_State(r, bits);
            let g = &mut r.glState.gl;
            g.cull = cull;
            g.cull_face = *face;
            g.offset_fill = offset;
            if offset {
                g.offset = (crate::tr_init::r_offsetFactor.get().value(), crate::tr_init::r_offsetUnits.get().value());
            }
            q3vk::prepare(&draw_state(g, false));
        }
    }
    (r.glState.gl, r.glState.glStateBits) = (saved.0, saved.1);
    ri_printf!(PRINT_DEVELOPER, "prepared the pipelines in %d ms\n", before.elapsed().as_millis() as c_int);
}

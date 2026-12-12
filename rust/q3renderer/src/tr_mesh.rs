//! tr_mesh.c: triangle (md3) model surfaces — culling, LOD selection, fog
//! volume, and adding each surface with its shader.
//!
//! Found in the C:
//! - R_AddMD3Surfaces with RF_WRAP_FRAMES takes `frame % numFrames`;
//!   R_LoadMD3 refuses models without frames, so numFrames is never 0
//!   here, but the port skips the wrap rather than divide by zero.
//! - R_AddMD3Surfaces indexes a surface's shader list with
//!   `skinNum % numShaders`, which is negative for a negative skinNum, and
//!   then indexes tr.shaders with whatever it read before the list. The
//!   port stops there and uses tr.defaultShader.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
use crate::shared::*;
use crate::tr_init::{r_lodbias, r_lodscale, r_shadows};
use crate::tr_light::R_SetupEntityLighting;
use crate::tr_main::{R_AddDrawSurf, R_CullLocalBox, R_CullLocalPointAndRadius};
use crate::tr_shader::R_GetShaderByHandle;
use q3shared::q_math::RadiusFromBounds;

/// C `strcmp(a, b) == 0` on two char arrays
fn cstr_eq(a: &[c_char], b: &[c_char]) -> bool {
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (a.get(i).copied().unwrap_or(0), b.get(i).copied().unwrap_or(0));
        if x != y {
            return false;
        }
        if x == 0 {
            return true;
        }
    }
    true
}

fn ProjectRadius(r: &Renderer, radius: f32, location: &vec3_t) -> f32 {
    let mut p = [0f32; 3];
    let mut projected = [0f32; 4];

    let c = DotProduct(&r.tr.viewParms.or.axis[0], &r.tr.viewParms.or.origin);
    let dist = DotProduct(&r.tr.viewParms.or.axis[0], location) - c;

    if dist <= 0.0 {
        return 0.0;
    }

    p[0] = 0.0;
    p[1] = (radius as f64).abs() as f32;
    p[2] = -dist;

    let m = &r.tr.viewParms.projectionMatrix;
    projected[0] = p[0] * m[0] + p[1] * m[4] + p[2] * m[8] + m[12];

    projected[1] = p[0] * m[1] + p[1] * m[5] + p[2] * m[9] + m[13];

    projected[2] = p[0] * m[2] + p[1] * m[6] + p[2] * m[10] + m[14];

    projected[3] = p[0] * m[3] + p[1] * m[7] + p[2] * m[11] + m[15];

    let mut pr = projected[1] / projected[3];

    if pr > 1.0f32 {
        pr = 1.0f32;
    }

    pr
}

fn R_CullModel(r: &mut Renderer, md3: &Md3Model, ent: EntIdx) -> c_int {
    let mut bounds = [[0f32; 3]; 2];
    let e = r.ent(ent).e;

    // compute frame pointers
    let newFrame = md3.frames[e.frame as usize];
    let oldFrame = md3.frames[e.oldframe as usize];

    // cull bounding sphere ONLY if this is not an upscaled entity
    if e.nonNormalizedAxes == 0 {
        if e.frame == e.oldframe {
            match R_CullLocalPointAndRadius(r, &newFrame.localOrigin, newFrame.radius) {
                CULL_OUT => {
                    r.tr.pc.c_sphere_cull_md3_out += 1;
                    return CULL_OUT;
                }

                CULL_IN => {
                    r.tr.pc.c_sphere_cull_md3_in += 1;
                    return CULL_IN;
                }

                CULL_CLIP => {
                    r.tr.pc.c_sphere_cull_md3_clip += 1;
                }
                _ => {}
            }
        } else {
            let sphereCullB: c_int;

            let sphereCull = R_CullLocalPointAndRadius(r, &newFrame.localOrigin, newFrame.radius);
            if e.frame == e.oldframe {
                sphereCullB = sphereCull;
            } else {
                sphereCullB = R_CullLocalPointAndRadius(r, &oldFrame.localOrigin, oldFrame.radius);
            }

            if sphereCull == sphereCullB {
                if sphereCull == CULL_OUT {
                    r.tr.pc.c_sphere_cull_md3_out += 1;
                    return CULL_OUT;
                } else if sphereCull == CULL_IN {
                    r.tr.pc.c_sphere_cull_md3_in += 1;
                    return CULL_IN;
                } else {
                    r.tr.pc.c_sphere_cull_md3_clip += 1;
                }
            }
        }
    }

    // calculate a bounding box in the current coordinate system
    for i in 0..3 {
        bounds[0][i] =
            if oldFrame.bounds[0][i] < newFrame.bounds[0][i] { oldFrame.bounds[0][i] } else { newFrame.bounds[0][i] };
        bounds[1][i] =
            if oldFrame.bounds[1][i] > newFrame.bounds[1][i] { oldFrame.bounds[1][i] } else { newFrame.bounds[1][i] };
    }

    match R_CullLocalBox(r, &bounds) {
        CULL_IN => {
            r.tr.pc.c_box_cull_md3_in += 1;
            CULL_IN
        }
        CULL_CLIP => {
            r.tr.pc.c_box_cull_md3_clip += 1;
            CULL_CLIP
        }
        _ => {
            r.tr.pc.c_box_cull_md3_out += 1;
            CULL_OUT
        }
    }
}

pub(crate) fn R_ComputeLOD(r: &mut Renderer, ent: EntIdx) -> c_int {
    let radius: f32;
    let mut flod: f32;
    let mut lodscale: f32;
    let projectedRadius: f32;
    let mut lod: c_int;
    let model = &r.tr.models[r.tr.currentModel.unwrap()];
    let numLods = model.numLods;
    let e = &r.ent(ent).e;

    if numLods < 2 {
        // model has only 1 LOD level, skip computations and bias
        lod = 0;
    } else {
        // multiple LODs exist, so compute projected bounding sphere
        // and use that as a criteria for selecting LOD

        let frame = &model.md3[0].as_ref().unwrap().frames[e.frame as usize];

        radius = RadiusFromBounds(&frame.bounds[0], &frame.bounds[1]);

        projectedRadius = ProjectRadius(r, radius, &e.origin);
        if projectedRadius != 0.0 {
            lodscale = r_lodscale.get().value();
            if lodscale > 20.0 {
                lodscale = 20.0;
            }
            flod = 1.0f32 - projectedRadius * lodscale;
        } else {
            // object intersects near view plane, e.g. view weapon
            flod = 0.0;
        }

        flod *= numLods as f32;
        lod = myftol(flod);

        if lod < 0 {
            lod = 0;
        } else if lod >= numLods {
            lod = numLods - 1;
        }
    }

    lod = lod.wrapping_add(r_lodbias.get().integer());

    if lod >= numLods {
        lod = numLods - 1;
    }
    if lod < 0 {
        lod = 0;
    }

    lod
}

pub(crate) fn R_ComputeFogNum(r: &Renderer, md3: &Md3Model, ent: EntIdx) -> c_int {
    let mut localOrigin = [0f32; 3];

    if r.tr.refdef.rdflags & RDF_NOWORLDMODEL != 0 {
        return 0;
    }
    // (the C dereferences tr.world here)
    let Some(world) = r.tr.world.as_ref() else { return 0 };

    // FIXME: non-normalized axis issues
    let e = &r.ent(ent).e;
    let md3Frame = &md3.frames[e.frame as usize];
    VectorAdd(&e.origin, &md3Frame.localOrigin, &mut localOrigin);
    for i in 1..(world.fogs.len() as c_int) {
        let fog = &world.fogs[i as usize];
        let mut j = 0;
        while j < 3 {
            if localOrigin[j] - md3Frame.radius >= fog.bounds[1][j] {
                break;
            }
            if localOrigin[j] + md3Frame.radius <= fog.bounds[0][j] {
                break;
            }
            j += 1;
        }
        if j == 3 {
            return i;
        }
    }

    0
}

pub(crate) fn R_AddMD3Surfaces(r: &mut Renderer, ent: EntIdx) {
    let mut shader: ShaderId;
    let mid = r.tr.currentModel.unwrap();

    // don't add third_person objects if not in a portal
    let personalModel = (r.ent(ent).e.renderfx & RF_THIRD_PERSON) != 0 && r.tr.viewParms.isPortal == 0;

    let numFrames = r.tr.models[mid].md3[0].as_ref().unwrap().header.numFrames;
    if r.ent(ent).e.renderfx & RF_WRAP_FRAMES != 0 && numFrames != 0 {
        let e = &mut r.ent_mut(ent).e;
        e.frame = e.frame.wrapping_rem(numFrames);
        e.oldframe = e.oldframe.wrapping_rem(numFrames);
    }

    //
    // Validate the frames so there is no chance of a crash.
    // This will write directly into the entity structure, so
    // when the surfaces are rendered, they don't need to be
    // range checked again.
    //
    {
        let e = r.ent(ent).e;
        if e.frame >= numFrames || e.frame < 0 || e.oldframe >= numFrames || e.oldframe < 0 {
            ri_printf!(
                PRINT_DEVELOPER,
                "R_AddMD3Surfaces: no such frame %d to %d for '%s'\n",
                e.oldframe,
                e.frame,
                r.tr.models[mid].name.as_ptr()
            );
            let e = &mut r.ent_mut(ent).e;
            e.frame = 0;
            e.oldframe = 0;
        }
    }

    //
    // compute LOD
    //
    let lod = R_ComputeLOD(r, ent);

    let header = r.tr.models[mid].md3[lod as usize].clone().unwrap();

    //
    // cull the entire model if merged bounding box of both frames
    // is outside the view frustum.
    //
    let cull = R_CullModel(r, &header, ent);
    if cull == CULL_OUT {
        return;
    }

    //
    // set up lighting now that we know we aren't culled
    //
    if !personalModel || r_shadows.get().integer() > 1 {
        let refdef = r.tr.refdef;
        R_SetupEntityLighting(r, &refdef, ent);
    }

    //
    // see if we are in a fog volume
    //
    let fogNum = R_ComputeFogNum(r, &header, ent);

    //
    // draw all surfaces
    //
    let e = r.ent(ent).e;
    for (si, surface) in header.surfaces.iter().enumerate() {
        if e.customShader != 0 {
            shader = R_GetShaderByHandle(r, e.customShader);
        } else if e.customSkin > 0 && (e.customSkin as usize) < r.tr.skins.len() {
            let skin = &r.tr.skins[e.customSkin as usize];

            // match the surface name to something in the skin file
            shader = r.tr.defaultShader;
            for j in 0..skin.surfaces.len() {
                // the names have both been lowercased
                if cstr_eq(&skin.surfaces[j].name, &surface.header.name) {
                    shader = skin.surfaces[j].shader;
                    break;
                }
            }
            if shader == r.tr.defaultShader {
                ri_printf!(
                    PRINT_DEVELOPER,
                    "WARNING: no shader for surface %s in skin %s\n",
                    surface.header.name.as_ptr(),
                    skin.name.as_ptr()
                );
            } else if r.tr.shaders[shader].defaultShader != 0 {
                ri_printf!(
                    PRINT_DEVELOPER,
                    "WARNING: shader %s in skin %s not found\n",
                    r.tr.shaders[shader].name.as_ptr(),
                    skin.name.as_ptr()
                );
            }
        } else if surface.header.numShaders <= 0 {
            shader = r.tr.defaultShader;
        } else {
            let k = e.skinNum.wrapping_rem(surface.header.numShaders);
            if k < 0 {
                // the C reads before the shader list (see the module doc)
                shader = r.tr.defaultShader;
            } else {
                shader = surface.shaders[k as usize].shaderIndex as usize;
            }
        }

        let surf = SurfRef::Md3 { model: mid, lod: lod as u8, surf: si as u16 };

        // we will add shadows even if the main object isn't visible in the view

        // stencil shadows can't do personal models unless I polyhedron clip
        if !personalModel
            && r_shadows.get().integer() == 2
            && fogNum == 0
            && (e.renderfx & (RF_NOSHADOW | RF_DEPTHHACK)) == 0
            && r.tr.shaders[shader].sort == SS_OPAQUE as f32
        {
            R_AddDrawSurf(r, surf, r.tr.shadowShader, 0, qfalse as c_int);
        }

        // projection shadows work fine with personal models
        if r_shadows.get().integer() == 3
            && fogNum == 0
            && (e.renderfx & RF_SHADOW_PLANE) != 0
            && r.tr.shaders[shader].sort == SS_OPAQUE as f32
        {
            R_AddDrawSurf(r, surf, r.tr.projectionShadowShader, 0, qfalse as c_int);
        }

        // don't add third_person objects if not viewing through a portal
        if !personalModel {
            R_AddDrawSurf(r, surf, shader, fogNum, qfalse as c_int);
        }
    }
}

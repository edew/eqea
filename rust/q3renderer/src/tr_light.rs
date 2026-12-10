//! tr_light.c: dynamic light transforms and bmodel dlight masks, and
//! entity lighting from the light grid (R_SetupEntityLighting,
//! R_LightForPoint).
//!
//! Found in the C:
//! - R_SetupEntityLightingGrid clamps each grid coordinate to
//!   `lightGridBounds - 1` and then reads the next cell along every axis
//!   for the trilinear filter, so a point in the top layer of the grid
//!   (or beyond it) reads up to one row/layer past the end of
//!   lightGridData. The port stops at the bound: a sample whose 8 bytes
//!   are not all inside the grid is skipped, as a sample in a wall is.
//!   Samples past the end of an x row that land inside the grid (the next
//!   row's first cell) are read as the C reads them.
//! - R_LightForPoint dereferences tr.world without checking it (with no
//!   world loaded the C crashes); the port returns qfalse.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
use crate::shared::*;
use crate::tr_init::{r_ambientScale, r_debugLight, r_directedScale};
use crate::tr_main::Renderer;

use q3shared::q_math::{VectorNormalize, VectorNormalize2};

const DLIGHT_AT_RADIUS: c_int = 16;
// at the edge of a dlight's influence, this amount of light will be added

const DLIGHT_MINIMUM_RADIUS: c_int = 16;
// never calculate a range less than this to prevent huge light numbers

/// R_TransformDlights: transforms the origins of an array of dlights. Used
/// by both the front end (for DlightBmodel) and the back end (before doing
/// the lighting calculation)
pub(crate) unsafe fn R_TransformDlights(count: c_int, mut dl: *mut dlight_t, or: *mut orientationr_t) {
    let mut temp = [0f32; 3];

    for _ in 0..count {
        VectorSubtract(&(*dl).origin, &(*or).origin, &mut temp);
        (*dl).transformed[0] = DotProduct(&temp, &(*or).axis[0]);
        (*dl).transformed[1] = DotProduct(&temp, &(*or).axis[1]);
        (*dl).transformed[2] = DotProduct(&temp, &(*or).axis[2]);
        dl = dl.add(1);
    }
}

/// R_DlightBmodel: determine which dynamic lights may effect this bmodel
pub(crate) unsafe fn R_DlightBmodel(r: &mut Renderer, bmodel: *mut bmodel_t) {
    // transform all the lights
    R_TransformDlights(r.tr.refdef.num_dlights, r.tr.refdef.dlights, addr_of_mut!(r.tr.or));

    let mut mask: c_int = 0;
    for i in 0..r.tr.refdef.num_dlights {
        let dl = r.tr.refdef.dlights.offset(i as isize);

        // see if the point is close enough to the bounds to matter
        let mut j = 0;
        while j < 3 {
            if (*dl).transformed[j] - (*bmodel).bounds[1][j] > (*dl).radius {
                break;
            }
            if (*bmodel).bounds[0][j] - (*dl).transformed[j] > (*dl).radius {
                break;
            }
            j += 1;
        }
        if j < 3 {
            continue;
        }

        // we need to check this light
        mask |= 1 << i;
    }

    (*r.tr.currentEntity).needDlights = (mask != 0) as qboolean;

    // set the dlight bits in all the surfaces
    for i in 0..(*bmodel).numSurfaces {
        let surf = (*bmodel).firstSurface.offset(i as isize);

        if *(*surf).data == SF_FACE {
            (*((*surf).data as *mut srfSurfaceFace_t)).dlightBits[0] = mask;
        } else if *(*surf).data == SF_GRID {
            (*((*surf).data as *mut srfGridMesh_t)).dlightBits[0] = mask;
        } else if *(*surf).data == SF_TRIANGLES {
            (*((*surf).data as *mut srfTriangles_t)).dlightBits[0] = mask;
        }
    }
}

/*
=============================================================================

LIGHT SAMPLING

=============================================================================
*/

unsafe fn R_SetupEntityLightingGrid(r: &mut Renderer, ent: *mut trRefEntity_t) {
    let mut lightOrigin = [0f32; 3];
    let mut pos = [0 as c_int; 3];
    let mut frac = [0f32; 3];
    let mut gridStep = [0 as c_int; 3];
    let mut direction = [0f32; 3];
    let mut totalFactor: f32;
    let world = r.tr.world;

    if (*ent).e.renderfx & RF_LIGHTING_ORIGIN != 0 {
        // seperate lightOrigins are needed so an object that is
        // sinking into the ground can still be lit, and so
        // multi-part models can be lit identically
        VectorCopy(&(*ent).e.lightingOrigin, &mut lightOrigin);
    } else {
        VectorCopy(&(*ent).e.origin, &mut lightOrigin);
    }

    VectorSubtract(lightOrigin.as_mut_ptr(), &(*world).lightGridOrigin, lightOrigin.as_mut_ptr());
    for i in 0..3 {
        let v = lightOrigin[i] * (*world).lightGridInverseSize[i];
        pos[i] = c_dtoi((v as f64).floor());
        frac[i] = v - pos[i] as f32;
        if pos[i] < 0 {
            pos[i] = 0;
        } else if pos[i] >= (*world).lightGridBounds[i] - 1 {
            pos[i] = (*world).lightGridBounds[i] - 1;
        }
    }

    VectorClear(&mut (*ent).ambientLight);
    VectorClear(&mut (*ent).directedLight);
    VectorClear(&mut direction);

    // assert( tr.world->lightGridData ): compiled out (NDEBUG)

    // trilerp the light value
    let b = &(*world).lightGridBounds;
    gridStep[0] = 8;
    gridStep[1] = 8i32.wrapping_mul(b[0]);
    gridStep[2] = 8i32.wrapping_mul(b[0]).wrapping_mul(b[1]);
    let gridOffset = pos[0]
        .wrapping_mul(gridStep[0])
        .wrapping_add(pos[1].wrapping_mul(gridStep[1]))
        .wrapping_add(pos[2].wrapping_mul(gridStep[2])) as isize;
    // the grid's size in bytes (R_LoadLightGrid checks the lump against it)
    let gridSize = 8isize * b[0] as isize * b[1] as isize * b[2] as isize;

    totalFactor = 0.0;
    for i in 0..8 {
        let mut factor: f32;
        let mut normal = [0f32; 3];

        factor = 1.0;
        let mut offset = gridOffset;
        for j in 0..3 {
            if i & (1 << j) != 0 {
                factor *= frac[j];
                offset += gridStep[j] as isize;
            } else {
                factor *= 1.0f32 - frac[j];
            }
        }

        // the C reads past the grid here (see the module doc): stop at the
        // bound, as for a sample in a wall
        if offset < 0 || offset + 8 > gridSize {
            continue;
        }
        let data = (*world).lightGridData.as_ptr().offset(offset);

        if *data as c_int + *data.add(1) as c_int + *data.add(2) as c_int == 0 {
            continue; // ignore samples in walls
        }
        totalFactor += factor;
        (*ent).ambientLight[0] += factor * *data as f32;
        (*ent).ambientLight[1] += factor * *data.add(1) as f32;
        (*ent).ambientLight[2] += factor * *data.add(2) as f32;

        (*ent).directedLight[0] += factor * *data.add(3) as f32;
        (*ent).directedLight[1] += factor * *data.add(4) as f32;
        (*ent).directedLight[2] += factor * *data.add(5) as f32;
        let mut lat = *data.add(7) as c_int;
        let mut lng = *data.add(6) as c_int;
        lat *= FUNCTABLE_SIZE / 256;
        lng *= FUNCTABLE_SIZE / 256;

        // decode X as cos( lat ) * sin( long )
        // decode Y as sin( lat ) * sin( long )
        // decode Z as cos( long )

        normal[0] =
            r.tr.sinTable[((lat + (FUNCTABLE_SIZE / 4)) & FUNCTABLE_MASK) as usize] * r.tr.sinTable[lng as usize];
        normal[1] = r.tr.sinTable[lat as usize] * r.tr.sinTable[lng as usize];
        normal[2] = r.tr.sinTable[((lng + (FUNCTABLE_SIZE / 4)) & FUNCTABLE_MASK) as usize];

        VectorMA(direction.as_mut_ptr(), factor, &normal, direction.as_mut_ptr());
    }

    if totalFactor > 0.0 && (totalFactor as f64) < 0.99 {
        totalFactor = 1.0f32 / totalFactor;
        VectorScale((*ent).ambientLight.as_mut_ptr(), totalFactor, (*ent).ambientLight.as_mut_ptr());
        VectorScale((*ent).directedLight.as_mut_ptr(), totalFactor, (*ent).directedLight.as_mut_ptr());
    }

    VectorScale((*ent).ambientLight.as_mut_ptr(), r_ambientScale.get().value(), (*ent).ambientLight.as_mut_ptr());
    VectorScale((*ent).directedLight.as_mut_ptr(), r_directedScale.get().value(), (*ent).directedLight.as_mut_ptr());

    VectorNormalize2(direction.as_ptr(), (*ent).lightDir.as_mut_ptr());
}

unsafe fn LogLight(ent: *mut trRefEntity_t) {
    if (*ent).e.renderfx & RF_FIRST_PERSON == 0 {
        return;
    }

    let mut max1 = c_ftoi((*ent).ambientLight[0]);
    if (*ent).ambientLight[1] > max1 as f32 {
        max1 = c_ftoi((*ent).ambientLight[1]);
    } else if (*ent).ambientLight[2] > max1 as f32 {
        max1 = c_ftoi((*ent).ambientLight[2]);
    }

    let mut max2 = c_ftoi((*ent).directedLight[0]);
    if (*ent).directedLight[1] > max2 as f32 {
        max2 = c_ftoi((*ent).directedLight[1]);
    } else if (*ent).directedLight[2] > max2 as f32 {
        max2 = c_ftoi((*ent).directedLight[2]);
    }

    ri_printf!(PRINT_ALL, "amb:%i  dir:%i\n", max1, max2);
}

/// R_SetupEntityLighting: calculates all the lighting values that will be
/// used by the Calc_* functions
pub(crate) unsafe fn R_SetupEntityLighting(r: &mut Renderer, refdef: *const trRefdef_t, ent: *mut trRefEntity_t) {
    let mut power: f32;
    let mut dir = [0f32; 3];
    let mut d: f32;
    let mut lightDir = [0f32; 3];
    let mut lightOrigin = [0f32; 3];

    // lighting calculations
    if (*ent).lightingCalculated != 0 {
        return;
    }
    (*ent).lightingCalculated = qtrue;

    //
    // trace a sample point down to find ambient light
    //
    if (*ent).e.renderfx & RF_LIGHTING_ORIGIN != 0 {
        // seperate lightOrigins are needed so an object that is
        // sinking into the ground can still be lit, and so
        // multi-part models can be lit identically
        VectorCopy(&(*ent).e.lightingOrigin, &mut lightOrigin);
    } else {
        VectorCopy(&(*ent).e.origin, &mut lightOrigin);
    }

    // if NOWORLDMODEL, only use dynamic lights (menu system, etc)
    if (*refdef).rdflags & RDF_NOWORLDMODEL == 0 && !(*r.tr.world).lightGridData.is_empty() {
        R_SetupEntityLightingGrid(r, ent);
    } else {
        let v = r.tr.identityLight * 150.0f32;
        (*ent).ambientLight[2] = v;
        (*ent).ambientLight[1] = v;
        (*ent).ambientLight[0] = v;
        (*ent).directedLight[2] = v;
        (*ent).directedLight[1] = v;
        (*ent).directedLight[0] = v;
        VectorCopy(&r.tr.sunDirection, &mut (*ent).lightDir);
    }

    // bonus items and view weapons have a fixed minimum add
    {
        // give everything a minimum light add
        (*ent).ambientLight[0] += r.tr.identityLight * 32.0f32;
        (*ent).ambientLight[1] += r.tr.identityLight * 32.0f32;
        (*ent).ambientLight[2] += r.tr.identityLight * 32.0f32;
    }

    //
    // modify the light by dynamic lights
    //
    d = VectorLength(&(*ent).directedLight);
    VectorScale(&(*ent).lightDir, d, &mut lightDir);

    for i in 0..(*refdef).num_dlights {
        let dl = (*refdef).dlights.offset(i as isize);
        VectorSubtract(&(*dl).origin, &lightOrigin, &mut dir);
        d = VectorNormalize(dir.as_mut_ptr());

        power = DLIGHT_AT_RADIUS as f32 * ((*dl).radius * (*dl).radius);
        if d < DLIGHT_MINIMUM_RADIUS as f32 {
            d = DLIGHT_MINIMUM_RADIUS as f32;
        }
        d = power / (d * d);

        VectorMA((*ent).directedLight.as_mut_ptr(), d, &(*dl).color, (*ent).directedLight.as_mut_ptr());
        VectorMA(lightDir.as_mut_ptr(), d, &dir, lightDir.as_mut_ptr());
    }

    // clamp ambient
    for i in 0..3 {
        if (*ent).ambientLight[i] > r.tr.identityLightByte as f32 {
            (*ent).ambientLight[i] = r.tr.identityLightByte as f32;
        }
    }

    if r_debugLight.get().integer() != 0 {
        LogLight(ent);
    }

    // save out the byte packet version
    let p = addr_of_mut!((*ent).ambientLightInt) as *mut byte;
    *p = myftol((*ent).ambientLight[0]) as byte;
    *p.add(1) = myftol((*ent).ambientLight[1]) as byte;
    *p.add(2) = myftol((*ent).ambientLight[2]) as byte;
    *p.add(3) = 0xff;

    // transform the direction to local space
    VectorNormalize(lightDir.as_mut_ptr());
    (*ent).lightDir[0] = DotProduct(&lightDir, &(*ent).e.axis[0]);
    (*ent).lightDir[1] = DotProduct(&lightDir, &(*ent).e.axis[1]);
    (*ent).lightDir[2] = DotProduct(&lightDir, &(*ent).e.axis[2]);
}

pub(crate) unsafe fn R_LightForPoint(
    r: &mut Renderer,
    point: *mut vec_t,
    ambientLight: *mut vec_t,
    directedLight: *mut vec_t,
    lightDir: *mut vec_t,
) -> c_int {
    let mut ent: trRefEntity_t;

    // with no world the C dereferences NULL (see the module doc)
    if r.tr.world.is_null() {
        return qfalse as c_int;
    }

    // bk010103 - this segfaults with -nolight maps
    if (*r.tr.world).lightGridData.is_empty() {
        return qfalse as c_int;
    }

    ent = zeroed();
    Com_Memset(addr_of_mut!(ent) as *mut c_void, 0, size_of::<trRefEntity_t>());
    VectorCopy(point, &mut ent.e.origin);
    R_SetupEntityLightingGrid(r, &mut ent);
    VectorCopy(&ent.ambientLight, ambientLight);
    VectorCopy(&ent.directedLight, directedLight);
    VectorCopy(&ent.lightDir, lightDir);

    qtrue as c_int
}

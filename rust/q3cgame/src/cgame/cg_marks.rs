//! cg_marks.c: wall marks (the pool of mark polys, CG_ImpactMark
//! projecting a mark onto the world, CG_AddMarks fading and drawing them)
//! and, after them, the particle system from cg_particles.c (Ridah's and
//! Rafael's: weather, bubbles, smoke, blood, oil, sparks, dust and the
//! animated explosion sprites).
//!
//! Of the particle functions only CG_ClearParticles, CG_AddParticles,
//! CG_NewParticleArea (CS_PARTICLES configstrings) and CG_ParticleExplosion
//! (rocket explosions with cg_oldRocket 0) are called by the module; the
//! rest are dead in Quake III, ported all the same.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.
//!
//! Found in the C:
//! - CG_AddParticleToScene's P_ANIM frame, `floor(ratio * count)`, is
//!   negative when the particle's time is ahead of cg.time, and then
//!   indexes shaderAnims before its start. The port, and the oracle
//!   (ub-patches/05-cgame-cg_marks.c.patch), stop at frame 0.
//! - CG_AddParticleToScene hands the renderer `verts` uninitialised for the
//!   particle types no branch builds (P_ROTATE, P_BAT, P_FLAT_SCALEUP_FADE:
//!   only the dead CG_OilSlickRemove makes one); here they are zeroes.
//! - A P_WEATHER / P_WEATHER_TURBULENT particle below its `end` loops for
//!   ever when its `start` is not above its `end` (a CS_PARTICLES
//!   configstring can say so); kept.

use super::*;

/*
===================================================================

MARK POLYS

===================================================================
*/

/// double linked list
#[no_mangle]
pub static mut cg_activeMarkPolys: markPoly_t = unsafe { std::mem::zeroed() };
/// single linked list
#[no_mangle]
pub static mut cg_freeMarkPolys: *mut markPoly_t = null_mut();
#[no_mangle]
pub static mut cg_markPolys: [markPoly_t; MAX_MARK_POLYS as usize] = unsafe { std::mem::zeroed() };
static mut markTotal: c_int = 0;

/*
===================
CG_InitMarkPolys

This is called at startup and for tournement restarts
===================
*/
#[no_mangle]
pub unsafe extern "C" fn CG_InitMarkPolys() {
    memset(addr_of_mut!(cg_markPolys) as *mut c_void, 0, size_of::<[markPoly_t; MAX_MARK_POLYS as usize]>());

    cg_activeMarkPolys.nextMark = addr_of_mut!(cg_activeMarkPolys);
    cg_activeMarkPolys.prevMark = addr_of_mut!(cg_activeMarkPolys);
    cg_freeMarkPolys = addr_of_mut!(cg_markPolys) as *mut markPoly_t;
    for i in 0..(MAX_MARK_POLYS - 1) as usize {
        cg_markPolys[i].nextMark = addr_of_mut!(cg_markPolys[i + 1]);
    }
}

/*
==================
CG_FreeMarkPoly
==================
*/
#[no_mangle]
pub unsafe extern "C" fn CG_FreeMarkPoly(le: *mut markPoly_t) {
    if (*le).prevMark.is_null() {
        CG_Error(c!("CG_FreeLocalEntity: not active"));
    }

    // remove from the doubly linked active list
    (*(*le).prevMark).nextMark = (*le).nextMark;
    (*(*le).nextMark).prevMark = (*le).prevMark;

    // the free list is only singly linked
    (*le).nextMark = cg_freeMarkPolys;
    cg_freeMarkPolys = le;
}

/*
===================
CG_AllocMark

Will allways succeed, even if it requires freeing an old active mark
===================
*/
#[no_mangle]
pub unsafe extern "C" fn CG_AllocMark() -> *mut markPoly_t {
    let le: *mut markPoly_t;
    let time: c_int;

    if cg_freeMarkPolys.is_null() {
        // no free entities, so free the one at the end of the chain
        // remove the oldest active entity
        time = (*cg_activeMarkPolys.prevMark).time;
        while !cg_activeMarkPolys.prevMark.is_null() && time == (*cg_activeMarkPolys.prevMark).time {
            CG_FreeMarkPoly(cg_activeMarkPolys.prevMark);
        }
    }

    le = cg_freeMarkPolys;
    cg_freeMarkPolys = (*cg_freeMarkPolys).nextMark;

    memset(le as *mut c_void, 0, size_of::<markPoly_t>());

    // link into the active list
    (*le).nextMark = cg_activeMarkPolys.nextMark;
    (*le).prevMark = addr_of_mut!(cg_activeMarkPolys);
    (*cg_activeMarkPolys.nextMark).prevMark = le;
    cg_activeMarkPolys.nextMark = le;
    le
}

/*
=================
CG_ImpactMark

origin should be a point within a unit of the plane
dir should be the plane normal

temporary marks will not be stored or randomly oriented, but immediately
passed to the renderer.
=================
*/
const MAX_MARK_FRAGMENTS: usize = 128;
const MAX_MARK_POINTS: usize = 384;

#[no_mangle]
pub unsafe extern "C" fn CG_ImpactMark(
    markShader: qhandle_t, origin: *const vec_t, dir: *const vec_t, orientation: f32, red: f32, green: f32,
    blue: f32, alpha: f32, alphaFade: qboolean, radius: f32, temporary: qboolean,
) {
    let mut axis: [vec3_t; 3] = [[0.0; 3]; 3];
    let texCoordScale: f32;
    let mut originalPoints: [vec3_t; 4] = [[0.0; 3]; 4];
    let mut colors: [byte; 4] = [0; 4];
    let numFragments: c_int;
    let mut markFragments: [markFragment_t; MAX_MARK_FRAGMENTS] = std::mem::zeroed();
    let mut mf: *mut markFragment_t;
    let mut markPoints: [vec3_t; MAX_MARK_POINTS] = [[0.0; 3]; MAX_MARK_POINTS];
    let mut projection: vec3_t = [0.0; 3];

    if cg_addMarks.integer == 0 {
        return;
    }

    if radius <= 0.0 {
        CG_Error(c!("CG_ImpactMark called with <= 0 radius"));
    }

    //if ( markTotal >= MAX_MARK_POLYS ) {
    //	return;
    //}

    // create the texture axis
    VectorNormalize2(dir, axis[0].as_mut_ptr());
    PerpendicularVector(axis[1].as_mut_ptr(), axis[0].as_ptr());
    RotatePointAroundVector(axis[2].as_mut_ptr(), axis[0].as_ptr(), axis[1].as_ptr(), orientation);
    CrossProduct(axis[0].as_ptr(), axis[2].as_ptr(), axis[1].as_mut_ptr());

    texCoordScale = (0.5 * 1.0 / radius as f64) as f32;

    // create the full polygon
    for i in 0..3 {
        let o = *origin.add(i);
        originalPoints[0][i] = o - radius * axis[1][i] - radius * axis[2][i];
        originalPoints[1][i] = o + radius * axis[1][i] - radius * axis[2][i];
        originalPoints[2][i] = o + radius * axis[1][i] + radius * axis[2][i];
        originalPoints[3][i] = o - radius * axis[1][i] + radius * axis[2][i];
    }

    // get the fragments
    VectorScale(dir, -20.0, projection.as_mut_ptr());
    numFragments = trap_CM_MarkFragments(
        4,
        originalPoints.as_ptr(),
        projection.as_ptr(),
        MAX_MARK_POINTS as c_int,
        markPoints[0].as_mut_ptr(),
        MAX_MARK_FRAGMENTS as c_int,
        markFragments.as_mut_ptr(),
    );

    colors[0] = c_ftoi(red * 255.0) as byte;
    colors[1] = c_ftoi(green * 255.0) as byte;
    colors[2] = c_ftoi(blue * 255.0) as byte;
    colors[3] = c_ftoi(alpha * 255.0) as byte;

    mf = markFragments.as_mut_ptr();
    let mut i = 0;
    while i < numFragments {
        let mut v: *mut polyVert_t;
        let mut verts: [polyVert_t; MAX_VERTS_ON_POLY as usize] = std::mem::zeroed();
        let mark: *mut markPoly_t;

        // we have an upper limit on the complexity of polygons
        // that we store persistantly
        if (*mf).numPoints > MAX_VERTS_ON_POLY {
            (*mf).numPoints = MAX_VERTS_ON_POLY;
        }
        v = verts.as_mut_ptr();
        for j in 0..(*mf).numPoints {
            let mut delta: vec3_t = [0.0; 3];

            VectorCopy(
                markPoints.as_ptr().offset(((*mf).firstPoint + j) as isize) as *const vec_t,
                (*v).xyz.as_mut_ptr(),
            );

            VectorSubtract((*v).xyz.as_ptr(), origin, delta.as_mut_ptr());
            (*v).st[0] = (0.5 + (DotProduct(delta.as_ptr(), axis[1].as_ptr()) * texCoordScale) as f64) as f32;
            (*v).st[1] = (0.5 + (DotProduct(delta.as_ptr(), axis[2].as_ptr()) * texCoordScale) as f64) as f32;
            (*v).modulate = colors;
            v = v.add(1);
        }

        // if it is a temporary (shadow) mark, add it immediately and forget about it
        if temporary != 0 {
            trap_R_AddPolyToScene(markShader, (*mf).numPoints, verts.as_ptr());
            i += 1;
            mf = mf.add(1);
            continue;
        }

        // otherwise save it persistantly
        mark = CG_AllocMark();
        (*mark).time = cg.time;
        (*mark).alphaFade = alphaFade;
        (*mark).markShader = markShader;
        (*mark).poly.numVerts = (*mf).numPoints;
        (*mark).color[0] = red;
        (*mark).color[1] = green;
        (*mark).color[2] = blue;
        (*mark).color[3] = alpha;
        memcpy(
            (*mark).verts.as_mut_ptr() as *mut c_void,
            verts.as_ptr() as *const c_void,
            (*mf).numPoints as usize * size_of::<polyVert_t>(),
        );
        markTotal = markTotal.wrapping_add(1);
        i += 1;
        mf = mf.add(1);
    }
}

/*
===============
CG_AddMarks
===============
*/
const MARK_TOTAL_TIME: c_int = 10000;
const MARK_FADE_TIME: c_int = 1000;

#[no_mangle]
pub unsafe extern "C" fn CG_AddMarks() {
    let mut mp: *mut markPoly_t;
    let mut next: *mut markPoly_t;
    let mut t: c_int;
    let mut fade: c_int;

    if cg_addMarks.integer == 0 {
        return;
    }

    mp = cg_activeMarkPolys.nextMark;
    while mp != addr_of_mut!(cg_activeMarkPolys) {
        // grab next now, so if the local entity is freed we
        // still have it
        next = (*mp).nextMark;

        // see if it is time to completely remove it
        if cg.time > (*mp).time.wrapping_add(MARK_TOTAL_TIME) {
            CG_FreeMarkPoly(mp);
            mp = next;
            continue;
        }

        // fade out the energy bursts
        if (*mp).markShader == cgs.media.energyMarkShader {
            fade = c_dtoi(450.0 - 450.0 * (cg.time.wrapping_sub((*mp).time) as f64 / 3000.0));
            if fade < 255 {
                if fade < 0 {
                    fade = 0;
                }
                if (*mp).verts[0].modulate[0] != 0 {
                    for j in 0..(*mp).poly.numVerts as usize {
                        (*mp).verts[j].modulate[0] = c_ftoi((*mp).color[0] * fade as f32) as byte;
                        (*mp).verts[j].modulate[1] = c_ftoi((*mp).color[1] * fade as f32) as byte;
                        (*mp).verts[j].modulate[2] = c_ftoi((*mp).color[2] * fade as f32) as byte;
                    }
                }
            }
        }

        // fade all marks out with time
        t = (*mp).time.wrapping_add(MARK_TOTAL_TIME).wrapping_sub(cg.time);
        if t < MARK_FADE_TIME {
            fade = 255i32.wrapping_mul(t) / MARK_FADE_TIME;
            if (*mp).alphaFade != 0 {
                for j in 0..(*mp).poly.numVerts as usize {
                    (*mp).verts[j].modulate[3] = fade as byte;
                }
            } else {
                for j in 0..(*mp).poly.numVerts as usize {
                    (*mp).verts[j].modulate[0] = c_ftoi((*mp).color[0] * fade as f32) as byte;
                    (*mp).verts[j].modulate[1] = c_ftoi((*mp).color[1] * fade as f32) as byte;
                    (*mp).verts[j].modulate[2] = c_ftoi((*mp).color[2] * fade as f32) as byte;
                }
            }
        }

        trap_R_AddPolyToScene((*mp).markShader, (*mp).poly.numVerts, (*mp).verts.as_ptr());
        mp = next;
    }
}

// cg_particles.c

const BLOODRED: c_int = 2;
const EMISIVEFADE: c_int = 3;
const GREY75: c_int = 4;

#[repr(C)]
#[derive(Copy, Clone)]
pub struct particle_s {
    pub next: *mut particle_s,

    pub time: f32,
    pub endtime: f32,

    pub org: vec3_t,
    pub vel: vec3_t,
    pub accel: vec3_t,
    pub color: c_int,
    pub colorvel: f32,
    pub alpha: f32,
    pub alphavel: f32,
    pub type_: c_int,
    pub pshader: qhandle_t,

    pub height: f32,
    pub width: f32,

    pub endheight: f32,
    pub endwidth: f32,

    pub start: f32,
    pub end: f32,

    pub startfade: f32,
    pub rotate: qboolean,
    pub snum: c_int,

    pub link: qboolean,

    // Ridah
    pub shaderAnim: c_int,
    pub roll: c_int,

    pub accumroll: c_int,
}
pub type cparticle_t = particle_s;

pub type particle_type_t = c_int;
pub const P_NONE: particle_type_t = 0;
pub const P_WEATHER: particle_type_t = 1;
pub const P_FLAT: particle_type_t = 2;
pub const P_SMOKE: particle_type_t = 3;
pub const P_ROTATE: particle_type_t = 4;
pub const P_WEATHER_TURBULENT: particle_type_t = 5;
pub const P_ANIM: particle_type_t = 6; // Ridah
pub const P_BAT: particle_type_t = 7;
pub const P_BLEED: particle_type_t = 8;
pub const P_FLAT_SCALEUP: particle_type_t = 9;
pub const P_FLAT_SCALEUP_FADE: particle_type_t = 10;
pub const P_WEATHER_FLURRY: particle_type_t = 11;
pub const P_SMOKE_IMPACT: particle_type_t = 12;
pub const P_BUBBLE: particle_type_t = 13;
pub const P_BUBBLE_TURBULENT: particle_type_t = 14;
pub const P_SPRITE: particle_type_t = 15;

const MAX_SHADER_ANIMS: usize = 32;
const MAX_SHADER_ANIM_FRAMES: usize = 64;

static mut shaderAnimNames: [*const c_char; MAX_SHADER_ANIMS] = {
    let mut a: [*const c_char; MAX_SHADER_ANIMS] = [null(); MAX_SHADER_ANIMS];
    a[0] = c!("explode1");
    a
};
static mut shaderAnims: [[qhandle_t; MAX_SHADER_ANIM_FRAMES]; MAX_SHADER_ANIMS] =
    [[0; MAX_SHADER_ANIM_FRAMES]; MAX_SHADER_ANIMS];
static mut shaderAnimCounts: [c_int; MAX_SHADER_ANIMS] = {
    let mut a = [0; MAX_SHADER_ANIMS];
    a[0] = 23;
    a
};
static mut shaderAnimSTRatio: [f32; MAX_SHADER_ANIMS] = {
    let mut a = [0.0; MAX_SHADER_ANIMS];
    a[0] = 1.0f32;
    a
};
static mut numShaderAnims: c_int = 0;
// done.

const PARTICLE_GRAVITY: c_int = 40;
const MAX_PARTICLES: usize = 1024;

#[no_mangle]
pub static mut active_particles: *mut cparticle_t = null_mut();
#[no_mangle]
pub static mut free_particles: *mut cparticle_t = null_mut();
#[no_mangle]
pub static mut particles: [cparticle_t; MAX_PARTICLES] = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut cl_numparticles: c_int = MAX_PARTICLES as c_int;

#[no_mangle]
pub static mut initparticles: qboolean = qfalse;
#[no_mangle]
pub static mut pvforward: vec3_t = [0.0; 3];
#[no_mangle]
pub static mut pvright: vec3_t = [0.0; 3];
#[no_mangle]
pub static mut pvup: vec3_t = [0.0; 3];
#[no_mangle]
pub static mut rforward: vec3_t = [0.0; 3];
#[no_mangle]
pub static mut rright: vec3_t = [0.0; 3];
#[no_mangle]
pub static mut rup: vec3_t = [0.0; 3];

#[no_mangle]
pub static mut oldtime: f32 = 0.0;

/// The pointer of a global vector.
macro_rules! gv {
    ($v:ident) => {
        addr_of_mut!($v) as *mut vec_t
    };
}

/*
===============
CL_ClearParticles
===============
*/
#[no_mangle]
pub unsafe extern "C" fn CG_ClearParticles() {
    let mut i: c_int;

    memset(addr_of_mut!(particles) as *mut c_void, 0, size_of::<[cparticle_t; MAX_PARTICLES]>());

    free_particles = addr_of_mut!(particles[0]);
    active_particles = null_mut();

    let base = addr_of_mut!(particles) as *mut cparticle_t;
    i = 0;
    while i < cl_numparticles {
        (*base.offset(i as isize)).next = base.offset(i as isize + 1);
        (*base.offset(i as isize)).type_ = 0;
        i += 1;
    }
    (*base.offset(cl_numparticles as isize - 1)).next = null_mut();

    oldtime = cg.time as f32;

    // Ridah, init the shaderAnims
    i = 0;
    while !shaderAnimNames[i as usize].is_null() {
        for j in 0..shaderAnimCounts[i as usize] {
            shaderAnims[i as usize][j as usize] =
                trap_R_RegisterShader(va(c!("%s%i"), shaderAnimNames[i as usize], j + 1));
        }
        i += 1;
    }
    numShaderAnims = i;
    // done.

    initparticles = qtrue;
}

/// One vertex of a particle's polygon.
#[inline(always)]
unsafe fn pvert(v: &mut polyVert_t, point: &vec3_t, s: f32, t: f32, m: [byte; 4]) {
    VectorCopy(point.as_ptr(), v.xyz.as_mut_ptr());
    v.st[0] = s;
    v.st[1] = t;
    v.modulate = m;
}

/// `255 * x` into a byte, x a float
#[inline(always)]
fn b255(x: f32) -> byte {
    c_ftoi(255.0 * x) as byte
}

/*
=====================
CG_AddParticleToScene
=====================
*/
#[no_mangle]
pub unsafe extern "C" fn CG_AddParticleToScene(p: *mut cparticle_t, org: *mut vec_t, _alpha: f32) {
    let mut point: vec3_t = [0.0; 3];
    let mut verts: [polyVert_t; 4] = std::mem::zeroed();
    let width: f32;
    let height: f32;
    let time: f32;
    let time2: f32;
    let mut ratio: f32;
    let mut invratio: f32;
    let mut color: vec3_t = [0.0; 3];
    let mut TRIverts: [polyVert_t; 3] = std::mem::zeroed();
    let mut rright2: vec3_t = [0.0; 3];
    let mut rup2: vec3_t = [0.0; 3];
    let pp = point.as_mut_ptr();
    let ty = (*p).type_;

    if ty == P_WEATHER || ty == P_WEATHER_TURBULENT || ty == P_WEATHER_FLURRY || ty == P_BUBBLE || ty == P_BUBBLE_TURBULENT {
        // create a front facing polygon

        if ty != P_WEATHER_FLURRY {
            if ty == P_BUBBLE || ty == P_BUBBLE_TURBULENT {
                if *org.add(2) > (*p).end {
                    (*p).time = cg.time as f32;
                    VectorCopy(org, (*p).org.as_mut_ptr()); // Ridah, fixes rare snow flakes that flicker on the ground

                    (*p).org[2] = ((*p).start as f64 + crandom() * 4.0) as f32;

                    if ty == P_BUBBLE_TURBULENT {
                        (*p).vel[0] = (crandom() * 4.0) as f32;
                        (*p).vel[1] = (crandom() * 4.0) as f32;
                    }
                }
            } else if *org.add(2) < (*p).end {
                (*p).time = cg.time as f32;
                VectorCopy(org, (*p).org.as_mut_ptr()); // Ridah, fixes rare snow flakes that flicker on the ground

                while (*p).org[2] < (*p).end {
                    (*p).org[2] += (*p).start - (*p).end;
                }

                if ty == P_WEATHER_TURBULENT {
                    (*p).vel[0] = (crandom() * 16.0) as f32;
                    (*p).vel[1] = (crandom() * 16.0) as f32;
                }
            }

            // Rafael snow pvs check
            if (*p).link == 0 {
                return;
            }

            (*p).alpha = 1.0;
        }

        // Ridah, had to do this or MAX_POLYS is being exceeded in village1.bsp
        if Distance((*cg.snap).ps.origin.as_ptr(), org) > 1024.0 {
            return;
        }
        // done.

        let a = b255((*p).alpha);
        if ty == P_BUBBLE || ty == P_BUBBLE_TURBULENT {
            VectorMA(org, -(*p).height, gv!(pvup), pp);
            VectorMA(pp, -(*p).width, gv!(pvright), pp);
            pvert(&mut verts[0], &point, 0.0, 0.0, [255, 255, 255, a]);

            VectorMA(org, -(*p).height, gv!(pvup), pp);
            VectorMA(pp, (*p).width, gv!(pvright), pp);
            pvert(&mut verts[1], &point, 0.0, 1.0, [255, 255, 255, a]);

            VectorMA(org, (*p).height, gv!(pvup), pp);
            VectorMA(pp, (*p).width, gv!(pvright), pp);
            pvert(&mut verts[2], &point, 1.0, 1.0, [255, 255, 255, a]);

            VectorMA(org, (*p).height, gv!(pvup), pp);
            VectorMA(pp, -(*p).width, gv!(pvright), pp);
            pvert(&mut verts[3], &point, 1.0, 0.0, [255, 255, 255, a]);
        } else {
            VectorMA(org, -(*p).height, gv!(pvup), pp);
            VectorMA(pp, -(*p).width, gv!(pvright), pp);
            pvert(&mut TRIverts[0], &point, 1.0, 0.0, [255, 255, 255, a]);

            VectorMA(org, (*p).height, gv!(pvup), pp);
            VectorMA(pp, -(*p).width, gv!(pvright), pp);
            pvert(&mut TRIverts[1], &point, 0.0, 0.0, [255, 255, 255, a]);

            VectorMA(org, (*p).height, gv!(pvup), pp);
            VectorMA(pp, (*p).width, gv!(pvright), pp);
            pvert(&mut TRIverts[2], &point, 0.0, 1.0, [255, 255, 255, a]);
        }
    } else if ty == P_SPRITE {
        let mut rr: vec3_t = [0.0; 3];
        let mut ru: vec3_t = [0.0; 3];
        let mut rotate_ang: vec3_t = [0.0; 3];

        VectorSet(color.as_mut_ptr(), 1.0, 1.0, 0.5);
        time = cg.time as f32 - (*p).time;
        time2 = (*p).endtime - (*p).time;
        ratio = time / time2;

        width = (*p).width + ratio * ((*p).endwidth - (*p).width);
        height = (*p).height + ratio * ((*p).endheight - (*p).height);

        if (*p).roll != 0 {
            vectoangles(cg.refdef.viewaxis[0].as_ptr(), rotate_ang.as_mut_ptr());
            rotate_ang[ROLL] += (*p).roll as f32;
            AngleVectors(rotate_ang.as_ptr(), null_mut(), rr.as_mut_ptr(), ru.as_mut_ptr());
        }

        sprite_quad(&mut verts, p, org, width, height, &rr, &ru);
    } else if ty == P_SMOKE || ty == P_SMOKE_IMPACT {
        // create a front rotating facing polygon

        if ty == P_SMOKE_IMPACT && Distance((*cg.snap).ps.origin.as_ptr(), org) > 1024.0 {
            return;
        }

        if (*p).color == BLOODRED {
            VectorSet(color.as_mut_ptr(), 0.22f32, 0.0f32, 0.0f32);
        } else if (*p).color == GREY75 {
            let mut len: f32;
            let mut greyit: f32;
            let val: f32;
            len = Distance((*cg.snap).ps.origin.as_ptr(), org);
            if len == 0.0 {
                len = 1.0;
            }

            val = 4096.0 / len;
            greyit = (0.25 * val as f64) as f32;
            if greyit as f64 > 0.5 {
                greyit = 0.5;
            }

            VectorSet(color.as_mut_ptr(), greyit, greyit, greyit);
        } else {
            VectorSet(color.as_mut_ptr(), 1.0, 1.0, 1.0);
        }

        time = cg.time as f32 - (*p).time;
        time2 = (*p).endtime - (*p).time;
        ratio = time / time2;

        if cg.time as f32 > (*p).startfade {
            invratio = 1.0 - ((cg.time as f32 - (*p).startfade) / ((*p).endtime - (*p).startfade));

            if (*p).color == EMISIVEFADE {
                let mut fval: f32;
                fval = invratio * invratio;
                if fval < 0.0 {
                    fval = 0.0;
                }
                VectorSet(color.as_mut_ptr(), fval, fval, fval);
            }
            invratio *= (*p).alpha;
        } else {
            invratio = 1.0 * (*p).alpha;
        }

        if cgs.glconfig.hardwareType == GLHW_RAGEPRO {
            invratio = 1.0;
        }

        if invratio > 1.0 {
            invratio = 1.0;
        }

        width = (*p).width + ratio * ((*p).endwidth - (*p).width);
        height = (*p).height + ratio * ((*p).endheight - (*p).height);

        if ty != P_SMOKE_IMPACT {
            let mut temp: vec3_t = [0.0; 3];

            vectoangles(gv!(rforward), temp.as_mut_ptr());
            (*p).accumroll = (*p).accumroll.wrapping_add((*p).roll);
            temp[ROLL] = (temp[ROLL] as f64 + (*p).accumroll as f64 * 0.1) as f32;
            AngleVectors(temp.as_ptr(), null_mut(), rright2.as_mut_ptr(), rup2.as_mut_ptr());
        } else {
            VectorCopy(gv!(rright), rright2.as_mut_ptr());
            VectorCopy(gv!(rup), rup2.as_mut_ptr());
        }

        let m = [b255(color[0]), b255(color[1]), b255(color[2]), b255(invratio)];

        if (*p).rotate != 0 {
            VectorMA(org, -height, rup2.as_ptr(), pp);
            VectorMA(pp, -width, rright2.as_ptr(), pp);
        } else {
            VectorMA(org, -(*p).height, gv!(pvup), pp);
            VectorMA(pp, -(*p).width, gv!(pvright), pp);
        }
        pvert(&mut verts[0], &point, 0.0, 0.0, m);

        if (*p).rotate != 0 {
            VectorMA(org, -height, rup2.as_ptr(), pp);
            VectorMA(pp, width, rright2.as_ptr(), pp);
        } else {
            VectorMA(org, -(*p).height, gv!(pvup), pp);
            VectorMA(pp, (*p).width, gv!(pvright), pp);
        }
        pvert(&mut verts[1], &point, 0.0, 1.0, m);

        if (*p).rotate != 0 {
            VectorMA(org, height, rup2.as_ptr(), pp);
            VectorMA(pp, width, rright2.as_ptr(), pp);
        } else {
            VectorMA(org, (*p).height, gv!(pvup), pp);
            VectorMA(pp, (*p).width, gv!(pvright), pp);
        }
        pvert(&mut verts[2], &point, 1.0, 1.0, m);

        if (*p).rotate != 0 {
            VectorMA(org, height, rup2.as_ptr(), pp);
            VectorMA(pp, -width, rright2.as_ptr(), pp);
        } else {
            VectorMA(org, (*p).height, gv!(pvup), pp);
            VectorMA(pp, -(*p).width, gv!(pvright), pp);
        }
        pvert(&mut verts[3], &point, 1.0, 0.0, m);
    } else if ty == P_BLEED {
        let mut rr: vec3_t = [0.0; 3];
        let mut ru: vec3_t = [0.0; 3];
        let mut rotate_ang: vec3_t = [0.0; 3];
        let mut alpha: f32;

        alpha = (*p).alpha;

        if cgs.glconfig.hardwareType == GLHW_RAGEPRO {
            alpha = 1.0;
        }

        if (*p).roll != 0 {
            vectoangles(cg.refdef.viewaxis[0].as_ptr(), rotate_ang.as_mut_ptr());
            rotate_ang[ROLL] += (*p).roll as f32;
            AngleVectors(rotate_ang.as_ptr(), null_mut(), rr.as_mut_ptr(), ru.as_mut_ptr());
        } else {
            VectorCopy(gv!(pvup), ru.as_mut_ptr());
            VectorCopy(gv!(pvright), rr.as_mut_ptr());
        }

        let m = [111, 19, 9, b255(alpha)];

        VectorMA(org, -(*p).height, ru.as_ptr(), pp);
        VectorMA(pp, -(*p).width, rr.as_ptr(), pp);
        pvert(&mut verts[0], &point, 0.0, 0.0, m);

        VectorMA(org, -(*p).height, ru.as_ptr(), pp);
        VectorMA(pp, (*p).width, rr.as_ptr(), pp);
        pvert(&mut verts[1], &point, 0.0, 1.0, m);

        VectorMA(org, (*p).height, ru.as_ptr(), pp);
        VectorMA(pp, (*p).width, rr.as_ptr(), pp);
        pvert(&mut verts[2], &point, 1.0, 1.0, m);

        VectorMA(org, (*p).height, ru.as_ptr(), pp);
        VectorMA(pp, -(*p).width, rr.as_ptr(), pp);
        pvert(&mut verts[3], &point, 1.0, 0.0, m);
    } else if ty == P_FLAT_SCALEUP {
        let mut width: f32;
        let mut height: f32;
        let sinR: f32;
        let cosR: f32;

        if (*p).color == BLOODRED {
            VectorSet(color.as_mut_ptr(), 1.0, 1.0, 1.0);
        } else {
            VectorSet(color.as_mut_ptr(), 0.5, 0.5, 0.5);
        }

        time = cg.time as f32 - (*p).time;
        time2 = (*p).endtime - (*p).time;
        ratio = time / time2;

        width = (*p).width + ratio * ((*p).endwidth - (*p).width);
        height = (*p).height + ratio * ((*p).endheight - (*p).height);

        if width > (*p).endwidth {
            width = (*p).endwidth;
        }

        if height > (*p).endheight {
            height = (*p).endheight;
        }

        sinR = (height as f64 * DEG2RAD((*p).roll as f64).sin() * 2f64.sqrt()) as f32;
        cosR = (width as f64 * DEG2RAD((*p).roll as f64).cos() * 2f64.sqrt()) as f32;

        let m = [b255(color[0]), b255(color[1]), b255(color[2]), 255];

        VectorCopy(org, verts[0].xyz.as_mut_ptr());
        verts[0].xyz[0] -= sinR;
        verts[0].xyz[1] -= cosR;
        verts[0].st = [0.0, 0.0];
        verts[0].modulate = m;

        VectorCopy(org, verts[1].xyz.as_mut_ptr());
        verts[1].xyz[0] -= cosR;
        verts[1].xyz[1] += sinR;
        verts[1].st = [0.0, 1.0];
        verts[1].modulate = m;

        VectorCopy(org, verts[2].xyz.as_mut_ptr());
        verts[2].xyz[0] += sinR;
        verts[2].xyz[1] += cosR;
        verts[2].st = [1.0, 1.0];
        verts[2].modulate = m;

        VectorCopy(org, verts[3].xyz.as_mut_ptr());
        verts[3].xyz[0] += cosR;
        verts[3].xyz[1] -= sinR;
        verts[3].st = [1.0, 0.0];
        verts[3].modulate = m;
    } else if ty == P_FLAT {
        let m = [255, 255, 255, 255];

        VectorCopy(org, verts[0].xyz.as_mut_ptr());
        verts[0].xyz[0] -= (*p).height;
        verts[0].xyz[1] -= (*p).width;
        verts[0].st = [0.0, 0.0];
        verts[0].modulate = m;

        VectorCopy(org, verts[1].xyz.as_mut_ptr());
        verts[1].xyz[0] -= (*p).height;
        verts[1].xyz[1] += (*p).width;
        verts[1].st = [0.0, 1.0];
        verts[1].modulate = m;

        VectorCopy(org, verts[2].xyz.as_mut_ptr());
        verts[2].xyz[0] += (*p).height;
        verts[2].xyz[1] += (*p).width;
        verts[2].st = [1.0, 1.0];
        verts[2].modulate = m;

        VectorCopy(org, verts[3].xyz.as_mut_ptr());
        verts[3].xyz[0] += (*p).height;
        verts[3].xyz[1] -= (*p).width;
        verts[3].st = [1.0, 0.0];
        verts[3].modulate = m;
    }
    // Ridah
    else if ty == P_ANIM {
        let mut rr: vec3_t = [0.0; 3];
        let mut ru: vec3_t = [0.0; 3];
        let mut rotate_ang: vec3_t = [0.0; 3];
        let i: c_int;
        let mut j: c_int;

        time = cg.time as f32 - (*p).time;
        time2 = (*p).endtime - (*p).time;
        ratio = time / time2;
        if ratio >= 1.0f32 {
            ratio = 0.9999f32;
        }

        width = (*p).width + ratio * ((*p).endwidth - (*p).width);
        height = (*p).height + ratio * ((*p).endheight - (*p).height);

        // if we are "inside" this sprite, don't draw
        if (Distance((*cg.snap).ps.origin.as_ptr(), org) as f64) < width as f64 / 1.5 {
            return;
        }

        i = (*p).shaderAnim;
        j = c_dtoi(((ratio * shaderAnimCounts[(*p).shaderAnim as usize] as f32) as f64).floor());
        // the C indexes before the array with a negative frame (see the module doc)
        if j < 0 {
            j = 0;
        }
        (*p).pshader = shaderAnims[i as usize][j as usize];

        if (*p).roll != 0 {
            vectoangles(cg.refdef.viewaxis[0].as_ptr(), rotate_ang.as_mut_ptr());
            rotate_ang[ROLL] += (*p).roll as f32;
            AngleVectors(rotate_ang.as_ptr(), null_mut(), rr.as_mut_ptr(), ru.as_mut_ptr());
        }

        sprite_quad(&mut verts, p, org, width, height, &rr, &ru);
    }
    // done.

    if (*p).pshader == 0 {
        // (SA) temp commented out for DM
        //		CG_Printf ("CG_AddParticleToScene type %d p->pshader == ZERO\n", p->type);
        return;
    }

    if ty == P_WEATHER || ty == P_WEATHER_TURBULENT || ty == P_WEATHER_FLURRY {
        trap_R_AddPolyToScene((*p).pshader, 3, TRIverts.as_ptr());
    } else {
        trap_R_AddPolyToScene((*p).pshader, 4, verts.as_ptr());
    }
}

/// The quad of P_SPRITE and P_ANIM: around org, along rr / ru when the
/// particle rolls, else along the view's right and up.
unsafe fn sprite_quad(
    verts: &mut [polyVert_t; 4], p: *const cparticle_t, org: *const vec_t, width: f32, height: f32, rr: &vec3_t,
    ru: &vec3_t,
) {
    let mut point: vec3_t = [0.0; 3];
    let pp = point.as_mut_ptr();
    let rolls = (*p).roll != 0;
    let m = [255, 255, 255, 255];

    if rolls {
        VectorMA(org, -height, ru.as_ptr(), pp);
        VectorMA(pp, -width, rr.as_ptr(), pp);
    } else {
        VectorMA(org, -height, gv!(pvup), pp);
        VectorMA(pp, -width, gv!(pvright), pp);
    }
    pvert(&mut verts[0], &point, 0.0, 0.0, m);

    if rolls {
        VectorMA(pp, 2.0 * height, ru.as_ptr(), pp);
    } else {
        VectorMA(pp, 2.0 * height, gv!(pvup), pp);
    }
    pvert(&mut verts[1], &point, 0.0, 1.0, m);

    if rolls {
        VectorMA(pp, 2.0 * width, rr.as_ptr(), pp);
    } else {
        VectorMA(pp, 2.0 * width, gv!(pvright), pp);
    }
    pvert(&mut verts[2], &point, 1.0, 1.0, m);

    if rolls {
        VectorMA(pp, -2.0 * height, ru.as_ptr(), pp);
    } else {
        VectorMA(pp, -2.0 * height, gv!(pvup), pp);
    }
    pvert(&mut verts[3], &point, 1.0, 0.0, m);
}

// Ridah, made this static so it doesn't interfere with other files
static mut roll: f32 = 0.0;

/// Puts a particle back on the free list.
#[inline(always)]
unsafe fn free_particle(p: *mut cparticle_t) {
    (*p).next = free_particles;
    free_particles = p;
    (*p).type_ = 0;
    (*p).color = 0;
    (*p).alpha = 0.0;
}

/*
===============
CG_AddParticles
===============
*/
#[no_mangle]
pub unsafe extern "C" fn CG_AddParticles() {
    let mut p: *mut cparticle_t;
    let mut next: *mut cparticle_t;
    let mut alpha: f32;
    let mut time: f32;
    let mut time2: f32;
    let mut org: vec3_t = [0.0; 3];
    let mut active: *mut cparticle_t;
    let mut tail: *mut cparticle_t;
    let mut rotate_ang: vec3_t = [0.0; 3];

    if initparticles == 0 {
        CG_ClearParticles();
    }

    VectorCopy(cg.refdef.viewaxis[0].as_ptr(), gv!(pvforward));
    VectorCopy(cg.refdef.viewaxis[1].as_ptr(), gv!(pvright));
    VectorCopy(cg.refdef.viewaxis[2].as_ptr(), gv!(pvup));

    vectoangles(cg.refdef.viewaxis[0].as_ptr(), rotate_ang.as_mut_ptr());
    roll = (roll as f64 + (cg.time as f32 - oldtime) as f64 * 0.1) as f32;
    rotate_ang[ROLL] = (rotate_ang[ROLL] as f64 + roll as f64 * 0.9) as f32;
    AngleVectors(rotate_ang.as_ptr(), gv!(rforward), gv!(rright), gv!(rup));

    oldtime = cg.time as f32;

    active = null_mut();
    tail = null_mut();

    p = active_particles;
    while !p.is_null() {
        next = (*p).next;

        time = ((cg.time as f32 - (*p).time) as f64 * 0.001) as f32;

        alpha = (*p).alpha + time * (*p).alphavel;
        if alpha <= 0.0 {
            // faded out
            free_particle(p);
            p = next;
            continue;
        }

        let ty = (*p).type_;
        if ty == P_SMOKE || ty == P_ANIM || ty == P_BLEED || ty == P_SMOKE_IMPACT {
            if cg.time as f32 > (*p).endtime {
                free_particle(p);
                p = next;
                continue;
            }
        }

        if ty == P_WEATHER_FLURRY {
            if cg.time as f32 > (*p).endtime {
                free_particle(p);
                p = next;
                continue;
            }
        }

        if ty == P_FLAT_SCALEUP_FADE {
            if cg.time as f32 > (*p).endtime {
                free_particle(p);
                p = next;
                continue;
            }
        }

        if (ty == P_BAT || ty == P_SPRITE) && (*p).endtime < 0.0 {
            // temporary sprite
            CG_AddParticleToScene(p, (*p).org.as_mut_ptr(), alpha);
            free_particle(p);
            p = next;
            continue;
        }

        (*p).next = null_mut();
        if tail.is_null() {
            tail = p;
            active = p;
        } else {
            (*tail).next = p;
            tail = p;
        }

        if alpha > 1.0 {
            alpha = 1.0;
        }

        time2 = time * time;

        org[0] = (*p).org[0] + (*p).vel[0] * time + (*p).accel[0] * time2;
        org[1] = (*p).org[1] + (*p).vel[1] * time + (*p).accel[1] * time2;
        org[2] = (*p).org[2] + (*p).vel[2] * time + (*p).accel[2] * time2;

        CG_AddParticleToScene(p, org.as_mut_ptr(), alpha);
        p = next;
    }

    active_particles = active;
}

/// Takes a particle off the free list onto the active one: the start of
/// every particle spawner (`p = free_particles; free_particles = p->next;
/// p->next = active_particles; active_particles = p;`). None when there is
/// no free one.
#[inline(always)]
unsafe fn take_particle() -> Option<*mut cparticle_t> {
    if free_particles.is_null() {
        return None;
    }
    let p = free_particles;
    free_particles = (*p).next;
    (*p).next = active_particles;
    active_particles = p;
    Some(p)
}

/*
======================
CG_AddParticles
======================
*/
#[no_mangle]
pub unsafe extern "C" fn CG_ParticleSnowFlurry(pshader: qhandle_t, cent: *mut centity_t) {
    let turb: qboolean = qtrue;

    if pshader == 0 {
        CG_Printf(c!("CG_ParticleSnowFlurry pshader == ZERO!\n"));
    }

    let Some(p) = take_particle() else { return };
    (*p).time = cg.time as f32;
    (*p).color = 0;
    (*p).alpha = 0.90f32;
    (*p).alphavel = 0.0;

    (*p).start = (*cent).currentState.origin2[0];
    (*p).end = (*cent).currentState.origin2[1];

    (*p).endtime = cg.time.wrapping_add((*cent).currentState.time) as f32;
    (*p).startfade = cg.time.wrapping_add((*cent).currentState.time2) as f32;

    (*p).pshader = pshader;

    if rand() % 100 > 90 {
        (*p).height = 32.0;
        (*p).width = 32.0;
        (*p).alpha = 0.10f32;
    } else {
        (*p).height = 1.0;
        (*p).width = 1.0;
    }

    (*p).vel[2] = -20.0;

    (*p).type_ = P_WEATHER_FLURRY;

    if turb != 0 {
        (*p).vel[2] = -10.0;
    }

    VectorCopy((*cent).currentState.origin.as_ptr(), (*p).org.as_mut_ptr());

    (*p).vel[0] = 0.0;
    (*p).vel[1] = 0.0;

    (*p).accel = [0.0; 3];

    (*p).vel[0] = ((*p).vel[0] as f64
        + (((*cent).currentState.angles[0] * 32.0) as f64 + crandom() * 16.0)) as f32;
    (*p).vel[1] = ((*p).vel[1] as f64
        + (((*cent).currentState.angles[1] * 32.0) as f64 + crandom() * 16.0)) as f32;
    (*p).vel[2] += (*cent).currentState.angles[2];

    if turb != 0 {
        (*p).accel[0] = (crandom() * 16.0) as f32;
        (*p).accel[1] = (crandom() * 16.0) as f32;
    }
}

#[no_mangle]
pub unsafe extern "C" fn CG_ParticleSnow(
    pshader: qhandle_t, origin: *mut vec_t, origin2: *mut vec_t, turb: c_int, range: f32, snum: c_int,
) {
    if pshader == 0 {
        CG_Printf(c!("CG_ParticleSnow pshader == ZERO!\n"));
    }

    let Some(p) = take_particle() else { return };
    (*p).time = cg.time as f32;
    (*p).color = 0;
    (*p).alpha = 0.40f32;
    (*p).alphavel = 0.0;
    (*p).start = *origin.add(2);
    (*p).end = *origin2.add(2);
    (*p).pshader = pshader;
    (*p).height = 1.0;
    (*p).width = 1.0;

    (*p).vel[2] = -50.0;

    if turb != 0 {
        (*p).type_ = P_WEATHER_TURBULENT;
        (*p).vel[2] = (-50.0 * 1.3) as f32;
    } else {
        (*p).type_ = P_WEATHER;
    }

    VectorCopy(origin, (*p).org.as_mut_ptr());

    (*p).org[0] = ((*p).org[0] as f64 + crandom() * range as f64) as f32;
    (*p).org[1] = ((*p).org[1] as f64 + crandom() * range as f64) as f32;
    (*p).org[2] = ((*p).org[2] as f64 + crandom() * ((*p).start - (*p).end) as f64) as f32;

    (*p).vel[0] = 0.0;
    (*p).vel[1] = 0.0;

    (*p).accel = [0.0; 3];

    if turb != 0 {
        (*p).vel[0] = (crandom() * 16.0) as f32;
        (*p).vel[1] = (crandom() * 16.0) as f32;
    }

    // Rafael snow pvs check
    (*p).snum = snum;
    (*p).link = qtrue;
}

#[no_mangle]
pub unsafe extern "C" fn CG_ParticleBubble(
    pshader: qhandle_t, origin: *mut vec_t, origin2: *mut vec_t, turb: c_int, range: f32, snum: c_int,
) {
    let randsize: f32;

    if pshader == 0 {
        CG_Printf(c!("CG_ParticleSnow pshader == ZERO!\n"));
    }

    let Some(p) = take_particle() else { return };
    (*p).time = cg.time as f32;
    (*p).color = 0;
    (*p).alpha = 0.40f32;
    (*p).alphavel = 0.0;
    (*p).start = *origin.add(2);
    (*p).end = *origin2.add(2);
    (*p).pshader = pshader;

    randsize = (1.0 + crandom() * 0.5) as f32;

    (*p).height = randsize;
    (*p).width = randsize;

    (*p).vel[2] = (50.0 + crandom() * 10.0) as f32;

    if turb != 0 {
        (*p).type_ = P_BUBBLE_TURBULENT;
        (*p).vel[2] = (50.0 * 1.3) as f32;
    } else {
        (*p).type_ = P_BUBBLE;
    }

    VectorCopy(origin, (*p).org.as_mut_ptr());

    (*p).org[0] = ((*p).org[0] as f64 + crandom() * range as f64) as f32;
    (*p).org[1] = ((*p).org[1] as f64 + crandom() * range as f64) as f32;
    (*p).org[2] = ((*p).org[2] as f64 + crandom() * ((*p).start - (*p).end) as f64) as f32;

    (*p).vel[0] = 0.0;
    (*p).vel[1] = 0.0;

    (*p).accel = [0.0; 3];

    if turb != 0 {
        (*p).vel[0] = (crandom() * 4.0) as f32;
        (*p).vel[1] = (crandom() * 4.0) as f32;
    }

    // Rafael snow pvs check
    (*p).snum = snum;
    (*p).link = qtrue;
}

#[no_mangle]
pub unsafe extern "C" fn CG_ParticleSmoke(pshader: qhandle_t, cent: *mut centity_t) {
    // using cent->density = enttime
    //		 cent->frame = startfade

    if pshader == 0 {
        CG_Printf(c!("CG_ParticleSmoke == ZERO!\n"));
    }

    let Some(p) = take_particle() else { return };
    (*p).time = cg.time as f32;

    (*p).endtime = cg.time.wrapping_add((*cent).currentState.time) as f32;
    (*p).startfade = cg.time.wrapping_add((*cent).currentState.time2) as f32;

    (*p).color = 0;
    (*p).alpha = 1.0;
    (*p).alphavel = 0.0;
    (*p).start = (*cent).currentState.origin[2];
    (*p).end = (*cent).currentState.origin2[2];
    (*p).pshader = pshader;
    (*p).rotate = qfalse;
    (*p).height = 8.0;
    (*p).width = 8.0;
    (*p).endheight = 32.0;
    (*p).endwidth = 32.0;
    (*p).type_ = P_SMOKE;

    VectorCopy((*cent).currentState.origin.as_ptr(), (*p).org.as_mut_ptr());

    (*p).vel[0] = 0.0;
    (*p).vel[1] = 0.0;
    (*p).accel = [0.0; 3];

    (*p).vel[2] = 5.0;

    if (*cent).currentState.frame == 1 {
        // reverse gravity
        (*p).vel[2] *= -1.0;
    }

    (*p).roll = c_dtoi(8.0 + crandom() * 4.0);
}

#[no_mangle]
pub unsafe extern "C" fn CG_ParticleBulletDebris(org: *mut vec_t, vel: *mut vec_t, duration: c_int) {
    let Some(p) = take_particle() else { return };
    (*p).time = cg.time as f32;

    (*p).endtime = cg.time.wrapping_add(duration) as f32;
    (*p).startfade = cg.time.wrapping_add(duration / 2) as f32;

    (*p).color = EMISIVEFADE;
    (*p).alpha = 1.0;
    (*p).alphavel = 0.0;

    (*p).height = 0.5;
    (*p).width = 0.5;
    (*p).endheight = 0.5;
    (*p).endwidth = 0.5;

    (*p).pshader = cgs.media.tracerShader;

    (*p).type_ = P_SMOKE;

    VectorCopy(org, (*p).org.as_mut_ptr());

    (*p).vel[0] = *vel;
    (*p).vel[1] = *vel.add(1);
    (*p).vel[2] = *vel.add(2);
    (*p).accel = [0.0; 3];

    (*p).accel[2] = -60.0;
    (*p).vel[2] += -20.0;
}

/*
======================
CG_ParticleExplosion
======================
*/
#[no_mangle]
pub unsafe extern "C" fn CG_ParticleExplosion(
    animStr: *mut c_char, origin: *mut vec_t, vel: *mut vec_t, mut duration: c_int, sizeStart: c_int,
    sizeEnd: c_int,
) {
    let mut anim: usize;

    if (animStr as usize) < 10 {
        CG_Error(c!("CG_ParticleExplosion: animStr is probably an index rather than a string"));
    }

    // find the animation string
    anim = 0;
    while !shaderAnimNames[anim].is_null() {
        if Q_stricmp(animStr, shaderAnimNames[anim]) == 0 {
            break;
        }
        anim += 1;
    }
    if shaderAnimNames[anim].is_null() {
        CG_Error(c!("CG_ParticleExplosion: unknown animation string: %s\n"), animStr);
        return;
    }

    let Some(p) = take_particle() else { return };
    (*p).time = cg.time as f32;
    (*p).alpha = 0.5;
    (*p).alphavel = 0.0;

    if duration < 0 {
        duration = duration.wrapping_mul(-1);
        (*p).roll = 0;
    } else {
        (*p).roll = c_dtoi(crandom() * 179.0);
    }

    (*p).shaderAnim = anim as c_int;

    (*p).width = sizeStart as f32;
    (*p).height = sizeStart as f32 * shaderAnimSTRatio[anim]; // for sprites that are stretch in either direction

    (*p).endheight = sizeEnd as f32;
    (*p).endwidth = sizeEnd as f32 * shaderAnimSTRatio[anim];

    (*p).endtime = cg.time.wrapping_add(duration) as f32;

    (*p).type_ = P_ANIM;

    VectorCopy(origin, (*p).org.as_mut_ptr());
    VectorCopy(vel, (*p).vel.as_mut_ptr());
    VectorClear((*p).accel.as_mut_ptr());
}

// Rafael Shrapnel
#[no_mangle]
pub unsafe extern "C" fn CG_AddParticleShrapnel(_le: *mut localEntity_t) {}
// done.

#[no_mangle]
pub unsafe extern "C" fn CG_NewParticleArea(num: c_int) -> c_int {
    // const char *str;
    let mut str: *mut c_char;
    let mut token: *mut c_char;
    let type_: c_int;
    let mut origin: vec3_t = [0.0; 3];
    let mut origin2: vec3_t = [0.0; 3];
    let mut range: f32 = 0.0;
    let turb: c_int;
    let numparticles: c_int;
    let snum: c_int;

    str = CG_ConfigString(num) as *mut c_char;
    if *str == 0 {
        return 0;
    }

    // returns type 128 64 or 32
    token = COM_Parse(&mut str);
    type_ = atoi(token);

    if type_ == 1 {
        range = 128.0;
    } else if type_ == 2 {
        range = 64.0;
    } else if type_ == 3 {
        range = 32.0;
    } else if type_ == 0 {
        range = 256.0;
    } else if type_ == 4 {
        range = 8.0;
    } else if type_ == 5 {
        range = 16.0;
    } else if type_ == 6 {
        range = 32.0;
    } else if type_ == 7 {
        range = 64.0;
    }

    for i in 0..3 {
        token = COM_Parse(&mut str);
        origin[i] = atof(token) as f32;
    }

    for i in 0..3 {
        token = COM_Parse(&mut str);
        origin2[i] = atof(token) as f32;
    }

    token = COM_Parse(&mut str);
    numparticles = atoi(token);

    token = COM_Parse(&mut str);
    turb = atoi(token);

    token = COM_Parse(&mut str);
    snum = atoi(token);

    for _ in 0..numparticles {
        if type_ >= 4 {
            CG_ParticleBubble(cgs.media.waterBubbleShader, origin.as_mut_ptr(), origin2.as_mut_ptr(), turb, range, snum);
        } else {
            CG_ParticleSnow(cgs.media.waterBubbleShader, origin.as_mut_ptr(), origin2.as_mut_ptr(), turb, range, snum);
        }
    }

    1
}

#[no_mangle]
pub unsafe extern "C" fn CG_SnowLink(cent: *mut centity_t, particleOn: qboolean) {
    let mut p: *mut cparticle_t;
    let mut next: *mut cparticle_t;
    let id: c_int;

    id = (*cent).currentState.frame;

    p = active_particles;
    while !p.is_null() {
        next = (*p).next;

        if (*p).type_ == P_WEATHER || (*p).type_ == P_WEATHER_TURBULENT {
            if (*p).snum == id {
                if particleOn != 0 {
                    (*p).link = qtrue;
                } else {
                    (*p).link = qfalse;
                }
            }
        }
        p = next;
    }
}

#[no_mangle]
pub unsafe extern "C" fn CG_ParticleImpactSmokePuff(pshader: qhandle_t, origin: *mut vec_t) {
    if pshader == 0 {
        CG_Printf(c!("CG_ParticleImpactSmokePuff pshader == ZERO!\n"));
    }

    let Some(p) = take_particle() else { return };
    (*p).time = cg.time as f32;
    (*p).alpha = 0.25;
    (*p).alphavel = 0.0;
    (*p).roll = c_dtoi(crandom() * 179.0);

    (*p).pshader = pshader;

    (*p).endtime = cg.time.wrapping_add(1000) as f32;
    (*p).startfade = cg.time.wrapping_add(100) as f32;

    (*p).width = (rand() % 4 + 8) as f32;
    (*p).height = (rand() % 4 + 8) as f32;

    (*p).endheight = (*p).height * 2.0;
    (*p).endwidth = (*p).width * 2.0;

    (*p).endtime = cg.time.wrapping_add(500) as f32;

    (*p).type_ = P_SMOKE_IMPACT;

    VectorCopy(origin, (*p).org.as_mut_ptr());
    VectorSet((*p).vel.as_mut_ptr(), 0.0, 0.0, 20.0);
    VectorSet((*p).accel.as_mut_ptr(), 0.0, 0.0, 20.0);

    (*p).rotate = qtrue;
}

#[no_mangle]
pub unsafe extern "C" fn CG_Particle_Bleed(
    pshader: qhandle_t, start: *mut vec_t, _dir: *mut vec_t, fleshEntityNum: c_int, duration: c_int,
) {
    if pshader == 0 {
        CG_Printf(c!("CG_Particle_Bleed pshader == ZERO!\n"));
    }

    let Some(p) = take_particle() else { return };
    (*p).time = cg.time as f32;
    (*p).alpha = 1.0;
    (*p).alphavel = 0.0;
    (*p).roll = 0;

    (*p).pshader = pshader;

    (*p).endtime = cg.time.wrapping_add(duration) as f32;

    if fleshEntityNum != 0 {
        (*p).startfade = cg.time as f32;
    } else {
        (*p).startfade = cg.time.wrapping_add(100) as f32;
    }

    (*p).width = 4.0;
    (*p).height = 4.0;

    (*p).endheight = (4 + rand() % 3) as f32;
    (*p).endwidth = (*p).endheight;

    (*p).type_ = P_SMOKE;

    VectorCopy(start, (*p).org.as_mut_ptr());
    (*p).vel[0] = 0.0;
    (*p).vel[1] = 0.0;
    (*p).vel[2] = -20.0;
    VectorClear((*p).accel.as_mut_ptr());

    (*p).rotate = qfalse;

    (*p).roll = rand() % 179;

    (*p).color = BLOODRED;
    (*p).alpha = 0.75;
}

#[no_mangle]
pub unsafe extern "C" fn CG_Particle_OilParticle(pshader: qhandle_t, cent: *mut centity_t) {
    let time: c_int;
    let time2: c_int;
    let ratio: f32;

    let duration: f32 = 1500.0;

    time = cg.time;
    time2 = cg.time.wrapping_add((*cent).currentState.time);

    ratio = 1.0f32 - (time as f32 / time2 as f32);

    if pshader == 0 {
        CG_Printf(c!("CG_Particle_OilParticle == ZERO!\n"));
    }

    let Some(p) = take_particle() else { return };
    (*p).time = cg.time as f32;
    (*p).alpha = 1.0;
    (*p).alphavel = 0.0;
    (*p).roll = 0;

    (*p).pshader = pshader;

    (*p).endtime = cg.time as f32 + duration;

    (*p).startfade = (*p).endtime;

    (*p).width = 1.0;
    (*p).height = 3.0;

    (*p).endheight = 3.0;
    (*p).endwidth = 1.0;

    (*p).type_ = P_SMOKE;

    VectorCopy((*cent).currentState.origin.as_ptr(), (*p).org.as_mut_ptr());

    (*p).vel[0] = (*cent).currentState.origin2[0] * (16.0 * ratio);
    (*p).vel[1] = (*cent).currentState.origin2[1] * (16.0 * ratio);
    (*p).vel[2] = (*cent).currentState.origin2[2];

    (*p).snum = 1;

    VectorClear((*p).accel.as_mut_ptr());

    (*p).accel[2] = -20.0;

    (*p).rotate = qfalse;

    (*p).roll = rand() % 179;

    (*p).alpha = 0.75;
}

#[no_mangle]
pub unsafe extern "C" fn CG_Particle_OilSlick(pshader: qhandle_t, cent: *mut centity_t) {
    if pshader == 0 {
        CG_Printf(c!("CG_Particle_OilSlick == ZERO!\n"));
    }

    let Some(p) = take_particle() else { return };
    (*p).time = cg.time as f32;

    if (*cent).currentState.angles2[2] != 0.0 {
        (*p).endtime = cg.time as f32 + (*cent).currentState.angles2[2];
    } else {
        (*p).endtime = cg.time.wrapping_add(60000) as f32;
    }

    (*p).startfade = (*p).endtime;

    (*p).alpha = 1.0;
    (*p).alphavel = 0.0;
    (*p).roll = 0;

    (*p).pshader = pshader;

    if (*cent).currentState.angles2[0] != 0.0 || (*cent).currentState.angles2[1] != 0.0 {
        (*p).width = (*cent).currentState.angles2[0];
        (*p).height = (*cent).currentState.angles2[0];

        (*p).endheight = (*cent).currentState.angles2[1];
        (*p).endwidth = (*cent).currentState.angles2[1];
    } else {
        (*p).width = 8.0;
        (*p).height = 8.0;

        (*p).endheight = 16.0;
        (*p).endwidth = 16.0;
    }

    (*p).type_ = P_FLAT_SCALEUP;

    (*p).snum = 1;

    VectorCopy((*cent).currentState.origin.as_ptr(), (*p).org.as_mut_ptr());

    (*p).org[2] = ((*p).org[2] as f64 + (0.55 + crandom() * 0.5)) as f32;

    (*p).vel[0] = 0.0;
    (*p).vel[1] = 0.0;
    (*p).vel[2] = 0.0;
    VectorClear((*p).accel.as_mut_ptr());

    (*p).rotate = qfalse;

    (*p).roll = rand() % 179;

    (*p).alpha = 0.75;
}

#[no_mangle]
pub unsafe extern "C" fn CG_OilSlickRemove(_cent: *mut centity_t) {
    let mut p: *mut cparticle_t;
    let mut next: *mut cparticle_t;
    let id: c_int;

    id = 1;

    if id == 0 {
        CG_Printf(c!("CG_OilSlickRevove NULL id\n"));
    }

    p = active_particles;
    while !p.is_null() {
        next = (*p).next;

        if (*p).type_ == P_FLAT_SCALEUP {
            if (*p).snum == id {
                (*p).endtime = cg.time.wrapping_add(100) as f32;
                (*p).startfade = (*p).endtime;
                (*p).type_ = P_FLAT_SCALEUP_FADE;
            }
        }
        p = next;
    }
}

const EXTRUDE_DIST: f64 = 0.5;

#[no_mangle]
pub unsafe extern "C" fn ValidBloodPool(start: *mut vec_t) -> qboolean {
    let mut angles: vec3_t = [0.0; 3];
    let mut right: vec3_t = [0.0; 3];
    let mut up: vec3_t = [0.0; 3];
    let mut this_pos: vec3_t = [0.0; 3];
    let mut x_pos: vec3_t = [0.0; 3];
    let mut center_pos: vec3_t = [0.0; 3];
    let mut end_pos: vec3_t = [0.0; 3];
    let mut x: f32;
    let mut y: f32;
    let fwidth: f32;
    let fheight: f32;
    let mut trace: trace_t = std::mem::zeroed();
    let mut normal: vec3_t = [0.0; 3];

    fwidth = 16.0;
    fheight = 16.0;

    VectorSet(normal.as_mut_ptr(), 0.0, 0.0, 1.0);

    vectoangles(normal.as_ptr(), angles.as_mut_ptr());
    AngleVectors(angles.as_ptr(), null_mut(), right.as_mut_ptr(), up.as_mut_ptr());

    VectorMA_d(start, EXTRUDE_DIST, normal.as_ptr(), center_pos.as_mut_ptr());

    x = -fwidth / 2.0;
    while x < fwidth {
        VectorMA(center_pos.as_ptr(), x, right.as_ptr(), x_pos.as_mut_ptr());

        y = -fheight / 2.0;
        while y < fheight {
            VectorMA(x_pos.as_ptr(), y, up.as_ptr(), this_pos.as_mut_ptr());
            VectorMA_d(this_pos.as_ptr(), -EXTRUDE_DIST * 2.0, normal.as_ptr(), end_pos.as_mut_ptr());

            CG_Trace(&mut trace, this_pos.as_ptr(), null(), null(), end_pos.as_ptr(), -1, CONTENTS_SOLID);

            if trace.entityNum < MAX_ENTITIES - 1 {
                // may only land on world
                return qfalse;
            }

            if !(trace.startsolid == 0 && trace.fraction < 1.0) {
                return qfalse;
            }
            y += fheight;
        }
        x += fwidth;
    }

    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn CG_BloodPool(_le: *mut localEntity_t, pshader: qhandle_t, tr: *mut trace_t) {
    let legit: qboolean;
    let mut start: vec3_t = [0.0; 3];
    let rndSize: f32;

    if pshader == 0 {
        CG_Printf(c!("CG_BloodPool pshader == ZERO!\n"));
    }

    if free_particles.is_null() {
        return;
    }

    VectorCopy((*tr).endpos.as_ptr(), start.as_mut_ptr());
    legit = ValidBloodPool(start.as_mut_ptr());

    if legit == 0 {
        return;
    }

    let Some(p) = take_particle() else { return };
    (*p).time = cg.time as f32;

    (*p).endtime = cg.time.wrapping_add(3000) as f32;
    (*p).startfade = (*p).endtime;

    (*p).alpha = 1.0;
    (*p).alphavel = 0.0;
    (*p).roll = 0;

    (*p).pshader = pshader;

    rndSize = (0.4 + random() as f64 * 0.6) as f32;

    (*p).width = 8.0 * rndSize;
    (*p).height = 8.0 * rndSize;

    (*p).endheight = 16.0 * rndSize;
    (*p).endwidth = 16.0 * rndSize;

    (*p).type_ = P_FLAT_SCALEUP;

    VectorCopy(start.as_ptr(), (*p).org.as_mut_ptr());

    (*p).vel[0] = 0.0;
    (*p).vel[1] = 0.0;
    (*p).vel[2] = 0.0;
    VectorClear((*p).accel.as_mut_ptr());

    (*p).rotate = qfalse;

    (*p).roll = rand() % 179;

    (*p).alpha = 0.75;

    (*p).color = BLOODRED;
}

const NORMALSIZE: c_int = 16;
const LARGESIZE: c_int = 32;

#[no_mangle]
pub unsafe extern "C" fn CG_ParticleBloodCloud(_cent: *mut centity_t, origin: *mut vec_t, dir: *mut vec_t) {
    let length: f32;
    let mut dist: f32;
    let crittersize: f32;
    let mut angles: vec3_t = [0.0; 3];
    let mut forward: vec3_t = [0.0; 3];
    let mut point: vec3_t = [0.0; 3];
    let mut i: c_int;

    dist = 0.0;

    length = VectorLength(dir);
    vectoangles(dir, angles.as_mut_ptr());
    AngleVectors(angles.as_ptr(), forward.as_mut_ptr(), null_mut(), null_mut());

    crittersize = LARGESIZE as f32;

    if length != 0.0 {
        dist = length / crittersize;
    }

    if dist < 1.0 {
        dist = 1.0;
    }

    VectorCopy(origin, point.as_mut_ptr());

    i = 0;
    while (i as f32) < dist {
        VectorMA(point.as_ptr(), crittersize, forward.as_ptr(), point.as_mut_ptr());

        let Some(p) = take_particle() else { return };

        (*p).time = cg.time as f32;
        (*p).alpha = 1.0;
        (*p).alphavel = 0.0;
        (*p).roll = 0;

        (*p).pshader = cgs.media.smokePuffShader;

        (*p).endtime = (cg.time.wrapping_add(350) as f64 + crandom() * 100.0) as f32;

        (*p).startfade = cg.time as f32;

        (*p).width = LARGESIZE as f32;
        (*p).height = LARGESIZE as f32;
        (*p).endheight = LARGESIZE as f32;
        (*p).endwidth = LARGESIZE as f32;

        (*p).type_ = P_SMOKE;

        VectorCopy(origin, (*p).org.as_mut_ptr());

        (*p).vel[0] = 0.0;
        (*p).vel[1] = 0.0;
        (*p).vel[2] = -1.0;

        VectorClear((*p).accel.as_mut_ptr());

        (*p).rotate = qfalse;

        (*p).roll = rand() % 179;

        (*p).color = BLOODRED;

        (*p).alpha = 0.75;
        i += 1;
    }
}

#[no_mangle]
pub unsafe extern "C" fn CG_ParticleSparks(
    org: *mut vec_t, vel: *mut vec_t, duration: c_int, x: f32, y: f32, speed: f32,
) {
    let Some(p) = take_particle() else { return };
    (*p).time = cg.time as f32;

    (*p).endtime = cg.time.wrapping_add(duration) as f32;
    (*p).startfade = cg.time.wrapping_add(duration / 2) as f32;

    (*p).color = EMISIVEFADE;
    (*p).alpha = 0.4f32;
    (*p).alphavel = 0.0;

    (*p).height = 0.5;
    (*p).width = 0.5;
    (*p).endheight = 0.5;
    (*p).endwidth = 0.5;

    (*p).pshader = cgs.media.tracerShader;

    (*p).type_ = P_SMOKE;

    VectorCopy(org, (*p).org.as_mut_ptr());

    (*p).org[0] = ((*p).org[0] as f64 + crandom() * x as f64) as f32;
    (*p).org[1] = ((*p).org[1] as f64 + crandom() * y as f64) as f32;

    (*p).vel[0] = *vel;
    (*p).vel[1] = *vel.add(1);
    (*p).vel[2] = *vel.add(2);

    (*p).accel = [0.0; 3];

    (*p).vel[0] = ((*p).vel[0] as f64 + crandom() * 4.0) as f32;
    (*p).vel[1] = ((*p).vel[1] as f64 + crandom() * 4.0) as f32;
    (*p).vel[2] = ((*p).vel[2] as f64 + (20.0 + crandom() * 10.0) * speed as f64) as f32;

    (*p).accel[0] = (crandom() * 4.0) as f32;
    (*p).accel[1] = (crandom() * 4.0) as f32;
}

#[no_mangle]
pub unsafe extern "C" fn CG_ParticleDust(_cent: *mut centity_t, origin: *mut vec_t, dir: *mut vec_t) {
    let length: f32;
    let mut dist: f32;
    let crittersize: f32;
    let mut angles: vec3_t = [0.0; 3];
    let mut forward: vec3_t = [0.0; 3];
    let mut point: vec3_t = [0.0; 3];
    let mut i: c_int;

    dist = 0.0;

    VectorNegate(dir, dir);
    length = VectorLength(dir);
    vectoangles(dir, angles.as_mut_ptr());
    AngleVectors(angles.as_ptr(), forward.as_mut_ptr(), null_mut(), null_mut());

    crittersize = LARGESIZE as f32;

    if length != 0.0 {
        dist = length / crittersize;
    }

    if dist < 1.0 {
        dist = 1.0;
    }

    VectorCopy(origin, point.as_mut_ptr());

    i = 0;
    while (i as f32) < dist {
        VectorMA(point.as_ptr(), crittersize, forward.as_ptr(), point.as_mut_ptr());

        let Some(p) = take_particle() else { return };

        (*p).time = cg.time as f32;
        (*p).alpha = 5.0;
        (*p).alphavel = 0.0;
        (*p).roll = 0;

        (*p).pshader = cgs.media.smokePuffShader;

        // RF, stay around for long enough to expand and dissipate naturally
        if length != 0.0 {
            (*p).endtime = (cg.time.wrapping_add(4500) as f64 + crandom() * 3500.0) as f32;
        } else {
            (*p).endtime = (cg.time.wrapping_add(750) as f64 + crandom() * 500.0) as f32;
        }

        (*p).startfade = cg.time as f32;

        (*p).width = LARGESIZE as f32;
        (*p).height = LARGESIZE as f32;

        // RF, expand while falling
        (*p).endheight = (LARGESIZE as f64 * 3.0) as f32;
        (*p).endwidth = (LARGESIZE as f64 * 3.0) as f32;

        if length == 0.0 {
            (*p).width *= 0.2f32;
            (*p).height *= 0.2f32;

            (*p).endheight = NORMALSIZE as f32;
            (*p).endwidth = NORMALSIZE as f32;
        }

        (*p).type_ = P_SMOKE;

        VectorCopy(point.as_ptr(), (*p).org.as_mut_ptr());

        (*p).vel[0] = (crandom() * 6.0) as f32;
        (*p).vel[1] = (crandom() * 6.0) as f32;
        (*p).vel[2] = random() * 20.0;

        // RF, add some gravity/randomness
        (*p).accel[0] = (crandom() * 3.0) as f32;
        (*p).accel[1] = (crandom() * 3.0) as f32;
        (*p).accel[2] = (-PARTICLE_GRAVITY as f64 * 0.4) as f32;

        VectorClear((*p).accel.as_mut_ptr());

        (*p).rotate = qfalse;

        (*p).roll = rand() % 179;

        (*p).alpha = 0.75;
        i += 1;
    }
}

#[no_mangle]
pub unsafe extern "C" fn CG_ParticleMisc(pshader: qhandle_t, origin: *mut vec_t, size: c_int, duration: c_int, _alpha: f32) {
    if pshader == 0 {
        CG_Printf(c!("CG_ParticleImpactSmokePuff pshader == ZERO!\n"));
    }

    let Some(p) = take_particle() else { return };
    (*p).time = cg.time as f32;
    (*p).alpha = 1.0;
    (*p).alphavel = 0.0;
    (*p).roll = rand() % 179;

    (*p).pshader = pshader;

    if duration > 0 {
        (*p).endtime = cg.time.wrapping_add(duration) as f32;
    } else {
        (*p).endtime = duration as f32;
    }

    (*p).startfade = cg.time as f32;

    (*p).width = size as f32;
    (*p).height = size as f32;

    (*p).endheight = size as f32;
    (*p).endwidth = size as f32;

    (*p).type_ = P_SPRITE;

    VectorCopy(origin, (*p).org.as_mut_ptr());

    (*p).rotate = qfalse;
}

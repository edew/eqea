//! cg_marks.c: wall marks (the pool of mark polys, CG_ImpactMark
//! projecting a mark onto the world, CG_AddMarks fading and drawing them)
//! and, after them, what Quake III uses of the particle system from
//! cg_particles.c: the animated explosion sprites of CG_ParticleExplosion
//! (rocket explosions with cg_oldRocket 0), drawn by CG_AddParticles and
//! cleared by CG_ClearParticles. The C's other particles (Ridah's and
//! Rafael's weather, bubbles, smoke, blood, oil, sparks, dust) have no
//! caller in the module (CG_NewParticleArea's is commented out in
//! CG_Init), so they are not ported.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.
//!
//! Found in the C:
//! - CG_AddParticleToScene's P_ANIM frame, `floor(ratio * count)`, is
//!   negative when the particle's time is ahead of cg.time, and then
//!   indexes shaderAnims before its start. The port, and the oracle
//!   (ub-patches/05-cgame-cg_marks.c.patch), stop at frame 0.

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
// the C's other kinds (P_WEATHER, P_SMOKE, P_BLEED, ...) have no spawner
// that Quake III calls
pub const P_ANIM: particle_type_t = 6; // Ridah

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
pub static mut pvright: vec3_t = [0.0; 3];
#[no_mangle]
pub static mut pvup: vec3_t = [0.0; 3];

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

/*
=====================
CG_AddParticleToScene
=====================
*/
#[no_mangle]
pub unsafe extern "C" fn CG_AddParticleToScene(p: *mut cparticle_t, org: *mut vec_t, _alpha: f32) {
    let mut verts: [polyVert_t; 4] = std::mem::zeroed();
    let width: f32;
    let height: f32;
    let time: f32;
    let time2: f32;
    let mut ratio: f32;

    // Ridah: P_ANIM, the one kind of particle CG_ParticleExplosion makes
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

    if (*p).pshader == 0 {
        return;
    }

    trap_R_AddPolyToScene((*p).pshader, 4, verts.as_ptr());
}

/// The quad of a P_ANIM particle: around org, along rr / ru when the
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

    if initparticles == 0 {
        CG_ClearParticles();
    }

    VectorCopy(cg.refdef.viewaxis[1].as_ptr(), gv!(pvright));
    VectorCopy(cg.refdef.viewaxis[2].as_ptr(), gv!(pvup));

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

        // every particle is a P_ANIM one
        if cg.time as f32 > (*p).endtime {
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

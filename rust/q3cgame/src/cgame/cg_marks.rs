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
//!   indexes shaderAnims before its start. The port stops
//!   at frame 0.

use super::*;

/*
===================================================================

MARK POLYS

===================================================================
*/

/*
===================
CG_InitMarkPolys

This is called at startup and for tournement restarts
===================
*/
pub fn CG_InitMarkPolys(cx: Cx) {
    cx.cg_markPolys.fill(zero_mark_poly());
    cx.cg_markPolyList = ListPool::new();
}

/// a mark poly with every field zero (memset 0)
fn zero_mark_poly() -> markPoly_t {
    markPoly_t {
        time: 0,
        markShader: 0,
        alphaFade: 0,
        color: [0.0; 4],
        poly: poly_t::default(),
        verts: [polyVert_t::default(); 10],
    }
}

/*
===================
CG_AllocMark

Will allways succeed, even if it requires freeing an old active mark
===================
*/
pub fn CG_AllocMark(cx: Cx) -> usize {
    if !cx.cg_markPolyList.has_free() {
        // no free entities, so free the one at the end of the chain
        // remove the oldest active entity
        let time = cx.cg_markPolys[cx.cg_markPolyList.oldest().unwrap()].time;
        while let Some(o) = cx.cg_markPolyList.oldest() {
            if cx.cg_markPolys[o].time != time {
                break;
            }
            cx.cg_markPolyList.free(o);
        }
    }

    let i = cx.cg_markPolyList.alloc().unwrap();
    cx.cg_markPolys[i] = zero_mark_poly();
    i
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

pub fn CG_ImpactMark(
    cx: Cx,
    markShader: qhandle_t,
    origin: &vec3_t,
    dir: &vec3_t,
    orientation: f32,
    red: f32,
    green: f32,
    blue: f32,
    alpha: f32,
    alphaFade: qboolean,
    radius: f32,
    temporary: qboolean,
) {
    let mut axis: [vec3_t; 3] = [[0.0; 3]; 3];
    let texCoordScale: f32;
    let mut originalPoints: [vec3_t; 4] = [[0.0; 3]; 4];
    let mut colors: [byte; 4] = [0; 4];
    let numFragments: c_int;
    let mut markFragments: [markFragment_t; MAX_MARK_FRAGMENTS] = [markFragment_t::default(); MAX_MARK_FRAGMENTS];
    let mut markPoints: [vec3_t; MAX_MARK_POINTS] = [[0.0; 3]; MAX_MARK_POINTS];
    let mut projection: vec3_t = [0.0; 3];

    if cx.cv.cg_addMarks.integer == 0 {
        return;
    }

    if radius <= 0.0 {
        cg_error!(c"CG_ImpactMark called with <= 0 radius");
    }

    //if ( markTotal >= MAX_MARK_POLYS ) {
    //	return;
    //}

    // create the texture axis
    VectorNormalize2(dir, &mut axis[0]);
    let a0 = axis[0];
    PerpendicularVector(&mut axis[1], &a0);
    let a1 = axis[1];
    RotatePointAroundVector(&mut axis[2], &a0, &a1, orientation);
    let a2 = axis[2];
    CrossProduct(&a0, &a2, &mut axis[1]);

    texCoordScale = 0.5 * 1.0 / radius;

    // create the full polygon
    for i in 0..3 {
        let o = origin[i];
        originalPoints[0][i] = o - radius * axis[1][i] - radius * axis[2][i];
        originalPoints[1][i] = o + radius * axis[1][i] - radius * axis[2][i];
        originalPoints[2][i] = o + radius * axis[1][i] + radius * axis[2][i];
        originalPoints[3][i] = o - radius * axis[1][i] + radius * axis[2][i];
    }

    // get the fragments
    VectorScale(dir, -20.0, &mut projection);
    numFragments = trap_CM_MarkFragments(&originalPoints, &projection, &mut markPoints, &mut markFragments);

    colors[0] = c_ftoi(red * 255.0) as byte;
    colors[1] = c_ftoi(green * 255.0) as byte;
    colors[2] = c_ftoi(blue * 255.0) as byte;
    colors[3] = c_ftoi(alpha * 255.0) as byte;

    let mut i = 0;
    while i < numFragments {
        let mf = &mut markFragments[i as usize];
        let mut verts: [polyVert_t; MAX_VERTS_ON_POLY as usize] = [polyVert_t::default(); MAX_VERTS_ON_POLY as usize];

        // we have an upper limit on the complexity of polygons
        // that we store persistantly
        if mf.numPoints > MAX_VERTS_ON_POLY {
            mf.numPoints = MAX_VERTS_ON_POLY;
        }
        for j in 0..mf.numPoints {
            let mut delta: vec3_t = [0.0; 3];
            let v = &mut verts[j as usize];

            VectorCopy(&markPoints[(mf.firstPoint + j) as usize], &mut v.xyz);

            VectorSubtract(&v.xyz, origin, &mut delta);
            v.st[0] = 0.5 + DotProduct(&delta, &axis[1]) * texCoordScale;
            v.st[1] = 0.5 + DotProduct(&delta, &axis[2]) * texCoordScale;
            v.modulate = colors;
        }
        let numPoints = mf.numPoints;

        // if it is a temporary (shadow) mark, add it immediately and forget about it
        if temporary != 0 {
            trap_R_AddPolyToScene(markShader, &verts[..numPoints as usize]);
            i += 1;
            continue;
        }

        // otherwise save it persistantly
        let mark = CG_AllocMark(cx);
        let time = cx.cg.time;
        let m = &mut cx.cg_markPolys[mark];
        m.time = time;
        m.alphaFade = alphaFade;
        m.markShader = markShader;
        m.poly.numVerts = numPoints;
        m.color[0] = red;
        m.color[1] = green;
        m.color[2] = blue;
        m.color[3] = alpha;
        m.verts[..numPoints as usize].copy_from_slice(&verts[..numPoints as usize]);
        cx.markTotal = cx.markTotal.wrapping_add(1);
        i += 1;
    }
}

/*
===============
CG_AddMarks
===============
*/
const MARK_TOTAL_TIME: c_int = 10000;
const MARK_FADE_TIME: c_int = 1000;

pub fn CG_AddMarks(cx: Cx) {
    let mut t: c_int;
    let mut fade: c_int;

    if cx.cv.cg_addMarks.integer == 0 {
        return;
    }

    let mut i = cx.cg_markPolyList.newest();
    while let Some(n) = i {
        // grab next now, so if the local entity is freed we
        // still have it
        i = cx.cg_markPolyList.older(n);

        // see if it is time to completely remove it
        if cx.cg.time > cx.cg_markPolys[n].time.wrapping_add(MARK_TOTAL_TIME) {
            cx.cg_markPolyList.free(n);
            continue;
        }

        let mp = &mut cx.cg_markPolys[n];

        // fade out the energy bursts
        if mp.markShader == cx.cgs.media.energyMarkShader {
            fade = c_ftoi(450.0 - 450.0 * (cx.cg.time.wrapping_sub(mp.time) as f32 / 3000.0));
            if fade < 255 {
                if fade < 0 {
                    fade = 0;
                }
                if mp.verts[0].modulate[0] != 0 {
                    for j in 0..mp.poly.numVerts as usize {
                        mp.verts[j].modulate[0] = c_ftoi(mp.color[0] * fade as f32) as byte;
                        mp.verts[j].modulate[1] = c_ftoi(mp.color[1] * fade as f32) as byte;
                        mp.verts[j].modulate[2] = c_ftoi(mp.color[2] * fade as f32) as byte;
                    }
                }
            }
        }

        // fade all marks out with time
        t = mp.time.wrapping_add(MARK_TOTAL_TIME).wrapping_sub(cx.cg.time);
        if t < MARK_FADE_TIME {
            fade = 255i32.wrapping_mul(t) / MARK_FADE_TIME;
            if mp.alphaFade != 0 {
                for j in 0..mp.poly.numVerts as usize {
                    mp.verts[j].modulate[3] = fade as byte;
                }
            } else {
                for j in 0..mp.poly.numVerts as usize {
                    mp.verts[j].modulate[0] = c_ftoi(mp.color[0] * fade as f32) as byte;
                    mp.verts[j].modulate[1] = c_ftoi(mp.color[1] * fade as f32) as byte;
                    mp.verts[j].modulate[2] = c_ftoi(mp.color[2] * fade as f32) as byte;
                }
            }
        }

        trap_R_AddPolyToScene(mp.markShader, &mp.verts[..mp.poly.numVerts as usize]);
    }
}

// cg_particles.c

q3zero::zeroable! {
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct particle_s {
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
}
pub type cparticle_t = particle_s;

pub type particle_type_t = c_int;
// the C's other kinds (P_WEATHER, P_SMOKE, P_BLEED, ...) have no spawner
// that Quake III calls
pub const P_ANIM: particle_type_t = 6; // Ridah

pub const MAX_SHADER_ANIMS: usize = 32;
pub const MAX_SHADER_ANIM_FRAMES: usize = 64;

const shaderAnimNames: [Option<&CStr>; MAX_SHADER_ANIMS] = {
    let mut a: [Option<&CStr>; MAX_SHADER_ANIMS] = [None; MAX_SHADER_ANIMS];
    a[0] = Some(c"explode1");
    a
};
const shaderAnimCounts: [c_int; MAX_SHADER_ANIMS] = {
    let mut a = [0; MAX_SHADER_ANIMS];
    a[0] = 23;
    a
};
const shaderAnimSTRatio: [f32; MAX_SHADER_ANIMS] = {
    let mut a = [0.0; MAX_SHADER_ANIMS];
    a[0] = 1.0f32;
    a
};
// done.

pub const MAX_PARTICLES: usize = 1024;

/*
===============
CL_ClearParticles
===============
*/
pub fn CG_ClearParticles(cx: Cx) {
    let mut i: c_int;

    cx.particles.fill(cparticle_t::default());

    cx.particleList = ListPool::new();

    // Ridah, init the shaderAnims
    i = 0;
    while let Some(name) = shaderAnimNames[i as usize] {
        for j in 0..shaderAnimCounts[i as usize] {
            cx.shaderAnims[i as usize][j as usize] = trap_R_RegisterShader(&va!(c"%s%i", name, j + 1));
        }
        i += 1;
    }
    cx.numShaderAnims = i;
    // done.

    cx.initparticles = qtrue;
}

/// One vertex of a particle's polygon.
#[inline(always)]
fn pvert(v: &mut polyVert_t, point: &vec3_t, s: f32, t: f32, m: [byte; 4]) {
    VectorCopy(point, &mut v.xyz);
    v.st[0] = s;
    v.st[1] = t;
    v.modulate = m;
}

/*
=====================
CG_AddParticleToScene
=====================
*/
pub fn CG_AddParticleToScene(cx: Cx, p: usize, org: &vec3_t, _alpha: f32) {
    let mut verts: [polyVert_t; 4] = [polyVert_t::default(); 4];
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

    time = cx.cg.time as f32 - cx.particles[p].time;
    time2 = cx.particles[p].endtime - cx.particles[p].time;
    ratio = time / time2;
    if ratio >= 1.0f32 {
        ratio = 0.9999f32;
    }

    width = cx.particles[p].width + ratio * (cx.particles[p].endwidth - cx.particles[p].width);
    height = cx.particles[p].height + ratio * (cx.particles[p].endheight - cx.particles[p].height);

    // if we are "inside" this sprite, don't draw
    if Distance(&cx.cg.snap().ps.origin, org) < width / 1.5 {
        return;
    }

    i = cx.particles[p].shaderAnim;
    j = c_ftoi((ratio * shaderAnimCounts[cx.particles[p].shaderAnim as usize] as f32).floor());
    // the C indexes before the array with a negative frame (see the module doc)
    if j < 0 {
        j = 0;
    }
    cx.particles[p].pshader = cx.shaderAnims[i as usize][j as usize];

    if cx.particles[p].roll != 0 {
        vectoangles(&cx.cg.refdef.viewaxis[0], &mut rotate_ang);
        rotate_ang[ROLL] += cx.particles[p].roll as f32;
        AngleVectors(&rotate_ang, None, Some(&mut rr), Some(&mut ru));
    }

    sprite_quad(cx, &mut verts, p, org, width, height, &rr, &ru);

    if cx.particles[p].pshader == 0 {
        return;
    }

    trap_R_AddPolyToScene(cx.particles[p].pshader, &verts);
}

/// The quad of a P_ANIM particle: around org, along rr / ru when the
/// particle rolls, else along the view's right and up.
fn sprite_quad(
    cx: Cx,
    verts: &mut [polyVert_t; 4],
    p: usize,
    org: &vec3_t,
    width: f32,
    height: f32,
    rr: &vec3_t,
    ru: &vec3_t,
) {
    let mut point: vec3_t = [0.0; 3];
    let rolls = cx.particles[p].roll != 0;
    let m = [255, 255, 255, 255];
    let (right, up) = if rolls { (rr, ru) } else { (&cx.pvright, &cx.pvup) };

    VectorMA(org, -height, up, &mut point);
    let pt = point;
    VectorMA(&pt, -width, right, &mut point);
    pvert(&mut verts[0], &point, 0.0, 0.0, m);

    let pt = point;
    VectorMA(&pt, 2.0 * height, up, &mut point);
    pvert(&mut verts[1], &point, 0.0, 1.0, m);

    let pt = point;
    VectorMA(&pt, 2.0 * width, right, &mut point);
    pvert(&mut verts[2], &point, 1.0, 1.0, m);

    let pt = point;
    VectorMA(&pt, -2.0 * height, up, &mut point);
    pvert(&mut verts[3], &point, 1.0, 0.0, m);
}

/// Puts a particle back on the free list.
#[inline(always)]
fn free_particle(cx: Cx, n: usize) {
    cx.particleList.free(n);
    let p = &mut cx.particles[n];
    p.type_ = 0;
    p.color = 0;
    p.alpha = 0.0;
}

/*
===============
CG_AddParticles
===============
*/
pub fn CG_AddParticles(cx: Cx) {
    let mut alpha: f32;
    let mut time: f32;
    let mut time2: f32;
    let mut org: vec3_t = [0.0; 3];

    if cx.initparticles == 0 {
        CG_ClearParticles(cx);
    }

    VectorCopy(&cx.cg.refdef.viewaxis[1], &mut cx.pvright);
    VectorCopy(&cx.cg.refdef.viewaxis[2], &mut cx.pvup);

    let mut i = cx.particleList.newest();
    while let Some(n) = i {
        i = cx.particleList.older(n);
        let p = cx.particles[n];

        time = (cx.cg.time as f32 - p.time) * 0.001;

        alpha = p.alpha + time * p.alphavel;
        if alpha <= 0.0 {
            // faded out
            free_particle(cx, n);
            continue;
        }

        // every particle is a P_ANIM one
        if cx.cg.time as f32 > p.endtime {
            free_particle(cx, n);
            continue;
        }

        if alpha > 1.0 {
            alpha = 1.0;
        }

        time2 = time * time;

        org[0] = p.org[0] + p.vel[0] * time + p.accel[0] * time2;
        org[1] = p.org[1] + p.vel[1] * time + p.accel[1] * time2;
        org[2] = p.org[2] + p.vel[2] * time + p.accel[2] * time2;

        CG_AddParticleToScene(cx, n, &org, alpha);
    }
}

/// Takes a particle off the free list onto the front of the active one:
/// the start of every particle spawner. None when there is no free one,
/// or before CG_ClearParticles has made the lists.
#[inline(always)]
fn take_particle(cx: Cx) -> Option<usize> {
    if cx.initparticles == 0 {
        return None;
    }
    cx.particleList.alloc()
}

/*
======================
CG_ParticleExplosion
======================
*/
pub fn CG_ParticleExplosion(
    cx: Cx,
    animStr: &CStr,
    origin: &vec3_t,
    vel: &vec3_t,
    mut duration: c_int,
    sizeStart: c_int,
    sizeEnd: c_int,
) {
    let mut anim: usize;

    // find the animation string
    anim = 0;
    while let Some(name) = shaderAnimNames[anim] {
        if Q_stricmp(animStr, name) == 0 {
            break;
        }
        anim += 1;
    }
    if shaderAnimNames[anim].is_none() {
        cg_error!(c"CG_ParticleExplosion: unknown animation string: %s\n", animStr);
        return;
    }

    let Some(n) = take_particle(cx) else { return };
    let time = cx.cg.time;
    let p = &mut cx.particles[n];
    p.time = time as f32;
    p.alpha = 0.5;
    p.alphavel = 0.0;

    if duration < 0 {
        duration = duration.wrapping_mul(-1);
        p.roll = 0;
    } else {
        p.roll = c_ftoi(crandom() * 179.0);
    }

    p.shaderAnim = anim as c_int;

    p.width = sizeStart as f32;
    p.height = sizeStart as f32 * shaderAnimSTRatio[anim]; // for sprites that are stretch in either direction

    p.endheight = sizeEnd as f32;
    p.endwidth = sizeEnd as f32 * shaderAnimSTRatio[anim];

    p.endtime = time.wrapping_add(duration) as f32;

    p.type_ = P_ANIM;

    VectorCopy(origin, &mut p.org);
    VectorCopy(vel, &mut p.vel);
    VectorClear(&mut p.accel);
}

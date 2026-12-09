//! tr_flares.c: light flares. A surface flagged as flaring (and, with
//! r_flares, each dlight) records where its midpoint should be on screen;
//! after the view's opaque surfaces are drawn the depth buffer is read back
//! at each flare to see whether it is hidden, and the visible ones are
//! drawn as screen-aligned quads, fading in and out over frames.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
use crate::shared::*;
use crate::tr_backend::backEnd;
use crate::tr_init::{glState, r_flareFade, r_flareSize, r_flares};
use crate::tr_main::{R_TransformClipToWindow, R_TransformModelToClip, tr};
use crate::tr_shade::{RB_BeginSurface, RB_EndSurface, tess};

/*
=============================================================================

LIGHT FLARES

A light flare is an effect that takes place inside the eye when bright light
sources are visible.  The size of the flare reletive to the screen is nearly
constant, irrespective of distance, but the intensity should be proportional to the
projected area of the light source.

A surface that has been flagged as having a light flare will calculate the depth
buffer value that it's midpoint should have when the surface is added.

After all opaque surfaces have been rendered, the depth buffer is read back for
each flare in view.  If the point has not been obscured by a closer surface, the
flare should be drawn.

Surfaces that have a repeated texture should never be flagged as flaring, because
there will only be a single flare added at the midpoint of the polygon.

To prevent abrupt popping, the intensity of the flare is interpolated up and
down as it changes visibility.  This involves scene to scene state, unlike almost
all other aspects of the renderer, and is complicated by the fact that a single
frame may have multiple scenes.

RB_RenderFlares() will be called once per view (twice in a mirrored scene, potentially
up to five or more times in a frame with 3D status bar icons).

=============================================================================
*/

// flare states maintain visibility over multiple frames for fading
// layers: view, mirror, menu

const MAX_FLARES: usize = 128;

pub(crate) static mut r_flareStructs: [flare_t; MAX_FLARES] = unsafe { zeroed() };
pub(crate) static mut r_activeFlares: *mut flare_t = null_mut();
pub(crate) static mut r_inactiveFlares: *mut flare_t = null_mut();

/*
==================
R_ClearFlares
==================
*/
#[no_mangle]
pub unsafe extern "C" fn R_ClearFlares() {
    Com_Memset(addr_of_mut!(r_flareStructs) as *mut c_void, 0, size_of::<[flare_t; MAX_FLARES]>());
    r_activeFlares = null_mut();
    r_inactiveFlares = null_mut();

    for i in 0..MAX_FLARES {
        r_flareStructs[i].next = r_inactiveFlares;
        r_inactiveFlares = addr_of_mut!(r_flareStructs[i]);
    }
}

/*
==================
RB_AddFlare

This is called at surface tesselation time
==================
*/
#[no_mangle]
pub unsafe extern "C" fn RB_AddFlare(
    surface: *mut c_void,
    fogNum: c_int,
    point: *mut vec_t,
    color: *mut vec_t,
    normal: *mut vec_t,
) {
    let mut f: *mut flare_t;
    let mut local: vec3_t = [0.0; 3];
    let d: f32;
    let mut eye: vec4_t = [0.0; 4];
    let mut clip: vec4_t = [0.0; 4];
    let mut normalized: vec4_t = [0.0; 4];
    let mut window: vec4_t = [0.0; 4];

    backEnd.pc.c_flareAdds = backEnd.pc.c_flareAdds.wrapping_add(1);

    // if the point is off the screen, don't bother adding it
    // calculate screen coordinates and depth
    R_TransformModelToClip(
        point,
        backEnd.or.modelMatrix.as_ptr(),
        backEnd.viewParms.projectionMatrix.as_ptr(),
        eye.as_mut_ptr(),
        clip.as_mut_ptr(),
    );

    // check to see if the point is completely off screen
    for i in 0..3 {
        if clip[i] >= clip[3] || clip[i] <= -clip[3] {
            return;
        }
    }

    R_TransformClipToWindow(clip.as_ptr(), addr_of!(backEnd.viewParms), normalized.as_mut_ptr(), window.as_mut_ptr());

    if window[0] < 0.0
        || window[0] >= backEnd.viewParms.viewportWidth as f32
        || window[1] < 0.0
        || window[1] >= backEnd.viewParms.viewportHeight as f32
    {
        return; // shouldn't happen, since we check the clip[] above, except for FP rounding
    }

    // see if a flare with a matching surface, scene, and view exists
    f = r_activeFlares;
    while !f.is_null() {
        if (*f).surface == surface
            && (*f).frameSceneNum == backEnd.viewParms.frameSceneNum
            && (*f).inPortal == backEnd.viewParms.isPortal
        {
            break;
        }
        f = (*f).next;
    }

    // allocate a new one
    if f.is_null() {
        if r_inactiveFlares.is_null() {
            // the list is completely full
            return;
        }
        f = r_inactiveFlares;
        r_inactiveFlares = (*r_inactiveFlares).next;
        (*f).next = r_activeFlares;
        r_activeFlares = f;

        (*f).surface = surface;
        (*f).frameSceneNum = backEnd.viewParms.frameSceneNum;
        (*f).inPortal = backEnd.viewParms.isPortal;
        (*f).addedFrame = -1;
    }

    if (*f).addedFrame != backEnd.viewParms.frameCount.wrapping_sub(1) {
        (*f).visible = qfalse;
        (*f).fadeTime = backEnd.refdef.time.wrapping_sub(2000);
    }

    (*f).addedFrame = backEnd.viewParms.frameCount;
    (*f).fogNum = fogNum;

    VectorCopy(color, &mut (*f).color);

    // fade the intensity of the flare down as the
    // light surface turns away from the viewer
    if !normal.is_null() {
        VectorSubtract(&backEnd.viewParms.or.origin, point, &mut local);
        VectorNormalizeFast(&mut local);
        d = DotProduct(&local, normal);
        VectorScale(addr_of_mut!((*f).color), d, addr_of_mut!((*f).color));
    }

    // save info needed to test
    (*f).windowX = c_ftoi(backEnd.viewParms.viewportX as f32 + window[0]);
    (*f).windowY = c_ftoi(backEnd.viewParms.viewportY as f32 + window[1]);

    (*f).eyeZ = eye[2];
}

/*
==================
RB_AddDlightFlares
==================
*/
#[no_mangle]
pub unsafe extern "C" fn RB_AddDlightFlares() {
    let mut l: *mut dlight_t;
    let mut j: c_int;
    let mut k: usize;
    let mut fog: *mut fog_t;

    if (*r_flares).integer == 0 {
        return;
    }

    l = backEnd.refdef.dlights;
    fog = (*tr.world).fogs;
    let _ = fog;
    for _i in 0..backEnd.refdef.num_dlights {
        // find which fog volume the light is in
        j = 1;
        while j < (*tr.world).numfogs {
            fog = (*tr.world).fogs.add(j as usize);
            k = 0;
            while k < 3 {
                if (*l).origin[k] < (*fog).bounds[0][k] || (*l).origin[k] > (*fog).bounds[1][k] {
                    break;
                }
                k += 1;
            }
            if k == 3 {
                break;
            }
            j += 1;
        }
        if j == (*tr.world).numfogs {
            j = 0;
        }

        RB_AddFlare(
            l as *mut c_void,
            j,
            (*l).origin.as_mut_ptr(),
            (*l).color.as_mut_ptr(),
            null_mut(),
        );
        l = l.add(1);
    }
}

/*
===============================================================================

FLARE BACK END

===============================================================================
*/

/*
==================
RB_TestFlare
==================
*/
pub(crate) unsafe fn RB_TestFlare(f: *mut flare_t) {
    let mut depth: f32 = 0.0;
    let visible: qboolean;
    let mut fade: f32;
    let screenZ: f32;

    backEnd.pc.c_flareTests = backEnd.pc.c_flareTests.wrapping_add(1);

    // doing a readpixels is as good as doing a glFinish(), so
    // don't bother with another sync
    glState.finishCalled = qfalse;

    // read back the z buffer contents
    qgl!(qglReadPixels(
        (*f).windowX,
        (*f).windowY,
        1,
        1,
        GL_DEPTH_COMPONENT,
        GL_FLOAT,
        addr_of_mut!(depth) as *mut c_void
    ));

    screenZ = backEnd.viewParms.projectionMatrix[14]
        / ((2.0f32 * depth - 1.0f32) * backEnd.viewParms.projectionMatrix[11] - backEnd.viewParms.projectionMatrix[10]);

    visible = ((-(*f).eyeZ - -screenZ) < 24.0) as qboolean;

    if visible != 0 {
        if (*f).visible == 0 {
            (*f).visible = qtrue;
            (*f).fadeTime = backEnd.refdef.time.wrapping_sub(1);
        }
        fade = (backEnd.refdef.time.wrapping_sub((*f).fadeTime) as f32 / 1000.0f32) * (*r_flareFade).value;
    } else {
        if (*f).visible != 0 {
            (*f).visible = qfalse;
            (*f).fadeTime = backEnd.refdef.time.wrapping_sub(1);
        }
        fade = 1.0f32 - (backEnd.refdef.time.wrapping_sub((*f).fadeTime) as f32 / 1000.0f32) * (*r_flareFade).value;
    }

    if fade < 0.0 {
        fade = 0.0;
    }
    if fade > 1.0 {
        fade = 1.0;
    }

    (*f).drawIntensity = fade;
}

/*
==================
RB_RenderFlare
==================
*/
pub(crate) unsafe fn RB_RenderFlare(f: *mut flare_t) {
    let size: f32;
    let mut color: vec3_t = [0.0; 3];
    let mut iColor: [c_int; 3] = [0; 3];

    backEnd.pc.c_flareRenders = backEnd.pc.c_flareRenders.wrapping_add(1);

    VectorScale(&(*f).color, (*f).drawIntensity * tr.identityLight, &mut color);
    iColor[0] = c_ftoi(color[0] * 255.0);
    iColor[1] = c_ftoi(color[1] * 255.0);
    iColor[2] = c_ftoi(color[2] * 255.0);

    size = backEnd.viewParms.viewportWidth as f32 * ((*r_flareSize).value / 640.0f32 + 8.0 / -(*f).eyeZ);

    RB_BeginSurface(tr.flareShader, (*f).fogNum);

    // FIXME: use quadstamp?
    let corners: [(f32, f32, f32, f32); 4] = [
        ((*f).windowX as f32 - size, (*f).windowY as f32 - size, 0.0, 0.0),
        ((*f).windowX as f32 - size, (*f).windowY as f32 + size, 0.0, 1.0),
        ((*f).windowX as f32 + size, (*f).windowY as f32 + size, 1.0, 1.0),
        ((*f).windowX as f32 + size, (*f).windowY as f32 - size, 1.0, 0.0),
    ];
    for (x, y, s, t) in corners {
        let n = tess.numVertexes as usize;
        tess.xyz[n][0] = x;
        tess.xyz[n][1] = y;
        tess.texCoords[n][0][0] = s;
        tess.texCoords[n][0][1] = t;
        tess.vertexColors[n][0] = iColor[0] as byte;
        tess.vertexColors[n][1] = iColor[1] as byte;
        tess.vertexColors[n][2] = iColor[2] as byte;
        tess.vertexColors[n][3] = 255;
        tess.numVertexes += 1;
    }

    for v in [0, 1, 2, 0, 2, 3] {
        tess.indexes[tess.numIndexes as usize] = v;
        tess.numIndexes += 1;
    }

    RB_EndSurface();
}

/*
==================
RB_RenderFlares

Because flares are simulating an occular effect, they should be drawn after
everything (all views) in the entire frame has been drawn.

Because of the way portals use the depth buffer to mark off areas, the
needed information would be lost after each view, so we are forced to draw
flares after each view.

The resulting artifact is that flares in mirrors or portals don't dim properly
when occluded by something in the main view, and portal flares that should
extend past the portal edge will be overwritten.
==================
*/
#[no_mangle]
pub unsafe extern "C" fn RB_RenderFlares() {
    let mut f: *mut flare_t;
    let mut prev: *mut *mut flare_t;
    let mut draw: qboolean;

    if (*r_flares).integer == 0 {
        return;
    }

    //	RB_AddDlightFlares();

    // perform z buffer readback on each flare in this view
    draw = qfalse;
    prev = addr_of_mut!(r_activeFlares);
    loop {
        f = *prev;
        if f.is_null() {
            break;
        }
        // throw out any flares that weren't added last frame
        if (*f).addedFrame < backEnd.viewParms.frameCount.wrapping_sub(1) {
            *prev = (*f).next;
            (*f).next = r_inactiveFlares;
            r_inactiveFlares = f;
            continue;
        }

        // don't draw any here that aren't from this scene / portal
        (*f).drawIntensity = 0.0;
        if (*f).frameSceneNum == backEnd.viewParms.frameSceneNum && (*f).inPortal == backEnd.viewParms.isPortal {
            RB_TestFlare(f);
            if (*f).drawIntensity != 0.0 {
                draw = qtrue;
            } else {
                // this flare has completely faded out, so remove it from the chain
                *prev = (*f).next;
                (*f).next = r_inactiveFlares;
                r_inactiveFlares = f;
                continue;
            }
        }

        prev = addr_of_mut!((*f).next);
    }

    if draw == 0 {
        return; // none visible
    }

    if backEnd.viewParms.isPortal != 0 {
        qgl!(qglDisable(GL_CLIP_PLANE0));
    }

    qgl!(qglPushMatrix());
    qgl!(qglLoadIdentity());
    qgl!(qglMatrixMode(GL_PROJECTION));
    qgl!(qglPushMatrix());
    qgl!(qglLoadIdentity());
    qgl!(qglOrtho(
        backEnd.viewParms.viewportX as f64,
        backEnd.viewParms.viewportX.wrapping_add(backEnd.viewParms.viewportWidth) as f64,
        backEnd.viewParms.viewportY as f64,
        backEnd.viewParms.viewportY.wrapping_add(backEnd.viewParms.viewportHeight) as f64,
        -99999.0,
        99999.0
    ));

    f = r_activeFlares;
    while !f.is_null() {
        if (*f).frameSceneNum == backEnd.viewParms.frameSceneNum
            && (*f).inPortal == backEnd.viewParms.isPortal
            && (*f).drawIntensity != 0.0
        {
            RB_RenderFlare(f);
        }
        f = (*f).next;
    }

    qgl!(qglPopMatrix());
    qgl!(qglMatrixMode(GL_MODELVIEW));
    qgl!(qglPopMatrix());
}

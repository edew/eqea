//! The client's per-frame state hash (q3host's `Client::state_hash`): the
//! connection, the server time, the last snapshot with its entities, the
//! usercmds, the view angles, the game state's configstrings, and every
//! refdef the cgame handed to R_RenderScene this frame (the cgame's
//! prediction is invisible to the engine, but it shows in what it draws).
//!
//! Left out: cvars, the console, renderer and sound handles, `cls.realtime`
//! and the other wall-clock fields, the server and ping lists, downloads,
//! caches and the demo bookkeeping.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use q3core::hash::StateHasher;

use crate::types::*;

// The refdefs of this frame so far: reset by [`begin_frame`] (CL_Frame's
// start), folded into the hash by [`state_hash`]. Its own Global, since the
// cgame draws while the client state is released.
q3shared::global!(static FRAME: FrameRefdefs = FrameRefdefs { h: StateHasher::new(), count: 0 };);

struct FrameRefdefs {
    h: StateHasher,
    count: u32,
}

/// CL_Frame is starting: forget the last frame's refdefs
pub fn begin_frame() {
    let mut f = FRAME.enter();
    f.h = StateHasher::new();
    f.count = 0;
}

/// The cgame submitted a scene: hash its refdef (the view, so the
/// prediction)
pub(crate) fn note_refdef(fd: &refdef_t) {
    let mut f = FRAME.enter();
    let mut h = f.h;
    refdef(&mut h, fd);
    f.h = h;
    f.count += 1;
}

fn refdef(h: &mut StateHasher, fd: &refdef_t) {
    let (x, y, w, ht, fx, fy) = (fd.x, fd.y, fd.width, fd.height, fd.fov_x, fd.fov_y);
    h.i32(x);
    h.i32(y);
    h.i32(w);
    h.i32(ht);
    h.f32(fx);
    h.f32(fy);
    let org = fd.vieworg;
    h.f32s(&org);
    let axis = fd.viewaxis;
    for a in axis {
        h.f32s(&a);
    }
    h.i32(fd.time);
    h.i32(fd.rdflags);
    let mask = fd.areamask;
    h.bytes(&mask);
}

fn ps(h: &mut StateHasher, p: &playerState_t) {
    let p = *p;
    h.i32(p.commandTime);
    h.i32(p.pm_type);
    h.i32(p.bobCycle);
    h.i32(p.pm_flags);
    h.i32(p.pm_time);
    h.f32s(&p.origin);
    h.f32s(&p.velocity);
    h.i32(p.weaponTime);
    h.i32(p.gravity);
    h.i32(p.speed);
    h.i32s(&p.delta_angles);
    h.i32(p.groundEntityNum);
    h.i32(p.legsTimer);
    h.i32(p.legsAnim);
    h.i32(p.torsoTimer);
    h.i32(p.torsoAnim);
    h.i32(p.movementDir);
    h.f32s(&p.grapplePoint);
    h.i32(p.eFlags);
    h.i32(p.eventSequence);
    h.i32s(&p.events);
    h.i32s(&p.eventParms);
    h.i32(p.externalEvent);
    h.i32(p.externalEventParm);
    h.i32(p.externalEventTime);
    h.i32(p.clientNum);
    h.i32(p.weapon);
    h.i32(p.weaponstate);
    h.f32s(&p.viewangles);
    h.i32(p.viewheight);
    h.i32(p.damageEvent);
    h.i32(p.damageYaw);
    h.i32(p.damagePitch);
    h.i32(p.damageCount);
    h.i32s(&p.stats);
    h.i32s(&p.persistant);
    h.i32s(&p.powerups);
    h.i32s(&p.ammo);
    h.i32(p.generic1);
    h.i32(p.loopSound);
    h.i32(p.jumppad_ent);
    h.i32(p.ping);
    h.i32(p.pmove_framecount);
    h.i32(p.jumppad_frame);
    h.i32(p.entityEventSequence);
}

fn trajectory(h: &mut StateHasher, t: &trajectory_t) {
    let t = *t;
    h.u32(t.trType);
    h.i32(t.trTime);
    h.i32(t.trDuration);
    h.f32s(&t.trBase);
    h.f32s(&t.trDelta);
}

fn entity(h: &mut StateHasher, e: &entityState_t) {
    let e = *e;
    h.i32(e.number);
    h.i32(e.eType);
    h.i32(e.eFlags);
    trajectory(h, &e.pos);
    trajectory(h, &e.apos);
    h.i32(e.time);
    h.i32(e.time2);
    h.f32s(&e.origin);
    h.f32s(&e.origin2);
    h.f32s(&e.angles);
    h.f32s(&e.angles2);
    h.i32(e.otherEntityNum);
    h.i32(e.otherEntityNum2);
    h.i32(e.groundEntityNum);
    h.i32(e.constantLight);
    h.i32(e.loopSound);
    h.i32(e.modelindex);
    h.i32(e.modelindex2);
    h.i32(e.clientNum);
    h.i32(e.frame);
    h.i32(e.solid);
    h.i32(e.event);
    h.i32(e.eventParm);
    h.i32(e.powerups);
    h.i32(e.weapon);
    h.i32(e.legsAnim);
    h.i32(e.torsoAnim);
    h.i32(e.generic1);
}

fn usercmd(h: &mut StateHasher, c: &usercmd_t) {
    let c = *c;
    h.i32(c.serverTime);
    h.i32s(&c.angles);
    h.i32(c.buttons);
    h.u8(c.weapon);
    h.u8(c.forwardmove as u8);
    h.u8(c.rightmove as u8);
    h.u8(c.upmove as u8);
}

/// A section's domain tag, so a value moving between sections changes the hash
fn tag(h: &mut StateHasher, t: &[u8; 4]) {
    h.bytes(t);
}

/// The hash of the client's state and this frame's refdefs
pub(crate) fn state_hash(s: &ClState) -> u64 {
    let mut h = StateHasher::new();
    let (cls, cl, clc) = (&s.cls, &s.cl, &s.clc);

    tag(&mut h, b"CONN");
    h.u32(cls.state);
    h.i32(cls.keyCatchers);
    h.i32(cls.framecount);
    h.i32(clc.clientNum);
    h.i32(clc.challenge);
    h.i32(clc.checksumFeed);
    h.i32(clc.reliableSequence);
    h.i32(clc.reliableAcknowledge);
    h.i32(clc.serverMessageSequence);
    h.i32(clc.serverCommandSequence);
    h.i32(clc.lastExecutedServerCommand);
    h.i32(clc.netchan.dropped);
    h.i32(clc.netchan.qport);
    h.i32(clc.netchan.incomingSequence);
    h.i32(clc.netchan.outgoingSequence);
    h.i32(cl.serverId);
    h.i32(s.cl_connectedToPureServer);

    tag(&mut h, b"TIME");
    h.i32(cl.serverTime);
    h.i32(cl.oldServerTime);
    h.i32(cl.oldFrameServerTime);
    h.i32(cl.serverTimeDelta);
    h.i32(cl.timeoutcount);
    h.i32(cl.extrapolatedSnapshot as i32);
    h.i32(cl.newSnapshots as i32);

    tag(&mut h, b"SNAP");
    let snap = cl.snap;
    h.i32(snap.valid as i32);
    if snap.valid != 0 {
        h.i32(snap.snapFlags);
        h.i32(snap.serverTime);
        h.i32(snap.messageNum);
        h.i32(snap.deltaNum);
        h.i32(snap.ping);
        h.bytes(&snap.areamask);
        h.i32(snap.cmdNum);
        h.i32(snap.serverCommandNum);
        ps(&mut h, &snap.ps);
        let n = snap.numEntities.clamp(0, MAX_ENTITIES_IN_SNAPSHOT);
        h.i32(n);
        for i in 0..n {
            let idx = (snap.parseEntitiesNum.wrapping_add(i) & (MAX_PARSE_ENTITIES - 1)) as usize;
            entity(&mut h, &cl.parseEntities[idx]);
        }
    }

    tag(&mut h, b"CMDS");
    h.i32(cl.cmdNumber);
    h.i32(cl.cgameUserCmdValue);
    h.f32(cl.cgameSensitivity);
    for i in 0..4 {
        usercmd(&mut h, &cl.cmds[(cl.cmdNumber.wrapping_sub(i) & (CMD_BACKUP - 1)) as usize]);
    }
    let va = cl.viewangles;
    h.f32s(&va);
    let (mdx, mdy, mi, joy) = (cl.mouseDx, cl.mouseDy, cl.mouseIndex, cl.joystickAxis);
    h.i32s(&mdx);
    h.i32s(&mdy);
    h.i32(mi);
    h.i32s(&joy);

    tag(&mut h, b"GAME");
    let gs = &cl.gameState;
    let (count, offs) = (gs.dataCount, gs.stringOffsets);
    let count = count.clamp(0, 16000);
    h.i32(count);
    h.i32s(&offs);
    let data = gs.stringData;
    for &b in &data[..count as usize] {
        h.u8(b as u8);
    }

    tag(&mut h, b"REFD");
    let f = FRAME.enter();
    h.u32(f.count);
    h.u64(f.h.finish());
    h.finish()
}

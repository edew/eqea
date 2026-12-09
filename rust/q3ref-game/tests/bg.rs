//! bg_misc.c, bg_pmove.c and bg_slidemove.c (rust/q3bg/bg_*.rs) against id's
//! C: both game modules are loaded (the C reference and the Rust port, for
//! baseq3 and for missionpack) and every exported bg function is called in
//! both with the same input, comparing return values, every output struct
//! word by word (floats by their bits; two NaNs count as equal, whatever
//! their payload), the module globals they leave (pml, c_pmove), the
//! printed text, Com_Errors, and for Pmove the sequence of trace and
//! pointcontents callbacks with their arguments.
//!
//! - Tables: bg_itemlist (every string and number), bg_numItems, eventnames.
//! - BG_EvaluateTrajectory / BG_EvaluateTrajectoryDelta: every trType
//!   (also invalid ones: the Com_Error), random times and vectors.
//! - BG_FindItem (names of the list in any case, and others),
//!   BG_FindItemForPowerup / Holdable / Weapon over all values and out of
//!   range ones (the Com_Errors).
//! - BG_CanItemBeGrabbed: every item index (and out of range), every
//!   gametype, random player states and team items.
//! - BG_PlayerTouchesItem, BG_TouchJumpPad,
//!   BG_AddPredictableEventToPlayerstate, BG_PlayerStateToEntityState and
//!   ...ExtraPolate (the whole entityState_t and playerState_t),
//!   PM_UpdateViewAngles.
//! - Pmove: random but plausible player states (every pm_type, pm_flags,
//!   weapons and weapon states, ammo, powerups, health, timers, velocities
//!   up to huge ones) and sequences of usercmd_t (msec 0..200 and beyond,
//!   pmove_fixed / pmove_msec, buttons, weapon changes, noFootsteps,
//!   gauntlet hits, debugLevel for the prints), the pmove_t callbacks backed
//!   by (a) the Rust collision map (qcommon::cm) on maps of pak0.pk3,
//!   starting at spawn points, item spots, water and random open points,
//!   so players walk, fall, jump, step, slide, crouch and swim (Quake III's
//!   Pmove has no ladders), and (b) synthetic traces and contents (random
//!   fractions, planes, startsolid / allsolid, surface flags, contents).
//!   After every Pmove: the whole playerState_t, the pmove_t outputs
//!   (numtouch, touchents, mins / maxs, watertype / waterlevel, xyspeed,
//!   the cmd it changes), pml, c_pmove, the callback log and the printed
//!   text; then BG_PlayerStateToEntityState on the result.
//!
//! trap_SnapVector: Pmove calls the trap (G_SNAPVECTOR), not the SnapVector
//! macro; the handler here rounds as the engine's Sys_SnapVector (lrintf).
//! The bg files do not use rand().
//!
//! BG_CASES scales the number of cases (default 1); with the defaults the
//! Pmove tests make about 28000 Pmove calls per module. The maps need
//! pak0.pk3 ($Q3H_PAKS or the Steam default); without it the map test is
//! skipped.
//!
//! Planted bugs (each a one-line change to the port, run against these
//! tests, then reverted): see the table at the end of this comment.
//!
//! Caught 26 of 32. Each id, what was planted, and the tests that failed:
//!
//! | id  | planted bug                                          | caught by                   |
//! |-----|------------------------------------------------------|-----------------------------|
//! | s1  | PM_SlideMove: 3 bumps instead of 4                   | pmove_maps, pmove_synthetic |
//! | s2  | PM_SlideMove: time_left -= fraction (not scaled)     | pmove_maps, pmove_synthetic |
//! | s3  | PM_SlideMove: `into >= 0.1` in float                 | survived (equivalent)       |
//! | s4  | PM_SlideMove: same-plane test `> 0.99` -> `>=`       | survived (equivalent)       |
//! | s5  | PM_SlideMove: crease test `>= 0` -> `> 0`            | pmove_maps, pmove_synthetic |
//! | s6  | PM_SlideMove: `pm_time != 0` -> `> 1`                | pmove_maps, pmove_synthetic |
//! | s7  | PM_StepSlideMove: EV_STEP_4 bound 7 -> 8             | pmove_maps, pmove_synthetic |
//! | s8  | PM_StepSlideMove: final clip skipped                 | pmove_maps, pmove_synthetic |
//! | s9  | PM_SlideMove: `(v + end) * 0.5` in float             | survived (equivalent)       |
//! | p1  | PM_Accelerate: no clamp to addspeed                  | pmove_maps, pmove_synthetic |
//! | p2  | PM_CmdScale: 127 -> 128                              | pmove_maps, pmove_synthetic |
//! | p3  | PM_GroundTrace: MIN_WALK_NORMAL as the double 0.7    | pmove_synthetic             |
//! | p4  | PM_CheckJump: `upmove < 10` -> `<= 10`               | pmove_maps, pmove_synthetic |
//! | p5  | PM_Footsteps: bobCycle `& 127`                       | pmove_maps, pmove_synthetic |
//! | p6  | PM_DropTimers: `>=` -> `>`                           | pmove_maps, pmove_synthetic |
//! | p7  | PmoveSingle: msec clamp 200 -> 199                   | pmove_maps, pmove_synthetic |
//! | p8  | PM_SetWaterLevel: sample1 = sample2 / 3              | pmove_maps, pmove_synthetic |
//! | p9  | PM_Weapon: railgun 1400 ms                           | pmove_maps                  |
//! | p10 | PM_WalkMove: pml.right not normalised                | pmove_maps, pmove_synthetic |
//! | p11 | PM_GroundTrace: kickoff bound 10 -> 1                | pmove_maps, pmove_synthetic |
//! | p12 | PM_Friction: `waterlevel <= 1` -> `< 1`              | pmove_maps, pmove_synthetic |
//! | p13 | PM_CrashLand: `delta * delta * 0.0001` in float      | survived (boundary only)    |
//! | p14 | PM_UpdateViewAngles: -16000 -> -16001                | pmove_maps, pmove_synthetic |
//! | p15 | PM_AirMove: wishvel loop to 3                        | survived (equivalent)       |
//! | p16 | PM_CorrectAllSolid: 0.25 -> 0.5                      | pmove_maps, pmove_synthetic |
//! | p17 | PM_NoclipMove: `pm_friction * 1.5` in float          | survived (equivalent)       |
//! | p18 | PmoveSingle: corpse tracemask `<= 0` -> `< 0`        | pmove_synthetic             |
//! | p19 | PM_GroundTrace kickoff: `forwardmove >= 0` -> `> 0`  | pmove_maps, pmove_synthetic |
//! | m1  | BG_EvaluateTrajectory: gravity term in float         | trajectories                |
//! | m2  | BG_CanItemBeGrabbed: `modelindex2 != 0` -> `> 1`     | can_item_be_grabbed         |
//! | m3  | ...ExtraPolate: never snaps                          | playerstate_conversions     |
//! | m4  | BG_PlayerTouchesItem: -50 -> -44                     | touches_item                |
//!
//! The survivors:
//! - s3: 0.1f is the first float above the double 0.1, so for a float x,
//!   `x >= 0.1f` and `(double)x >= 0.1` always agree.
//! - s4: 0.99 is not a float, so a float dot product never equals it.
//! - s9: multiplying by 0.5 is exact in float (except for subnormals).
//! - p13: the float and double products differ by an ulp at most. delta is
//!   not stored; it only picks the landing event at the bounds 1, 7, 40 and
//!   60. A difference shows only when an ulp straddles one of those bounds,
//!   and no case did.
//! - p15: PM_AirMove sets wishvel[2] = 0 right after the loop.
//! - p17: pm_friction is 6, and 6 * 1.5 = 9 exactly in float and in double.
//!
//! m2 survived the first round: CTF, a red-team player and a red flag
//! together were too rare. Team items and GT_CTF are now weighted, and m2 is
//! caught. p3 found a real bug in the port first: bindgen had typed
//! MIN_WALK_NORMAL and OVERCLIP as doubles. It was then kept as a planted bug.

#![allow(static_mut_refs, non_snake_case, non_upper_case_globals, non_camel_case_types, clippy::all)]

use std::ffi::{c_char, c_int, CStr, CString};
use std::mem::{offset_of, size_of, zeroed};
use std::ptr::{addr_of, addr_of_mut};
use std::sync::{Mutex, MutexGuard, OnceLock};

use proptest::prelude::*;
use proptest::test_runner::{Config, TestCaseError, TestRunner};
use q3ref::*;
use q3ref_game::*;

#[path = "../../qcommon/tests/common/mod.rs"]
mod common;

/// The game's headers (the q3bg modules the port uses), included here
/// rather than through the q3game crate: linking q3game's C (g_main.c's
/// Com_Error ...) into this binary would clash with q3ref's engine shims,
/// which qcommon's collision map needs.
#[path = "../../q3bg"]
mod g {
    #![allow(dead_code, non_snake_case, non_camel_case_types, non_upper_case_globals, unused_imports, unexpected_cfgs, clippy::all)]
    pub use std::ffi::{c_char, c_double, c_float, c_int, c_long, c_schar, c_short, c_uchar, c_uint, c_ulong, c_ushort, c_void};

    /// What the headers' inline functions use of q3shared.
    pub mod q3shared {
        pub fn c_ftoi(f: f32) -> i32 {
            if f.is_nan() || f >= 2_147_483_648.0 || f < -2_147_483_648.0 {
                i32::MIN
            } else {
                f as i32
            }
        }
        pub mod q_math {
            pub const M_PI: f64 = std::f64::consts::PI;
            pub fn Q_rsqrt(x: f32) -> f32 {
                1.0 / x.sqrt()
            }
        }
        pub mod libc {
            pub unsafe fn rand() -> i32 {
                unreachable!("the tests do not call random()")
            }
        }
    }

    // q_shared_h's random() calls its parent's rand (the module's own)
    pub use q3shared::libc::rand;

    #[path = "q_shared_h.rs"]
    pub mod q_shared_h;
    #[path = "surfaceflags_h.rs"]
    pub mod surfaceflags_h;
    #[path = "bg_public_h.rs"]
    pub mod bg_public_h;
    #[path = "bg_local_h.rs"]
    pub mod bg_local_h;
    pub use bg_local_h::*;
    pub use bg_public_h::*;
    pub use q_shared_h::*;
    pub use surfaceflags_h::*;

    // g_public.h's gameImport_t numbers the handler answers
    pub const G_PRINT: c_int = 0;
    pub const G_ERROR: c_int = 1;
    pub const G_SNAPVECTOR: c_int = 42;
}

type playerState_t = g::playerState_t;
type entityState_t = g::entityState_t;
type pmove_t = g::pmove_t;
type trace_t = g::trace_t;
type usercmd_t = g::usercmd_t;
type gitem_t = g::gitem_t;

// ---------------------------------------------------------------------------
// the modules and the engine side

/// One C module and its Rust port.
struct Pair {
    c: Module,
    r: Module,
    mp: bool,
}

impl Pair {
    fn side(&self, rust: bool) -> &Module {
        if rust {
            &self.r
        } else {
            &self.c
        }
    }
    fn name(&self) -> &'static str {
        if self.mp {
            "missionpack"
        } else {
            "baseq3"
        }
    }
}

static PAIRS: OnceLock<[Pair; 2]> = OnceLock::new();
static LOCK: Mutex<()> = Mutex::new(());

type DllEntry = unsafe extern "C" fn(unsafe extern "C" fn(isize, ...) -> isize);

fn pairs() -> &'static [Pair; 2] {
    PAIRS.get_or_init(|| unsafe {
        q3rg_set_handler(handler);
        let mk = |mp: bool| {
            let p = Pair { c: Module::load(c_module_path(mp)), r: Module::load(rust_module_path(mp)), mp };
            for m in [&p.c, &p.r] {
                m.func::<DllEntry>("dllEntry")(q3rg_syscall);
            }
            p
        };
        [mk(false), mk(true)]
    })
}

fn lock() -> MutexGuard<'static, ()> {
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// What a call did, in order: printed text, errors, syscalls, callbacks.
#[derive(Debug, Clone, PartialEq)]
enum Ev {
    Print(String),
    Error(String),
    Snap([u32; 3]),
    Syscall(isize),
    Trace { start: [u32; 3], mins: [u32; 3], maxs: [u32; 3], end: [u32; 3], pass: i32, mask: i32 },
    Contents { p: [u32; 3], pass: i32 },
}

static mut LOG: Vec<Ev> = Vec::new();

fn take_log() -> Vec<Ev> {
    unsafe { std::mem::take(&mut *addr_of_mut!(LOG)) }
}

unsafe fn cstr(p: *const c_char) -> String {
    if p.is_null() {
        "(null)".into()
    } else {
        CStr::from_ptr(p).to_string_lossy().into_owned()
    }
}

unsafe fn bits3(p: *const f32) -> [u32; 3] {
    if p.is_null() {
        return [0xdead; 3];
    }
    [(*p).to_bits(), (*p.add(1)).to_bits(), (*p.add(2)).to_bits()]
}

const G_PRINT: isize = g::G_PRINT as isize;
const G_ERROR: isize = g::G_ERROR as isize;
const G_SNAPVECTOR: isize = g::G_SNAPVECTOR as isize;

/// The syscall handler of both modules (q3rg_syscall).
unsafe extern "C" fn handler(args: *mut isize) -> isize {
    let n = *args;
    if n == G_PRINT {
        LOG.push(Ev::Print(cstr(*args.add(1) as *const c_char)));
        0
    } else if n == G_ERROR {
        LOG.push(Ev::Error(cstr(*args.add(1) as *const c_char)));
        // as the engine's Com_Error: back out of the module
        q3rg_abort();
    } else if n == G_SNAPVECTOR {
        let v = *args.add(1) as *mut f32;
        LOG.push(Ev::Snap(bits3(v)));
        // Sys_SnapVector: lrintf, round to nearest even
        for i in 0..3 {
            *v.add(i) = (*v.add(i)).round_ties_even();
        }
        0
    } else {
        LOG.push(Ev::Syscall(n));
        0
    }
}

static mut CALL: Option<*mut (dyn FnMut() + 'static)> = None;

unsafe extern "C" fn tramp(
    _: c_int, _: c_int, _: c_int, _: c_int, _: c_int, _: c_int, _: c_int, _: c_int, _: c_int, _: c_int, _: c_int,
    _: c_int, _: c_int,
) -> isize {
    let f = CALL.take().unwrap();
    (*f)();
    0
}

/// Runs f under q3rg_call, as the engine runs vmMain: a Com_Error in the
/// module longjmps back here. True when it did.
fn guarded<F: FnMut()>(mut f: F) -> bool {
    unsafe {
        let p: *mut dyn FnMut() = &mut f;
        CALL = Some(std::mem::transmute::<*mut dyn FnMut(), *mut (dyn FnMut() + 'static)>(p));
        let args = [0 as c_int; 13];
        let mut ret = 0isize;
        let r = q3rg_call(tramp, args.as_ptr(), &mut ret);
        CALL = None;
        r != 0
    }
}

/// Runs f on the C side, then on the Rust side: (aborted, log) of each.
fn both<F: FnMut(&Module, bool)>(p: &Pair, mut f: F) -> [(bool, Vec<Ev>); 2] {
    let mut out: [(bool, Vec<Ev>); 2] = Default::default();
    for (k, rust) in [false, true].into_iter().enumerate() {
        take_log();
        let m = p.side(rust);
        let a = guarded(|| f(m, rust));
        out[k] = (a, take_log());
    }
    out
}

fn same_runs(what: &str, r: &[(bool, Vec<Ev>); 2]) -> Result<(), TestCaseError> {
    if r[0] != r[1] {
        return Err(TestCaseError::fail(format!("{what}: C {:?} != Rust {:?}", r[0], r[1])));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// comparing memory

fn is_nan_bits(w: u32) -> bool {
    (w & 0x7f80_0000) == 0x7f80_0000 && (w & 0x007f_ffff) != 0
}

/// The 32-bit words of a value.
unsafe fn words<T>(v: *const T) -> Vec<u32> {
    let n = size_of::<T>() / 4;
    (0..n).map(|i| *(v as *const u32).add(i)).collect()
}

/// Compares two memory images word by word; names the first differences.
fn diff_words(what: &str, a: &[u32], b: &[u32], name: &dyn Fn(usize) -> String) -> Result<(), TestCaseError> {
    let mut bad = Vec::new();
    for i in 0..a.len() {
        if a[i] != b[i] && !(is_nan_bits(a[i]) && is_nan_bits(b[i])) {
            bad.push(format!(
                "{} (+{}): C {:#x} ({}) != Rust {:#x} ({})",
                name(i * 4),
                i * 4,
                a[i],
                f32::from_bits(a[i]),
                b[i],
                f32::from_bits(b[i])
            ));
        }
    }
    if bad.is_empty() {
        Ok(())
    } else {
        Err(TestCaseError::fail(format!("{what}: {}", bad.join("; "))))
    }
}

macro_rules! table {
    ($t:ty; $($f:ident),* $(,)?) => {
        &[$( (stringify!($f), offset_of!($t, $f), { let v: $t = unsafe { zeroed() }; std::mem::size_of_val(&v.$f) }) ),*]
    };
}

fn field_name(tab: &[(&str, usize, usize)], off: usize) -> String {
    for (n, o, s) in tab {
        if off >= *o && off < o + s {
            return if *s > 4 { format!("{n}[{}]", (off - o) / 4) } else { n.to_string() };
        }
    }
    "?".into()
}

const PS_FIELDS: &[(&str, usize, usize)] = table!(playerState_t;
    commandTime, pm_type, bobCycle, pm_flags, pm_time, origin, velocity, weaponTime, gravity, speed,
    delta_angles, groundEntityNum, legsTimer, legsAnim, torsoTimer, torsoAnim, movementDir, grapplePoint,
    eFlags, eventSequence, events, eventParms, externalEvent, externalEventParm, externalEventTime,
    clientNum, weapon, weaponstate, viewangles, viewheight, damageEvent, damageYaw, damagePitch,
    damageCount, stats, persistant, powerups, ammo, generic1, loopSound, jumppad_ent, ping,
    pmove_framecount, jumppad_frame, entityEventSequence);

const ES_FIELDS: &[(&str, usize, usize)] = table!(entityState_t;
    number, eType, eFlags, pos, apos, time, time2, origin, origin2, angles, angles2, otherEntityNum,
    otherEntityNum2, groundEntityNum, constantLight, loopSound, modelindex, modelindex2, clientNum, frame,
    solid, event, eventParm, powerups, weapon, legsAnim, torsoAnim, generic1);

const PM_FIELDS: &[(&str, usize, usize)] = table!(pmove_t;
    ps, cmd, tracemask, debugLevel, noFootsteps, gauntletHit, framecount, numtouch, touchents, mins, maxs,
    watertype, waterlevel, xyspeed, pmove_fixed, pmove_msec, trace, pointcontents);

const PML_FIELDS: &[(&str, usize, usize)] = table!(g::pml_t;
    forward, right, up, frametime, msec, walking, groundPlane, groundTrace, impactSpeed, previous_origin,
    previous_velocity, previous_waterlevel);

fn same_ps(what: &str, a: &playerState_t, b: &playerState_t) -> Result<(), TestCaseError> {
    unsafe { diff_words(what, &words(a), &words(b), &|o| field_name(PS_FIELDS, o)) }
}

fn same_es(what: &str, a: &entityState_t, b: &entityState_t) -> Result<(), TestCaseError> {
    unsafe { diff_words(what, &words(a), &words(b), &|o| field_name(ES_FIELDS, o)) }
}

/// The pmove_t without its pointers: cmd up to pmove_msec.
fn same_pmove(what: &str, a: &pmove_t, b: &pmove_t) -> Result<(), TestCaseError> {
    let from = offset_of!(pmove_t, cmd) / 4;
    let to = (offset_of!(pmove_t, pmove_msec) + 4) / 4;
    unsafe {
        let (wa, wb) = (words(a), words(b));
        diff_words(what, &wa[from..to], &wb[from..to], &|o| field_name(PM_FIELDS, o + from * 4))
    }
}

// ---------------------------------------------------------------------------
// tables

#[test]
fn tables() {
    let _g = lock();
    for p in pairs() {
        unsafe {
            let nc = *(p.c.sym("bg_numItems") as *const c_int);
            let nr = *(p.r.sym("bg_numItems") as *const c_int);
            assert_eq!(nc, nr, "{}: bg_numItems", p.name());
            let ic = p.c.sym("bg_itemlist") as *const gitem_t;
            let ir = p.r.sym("bg_itemlist") as *const gitem_t;
            // the end of list marker too
            for i in 0..=nc as usize {
                let (a, b) = (&*ic.add(i), &*ir.add(i));
                let sa: Vec<String> = [a.classname, a.pickup_sound, a.world_model[0], a.world_model[1],
                    a.world_model[2], a.world_model[3], a.icon, a.pickup_name, a.precaches, a.sounds]
                    .iter().map(|&s| cstr(s)).collect();
                let sb: Vec<String> = [b.classname, b.pickup_sound, b.world_model[0], b.world_model[1],
                    b.world_model[2], b.world_model[3], b.icon, b.pickup_name, b.precaches, b.sounds]
                    .iter().map(|&s| cstr(s)).collect();
                assert_eq!(sa, sb, "{}: bg_itemlist[{i}] strings", p.name());
                assert_eq!((a.quantity, a.giType, a.giTag), (b.quantity, b.giType, b.giTag), "{}: bg_itemlist[{i}]", p.name());
            }
            assert!((*ic.add(nc as usize)).classname.is_null());
            let ec = p.c.sym("eventnames") as *const *const c_char;
            let er = p.r.sym("eventnames") as *const *const c_char;
            for i in 0..76 {
                assert_eq!(cstr(*ec.add(i)), cstr(*er.add(i)), "{}: eventnames[{i}]", p.name());
            }
            for (name, _) in [("pm_stopspeed", 0), ("pm_duckScale", 0), ("pm_swimScale", 0), ("pm_wadeScale", 0),
                ("pm_accelerate", 0), ("pm_airaccelerate", 0), ("pm_wateraccelerate", 0), ("pm_flyaccelerate", 0),
                ("pm_friction", 0), ("pm_waterfriction", 0), ("pm_flightfriction", 0), ("pm_spectatorfriction", 0)] {
                let a = *(p.c.sym(name) as *const u32);
                let b = *(p.r.sym(name) as *const u32);
                assert_eq!(a, b, "{}: {name}", p.name());
            }
            eprintln!("{}: {} items, tables agree", p.name(), nc);
        }
    }
}

// ---------------------------------------------------------------------------
// generators

fn cases(n: u32) -> u32 {
    let k: f64 = std::env::var("BG_CASES").ok().and_then(|s| s.parse().ok()).unwrap_or(1.0);
    ((n as f64 * k) as u32).max(1)
}

fn runner(n: u32) -> TestRunner {
    TestRunner::new(Config { cases: cases(n), failure_persistence: None, max_shrink_iters: 2000, ..Config::default() })
}

fn run<S: Strategy>(name: &str, n: u32, s: S, f: impl FnMut(S::Value) -> Result<(), TestCaseError>)
where
    S::Value: std::fmt::Debug,
{
    let mut r = runner(n);
    let f = std::cell::RefCell::new(f);
    if let Err(e) = r.run(&s, |v| (f.borrow_mut())(v)) {
        panic!("{name}: {e}");
    }
}

/// A float as the game sees them: small, typical, big, odd.
fn float() -> impl Strategy<Value = f32> {
    prop_oneof![
        3 => (-64i32..64).prop_map(|i| i as f32),
        4 => -1000f32..1000.0,
        2 => -100000f32..100000.0,
        1 => prop_oneof![Just(0.0f32), Just(-0.0), Just(0.5), Just(-0.5), Just(1.5), Just(2.5), Just(-2.5),
            Just(2147483648.0), Just(-2147483904.0), Just(1e10), Just(f32::INFINITY), Just(f32::NAN)],
    ]
}

fn vec3() -> impl Strategy<Value = [f32; 3]> {
    prop::array::uniform3(float())
}

/// An int around the interesting values.
fn int() -> impl Strategy<Value = i32> {
    prop_oneof![
        4 => -100i32..300,
        2 => -100000i32..100000,
        1 => any::<i32>(),
        1 => prop_oneof![Just(i32::MIN), Just(i32::MAX), Just(i32::MAX - 50), Just(i32::MIN + 50)],
    ]
}

/// The stat layout of each game.
struct Stats {
    health: usize,
    holdable: usize,
    persistant: Option<usize>,
    weapons: usize,
    armor: usize,
    max_health: usize,
    num_weapons: i32,
}

fn stats(mp: bool) -> Stats {
    if mp {
        Stats { health: 0, holdable: 1, persistant: Some(2), weapons: 3, armor: 4, max_health: 7, num_weapons: 14 }
    } else {
        Stats { health: 0, holdable: 1, persistant: None, weapons: 2, armor: 3, max_health: 6, num_weapons: 11 }
    }
}

fn num_items(p: &Pair) -> i32 {
    unsafe { *(p.c.sym("bg_numItems") as *const c_int) }
}

/// A raw playerState_t: every word random-ish (for the conversions).
#[derive(Clone)]
struct RawPs(playerState_t);
impl std::fmt::Debug for RawPs {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let w = unsafe { words(&self.0) };
        let parts: Vec<String> =
            PS_FIELDS.iter().map(|(n, o, s)| format!("{n}={:?}", &w[o / 4..(o + s) / 4])).collect();
        write!(f, "ps{{{}}}", parts.join(" "))
    }
}

fn raw_words<T>() -> impl Strategy<Value = Vec<u32>> {
    let n = size_of::<T>() / 4;
    prop::collection::vec(
        prop_oneof![
            3 => int().prop_map(|i| i as u32),
            3 => float().prop_map(|f| f.to_bits()),
            1 => 0u32..4,
        ],
        n,
    )
}

unsafe fn from_words<T>(w: &[u32]) -> T {
    let mut v: T = zeroed();
    std::ptr::copy_nonoverlapping(w.as_ptr(), &mut v as *mut T as *mut u32, size_of::<T>() / 4);
    v
}

// ---------------------------------------------------------------------------
// trajectories

#[derive(Debug, Clone)]
struct Traj {
    ty: i32,
    time: i32,
    duration: i32,
    base: [f32; 3],
    delta: [f32; 3],
    at: i32,
}

fn traj() -> impl Strategy<Value = Traj> {
    (
        prop_oneof![10 => 0i32..5, 1 => -3i32..9],
        int(),
        prop_oneof![3 => 0i32..2000, 1 => int()],
        vec3(),
        vec3(),
        prop_oneof![3 => -3000i32..3000, 1 => int()],
    )
        .prop_map(|(ty, time, duration, base, delta, at)| Traj { ty, time, duration, base, delta, at })
}

impl Traj {
    fn tr(&self) -> g::trajectory_t {
        g::trajectory_t { trType: self.ty, trTime: self.time, trDuration: self.duration, trBase: self.base, trDelta: self.delta }
    }
    /// at, absolute or after trTime
    fn at(&self, rel: bool) -> i32 {
        if rel {
            self.time.wrapping_add(self.at)
        } else {
            self.at
        }
    }
}

type EvalFn = unsafe extern "C" fn(*const g::trajectory_t, c_int, *mut f32);

#[test]
fn trajectories() {
    let _g = lock();
    for p in pairs() {
        run("trajectories", 3000, (traj(), any::<bool>()), |(t, rel)| {
            let tr = t.tr();
            let at = t.at(rel);
            for name in ["BG_EvaluateTrajectory", "BG_EvaluateTrajectoryDelta"] {
                let mut res = [[0x5a5a5a5au32; 3]; 2];
                let r = both(p, |m, rust| unsafe {
                    let f = m.func::<EvalFn>(name);
                    f(&tr, at, res[rust as usize].as_mut_ptr() as *mut f32);
                });
                same_runs(name, &r)?;
                diff_words(name, &res[0], &res[1], &|o| format!("result[{}]", o / 4))?;
            }
            Ok(())
        });
        eprintln!("{}: trajectories agree", p.name());
    }
}

// ---------------------------------------------------------------------------
// items

/// The item a module returned, as an index into its bg_itemlist.
unsafe fn item_index(m: &Module, it: *mut gitem_t) -> i64 {
    if it.is_null() {
        return -1;
    }
    (it as isize - m.sym("bg_itemlist") as isize) as i64 / size_of::<gitem_t>() as i64
}

#[test]
fn find_items() {
    let _g = lock();
    for p in pairs() {
        // every pickup name, of both games, in odd case, and other names
        let mut names: Vec<String> = Vec::new();
        for q in pairs() {
            unsafe {
                let il = q.c.sym("bg_itemlist") as *const gitem_t;
                for i in 0..=num_items(q) as usize {
                    let n = (*il.add(i)).pickup_name;
                    if !n.is_null() {
                        let s = cstr(n);
                        names.push(s.to_uppercase());
                        names.push(s.to_lowercase());
                        names.push(s[..s.len() - 1].to_string());
                        names.push(s.clone() + " ");
                        names.push(s);
                    }
                }
            }
        }
        names.extend(["", "x", "Armor Shar", "quad damage", "\u{7f}"].iter().map(|s| s.to_string()));
        for n in &names {
            let cs = CString::new(n.as_str()).unwrap();
            let mut idx = [0i64; 2];
            let r = both(p, |m, rust| unsafe {
                let f = m.func::<unsafe extern "C" fn(*const c_char) -> *mut gitem_t>("BG_FindItem");
                idx[rust as usize] = item_index(m, f(cs.as_ptr()));
            });
            assert_eq!(r[0], r[1], "{}: BG_FindItem({n:?})", p.name());
            assert_eq!(idx[0], idx[1], "{}: BG_FindItem({n:?})", p.name());
        }
        let mut errors = 0;
        for name in ["BG_FindItemForPowerup", "BG_FindItemForHoldable", "BG_FindItemForWeapon"] {
            for v in (-3..40).chain([i32::MIN, i32::MAX, 255, 256, -256]) {
                let mut idx = [0i64; 2];
                let r = both(p, |m, rust| unsafe {
                    let f = m.func::<unsafe extern "C" fn(c_int) -> *mut gitem_t>(name);
                    idx[rust as usize] = item_index(m, f(v));
                });
                assert_eq!(r[0], r[1], "{}: {name}({v})", p.name());
                if r[0].0 {
                    errors += 1;
                } else {
                    assert_eq!(idx[0], idx[1], "{}: {name}({v})", p.name());
                }
            }
        }
        assert!(errors > 50, "the error paths ran");
        eprintln!("{}: {} names and the item lookups agree ({errors} Com_Errors)", p.name(), names.len());
    }
}

/// Player states for BG_CanItemBeGrabbed: the fields it reads, in range.
fn grab_ps(mp: bool, n: i32) -> impl Strategy<Value = RawPs> {
    let st = stats(mp);
    (
        prop::collection::vec(prop_oneof![2 => 0i32..250, 1 => Just(200), 1 => Just(199), 1 => -5i32..5], 16),
        prop_oneof![Just(-50), Just(0), Just(1), Just(99), Just(100), Just(199), Just(200), -50i32..300],
        prop_oneof![Just(100), Just(125), Just(50), 0i32..300],
        prop_oneof![Just(0), Just(100), Just(199), Just(200), Just(250), 0i32..300],
        prop_oneof![2 => Just(0), 1 => 0..=n],
        prop_oneof![2 => Just(0), 1 => 0..=n],
        0i32..5,
        prop::collection::vec(prop_oneof![3 => Just(0), 1 => -2i32..100000], 16),
    )
        .prop_map(move |(ammo, health, maxh, armor, hold, pers, team, pw)| {
            let mut ps: playerState_t = unsafe { zeroed() };
            ps.ammo.copy_from_slice(&ammo);
            ps.stats[st.health] = health;
            ps.stats[st.max_health] = maxh;
            ps.stats[st.armor] = armor;
            ps.stats[st.holdable] = hold;
            if let Some(i) = st.persistant {
                ps.stats[i] = pers;
            }
            ps.persistant[g::PERS_TEAM as usize] = team;
            ps.powerups.copy_from_slice(&pw);
            RawPs(ps)
        })
}

#[test]
fn can_item_be_grabbed() {
    let _g = lock();
    for p in pairs() {
        let n = num_items(p);
        // the team items (flags, Team Arena cubes) only matter in team games: weight them
        let team: Vec<i32> = (1..n)
            .filter(|&i| unsafe { (*(p.c.sym("bg_itemlist") as *const gitem_t).add(i as usize)).giType } == g::IT_TEAM)
            .collect();
        let mut grabbed = [0u32; 2];
        run(
            "BG_CanItemBeGrabbed",
            4000,
            (
                prop_oneof![8 => 1..n, 3 => prop::sample::select(team), 1 => -2..n + 3],
                prop_oneof![3 => -1i32..10, 1 => Just(g::GT_CTF as i32)],
                0i32..8,
                0i32..3,
                grab_ps(p.mp, n),
            ),
            |(model, gametype, generic1, model2, ps)| {
                let mut es: entityState_t = unsafe { zeroed() };
                es.modelindex = model;
                es.generic1 = generic1;
                es.modelindex2 = model2;
                let mut ret = [0; 2];
                let r = both(p, |m, rust| unsafe {
                    let f = m.func::<unsafe extern "C" fn(c_int, *const entityState_t, *const playerState_t) -> c_int>(
                        "BG_CanItemBeGrabbed",
                    );
                    ret[rust as usize] = f(gametype, &es, &ps.0);
                });
                same_runs("BG_CanItemBeGrabbed", &r)?;
                prop_assert_eq!(ret[0], ret[1], "BG_CanItemBeGrabbed");
                grabbed[(ret[0] != 0) as usize] += 1;
                Ok(())
            },
        );
        assert!(grabbed[0] > 100 && grabbed[1] > 100, "{grabbed:?}");
        eprintln!("{}: BG_CanItemBeGrabbed agrees (no / yes: {grabbed:?})", p.name());
    }
}

#[test]
fn touches_item() {
    let _g = lock();
    for p in pairs() {
        let mut hits = 0;
        run(
            "BG_PlayerTouchesItem",
            3000,
            (traj(), prop::array::uniform3(-60f32..60.0), any::<bool>(), prop_oneof![Just(0.0f32), Just(44.0), Just(-50.0), Just(36.0), Just(-36.0)]),
            |(t, off, edge, e)| {
                let mut es: entityState_t = unsafe { zeroed() };
                es.pos = t.tr();
                es.pos.trType = t.ty.rem_euclid(5);
                let mut ps: playerState_t = unsafe { zeroed() };
                // near the item's base (stationary items are where trBase is)
                for k in 0..3 {
                    ps.origin[k] = t.base[k] + if edge { e } else { off[k] };
                }
                let mut ret = [0; 2];
                let r = both(p, |m, rust| unsafe {
                    let f = m.func::<unsafe extern "C" fn(*mut playerState_t, *mut entityState_t, c_int) -> c_int>(
                        "BG_PlayerTouchesItem",
                    );
                    let mut ps = ps;
                    let mut es = es;
                    ret[rust as usize] = f(&mut ps, &mut es, t.at);
                });
                same_runs("BG_PlayerTouchesItem", &r)?;
                prop_assert_eq!(ret[0], ret[1]);
                hits += ret[0];
                Ok(())
            },
        );
        assert!(hits > 100, "{hits}");
        eprintln!("{}: BG_PlayerTouchesItem agrees ({hits} touches)", p.name());
    }
}

/// Runs a function of (ps, es) on both sides from the same raw input and
/// compares both structs after.
fn ps_es_call(
    p: &Pair,
    what: &str,
    ps: &playerState_t,
    es: &entityState_t,
    call: &dyn Fn(&Module, *mut playerState_t, *mut entityState_t),
) -> Result<(), TestCaseError> {
    let mut out_ps = [*ps, *ps];
    let mut out_es = [*es, *es];
    let r = both(p, |m, rust| {
        let k = rust as usize;
        call(m, &mut out_ps[k], &mut out_es[k]);
    });
    same_runs(what, &r)?;
    same_ps(&format!("{what} ps"), &out_ps[0], &out_ps[1])?;
    same_es(&format!("{what} es"), &out_es[0], &out_es[1])
}

fn raw_ps() -> impl Strategy<Value = RawPs> {
    (raw_words::<playerState_t>(), 0i32..8, -50i32..120, prop::collection::vec(prop_oneof![3 => Just(0), 1 => int()], 16))
        .prop_map(|(w, pm_type, health, pw)| {
            let mut ps: playerState_t = unsafe { from_words(&w) };
            ps.pm_type = pm_type;
            ps.stats[0] = health;
            ps.powerups.copy_from_slice(&pw);
            RawPs(ps)
        })
}

#[derive(Clone)]
struct RawEs(entityState_t);
impl std::fmt::Debug for RawEs {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let w = unsafe { words(&self.0) };
        write!(f, "es{:?}", w)
    }
}

fn raw_es() -> impl Strategy<Value = RawEs> {
    raw_words::<entityState_t>().prop_map(|w| RawEs(unsafe { from_words(&w) }))
}

#[test]
fn playerstate_conversions() {
    let _g = lock();
    for p in pairs() {
        run(
            "BG_PlayerStateToEntityState",
            3000,
            (raw_ps(), raw_es(), 0i32..2, int(), prop_oneof![Just(0), Just(1), int()], -3i32..3),
            |(ps, es, snap, time, ext, seqd)| {
                let mut ps = ps.0;
                ps.externalEvent = if ext == 0 { 0 } else { ps.externalEvent };
                ps.entityEventSequence = ps.eventSequence.wrapping_add(seqd);
                ps_es_call(p, "BG_PlayerStateToEntityState", &ps, &es.0, &|m, a, b| unsafe {
                    m.func::<unsafe extern "C" fn(*mut playerState_t, *mut entityState_t, c_int)>(
                        "BG_PlayerStateToEntityState",
                    )(a, b, snap)
                })?;
                ps_es_call(p, "BG_PlayerStateToEntityStateExtraPolate", &ps, &es.0, &|m, a, b| unsafe {
                    m.func::<unsafe extern "C" fn(*mut playerState_t, *mut entityState_t, c_int, c_int)>(
                        "BG_PlayerStateToEntityStateExtraPolate",
                    )(a, b, time, snap)
                })?;
                Ok(())
            },
        );
        eprintln!("{}: the playerState_t conversions agree", p.name());
    }
}

#[test]
fn events_and_jumppads() {
    let _g = lock();
    for p in pairs() {
        run(
            "BG_TouchJumpPad / BG_AddPredictableEventToPlayerstate",
            3000,
            (raw_ps(), raw_es(), int(), int(), any::<bool>(), 0i32..4),
            |(ps, es, ev, parm, same_pad, flight)| {
                let mut ps = ps.0;
                let mut es = es.0;
                if same_pad {
                    ps.jumppad_ent = es.number;
                }
                ps.powerups[g::PW_FLIGHT as usize] = if flight == 0 { 1 } else { 0 };
                if flight > 1 {
                    ps.pm_type = g::PM_NORMAL;
                }
                // a pad's push: up and along
                if flight == 3 {
                    es.origin2 = [ev as f32 / 1e6, parm as f32 / 1e6, 300.0 + (ev & 1023) as f32];
                }
                ps_es_call(p, "BG_TouchJumpPad", &ps, &es, &|m, a, b| unsafe {
                    m.func::<unsafe extern "C" fn(*mut playerState_t, *mut entityState_t)>("BG_TouchJumpPad")(a, b)
                })?;
                ps_es_call(p, "BG_AddPredictableEventToPlayerstate", &ps, &es, &|m, a, _| unsafe {
                    m.func::<unsafe extern "C" fn(c_int, c_int, *mut playerState_t)>(
                        "BG_AddPredictableEventToPlayerstate",
                    )(ev, parm, a)
                })?;
                Ok(())
            },
        );
        eprintln!("{}: the events and jump pads agree", p.name());
    }
}

#[derive(Debug, Clone)]
struct RawCmd([i32; 6]);

fn raw_cmd() -> impl Strategy<Value = RawCmd> {
    (int(), prop::array::uniform3(prop_oneof![2 => 0i32..65536, 1 => int()]), int(), any::<u32>())
        .prop_map(|(t, a, b, w)| RawCmd([t, a[0], a[1], a[2], b, w as i32]))
}

impl RawCmd {
    fn cmd(&self) -> usercmd_t {
        unsafe { from_words(&self.0.map(|x| x as u32)) }
    }
}

#[test]
fn update_view_angles() {
    let _g = lock();
    for p in pairs() {
        run(
            "PM_UpdateViewAngles",
            3000,
            (raw_ps(), raw_cmd(), prop::array::uniform3(prop_oneof![2 => -20000i32..20000, 1 => int()])),
            |(ps, cmd, delta)| {
                let mut ps = ps.0;
                ps.delta_angles = delta;
                let cmd = cmd.cmd();
                let es: entityState_t = unsafe { zeroed() };
                ps_es_call(p, "PM_UpdateViewAngles", &ps, &es, &|m, a, _| unsafe {
                    m.func::<unsafe extern "C" fn(*mut playerState_t, *const usercmd_t)>("PM_UpdateViewAngles")(a, &cmd)
                })
            },
        );
        eprintln!("{}: PM_UpdateViewAngles agrees", p.name());
    }
}

// ---------------------------------------------------------------------------
// Pmove: the world the callbacks see

#[derive(Debug, Clone)]
struct SynTrace {
    /// 0: 1.0 (missed), 1: 0.0, 2: frac
    kind: u8,
    frac: f32,
    normal: [f32; 3],
    startsolid: bool,
    allsolid: bool,
    surf: i32,
    contents: i32,
    ent: i32,
}

fn normal() -> impl Strategy<Value = [f32; 3]> {
    prop_oneof![
        3 => Just([0.0f32, 0.0, 1.0]),
        1 => Just([0.0f32, 0.0, -1.0]),
        2 => prop_oneof![Just([1.0f32, 0.0, 0.0]), Just([-1.0f32, 0.0, 0.0]), Just([0.0f32, 1.0, 0.0]), Just([0.0f32, -1.0, 0.0])],
        // slopes, steep (normal[2] around MIN_WALK_NORMAL) or not
        3 => (0f32..6.2832, prop_oneof![0.0f32..1.0, 0.65f32..0.75, Just(0.7f32), Just(0.70000005f32)]).prop_map(|(a, z)| {
            let h = (1.0 - z * z).sqrt();
            [h * a.cos(), h * a.sin(), z]
        }),
        1 => prop::array::uniform3(-1f32..1.0).prop_map(|v| {
            let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-3);
            [v[0] / l, v[1] / l, v[2] / l]
        }),
    ]
}

fn syn_trace() -> impl Strategy<Value = SynTrace> {
    (
        prop_oneof![5 => Just(0u8), 1 => Just(1u8), 4 => Just(2u8)],
        0f32..1.0,
        normal(),
        prop::bool::weighted(0.05),
        prop::bool::weighted(0.04),
        prop_oneof![3 => Just(0), 1 => prop_oneof![Just(g::SURF_SLICK), Just(g::SURF_NODAMAGE), Just(g::SURF_NOSTEPS), Just(g::SURF_METALSTEPS)], 1 => 0i32..0x80000],
        prop_oneof![3 => Just(1), 1 => any::<i32>()],
        prop_oneof![3 => Just(g::ENTITYNUM_WORLD), 1 => 0i32..1024],
    )
        .prop_map(|(kind, frac, normal, startsolid, allsolid, surf, contents, ent)| SynTrace {
            kind,
            frac,
            normal,
            startsolid,
            allsolid,
            surf,
            contents,
            ent,
        })
}

fn syn_contents() -> impl Strategy<Value = i32> {
    prop_oneof![
        6 => Just(0),
        2 => Just(g::CONTENTS_WATER),
        1 => Just(g::CONTENTS_SLIME),
        1 => Just(g::CONTENTS_LAVA),
        1 => Just(g::CONTENTS_SOLID),
        1 => any::<i32>(),
    ]
}

/// What the callbacks answer from: the loaded map, or the synthetic lists
/// (cycled, from the start for each side).
static mut USE_MAP: bool = false;
static mut SYN_TRACES: Vec<SynTrace> = Vec::new();
static mut SYN_CONTENTS: Vec<i32> = Vec::new();
static mut SYN_T: usize = 0;
static mut SYN_C: usize = 0;

unsafe extern "C" fn cb_trace(
    results: *mut trace_t,
    start: *const f32,
    mins: *const f32,
    maxs: *const f32,
    end: *const f32,
    pass: c_int,
    mask: c_int,
) {
    LOG.push(Ev::Trace {
        start: bits3(start),
        mins: bits3(mins),
        maxs: bits3(maxs),
        end: bits3(end),
        pass,
        mask,
    });
    // every byte of the result, padding included, is the callback's
    std::ptr::write_bytes(results, 0, 1);
    if USE_MAP {
        // SV_Trace on a world without entities
        qcommon::cm::trace::CM_BoxTrace(
            results as *mut qcommon::sys::trace_t,
            start,
            end,
            mins as *mut f32,
            maxs as *mut f32,
            0,
            mask,
            0,
        );
        (*results).entityNum = if (*results).fraction != 1.0 { g::ENTITYNUM_WORLD } else { g::ENTITYNUM_NONE };
        return;
    }
    let t = &SYN_TRACES[SYN_T % SYN_TRACES.len()];
    SYN_T += 1;
    let r = &mut *results;
    let frac = if t.allsolid {
        0.0
    } else {
        match t.kind {
            0 => 1.0,
            1 => 0.0,
            _ => t.frac,
        }
    };
    r.allsolid = t.allsolid as c_int;
    r.startsolid = (t.startsolid || t.allsolid) as c_int;
    r.fraction = frac;
    for k in 0..3 {
        r.endpos[k] = *start.add(k) + frac * (*end.add(k) - *start.add(k));
    }
    r.plane.normal = t.normal;
    r.plane.dist = t.normal[0] * r.endpos[0] + t.normal[1] * r.endpos[1] + t.normal[2] * r.endpos[2];
    r.plane.type_ = 3;
    r.surfaceFlags = t.surf;
    r.contents = t.contents;
    r.entityNum = if frac == 1.0 { g::ENTITYNUM_NONE } else { t.ent };
}

unsafe extern "C" fn cb_contents(p: *const f32, pass: c_int) -> c_int {
    LOG.push(Ev::Contents { p: bits3(p), pass });
    if USE_MAP {
        return qcommon::cm::test::CM_PointContents(p, 0);
    }
    let c = SYN_CONTENTS[SYN_C % SYN_CONTENTS.len()];
    SYN_C += 1;
    c
}

// ---------------------------------------------------------------------------
// Pmove: player states and commands

/// A plausible player: the fields Pmove reads, in the ranges the game
/// gives them (and some beyond).
#[derive(Clone)]
struct PlayerSpec(playerState_t);
impl std::fmt::Debug for PlayerSpec {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        RawPs(self.0).fmt(f)
    }
}

fn velocity() -> impl Strategy<Value = [f32; 3]> {
    prop_oneof![
        2 => Just([0.0f32; 3]),
        4 => prop::array::uniform3(-400f32..400.0),
        2 => (prop::array::uniform2(-320f32..320.0), -1000f32..600.0).prop_map(|(h, z)| [h[0], h[1], z]),
        1 => prop::array::uniform3(-3000f32..3000.0),
        1 => prop::array::uniform3(-200000f32..200000.0),
        1 => prop::array::uniform3(-0.8f32..0.8),
    ]
}

const PMF_ALL: i32 = 0x7fff;

fn player(mp: bool, n_items: i32) -> impl Strategy<Value = PlayerSpec> {
    let st = stats(mp);
    let nw = st.num_weapons;
    let core = (
        prop_oneof![10 => Just(g::PM_NORMAL), 1 => Just(g::PM_NOCLIP), 1 => Just(g::PM_SPECTATOR), 2 => Just(g::PM_DEAD),
            1 => Just(g::PM_FREEZE), 1 => Just(g::PM_INTERMISSION), 1 => Just(g::PM_SPINTERMISSION), 1 => 7i32..9],
        prop_oneof![3 => Just(0), 3 => prop::sample::subsequence(vec![1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 1024, 2048, 4096, 8192, 16384], 0..4)
            .prop_map(|v| v.iter().sum::<i32>()), 1 => 0i32..=PMF_ALL],
        prop_oneof![3 => Just(0), 2 => 0i32..300, 1 => 0i32..3000, 1 => int()],
        velocity(),
        prop_oneof![6 => Just(800), 1 => 0i32..2000, 1 => -800i32..0],
        prop_oneof![6 => Just(320), 1 => 0i32..1000, 1 => int()],
        prop::array::uniform3(prop_oneof![2 => -1000i32..1000, 1 => int()]),
        prop_oneof![3 => Just(g::ENTITYNUM_NONE), 3 => Just(g::ENTITYNUM_WORLD), 1 => 0i32..1024],
        prop::array::uniform4(prop_oneof![2 => Just(0), 2 => -50i32..3000, 1 => int()]),
        prop::array::uniform2(0i32..256),
        prop_oneof![4 => 0i32..8, 1 => int()],
    );
    let weapons = (
        0i32..16,
        prop_oneof![1 => Just(g::WEAPON_READY), 1 => Just(g::WEAPON_RAISING), 1 => Just(g::WEAPON_DROPPING), 1 => Just(g::WEAPON_FIRING), 1 => -1i32..6],
        prop_oneof![2 => Just(0), 2 => -100i32..1600, 1 => int()],
        prop::collection::vec(prop_oneof![2 => Just(-1), 2 => Just(0), 2 => Just(1), 1 => 2i32..200, 1 => int()], 16),
        prop_oneof![3 => Just((1i32 << nw) - 2), 2 => 0i32..(1 << nw), 1 => int()],
        prop_oneof![2 => Just(0), 1 => 0..=n_items],
        prop_oneof![3 => Just(0), 1 => 0..=n_items],
    );
    let misc = (
        prop_oneof![6 => 1i32..200, 2 => -60i32..1, 1 => int()],
        prop_oneof![4 => Just(100), 1 => 1i32..300],
        prop_oneof![4 => 0i32..3, 1 => Just(3), 1 => int()],
        prop::collection::vec(prop_oneof![12 => Just(0), 1 => 1i32..100000, 1 => int()], 16),
        prop_oneof![4 => Just(26), 2 => Just(12), 1 => Just(-16), 1 => -100i32..100],
        int(),
        prop::array::uniform3(float()),
        any::<i32>(),
        prop_oneof![3 => 0i32..64, 1 => int()],
        int(),
        prop::array::uniform2(int()),
    );
    (core, weapons, misc).prop_map(move |(core, weapons, misc)| {
        let mut ps: playerState_t = unsafe { zeroed() };
        let (pm_type, pm_flags, pm_time, velocity, gravity, speed, delta_angles, ground, timers, anims, mdir) = core;
        let (weapon, wstate, wtime, ammo, wbits, hold, pers) = weapons;
        let (health, maxh, team, powerups, viewheight, bob, grapple, eflags, client, evseq, misc2) = misc;
        ps.pm_type = pm_type;
        ps.pm_flags = pm_flags;
        ps.pm_time = pm_time;
        ps.velocity = velocity;
        ps.gravity = gravity;
        ps.speed = speed;
        ps.delta_angles = delta_angles;
        ps.groundEntityNum = ground;
        ps.legsTimer = timers[0];
        ps.torsoTimer = timers[1];
        ps.commandTime = timers[2];
        ps.externalEventTime = timers[3];
        ps.legsAnim = anims[0];
        ps.torsoAnim = anims[1];
        ps.movementDir = mdir;
        ps.weapon = weapon;
        ps.weaponstate = wstate;
        ps.weaponTime = wtime;
        ps.ammo.copy_from_slice(&ammo);
        ps.stats[st.weapons] = wbits;
        ps.stats[st.holdable] = hold;
        if let Some(i) = st.persistant {
            ps.stats[i] = pers;
        }
        ps.stats[st.health] = health;
        ps.stats[st.max_health] = maxh;
        ps.persistant[g::PERS_TEAM as usize] = team;
        ps.powerups.copy_from_slice(&powerups);
        ps.viewheight = viewheight;
        ps.bobCycle = if bob & 1 == 0 { bob & 255 } else { bob };
        ps.grapplePoint = grapple;
        ps.eFlags = eflags;
        ps.clientNum = client;
        ps.eventSequence = evseq;
        ps.entityEventSequence = misc2[0];
        ps.pmove_framecount = misc2[1];
        PlayerSpec(ps)
    })
}

#[derive(Debug, Clone)]
struct CmdSpec {
    msec: i32,
    angles: [i32; 3],
    buttons: i32,
    weapon: u8,
    moves: [i8; 3],
    fixed: Option<i32>,
    no_footsteps: bool,
    gauntlet_hit: bool,
    debug: bool,
    tracemask: i32,
    /// PmoveSingle instead of Pmove (no chopping: msec up to the clamps)
    single: bool,
}

fn movechar() -> impl Strategy<Value = i8> {
    prop_oneof![3 => Just(0i8), 2 => Just(127i8), 2 => Just(-127i8), 1 => Just(-128i8), 2 => any::<i8>(), 1 => Just(10), 1 => Just(9), 1 => Just(64), 1 => Just(65)]
}

fn cmd_spec() -> impl Strategy<Value = CmdSpec> {
    (
        prop_oneof![1 => Just(0), 6 => 1i32..60, 2 => 60i32..201, 1 => 201i32..1500, 1 => -100i32..0],
        prop::array::uniform3(prop_oneof![1 => Just(0), 3 => 0i32..65536, 1 => int()]),
        prop_oneof![3 => Just(0), 2 => prop::sample::subsequence(vec![1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 1024, 2048], 0..4)
            .prop_map(|v| v.iter().sum::<i32>()), 1 => any::<i32>()],
        prop_oneof![3 => 0u8..16, 1 => any::<u8>()],
        prop::array::uniform3(movechar()),
        prop_oneof![4 => Just(None), 1 => (1i32..70).prop_map(Some)],
        prop::bool::weighted(0.2),
        prop::bool::weighted(0.3),
        prop::bool::weighted(0.15),
        prop_oneof![8 => Just(g::MASK_PLAYERSOLID), 1 => Just(g::MASK_SOLID), 1 => any::<i32>()],
        prop::bool::weighted(0.1),
    )
        .prop_map(|(msec, angles, buttons, weapon, moves, fixed, no_footsteps, gauntlet_hit, debug, tracemask, single)| CmdSpec {
            msec,
            angles,
            buttons,
            weapon,
            moves,
            fixed,
            no_footsteps,
            gauntlet_hit,
            debug,
            tracemask,
            single,
        })
}

/// What one Pmove left on one side.
struct After {
    aborted: bool,
    log: Vec<Ev>,
    ps: playerState_t,
    pmv: pmove_t,
    pml: Vec<u32>,
    c_pmove: i32,
}

/// One Pmove on one side.
unsafe fn pmove_side(m: &Module, single: bool, ps: &playerState_t, pmv: &pmove_t, c_pmove: i32) -> After {
    let mut ps = *ps;
    let mut pmv = *pmv;
    pmv.ps = &mut ps;
    let cp = m.sym("c_pmove") as *mut c_int;
    *cp = c_pmove;
    SYN_T = 0;
    SYN_C = 0;
    take_log();
    let pmove = m.func::<unsafe extern "C" fn(*mut pmove_t)>(if single { "PmoveSingle" } else { "Pmove" });
    let aborted = guarded(|| pmove(&mut pmv));
    let pml = m.sym("pml") as *const g::pml_t;
    After { aborted, log: take_log(), ps, pmv, pml: words(pml), c_pmove: *cp }
}

fn first_log_diff(a: &[Ev], b: &[Ev]) -> String {
    let i = a.iter().zip(b).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len()));
    format!(
        "{} C events, {} Rust; first difference at {i}: C {:?} / Rust {:?}",
        a.len(),
        b.len(),
        a.get(i),
        b.get(i)
    )
}

/// Statistics over the Pmove runs: what the players did.
#[derive(Default, Debug)]
struct Seen {
    calls: u64,
    traces: u64,
    walking: u64,
    air: u64,
    water: [u64; 4],
    ducked: u64,
    steps: u64,
    jumps: u64,
    lands: u64,
    fired: u64,
    prints: u64,
    errors: u64,
}

impl Seen {
    fn add(&mut self, o: &Seen) {
        self.calls += o.calls;
        self.traces += o.traces;
        self.walking += o.walking;
        self.air += o.air;
        for k in 0..4 {
            self.water[k] += o.water[k];
        }
        self.ducked += o.ducked;
        self.steps += o.steps;
        self.jumps += o.jumps;
        self.lands += o.lands;
        self.fired += o.fired;
        self.prints += o.prints;
        self.errors += o.errors;
    }
    fn note(&mut self, a: &After) {
        self.calls += 1;
        self.errors += a.aborted as u64;
        for e in &a.log {
            match e {
                Ev::Trace { .. } => self.traces += 1,
                Ev::Print(_) => self.prints += 1,
                _ => {}
            }
        }
        if a.ps.groundEntityNum == g::ENTITYNUM_NONE {
            self.air += 1;
        } else {
            self.walking += 1;
        }
        self.water[(a.pmv.waterlevel & 3) as usize] += 1;
        if a.ps.pm_flags & g::PMF_DUCKED != 0 {
            self.ducked += 1;
        }
        for k in 0..2 {
            match a.ps.events[k] {
                e if (g::EV_STEP_4..=g::EV_STEP_16).contains(&e) => self.steps += 1,
                e if e == g::EV_JUMP => self.jumps += 1,
                e if (g::EV_FALL_SHORT..=g::EV_FALL_FAR).contains(&e) => self.lands += 1,
                e if e == g::EV_FIRE_WEAPON => self.fired += 1,
                _ => {}
            }
        }
    }
}

/// Runs a sequence of commands from one player state through both
/// modules' Pmove, comparing everything after each.
unsafe fn pmove_sequence(p: &Pair, start: &playerState_t, cmds: &[CmdSpec], seen: &mut Seen) -> Result<(), TestCaseError> {
    let mut ps = *start;
    let mut c_pmove = 0;
    let mut mins_maxs = ([-15.0f32, -15.0, -24.0], [15.0f32, 15.0, 32.0]);
    for (step, c) in cmds.iter().enumerate() {
        let mut pmv: pmove_t = zeroed();
        pmv.cmd.serverTime = ps.commandTime.wrapping_add(c.msec);
        pmv.cmd.angles = c.angles;
        pmv.cmd.buttons = c.buttons;
        pmv.cmd.weapon = c.weapon;
        pmv.cmd.forwardmove = c.moves[0];
        pmv.cmd.rightmove = c.moves[1];
        pmv.cmd.upmove = c.moves[2];
        pmv.tracemask = c.tracemask;
        pmv.debugLevel = c.debug as c_int;
        pmv.noFootsteps = c.no_footsteps as c_int;
        pmv.gauntletHit = c.gauntlet_hit as c_int;
        pmv.framecount = step as c_int;
        pmv.mins = mins_maxs.0;
        pmv.maxs = mins_maxs.1;
        if let Some(ms) = c.fixed {
            pmv.pmove_fixed = 1;
            pmv.pmove_msec = ms;
        }
        pmv.trace = Some(cb_trace);
        pmv.pointcontents = Some(cb_contents);
        let a = pmove_side(&p.c, c.single, &ps, &pmv, c_pmove);
        let b = pmove_side(&p.r, c.single, &ps, &pmv, c_pmove);
        let what = format!("{} step {step}", p.name());
        if a.aborted != b.aborted || a.log != b.log {
            return Err(TestCaseError::fail(format!(
                "{what}: aborted C {} Rust {}; {}",
                a.aborted,
                b.aborted,
                first_log_diff(&a.log, &b.log)
            )));
        }
        same_ps(&format!("{what} ps"), &a.ps, &b.ps)?;
        same_pmove(&format!("{what} pmove_t"), &a.pmv, &b.pmv)?;
        diff_words(&format!("{what} pml"), &a.pml, &b.pml, &|o| field_name(PML_FIELDS, o))?;
        prop_assert_eq!(a.c_pmove, b.c_pmove, "{} c_pmove", what);
        seen.note(&a);
        // the entity the server makes of it
        let es: entityState_t = zeroed();
        ps_es_call(p, "BG_PlayerStateToEntityState", &a.ps, &es, &|m, x, y| {
            m.func::<unsafe extern "C" fn(*mut playerState_t, *mut entityState_t, c_int)>("BG_PlayerStateToEntityState")(
                x,
                y,
                (step & 1) as c_int,
            )
        })?;
        if a.aborted {
            break;
        }
        ps = a.ps;
        c_pmove = a.c_pmove;
        mins_maxs = (a.pmv.mins, a.pmv.maxs);
    }
    Ok(())
}

#[test]
fn pmove_synthetic() {
    big_stack(pmove_synthetic_body);
}

fn pmove_synthetic_body() {
    let _g = lock();
    for p in pairs() {
        let mut seen = Seen::default();
        let n = num_items(p);
        run(
            "Pmove (synthetic world)",
            600,
            (
                player(p.mp, n),
                prop::array::uniform3(prop_oneof![3 => -4000f32..4000.0, 1 => float()]),
                prop::collection::vec(syn_trace(), 1..16),
                prop::collection::vec(syn_contents(), 1..8),
                prop::collection::vec(cmd_spec(), 1..30),
            ),
            |(pl, origin, traces, contents, cmds)| unsafe {
                USE_MAP = false;
                SYN_TRACES = traces;
                SYN_CONTENTS = contents;
                let mut ps = pl.0;
                ps.origin = origin;
                pmove_sequence(p, &ps, &cmds, &mut seen)
            },
        );
        eprintln!("{}: Pmove on synthetic traces agrees: {seen:?}", p.name());
        assert!(seen.calls > 1000 && seen.walking > 100 && seen.air > 100 && seen.water[3] > 10);
    }
}

// ---------------------------------------------------------------------------
// Pmove on the maps of pak0.pk3

fn pak0() -> Option<std::path::PathBuf> {
    let paks = std::env::var("Q3H_PAKS").unwrap_or_else(|_| {
        let steam = std::env::var("Q3H_STEAM").unwrap_or_else(|_| {
            format!("{}/snap/steam/common/.local/share/Steam/steamapps/common", std::env::var("HOME").unwrap_or_default())
        });
        format!("{steam}/Quake 3 Arena/baseq3")
    });
    let p = std::path::Path::new(&paks).join("pak0.pk3");
    p.exists().then_some(p)
}

/// Cvars, commands and the Rust file system on a tree with pak0.pk3 (the
/// C side's are started too: common's helpers start both).
unsafe fn fs_up(pak: &std::path::Path) {
    common::fs_reset();
    ref_cvar_reset();
    ref_cmd_reset();
    qcommon::cvar::reset_for_tests();
    qcommon::cmd::reset_for_tests();
    qcommon::cmd::Cbuf_Init();
    ref_shim_set_running(0, 0);
    ref_Cmd_Init();
    ref_Cvar_Init();
    qcommon::cmd::Cmd_Init();
    qcommon::cvar::Cvar_Init();
    let r = common::root("bgpm");
    let _ = std::fs::remove_dir_all(&r);
    std::fs::create_dir_all(r.join("baseq3")).unwrap();
    std::os::unix::fs::symlink(pak, r.join("baseq3/pak0.pk3")).unwrap();
    common::fs_start_kept("bgpm", &[]);
    drain_output();
}

fn drain_output() {
    let mut buf = vec![0 as c_char; 1 << 20];
    unsafe { ref_shim_take_output(buf.as_mut_ptr(), buf.len() as c_int) };
}

/// Loads a map into the Rust collision map; false if it is not there.
unsafe fn load_map(name: &str) -> bool {
    use qcommon::cm::load;
    let cname = CString::new(name).unwrap();
    load::CM_ClearMap();
    ref_shim_hunk_clear();
    let mut fh = 0;
    if qcommon::files::FS_FOpenFileRead(cname.as_ptr(), &mut fh, 1) <= 0 {
        return false;
    }
    qcommon::files::FS_FCloseFile(fh);
    let mut checksum = 0;
    load::CM_LoadMap(cname.as_ptr(), 0, &mut checksum);
    drain_output();
    true
}

const PLAYER_MINS: [f32; 3] = [-15.0, -15.0, -24.0];
const PLAYER_MAXS: [f32; 3] = [15.0, 15.0, 32.0];

/// True if the player's box at o is not in solid.
unsafe fn open_at(o: [f32; 3]) -> bool {
    let mut t: qcommon::sys::trace_t = zeroed();
    let mut mins = PLAYER_MINS;
    let mut maxs = PLAYER_MAXS;
    qcommon::cm::trace::CM_BoxTrace(&mut t, o.as_ptr(), o.as_ptr(), mins.as_mut_ptr(), maxs.as_mut_ptr(), 0, g::MASK_PLAYERSOLID, 0);
    t.startsolid == 0 && t.allsolid == 0
}

/// Where to put players on the loaded map: spawn points and item spots
/// (from the entity string), spots in water, and random open points.
unsafe fn spots() -> (Vec<[f32; 3]>, usize) {
    use qcommon::cm::load;
    let mut v = Vec::new();
    let ents = cstr(load::CM_EntityString());
    let mut class = String::new();
    let mut origin: Option<[f32; 3]> = None;
    for line in ents.lines() {
        let l = line.trim();
        if l == "{" {
            class.clear();
            origin = None;
        } else if l == "}" {
            if let Some(o) = origin {
                if class.starts_with("info_player") || class.starts_with("team_CTF_") || class.starts_with("item_")
                    || class.starts_with("weapon_") || class.starts_with("ammo_") || class.starts_with("holdable_")
                {
                    v.push([o[0], o[1], o[2] + 9.0]);
                }
            }
        } else if let Some(rest) = l.strip_prefix("\"classname\" \"") {
            class = rest.trim_end_matches('"').to_string();
        } else if let Some(rest) = l.strip_prefix("\"origin\" \"") {
            let n: Vec<f32> = rest.trim_end_matches('"').split_whitespace().filter_map(|x| x.parse().ok()).collect();
            if n.len() == 3 {
                origin = Some([n[0], n[1], n[2]]);
            }
        }
    }
    // water, slime and lava: a grid over each brush, at several depths
    let cm = &*addr_of!(load::cm);
    let mut wet = 0;
    for i in 0..cm.numBrushes as usize {
        let b = &*cm.brushes.add(i);
        if b.contents & g::MASK_WATER == 0 {
            continue;
        }
        let (lo, hi) = (b.bounds[0], b.bounds[1]);
        for gx in 1..4 {
            for gy in 1..4 {
                let x = lo[0] + (hi[0] - lo[0]) * gx as f32 / 4.0;
                let y = lo[1] + (hi[1] - lo[1]) * gy as f32 / 4.0;
                for z in [hi[2] + 20.0, hi[2] + 2.0, hi[2] - 10.0, hi[2] - 30.0, hi[2] - 60.0, lo[2] + 25.0] {
                    let o = [x, y, z];
                    if open_at(o) {
                        v.push(o);
                        wet += 1;
                    }
                }
            }
        }
    }
    // random open points in the world's bounds
    let w = &*cm.cmodels;
    let mut seed: u32 = 12345;
    let mut rnd = || {
        seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
        (seed >> 8) as f32 / (1u32 << 24) as f32
    };
    let mut found = 0;
    for _ in 0..4000 {
        let o = [
            w.mins[0] + rnd() * (w.maxs[0] - w.mins[0]),
            w.mins[1] + rnd() * (w.maxs[1] - w.mins[1]),
            w.mins[2] + rnd() * (w.maxs[2] - w.mins[2]),
        ];
        if open_at(o) {
            v.push(o);
            found += 1;
            if found == 60 {
                break;
            }
        }
    }
    (v, wet)
}

/// The maps of pak0.pk3 (those not there are skipped).
fn maps() -> Vec<String> {
    let mut v: Vec<String> = (0..20).map(|i| format!("maps/q3dm{i}.bsp")).collect();
    v.extend((1..7).map(|i| format!("maps/q3tourney{i}.bsp")));
    v.extend((1..5).map(|i| format!("maps/q3ctf{i}.bsp")));
    v
}

// The map loading and the cm traces need more than a test thread's 2 MB
// stack in the unoptimised (debug) profile, which land.sh tests.
#[test]
fn pmove_maps() {
    big_stack(pmove_maps_body);
}

/// Runs f on a thread with a 256 MB stack, passing its panic on.
fn big_stack(f: fn()) {
    let t = std::thread::Builder::new().stack_size(256 << 20).spawn(f).unwrap();
    if let Err(e) = t.join() {
        std::panic::resume_unwind(e);
    }
}

fn pmove_maps_body() {
    let Some(pak) = pak0() else {
        eprintln!("pak0.pk3 not found (set Q3H_PAKS): skipping Pmove on the maps");
        return;
    };
    let _g = lock();
    unsafe { fs_up(&pak) };
    let mut total = Seen::default();
    let mut loaded = 0;
    for name in &maps() {
        if !unsafe { load_map(name) } {
            eprintln!("{name}: not in pak0.pk3");
            continue;
        }
        loaded += 1;
        let (spots, wet) = unsafe { spots() };
        assert!(!spots.is_empty(), "{name}: no spots");
        for p in pairs() {
            let mut seen = Seen::default();
            let n = num_items(p);
            run(
                &format!("Pmove on {name}"),
                30,
                (
                    any::<prop::sample::Index>(),
                    prop_oneof![4 => Just([0.0f32; 3]), 2 => prop::array::uniform3(-24f32..24.0), 1 => prop::array::uniform3(-200f32..200.0)],
                    prop::bool::weighted(0.1),
                    player(p.mp, n),
                    prop::collection::vec(cmd_spec(), 5..40),
                ),
                |(at, off, keep_solid, pl, cmds)| unsafe {
                    USE_MAP = true;
                    let s = spots[at.index(spots.len())];
                    let mut o = [s[0] + off[0], s[1] + off[1], s[2] + off[2]];
                    if !keep_solid && !open_at(o) {
                        o = s;
                    }
                    let mut ps = pl.0;
                    ps.origin = o;
                    // mostly alive players that move normally
                    if at.index(3) != 0 {
                        ps.pm_type = g::PM_NORMAL;
                        ps.stats[0] = ps.stats[0].wrapping_abs().max(1);
                        ps.pm_flags &= !(g::PMF_TIME_WATERJUMP | g::PMF_GRAPPLE_PULL | g::PMF_RESPAWNED);
                        ps.powerups[g::PW_FLIGHT as usize] = 0;
                    }
                    pmove_sequence(p, &ps, &cmds, &mut seen)
                },
            );
            eprintln!("{name} ({} spots, {wet} wet), {}: {seen:?}", spots.len(), p.name());
            total.add(&seen);
        }
    }
    eprintln!("Pmove on the maps agrees: {total:?}");
    assert!(loaded > 10, "{loaded} maps");
    assert!(total.calls > 1000 && total.steps > 10 && total.jumps > 10 && total.lands > 10 && total.water[3] > 10);
}

//! The whole game module against id's C, in lockstep: the Rust module
//! (libq3game.so / libq3game_mp.so) and the C reference (qagame_*.so, id's
//! code/game) are loaded into one process, each with an engine of its own
//! (`Host`: cvars, configstrings, clients, linked entities, command buffer,
//! rand() state, area portals ...), and are fed identical inputs: a scripted
//! game (seeded) of GAME_INIT, clients connecting with random userinfo,
//! usercmds (moving, aiming at each other, firing, switching weapons,
//! jumping), client commands (say, team, follow, callvote/vote, give, kill,
//! junk...), console commands, userinfo changes, disconnects, map_restart,
//! frames, shutdown. After every engine action the two modules' calls are
//! compared: every syscall they made, normalised (call number, arguments as
//! the engine reads them, pointers into the module's g_entities as entity
//! numbers, strings and in-buffers by content, floats by bits, vmCvar_t * by
//! the object and the cvar they name), what the host answered, and the
//! vmMain return values; then what the engine reads of them in place, every
//! entity's sharedEntity_t and every client's playerState_t. With
//! LOCKSTEP_STATE=op (or Q3H_STATE=1) also their internal state: every
//! gentity_t, gclient_t and level_locals_t field by field (pointers
//! normalised to entity / client / item numbers, strings, function names),
//! and the syscalls' pointers named by the module global they point into;
//! that is for diagnosis, as it breaks on any refactor of the Rust
//! module's data. The first difference stops the case with the case seed,
//! the frame, the module call and syscall, and a readable diff.
//!
//! Run (from the checkout, through harness/heavy.sh; about 40 s for the
//! default 6 cases of 3000 frames in each game):
//!
//! ```text
//! harness/heavy.sh sh -c 'cd rust && cargo test --release -j 6 -p q3ref-game --test lockstep -- --nocapture'
//! ```
//!
//! Environment: LOCKSTEP_SEED (base seed, default 1), LOCKSTEP_CASES
//! (cases per game, default 6; 2 with debug assertions, as in the quick
//! profile), LOCKSTEP_FRAMES (frames per case, default 3000; 1500 with
//! debug assertions; the bot cases likewise 4 or 2 of 3000 or 1500), LOCKSTEP_GAME (baseq3, missionpack, both: default both),
//! LOCKSTEP_MAP (force a map), LOCKSTEP_CASE (run only that case index),
//! LOCKSTEP_STATE (none: the default, no internal state compared; op:
//! the internal state after every engine action, the default with
//! Q3H_STATE=1; frame: after every frame only), LOCKSTEP_QVM=1 (run the
//! shipped 1.32 QVM as a third participant and report where it first
//! diverges), LOCKSTEP_VERBOSE=1 (each engine action; 2: with all its
//! calls and syscalls), LOCKSTEP_BEFORE (how many of the events before a
//! difference its report shows, default 4). A difference in the calls
//! also reports the first difference in the state the action left.
//! LOCKSTEP_C_DIR: the directory of the C modules instead of q3ref-game's
//! own (qagame_baseq3.so, qagame_missionpack.so), e.g. a gcov build of the
//! oracle for coverage (Native::fresh() calls its exported
//! q3ref_gcov_flush, if it has one, before restoring the module's data,
//! which holds the counters). The paks: q3testkit::paks's baseq3 and
//! missionpack (Q3H_PAKS, Q3H_MP_PAKS, else the reference install or
//! Steam's); without them the test skips, or fails with Q3H_REQUIRE_PAKS=1.
//!
//! The bot cases (the test `lockstep_bots`: bot_enable 1) add 2-6 bots
//! through the game's own "addbot <name> <skill 1-5> [team] [delay]" (a
//! name with no bot file among them), on maps with AAS files, every
//! gametype the map has. Half of them are calm matches (bots only, no
//! console commands after the bots are added, no g_password); the others
//! add 0-2 scripted clients, the console commands of the other cases, and
//! now and then an "addbot", "clientkick <bot>" or "kick allbots" (and
//! bots added again). Each host has its own botlib
//! (q3botlib, built as the cdylib lockstep-botlib and loaded from a copy
//! of the file, as its state is global), with the engine's side of the
//! bots as code/server has it: SV_BotInitBotLib's import table (traces,
//! PVS, the BSP, memory, files, debug polygons, bot client commands),
//! BOTLIB_SETUP latched on bot_enable, G_BOT_ALLOCATE_CLIENT / FREE_CLIENT,
//! SV_BotFrame (BOTAI_START_FRAME) before each GAME_RUN_FRAME and in the
//! SV_SpawnServer settle frames, the bots' reliable command queues
//! (BOTLIB_GET_CONSOLE_MESSAGE: every print, chat, cs and bcs the server
//! sends them, the drop messages, map_restart), their snapshots
//! (SV_BuildClientSnapshot's entity list, for BOTLIB_GET_SNAPSHOT_ENTITY),
//! BOTLIB_USER_COMMAND as SV_ClientThink, bots reconnected by
//! SV_SpawnServer, bot pings 0. Every BOTLIB_* call is recorded as the
//! other syscalls (tests/lockstep/botlib.rs, generated from sv_game.c and
//! botlib.h by genbotlib.py: in-structs by content, out-structs by the
//! bytes the call changed, as the rest is the module's own: the C's
//! uninitialised locals, the Rust's zeroed ones), and
//! ai_main.c's botstates (every bot_state_t) is compared with the state
//! (LOCKSTEP_STATE=op).
//! The libc rand() state is the host's (the botlib's rand() is libc's): a
//! difference report gives each side's rand() calls since srand. Each case
//! reports the botlib calls, the bots added, the distance they moved,
//! their shots and kills and best score. About 30 s in release for the
//! default 4 cases of 3000 frames per game (seed 1: up to 2.8 million
//! syscalls and 2.2 million botlib calls a case, the bots scoring up to
//! 120); LOCKSTEP_BOT_CASES and LOCKSTEP_BOT_FRAMES for more:
//!
//! ```text
//! harness/heavy.sh sh -c 'cd rust && cargo test --release -j 6 -p q3ref-game --test lockstep lockstep_bots -- --nocapture'
//! ```
//!
//! The rare-path bot cases (the test `lockstep_bot_paths`,
//! tests/lockstep/paths.rs) are a fixed list: a map, gametype, bots and
//! scripted players each, calm (no limits, no warmup, no admin commands
//! but their own), aimed at what the random cases seldom reach: activate
//! goals (the button and door of q3dm7, in both games), chat
//! (bot_fastchat, bot_testichat, bot_testrchat, players' chat the bots
//! reply to), team orders in team chat and tells (every order of the
//! botfiles' match.c, with the bots' and the items' names), missionpack
//! voice commands, CTF, one flag CTF, overload, harvester and TDM (the
//! leader's orders for teams of 2, 3 and more), bots moved to the
//! spectators and back, bot_report, bot_challenge, bot_interbreedchar.
//! LOCKSTEP_PATH_CASE (the cases whose name contains it),
//! LOCKSTEP_PATH_FRAMES (frames per case instead of each case's own).
//! About 100 s in release, 5 minutes in the dev profile:
//!
//! ```text
//! harness/heavy.sh sh -c 'cd rust && cargo test --release -j 6 -p q3ref-game --test lockstep lockstep_bot_paths -- --nocapture'
//! ```
//!
//! Approximations of the engine (the same for both modules, so they cannot
//! hide a difference between them, but a module could behave differently
//! with a real server): no network, no snapshots for the scripted clients
//! (which acknowledge every reliable command at once) and no timeouts;
//! pings are fixed per client; G_MILLISECONDS is svs.time plus a call
//! counter; G_REAL_TIME is a fixed date; the botlib's zone memory is zeroed
//! (Z_TagMalloc's is not) and Z_AvailableMemory is a constant; debug
//! polygons are not drawn; the map is loaded once for all hosts (the
//! collision map is global) and
//! "map"/"devmap" sent by the game are not executed; the engine cvars are a
//! plausible dedicated-server set, not all of them (sv_cheats is cvar 0, as
//! Cvar_Init makes it: a vmCvar_t the game never registered reads it); a
//! Com_Error (G_ERROR) or a crash inside a module call abandons the call,
//! takes the server down (GAME_SHUTDOWN, every client gone) and the case
//! starts the map again and reconnects its clients; the gamedate line
//! G_InitGame prints (__DATE__) is compared without its date.
//!
//! The QVM (LOCKSTEP_QVM=1; its syscall stream and shared entity / player
//! states against the C's, without its TRAP_* calls) parts from the C
//! early in every case (seed 1, 3 cases of 1500 frames each game): in
//! baseq3 at the first spawn, by 1 ulp in a pmove trace (q3dm6) or in a
//! mover's s.origin2 at GAME_INIT (q3dm13): the VM's float code (lcc,
//! interpreted) does not round as gcc's does; or by the spawn point
//! (q3dm17): the QVM's rand() is bg_lib.c's own generator, not libc's. In
//! missionpack at GAME_INIT: CS_SHADERSTATE, whose "%5.2f" bg_lib.c's
//! vsprintf pads as glibc does not ("    0.00" against " 0.00").
//!
//! id's own bugs the cases meet, the same in both modules (C and port):
//! - CTF (g_gametype 4) crashes at GAME_INIT on x86-64: Team_InitGame sets
//!   teamgame.blueStatus = -1 in an enum the compiler makes unsigned, and
//!   Team_SetFlagStatus indexes ctfFlagStatusRemap[0xffffffff] (SIGSEGV;
//!   on 32-bit x86 it read the byte before the array). The test records
//!   the crash in both modules and moves on to the next case.
//! - "give <item>" where the item starts solid (FinishSpawningItem frees
//!   it) then calls Touch_Item on the freed entity: G_ERROR
//!   "BG_CanItemBeGrabbed: index out of range".
//! - The script steers clear of two more: Cmd_FollowCycle_f loops forever
//!   for a "follow1"/"follow2" spectator when nobody can be followed (no
//!   attack button, no follownext/followprev then: `follow_hangs_avoided`),
//!   and "gc <n> 7" reads gc_orders[7], one past the array (undefined: the C
//!   finds a NULL and errors, the Rust module's copy of g_cmds.c the next
//!   object in its own data).
//! - With g_password set, a map_restart (a warmup's end among them) drops
//!   every bot with "Invalid password": ClientConnect skips the password
//!   check for `ent->r.svFlags & SVF_BOT`, which G_InitGame has just
//!   cleared (ioquake3 tests isBot). The calm bot cases run without one.
//! - The C reference had Info_RemoveKey's overlapping strcpy (undefined;
//!   glibc garbled userinfo): upstream-patches/qagame/04 makes it the
//!   memmove q3shared documents.
//!
//! Planted bugs, each alone in the Rust module and reverted (the script is
//! not kept; the run: the default configuration, both games, rebuilt for
//! each plant; every caught one stopped in the first case, baseq3): 9
//! caught of 11.
//! - g_syscalls.rs, trap_Trace with mins and maxs swapped: caught (frame 0,
//!   GAME_RUN_FRAME of the server start, a G_TRACE argument).
//! - g_syscalls.rs, trap_InPVS calling G_IN_PVS_IGNORE_PORTALS: caught
//!   (frame 54, the call number).
//! - g_syscalls.rs, trap_GetUserinfo passing bufferSize - 1: caught (frame
//!   1, CLIENT_CONNECT's G_GET_USERINFO).
//! - g_syscalls.rs, trap_EntityContact calling G_ENTITY_CONTACTCAPSULE:
//!   caught (frame 778, a trigger touched in CLIENT_THINK).
//! - g_syscalls.rs, trap_SetConfigstring passing num + 1: caught (GAME_INIT).
//! - g_syscalls.rs, PASSFLOAT converting the value instead of passing its
//!   bits: not caught. Only the botlib imports use it, and the cases run
//!   bot_enable 0.
//! - bg_pmove.c (a modified copy compiled into the module), JUMP_VELOCITY +
//!   1: caught (frame 53, the jumping client's next syscall).
//! - g_combat.c, knockback capped at 199 instead of 200: not caught: no hit
//!   in the cases does more than 200 damage (that takes quad damage).
//! - g_weapon.c, MACHINEGUN_SPREAD 220 instead of 200: caught (frame 51, the
//!   bullet's G_TRACE).
//! - g_items.c, health respawning after 36 s instead of 35: caught (frame
//!   289, the state: g_entities[179].nextthink).
//! - -Dceil=floor for the module's C (CheckArmor's armor save): caught
//!   (frame 563, the state: g_clients[4].ps.stats[0]).

#![allow(static_mut_refs, clippy::missing_safety_doc, clippy::too_many_arguments)]

// the shims (Com_Printf, Hunk_Alloc ...) and q_shared.c / q_math.c the
// host and qcommon use
extern crate q3ref;

#[path = "lockstep/host.rs"]
mod host;
#[path = "lockstep/native.rs"]
mod native;
#[path = "lockstep/qvm.rs"]
mod qvm;
#[path = "lockstep/walk.rs"]
mod walk;
#[path = "lockstep/paths.rs"]
mod paths;

#[path = "rust_module/mod.rs"]
mod rust_module;
use std::collections::HashMap;
use std::ffi::CString;
use std::path::PathBuf;
use std::time::Instant;

use host::*;
use walk::{base, mp, Bases, Ctx, Walk, V};

// ------------------------------------------------------------------ RNG

/// xorshift64*: the script's own generator.
#[derive(Clone)]
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Rng {
        let mut z = seed.wrapping_add(0x9e3779b97f4a7c15);
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        Rng((z ^ (z >> 31)) | 1)
    }
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545f4914f6cdd1d)
    }
    fn below(&mut self, n: u64) -> u64 {
        if n == 0 {
            0
        } else {
            self.next() % n
        }
    }
    fn range(&mut self, a: i64, b: i64) -> i64 {
        a + self.below((b - a + 1) as u64) as i64
    }
    fn chance(&mut self, p: f64) -> bool {
        ((self.next() >> 11) as f64 / (1u64 << 53) as f64) < p
    }
    fn pick<'a, T>(&mut self, v: &'a [T]) -> &'a T {
        &v[self.below(v.len() as u64) as usize]
    }
}

fn env_u64(name: &str, d: u64) -> u64 {
    std::env::var(name).ok().and_then(|s| s.parse().ok()).unwrap_or(d)
}

// ----------------------------------------------------- per-game types

/// The game's own struct types (q3game for baseq3, q3game_mp for
/// missionpack: some differ) and the constants that differ.
trait Game {
    type Ent: Walk + 'static;
    type Client: Walk + 'static;
    type Level: Walk + 'static;
    type Shared: Walk + 'static;
    type Ps: Walk + 'static;
    type Trace: Walk + 'static;
    type Cvar: Walk + 'static;
    type Ucmd: Walk + 'static;
    type BotState: Walk + 'static;
    const STAT_WEAPONS: usize;
    const NUM_WEAPONS: i32;
    fn item_size() -> usize;
    /// (sess.spectatorClient, pers.connected, sess.sessionTeam) of a gclient_t
    fn follow_state(client: usize) -> (i32, i32, i32);
}

macro_rules! game_impl {
    ($name:ident, $cr:ident) => {
        struct $name;
        impl Game for $name {
            type Ent = $cr::gentity_s;
            type Client = $cr::gclient_s;
            type Level = $cr::level_locals_t;
            type Shared = $cr::sharedEntity_t;
            type Ps = $cr::playerState_s;
            type Trace = $cr::trace_t;
            type Cvar = $cr::vmCvar_t;
            type Ucmd = $cr::usercmd_s;
            type BotState = $cr::bot_state_s;
            const STAT_WEAPONS: usize = $cr::STAT_WEAPONS as usize;
            const NUM_WEAPONS: i32 = $cr::WP_NUM_WEAPONS as i32;
            fn item_size() -> usize {
                std::mem::size_of::<$cr::gitem_s>()
            }
            fn follow_state(client: usize) -> (i32, i32, i32) {
                let c = unsafe { &*(client as *const $cr::gclient_s) };
                (c.sess.spectatorClient, c.pers.connected as i32, c.sess.sessionTeam as i32)
            }
        }
    };
}
game_impl!(Base, base);
game_impl!(Mp, mp);

// -------------------------------------------------------------- paks

use q3testkit::paks::{baseq3 as paks_dir, missionpack as mp_paks_dir};

/// The game tree: baseq3 (and missionpack) with links to the paks.
fn tree() -> PathBuf {
    let r = std::env::temp_dir().join(format!("q3lockstep-{}", std::process::id()));
    if r.exists() {
        return r;
    }
    std::fs::create_dir_all(r.join("baseq3")).unwrap();
    std::fs::create_dir_all(r.join("missionpack")).unwrap();
    std::fs::create_dir_all(r.join("home")).unwrap();
    if let Some(p) = paks_dir() {
        for i in 0..9 {
            let f = p.join(format!("pak{i}.pk3"));
            if f.exists() {
                std::os::unix::fs::symlink(&f, r.join(format!("baseq3/pak{i}.pk3"))).unwrap();
            }
        }
    }
    if let Some(p) = mp_paks_dir() {
        for i in 0..9 {
            let f = p.join(format!("pak{i}.pk3"));
            if f.exists() {
                std::os::unix::fs::symlink(&f, r.join(format!("missionpack/pak{i}.pk3"))).unwrap();
            }
        }
    }
    r
}

unsafe fn qset(name: &str, value: &str) {
    let n = CString::new(name).unwrap();
    let v = CString::new(value).unwrap();
    qcommon::cvar::Cvar_Set(n.as_ptr(), v.as_ptr());
}

static mut ENGINE_UP: bool = false;
static mut FS_GAME: Option<bool> = None;

/// qcommon's cvars, commands and file system, for the game mp or not.
unsafe fn fs_for(mp: bool) {
    if !ENGINE_UP {
        qcommon::cvar::reset_for_tests();
        qcommon::cmd::reset_for_tests();
        qcommon::cmd::Cbuf_Init();
        qcommon::cmd::Cmd_Init();
        qcommon::cvar::Cvar_Init();
        ENGINE_UP = true;
    }
    if FS_GAME == Some(mp) {
        return;
    }
    qcommon::files::reset_for_tests();
    let r = tree();
    qset("fs_basepath", r.to_str().unwrap());
    qset("fs_homepath", r.join("home").to_str().unwrap());
    qset("fs_game", if mp { "missionpack" } else { "" });
    qcommon::files::FS_InitFilesystem();
    FS_GAME = Some(mp);
    drain_shim_output();
}

static mut MAP_CHECKSUM: i32 = 0;

unsafe fn load_map(name: &str) -> bool {
    qcommon::cm::load::CM_ClearMap();
    extern "C" {
        fn ref_shim_hunk_clear();
    }
    ref_shim_hunk_clear();
    let path = CString::new(format!("maps/{name}.bsp")).unwrap();
    let mut buf: *mut std::ffi::c_void = std::ptr::null_mut();
    let len = qcommon::files::FS_ReadFile(path.as_ptr(), &mut buf);
    if len <= 0 {
        return false;
    }
    qcommon::files::FS_FreeFile(buf);
    let mut checksum = 0;
    qcommon::cm::load::CM_LoadMap(path.as_ptr(), 0, &mut checksum);
    MAP_CHECKSUM = checksum as i32;
    drain_shim_output();
    true
}

// ------------------------------------------------------------ modules

struct Modules {
    c: native::Native,
    r: native::Native,
    q: Option<qvm::Qvm>,
}

static mut MODULES: [Option<Modules>; 2] = [None, None];

unsafe fn modules(mp: bool) -> &'static mut Modules {
    let slot = &mut MODULES[mp as usize];
    if slot.is_none() {
        let c = native::Native::load("C", q3ref_game::c_module_path(mp));
        let r = native::Native::rust("Rust", rust_module::module(mp));
        *slot = Some(Modules { c, r, q: None });
    }
    slot.as_mut().unwrap()
}

/// A Participant that borrows a module owned by MODULES (hosts are made per
/// case, the modules loaded once).
struct Borrowed(*mut dyn Participant);

impl Participant for Borrowed {
    fn label(&self) -> &str {
        unsafe { (*self.0).label() }
    }
    fn fresh(&mut self) {
        unsafe { (*self.0).fresh() }
    }
    fn call(&mut self, args: &[std::ffi::c_int; 13]) -> native::CallEnd {
        unsafe { (*self.0).call(args) }
    }
    fn mem(&self, a: isize) -> *mut u8 {
        unsafe { (*self.0).mem(a) }
    }
    fn name_of(&self, a: isize) -> Option<String> {
        unsafe { (*self.0).name_of(a) }
    }
    fn native(&self) -> Option<&native::Native> {
        unsafe { (*self.0).native() }
    }
    fn ptr_size(&self) -> usize {
        unsafe { (*self.0).ptr_size() }
    }
}

// ------------------------------------------------------------- reports

fn show_rec<G: Game>(r: &Rec) -> String {
    let mut s = format!("{}(", syscall_name(r.num));
    s.push_str(&r.args.iter().map(|a| a.show()).collect::<Vec<_>>().join(", "));
    s.push_str(&format!(") = {}", r.ret));
    if !r.out.is_empty() {
        s.push_str(&format!(" -> [{}]", r.out.iter().map(|a| a.show()).collect::<Vec<_>>().join(", ")));
    }
    s
}

fn show_ev<G: Game>(e: &Ev) -> String {
    match e {
        Ev::Call(c, a) => format!("vmMain({}, {:?})", game_cmd_name(*c), a),
        Ev::Sys(r) => show_rec::<G>(r),
        Ev::Ret(a) => format!("vmMain returned {}", a.show()),
        Ev::Aborted => "vmMain abandoned (longjmp)".into(),
        Ev::Engine(s) => format!("[engine] {s}"),
    }
}

/// Field diffs of two struct byte copies of the same kind.
fn bytes_diff<G: Game>(what: &str, a: &[u8], b: &[u8], la: &str, lb: &str) -> Vec<String> {
    let d = |va: Vec<V>, vb: Vec<V>, f: fn(&str, &[V], &[V], &str, &str, usize) -> Vec<String>| f("  ", &va, &vb, la, lb, 30);
    match what {
        "sharedEntity_t" => d(walk::values_of::<G::Shared>(a), walk::values_of::<G::Shared>(b), walk::diff_lines::<G::Shared>),
        "trace_t" => d(walk::values_of::<G::Trace>(a), walk::values_of::<G::Trace>(b), walk::diff_lines::<G::Trace>),
        "vmCvar_t" => d(walk::values_of::<G::Cvar>(a), walk::values_of::<G::Cvar>(b), walk::diff_lines::<G::Cvar>),
        "usercmd_t" => d(walk::values_of::<G::Ucmd>(a), walk::values_of::<G::Ucmd>(b), walk::diff_lines::<G::Ucmd>),
        "bot_goal_s" => d(walk::values_of::<base::bot_goal_s>(a), walk::values_of::<base::bot_goal_s>(b), walk::diff_lines::<base::bot_goal_s>),
        "bot_entitystate_s" => d(
            walk::values_of::<base::bot_entitystate_s>(a),
            walk::values_of::<base::bot_entitystate_s>(b),
            walk::diff_lines::<base::bot_entitystate_s>,
        ),
        "bot_initmove_s" => d(walk::values_of::<base::bot_initmove_s>(a), walk::values_of::<base::bot_initmove_s>(b), walk::diff_lines::<base::bot_initmove_s>),
        "aas_entityinfo_s" => d(
            walk::values_of::<base::aas_entityinfo_s>(a),
            walk::values_of::<base::aas_entityinfo_s>(b),
            walk::diff_lines::<base::aas_entityinfo_s>,
        ),
        "bot_moveresult_s" => d(
            walk::values_of::<base::bot_moveresult_s>(a),
            walk::values_of::<base::bot_moveresult_s>(b),
            walk::diff_lines::<base::bot_moveresult_s>,
        ),
        "aas_clientmove_s" => d(
            walk::values_of::<base::aas_clientmove_s>(a),
            walk::values_of::<base::aas_clientmove_s>(b),
            walk::diff_lines::<base::aas_clientmove_s>,
        ),
        "aas_predictroute_s" => d(
            walk::values_of::<base::aas_predictroute_s>(a),
            walk::values_of::<base::aas_predictroute_s>(b),
            walk::diff_lines::<base::aas_predictroute_s>,
        ),
        "bot_match_s" => d(walk::values_of::<base::bot_match_s>(a), walk::values_of::<base::bot_match_s>(b), walk::diff_lines::<base::bot_match_s>),
        "bot_input_s" => d(walk::values_of::<base::bot_input_s>(a), walk::values_of::<base::bot_input_s>(b), walk::diff_lines::<base::bot_input_s>),
        "weaponinfo_s" => d(walk::values_of::<base::weaponinfo_s>(a), walk::values_of::<base::weaponinfo_s>(b), walk::diff_lines::<base::weaponinfo_s>),
        _ => {
            let k = a.iter().zip(b.iter()).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len()));
            vec![format!(
                "  first differing byte {k} (lengths {} {}): {la} \"{}\" | {lb} \"{}\"",
                a.len(),
                b.len(),
                walk::show_bytes(&a[k.saturating_sub(16)..(k + 48).min(a.len())]),
                walk::show_bytes(&b[k.saturating_sub(16)..(k + 48).min(b.len())])
            )]
        }
    }
}

fn rec_diff<G: Game>(a: &Rec, b: &Rec, la: &str, lb: &str) -> Vec<String> {
    let mut out = Vec::new();
    if a.num != b.num {
        out.push(format!("  call number: {la} {} | {lb} {}", syscall_name(a.num), syscall_name(b.num)));
        return out;
    }
    for (what, xa, xb) in [("arg", &a.args, &b.args), ("out", &a.out, &b.out)] {
        for i in 0..xa.len().max(xb.len()) {
            let (p, q) = (xa.get(i), xb.get(i));
            if p == q {
                continue;
            }
            match (p, q) {
                (Some(A::Bytes(t, x)), Some(A::Bytes(t2, y))) if t == t2 => {
                    out.push(format!("  {what} {i} ({t}):"));
                    out.extend(bytes_diff::<G>(t, x, y, la, lb));
                }
                (Some(A::Out(t, x)), Some(A::Out(t2, y))) if t == t2 => {
                    // (the bytes neither call changed as 0)
                    let (x, y) = host::Written::masked(x, y);
                    out.push(format!("  {what} {i} ({t}, the bytes a call changed):"));
                    out.extend(bytes_diff::<G>(t, &x, &y, la, lb));
                }
                _ => out.push(format!(
                    "  {what} {i}: {la} {} | {lb} {}",
                    p.map(|v| v.show()).unwrap_or("-".into()),
                    q.map(|v| v.show()).unwrap_or("-".into())
                )),
            }
        }
    }
    if a.ret != b.ret {
        out.push(format!("  return: {la} {} | {lb} {}", a.ret, b.ret));
    }
    out
}

/// The report for the first difference between two event streams.
fn stream_report<G: Game>(ea: &[Ev], eb: &[Ev], la: &str, lb: &str) -> Option<String> {
    let k = (0..ea.len().max(eb.len())).find(|&i| ea.get(i) != eb.get(i))?;
    // the module calls the difference is in
    let mut stack: Vec<(usize, i32, Vec<i32>, usize)> = Vec::new();
    for (i, e) in ea.iter().enumerate().take(k) {
        match e {
            Ev::Call(c, a) => stack.push((i, *c, a.clone(), 0)),
            Ev::Ret(_) | Ev::Aborted => {
                stack.pop();
            }
            Ev::Sys(_) => {
                if let Some(t) = stack.last_mut() {
                    t.3 += 1;
                }
            }
            _ => {}
        }
    }
    let mut s = String::new();
    if stack.is_empty() {
        s.push_str("between module calls (engine side)\n");
    }
    for (d, (i, c, a, n)) in stack.iter().enumerate() {
        s.push_str(&format!(
            "{}module call: vmMain({}, {:?}) (event {i}); difference at its syscall #{n}\n",
            "  ".repeat(d),
            game_cmd_name(*c),
            a
        ));
    }
    s.push_str(&format!("event #{k} of this engine action:\n"));
    for i in k.saturating_sub(env_u64("LOCKSTEP_BEFORE", 4) as usize)..k {
        s.push_str(&format!("  before: {}\n", show_ev::<G>(&ea[i])));
    }
    s.push_str(&format!("  {la}: {}\n", ea.get(k).map(show_ev::<G>).unwrap_or("(no more events)".into())));
    s.push_str(&format!("  {lb}: {}\n", eb.get(k).map(show_ev::<G>).unwrap_or("(no more events)".into())));
    if let (Some(Ev::Sys(x)), Some(Ev::Sys(y))) = (ea.get(k), eb.get(k)) {
        for l in rec_diff::<G>(x, y, la, lb) {
            s.push_str(&l);
            s.push('\n');
        }
    }
    Some(s)
}

// --------------------------------------------------------------- notes

#[derive(Default, Debug)]
struct Notable {
    deaths: u64,
    item_pickups: u64,
    global_pickups: u64,
    shots: u64,
    missile_hits: u64,
    teleports: u64,
    jump_pads: u64,
    pains: u64,
    item_respawns: u64,
    mover_starts: u64,
    team_sounds: u64,
    taunts: u64,
    use_items: u64,
    intermissions: u64,
    votes_called: u64,
    denied_connects: u64,
    follow_hangs_avoided: u64,
    /// the botlib bots: added (allocated), the distance they moved, their
    /// shots, the kills they made, their best score
    bots_added: u64,
    bot_distance: u64,
    bot_shots: u64,
    bot_kills: u64,
    bot_best_score: i32,
}

// ---------------------------------------------------------------- case

struct Bot {
    view: [f32; 3],
    mode: u32,
    mode_until: i32,
    last_st: i32,
    move_f: i8,
    move_r: i8,
    target: i32,
}

struct Case<'a, G: Game> {
    seed: u64,
    hosts: Vec<Box<Host>>,
    /// whether hosts[2] (the QVM) is still compared
    qvm_live: bool,
    qvm_report: Option<String>,
    mp: bool,
    frame: u32,
    ops: u64,
    syscalls_compared: u64,
    calls_compared: u64,
    notable: Notable,
    caches: Vec<HashMap<usize, u32>>,
    bots: Vec<Option<Bot>>,
    last_seq: Vec<i32>,
    mover_tr: HashMap<i32, i32>,
    /// per client: ps.externalEventTime last seen; per entity: s.event
    last_ext: Vec<i32>,
    last_ev: Vec<i32>,
    /// the bots' origins last frame
    bot_origin: Vec<Option<[f32; 3]>>,
    /// the obituary temp entities seen (entity, its target and attacker)
    last_obit: Vec<(i32, i32)>,
    state_mode: StateMode,
    verbose: bool,
    cheats: bool,
    /// where the server stopped (a G_ERROR both modules made)
    stopped_at: Vec<String>,
    _g: std::marker::PhantomData<&'a G>,
}

impl<'a, G: Game> Case<'a, G> {
    fn fail(&self, what: &str, detail: String) -> String {
        // libc rand() calls since srand(randomSeed), on each side
        let rc = |h: &Host| unsafe { h.rand_calls() }.map_or("over 50M".to_string(), |n| n.to_string());
        let detail = format!(
            "{detail}\n  libc rand() calls since srand({}): {} {} | {} {}",
            self.hosts[0].random_seed,
            self.hosts[0].label(),
            rc(&self.hosts[0]),
            self.hosts[1].label(),
            rc(&self.hosts[1])
        );
        format!(
            "LOCKSTEP DIFFERENCE ({}): case seed {:#x}, {}, frame {}, svs.time {}\n{what}\n{detail}",
            if self.mp { "missionpack" } else { "baseq3" },
            self.seed,
            if self.mp { "missionpack" } else { "baseq3" },
            self.frame,
            self.hosts[0].svs_time
        )
    }

    /// Runs one engine action on every host and compares what the modules
    /// did.
    fn each(&mut self, desc: &str, f: &mut dyn FnMut(&mut Host)) -> Result<(), String> {
        let n = if self.qvm_live { self.hosts.len() } else { 2 };
        for h in self.hosts.iter_mut().take(n) {
            h.events.clear();
            f(h);
        }
        self.ops += 1;
        if self.verbose {
            eprintln!("[frame {}] {desc}: {} events", self.frame, self.hosts[0].events.len());
            if std::env::var("LOCKSTEP_VERBOSE").as_deref() == Ok("2") {
                for e in &self.hosts[0].events {
                    eprintln!("    {}", show_ev::<G>(e));
                }
            }
        }
        let (la, lb) = (self.hosts[0].label(), self.hosts[1].label());
        if let Some(r) = stream_report::<G>(&self.hosts[0].events, &self.hosts[1].events, &la, &lb) {
            // and the first difference in the state the action left (the
            // modules went on in their own ways after the difference, but
            // what led to it is often there: a field no syscall showed)
            let st = if self.state_mode == StateMode::None {
                match Self::shared_diff(&self.hosts[0], &self.hosts[1]) {
                    Ok(()) => "  the game data the engine reads, after the action: the same (LOCKSTEP_STATE=op compares all)".to_string(),
                    Err(e) => format!("  the game data the engine reads, after the action:\n{e}"),
                }
            } else {
                match self.state(desc) {
                    Ok(()) => "  the state after the action: the same".to_string(),
                    Err(e) => format!("  the state after the action:\n{}", e.lines().skip(2).filter(|l| !l.contains("libc rand() calls")).collect::<Vec<_>>().join("\n")),
                }
            };
            return Err(self.fail(&format!("engine action: {desc}"), format!("{r}\n{st}")));
        }
        let evs = std::mem::take(&mut self.hosts[0].events);
        for e in &evs {
            match e {
                Ev::Sys(r) => {
                    self.syscalls_compared += 1;
                    self.note_sys(r);
                }
                Ev::Call(..) => self.calls_compared += 1,
                _ => {}
            }
        }
        self.hosts[0].events = evs;
        if self.hosts[0].ended != self.hosts[1].ended {
            return Err(self.fail(desc, format!("server ended: {:?} | {:?}", self.hosts[0].ended, self.hosts[1].ended)));
        }
        // the action that made a Com_Error (the server stays down until
        // run_case starts it again)
        let fresh_error = self.hosts[0].events.iter().any(|e| matches!(e, Ev::Engine(s) if s.starts_with("Com_Error")));
        if let Some(e) = self.hosts[0].ended.clone().filter(|_| fresh_error) {
            self.stopped_at.push(format!("frame {}, {desc}: {e}", self.frame));
            if self.verbose {
                let evs = &self.hosts[0].events;
                for e in &evs[evs.len().saturating_sub(40)..] {
                    eprintln!("    {}", show_ev::<G>(e));
                }
            }
        }
        if self.qvm_live && self.hosts.len() > 2 {
            let lq = self.hosts[2].label();
            let qa = lenient(&self.hosts[0].events);
            let qb = lenient(&self.hosts[2].events);
            if let Some(r) = stream_report::<G>(&qa, &qb, &la, &lq) {
                self.qvm_report = Some(format!(
                    "frame {} (svs.time {}), after {} engine actions, {} module calls compared; engine action: {desc}\n{r}",
                    self.frame, self.hosts[0].svs_time, self.ops, self.calls_compared
                ));
                self.qvm_live = false;
            } else if let Err(e) = self.qvm_state() {
                self.qvm_report = Some(format!(
                    "frame {} (svs.time {}), after {} engine actions; engine action: {desc}\n{e}",
                    self.frame, self.hosts[0].svs_time, self.ops
                ));
                self.qvm_live = false;
            }
        }
        // what the engine reads of the modules in place
        if let Err(d) = Self::shared_diff(&self.hosts[0], &self.hosts[1]) {
            return Err(self.fail(&format!("engine action: {desc}"), format!("the game data the engine reads differs:\n{d}")));
        }
        if self.state_mode == StateMode::Op {
            self.state(desc)?;
        }
        Ok(())
    }

    fn note_sys(&mut self, r: &Rec) {
        if r.num == 34 && r.ret >= 0 {
            self.notable.bots_added += 1;
        }
        // CS_VOTE_TIME and CS_TEAMVOTE_TIME set (a vote can pass within the
        // frame, before level.voteTime is seen)
        if r.num == 18 {
            if let [A::I(8 | 12 | 13), A::S(s), ..] = &r.args[..] {
                if !s.is_empty() {
                    self.notable.votes_called += 1;
                }
            }
            // CS_INTERMISSION
            if let [A::I(22), A::S(s), ..] = &r.args[..] {
                if s == b"1" {
                    self.notable.intermissions += 1;
                }
            }
        }
        if r.num == 30 {
            if let Some(A::Bytes(_, b)) = r.out.first() {
                let e = unsafe { &*(b.as_ptr() as *const base::sharedEntity_t) };
                let t = e.s.eType;
                if t > base::ET_EVENTS as i32 {
                    let ev = (t - base::ET_EVENTS as i32) as u32;
                    match ev {
                        x if x == base::EV_OBITUARY as u32 => self.notable.deaths += 1,
                        x if x == base::EV_GLOBAL_ITEM_PICKUP as u32 => self.notable.global_pickups += 1,
                        x if x == base::EV_PLAYER_TELEPORT_IN as u32 => self.notable.teleports += 1,
                        x if x == base::EV_MISSILE_HIT as u32 => self.notable.missile_hits += 1,
                        x if x == base::EV_ITEM_RESPAWN as u32 => self.notable.item_respawns += 1,
                        x if x == base::EV_GLOBAL_TEAM_SOUND as u32 => self.notable.team_sounds += 1,
                        _ => {}
                    }
                }
            }
        }
    }

    fn bases(&self, h: &Host) -> Bases {
        let n = h.part.native().unwrap();
        let items = n.sym_addr("bg_itemlist");
        let num_items = {
            let p = n.sym_addr("bg_numItems");
            if p == 0 {
                0
            } else {
                unsafe { *(p as *const i32) as usize }
            }
        };
        Bases {
            gents: h.gentities as usize,
            gent_size: h.gentity_size as usize,
            clients: h.game_clients as usize,
            client_size: h.game_client_size as usize,
            items,
            item_size: G::item_size(),
            num_items: num_items + 1,
        }
    }

    /// Compares the two native modules' state: level, clients, entities.
    fn state(&mut self, desc: &str) -> Result<(), String> {
        let (h0, h1) = (&self.hosts[0], &self.hosts[1]);
        if h0.gentity_size == 0 {
            return Ok(());
        }
        let (la, lb) = (h0.label(), h1.label());
        if h0.gentity_size != h1.gentity_size || h0.num_entities != h1.num_entities {
            return Err(self.fail(desc, format!("game data: {} entities of {} | {} of {}", h0.num_entities, h0.gentity_size, h1.num_entities, h1.gentity_size)));
        }
        if h0.gentity_size as usize != std::mem::size_of::<G::Ent>() {
            return Err(self.fail(desc, format!("sizeof(gentity_t) {} but the layout says {}", h0.gentity_size, std::mem::size_of::<G::Ent>())));
        }
        let (b0, b1) = (self.bases(h0), self.bases(h1));
        let (n0, n1) = (h0.part.native().unwrap(), h1.part.native().unwrap());
        let (mut c0, mut c1) = (std::mem::take(&mut self.caches[0]), std::mem::take(&mut self.caches[1]));
        let res = (|| {
            let mut x0 = Ctx::new(b0, Some(n0), &mut c0, false);
            let mut x1 = Ctx::new(b1, Some(n1), &mut c1, false);
            let (l0, l1) = (n0.sym_addr("level"), n1.sym_addr("level"));
            if l0 != 0 && l1 != 0 {
                if let Some(d) = walk::compare::<G::Level>("level.", l0, &mut x0, l1, &mut x1, &la, &lb) {
                    return Err(d.join("\n"));
                }
            }
            let maxc = h0.maxclients();
            for i in 0..maxc {
                let p0 = h0.game_clients as usize + i * h0.game_client_size as usize;
                let p1 = h1.game_clients as usize + i * h1.game_client_size as usize;
                if let Some(d) = walk::compare::<G::Client>(&format!("g_clients[{i}]."), p0, &mut x0, p1, &mut x1, &la, &lb) {
                    return Err(d.join("\n"));
                }
            }
            for i in 0..h0.num_entities.max(0) as usize {
                let p0 = h0.gentities as usize + i * h0.gentity_size as usize;
                let p1 = h1.gentities as usize + i * h1.gentity_size as usize;
                if let Some(d) = walk::compare::<G::Ent>(&format!("g_entities[{i}]."), p0, &mut x0, p1, &mut x1, &la, &lb) {
                    return Err(d.join("\n"));
                }
            }
            // the bots' state (ai_main.c's botstates)
            let (s0, s1) = (n0.sym_addr("botstates"), n1.sym_addr("botstates"));
            if s0 == 0 || s1 == 0 {
                return Err(format!("botstates: not found ({la} {s0:#x}, {lb} {s1:#x})"));
            }
            {
                for i in 0..64 {
                    let (p0, p1) = unsafe { (*(s0 as *const usize).add(i), *(s1 as *const usize).add(i)) };
                    if p0 == 0 && p1 == 0 {
                        continue;
                    }
                    if (p0 == 0) != (p1 == 0) {
                        return Err(format!("botstates[{i}]: {la} {} | {lb} {}", x0.data_ptr(p0).show(), x1.data_ptr(p1).show()));
                    }
                    if let Some(d) = walk::compare::<G::BotState>(&format!("botstates[{i}]->"), p0, &mut x0, p1, &mut x1, &la, &lb) {
                        return Err(d.join("\n"));
                    }
                }
            }
            Ok(())
        })();
        self.caches[0] = c0;
        self.caches[1] = c1;
        res.map_err(|d| self.fail(&format!("state after engine action: {desc}"), d))
    }

    /// The QVM against the C: the shared part of the entities and the
    /// player states only (its private structs have 4-byte pointers).
    fn qvm_state(&self) -> Result<(), String> {
        Self::shared_diff(&self.hosts[0], &self.hosts[2])
    }

    /// What the engine reads of a module in place (GAME_LOCATE_GAME_DATA):
    /// each entity's sharedEntity_t and each client's playerState_t, the
    /// module's output to snapshots, traces and the botlib.
    fn shared_diff(h0: &Host, hq: &Host) -> Result<(), String> {
        let (l0, lq) = (h0.label(), hq.label());
        if h0.gentity_size == 0 || hq.gentity_size == 0 {
            return Ok(());
        }
        if h0.num_entities != hq.num_entities {
            return Err(format!("num_entities: {l0} {} | {lq} {}", h0.num_entities, hq.num_entities));
        }
        let sz = std::mem::size_of::<G::Shared>();
        for i in 0..h0.num_entities as i32 {
            let a = unsafe { std::slice::from_raw_parts(h0.gentity(i) as *const u8, sz) };
            let b = unsafe { std::slice::from_raw_parts(hq.gentity(i) as *const u8, sz) };
            if a != b {
                let d = walk::diff_lines::<G::Shared>(
                    &format!("g_entities[{i}]."),
                    &walk::values_of::<G::Shared>(a),
                    &walk::values_of::<G::Shared>(b),
                    &l0,
                    &lq,
                    20,
                );
                return Err(d.join("\n"));
            }
        }
        let psz = std::mem::size_of::<G::Ps>();
        for i in 0..h0.maxclients() as i32 {
            let a = unsafe { std::slice::from_raw_parts(h0.game_client(i) as *const u8, psz) };
            let b = unsafe { std::slice::from_raw_parts(hq.game_client(i) as *const u8, psz) };
            if a != b {
                let d = walk::diff_lines::<G::Ps>(
                    &format!("clients[{i}].ps."),
                    &walk::values_of::<G::Ps>(a),
                    &walk::values_of::<G::Ps>(b),
                    &l0,
                    &lq,
                    20,
                );
                return Err(d.join("\n"));
            }
        }
        Ok(())
    }

    /// Whether Cmd_FollowCycle_f would loop forever for client i (id's bug,
    /// in 1.32 and in the port alike, fixed in ioquake3): a spectator
    /// following "follow1" / "follow2" (sess.spectatorClient -1 / -2) with
    /// nobody to follow never comes back round to the start. The script
    /// then neither presses attack (SpectatorThink cycles) nor sends
    /// follownext / followprev for that client.
    fn follow_would_hang(&self, i: usize) -> bool {
        let h = &self.hosts[0];
        if h.game_client_size == 0 {
            return false;
        }
        let at = |k: usize| G::follow_state(h.game_clients as usize + k * h.game_client_size as usize);
        let (spec, _, _) = at(i);
        if spec >= 0 && (spec as usize) < h.maxclients() {
            return false;
        }
        self.nobody_to_follow()
    }

    /// Whether no client can be followed (Cmd_FollowCycle_f's test)
    fn nobody_to_follow(&self) -> bool {
        let h = &self.hosts[0];
        if h.game_client_size == 0 {
            return false;
        }
        let at = |k: usize| G::follow_state(h.game_clients as usize + k * h.game_client_size as usize);
        // CON_CONNECTED 2, TEAM_SPECTATOR 3
        !(0..h.maxclients()).any(|k| {
            let (_, conn, team) = at(k);
            conn == 2 && team != 3
        })
    }

    fn count_ev(n: &mut Notable, ev: u32) {
        match ev {
            x if x == base::EV_PAIN as u32 => n.pains += 1,
            x if x == base::EV_MISSILE_HIT as u32 => n.missile_hits += 1,
            x if x == base::EV_ITEM_RESPAWN as u32 => n.item_respawns += 1,
            x if x == base::EV_ITEM_PICKUP as u32 => n.item_pickups += 1,
            x if x == base::EV_JUMP_PAD as u32 => n.jump_pads += 1,
            _ => {}
        }
    }

    fn ps(&self, i: usize) -> &base::playerState_s {
        unsafe { &*self.hosts[0].game_client(i as i32) }
    }

    /// Counts the player events and mover starts of the last frame.
    fn scan(&mut self) {
        let h = &self.hosts[0];
        if h.gentity_size == 0 {
            return;
        }
        for i in 0..h.maxclients() {
            if h.clients[i].state != CState::Active {
                continue;
            }
            let ps = unsafe { &*h.game_client(i as i32) };
            let bot = h.clients[i].bot;
            if bot {
                if let Some(o) = self.bot_origin[i] {
                    let d: f32 = (0..3).map(|k| (ps.origin[k] - o[k]).powi(2)).sum::<f32>().sqrt();
                    // (not the teleports and respawns)
                    if d < 200.0 {
                        self.notable.bot_distance += d as u64;
                    }
                }
                self.bot_origin[i] = Some(ps.origin);
                self.notable.bot_best_score = self.notable.bot_best_score.max(ps.persistant[0]);
            } else {
                self.bot_origin[i] = None;
            }
            let seq = ps.eventSequence;
            let last = self.last_seq[i];
            if seq != last {
                let from = if seq - last > 2 || seq < last { seq - 2 } else { last };
                for s in from..seq {
                    let ev = (ps.events[(s & 1) as usize] & !0x300) as u32;
                    match ev {
                        x if x == base::EV_ITEM_PICKUP as u32 => self.notable.item_pickups += 1,
                        x if x == base::EV_FIRE_WEAPON as u32 => {
                            self.notable.shots += 1;
                            if bot {
                                self.notable.bot_shots += 1;
                            }
                        }
                        x if x == base::EV_JUMP_PAD as u32 => self.notable.jump_pads += 1,
                        x if x == base::EV_PAIN as u32 => self.notable.pains += 1,
                        x if (base::EV_TAUNT as u32..=base::EV_TAUNT_PATROL as u32).contains(&x) => self.notable.taunts += 1,
                        x if (base::EV_USE_ITEM1 as u32..base::EV_USE_ITEM1 as u32 + 15).contains(&x) => self.notable.use_items += 1,
                        _ => {}
                    }
                }
                self.last_seq[i] = seq;
            }
            // G_AddEvent on a client: ps.externalEvent (pain, ...)
            if ps.externalEventTime != self.last_ext[i] {
                self.last_ext[i] = ps.externalEventTime;
                let ev = (ps.externalEvent & !0x300) as u32;
                Self::count_ev(&mut self.notable, ev);
            }
        }
        for i in 0..h.num_entities {
            let e = unsafe { &*h.gentity(i) };
            // a bot's kill: an obituary (G_TempEntity links it before the
            // attacker is set) with a bot as the attacker
            if e.s.eType == base::ET_EVENTS as i32 + base::EV_OBITUARY as i32 && (i as usize) < self.last_obit.len() {
                let k = (e.s.otherEntityNum, e.s.otherEntityNum2);
                if self.last_obit[i as usize] != k {
                    self.last_obit[i as usize] = k;
                    let (target, attacker) = k;
                    if (0..64).contains(&attacker) && attacker != target && h.clients[attacker as usize].bot {
                        self.notable.bot_kills += 1;
                    }
                }
            } else if (i as usize) < self.last_obit.len() {
                self.last_obit[i as usize] = (-1, -1);
            }
            // G_AddEvent on other entities: s.event (missiles hitting ...)
            if (i as usize) < self.last_ev.len() && e.s.event != self.last_ev[i as usize] {
                self.last_ev[i as usize] = e.s.event;
                if e.s.event != 0 && e.s.eType != base::ET_PLAYER as i32 {
                    Self::count_ev(&mut self.notable, (e.s.event & !0x300) as u32);
                }
            }
            if e.s.eType == base::ET_MOVER as i32 {
                let tr = e.s.pos.trType as i32;
                let old = self.mover_tr.insert(i, tr);
                if old == Some(0) && tr != 0 {
                    self.notable.mover_starts += 1;
                }
            }
        }
    }
}

/// Events with what a QVM cannot match made comparable: pointers and the
/// sizes G_LOCATE_GAME_DATA passes.
fn lenient(e: &[Ev]) -> Vec<Ev> {
    e.iter()
        // the QVM's libc and libm through the engine (TRAP_MEMSET ...): the
        // native modules call their own
        .filter(|e| !matches!(e, Ev::Sys(r) if (100..=113).contains(&r.num)))
        .map(|e| match e {
            Ev::Sys(r) => {
                let mut r = r.clone();
                for a in r.args.iter_mut().chain(r.out.iter_mut()) {
                    if let A::Ptr(_) = a {
                        *a = A::Ptr(String::new());
                    }
                }
                if r.num == 15 {
                    r.args[2] = A::I(0);
                    r.args[4] = A::I(0);
                }
                Ev::Sys(r)
            }
            x => x.clone(),
        })
        .collect()
}

// ------------------------------------------------------------- script

const BASE_MAPS: &[(&str, &[i32])] = &[
    ("q3dm17", &[0, 1, 3]),
    ("q3dm1", &[0, 1, 3]),
    ("q3dm6", &[0, 1, 3]),
    ("q3dm7", &[0, 3]),
    ("q3tourney2", &[0, 1]),
    ("q3ctf1", &[0, 3, 4]),
    ("q3ctf2", &[3, 4]),
    ("q3dm13", &[0, 3]),
];

const MP_MAPS: &[(&str, &[i32])] = &[
    ("mpteam1", &[0, 3, 4, 5, 6, 7]),
    ("mpteam3", &[3, 4, 5, 6, 7]),
    ("mpteam6", &[0, 3, 4, 5, 6, 7]),
    ("mpq3ctf1", &[3, 4, 5]),
    ("mpq3ctf2", &[4, 5]),
    ("mpterra1", &[0, 3, 4, 5, 6, 7]),
    ("mptourney1", &[0, 1]),
];

/// Maps with AAS files (pak0's maps/*.aas), for the bot cases.
const BASE_BOT_MAPS: &[(&str, &[i32])] = &[
    ("q3dm1", &[0, 1, 3]),
    ("q3dm6", &[0, 3]),
    ("q3dm7", &[0, 3]),
    ("q3dm17", &[0, 1, 3]),
    ("q3tourney2", &[0, 1]),
    ("q3ctf1", &[3, 4]),
    ("q3ctf4", &[4]),
    ("q3dm13", &[0, 3]),
];

const MP_BOT_MAPS: &[(&str, &[i32])] = &[
    ("mpteam1", &[0, 3, 4, 5, 6, 7]),
    ("mpteam3", &[4, 5, 6, 7]),
    ("mpq3ctf1", &[4, 5]),
    ("mptourney1", &[0, 1]),
    ("mpterra1", &[3, 5, 6, 7]),
];

const BASE_BOT_NAMES: &[&str] = &["sarge", "doom", "ranger", "visor", "major", "keel", "klesk", "anarki", "xaero", "hunter", "mynx", "orbb", "bitterman", "nosuchbot"];
const MP_BOT_NAMES: &[&str] = &["james", "janet", "sarge", "doom", "major", "visor", "ranger", "nosuchbot"];

const NAMES: &[&str] = &[
    "Player", "^1Red^7Baron", "^3Sarge", "Doom", "^5Xaero^2!", "a", "Long Name With Spaces And More", "^^77",
    "Visor", "Klesk", "^0Dark", "Major", "Anarki", "Hunter", "Ranger", "Bitterman",
];
const MODELS: &[&str] = &[
    "sarge", "visor/gorre", "doom/red", "keel/blue", "ranger", "xaero/default", "mynx", "orbb", "nosuchmodel",
    "james", "janet/blue",
];

fn userinfo(r: &mut Rng, mp: bool, gametype: i32, password: &str) -> String {
    let name = r.pick(NAMES).to_string();
    let model = r.pick(MODELS).to_string();
    let mut s = format!("\\name\\{name}\\model\\{model}\\headmodel\\{model}");
    if mp {
        s.push_str(&format!("\\team_model\\{}\\team_headmodel\\*{}", r.pick(&["james", "janet"]), r.pick(&["james", "janet"])));
    }
    s.push_str(&format!("\\handicap\\{}", r.pick(&["100", "100", "50", "0", "150", "abc"])));
    if gametype >= 3 && r.chance(0.6) {
        s.push_str(&format!("\\team\\{}", r.pick(&["red", "blue", "r", "b", "s", "spectator", "free", ""])));
    }
    s.push_str(&format!(
        "\\color1\\{}\\color2\\{}\\sex\\{}\\snaps\\20\\rate\\25000\\cl_anonymous\\0\\teamtask\\{}\\teamoverlay\\{}\\cg_predictItems\\{}",
        r.range(0, 9),
        r.range(0, 9),
        r.pick(&["male", "female", "neuter"]),
        r.range(0, 6),
        r.range(0, 1),
        r.range(0, 1)
    ));
    // mostly the server's password (g_password), now and then a wrong one
    if r.chance(0.08) {
        s.push_str("\\password\\wrong");
    } else if !password.is_empty() && r.chance(0.95) {
        s.push_str(&format!("\\password\\{password}"));
    }
    s
}

fn client_command(r: &mut Rng, mp: bool, nclients: usize) -> String {
    let n = r.below(nclients.max(1) as u64);
    let words = ["hello", "^1red ^2green", "gg", "\"quoted words\"", "a;b", "", "x y z"];
    let w = r.pick(&words).to_string();
    let c: String = match r.below(42) {
        0..=2 => format!("say {w}"),
        3 => format!("say_team {w}"),
        4 => format!("tell {n} {w}"),
        5..=7 => format!("team {}", r.pick(&["red", "blue", "spectator", "free", "r", "b", "s", "f", "junk", "follow1"])),
        8 => format!("follow {}", r.pick(&[&n.to_string()[..], "0", "99", "Sarge", "-1"])),
        9 => "follownext".into(),
        10 => "followprev".into(),
        11..=12 => "kill".into(),
        13 => "where".into(),
        14..=16 => format!(
            "callvote {}",
            r.pick(&[
                "map_restart", "nextmap", "map q3dm1", "g_gametype 3", "g_gametype 1", "kick Player", "clientkick 1",
                "g_doWarmup 1", "timelimit 1", "fraglimit 3", "fraglimit", "junk", "map_restart;quit"
            ])
        ),
        17..=19 => format!("vote {}", r.pick(&["yes", "no", "y", "n", "1", "maybe"])),
        20 => format!("callteamvote {}", r.pick(&["leader 0", "leader Player", "junk"])),
        21 => format!("teamvote {}", r.pick(&["yes", "no"])),
        22..=23 => "give all".into(),
        24 => format!("give {}", r.pick(&["health", "weapons", "ammo", "armor", "quad damage", "Railgun", "excellent", "impressive", "gauntletaward", "nonsense"])),
        25 => "god".into(),
        26 => "noclip".into(),
        27 => "notarget".into(),
        28 => format!("setviewpos {} {} {} {}", r.range(-1000, 1000), r.range(-1000, 1000), r.range(0, 500), r.range(0, 359)),
        29 => "levelshot".into(),
        30 => format!("teamtask {}", r.range(0, 7)),
        // not order 7: Cmd_GameCommand_f's bound check is off by one and
        // gc_orders[7] reads past the array (undefined: the C finds a NULL
        // there and errors, the Rust module's copy of g_cmds.c finds the
        // next object of its own data)
        31 => format!("gc {n} {}", r.pick(&[-1, 0, 1, 2, 3, 4, 5, 6, 8, 99])),
        32 => "stats".into(),
        33 => "score".into(),
        34 => format!("{} {w}", r.pick(&["vsay", "vsay_team", "vosay", "vosay_team"])),
        35 => format!("vtell {n} {w}"),
        36 => "vtaunt".into(),
        37 => format!("{} {}", r.pick(&["follow", "team", "tell", "callvote", "give"]), ""),
        38 => "teamtask".into(),
        39 => if mp { "vosay_team".into() } else { "addbot sarge".into() },
        _ => format!("{} {w}", r.pick(&["junk", "quit", "map", "rcon", "userinfo_x", "\x01\x7f", "say_team"])),
    };
    c
}

fn console_command(r: &mut Rng, nclients: usize) -> String {
    let n = r.below(nclients.max(1) as u64);
    match r.below(14) {
        0 => "entitylist".into(),
        1 => format!("forceteam {n} {}", r.pick(&["red", "blue", "spectator", "free"])),
        // (a wide ban like 10.0.*.* would keep every client of the case out)
        2 => format!("addip {}", r.pick(&["10.0.0.3", "10.0.0.250", "10.1.*.*", "192.168.1", "junk"])),
        3 => format!("removeip {}", r.pick(&["10.0.0.3", "10.1.*.*", "1.2.3.4"])),
        4 => "listip".into(),
        5 => "game_memory".into(),
        6 => format!("say {}", r.pick(&["hello", "^3server here"])),
        7 => "botlist".into(),
        8 => format!("abort_podium"),
        9 => "nosuchcommand x y".into(),
        10 => format!("forceteam {} {}", r.pick(&["Player", "99", "-1"]), r.pick(&["red", "junk"])),
        11 => "addbot sarge 3".into(),
        12 => "g_speed".into(),
        _ => format!("{}", r.pick(&["fraglimit 5", "timelimit 2", "g_gravity 400", "g_knockback 2000"])),
    }
}

fn angle2short(x: f32) -> i32 {
    ((x * 65536.0 / 360.0) as i32) & 65535
}

fn run_case<G: Game>(mp: bool, case: u64, base_seed: u64, frames: u32, want_qvm: bool, with_bots: bool, path: Option<&paths::PathCase>) -> Result<String, String> {
    // (the bot cases' seeds are apart from the others', the path cases'
    // from both)
    let seed = base_seed.wrapping_mul(0x100000001b3).wrapping_add(
        case * 2 + mp as u64 + if path.is_some() { 0x2000_0000 } else if with_bots { 0x1000_0000 } else { 0 },
    );
    let mut rng = Rng::new(seed);
    unsafe { fs_for(mp) };
    let maps = match (mp, with_bots) {
        (false, false) => BASE_MAPS,
        (true, false) => MP_MAPS,
        (false, true) => BASE_BOT_MAPS,
        (true, true) => MP_BOT_MAPS,
    };
    let (map, gts) = match std::env::var("LOCKSTEP_MAP") {
        _ if path.is_some() => (path.unwrap().map.to_string(), vec![path.unwrap().gametype]),
        Ok(m) => (m, if mp { vec![0, 3, 4, 5, 6, 7] } else { vec![0, 1, 3, 4] }),
        Err(_) => {
            let (m, g) = *rng.pick(maps);
            (m.to_string(), g.to_vec())
        }
    };
    let gametype = *rng.pick(&gts);
    if !unsafe { load_map(&map) } {
        return Ok(format!("map {map} not found: skipped"));
    }
    let ms = unsafe { modules(mp) };
    if want_qvm {
        // again for each case: its code is in the hunk, which load_map
        // cleared
        ms.q = unsafe { qvm::Qvm::load("QVM") };
        if ms.q.is_none() {
            eprintln!("no vm/qagame.qvm in the paks: QVM not run");
        }
    }
    let mut parts: Vec<*mut dyn Participant> = vec![&mut ms.c as *mut native::Native as *mut dyn Participant, &mut ms.r as *mut native::Native as *mut dyn Participant];
    if want_qvm {
        if let Some(q) = ms.q.as_mut() {
            parts.push(q as *mut qvm::Qvm as *mut dyn Participant);
        }
    }
    let mut hosts: Vec<Box<Host>> = parts.into_iter().map(|p| Host::new(Box::new(Borrowed(p)), mp)).collect();
    for h in hosts.iter_mut() {
        // SV_Init: SV_BotInitBotLib, a botlib of each host's own
        unsafe {
            let tag = h.label();
            h.init_botlib(&tag);
            h.map_checksum = MAP_CHECKSUM;
        }
    }
    let nhosts = hosts.len();
    let mut c: Case<G> = Case {
        seed,
        hosts,
        qvm_live: nhosts > 2,
        qvm_report: None,
        mp,
        frame: 0,
        ops: 0,
        syscalls_compared: 0,
        calls_compared: 0,
        notable: Notable::default(),
        caches: vec![HashMap::new(), HashMap::new()],
        bots: (0..64).map(|_| None).collect(),
        last_seq: vec![0; 64],
        mover_tr: HashMap::new(),
        last_ext: vec![0; 64],
        last_ev: vec![0; 1024],
        bot_origin: vec![None; 64],
        last_obit: vec![(-1, -1); 1024],
        state_mode: state_mode(),
        verbose: std::env::var("LOCKSTEP_VERBOSE").is_ok(),
        cheats: false,
        stopped_at: Vec::new(),
        _g: std::marker::PhantomData,
    };
    let mut r = rng;
    unsafe { q3ref_game::q3rg_set_handler(handler) };

    // the server's cvars, then the case's (+set on the command line)
    let maxclients = match path {
        Some(p) => (p.bots.len() + p.players.len() + 1).max(8) as i64,
        None if with_bots => r.range(8, 12),
        None => r.range(6, 12),
    };
    let cheats = r.chance(0.5);
    c.cheats = cheats;
    let mut sets: Vec<(String, String)> = vec![
        ("g_gametype".into(), gametype.to_string()),
        ("sv_maxclients".into(), maxclients.to_string()),
        ("g_log".into(), "".into()),
        ("fraglimit".into(), r.pick(&["0", "3", "5", "10", "20"]).to_string()),
        ("timelimit".into(), r.pick(&["0", "0", "1", "2"]).to_string()),
        ("capturelimit".into(), r.pick(&["1", "2", "3", "8"]).to_string()),
        ("g_friendlyFire".into(), r.range(0, 1).to_string()),
        ("g_doWarmup".into(), r.pick(&["0", "0", "1"]).to_string()),
        ("g_warmup".into(), r.pick(&["3", "5", "10"]).to_string()),
        ("g_teamForceBalance".into(), r.range(0, 1).to_string()),
        ("g_teamAutoJoin".into(), r.range(0, 1).to_string()),
        ("g_allowVote".into(), r.pick(&["1", "1", "0"]).to_string()),
        ("g_forcerespawn".into(), r.pick(&["0", "2", "5", "20"]).to_string()),
        ("g_inactivity".into(), r.pick(&["0", "0", "5"]).to_string()),
        ("g_weaponrespawn".into(), r.pick(&["5", "1", "30"]).to_string()),
        ("dmflags".into(), r.pick(&["0", "0", "8", "16", "24"]).to_string()),
        ("g_synchronousClients".into(), r.pick(&["0", "0", "0", "0", "1"]).to_string()),
        ("pmove_fixed".into(), r.pick(&["0", "0", "0", "1"]).to_string()),
        ("pmove_msec".into(), r.pick(&["8", "8", "11"]).to_string()),
        ("g_smoothClients".into(), r.range(0, 1).to_string()),
        ("g_motd".into(), "lockstep ^1test".into()),
        ("g_password".into(), r.pick(&["", "", "", "secret"]).to_string()),
        ("g_needpass".into(), "0".into()),
        ("g_quadfactor".into(), r.pick(&["3", "4"]).to_string()),
        ("g_podiumDist".into(), "80".into()),
        ("bot_enable".into(), if with_bots { "1" } else { "0" }.into()),
        ("g_debugMove".into(), "0".into()),
    ];
    if r.chance(0.2) {
        sets.push(("g_gravity".into(), r.pick(&["400", "1200"]).to_string()));
    }
    if r.chance(0.2) {
        sets.push(("g_speed".into(), r.pick(&["200", "400"]).to_string()));
    }
    if r.chance(0.2) {
        sets.push(("g_knockback".into(), r.pick(&["100", "3000"]).to_string()));
    }
    if mp {
        sets.push(("g_obeliskHealth".into(), r.pick(&["2500", "200"]).to_string()));
        sets.push(("g_cubeTimeout".into(), "30".into()));
        sets.push(("g_proxMineTimeout".into(), "20000".into()));
    }
    if let Some(p) = path {
        // a match that goes on (no limits, no warmup), the players join the
        // teams they ask for, then the case's own cvars
        let fixed: &[(&str, &str)] = &[
            ("fraglimit", "0"),
            ("timelimit", "0"),
            ("g_doWarmup", "0"),
            ("g_teamAutoJoin", "0"),
            ("g_teamForceBalance", "0"),
            ("g_synchronousClients", "0"),
            ("g_inactivity", "0"),
        ];
        for (k, v) in fixed.iter().chain(p.cvars.iter()) {
            match sets.iter_mut().find(|(n, _)| n == k) {
                Some(e) => e.1 = v.to_string(),
                None => sets.push((k.to_string(), v.to_string())),
            }
        }
    }
    // half the bot cases are a calm match: bots only, no console commands
    // (map_restart, kicks) after the first frames and no g_password (a
    // map_restart drops every bot then: see the doc comment), so they get
    // to fight; the path cases are calm, with their own players
    let calm = with_bots && (path.is_some() || r.chance(0.5));
    if calm {
        for (k, v) in sets.iter_mut() {
            if k == "g_password" {
                v.clear();
            }
        }
    }
    let password = sets.iter().find(|(k, _)| k == "g_password").map(|(_, v)| v.clone()).unwrap_or_default();
    let start_time = r.range(0, 50000) as i32;
    let seed32 = r.next() as i32;
    let header = format!(
        "{}{} case {case}{} (seed {seed:#x}): map {map}, g_gametype {gametype}, sv_maxclients {maxclients}, cheats {cheats}, {}",
        if mp { "missionpack" } else { "baseq3" },
        if with_bots { " bot" } else { "" },
        path.map_or(String::new(), |p| format!(" \"{}\"", p.name)),
        sets.iter().skip(3).map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" ")
    );
    eprintln!("{header}");
    let mapb = map.as_bytes().to_vec();
    let sets2 = sets.clone();
    c.each("server start", &mut |h: &mut Host| unsafe {
        engine_cvars(h, mp);
        for (k, v) in &sets2 {
            // Com_StartupVariable: Cvar_Set, then flagged user-created
            h.cvar_set2(k.as_bytes(), Some(v.as_bytes()), true);
            let i = h.find_var(k.as_bytes()).unwrap();
            h.cvars[i].flags |= CVAR_USER_CREATED;
        }
        h.cvar_set("sv_cheats", if cheats { "1" } else { "0" });
        h.svs_time = start_time;
        h.random_seed = seed32;
        h.spawn_server(&mapb);
    })?;

    if calm {
        eprintln!("  (a calm match: bots only)");
    }
    let target_clients = if let Some(p) = path {
        p.players.len()
    } else if calm {
        0
    } else if with_bots {
        r.range(0, 3) as usize
    } else {
        r.range(1, 8.min(maxclients) as i64) as usize
    };
    let mut conn_wanted: usize = target_clients;
    let mut next_ip = 1;
    // the path case's players connected so far
    let mut next_player = 0;
    // the bots: added through the game's "addbot" in the first frames
    let team_game = gametype >= 3;
    let names = if mp { MP_BOT_NAMES } else { BASE_BOT_NAMES };
    let mut bots_wanted: Vec<String> = Vec::new();
    if let Some(p) = path {
        bots_wanted.extend(p.bots.iter().map(|b| format!("addbot {b}")));
    } else if with_bots {
        let n = r.range(2, 6);
        for k in 0..n {
            let name = *r.pick(names);
            let skill = r.range(1, 5);
            let mut cmd = format!("addbot {name} {skill}");
            if team_game {
                cmd.push_str(if k % 2 == 0 { " red" } else { " blue" });
            }
            if r.chance(0.2) {
                cmd.push_str(&format!(" {}", r.pick(&[0, 500, 2000])));
            }
            bots_wanted.push(cmd);
        }
    }
    while c.frame < frames {
        if c.hosts[0].ended.is_some() {
            // a Com_Error both modules made (id's own bugs among them: see
            // the doc comment): the server goes down and the map is started
            // again, the clients reconnect
            if c.stopped_at.len() > 5 {
                break;
            }
            c.each("server restart after the error", &mut |h: &mut Host| unsafe { h.restart_after_drop() })?;
            if c.hosts[0].ended.is_some() {
                break;
            }
            conn_wanted = (0..64).filter(|&i| c.bots[i].is_some()).count();
            for b in c.bots.iter_mut() {
                *b = None;
            }
            if with_bots {
                // the bots went with the server: an admin adds some again
                for k in 0..r.range(2, 3) {
                    let team = if team_game { [" red", " blue"][k as usize % 2] } else { "" };
                    bots_wanted.push(format!("addbot {} {}{team}", r.pick(names), r.range(1, 5)));
                }
            }
        }
        c.frame += 1;
        let maxc = c.hosts[0].maxclients();
        // connections
        if !bots_wanted.is_empty() && (c.frame > 2 || r.chance(0.5)) {
            let cmd = bots_wanted.remove(0);
            let cb = cmd.clone().into_bytes();
            c.each(&format!("console command \"{cmd}\""), &mut |h: &mut Host| unsafe { h.console_command(&cb) })?;
        }
        if with_bots && !calm {
            let bots: Vec<usize> = (0..maxc).filter(|&i| c.hosts[0].clients[i].bot && c.hosts[0].clients[i].state == CState::Active).collect();
            // (fewer than 2 bots, and none coming: an admin adds one soon)
            let few = bots.len() < 2 && bots_wanted.is_empty() && r.chance(0.01);
            let cmd = if few || r.chance(0.0015) {
                Some(format!("addbot {} {}{}", r.pick(names), r.range(1, 5), if team_game { *r.pick(&[" red", " blue", ""]) } else { "" }))
            } else if bots.len() > 1 && r.chance(0.0008) {
                Some(format!("clientkick {}", r.pick(&bots)))
            } else if !bots.is_empty() && r.chance(0.0002) {
                // and then some again
                for k in 0..r.range(2, 3) {
                    let team = if team_game { [" red", " blue"][k as usize % 2] } else { "" };
                    bots_wanted.push(format!("addbot {} {}{team}", r.pick(names), r.range(1, 5)));
                }
                Some("kick allbots".to_string())
            } else {
                None
            };
            if let Some(cmd) = cmd {
                let cb = cmd.clone().into_bytes();
                c.each(&format!("console command \"{cmd}\""), &mut |h: &mut Host| unsafe { h.console_command(&cb) })?;
            }
        }
        if conn_wanted > 0 && (c.frame < 3 || r.chance(0.05)) {
            conn_wanted -= 1;
            // SV_DirectConnect: the first free slot (none: "Server is full")
            let free = (0..maxc).find(|&i| c.hosts[0].clients[i].state == CState::Free);
            if let Some(slot) = free {
                let ui = match path {
                    Some(p) => {
                        next_player += 1;
                        paths::path_userinfo(&mut r, mp, next_player - 1, p.players[(next_player - 1) % p.players.len().max(1)])
                    }
                    None => userinfo(&mut r, mp, gametype, &password),
                };
                let ip = format!("10.0.0.{next_ip}:27960");
                next_ip += 1;
                let uib = ui.into_bytes();
                let ipb = ip.into_bytes();
                let mut denied = None;
                c.each(&format!("connect client {slot}"), &mut |h: &mut Host| unsafe {
                    let d = h.connect(slot, &uib, &ipb);
                    if h.label() == "C" {
                        denied = d;
                    }
                })?;
                if denied.is_some() {
                    c.notable.denied_connects += 1;
                    for h in c.hosts.iter_mut() {
                        h.clients[slot].state = CState::Free;
                    }
                } else {
                    c.bots[slot] = Some(Bot {
                        view: [0.0, r.range(0, 359) as f32, 0.0],
                        mode: 0,
                        mode_until: 0,
                        last_st: c.hosts[0].svs_time,
                        move_f: 127,
                        move_r: 0,
                        target: -1,
                    });
                    c.last_seq[slot] = 0;
                }
            }
        }
        // random events
        let active: Vec<usize> = (0..maxc).filter(|&i| c.hosts[0].clients[i].state == CState::Active && c.bots[i].is_some()).collect();
        // spectators (team games start there without g_teamAutoJoin, the
        // tournament queue) mostly join in after a while
        for &i in &active {
            if c.hosts[0].game_client_size != 0 && r.chance(0.01) {
                let h = &c.hosts[0];
                let (_, _, team) = G::follow_state(h.game_clients as usize + i * h.game_client_size as usize);
                if team == 3 {
                    let cmd = format!("team {}", r.pick(&["red", "blue", "free", "auto", "r", "b"]));
                    let cb = cmd.clone().into_bytes();
                    c.each(&format!("client {i} command \"{cmd}\""), &mut |h: &mut Host| unsafe { h.client_command(i, &cb) })?;
                }
            }
        }
        if let Some(p) = path.filter(|p| p.talk != 0) {
            if !active.is_empty() && r.chance(0.03) {
                let i = *r.pick(&active);
                let o = c.ps(i).origin;
                let (client, cmd) = paths::path_talk(&mut r, &c.hosts[0], maxc, i, p.talk, mp, o);
                let cb = cmd.clone().into_bytes();
                if client {
                    c.each(&format!("client {i} command \"{cmd}\""), &mut |h: &mut Host| unsafe { h.client_command(i, &cb) })?;
                } else {
                    c.each(&format!("console command \"{cmd}\""), &mut |h: &mut Host| unsafe { h.console_command(&cb) })?;
                }
            }
        } else if path.is_some() {
            // (players who only play)
        } else if !active.is_empty() && r.chance(0.03) {
            let i = *r.pick(&active);
            let mut cmd = client_command(&mut r, mp, maxc);
            // "team follow1": SetTeam's ClientBegin spawns the spectator and
            // runs ClientThink with its last usercmd, whose attack button
            // cycles
            let follow1_hangs = cmd == "team follow1" && c.hosts[0].clients[i].last_usercmd.buttons & 1 != 0 && c.nobody_to_follow();
            if ((cmd == "follownext" || cmd == "followprev") && c.follow_would_hang(i)) || follow1_hangs {
                c.notable.follow_hangs_avoided += 1;
                cmd = "score".into();
            }
            let cb = cmd.clone().into_bytes();
            c.each(&format!("client {i} command \"{cmd}\""), &mut |h: &mut Host| unsafe { h.client_command(i, &cb) })?;
            if cmd.starts_with("callvote") || cmd.starts_with("callteamvote") {
                // the others vote
                for &j in &active {
                    if j != i && r.chance(0.8) {
                        let v = if r.chance(0.75) { "vote yes" } else { "vote no" };
                        let vb = if cmd.starts_with("callteamvote") { format!("team{v}") } else { v.to_string() };
                        let b = vb.clone().into_bytes();
                        c.each(&format!("client {j} command \"{vb}\""), &mut |h: &mut Host| unsafe { h.client_command(j, &b) })?;
                    }
                }
            }
        }
        if !calm && r.chance(0.006) {
            let cmd = console_command(&mut r, maxc);
            let cb = cmd.clone().into_bytes();
            c.each(&format!("console command \"{cmd}\""), &mut |h: &mut Host| unsafe { h.console_command(&cb) })?;
        }
        if path.is_none() && !active.is_empty() && r.chance(0.004) {
            let i = *r.pick(&active);
            let ui = userinfo(&mut r, mp, gametype, &password);
            let cmd = format!("userinfo \"{ui}\"");
            let cb = cmd.clone().into_bytes();
            c.each(&format!("client {i} userinfo change"), &mut |h: &mut Host| unsafe { h.client_command(i, &cb) })?;
        }
        if path.is_none() && !active.is_empty() && r.chance(0.002) {
            let i = *r.pick(&active);
            c.each(&format!("client {i} disconnects"), &mut |h: &mut Host| unsafe { h.client_command(i, b"disconnect") })?;
            c.bots[i] = None;
            conn_wanted += 1;
        }
        if !calm && r.chance(0.0015) {
            let cmd = if r.chance(0.5) { "map_restart 0" } else { "map_restart" };
            c.each(&format!("console command \"{cmd}\""), &mut |h: &mut Host| unsafe { h.console_command(cmd.as_bytes()) })?;
        }
        // usercmds
        let svs = c.hosts[0].svs_time;
        for i in 0..maxc {
            let st = c.hosts[0].clients[i].state;
            if st < CState::Connected || c.bots[i].is_none() {
                continue;
            }
            let ncmds = match r.below(10) {
                0 => 0,
                1..=5 => 1,
                6..=8 => 2,
                _ => 3,
            };
            if ncmds == 0 {
                continue;
            }
            let mut cmds = make_cmds::<G>(&mut c, &mut r, i, ncmds, svs);
            if c.follow_would_hang(i) && cmds.iter().any(|u| u.buttons & 1 != 0) {
                c.notable.follow_hangs_avoided += 1;
                for u in cmds.iter_mut() {
                    u.buttons &= !1;
                }
            }
            c.each(&format!("client {i} usercmds {:?}", cmds.iter().map(|u| u.serverTime).collect::<Vec<_>>()), &mut |h: &mut Host| unsafe {
                h.user_move(i, &cmds)
            })?;
        }
        // the frame
        let msec = match r.below(40) {
            0 => 100,
            1 => 25,
            2 => 75,
            _ => 50,
        };
        c.each(&format!("frame {} ({msec} msec)", c.frame), &mut |h: &mut Host| unsafe { h.frame(msec) })?;
        if c.state_mode == StateMode::Frame {
            c.state("frame")?;
        }
        c.scan();
        // clients the server dropped
        for i in 0..maxc {
            if c.bots[i].is_some() && c.hosts[0].clients[i].state < CState::Connected {
                c.bots[i] = None;
                conn_wanted += 1;
            }
        }
    }
    if c.hosts[0].ended.is_none() {
        c.each("shutdown", &mut |h: &mut Host| unsafe { h.shutdown() })?;
    }
    let counts = c.hosts[0].counts.clone();
    let mut s = format!(
        "  ok: {} frames, {} engine actions, {} module calls and {} syscalls compared ({} traces, {} server commands, {} console commands, {} drops, {} map restarts, {} botlib calls, {} bot chats){}\n  events: {:?}",
        c.frame,
        c.ops,
        c.calls_compared,
        c.syscalls_compared,
        counts.traces,
        counts.server_cmds,
        counts.console_cmds,
        counts.drops,
        counts.restarts,
        counts.botlib,
        counts.bot_chats,
        if c.stopped_at.is_empty() {
            String::new()
        } else {
            format!("\n  server errors (the same in both): {}", c.stopped_at.join("; "))
        },
        c.notable
    );
    if nhosts > 2 {
        match &c.qvm_report {
            Some(q) => s.push_str(&format!("\n  QVM: first divergence from the C at {q}")),
            None => s.push_str("\n  QVM: no divergence from the C in this case"),
        }
    }
    Ok(s)
}

/// The engine's own cvars of a dedicated server (Com_Init, SV_Init ...).
unsafe fn engine_cvars(h: &mut Host, mp: bool) {
    let v: &[(&str, &str, i32)] = &[
        // Cvar_Init's sv_cheats is the engine's cvar 0, which a vmCvar_t the
        // game never registered (bot_testsolid with bot_enable 0) reads
        ("sv_cheats", "1", CVAR_ROM | CVAR_SYSTEMINFO),
        ("dedicated", "1", CVAR_LATCH),
        ("version", "Q3 1.32e linux-x86_64 lockstep", CVAR_ROM | CVAR_SERVERINFO),
        ("protocol", "68", CVAR_SERVERINFO | CVAR_ROM),
        ("sv_hostname", "noname", CVAR_SERVERINFO | CVAR_ARCHIVE),
        ("sv_maxclients", "8", CVAR_SERVERINFO | CVAR_LATCH),
        ("sv_privateClients", "0", CVAR_SERVERINFO),
        ("sv_maxRate", "0", CVAR_ARCHIVE | CVAR_SERVERINFO),
        ("sv_minPing", "0", CVAR_ARCHIVE | CVAR_SERVERINFO),
        ("sv_maxPing", "0", CVAR_ARCHIVE | CVAR_SERVERINFO),
        ("sv_floodProtect", "1", CVAR_ARCHIVE | CVAR_SERVERINFO),
        ("g_gametype", "0", CVAR_SERVERINFO | CVAR_LATCH),
        ("mapname", "nomap", CVAR_SERVERINFO | CVAR_ROM),
        ("sv_serverid", "0", CVAR_SYSTEMINFO | CVAR_ROM),
        ("sv_pure", "1", CVAR_SYSTEMINFO),
        ("sv_paks", "", CVAR_SYSTEMINFO | CVAR_ROM),
        ("sv_pakNames", "", CVAR_SYSTEMINFO | CVAR_ROM),
        ("sv_referencedPaks", "", CVAR_SYSTEMINFO | CVAR_ROM),
        ("sv_referencedPakNames", "", CVAR_SYSTEMINFO | CVAR_ROM),
        ("sv_fps", "20", CVAR_TEMP),
        ("sv_timeout", "200", CVAR_TEMP),
        ("sv_zombietime", "2", CVAR_TEMP),
        ("nextmap", "", CVAR_TEMP),
        ("bot_enable", "1", CVAR_LATCH),
        ("timescale", "1", CVAR_CHEAT),
        ("fixedtime", "0", CVAR_CHEAT),
        ("vm_game", "0", CVAR_ARCHIVE),
        ("sv_running", "1", CVAR_ROM),
        ("cl_paused", "0", CVAR_ROM),
        ("sv_paused", "0", CVAR_ROM),
        ("fs_game", if mp { "missionpack" } else { "" }, CVAR_INIT | CVAR_SYSTEMINFO),
    ];
    for (n, d, f) in v {
        h.cvar_get(n.as_bytes(), d.as_bytes(), *f);
    }
}

/// The usercmds of client i for this frame: a simple player that wanders,
/// chases and shoots the nearest other player, jumps, crouches, switches
/// weapons and presses the other buttons now and then.
fn make_cmds<G: Game>(c: &mut Case<G>, r: &mut Rng, i: usize, n: usize, svs: i32) -> Vec<base::usercmd_s> {
    let ps = *c.ps(i);
    let maxc = c.hosts[0].maxclients();
    let mut bot = c.bots[i].take().unwrap();
    if svs >= bot.mode_until {
        bot.mode = r.below(5) as u32;
        bot.mode_until = svs + r.range(1000, 5000) as i32;
        bot.move_f = *r.pick(&[127i8, 127, 127, 64, 0, -127]);
        bot.move_r = *r.pick(&[0i8, 0, 127, -127]);
        // nearest other player in the game
        let mut best = (f32::MAX, -1);
        for j in 0..maxc {
            if j == i || c.hosts[0].clients[j].state != CState::Active {
                continue;
            }
            let o = c.ps(j);
            let d: f32 = (0..3).map(|k| (o.origin[k] - ps.origin[k]).powi(2)).sum();
            if d < best.0 && o.pm_type == 0 {
                best = (d, j as i32);
            }
        }
        bot.target = best.1;
    }
    let mut out = Vec::new();
    let mut st = bot.last_st.max(svs - 150);
    for _ in 0..n {
        st += r.range(5, 40) as i32;
        if r.chance(0.01) {
            st -= 300; // an old command
        }
        let mut u: base::usercmd_s = unsafe { std::mem::zeroed() };
        u.serverTime = st;
        // aim
        if (bot.mode == 0 || bot.mode == 1) && bot.target >= 0 {
            let o = c.ps(bot.target as usize);
            let d = [o.origin[0] - ps.origin[0], o.origin[1] - ps.origin[1], o.origin[2] - ps.origin[2]];
            let yaw = d[1].atan2(d[0]).to_degrees();
            let pitch = -(d[2].atan2((d[0] * d[0] + d[1] * d[1]).sqrt())).to_degrees();
            bot.view = [pitch + r.range(-2, 2) as f32, yaw + r.range(-3, 3) as f32, 0.0];
        } else {
            bot.view[1] += r.range(-25, 25) as f32;
            bot.view[0] = (bot.view[0] + r.range(-5, 5) as f32).clamp(-60.0, 60.0);
        }
        for k in 0..3 {
            u.angles[k] = (angle2short(bot.view[k]) - ps.delta_angles[k]) & 65535;
        }
        u.forwardmove = if bot.mode == 4 { 0 } else { bot.move_f };
        u.rightmove = if r.chance(0.2) { *r.pick(&[-127i8, 127]) } else { bot.move_r };
        u.upmove = if r.chance(0.1) { 127 } else if r.chance(0.05) { -127 } else { 0 };
        let mut b = 0;
        if (bot.mode <= 1 && r.chance(0.7)) || r.chance(0.08) || ps.pm_type == 3 && r.chance(0.3) {
            b |= 1; // BUTTON_ATTACK
        }
        if r.chance(0.02) {
            b |= 4; // BUTTON_USE_HOLDABLE
        }
        if r.chance(0.01) {
            b |= 8; // BUTTON_GESTURE
        }
        if r.chance(0.08) {
            b |= 16; // BUTTON_WALKING
        }
        if r.chance(0.005) {
            b |= 2; // BUTTON_TALK
        }
        if r.chance(0.01) {
            b |= 32 << r.below(6); // the other buttons
        }
        if r.chance(0.3) {
            b |= 2048; // BUTTON_ANY
        }
        u.buttons = b;
        let weapons = ps.stats[G::STAT_WEAPONS] as u32;
        u.weapon = ps.weapon as u8;
        if r.chance(0.04) {
            let owned: Vec<i32> = (1..G::NUM_WEAPONS).filter(|w| weapons & (1 << w) != 0).collect();
            if !owned.is_empty() {
                u.weapon = *r.pick(&owned) as u8;
            }
        }
        if r.chance(0.003) {
            u.weapon = r.range(0, 255) as u8;
        }
        out.push(u);
    }
    bot.last_st = st;
    c.bots[i] = Some(bot);
    out
}

/// The engine, the file system and the collision map are global: one
/// test at a time.
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn lockstep() {
    run_all(false);
}

/// The botlib's bots (bot_enable 1, "addbot"), each host with its own
/// copy of the botlib: LOCKSTEP_BOT_CASES (per game), LOCKSTEP_BOT_FRAMES.
#[test]
fn lockstep_bots() {
    run_all(true);
}

/// The rare-path bot cases (tests/lockstep/paths.rs): activate goals,
/// chat, team orders, voice commands, the missionpack's team games.
/// LOCKSTEP_PATH_CASE (only the case of that name, or those whose name
/// contains it), LOCKSTEP_PATH_FRAMES (frames per case instead of each
/// case's own), LOCKSTEP_GAME, LOCKSTEP_SEED.
#[test]
fn lockstep_bot_paths() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    if paks_dir().is_none() {
        q3testkit::paks::missing("pak0.pk3 (lockstep)");
        return;
    }
    let base_seed = env_u64("LOCKSTEP_SEED", 1);
    let only = std::env::var("LOCKSTEP_PATH_CASE").ok();
    let frames = std::env::var("LOCKSTEP_PATH_FRAMES").ok().and_then(|s| s.parse::<u32>().ok());
    let game = std::env::var("LOCKSTEP_GAME").unwrap_or_else(|_| "both".into());
    let have_mp = mp_paks_dir().is_some();
    if !have_mp {
        q3testkit::paks::missing("Team Arena's pak0.pk3 (lockstep missionpack)");
    }
    walk::check_layout(false);
    walk::check_layout(true);
    unsafe { q3rg_catch_crashes(crash_handler) };
    let cwd = std::env::current_dir().unwrap();
    std::env::set_current_dir(tree().join("home")).unwrap();
    let t0 = Instant::now();
    let mut failures = Vec::new();
    for (k, p) in paths::PATH_CASES.iter().enumerate() {
        if only.as_ref().is_some_and(|o| !p.name.contains(o.as_str())) {
            continue;
        }
        if (p.mp && (!have_mp || game == "baseq3")) || (!p.mp && game == "missionpack") {
            continue;
        }
        let t = Instant::now();
        let n = frames.unwrap_or(p.frames);
        let r = if p.mp {
            run_case::<Mp>(true, k as u64, base_seed, n, false, true, Some(p))
        } else {
            run_case::<Base>(false, k as u64, base_seed, n, false, true, Some(p))
        };
        match r {
            Ok(s) => eprintln!("{s}\n  ({:.1} s)", t.elapsed().as_secs_f64()),
            Err(e) => {
                eprintln!("{e}");
                failures.push(e);
            }
        }
    }
    eprintln!("lockstep (bot paths): {} s total", t0.elapsed().as_secs());
    std::env::set_current_dir(cwd).unwrap();
    let _ = std::fs::remove_dir_all(tree());
    assert!(failures.is_empty(), "{} case(s) differ; the first:\n{}", failures.len(), failures[0]);
}

fn run_all(with_bots: bool) {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    if paks_dir().is_none() {
        q3testkit::paks::missing("pak0.pk3 (lockstep)");
        return;
    }
    let base_seed = env_u64("LOCKSTEP_SEED", 1);
    // With debug assertions (the quick profile land.sh tests in) a smaller
    // run, as q3ref-cgame's and q3ref-ui's locksteps do; fulltest.sh
    // (release) runs the full size.
    let quick = cfg!(debug_assertions);
    let (cases, frames) = if with_bots {
        (env_u64("LOCKSTEP_BOT_CASES", if quick { 2 } else { 4 }), env_u64("LOCKSTEP_BOT_FRAMES", if quick { 1500 } else { 3000 }) as u32)
    } else {
        (env_u64("LOCKSTEP_CASES", if quick { 2 } else { 6 }), env_u64("LOCKSTEP_FRAMES", if quick { 1500 } else { 3000 }) as u32)
    };
    let only = std::env::var("LOCKSTEP_CASE").ok().and_then(|s| s.parse::<u64>().ok());
    let game = std::env::var("LOCKSTEP_GAME").unwrap_or_else(|_| "both".into());
    let qvm = std::env::var("LOCKSTEP_QVM").map(|s| s == "1").unwrap_or(false);
    let mut games = Vec::new();
    if game == "baseq3" || game == "both" {
        games.push(false);
    }
    if game == "missionpack" || game == "both" {
        if mp_paks_dir().is_some() {
            games.push(true);
        } else {
            q3testkit::paks::missing("Team Arena's pak0.pk3 (lockstep missionpack)");
        }
    }
    walk::check_layout(false);
    walk::check_layout(true);
    unsafe { q3rg_catch_crashes(crash_handler) };
    // the botlib opens botlib.log in the current directory (BotInitLibrary
    // sets its "log" to the g_gametype string: on in every gametype but
    // FFA): the game tree's home, not the source tree
    let cwd = std::env::current_dir().unwrap();
    std::env::set_current_dir(tree().join("home")).unwrap();
    let t0 = Instant::now();
    let mut failures = Vec::new();
    for &mp in &games {
        for case in 0..cases {
            if only.is_some_and(|o| o != case) {
                continue;
            }
            let t = Instant::now();
            let r = if mp {
                run_case::<Mp>(mp, case, base_seed, frames, qvm, with_bots, None)
            } else {
                run_case::<Base>(mp, case, base_seed, frames, qvm, with_bots, None)
            };
            match r {
                Ok(s) => eprintln!("{s}\n  ({:.1} s)", t.elapsed().as_secs_f64()),
                Err(e) => {
                    eprintln!("{e}");
                    failures.push(e);
                }
            }
        }
    }
    eprintln!("lockstep{}: {} s total", if with_bots { " (bots)" } else { "" }, t0.elapsed().as_secs());
    // the game tree (symlinks to the paks, an empty home)
    std::env::set_current_dir(cwd).unwrap();
    let _ = std::fs::remove_dir_all(tree());
    assert!(failures.is_empty(), "{} case(s) differ; the first:\n{}", failures.len(), failures[0]);
}

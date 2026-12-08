//! ai_team.c and ai_dmnet.c: the Rust port against id's C, both loaded as
//! whole modules (baseq3 and missionpack), on the same generated scenes.
//!
//! A scene is a deterministic function of a seed: a team setup (the
//! clients' configstrings: names and teams, the g_entities in use, bots or
//! humans, the clients' player states), the game type, the flag and
//! obelisk goals, the task preferences, floattime, and a bot_state_t
//! (times around floattime, inventory, enemy, long term goal type, team
//! goal, team leader, flag status, a patrol route, an activate goal stack,
//! the current AI node ...), set the same way in both modules. Then the
//! same function runs in each: BotTeamAI and its helpers
//! (BotValidTeamLeader, BotNumTeamMates, BotSortTeamMatesByBaseTravelTime,
//! BotSortTeamMatesByTaskPreference, Bot{Set,Get}TeamMateTaskPreference,
//! the CTF / 1FCTF / Overload / Harvester / team orders, FindHumanTeamLeader,
//! the voice chats), and every AINode_* and AIEnter_* with the goal logic
//! (BotLongTermGoal, BotGetLongTermGoal, BotNearbyGoal, BotReachedGoal,
//! BotGoForAir, BotClearPath ...), with libc's rand seeded the same way.
//! The engine is the test's syscall handler: every trap_ the code (and the
//! C of ai_dmq3/ai_main/ai_chat it calls) makes is logged with its
//! arguments (strings and vectors and goals by content, floats by bits),
//! and answered from a hash of that line and its position in the call, so
//! any difference in what a module asks shows up and steers both the same
//! way. Compared after each call: the syscall log, the return value, the
//! next rand() (the number of random numbers used), the whole bot_state_t
//! byte for byte (pointers normalised: the AI node to its function name,
//! the activate stack into the bot state, the patrol points to their
//! index), the waypoints, numnodeswitches and the recorded switches, and
//! ctftaskpreferences.
//!
//! Run (through harness/heavy.sh): `cargo test --release -p q3ref-game
//! --test ai_team_units -- --nocapture`. AI_UNITS_CASES (default 3000 per
//! function group and game), AI_UNITS_SEED (default 1).
//!
//! The C globals of the Rust module (floattime, gametype, notleader ...)
//! and the C reference's are not all exported: they are found in the .so's
//! .symtab.
#![allow(non_snake_case, non_upper_case_globals, static_mut_refs, clippy::all)]

use q3ref_game::{c_module_path, q3rg_set_handler, q3rg_syscall, rust_module_path, Module};
use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::sync::Mutex;

static LOCK: Mutex<()> = Mutex::new(());

mod common {
    use super::*;

    extern "C" {
        pub fn srand(seed: u32);
        pub fn rand() -> c_int;
        fn dladdr(addr: *const c_void, info: *mut DlInfo) -> c_int;
    }
    #[repr(C)]
    struct DlInfo {
        dli_fname: *const c_char,
        dli_fbase: *mut c_void,
        dli_sname: *const c_char,
        dli_saddr: *mut c_void,
    }

    /// A module, its load address and its ELF symbol table.
    pub struct Mod {
        pub m: Module,
        pub base: usize,
        pub by_name: HashMap<String, usize>,
        pub by_addr: HashMap<usize, String>,
    }

    fn symtab(path: &std::path::Path) -> Vec<(String, usize, u8)> {
        let f = std::fs::read(path).unwrap();
        let u16_ = |o: usize| u16::from_le_bytes(f[o..o + 2].try_into().unwrap()) as usize;
        let u32_ = |o: usize| u32::from_le_bytes(f[o..o + 4].try_into().unwrap()) as usize;
        let u64_ = |o: usize| u64::from_le_bytes(f[o..o + 8].try_into().unwrap()) as usize;
        let shoff = u64_(0x28);
        let shentsize = u16_(0x3a);
        let shnum = u16_(0x3c);
        let mut out = Vec::new();
        for i in 0..shnum {
            let sh = shoff + i * shentsize;
            if u32_(sh + 4) != 2 {
                continue; // SHT_SYMTAB
            }
            let off = u64_(sh + 0x18);
            let size = u64_(sh + 0x20);
            let link = u32_(sh + 0x28);
            let stroff = u64_(shoff + link * shentsize + 0x18);
            for k in 0..size / 24 {
                let e = off + k * 24;
                let info = f[e + 4];
                let value = u64_(e + 8);
                if value == 0 || u16_(e + 6) == 0 {
                    continue;
                }
                let s = CStr::from_bytes_until_nul(&f[stroff + u32_(e)..]).unwrap().to_str().unwrap_or("");
                if !s.is_empty() {
                    out.push((s.to_string(), value, info & 0xf));
                }
            }
        }
        out
    }

    impl Mod {
        pub fn load(path: std::path::PathBuf) -> Mod {
            let m = Module::load(path.clone());
            let mut info = DlInfo {
                dli_fname: std::ptr::null(),
                dli_fbase: std::ptr::null_mut(),
                dli_sname: std::ptr::null(),
                dli_saddr: std::ptr::null_mut(),
            };
            assert!(unsafe { dladdr(m.sym("vmMain"), &mut info) } != 0);
            let base = info.dli_fbase as usize;
            let mut by_name = HashMap::new();
            let mut by_addr = HashMap::new();
            for (s, v, ty) in symtab(&path) {
                // the C names and the Rust #[no_mangle] ones (unmangled)
                if s.contains('.') || s.starts_with("_R") || s.starts_with("_ZN") {
                    continue;
                }
                if ty == 2 {
                    by_addr.entry(base + v).or_insert(s.clone());
                }
                if ty == 1 || ty == 2 {
                    by_name.entry(s).or_insert(base + v);
                }
            }
            let entry: unsafe extern "C" fn(unsafe extern "C" fn(isize, ...) -> isize) =
                unsafe { std::mem::transmute(m.sym("dllEntry")) };
            unsafe { entry(q3rg_syscall) };
            Mod { m, base, by_name, by_addr }
        }

        /// An exported symbol, or a local one from the symbol table.
        pub fn sym(&self, name: &str) -> *mut c_void {
            let p = self.m.sym_opt(name);
            if !p.is_null() {
                return p;
            }
            match self.by_name.get(name) {
                Some(&a) => a as *mut c_void,
                None => panic!("{}: no symbol {name}", self.m.path.display()),
            }
        }

        pub unsafe fn f<F: Copy>(&self, name: &str) -> F {
            let p = self.sym(name);
            std::mem::transmute_copy(&p)
        }

        pub fn fname(&self, addr: usize) -> String {
            if addr == 0 {
                return "NULL".into();
            }
            match self.by_addr.get(&addr) {
                Some(s) => s.clone(),
                None => format!("?{:#x}", addr - self.base),
            }
        }
    }

    // ---- the engine: the syscall handler --------------------------------

    pub static mut LOG: Vec<String> = Vec::new();
    /// the calls since the action started: part of every answer's hash
    pub static mut CALLS: u64 = 0;
    pub static mut SALT: u64 = 0;
    pub static mut CS: Vec<(c_int, String)> = Vec::new();
    pub static mut SERVERINFO: String = String::new();

    pub fn log(s: String) {
        unsafe { LOG.push(s) }
    }

    pub fn mix(h: u64, v: u64) -> u64 {
        let mut x = (h ^ v).wrapping_mul(0x100000001b3);
        x ^= x >> 29;
        x = x.wrapping_mul(0xbf58476d1ce4e5b9);
        x ^ (x >> 31)
    }

    pub fn fnv(s: &[u8]) -> u64 {
        let mut h = 0xcbf29ce484222325u64;
        for &b in s {
            h = (h ^ b as u64).wrapping_mul(0x100000001b3);
        }
        h
    }

    unsafe fn cstr(p: isize) -> String {
        if p == 0 {
            return "NULL".into();
        }
        CStr::from_ptr(p as *const c_char).to_string_lossy().into_owned()
    }

    unsafe fn vbits(p: isize) -> String {
        if p == 0 {
            return "NULL".into();
        }
        let v = p as *const f32;
        format!("({:x},{:x},{:x})", (*v).to_bits(), (*v.add(1)).to_bits(), (*v.add(2)).to_bits())
    }

    unsafe fn bytes(p: isize, n: usize) -> String {
        if p == 0 {
            return "NULL".into();
        }
        let b = std::slice::from_raw_parts(p as *const u8, n);
        let mut s = String::with_capacity(n * 2);
        for x in b {
            s.push_str(&format!("{x:02x}"));
        }
        s
    }

    /// The arguments of the syscalls the AI reaches: i int, f float bits,
    /// s string, v vec3, g bot_goal_t (G: up to
    /// the entitynum), n inventory (256 ints), m
    /// bot_initmove_t, o output (filled below). Unlisted calls are logged by
    /// number only.
    fn spec(n: c_int) -> Option<&'static str> {
        use q3game as g;
        Some(match n {
            g::G_PRINT | g::G_ERROR => "s",
            g::G_MILLISECONDS => "",
            g::G_CVAR_VARIABLE_INTEGER_VALUE => "s",
            g::G_CVAR_VARIABLE_STRING_BUFFER => "soi",
            g::G_CVAR_SET => "ss",
            g::G_SEND_SERVER_COMMAND => "is",
            g::G_SET_CONFIGSTRING => "is",
            g::G_GET_CONFIGSTRING | g::G_GET_USERINFO => "ioi",
            g::G_GET_SERVERINFO => "oi",
            g::G_TRACE | g::G_TRACECAPSULE => "ovvvvii",
            g::G_POINT_CONTENTS => "vi",
            g::G_IN_PVS | g::G_IN_PVS_IGNORE_PORTALS => "vv",
            g::G_GET_USERCMD => "io",
            g::BOTLIB_GET_SNAPSHOT_ENTITY => "ii",
            g::BOTLIB_AAS_ENTITY_INFO => "io",
            g::BOTLIB_AAS_INITIALIZED | g::BOTLIB_AAS_TIME => "",
            g::BOTLIB_AAS_PRESENCE_TYPE_BOUNDING_BOX => "ioo",
            g::BOTLIB_AAS_POINT_AREA_NUM | g::BOTLIB_AAS_POINT_REACHABILITY_AREA_INDEX => "v",
            g::BOTLIB_AAS_TRACE_AREAS => "vvooi",
            g::BOTLIB_AAS_BBOX_AREAS => "vvoi",
            g::BOTLIB_AAS_AREA_INFO => "io",
            g::BOTLIB_AAS_POINT_CONTENTS | g::BOTLIB_AAS_SWIMMING => "v",
            g::BOTLIB_AAS_NEXT_BSP_ENTITY => "i",
            g::BOTLIB_AAS_VALUE_FOR_BSP_EPAIR_KEY => "isoi",
            g::BOTLIB_AAS_VECTOR_FOR_BSP_EPAIR_KEY
            | g::BOTLIB_AAS_FLOAT_FOR_BSP_EPAIR_KEY
            | g::BOTLIB_AAS_INT_FOR_BSP_EPAIR_KEY => "iso",
            g::BOTLIB_AAS_AREA_REACHABILITY => "i",
            g::BOTLIB_AAS_AREA_TRAVEL_TIME_TO_GOAL_AREA => "ivii",
            g::BOTLIB_AAS_ENABLE_ROUTING_AREA => "ii",
            g::BOTLIB_AAS_PREDICT_ROUTE => "oiviiiiiiii",
            g::BOTLIB_AAS_ALTERNATIVE_ROUTE_GOAL => "viviioii",
            g::BOTLIB_AAS_PREDICT_CLIENT_MOVEMENT => "oiviivviifiii",
            g::BOTLIB_EA_SAY | g::BOTLIB_EA_SAY_TEAM | g::BOTLIB_EA_COMMAND => "is",
            g::BOTLIB_EA_ACTION | g::BOTLIB_EA_SELECT_WEAPON => "ii",
            g::BOTLIB_EA_GESTURE
            | g::BOTLIB_EA_TALK
            | g::BOTLIB_EA_ATTACK
            | g::BOTLIB_EA_USE
            | g::BOTLIB_EA_RESPAWN
            | g::BOTLIB_EA_CROUCH
            | g::BOTLIB_EA_MOVE_UP
            | g::BOTLIB_EA_MOVE_DOWN
            | g::BOTLIB_EA_MOVE_FORWARD
            | g::BOTLIB_EA_MOVE_BACK
            | g::BOTLIB_EA_MOVE_LEFT
            | g::BOTLIB_EA_MOVE_RIGHT
            | g::BOTLIB_EA_JUMP
            | g::BOTLIB_EA_DELAYED_JUMP => "i",
            g::BOTLIB_EA_MOVE => "ivf",
            g::BOTLIB_EA_VIEW => "iv",
            g::BOTLIB_AI_CHARACTERISTIC_FLOAT | g::BOTLIB_AI_CHARACTERISTIC_INTEGER => "ii",
            g::BOTLIB_AI_CHARACTERISTIC_BFLOAT => "iiff",
            g::BOTLIB_AI_CHARACTERISTIC_BINTEGER => "iiii",
            g::BOTLIB_AI_CHARACTERISTIC_STRING => "iioi",
            g::BOTLIB_AI_QUEUE_CONSOLE_MESSAGE => "iis",
            g::BOTLIB_AI_REMOVE_CONSOLE_MESSAGE => "ii",
            g::BOTLIB_AI_NEXT_CONSOLE_MESSAGE => "io",
            g::BOTLIB_AI_NUM_CONSOLE_MESSAGE | g::BOTLIB_AI_CHAT_LENGTH => "i",
            g::BOTLIB_AI_INITIAL_CHAT => "isissssssss",
            g::BOTLIB_AI_NUM_INITIAL_CHATS => "is",
            g::BOTLIB_AI_ENTER_CHAT => "iii",
            g::BOTLIB_AI_GET_CHAT_MESSAGE => "ioi",
            g::BOTLIB_AI_STRING_CONTAINS => "ssi",
            g::BOTLIB_AI_RESET_GOAL_STATE
            | g::BOTLIB_AI_RESET_AVOID_GOALS
            | g::BOTLIB_AI_POP_GOAL
            | g::BOTLIB_AI_EMPTY_GOAL_STACK
            | g::BOTLIB_AI_DUMP_AVOID_GOALS
            | g::BOTLIB_AI_DUMP_GOAL_STACK
            | g::BOTLIB_AI_RESET_MOVE_STATE
            | g::BOTLIB_AI_RESET_AVOID_REACH
            | g::BOTLIB_AI_RESET_LAST_AVOID_REACH
            | g::BOTLIB_AI_RESET_WEAPON_STATE => "i",
            g::BOTLIB_AI_REMOVE_FROM_AVOID_GOALS | g::BOTLIB_AI_AVOID_GOAL_TIME => "ii",
            g::BOTLIB_AI_PUSH_GOAL => "ig",
            g::BOTLIB_AI_GOAL_NAME => "ioi",
            g::BOTLIB_AI_GET_TOP_GOAL | g::BOTLIB_AI_GET_SECOND_GOAL => "io",
            g::BOTLIB_AI_CHOOSE_LTG_ITEM => "ivni",
            g::BOTLIB_AI_CHOOSE_NBG_ITEM => "ivniGf",
            // AINode_Battle_Chase's goal has number, flags and iteminfo
            // uninitialised (in the C) and goes to these: they are logged
            // up to the entitynum ('G'; botlib does not read the rest)
            g::BOTLIB_AI_TOUCHING_GOAL => "vG",
            g::BOTLIB_AI_ITEM_GOAL_IN_VIS_BUT_NOT_VISIBLE => "ivvg",
            g::BOTLIB_AI_GET_LEVEL_ITEM_GOAL => "iso",
            g::BOTLIB_AI_GET_NEXT_CAMP_SPOT_GOAL => "io",
            g::BOTLIB_AI_GET_MAP_LOCATION_GOAL => "so",
            g::BOTLIB_AI_SET_AVOID_GOAL_TIME => "iif",
            g::BOTLIB_AI_ADD_AVOID_SPOT => "ivfi",
            g::BOTLIB_AI_MOVE_TO_GOAL => "oiGi",
            g::BOTLIB_AI_MOVE_IN_DIRECTION => "ivfi",
            g::BOTLIB_AI_REACHABILITY_AREA => "vi",
            g::BOTLIB_AI_MOVEMENT_VIEW_TARGET => "iGifo",
            g::BOTLIB_AI_PREDICT_VISIBLE_POSITION => "vigio",
            g::BOTLIB_AI_INIT_MOVE_STATE => "im",
            g::BOTLIB_AI_CHOOSE_BEST_FIGHT_WEAPON => "in",
            g::BOTLIB_AI_GET_WEAPON_INFO => "iio",
            _ => return None,
        })
    }

    /// Writes n hash-derived bytes (zeros: the structs the AI only reads
    /// through code that is not under test)
    unsafe fn zero(p: isize, n: usize) {
        if p != 0 {
            std::ptr::write_bytes(p as *mut u8, 0, n);
        }
    }

    unsafe fn put_str(p: isize, size: isize, s: &str) {
        if p == 0 || size <= 0 {
            return;
        }
        let n = s.len().min(size as usize - 1);
        std::ptr::copy_nonoverlapping(s.as_ptr(), p as *mut u8, n);
        *(p as *mut u8).add(n) = 0;
    }

    /// a float from the hash: mostly in [-r, r], whole numbers sometimes
    fn hf(h: u64, r: f32) -> f32 {
        match h % 7 {
            0 => ((h >> 8) % 64) as f32 - 32.0,
            _ => (((h >> 11) % 100000) as f32 / 100000.0 * 2.0 - 1.0) * r,
        }
    }

    unsafe fn fill_goal(p: isize, h: u64) {
        let g = p as *mut q3game::bot_goal_t;
        let mut x = h;
        let mut nx = || {
            x = mix(x, 0x9e3779b97f4a7c15);
            x
        };
        for k in 0..3 {
            (*g).origin[k] = hf(nx(), 1500.0);
            (*g).mins[k] = -((nx() % 20) as f32);
            (*g).maxs[k] = (nx() % 20) as f32;
        }
        (*g).areanum = (nx() % 30) as c_int;
        (*g).entitynum = (nx() % 80) as c_int;
        (*g).number = (nx() % 50) as c_int;
        (*g).flags = (nx() % 8) as c_int | if nx() % 8 == 0 { 128 } else { 0 };
        (*g).iteminfo = (nx() % 40) as c_int;
    }

    unsafe fn fill_entinfo(p: isize, ent: c_int, h: u64) {
        let e = p as *mut q3game::aas_entityinfo_t;
        let mut x = h;
        let mut nx = || {
            x = mix(x, 0x9e3779b97f4a7c15);
            x
        };
        std::ptr::write_bytes(e, 0, 1);
        (*e).valid = (nx() % 4 != 0) as c_int;
        (*e).type_ = 1;
        (*e).flags = (nx() % 16) as c_int; // EF_DEAD, EF_TICKING ...
        (*e).ltime = hf(nx(), 100.0);
        (*e).update_time = hf(nx(), 1.0);
        (*e).number = ent;
        for k in 0..3 {
            (*e).origin[k] = hf(nx(), 1000.0);
            (*e).angles[k] = hf(nx(), 180.0);
            (*e).old_origin[k] = hf(nx(), 1000.0);
            (*e).lastvisorigin[k] = hf(nx(), 1000.0);
        }
        (*e).mins = [-15.0, -15.0, -24.0];
        (*e).maxs = [15.0, 15.0, 32.0];
        (*e).groundent = (nx() % 3) as c_int - 1;
        (*e).solid = (nx() % 4) as c_int;
        (*e).modelindex = (nx() % 10) as c_int;
        (*e).modelindex2 = (nx() % 10) as c_int;
        (*e).frame = (nx() % 10) as c_int;
        (*e).event = (nx() % 70) as c_int;
        (*e).eventParm = (nx() % 10) as c_int;
        (*e).powerups = if nx() % 3 == 0 { (nx() % 0x4000) as c_int } else { 0 };
        (*e).weapon = (nx() % 11) as c_int;
        (*e).legsAnim = (nx() % 32) as c_int;
        (*e).torsoAnim = (nx() % 32) as c_int;
    }

    unsafe fn synth_trace(res: *mut q3game::trace_t, a: *const isize, h: u64) {
        let start = *a.add(2) as *const f32;
        let end = *a.add(5) as *const f32;
        let mut tr: q3game::trace_t = std::mem::zeroed();
        tr.fraction = match h % 8 {
            0 | 1 | 2 => 1.0,
            3 => 0.0,
            _ => ((h >> 8) % 1000) as f32 / 1000.0,
        };
        tr.startsolid = ((h >> 40) % 23 == 0) as c_int;
        tr.allsolid = ((h >> 40) % 23 == 0 && (h >> 45) % 2 == 0) as c_int;
        for k in 0..3 {
            tr.endpos[k] = *start.add(k) + tr.fraction * (*end.add(k) - *start.add(k));
        }
        tr.plane.normal = [0.0, 0.0, 1.0];
        tr.contents = if (h >> 52) % 3 == 0 { q3game::CONTENTS_WATER } else { q3game::CONTENTS_SOLID };
        tr.entityNum = if tr.fraction == 1.0 {
            q3game::ENTITYNUM_NONE
        } else if (h >> 56) % 2 == 0 {
            q3game::ENTITYNUM_WORLD
        } else {
            ((h >> 20) % 70) as c_int
        };
        *res = tr;
    }

    pub unsafe extern "C" fn handler(a: *mut isize) -> isize {
        use q3game as g;
        let n = *a as c_int;
        let Some(sp) = spec(n) else {
            log(format!("syscall {n}"));
            return 0;
        };
        let mut line = format!("{n}");
        for (i, c) in sp.chars().enumerate() {
            let v = *a.add(i + 1);
            let s = match c {
                'i' => format!("{}", v as c_int),
                'f' => format!("f{:x}", v as u32),
                's' => format!("{:?}", cstr(v)),
                'v' => vbits(v),
                'g' => bytes(v, std::mem::size_of::<g::bot_goal_t>()),
                'G' => bytes(v, std::mem::offset_of!(g::bot_goal_t, number)),
                'n' => format!("inv{:x}", fnv(bytes(v, 256 * 4).as_bytes())),
                'm' => bytes(v, std::mem::size_of::<g::bot_initmove_t>()),
                _ => "o".into(),
            };
            line.push(' ');
            line.push_str(&s);
        }
        CALLS += 1;
        let h = mix(mix(SALT, CALLS), fnv(line.as_bytes()));
        let arg = |i: usize| *a.add(i);
        let f32arg = |i: usize| f32::from_bits(*a.add(i) as u32);
        let ret: isize = match n {
            g::G_ERROR => {
                eprintln!("G_Error: {line}");
                std::process::abort();
            }
            g::G_MILLISECONDS => CALLS as isize,
            g::G_CVAR_VARIABLE_INTEGER_VALUE => {
                if cstr(arg(1)) == "sv_maxclients" {
                    16
                } else {
                    0
                }
            }
            g::G_CVAR_VARIABLE_STRING_BUFFER => {
                put_str(arg(2), arg(3), "");
                0
            }
            g::G_GET_CONFIGSTRING => {
                let s = CS.iter().find(|(k, _)| *k == arg(1) as c_int).map(|(_, s)| s.clone()).unwrap_or_default();
                put_str(arg(2), arg(3), &s);
                0
            }
            g::G_GET_USERINFO => {
                put_str(arg(2), arg(3), "");
                0
            }
            g::G_GET_SERVERINFO => {
                put_str(arg(1), arg(2), &SERVERINFO);
                0
            }
            g::G_TRACE | g::G_TRACECAPSULE => {
                synth_trace(arg(1) as *mut g::trace_t, a, h);
                0
            }
            g::G_POINT_CONTENTS | g::BOTLIB_AAS_POINT_CONTENTS => {
                [0, 0, 0, 0, g::CONTENTS_WATER, g::CONTENTS_LAVA, g::CONTENTS_SLIME, g::CONTENTS_SOLID][(h % 8) as usize]
                    as isize
            }
            g::G_IN_PVS | g::G_IN_PVS_IGNORE_PORTALS => (h % 3 != 0) as isize,
            g::G_GET_USERCMD => {
                zero(arg(2), std::mem::size_of::<g::usercmd_t>());
                0
            }
            g::BOTLIB_GET_SNAPSHOT_ENTITY => -1,
            g::BOTLIB_AAS_ENTITY_INFO => {
                fill_entinfo(arg(2), arg(1) as c_int, h);
                0
            }
            g::BOTLIB_AAS_INITIALIZED => 1,
            g::BOTLIB_AAS_TIME => (100.5f32).to_bits() as isize,
            g::BOTLIB_AAS_PRESENCE_TYPE_BOUNDING_BOX => {
                if arg(2) != 0 {
                    *(arg(2) as *mut [f32; 3]) = [-15.0, -15.0, -24.0];
                }
                if arg(3) != 0 {
                    *(arg(3) as *mut [f32; 3]) = [15.0, 15.0, 32.0];
                }
                0
            }
            g::BOTLIB_AAS_POINT_AREA_NUM
            | g::BOTLIB_AAS_POINT_REACHABILITY_AREA_INDEX
            | g::BOTLIB_AI_REACHABILITY_AREA => (h % 30) as isize,
            g::BOTLIB_AAS_AREA_INFO => {
                zero(arg(2), std::mem::size_of::<g::aas_areainfo_t>());
                0
            }
            g::BOTLIB_AAS_VALUE_FOR_BSP_EPAIR_KEY => {
                put_str(arg(3), arg(4), "");
                0
            }
            g::BOTLIB_AAS_VECTOR_FOR_BSP_EPAIR_KEY => {
                zero(arg(3), 12);
                0
            }
            g::BOTLIB_AAS_FLOAT_FOR_BSP_EPAIR_KEY | g::BOTLIB_AAS_INT_FOR_BSP_EPAIR_KEY => {
                zero(arg(3), 4);
                0
            }
            g::BOTLIB_AAS_AREA_REACHABILITY => (h % 4 != 0) as isize,
            g::BOTLIB_AAS_AREA_TRAVEL_TIME_TO_GOAL_AREA => (h % 700) as isize,
            g::BOTLIB_AAS_SWIMMING => (h % 5 == 0) as isize,
            g::BOTLIB_AAS_PREDICT_ROUTE => {
                zero(arg(1), std::mem::size_of::<g::aas_predictroute_t>());
                (h % 2) as isize
            }
            g::BOTLIB_AAS_PREDICT_CLIENT_MOVEMENT => {
                zero(arg(1), std::mem::size_of::<g::aas_clientmove_t>());
                (h % 2) as isize
            }
            g::BOTLIB_AI_CHARACTERISTIC_FLOAT => (((h >> 8) % 1001) as f32 / 1000.0).to_bits() as isize,
            g::BOTLIB_AI_CHARACTERISTIC_BFLOAT => {
                let (lo, hi) = (f32arg(3), f32arg(4));
                (lo + (hi - lo) * (((h >> 8) % 1001) as f32 / 1000.0)).to_bits() as isize
            }
            g::BOTLIB_AI_CHARACTERISTIC_INTEGER => (h % 100) as isize,
            g::BOTLIB_AI_CHARACTERISTIC_BINTEGER => {
                let (lo, hi) = (arg(3) as c_int, arg(4) as c_int);
                (lo as i64 + (h % ((hi as i64 - lo as i64 + 1).max(1) as u64)) as i64) as isize
            }
            g::BOTLIB_AI_CHARACTERISTIC_STRING => {
                put_str(arg(3), arg(4), "str");
                0
            }
            g::BOTLIB_AI_NEXT_CONSOLE_MESSAGE => 0,
            g::BOTLIB_AI_NUM_CONSOLE_MESSAGE => 0,
            g::BOTLIB_AI_CHAT_LENGTH => (h % 60) as isize,
            g::BOTLIB_AI_NUM_INITIAL_CHATS => (h % 3) as isize,
            g::BOTLIB_AI_GET_CHAT_MESSAGE => {
                put_str(arg(2), arg(3), &format!("chat message {}", h % 100));
                0
            }
            g::BOTLIB_AI_STRING_CONTAINS => -1,
            g::BOTLIB_AI_AVOID_GOAL_TIME => hf(h, 10.0).to_bits() as isize,
            g::BOTLIB_AI_GOAL_NAME => {
                put_str(arg(2), arg(3), &format!("item{}", arg(1) as c_int));
                0
            }
            g::BOTLIB_AI_GET_TOP_GOAL | g::BOTLIB_AI_GET_SECOND_GOAL => {
                fill_goal(arg(2), h);
                (h % 4 != 0) as isize
            }
            g::BOTLIB_AI_CHOOSE_LTG_ITEM => (h % 3 != 0) as isize,
            g::BOTLIB_AI_CHOOSE_NBG_ITEM => (h % 3 == 0) as isize,
            g::BOTLIB_AI_TOUCHING_GOAL => (h % 4 == 0) as isize,
            g::BOTLIB_AI_ITEM_GOAL_IN_VIS_BUT_NOT_VISIBLE => (h % 6 == 0) as isize,
            g::BOTLIB_AI_GET_LEVEL_ITEM_GOAL => {
                fill_goal(arg(3), h);
                -1
            }
            g::BOTLIB_AI_GET_NEXT_CAMP_SPOT_GOAL => {
                fill_goal(arg(2), h);
                0
            }
            g::BOTLIB_AI_GET_MAP_LOCATION_GOAL => {
                fill_goal(arg(2), h);
                0
            }
            g::BOTLIB_AI_MOVE_TO_GOAL => {
                let r = arg(1) as *mut g::bot_moveresult_t;
                let mut x = h;
                let mut nx = || {
                    x = mix(x, 0x9e3779b97f4a7c15);
                    x
                };
                (*r).failure = (nx() % 6 == 0) as c_int;
                (*r).type_ = (nx() % 4) as c_int;
                (*r).blocked = (nx() % 5 == 0) as c_int;
                (*r).blockentity = (nx() % 70) as c_int;
                (*r).traveltype = (nx() % 20) as c_int;
                (*r).flags = (nx() % 512) as c_int & (nx() % 512) as c_int;
                (*r).weapon = (nx() % 11) as c_int;
                for k in 0..3 {
                    (*r).movedir[k] = if nx() % 5 == 0 { 0.0 } else { hf(nx(), 1.0) };
                    (*r).ideal_viewangles[k] = hf(nx(), 180.0);
                }
                0
            }
            g::BOTLIB_AI_MOVE_IN_DIRECTION => (h % 2) as isize,
            g::BOTLIB_AI_MOVEMENT_VIEW_TARGET => {
                let t = arg(5) as *mut [f32; 3];
                *t = [hf(h >> 3, 1000.0), hf(h >> 13, 1000.0), hf(h >> 23, 1000.0)];
                (h % 2) as isize
            }
            g::BOTLIB_AI_PREDICT_VISIBLE_POSITION => {
                let t = arg(5) as *mut [f32; 3];
                *t = [hf(h >> 3, 1000.0), hf(h >> 13, 1000.0), hf(h >> 23, 1000.0)];
                (h % 2) as isize
            }
            g::BOTLIB_AI_CHOOSE_BEST_FIGHT_WEAPON => 1 + (h % 9) as isize,
            g::BOTLIB_AI_GET_WEAPON_INFO => {
                zero(arg(3), std::mem::size_of::<g::weaponinfo_t>());
                0
            }
            g::BOTLIB_AAS_TRACE_AREAS | g::BOTLIB_AAS_BBOX_AREAS | g::BOTLIB_AAS_ALTERNATIVE_ROUTE_GOAL => 0,
            _ => 0,
        };
        line.push_str(&format!(" -> {ret}"));
        log(line);
        ret
    }

    pub fn setup_handler() {
        unsafe { q3rg_set_handler(handler) };
    }

    /// xorshift64*: the scenes' generator
    pub struct Rng(pub u64);
    impl Rng {
        pub fn new(seed: u64) -> Rng {
            Rng(mix(seed, 0x1234_5678_9abc_def1) | 1)
        }
        pub fn next(&mut self) -> u64 {
            self.0 ^= self.0 >> 12;
            self.0 ^= self.0 << 25;
            self.0 ^= self.0 >> 27;
            self.0.wrapping_mul(0x2545F4914F6CDD1D)
        }
        pub fn below(&mut self, n: u64) -> u64 {
            self.next() % n
        }
        pub fn range(&mut self, lo: i32, hi: i32) -> i32 {
            lo + self.below((hi - lo + 1) as u64) as i32
        }
        pub fn chance(&mut self, n: u64) -> bool {
            self.below(n) == 0
        }
        /// a float in [-scale, scale], sometimes a whole number or zero
        pub fn f(&mut self, scale: f32) -> f32 {
            match self.below(20) {
                0 => 0.0,
                1 => self.range(-100, 100) as f32,
                _ => ((self.next() >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0) as f32 * scale,
            }
        }
        pub fn v(&mut self, scale: f32) -> [f32; 3] {
            [self.f(scale), self.f(scale), self.f(scale)]
        }
    }

    /// The first difference between two snapshots, for the failure message.
    pub fn first_diff(a: &[String], b: &[String]) -> String {
        for i in 0..a.len().max(b.len()) {
            let x = a.get(i).map(|s| s.as_str()).unwrap_or("<none>");
            let y = b.get(i).map(|s| s.as_str()).unwrap_or("<none>");
            if x != y {
                let from = i.saturating_sub(4);
                return format!(
                    "at line {i}:\n  C:    {x}\n  Rust: {y}\ncontext (C):\n{}",
                    a[from.min(a.len())..i.min(a.len())].join("\n")
                );
            }
        }
        "no difference".into()
    }

    /// Leaked C strings: the same pointer is handed to both modules.
    pub fn leak(s: &str) -> *mut c_char {
        CString::new(s).unwrap().into_raw()
    }

    pub fn cases() -> u64 {
        std::env::var("AI_UNITS_CASES").ok().and_then(|s| s.parse().ok()).unwrap_or(3000)
    }
    pub fn seed0() -> u64 {
        std::env::var("AI_UNITS_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(1)
    }
}

mod base {
    use q3game as g;
    const MP: bool = false;
    include!("ai_team_units.in");

    #[test]
    fn team_baseq3() {
        run_team();
    }
    #[test]
    fn dmnet_baseq3() {
        run_dmnet();
    }
}

mod mp {
    use q3game_mp as g;
    const MP: bool = true;
    include!("ai_team_units.in");

    #[test]
    fn team_missionpack() {
        run_team();
    }
    #[test]
    fn dmnet_missionpack() {
        run_dmnet();
    }
}

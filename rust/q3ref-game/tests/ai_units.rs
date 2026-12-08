//! ai_main.c, ai_chat.c, ai_cmd.c and ai_vcmd.c: the functions that can be
//! called on their own, called in the C reference module and in the Rust
//! module with the same bot state and the same world, through dlsym, with
//! a stub engine (q3rg_syscall) that answers the botlib's questions
//! deterministically (match templates, match variables, level items, entity
//! info, traces, characteristics ...) and logs every syscall. Compares the
//! return values, the bot state afterwards (its waypoint lists by
//! content), notleader and the syscall logs, which hold every chat
//! (BotInitialChat's type and variables), every elementary action, config
//! string and cvar the functions set.
//!
//! - chats: every BotChat_*, BotChatTest, BotChatTime, the ranking and name
//!   helpers (BotRandomOpponentName, BotFirstClientInRankings,
//!   BotMapTitle, BotRandomWeaponName ...), BotValidChatPosition,
//!   BotVisibleEnemies, the bot info config strings, the status report,
//!   the session data, BotTeamLeader, FindClientByName, FindEnemyByName,
//!   NumPlayersOnSameTeam, BotChangeViewAngles, BotUpdateInput;
//! - orders: BotMatchMessage with scripted match answers (every message
//!   type, addressees, times, patrol key areas, check points ...), and
//!   BotVoiceChatCommand with every voice command;
//! - the pure helpers: BotInputToUserCommand, AngleDifference,
//!   BotChangeViewAngle, RemoveColorEscapeSequences, BotGPSToPosition.
//!
//! The match answers are scripted per match context (the message, its
//! addressee, time, team mate, patrol key areas, "tell"). Some cases are
//! steered past the usual gates: "friendly" chat worlds (no nochat, no
//! recent chat, walls everywhere so that the bot stands on the world and
//! sees no enemy, no lava or water, no powerups), team games, a leader
//! named in the message, patrol orders with chains of key areas.
//!
//! The inputs avoid what is undefined in the C: a player with a config
//! string is in use (BotAI_GetClientState of one that is not leaves the
//! player state uninitialised), the bot's enemy and goal entities are
//! clients (g_entities[-1], ClientName out of range), trap_BotGetTopGoal
//! always fills the goal, and trap_BotEnterChat logs the client only for
//! CHAT_TELL (BotMatch_HelpAccompany looks it up in an uninitialised
//! netname).
//!
//! Scale the cases with AI_UNITS_SCALE=n.
//!
//! ai_dmq3.c, ai_dmnet.c and ai_team.c (still C in the Rust module, or
//! ported) are the same in both modules: their functions run along.
//!
//! While those are C, their globals (gametype, bot_nochat, ctf_redflag ...)
//! are not exported by the Rust module: `Mod::sym` finds them in the module
//! file's ELF symbol table.
use proptest::prelude::*;
use q3game as g;
use q3ref_game::*;
use std::collections::{HashMap, VecDeque};
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::sync::{Mutex, OnceLock};

// ---- the stub engine ------------------------------------------------------

/// A scripted answer of trap_BotFindMatch: the match type, subtype and the
/// match variables (None: not set).
#[derive(Debug, Clone)]
struct Match {
    ty: c_int,
    sub: c_int,
    vars: Vec<Option<String>>,
}

#[derive(Default)]
struct Engine {
    log: Vec<String>,
    cs: HashMap<isize, String>,
    cvars: HashMap<String, String>,
    serverinfo: String,
    /// trap_BotFindMatch's answers by match context, in order; None or
    /// none left: no match
    matches: HashMap<c_int, VecDeque<Option<Match>>>,
    /// level item numbers -> names (trap_BotGoalName)
    items: HashMap<c_int, String>,
    /// the clients in use: trap_AAS_EntityInfo is valid for those only
    /// (EntityIsDead reads the player state BotAI_GetClientState leaves
    /// uninitialised for the others)
    inuse: u64,
    /// every trace hits the world half way (chat positions are valid, no
    /// enemy is visible)
    walls: bool,
    /// no lava, slime or water anywhere
    dry: bool,
    salt: u32,
}

static ENGINE: Mutex<Option<Engine>> = Mutex::new(None);
/// One test at a time: the modules' globals and the engine are shared.
static SERIAL: Mutex<()> = Mutex::new(());

fn with_engine<R>(f: impl FnOnce(&mut Engine) -> R) -> R {
    let mut e = ENGINE.lock().unwrap_or_else(|e| e.into_inner());
    f(e.get_or_insert_with(Engine::default))
}

fn serial() -> std::sync::MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(|e| e.into_inner())
}

unsafe fn cstr(p: isize) -> String {
    if p == 0 {
        return "(null)".into();
    }
    CStr::from_ptr(p as *const c_char).to_string_lossy().into_owned()
}

unsafe fn vec3(p: isize) -> [f32; 3] {
    if p == 0 {
        return [f32::NAN; 3];
    }
    *(p as *const [f32; 3])
}

fn bits3(v: [f32; 3]) -> [u32; 3] {
    [v[0].to_bits(), v[1].to_bits(), v[2].to_bits()]
}

/// Q_strncpyz into the module's buffer
unsafe fn put(buf: isize, size: isize, s: &str) {
    let size = size as c_int; // an int argument: the upper half is not set
    if size <= 0 {
        return;
    }
    let b = s.as_bytes();
    let n = b.len().min(size as usize - 1);
    std::ptr::copy_nonoverlapping(b.as_ptr(), buf as *mut u8, n);
    *(buf as *mut u8).add(n) = 0;
}

fn hash(salt: u32, v: &[u32]) -> u32 {
    let mut h = 0x811c_9dc5u32 ^ salt;
    for x in v {
        h ^= *x;
        h = h.wrapping_mul(0x0100_0193);
        h ^= h >> 15;
    }
    h
}

fn hash_str(s: &str) -> u32 {
    hash(0, &s.bytes().map(u32::from).collect::<Vec<_>>())
}

fn fb(f: f32) -> isize {
    f.to_bits() as c_int as isize
}

/// What trap_BotFindMatch leaves in the match for a scripted answer: the
/// variables one after the other in the match string.
unsafe fn fill_match(m: *mut g::bot_match_t, ans: &Match) {
    let mut s = Vec::new();
    for i in 0..8 {
        // (offsets are signed chars: the variables that would not fit are not set)
        match ans.vars.get(i).cloned().flatten().filter(|v| s.len() + v.len() < 127) {
            Some(v) => {
                (*m).variables[i].offset = s.len() as c_char;
                (*m).variables[i].length = v.len() as c_int;
                s.extend_from_slice(v.as_bytes());
            }
            None => {
                (*m).variables[i].offset = -1;
                (*m).variables[i].length = 0;
            }
        }
    }
    (*m).string = [0; 256];
    for (i, b) in s.iter().enumerate() {
        (*m).string[i] = *b as c_char;
    }
    (*m).type_ = ans.ty;
    (*m).subtype = ans.sub;
}

unsafe extern "C" fn handler(args: *mut isize) -> isize {
    let a = std::slice::from_raw_parts(args, 16);
    let n = a[0] as c_int;
    with_engine(|e| {
        let salt = e.salt;
        let h = |v: &[u32]| hash(salt, v);
        match n {
            g::G_PRINT => e.log.push(format!("print {}", cstr(a[1]))),
            g::G_ERROR => {
                e.log.push(format!("error {}", cstr(a[1])));
                panic!("G_Error {}", cstr(a[1]));
            }
            g::G_CVAR_REGISTER | g::G_CVAR_UPDATE => {}
            g::G_CVAR_SET => {
                e.log.push(format!("cvar_set {} {}", cstr(a[1]), cstr(a[2])));
                e.cvars.insert(cstr(a[1]), cstr(a[2]));
            }
            g::G_CVAR_VARIABLE_INTEGER_VALUE => {
                let v = e.cvars.get(&cstr(a[1])).cloned().unwrap_or_default();
                let c = CString::new(v).unwrap();
                return libc_atoi(c.as_ptr()) as isize;
            }
            g::G_CVAR_VARIABLE_STRING_BUFFER => {
                let v = e.cvars.get(&cstr(a[1])).cloned().unwrap_or_default();
                put(a[2], a[3], &v);
            }
            g::G_SEND_CONSOLE_COMMAND => e.log.push(format!("console {} {}", a[1] as c_int, cstr(a[2]))),
            g::G_SEND_SERVER_COMMAND => e.log.push(format!("cmd {} {}", a[1] as c_int, cstr(a[2]))),
            g::G_SET_CONFIGSTRING => {
                let s = cstr(a[2]);
                e.log.push(format!("cs {} {s:?}", a[1] as c_int));
                e.cs.insert(a[1], s);
            }
            g::G_GET_CONFIGSTRING => {
                let s = e.cs.get(&a[1]).cloned().unwrap_or_default();
                put(a[2], a[3], &s);
            }
            g::G_GET_USERINFO => {
                e.log.push(format!("get_userinfo {}", a[1] as c_int));
                put(a[2], a[3], "\\name\\bot");
            }
            g::G_SET_USERINFO => e.log.push(format!("set_userinfo {} {}", a[1] as c_int, cstr(a[2]))),
            g::G_GET_SERVERINFO => put(a[1], a[2], &e.serverinfo.clone()),
            g::G_TRACE | g::G_TRACECAPSULE => {
                let (start, end) = (vec3(a[2]), vec3(a[5]));
                let (mins, maxs) = (vec3(a[3]), vec3(a[4]));
                e.log.push(format!(
                    "trace {:?} {:?} {:?} {:?} {} {}",
                    bits3(start),
                    bits3(mins),
                    bits3(maxs),
                    bits3(end),
                    a[6] as c_int,
                    a[7] as c_int
                ));
                let k = h(&[bits3(start)[0], bits3(start)[1], bits3(start)[2], bits3(end)[0], bits3(end)[2], a[6] as u32]);
                let t = a[1] as *mut g::trace_t;
                std::ptr::write_bytes(t, 0, 1);
                (*t).fraction = [1.0, 1.0, 0.5, 0.0][(k % 4) as usize];
                (*t).allsolid = (k % 13 == 0) as c_int;
                (*t).startsolid = (k % 7 == 0) as c_int;
                for i in 0..3 {
                    (*t).endpos[i] = start[i] + (end[i] - start[i]) * (*t).fraction;
                }
                (*t).plane.normal = [0.0, 0.0, 1.0];
                (*t).plane.dist = (k % 100) as f32;
                (*t).plane.type_ = 2;
                (*t).plane.signbits = (k % 8) as u8;
                (*t).surfaceFlags = (k >> 8) as c_int & 0xff;
                (*t).contents = (k >> 4) as c_int & 1;
                (*t).entityNum = [1022, 1023, (k >> 3) as c_int % 10, 1022][((k >> 6) % 4) as usize];
                if e.walls {
                    (*t).fraction = 0.5;
                    (*t).allsolid = 0;
                    (*t).startsolid = 0;
                    for i in 0..3 {
                        (*t).endpos[i] = start[i] + (end[i] - start[i]) * 0.5;
                    }
                    (*t).entityNum = 1022;
                }
            }
            g::G_POINT_CONTENTS => {
                let p = vec3(a[1]);
                let k = h(&[bits3(p)[0], bits3(p)[1], bits3(p)[2], a[2] as u32]);
                e.log.push(format!("contents {:?} {}", bits3(p), a[2] as c_int));
                return if e.dry { 0 } else { [0, 0, 0, 8, 16, 32, 1][(k % 7) as usize] };
            }
            g::BOTLIB_AAS_INITIALIZED => return 1,
            g::BOTLIB_AAS_TIME => return fb(123.5),
            g::BOTLIB_AAS_ENTITY_INFO => {
                let ent = a[1] as c_int;
                let k = h(&[ent as u32, 77]);
                let info = a[2] as *mut g::aas_entityinfo_t;
                std::ptr::write_bytes(info, 0, 1);
                let inuse = |n: c_int| (0..64).contains(&n) && e.inuse >> n & 1 != 0;
                (*info).valid = (k % 4 != 0 && inuse(ent)) as c_int;
                (*info).type_ = 1;
                (*info).flags = if k % 9 == 0 { 1 } else { 0 }; // EF_DEAD
                (*info).number = if k % 17 == 0 && inuse(ent + 1) { ent + 1 } else { ent };
                (*info).origin = [(k % 512) as f32, ((k >> 9) % 512) as f32, ((k >> 18) % 64) as f32];
                (*info).angles = [0.0, (k % 360) as f32, 0.0];
                (*info).lastvisorigin = (*info).origin;
                (*info).old_origin = (*info).origin;
                (*info).mins = [-15.0, -15.0, -24.0];
                (*info).maxs = [15.0, 15.0, 32.0];
                (*info).powerups = (k >> 5) as c_int & 0x3ff;
                (*info).weapon = (k % 11) as c_int;
                (*info).legsAnim = (k >> 7) as c_int & 63;
                (*info).torsoAnim = (k >> 11) as c_int & 63;
                (*info).ltime = 1.0;
                (*info).update_time = 0.1;
            }
            g::BOTLIB_AAS_POINT_AREA_NUM => {
                let p = vec3(a[1]);
                return (h(&[bits3(p)[0], bits3(p)[1], bits3(p)[2], 3]) % 5) as isize;
            }
            g::BOTLIB_AAS_POINT_REACHABILITY_AREA_INDEX | g::BOTLIB_AAS_AREA_REACHABILITY => {
                return (h(&[a[1] as u32, 5]) % 2) as isize;
            }
            g::BOTLIB_AAS_AREA_TRAVEL_TIME_TO_GOAL_AREA => {
                let p = vec3(a[2]);
                let t = h(&[a[1] as u32, bits3(p)[0], a[3] as u32, a[4] as u32]) % 700;
                e.log.push(format!("traveltime {} {} {} -> {t}", a[1], a[3], a[4]));
                return t as isize;
            }
            g::BOTLIB_AAS_PRESENCE_TYPE_BOUNDING_BOX => {
                let (mins, maxs) = (a[2] as *mut [f32; 3], a[3] as *mut [f32; 3]);
                *mins = [-15.0, -15.0, -24.0];
                *maxs = [15.0, 15.0, if a[1] == 4 { 16.0 } else { 32.0 }];
            }
            g::BOTLIB_AAS_AREA_INFO => {
                let info = a[2] as *mut g::aas_areainfo_t;
                std::ptr::write_bytes(info, 0, 1);
                (*info).flags = (h(&[a[1] as u32, 9]) % 30) as c_int;
                (*info).cluster = (h(&[a[1] as u32, 10]) % 4) as c_int;
                return 1;
            }
            g::BOTLIB_AAS_SWIMMING => return 0,
            g::BOTLIB_EA_SAY | g::BOTLIB_EA_SAY_TEAM | g::BOTLIB_EA_COMMAND => {
                e.log.push(format!("ea{} {} {}", n, a[1] as c_int, cstr(a[2])));
            }
            g::BOTLIB_EA_VIEW => {
                e.log.push(format!("ea_view {} {:?}", a[1] as c_int, bits3(vec3(a[2]))));
            }
            g::BOTLIB_EA_MOVE => e.log.push(format!("ea_move {} {:?} {:x}", a[1] as c_int, bits3(vec3(a[2])), a[3] as u32)),
            g::BOTLIB_EA_GET_INPUT => {
                let k = h(&[a[1] as u32, a[2] as u32, 31]);
                let bi = a[3] as *mut g::bot_input_t;
                std::ptr::write_bytes(bi, 0, 1);
                (*bi).thinktime = f32::from_bits(a[2] as u32);
                (*bi).dir = [((k % 200) as f32 - 100.0) / 100.0, ((k >> 8) % 200) as f32 / 200.0 - 0.5, [0.0, 0.5, -1.0][(k % 3) as usize]];
                (*bi).speed = (k % 401) as f32;
                (*bi).viewangles = [(k % 180) as f32 - 90.0, ((k >> 3) % 720) as f32 - 360.0, 0.0];
                (*bi).actionflags = (k >> 4) as c_int;
                (*bi).weapon = (k % 12) as c_int;
                e.log.push(format!("ea_getinput {} {:x}", a[1] as c_int, a[2] as u32));
            }
            g::BOTLIB_EA_ACTION | g::BOTLIB_EA_SELECT_WEAPON => e.log.push(format!("ea{} {} {}", n, a[1] as c_int, a[2] as c_int)),
            n if (g::BOTLIB_EA_SAY..=g::BOTLIB_EA_RESET_INPUT).contains(&n) => e.log.push(format!("ea{} {}", n, a[1] as c_int)),
            g::BOTLIB_AI_CHARACTERISTIC_BFLOAT => {
                let (min, max) = (f32::from_bits(a[3] as u32), f32::from_bits(a[4] as u32));
                let k = h(&[a[1] as u32, a[2] as u32, 41]) % 1001;
                return fb(min + (max - min) * (k as f32 / 1000.0));
            }
            g::BOTLIB_AI_CHARACTERISTIC_FLOAT => return fb((h(&[a[1] as u32, a[2] as u32, 43]) % 1001) as f32 / 1000.0),
            g::BOTLIB_AI_CHARACTERISTIC_BINTEGER => {
                let (min, max) = (a[3] as c_int, a[4] as c_int);
                return (min + (h(&[a[1] as u32, a[2] as u32, 47]) % (max - min + 1) as u32) as c_int) as isize;
            }
            g::BOTLIB_AI_CHARACTERISTIC_INTEGER => return (h(&[a[1] as u32, a[2] as u32, 53]) % 10) as isize,
            g::BOTLIB_AI_CHARACTERISTIC_STRING => put(a[3], a[4], &format!("char{}_{}", a[1] as c_int, a[2] as c_int)),
            g::BOTLIB_AI_INITIAL_CHAT => {
                let vars: Vec<String> = (4..12).map(|i| cstr(a[i])).collect();
                e.log.push(format!("initialchat {} {} {} {:?}", a[1] as c_int, cstr(a[2]), a[3] as c_int, vars));
            }
            g::BOTLIB_AI_NUM_INITIAL_CHATS => {
                return (h(&[a[1] as u32, hash_str(&cstr(a[2]))]) % 3) as isize;
            }
            g::BOTLIB_AI_ENTER_CHAT => {
                // the client the chat goes to is used for CHAT_TELL only
                let (to, sendto) = (a[2] as c_int, a[3] as c_int);
                e.log.push(format!("enterchat {} {} {sendto}", a[1] as c_int, if sendto == 2 { to } else { 0 }));
            }
            g::BOTLIB_AI_QUEUE_CONSOLE_MESSAGE => e.log.push(format!("queue {} {} {}", a[1] as c_int, a[2] as c_int, cstr(a[3]))),
            g::BOTLIB_AI_FIND_MATCH => {
                e.log.push(format!("findmatch {:?} {:x}", cstr(a[1]), a[3]));
                let m = a[2] as *mut g::bot_match_t;
                let ctx = a[3] as c_int;
                let Some(Some(ans)) = e.matches.get_mut(&ctx).and_then(|q| q.pop_front()) else {
                    return 0;
                };
                fill_match(m, &ans);
                return 1;
            }
            g::BOTLIB_AI_MATCH_VARIABLE => {
                // the botlib's BotMatchVariable
                let m = a[1] as *mut g::bot_match_t;
                let var = a[2] as c_int;
                let (buf, mut size) = (a[3] as *mut c_char, a[4] as c_int);
                if !(0..8).contains(&var) {
                    *buf = 0;
                } else if (*m).variables[var as usize].offset >= 0 {
                    let v = (*m).variables[var as usize];
                    if v.length < size {
                        size = v.length + 1;
                    }
                    let src = (*m).string.as_ptr().add(v.offset as usize);
                    let mut i = 0;
                    while i < size - 1 && *src.add(i as usize) != 0 {
                        *buf.add(i as usize) = *src.add(i as usize);
                        i += 1;
                    }
                    while i < size - 1 {
                        *buf.add(i as usize) = 0;
                        i += 1;
                    }
                    *buf.add(size as usize - 1) = 0;
                } else {
                    *buf = 0;
                }
            }
            g::BOTLIB_AI_GET_LEVEL_ITEM_GOAL => {
                let name = cstr(a[2]);
                let index = a[1] as c_int;
                let hn = hash_str(&name);
                // 0 to 2 items of each name, numbered from the name
                let count = h(&[hn, 59]) % 3;
                let nums: Vec<c_int> = (0..count).map(|j| 1 + ((hn % 50) * 3 + j) as c_int).collect();
                let next = if index < 0 { nums.first() } else { nums.iter().skip_while(|&&x| x != index).nth(1) };
                let Some(&num) = next else {
                    return -1;
                };
                let k = h(&[num as u32, 61]);
                let goal = a[3] as *mut g::bot_goal_t;
                (*goal).areanum = (k % 6) as c_int;
                (*goal).origin = [(k % 1000) as f32, ((k >> 10) % 1000) as f32, ((k >> 20) % 100) as f32];
                (*goal).entitynum = 64 + (k % 100) as c_int;
                (*goal).mins = [-15.0, -15.0, -15.0];
                (*goal).maxs = [15.0, 15.0, 15.0];
                (*goal).number = num;
                (*goal).flags = 1 | if k % 4 == 0 { 4 } else { 0 }; // GFL_ITEM, GFL_DROPPED
                (*goal).iteminfo = (k % 30) as c_int;
                e.items.insert(num, name);
                return num as isize;
            }
            g::BOTLIB_AI_GOAL_NAME => {
                let s = e.items.get(&(a[1] as c_int)).cloned().unwrap_or_default();
                put(a[2], a[3], &s);
            }
            g::BOTLIB_AI_GET_TOP_GOAL => {
                // goal state handles: odd ones have a goal. The goal is
                // filled either way: BotSetInfoConfigString reads it
                // whatever the answer (uninitialised in the C).
                let goal = a[2] as *mut g::bot_goal_t;
                std::ptr::write_bytes(goal, 0, 1);
                (*goal).number = 1 + (h(&[a[1] as u32, 67]) % 150) as c_int;
                return (a[1] % 2 == 1) as isize;
            }
            g::BOTLIB_AAS_TRACE_AREAS => {
                e.log.push(format!("traceareas {:?} {:?} {}", bits3(vec3(a[1])), bits3(vec3(a[2])), a[5] as c_int));
            }
            g::BOTLIB_AAS_POINT_CONTENTS => e.log.push(format!("aascontents {:?}", bits3(vec3(a[1])))),
            // the arguments of the others may be pointers or left-over
            // registers: only the number
            _ => e.log.push(format!("syscall {n}")),
        }
        0
    })
}

extern "C" {
    fn srand(seed: u32);
    #[link_name = "atoi"]
    fn libc_atoi(s: *const c_char) -> c_int;
    fn dladdr(addr: *const c_void, info: *mut DlInfo) -> c_int;
}

fn take_log() -> Vec<String> {
    with_engine(|e| std::mem::take(&mut e.log))
}

// ---- the two modules ------------------------------------------------------

#[repr(C)]
struct DlInfo {
    dli_fname: *const c_char,
    dli_fbase: *mut c_void,
    dli_sname: *const c_char,
    dli_saddr: *mut c_void,
}

/// st_value of a symbol in the ELF64 .symtab of the file
fn elf_symbol(file: &[u8], name: &str) -> Option<u64> {
    let u16_ = |o: usize| u16::from_le_bytes(file[o..o + 2].try_into().unwrap()) as usize;
    let u32_ = |o: usize| u32::from_le_bytes(file[o..o + 4].try_into().unwrap()) as usize;
    let u64_ = |o: usize| u64::from_le_bytes(file[o..o + 8].try_into().unwrap());
    let shoff = u64_(0x28) as usize;
    let shentsize = u16_(0x3a);
    let shnum = u16_(0x3c);
    let sh = |i: usize| shoff + i * shentsize;
    for i in 0..shnum {
        if u32_(sh(i) + 4) != 2 {
            continue; // SHT_SYMTAB
        }
        let off = u64_(sh(i) + 0x18) as usize;
        let size = u64_(sh(i) + 0x20) as usize;
        let strtab = u64_(sh(u32_(sh(i) + 0x28)) + 0x18) as usize;
        for s in (off..off + size).step_by(24) {
            let n = strtab + u32_(s);
            let end = n + file[n..].iter().position(|&c| c == 0).unwrap();
            if &file[n..end] == name.as_bytes() && u16_(s + 6) != 0 {
                return Some(u64_(s + 8));
            }
        }
    }
    None
}

struct Mod {
    m: Module,
    file: Vec<u8>,
    base: usize,
    name: &'static str,
    /// gclient_t[64] of this module's g_entities (allocated by the test)
    clients: usize,
}
unsafe impl Send for Mod {}
unsafe impl Sync for Mod {}

impl Mod {
    fn new(path: std::path::PathBuf, name: &'static str, client_size: usize) -> Mod {
        let m = Module::load(path.clone());
        unsafe {
            let entry: unsafe extern "C" fn(unsafe extern "C" fn(isize, ...) -> isize) = m.func("dllEntry");
            entry(q3rg_syscall);
            let mut info: DlInfo = std::mem::zeroed();
            assert!(dladdr(m.sym("vmMain"), &mut info) != 0);
            let clients = Box::leak(vec![0u8; client_size * 64 + 64].into_boxed_slice()).as_mut_ptr() as usize;
            let clients = (clients + 15) & !15;
            Mod { file: std::fs::read(&path).unwrap(), base: info.dli_fbase as usize, m, name, clients }
        }
    }

    /// An exported symbol, or one of the module file's symbol table.
    fn sym<T>(&self, name: &str) -> *mut T {
        let p = self.m.sym_opt(name);
        if !p.is_null() {
            return p as *mut T;
        }
        let v = elf_symbol(&self.file, name).unwrap_or_else(|| panic!("{}: no symbol {name}", self.name));
        (self.base + v as usize) as *mut T
    }

    unsafe fn f<F: Copy>(&self, name: &str) -> F {
        assert_eq!(std::mem::size_of::<F>(), 8);
        let p: *mut c_void = self.sym(name);
        std::mem::transmute_copy(&p)
    }

    unsafe fn int(&self, name: &str) -> *mut c_int {
        self.sym(name)
    }

    unsafe fn cvar(&self, name: &str) -> *mut g::vmCvar_t {
        self.sym(name)
    }
}

struct Pair {
    c: Mod,
    r: Mod,
}

fn pair(mp: bool) -> &'static Pair {
    static B: OnceLock<Pair> = OnceLock::new();
    static M: OnceLock<Pair> = OnceLock::new();
    let cell = if mp { &M } else { &B };
    cell.get_or_init(|| {
        unsafe { q3rg_set_handler(handler) };
        let cs = if mp { std::mem::size_of::<q3game_mp::gclient_t>() } else { std::mem::size_of::<g::gclient_t>() };
        Pair {
            c: Mod::new(c_module_path(mp), if mp { "C mp" } else { "C" }, cs),
            r: Mod::new(rust_module_path(mp), if mp { "Rust mp" } else { "Rust" }, cs),
        }
    })
}

/// `cases` cases, times AI_UNITS_SCALE if set.
fn config(cases: u32) -> ProptestConfig {
    let scale = std::env::var("AI_UNITS_SCALE").ok().and_then(|s| s.parse().ok()).unwrap_or(1);
    ProptestConfig { cases: cases * scale, failure_persistence: None, ..ProptestConfig::default() }
}

/// Leaked C strings: the same pointers are handed to both modules.
fn leak(s: &str) -> *mut c_char {
    CString::new(s).unwrap().into_raw()
}

unsafe fn opt_str(p: *const c_char) -> Option<String> {
    (!p.is_null()).then(|| CStr::from_ptr(p).to_string_lossy().into_owned())
}

// ---- the world and the bot ------------------------------------------------

/// few names, so that names in messages are often those of players
const NAMES: &[&str] = &["Sarge", "^1Anarki", "Major^7", "Visor", "Sar", "A^3very^7 long name for a player", "[Bot] Orbb", "Tank Jr"];
const ITEMS: &[&str] = &[
    "Shotgun", "Railgun", "Red Flag", "Blue Flag", "Quad Damage", "Heavy Armor", "Rocket Launcher", "Armor",
    "Mega Health", "Nailgun", "Red Obelisk", "Plasmagun",
];

#[derive(Debug, Clone)]
struct Player {
    present: bool,
    name: String,
    team: c_int,
    score: c_int,
    inuse: bool,
    lasthurt_client: c_int,
    lasthurt_mod: c_int,
}

fn player() -> impl Strategy<Value = Player> {
    (any::<u8>(), prop::sample::select(NAMES), 0..4, -5..30, any::<bool>(), -1..9, 0..30).prop_map(
        |(p, name, team, score, inuse, lasthurt_client, lasthurt_mod)| Player {
            present: p % 6 != 0,
            name: name.to_string(),
            team,
            score,
            // a player with a config string is in use: BotAI_GetClientState
            // of a client not in use leaves the player state uninitialised
            // in the C
            inuse: inuse || p % 6 != 0,
            lasthurt_client,
            lasthurt_mod,
        },
    )
}

#[derive(Debug, Clone)]
struct World {
    gametype: c_int,
    players: Vec<Player>,
    nochat: bool,
    fastchat: bool,
    challenge: bool,
    flags: [c_int; 3],
    obelisks: [c_int; 3],
    floattime: f32,
    walls: bool,
    dry: bool,
    salt: u32,
    seed: u32,
    mapname: &'static str,
}

fn world(mp: bool) -> impl Strategy<Value = World> {
    (
        if mp { 0..8 } else { 0..5 },
        prop::collection::vec(player(), 8),
        (any::<u8>(), any::<bool>()),
        [0..3, 0..3, 0..3],
        [0..3, 0..3, 0..3],
        (prop_oneof![1 => Just(0.0f32), 4 => 10.0f32..500.0], any::<bool>()),
        any::<u32>(),
        any::<u32>(),
        prop::sample::select(&["q3dm17", "q3ctf1", "mpteam1", "a_very_long_map_name_for_bots_to_say_out_loud"][..]),
    )
        .prop_map(|(gametype, players, (chat, challenge), flags, obelisks, (floattime, walls), salt, seed, mapname)| World {
            gametype,
            players,
            nochat: chat % 5 == 0,
            fastchat: chat % 3 == 0,
            challenge,
            flags,
            obelisks,
            floattime,
            walls,
            dry: false,
            salt,
            seed,
            mapname,
        })
}

#[derive(Debug, Clone)]
struct Bot {
    client: c_int,
    enemy: c_int,
    ltgtype: c_int,
    teammate: c_int,
    leader: &'static str,
    subteam: &'static str,
    lastkilledby: c_int,
    lastkilledplayer: c_int,
    botdeathtype: c_int,
    enemydeathtype: c_int,
    botsuicide: bool,
    lastchat_time: f32,
    thinktime: f32,
    powerups: u8,
    origin: [f32; 3],
    viewangles: [f32; 3],
    ideal: [f32; 3],
    speed: [f32; 3],
    delta: [c_int; 3],
    pm_type: c_int,
    character: c_int,
    cs: c_int,
    gs: c_int,
    goal_number: c_int,
    goal_entity: c_int,
    areanum: c_int,
    checkpoints: Vec<&'static str>,
    ordered: bool,
    flagstatus: [c_int; 2],
}

fn angle() -> impl Strategy<Value = f32> {
    prop_oneof![4 => -720.0f32..720.0, 1 => prop::sample::select(&[0.0f32, 180.0, -180.0, 360.0, 90.0, 270.0][..])]
}

/// A bot state. Its enemy is a client: the chats read g_entities[bs->enemy]
/// (they are called while the bot fights one).
fn bot() -> impl Strategy<Value = Bot> {
    (
        (0..8, 0..9, 0..16, 0..9, prop::sample::select(NAMES), prop::sample::select(&["", "alpha", "Sarge", "bravo team"][..])),
        (-1..10, 0..9, 0..30, 0..30, any::<bool>(), prop_oneof![Just(0.0f32), -100.0f32..500.0], prop_oneof![Just(0.1f32), 0.0f32..0.5]),
        (any::<u8>(), [-500.0f32..500.0, -500.0f32..500.0, -100.0f32..100.0], [angle(), angle(), angle()], [angle(), angle(), angle()]),
        ([-400.0f32..400.0, -400.0f32..400.0, -10.0f32..10.0], [-70000..70000, -70000..70000, -70000..70000], 0..6, 1..5, 1..5, 1..5),
        (0..200, 0..64, 0..6, prop::collection::vec(prop::sample::select(ITEMS), 0..3), any::<bool>(), [0..2, 0..2]),
    )
        .prop_map(
            |(
                (client, enemy, ltgtype, teammate, leader, subteam),
                (lastkilledby, lastkilledplayer, botdeathtype, enemydeathtype, botsuicide, lastchat_time, thinktime),
                (powerups, origin, viewangles, ideal),
                (speed, delta, pm_type, character, cs, gs),
                (goal_number, goal_entity, areanum, checkpoints, ordered, flagstatus),
            )| Bot {
                client,
                enemy,
                ltgtype,
                teammate,
                leader,
                subteam,
                lastkilledby,
                lastkilledplayer,
                botdeathtype,
                enemydeathtype,
                botsuicide,
                lastchat_time,
                thinktime,
                powerups,
                origin,
                viewangles,
                ideal,
                speed,
                delta,
                pm_type,
                character,
                cs,
                gs,
                goal_number,
                goal_entity,
                areanum,
                checkpoints,
                ordered,
                flagstatus,
            },
        )
}

const MTCONTEXT_MESSAGE: c_int = 2 | 4 | 256; // MISC, INITIALTEAMCHAT, CTF
const MTCONTEXT_TIME: c_int = 8;
const MTCONTEXT_TEAMMATE: c_int = 16;
const MTCONTEXT_ADDRESSEE: c_int = 32;
const MTCONTEXT_PATROLKEYAREA: c_int = 64;
const MTCONTEXT_REPLYCHAT: c_int = 128;

fn match_ty() -> impl Strategy<Value = c_int> {
    prop_oneof![
        8 => 1..34,
        1 => 100..110,
        1 => Just(200), 1 => Just(202), 1 => Just(300), 1 => Just(0),
    ]
}

/// a match subtype: ST_* bits
fn subtype() -> impl Strategy<Value = c_int> {
    prop_oneof![
        3 => prop::sample::subsequence(&[1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 1024, 2048, 4096, 8192, 16384, 32768][..], 0..4)
            .prop_map(|v| v.iter().sum::<c_int>()),
        1 => any::<u16>().prop_map(|x| x as c_int),
        1 => Just(65535),
    ]
}

fn var_from(pool: &'static [&'static str]) -> impl Strategy<Value = Option<String>> {
    prop_oneof![1 => Just(None), 6 => prop::sample::select(pool).prop_map(|s| Some(s.to_string()))]
}

const MISC: &[&str] = &["red", "blue", "5", "10", "1.5", "-3", "100 200 30", "12 -40 5.5", "", "me", "everyone", "Sarge and Visor"];
const NUMBERS: &[&str] = &["5", "10", "1.5", "-3", "0", "", "2 minutes"];

fn match_var() -> impl Strategy<Value = Option<String>> {
    prop_oneof![3 => var_from(NAMES), 2 => var_from(ITEMS), 1 => var_from(MISC)]
}

/// the 8 match variables (each may be unset)
fn vars(var: impl Strategy<Value = Option<String>>) -> impl Strategy<Value = Vec<Option<String>>> {
    prop::collection::vec(var, 8)
}

/// a scripted trap_BotFindMatch answer for the context (or no match)
fn a_match(ctx: c_int) -> BoxedStrategy<(c_int, Option<Match>)> {
    let m = |ty: BoxedStrategy<c_int>, sub: BoxedStrategy<c_int>, vs: BoxedStrategy<Vec<Option<String>>>| {
        prop_oneof![1 => Just(None), 6 => (ty, sub, vs).prop_map(|(ty, sub, vars)| Some(Match { ty, sub, vars }))]
            .prop_map(move |a| (ctx, a))
            .boxed()
    };
    match ctx {
        MTCONTEXT_TIME => m((105..110).boxed(), Just(0).boxed(), vars(var_from(NUMBERS)).boxed()),
        MTCONTEXT_TEAMMATE => m(prop_oneof![Just(100), Just(103), 1..34].boxed(), subtype().boxed(), vars(match_var()).boxed()),
        MTCONTEXT_ADDRESSEE => m(prop_oneof![Just(101), Just(102), Just(103), Just(100)].boxed(), subtype().boxed(), vars(var_from(NAMES)).boxed()),
        MTCONTEXT_PATROLKEYAREA => m(
            Just(104).boxed(),
            prop::sample::select(&[0, 256, 512, 1024, 256 | 512, 256 | 1024][..]).boxed(),
            vars(prop_oneof![3 => var_from(ITEMS), 1 => var_from(MISC)]).boxed(),
        ),
        MTCONTEXT_REPLYCHAT => m(prop_oneof![Just(200), Just(201), Just(202)].boxed(), Just(0).boxed(), vars(match_var()).boxed()),
        _ => m(match_ty().boxed(), subtype().boxed(), vars(match_var()).boxed()),
    }
}

/// the answers for the inner matches of a message
fn inner_matches() -> impl Strategy<Value = Vec<(c_int, Option<Match>)>> {
    prop::collection::vec(
        prop::sample::select(&[MTCONTEXT_TIME, MTCONTEXT_TEAMMATE, MTCONTEXT_ADDRESSEE, MTCONTEXT_PATROLKEYAREA, MTCONTEXT_REPLYCHAT][..])
            .prop_flat_map(a_match),
        0..16,
    )
}

/// What a module's globals and g_entities hold for the world.
unsafe fn set_world<GC>(m: &Mod, w: &World, mp: bool, client_ptr: impl Fn(usize) -> *mut GC, set_client: impl Fn(*mut GC, &Player)) {
    *m.int("gametype") = w.gametype;
    *m.int("maxclients") = 8;
    (*m.cvar("bot_nochat")).integer = w.nochat as c_int;
    (*m.cvar("bot_fastchat")).integer = w.fastchat as c_int;
    (*m.cvar("bot_challenge")).integer = w.challenge as c_int;
    (*m.cvar("bot_developer")).integer = 0;
    *m.sym::<f32>("floattime") = w.floattime;
    (*m.sym::<g::bot_goal_t>("ctf_redflag")).areanum = w.flags[0];
    (*m.sym::<g::bot_goal_t>("ctf_blueflag")).areanum = w.flags[1];
    if mp {
        (*m.sym::<g::bot_goal_t>("ctf_neutralflag")).areanum = w.flags[2];
        (*m.sym::<g::bot_goal_t>("redobelisk")).areanum = w.obelisks[0];
        (*m.sym::<g::bot_goal_t>("blueobelisk")).areanum = w.obelisks[1];
        (*m.sym::<g::bot_goal_t>("neutralobelisk")).areanum = w.obelisks[2];
    }
    std::ptr::write_bytes(m.sym::<c_int>("notleader"), 0, 64);
    for (i, p) in w.players.iter().enumerate() {
        set_client(client_ptr(i), p);
    }
    let init: unsafe extern "C" fn() = m.f("BotInitWaypoints");
    init();
}

fn set_engine(w: &World) {
    with_engine(|e| {
        e.log.clear();
        e.matches.clear();
        e.salt = w.salt;
        e.walls = w.walls;
        e.dry = w.dry;
        e.cs.clear();
        e.inuse = w.players.iter().enumerate().map(|(i, p)| (p.inuse as u64) << i).sum();
        for (i, p) in w.players.iter().enumerate() {
            if p.present {
                e.cs.insert(544 + i as isize, format!("n\\{}\\t\\{}\\model\\sarge", p.name, p.team));
            }
        }
        e.cvars.clear();
        e.cvars.insert("sv_maxclients".into(), "8".into());
        e.serverinfo = format!("\\mapname\\{}\\g_gametype\\{}", w.mapname, w.gametype);
    });
}

/// A bot state for the module: the waypoints are the module's own.
unsafe fn make_bot(m: &Mod, b: &Bot) -> Box<g::bot_state_t> {
    let mut bs: Box<g::bot_state_t> = Box::new(std::mem::zeroed());
    bs.inuse = 1;
    bs.client = b.client;
    bs.entitynum = b.client;
    bs.enemy = b.enemy;
    bs.ltgtype = b.ltgtype;
    bs.teammate = b.teammate;
    for (i, c) in b.leader.bytes().take(31).enumerate() {
        bs.teamleader[i] = c as c_char;
    }
    for (i, c) in b.subteam.bytes().take(31).enumerate() {
        bs.subteam[i] = c as c_char;
    }
    bs.lastkilledby = b.lastkilledby;
    bs.lastkilledplayer = b.lastkilledplayer;
    bs.botdeathtype = b.botdeathtype;
    bs.enemydeathtype = b.enemydeathtype;
    bs.botsuicide = b.botsuicide as c_int;
    bs.lastchat_time = b.lastchat_time;
    bs.thinktime = b.thinktime;
    if b.powerups % 4 == 0 {
        // quad, haste, invisibility, regen, flight
        for (k, inv) in [35, 37, 38, 39, 40].iter().enumerate() {
            bs.inventory[*inv] = ((b.powerups >> (k + 2)) & 1) as c_int * ((b.powerups >> 5) as c_int % 3);
        }
    }
    // the flags and the cubes
    bs.inventory[45] = (b.powerups % 5 == 1) as c_int;
    bs.inventory[46] = (b.powerups % 5 == 2) as c_int;
    bs.inventory[47] = (b.powerups % 5 == 3) as c_int;
    bs.inventory[48] = (b.powerups % 7) as c_int;
    bs.inventory[49] = (b.powerups % 5) as c_int;
    bs.origin = b.origin;
    bs.eye = [b.origin[0], b.origin[1], b.origin[2] + 26.0];
    bs.cur_ps.origin = b.origin;
    bs.viewangles = b.viewangles;
    bs.ideal_viewangles = b.ideal;
    bs.viewanglespeed = b.speed;
    bs.cur_ps.delta_angles = b.delta;
    bs.cur_ps.pm_type = b.pm_type;
    bs.cur_ps.clientNum = b.client;
    bs.cur_ps.persistant[0] = b.goal_number % 13;
    bs.character = b.character;
    bs.cs = b.cs;
    bs.gs = b.gs;
    bs.ms = 1;
    bs.ws = 1;
    bs.teamgoal.number = b.goal_number;
    bs.teamgoal.entitynum = b.goal_entity;
    bs.teamgoal.areanum = b.areanum;
    bs.areanum = b.areanum;
    bs.ordered = b.ordered as c_int;
    bs.redflagstatus = b.flagstatus[0];
    bs.blueflagstatus = b.flagstatus[1];
    bs.flagcarrier = -1;
    bs.formation_dist = 100.0;
    bs.ltime = 50.0;
    let create: unsafe extern "C" fn(*mut c_char, *mut f32, c_int) -> *mut g::bot_waypoint_t = m.f("BotCreateWayPoint");
    for (i, name) in b.checkpoints.iter().enumerate() {
        let mut o = [i as f32 * 100.0, 50.0, 0.0];
        let cp = create(leak(name), o.as_mut_ptr(), i as c_int + 1);
        (*cp).next = bs.checkpoints;
        if !bs.checkpoints.is_null() {
            (*bs.checkpoints).prev = cp;
        }
        bs.checkpoints = cp;
    }
    bs
}

/// The waypoints of a list, by content.
unsafe fn waypoints(mut wp: *mut g::bot_waypoint_t) -> Vec<(String, [u32; 3], c_int, bool)> {
    let mut v = Vec::new();
    let mut n = 0;
    while !wp.is_null() && n < 200 {
        let w = &*wp;
        v.push((CStr::from_ptr(w.name.as_ptr()).to_string_lossy().into_owned(), bits3(w.goal.origin), w.goal.areanum, !w.prev.is_null()));
        wp = w.next;
        n += 1;
    }
    v
}

/// The bot state with its pointers replaced by what they point to.
#[derive(Debug, PartialEq)]
struct BotView {
    bytes: Vec<u8>,
    checkpoints: Vec<(String, [u32; 3], c_int, bool)>,
    patrolpoints: Vec<(String, [u32; 3], c_int, bool)>,
    curpatrol: Option<String>,
}

unsafe fn bot_view(bs: &g::bot_state_t) -> BotView {
    let mut c = *bs;
    let checkpoints = waypoints(c.checkpoints);
    let patrolpoints = waypoints(c.patrolpoints);
    let curpatrol = (!c.curpatrolpoint.is_null()).then(|| CStr::from_ptr((*c.curpatrolpoint).name.as_ptr()).to_string_lossy().into_owned());
    c.checkpoints = std::ptr::null_mut();
    c.patrolpoints = std::ptr::null_mut();
    c.curpatrolpoint = std::ptr::null_mut();
    c.activatestack = std::ptr::null_mut();
    let bytes = std::slice::from_raw_parts(&c as *const _ as *const u8, std::mem::size_of::<g::bot_state_t>()).to_vec();
    BotView { bytes, checkpoints, patrolpoints, curpatrol }
}

/// The first differing byte offsets of two views, for the message.
fn diff_offsets(a: &[u8], b: &[u8]) -> Vec<usize> {
    a.iter().zip(b).enumerate().filter(|(_, (x, y))| x != y).map(|(i, _)| i).take(12).collect()
}

/// What a call did in one module.
#[derive(Debug, PartialEq)]
struct Outcome {
    ret: String,
    log: Vec<String>,
    notleader: Vec<c_int>,
}

macro_rules! suite {
    ($name:ident, $mp:expr, $gm:ident) => {
        mod $name {
            use super::*;
            use $gm as gm;

            unsafe fn prepare(m: &Mod, w: &World) {
                let ents = m.sym::<gm::gentity_t>("g_entities");
                let clients = m.clients as *mut gm::gclient_t;
                std::ptr::write_bytes(clients, 0, 64);
                for i in 0..64 {
                    (*ents.add(i)).client = clients.add(i);
                    (*ents.add(i)).inuse = 0;
                }
                set_world(m, w, $mp, |i| ents.add(i), |e, p| {
                    (*e).inuse = p.inuse as c_int;
                    let c = (*e).client;
                    (*c).lasthurt_client = p.lasthurt_client;
                    (*c).lasthurt_mod = p.lasthurt_mod;
                    (*c).ps.persistant[0] = p.score;
                    (*c).ps.clientNum = 0;
                    (*c).pers.connected = 2;
                });
            }

            /// Runs f on a fresh bot state in each module (C first) with the
            /// same world, matches and rand seed; compares the outcomes and
            /// the bot states.
            fn run(w: &World, b: &Bot, matches: &[(c_int, Option<Match>)], f: &dyn Fn(&Mod, *mut g::bot_state_t) -> String) {
                let p = pair($mp);
                let mut outs = Vec::new();
                let mut views = Vec::new();
                for m in [&p.c, &p.r] {
                    set_engine(w);
                    with_engine(|e| {
                        for (ctx, a) in matches {
                            e.matches.entry(*ctx).or_default().push_back(a.clone());
                        }
                    });
                    unsafe {
                        prepare(m, w);
                        let mut bs = make_bot(m, b);
                        take_log();
                        srand(w.seed);
                        let ret = f(m, &mut *bs);
                        let nl = std::slice::from_raw_parts(m.sym::<c_int>("notleader"), 64).to_vec();
                        outs.push(Outcome { ret, log: take_log(), notleader: nl });
                        views.push(bot_view(&bs));
                    }
                }
                if outs[0] != outs[1] {
                    let (c, r) = (&outs[0], &outs[1]);
                    let i = c.log.iter().zip(&r.log).position(|(x, y)| x != y).unwrap_or(c.log.len().min(r.log.len()));
                    eprintln!("C log up to there:");
                    for l in &c.log[..(i + 1).min(c.log.len())] {
                        eprintln!("  {l}");
                    }
                    panic!(
                        "outcomes differ: ret {:?} / {:?}\nfirst log difference at {i}:\nC:    {:?}\nRust: {:?}\nnotleader equal: {}",
                        c.ret,
                        r.ret,
                        &c.log[i.min(c.log.len())..(i + 3).min(c.log.len())],
                        &r.log[i.min(r.log.len())..(i + 3).min(r.log.len())],
                        c.notleader == r.notleader
                    );
                }
                assert!(
                    views[0] == views[1],
                    "bot states differ at bytes {:?}; waypoints C {:?} / Rust {:?}, patrol C {:?} / Rust {:?}",
                    diff_offsets(&views[0].bytes, &views[1].bytes),
                    views[0].checkpoints,
                    views[1].checkpoints,
                    views[0].patrolpoints,
                    views[1].patrolpoints
                );
            }

            type BsFn = unsafe extern "C" fn(*mut g::bot_state_t) -> c_int;
            type StrFn = unsafe extern "C" fn() -> *mut c_char;

            const CHATS: &[&str] = &[
                "BotChat_EnterGame",
                "BotChat_ExitGame",
                "BotChat_StartLevel",
                "BotChat_EndLevel",
                "BotChat_HitTalking",
                "BotChat_HitNoDeath",
                "BotChat_HitNoKill",
                "BotChat_Death",
                "BotChat_Kill",
                "BotChat_EnemySuicide",
                "BotChat_Random",
                "BotValidChatPosition",
                "BotVisibleEnemies",
                "BotIsFirstInRankings",
                "BotIsLastInRankings",
                "BotTeamLeader",
                "NumPlayersOnSameTeam",
            ];

            proptest! {
                #![proptest_config(config(1500))]

                /// The chats and their helpers.
                #[test]
                fn chats(w in world($mp), b in bot(), which in 0..CHATS.len(), friendly in any::<bool>()) {
                    let _s = serial();
                    let (mut w, mut b) = (w, b);
                    if friendly {
                        // a world where the bot may chat: past the gates
                        // to the chats themselves
                        w.nochat = false;
                        w.floattime = w.floattime.max(100.0);
                        w.walls = true;
                        w.dry = true;
                        b.lastchat_time = 0.0;
                        b.powerups |= 1; // no powerups
                        b.pm_type = 0;
                    }
                    run(&w, &b, &[], &|m, bs| unsafe {
                        let f: BsFn = m.f(CHATS[which]);
                        format!("{}", f(bs))
                    });
                }

                /// The string helpers (static buffers), BotChatTime,
                /// BotChatTest, the info config strings, the reports.
                #[test]
                fn chat_helpers(w in world($mp), b in bot(), which in 0..14usize, arg in -2..32i32, name in prop::sample::select(NAMES)) {
                    let _s = serial();
                    run(&w, &b, &[], &|m, bs| unsafe {
                        match which {
                            0 => opt_str(m.f::<StrFn>("BotFirstClientInRankings")()).unwrap(),
                            1 => opt_str(m.f::<StrFn>("BotLastClientInRankings")()).unwrap(),
                            2 => opt_str(m.f::<unsafe extern "C" fn(*mut g::bot_state_t) -> *mut c_char>("BotRandomOpponentName")(bs)).unwrap(),
                            3 => opt_str(m.f::<StrFn>("BotMapTitle")()).unwrap(),
                            4 => opt_str(m.f::<StrFn>("BotRandomWeaponName")()).unwrap(),
                            5 => opt_str(m.f::<unsafe extern "C" fn(c_int) -> *mut c_char>("BotWeaponNameForMeansOfDeath")(arg)).unwrap(),
                            6 => format!("{}", m.f::<unsafe extern "C" fn() -> c_int>("BotNumActivePlayers")()),
                            7 => format!("{:x}", m.f::<unsafe extern "C" fn(*mut g::bot_state_t) -> f32>("BotChatTime")(bs).to_bits()),
                            8 => { m.f::<unsafe extern "C" fn(*mut g::bot_state_t)>("BotChatTest")(bs); String::new() }
                            9 => { m.f::<unsafe extern "C" fn(*mut g::bot_state_t)>("BotSetInfoConfigString")(bs); String::new() }
                            10 => { m.f::<unsafe extern "C" fn(*mut g::bot_state_t)>("BotReportStatus")(bs); String::new() }
                            11 => {
                                // BotTeamplayReport and BotUpdateInfoConfigStrings
                                // go through botstates: this bot and its copies
                                let states = m.sym::<*mut g::bot_state_t>("botstates");
                                for i in 0..64 { *states.add(i) = std::ptr::null_mut(); }
                                for i in 0..8 { if (arg >> (i % 5)) & 1 != 0 { *states.add(i) = bs; } }
                                *states.add((*bs).client as usize) = bs;
                                m.f::<unsafe extern "C" fn()>("BotTeamplayReport")();
                                m.f::<unsafe extern "C" fn()>("BotUpdateInfoConfigStrings")();
                                let tl = format!("{}", m.f::<BsFn>("BotTeamLeader")(bs));
                                for i in 0..64 { *states.add(i) = std::ptr::null_mut(); }
                                tl
                            }
                            12 => {
                                let n = leak(name);
                                format!("{} {}", m.f::<unsafe extern "C" fn(*mut c_char) -> c_int>("FindClientByName")(n),
                                    m.f::<unsafe extern "C" fn(*mut g::bot_state_t, *mut c_char) -> c_int>("FindEnemyByName")(bs, n))
                            }
                            _ => {
                                // the session data, written and read back
                                (*bs).lastgoal_decisionmaker = arg;
                                (*bs).lastgoal_ltgtype = arg * 3;
                                (*bs).lastgoal_teamgoal.origin = [arg as f32 * 1.25, -7.5, 1e7];
                                (*bs).lastgoal_teamgoal.maxs = [0.1, 1.0 / 3.0, -0.0];
                                m.f::<unsafe extern "C" fn(*mut g::bot_state_t)>("BotWriteSessionData")(bs);
                                let mut other: Box<g::bot_state_t> = Box::new(std::mem::zeroed());
                                other.client = (*bs).client;
                                m.f::<unsafe extern "C" fn(*mut g::bot_state_t)>("BotReadSessionData")(&mut *other);
                                format!("{:?} {:?} {:?}", other.lastgoal_teamgoal.origin, other.lastgoal_teamgoal.maxs, other.lastgoal_ltgtype)
                            }
                        }
                    });
                }

                /// BotChangeViewAngles and BotUpdateInput.
                #[test]
                fn view(w in world($mp), b in bot(), time in 0..100000i32, elapsed in 0..200i32, input in any::<bool>()) {
                    let _s = serial();
                    run(&w, &b, &[], &|m, bs| unsafe {
                        if input {
                            m.f::<unsafe extern "C" fn(*mut g::bot_state_t, c_int, c_int)>("BotUpdateInput")(bs, time, elapsed);
                            let u = (*bs).lastucmd;
                            format!("{} {:?} {} {} {} {} {}", u.serverTime, u.angles, u.buttons, u.weapon, u.forwardmove, u.rightmove, u.upmove)
                        } else {
                            m.f::<unsafe extern "C" fn(*mut g::bot_state_t, f32)>("BotChangeViewAngles")(bs, (*bs).thinktime);
                            String::new()
                        }
                    });
                }

                /// BotMatchMessage: the message's match, and answers for
                /// the inner matches (addressee, time, team mate, patrol
                /// key areas, "tell").
                #[test]
                fn orders(w in world($mp), b in bot(), first in (prop_oneof![6 => 1..34, 1 => match_ty()], subtype(), vars(match_var())),
                          rest in inner_matches(), msg in prop::sample::select(NAMES), team in any::<bool>(), lead in any::<bool>(),
                          patrol in prop::option::weighted(0.2, (prop::collection::vec(prop::sample::select(ITEMS), 1..5), subtype()))) {
                    let _s = serial();
                    let (mut w, mut b, mut first) = (w, b, first);
                    if team {
                        // a team game: most orders are for team games only
                        w.gametype = 3 + w.gametype % if $mp { 5 } else { 2 };
                    }
                    if lead {
                        // the team mate the message names is the bot's leader
                        if let Some(Some(n)) = first.2.get(4) {
                            b.leader = Box::leak(n.clone().into_boxed_str());
                        }
                    }
                    let mut chain = Vec::new();
                    if let Some((keyareas, last)) = &patrol {
                        // a patrol order with key areas: each but the
                        // last says there are more (ST_MORE, the next one
                        // in MORE)
                        first.0 = 22; // MSG_PATROL
                        first.2[5] = Some(keyareas[0].to_string());
                        for (i, k) in keyareas.iter().enumerate() {
                            let mut vars = vec![None; 8];
                            vars[5] = Some(k.to_string());
                            vars[6] = keyareas.get(i + 1).map(|n| n.to_string());
                            let sub = if i + 1 < keyareas.len() { 256 } else { *last };
                            chain.push((MTCONTEXT_PATROLKEYAREA, Some(Match { ty: 104, sub, vars })));
                        }
                    }
                    let mut matches = vec![(MTCONTEXT_MESSAGE, Some(Match { ty: first.0, sub: first.1, vars: first.2 }))];
                    matches.extend(chain);
                    matches.extend(rest);
                    run(&w, &b, &matches, &|m, bs| unsafe {
                        let f: unsafe extern "C" fn(*mut g::bot_state_t, *mut c_char) -> c_int = m.f("BotMatchMessage");
                        format!("{}", f(bs, leak(msg)))
                    });
                }

                /// BotVoiceChatCommand with every voice command.
                #[test]
                fn voice(w in world($mp), b in bot(), mode in 0..3, client in -1..9, cmd in prop::sample::select(&[
                    "getflag", "offense", "defend", "defendflag", "patrol", "camp", "followme", "followflagcarrier",
                    "returnflag", "startleader", "stopleader", "whoisleader", "wantondefense", "wantonoffense", "yes",
                    "taunt", "", "GETFLAG",
                ][..]), sep in prop::sample::select(&[" ", "  ", "\t", " \u{1}"][..])) {
                    let _s = serial();
                    let text = format!("1{sep}{client}{sep}2{sep}{cmd}");
                    run(&w, &b, &[], &|m, bs| unsafe {
                        let f: unsafe extern "C" fn(*mut g::bot_state_t, c_int, *mut c_char) -> c_int = m.f("BotVoiceChatCommand");
                        format!("{}", f(bs, mode, leak(&text)))
                    });
                }

                /// BotGetTime, BotGetPatrolWaypoints, BotNearestVisibleItem,
                /// BotGetMessageTeamGoal, BotAddressedToBot, on scripted
                /// matches.
                #[test]
                fn match_helpers(w in world($mp), b in bot(), which in 0..5, first in (match_ty(), subtype(), vars(match_var())),
                                 ms in inner_matches(), item in prop::sample::select(ITEMS)) {
                    let _s = serial();
                    let outer = Match { ty: first.0, sub: first.1, vars: first.2 };
                    run(&w, &b, &ms, &|m, bs| unsafe {
                        let mut mt: g::bot_match_t = std::mem::zeroed();
                        fill_match(&mut mt, &outer);
                        match which {
                            0 => format!("{:x}", m.f::<unsafe extern "C" fn(*mut g::bot_match_t) -> f32>("BotGetTime")(&mut mt).to_bits()),
                            1 => format!("{}", m.f::<unsafe extern "C" fn(*mut g::bot_state_t, *mut g::bot_match_t) -> c_int>("BotGetPatrolWaypoints")(bs, &mut mt)),
                            2 => {
                                let mut goal: g::bot_goal_t = std::mem::zeroed();
                                let d = m.f::<unsafe extern "C" fn(*mut g::bot_state_t, *mut c_char, *mut g::bot_goal_t) -> f32>("BotNearestVisibleItem")(bs, leak(item), &mut goal);
                                format!("{:x} {} {}", d.to_bits(), goal.number, goal.areanum)
                            }
                            3 => {
                                let mut goal: g::bot_goal_t = std::mem::zeroed();
                                let r = m.f::<unsafe extern "C" fn(*mut g::bot_state_t, *mut c_char, *mut g::bot_goal_t) -> c_int>("BotGetMessageTeamGoal")(bs, leak(item), &mut goal);
                                format!("{r} {} {:?}", goal.number, bits3(goal.origin))
                            }
                            _ => format!("{}", m.f::<unsafe extern "C" fn(*mut g::bot_state_t, *mut g::bot_match_t) -> c_int>("BotAddressedToBot")(bs, &mut mt)),
                        }
                    });
                }
            }
        }
    };
}

suite!(baseq3, false, q3game);
suite!(missionpack, true, q3game_mp);

// ---- the pure helpers -----------------------------------------------------

fn finite() -> impl Strategy<Value = f32> {
    prop_oneof![4 => -1000.0f32..1000.0, 1 => prop::sample::select(&[0.0f32, -0.0, 1.0, -1.0, 400.0, 180.0, -180.0, 1e9][..])]
}

proptest! {
    #![proptest_config(config(3000))]

    /// BotInputToUserCommand on random input (both builds).
    #[test]
    fn input_to_usercmd(dir in (finite(), finite(), prop_oneof![Just(0.0f32), finite()]).prop_map(|(x, y, z)| [x, y, z]), speed in prop_oneof![0.0f32..400.0, finite()],
                        view in [finite(), finite(), finite()], flags in any::<i32>(), weapon in -2..300i32,
                        delta in (any::<i32>(), -70000..70000i32, any::<i32>()).prop_map(|(x, y, z)| [x, y, z]), time in any::<i32>(), mp in any::<bool>()) {
        let _s = serial();
        let p = pair(mp);
        let mut out = Vec::new();
        for m in [&p.c, &p.r] {
            unsafe {
                let f: unsafe extern "C" fn(*mut g::bot_input_t, *mut g::usercmd_t, *mut c_int, c_int) = m.f("BotInputToUserCommand");
                let mut bi: g::bot_input_t = std::mem::zeroed();
                bi.dir = dir;
                bi.speed = speed;
                bi.viewangles = view;
                bi.actionflags = flags;
                bi.weapon = weapon;
                let mut u: g::usercmd_t = std::mem::zeroed();
                let mut d = delta;
                f(&mut bi, &mut u, d.as_mut_ptr(), time);
                out.push((u.serverTime, u.angles, u.buttons, u.weapon, u.forwardmove, u.rightmove, u.upmove, bi.actionflags, bi.speed.to_bits()));
            }
        }
        prop_assert_eq!(out[0], out[1]);
    }

    /// AngleDifference and BotChangeViewAngle.
    #[test]
    fn angles(a in finite(), b in finite(), speed in prop_oneof![0.0f32..400.0, finite()], mp in any::<bool>()) {
        let p = pair(mp);
        let mut out = Vec::new();
        for m in [&p.c, &p.r] {
            unsafe {
                let d: unsafe extern "C" fn(f32, f32) -> f32 = m.f("AngleDifference");
                let c: unsafe extern "C" fn(f32, f32, f32) -> f32 = m.f("BotChangeViewAngle");
                out.push((d(a, b).to_bits(), c(a, b, speed).to_bits()));
            }
        }
        prop_assert_eq!(out[0], out[1]);
    }

    /// RemoveColorEscapeSequences and BotGPSToPosition on random bytes.
    #[test]
    fn strings(s in prop::collection::vec(prop_oneof![3 => 0x20u8..0x7f, 1 => Just(b'^'), 1 => 1u8..=0xff, 1 => Just(b' '), 1 => b'0'..=b'9', 1 => Just(b'-')], 0..60),
               mp in any::<bool>()) {
        let _s = serial();
        let p = pair(mp);
        let mut out = Vec::new();
        for m in [&p.c, &p.r] {
            unsafe {
                let f: unsafe extern "C" fn(*mut c_char) = m.f("RemoveColorEscapeSequences");
                let mut buf = s.clone();
                buf.push(0);
                buf.extend_from_slice(&[0x55; 4]);
                f(buf.as_mut_ptr() as *mut c_char);
                let gps: unsafe extern "C" fn(*mut c_char, *mut f32) -> c_int = m.f("BotGPSToPosition");
                let mut b2 = s.clone();
                b2.push(0);
                b2.extend_from_slice(&[0; 64]);
                let mut pos = [7.0f32; 3];
                take_log();
                let r = gps(b2.as_mut_ptr() as *mut c_char, pos.as_mut_ptr());
                out.push((buf, r, bits3(pos), take_log()));
            }
        }
        prop_assert_eq!(&out[0], &out[1]);
    }
}

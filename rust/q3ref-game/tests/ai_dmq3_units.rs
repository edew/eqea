//! ai_dmq3.c, the deathmatch bot brain: the Rust port against id's C, both
//! loaded as whole modules (baseq3 and missionpack), on the same generated
//! scenes.
//!
//! A scene is a deterministic function of a seed: a bot_state_t with
//! random but plausible contents (the bot, its enemy, its inventory, its
//! team goal and timers), the module's g_entities and clients (players,
//! missiles, kamikaze bodies, movers and triggers), the globals ai_dmq3.c
//! reads (gametype, the flag and obelisk goals, the bot cvars) and the
//! engine: player configstrings, the AAS entity infos, the snapshot, the
//! BSP entities of the activate goals. Then a few actions run in each
//! module on its own copy (BotAimAtEnemy, BotCheckAttack, BotFindEnemy,
//! BotTeamGoals, BotAIBlocked, BotCheckSnapshot, ... and the small
//! queries), with libc's rand seeded the same way. The engine is the
//! test's syscall handler: traces, point contents, areas, travel times,
//! characteristics, weapon infos and predictions are synthetic, derived
//! from a hash of the exact bits of their arguments, so any difference in
//! what a module asks shows up. Compared after each action: the log of
//! syscalls, the next rand() (how many random numbers were used), the
//! whole bot_state_t byte for byte (its pointers normalized: the AI node
//! to its name, the activate stack to an offset), and the globals
//! ai_dmq3.c writes.
//!
//! ai_main.c, ai_dmnet.c, ai_team.c ... are still C in the Rust module
//! too (BotEntityInfo, BotAI_Trace, the AI nodes): both modules run the
//! same C around the function under test. Globals and static functions
//! that are not exported are found in the .so's .symtab.
//!
//! AI_DMQ3_SCENES sets the number of scenes (1500 by default, six actions
//! each); AI_DMQ3_DUMP=<scene>|all prints the Rust module's syscall logs
//! (run with --nocapture).
#![allow(non_snake_case, non_upper_case_globals, static_mut_refs, clippy::all)]

use q3ref_game::{c_module_path, q3rg_set_handler, q3rg_syscall, rust_module_path, Module};
use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void, CStr};
use std::sync::Mutex;

static LOCK: Mutex<()> = Mutex::new(());

mod common {
    use super::*;
    use q3game as g;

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

    /// The name a symbol table entry stands for: C names without GCC's
    /// clone suffixes, Rust names without the mangling.
    fn plain_name(s: &str) -> String {
        let s = s.split('.').next().unwrap();
        if s.starts_with("_R") || s.starts_with("_ZN") {
            let t = if s.starts_with("_ZN") && s.ends_with('E') {
                let t = &s[..s.len() - 1];
                match t.rfind("17h") {
                    Some(i) if t.len() - i == 19 => &t[..i],
                    _ => t,
                }
            } else {
                s
            };
            let b = t.as_bytes();
            for i in 0..b.len() {
                if !b[i].is_ascii_digit() || (i > 0 && b[i - 1].is_ascii_digit()) {
                    continue;
                }
                let mut j = i;
                while j < b.len() && b[j].is_ascii_digit() {
                    j += 1;
                }
                let n: usize = t[i..j].parse().unwrap_or(0);
                if n > 0 && j + n == b.len() {
                    let name = &t[j..];
                    if name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
                        return name.to_string();
                    }
                }
            }
        }
        s.to_string()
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
            let strsh = shoff + link * shentsize;
            let stroff = u64_(strsh + 0x18);
            for k in 0..size / 24 {
                let e = off + k * 24;
                let name = u32_(e);
                let info = f[e + 4];
                let value = u64_(e + 8);
                let shndx = u16_(e + 6);
                if value == 0 || shndx == 0 {
                    continue;
                }
                let s = &f[stroff + name..];
                let s = CStr::from_bytes_until_nul(s).unwrap().to_str().unwrap_or("");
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
            let syms = symtab(&path);
            // C names first, so a Rust item's last path segment cannot hide them
            for (s, v, ty) in &syms {
                if (*ty == 1 || *ty == 2) && !s.contains('.') && !s.starts_with("_R") && !s.starts_with("_ZN") {
                    by_name.entry(s.clone()).or_insert(base + v);
                }
            }
            for (s, v, ty) in &syms {
                let p = plain_name(s);
                if *ty == 2 {
                    by_addr.entry(base + v).or_insert(p.clone());
                }
                if *ty == 1 || *ty == 2 {
                    by_name.entry(p).or_insert(base + v);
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

    /// What the engine answers, set up by each scene (the same for both
    /// modules).
    #[derive(Default)]
    pub struct Engine {
        pub salt: u64,
        pub gametype: c_int,
        pub mapname: String,
        /// the console messages: type, time, text, removed
        pub console: Vec<(c_int, f32, String, bool)>,
        pub cs: HashMap<c_int, String>,
        pub userinfo: HashMap<c_int, String>,
        pub entinfo: Vec<g::aas_entityinfo_t>,
        pub snap: Vec<c_int>,
        /// the BSP entities, [0] the worldspawn
        pub bsp: Vec<Vec<(String, String)>>,
        /// the entity numbers traces hit
        pub targets: Vec<c_int>,
        /// the item names trap_BotGetLevelItemGoal finds
        pub items: Vec<String>,
    }

    pub static mut E: Option<Engine> = None;
    pub static mut LOG: Vec<String> = Vec::new();

    pub fn eng() -> &'static Engine {
        unsafe { (*std::ptr::addr_of!(E)).as_ref().unwrap() }
    }
    pub fn eng_mut() -> &'static mut Engine {
        unsafe { (*std::ptr::addr_of_mut!(E)).as_mut().unwrap() }
    }

    pub fn log(s: String) {
        unsafe { LOG.push(s) }
    }

    pub fn mix(h: u64, v: u64) -> u64 {
        let mut x = (h ^ v).wrapping_mul(0x100000001b3);
        x ^= x >> 29;
        x.wrapping_mul(0xbf58476d1ce4e5b9) ^ (x >> 31)
    }

    pub unsafe fn vbits(v: *const f32) -> [u32; 3] {
        if v.is_null() {
            return [0xffff_ffff; 3];
        }
        [(*v).to_bits(), (*v.add(1)).to_bits(), (*v.add(2)).to_bits()]
    }

    unsafe fn vget(v: *const f32) -> [f32; 3] {
        [*v, *v.add(1), *v.add(2)]
    }

    unsafe fn hv(tag: u64, vs: &[*const f32], ints: &[i64]) -> u64 {
        let mut h = mix(eng().salt, tag);
        for &v in vs {
            for b in vbits(v) {
                h = mix(h, b as u64);
            }
        }
        for &i in ints {
            h = mix(h, i as u64);
        }
        h
    }

    pub unsafe fn cstr(p: isize) -> String {
        if p == 0 {
            return "NULL".into();
        }
        CStr::from_ptr(p as *const c_char).to_string_lossy().into_owned()
    }

    unsafe fn put_str(buf: isize, size: c_int, s: &str) {
        if size <= 0 {
            return;
        }
        let n = s.len().min(size as usize - 1);
        std::ptr::copy_nonoverlapping(s.as_ptr(), buf as *mut u8, n);
        *(buf as *mut u8).add(n) = 0;
    }

    /// The parts of a goal a caller sets (origin, area, box, entity).
    unsafe fn goal_str(p: isize) -> String {
        if p == 0 {
            return "NULL".into();
        }
        let gl = &*(p as *const g::bot_goal_t);
        format!(
            "goal({:x?} {} {:x?} {:x?} {})",
            vbits(gl.origin.as_ptr()),
            gl.areanum,
            vbits(gl.mins.as_ptr()),
            vbits(gl.maxs.as_ptr()),
            gl.entitynum
        )
    }

    unsafe fn fill_goal(p: isize, h: u64) {
        let gl = &mut *(p as *mut g::bot_goal_t);
        *gl = std::mem::zeroed();
        for k in 0..3 {
            gl.origin[k] = ((h >> (k * 10)) % 2000) as f32 - 1000.0;
            gl.mins[k] = -8.0;
            gl.maxs[k] = 8.0;
        }
        gl.areanum = 1 + ((h >> 32) % 200) as c_int;
        gl.entitynum = ((h >> 40) % 64) as c_int;
        gl.number = ((h >> 48) % 50) as c_int;
        gl.flags = ((h >> 56) % 4) as c_int;
        gl.iteminfo = ((h >> 20) % 30) as c_int;
    }

    unsafe fn synth_trace(res: *mut g::trace_t, a: *mut isize) {
        let start = *a.add(2) as *const f32;
        let mins = *a.add(3) as *const f32;
        let maxs = *a.add(4) as *const f32;
        let end = *a.add(5) as *const f32;
        let pass = *a.add(6) as i32;
        let mask = *a.add(7) as i32;
        let h = hv(1, &[start, mins, maxs, end], &[pass as i64, mask as i64]);
        log(format!(
            "trace {:x?} {:x?} {:x?} {:x?} {pass} {mask:#x}",
            vbits(start),
            vbits(mins),
            vbits(maxs),
            vbits(end)
        ));
        let mut tr: g::trace_t = std::mem::zeroed();
        tr.fraction = match h % 8 {
            0 | 1 | 2 | 4 | 5 => 1.0,
            3 => 0.0,
            _ => ((h >> 8) % 1000) as f32 / 1000.0,
        };
        tr.startsolid = ((h >> 40) % 23 == 0) as c_int;
        tr.allsolid = ((h >> 40) % 23 == 0 && (h >> 45) % 2 == 0) as c_int;
        for k in 0..3 {
            tr.endpos[k] = *start.add(k) + tr.fraction * (*end.add(k) - *start.add(k));
        }
        let n = [((h >> 16) & 0xff) as f32 - 128.0, ((h >> 24) & 0xff) as f32 - 128.0, ((h >> 32) & 0xff) as f32 - 100.0];
        let len = ((n[0] * n[0] + n[1] * n[1] + n[2] * n[2]) as f64).sqrt() as f32;
        for k in 0..3 {
            tr.plane.normal[k] = if len > 0.0 { n[k] / len } else { 0.0 };
        }
        tr.plane.dist = ((h >> 20) % 512) as f32;
        tr.surfaceFlags = if (h >> 48) % 10 == 0 { g::SURF_NOIMPACT } else { 0 };
        tr.contents = if (h >> 52) % 3 == 0 { g::CONTENTS_BODY } else { g::CONTENTS_SOLID };
        let t = &eng().targets;
        tr.entityNum = if tr.fraction == 1.0 {
            g::ENTITYNUM_NONE
        } else if t.is_empty() || (h >> 53) % 4 == 0 {
            g::ENTITYNUM_WORLD
        } else {
            t[((h >> 56) as usize) % t.len()]
        };
        *res = tr;
    }

    fn bsp_value(ent: c_int, key: &str) -> Option<String> {
        let e = eng();
        if ent <= 0 || ent as usize >= e.bsp.len() {
            return None;
        }
        e.bsp[ent as usize].iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
    }

    pub unsafe extern "C" fn handler(a: *mut isize) -> isize {
        let n = *a as c_int;
        let arg = |i: usize| *a.add(i);
        let int = |i: usize| *a.add(i) as c_int;
        let flt = |i: usize| f32::from_bits(*a.add(i) as u32);
        let vp = |i: usize| *a.add(i) as *const f32;
        match n {
            g::G_PRINT => {
                log(format!("print {}", cstr(arg(1))));
                0
            }
            g::G_ERROR => {
                eprintln!("G_Error: {}", cstr(arg(1)));
                std::process::abort();
            }
            g::G_MILLISECONDS => 0,
            g::G_CVAR_REGISTER => {
                log(format!("cvar_register {} {}", cstr(arg(2)), cstr(arg(3))));
                0
            }
            g::G_CVAR_UPDATE => {
                log("cvar_update".into());
                0
            }
            g::G_CVAR_SET => {
                log(format!("cvar_set {} {}", cstr(arg(1)), cstr(arg(2))));
                0
            }
            g::G_CVAR_VARIABLE_INTEGER_VALUE => {
                let s = cstr(arg(1));
                log(format!("cvar {s}"));
                match s.as_str() {
                    "sv_maxclients" => 8,
                    "g_gametype" => eng().gametype as isize,
                    _ => 0,
                }
            }
            g::G_CVAR_VARIABLE_STRING_BUFFER => {
                log(format!("cvar_string {}", cstr(arg(1))));
                put_str(arg(2), int(3), "");
                0
            }
            g::G_GET_CONFIGSTRING => {
                let s = eng().cs.get(&int(1)).cloned().unwrap_or_default();
                log(format!("getcs {} {}", int(1), int(3)));
                put_str(arg(2), int(3), &s);
                0
            }
            g::G_SET_CONFIGSTRING => {
                let s = cstr(arg(2));
                log(format!("setcs {} {s}", int(1)));
                eng_mut().cs.insert(int(1), s);
                0
            }
            g::G_GET_USERINFO => {
                let s = eng().userinfo.get(&int(1)).cloned().unwrap_or_default();
                log(format!("getuserinfo {} {}", int(1), int(3)));
                put_str(arg(2), int(3), &s);
                0
            }
            g::G_SET_USERINFO => {
                let s = cstr(arg(2));
                log(format!("setuserinfo {} {s}", int(1)));
                eng_mut().userinfo.insert(int(1), s);
                0
            }
            g::G_GET_SERVERINFO => {
                log("serverinfo".into());
                put_str(arg(1), int(2), &format!("\\mapname\\{}", eng().mapname));
                0
            }
            g::G_SEND_SERVER_COMMAND => {
                log(format!("svcmd {} {}", int(1), cstr(arg(2))));
                0
            }
            g::G_TRACE | g::G_TRACECAPSULE => {
                synth_trace(arg(1) as *mut g::trace_t, a);
                0
            }
            g::G_POINT_CONTENTS => {
                let h = hv(2, &[vp(1)], &[int(2) as i64]);
                let c = match h % 8 {
                    0 => g::CONTENTS_WATER,
                    1 => g::CONTENTS_LAVA,
                    2 => g::CONTENTS_SLIME,
                    _ => 0,
                };
                log(format!("contents {:x?} {} -> {c:#x}", vbits(vp(1)), int(2)));
                c as isize
            }
            g::G_IN_PVS => {
                let h = hv(3, &[vp(1), vp(2)], &[]);
                log(format!("pvs {:x?} {:x?}", vbits(vp(1)), vbits(vp(2))));
                (h % 3 != 0) as isize
            }
            g::G_LINKENTITY | g::G_UNLINKENTITY => {
                log(format!("link {n}"));
                0
            }
            g::G_FS_WRITE | g::G_FS_FOPEN_FILE | g::G_FS_FCLOSE_FILE => 0,
            g::BOTLIB_AAS_ENTITY_INFO => {
                let num = int(1);
                log(format!("entinfo {num}"));
                let info = arg(2) as *mut g::aas_entityinfo_t;
                *info = if (0..eng().entinfo.len() as c_int).contains(&num) { eng().entinfo[num as usize] } else { std::mem::zeroed() };
                0
            }
            g::BOTLIB_AAS_POINT_CONTENTS => {
                let h = hv(4, &[vp(1)], &[]);
                let c = match h % 16 {
                    0 => g::CONTENTS_WATER,
                    1 => g::CONTENTS_LAVA,
                    2 => g::CONTENTS_SLIME,
                    3 => g::CONTENTS_SOLID,
                    _ => 0,
                };
                log(format!("aas_contents {:x?} -> {c:#x}", vbits(vp(1))));
                c as isize
            }
            g::BOTLIB_AAS_POINT_AREA_NUM => {
                let h = hv(5, &[vp(1)], &[]);
                let r = if h % 4 == 0 { 0 } else { 1 + ((h >> 8) % 200) as isize };
                log(format!("areanum {:x?} -> {r}", vbits(vp(1))));
                r
            }
            g::BOTLIB_AAS_TRACE_AREAS | g::BOTLIB_AAS_BBOX_AREAS => {
                let trace = n == g::BOTLIB_AAS_TRACE_AREAS;
                let (areas, points, max) =
                    if trace { (arg(3) as *mut c_int, arg(4) as *mut [f32; 3], int(5)) } else { (arg(3) as *mut c_int, std::ptr::null_mut(), int(4)) };
                let h = hv(6, &[vp(1), vp(2)], &[max as i64, trace as i64]);
                let cnt = ((h % 5) as c_int).min(max).max(0);
                log(format!("areas {trace} {:x?} {:x?} {max} -> {cnt}", vbits(vp(1)), vbits(vp(2))));
                let (s, t) = (vget(vp(1)), vget(vp(2)));
                for i in 0..cnt as usize {
                    *areas.add(i) = 1 + ((h >> (8 + i * 8)) % 200) as c_int;
                    if !points.is_null() {
                        let f = (i + 1) as f32 / (cnt + 1) as f32;
                        for k in 0..3 {
                            (*points.add(i))[k] = s[k] + f * (t[k] - s[k]);
                        }
                    }
                }
                cnt as isize
            }
            g::BOTLIB_AAS_AREA_INFO => {
                let h = hv(7, &[], &[int(1) as i64]);
                log(format!("areainfo {}", int(1)));
                let info = &mut *(arg(2) as *mut g::aas_areainfo_t);
                *info = std::mem::zeroed();
                info.contents = if h % 2 == 0 { 1024 } else { 0 } | ((h >> 4) % 4) as c_int;
                info.flags = ((h >> 8) % 16) as c_int;
                info.presencetype = 1 + ((h >> 12) % 2) as c_int;
                info.cluster = ((h >> 16) % 8) as c_int;
                0
            }
            g::BOTLIB_AAS_AREA_REACHABILITY => {
                let h = hv(8, &[], &[int(1) as i64]);
                log(format!("reach {}", int(1)));
                (h % 3 != 0) as isize
            }
            g::BOTLIB_AAS_AREA_TRAVEL_TIME_TO_GOAL_AREA => {
                let h = hv(9, &[vp(2)], &[int(1) as i64, int(3) as i64, int(4) as i64]);
                let t = if h % 6 == 0 { 0 } else { ((h >> 8) % 900) as isize };
                log(format!("traveltime {} {:x?} {} {:#x} -> {t}", int(1), vbits(vp(2)), int(3), int(4)));
                t
            }
            g::BOTLIB_AAS_PREDICT_CLIENT_MOVEMENT => {
                let mv = &mut *(arg(1) as *mut g::aas_clientmove_t);
                let h = hv(
                    10,
                    &[vp(3), vp(6), vp(7)],
                    &[int(2) as i64, int(4) as i64, int(5) as i64, int(8) as i64, int(9) as i64, int(10) as i64, int(11) as i64, int(12) as i64, int(13) as i64],
                );
                log(format!(
                    "predictmove ent {} {:x?} pt {} ground {} vel {:x?} cmd {:x?} {} {} {:#x} {:#x} {} {}",
                    int(2),
                    vbits(vp(3)),
                    int(4),
                    int(5),
                    vbits(vp(6)),
                    vbits(vp(7)),
                    int(8),
                    int(9),
                    flt(10).to_bits(),
                    int(11),
                    int(12),
                    int(13)
                ));
                *mv = std::mem::zeroed();
                let o = vget(vp(3));
                let v = vget(vp(6));
                let frames = (h % 20) as c_int;
                for k in 0..3 {
                    mv.endpos[k] = o[k] + v[k] * frames as f32 * 0.05;
                    mv.velocity[k] = v[k] * 0.9;
                }
                mv.endarea = ((h >> 8) % 100) as c_int;
                mv.presencetype = int(4);
                mv.stopevent = if (h >> 16) % 3 == 0 { int(11) } else { 0 };
                mv.endcontents = 0;
                mv.time = frames as f32 * 0.05;
                mv.frames = frames;
                ((h >> 20) % 4 != 0) as isize
            }
            g::BOTLIB_AAS_PREDICT_ROUTE => {
                let rt = &mut *(arg(1) as *mut g::aas_predictroute_t);
                let h = hv(11, &[vp(3)], &[int(2) as i64, int(4) as i64, int(5) as i64, int(6) as i64, int(7) as i64, int(8) as i64, int(9) as i64, int(10) as i64, int(11) as i64]);
                log(format!(
                    "predictroute {} {:x?} {} {:#x} {} {} {:#x} {:#x} {:#x} {}",
                    int(2),
                    vbits(vp(3)),
                    int(4),
                    int(5),
                    int(6),
                    int(7),
                    int(8),
                    int(9),
                    int(10),
                    int(11)
                ));
                *rt = std::mem::zeroed();
                rt.endpos = vget(vp(3));
                rt.endarea = ((h >> 4) % 200) as c_int;
                rt.stopevent = match h % 4 {
                    0 => 0,
                    1 => g::RSE_USETRAVELTYPE,
                    _ => g::RSE_ENTERCONTENTS,
                } & int(8);
                let modelnum = ((h >> 12) % 11) as c_int;
                rt.endcontents = if (h >> 20) % 4 == 0 { 0 } else { 1024 } | (modelnum << 24);
                rt.endtravelflags = if (h >> 24) % 2 == 0 { g::TFL_BRIDGE } else { 0 };
                rt.numareas = ((h >> 28) % 100) as c_int;
                rt.time = ((h >> 36) % 1000) as c_int;
                1
            }
            g::BOTLIB_AAS_PRESENCE_TYPE_BOUNDING_BOX => {
                log(format!("presencebox {}", int(1)));
                let (mins, maxs) = (arg(2) as *mut f32, arg(3) as *mut f32);
                let top = if int(1) == 4 { 16.0 } else { 32.0 };
                for (k, v) in [-15.0f32, -15.0, -24.0].iter().enumerate() {
                    *mins.add(k) = *v;
                }
                for (k, v) in [15.0f32, 15.0, top].iter().enumerate() {
                    *maxs.add(k) = *v;
                }
                0
            }
            g::BOTLIB_AAS_ENABLE_ROUTING_AREA => {
                log(format!("enablearea {} {}", int(1), int(2)));
                0
            }
            g::BOTLIB_AAS_NEXT_BSP_ENTITY => {
                let ent = int(1).wrapping_add(1);
                let r = if ent >= 1 && (ent as usize) < eng().bsp.len() { ent } else { 0 };
                log(format!("nextbsp {} -> {r}", int(1)));
                r as isize
            }
            g::BOTLIB_AAS_VALUE_FOR_BSP_EPAIR_KEY => {
                let key = cstr(arg(2));
                log(format!("bspvalue {} {key} {}", int(1), int(4)));
                put_str(arg(3), int(4), "");
                match bsp_value(int(1), &key) {
                    Some(v) => {
                        put_str(arg(3), int(4), &v);
                        1
                    }
                    None => 0,
                }
            }
            g::BOTLIB_AAS_FLOAT_FOR_BSP_EPAIR_KEY => {
                let key = cstr(arg(2));
                log(format!("bspfloat {} {key}", int(1)));
                let out = arg(3) as *mut f32;
                *out = 0.0;
                match bsp_value(int(1), &key) {
                    Some(v) => {
                        *out = v.trim().parse::<f64>().unwrap_or(0.0) as f32;
                        1
                    }
                    None => 0,
                }
            }
            g::BOTLIB_AAS_INT_FOR_BSP_EPAIR_KEY => {
                let key = cstr(arg(2));
                log(format!("bspint {} {key}", int(1)));
                let out = arg(3) as *mut c_int;
                *out = 0;
                match bsp_value(int(1), &key) {
                    Some(v) => {
                        *out = v.trim().parse::<c_int>().unwrap_or(0);
                        1
                    }
                    None => 0,
                }
            }
            g::BOTLIB_AAS_VECTOR_FOR_BSP_EPAIR_KEY => {
                let key = cstr(arg(2));
                log(format!("bspvector {} {key}", int(1)));
                let out = arg(3) as *mut f32;
                for k in 0..3 {
                    *out.add(k) = 0.0;
                }
                match bsp_value(int(1), &key) {
                    Some(v) => {
                        for (k, p) in v.split_whitespace().take(3).enumerate() {
                            *out.add(k) = p.parse::<f64>().unwrap_or(0.0) as f32;
                        }
                        1
                    }
                    None => 0,
                }
            }
            g::BOTLIB_AI_PREDICT_VISIBLE_POSITION => {
                let h = hv(12, &[vp(1)], &[int(2) as i64, int(4) as i64]);
                log(format!("predictvisible {:x?} {} {} {:#x}", vbits(vp(1)), int(2), goal_str(arg(3)), int(4)));
                if h % 3 == 0 {
                    return 0;
                }
                let gl = &*(arg(3) as *const g::bot_goal_t);
                let t = arg(5) as *mut f32;
                for k in 0..3 {
                    *t.add(k) = gl.origin[k] + ((h >> (8 + k * 8)) % 64) as f32 - 32.0;
                }
                1
            }
            g::BOTLIB_AI_GET_WEAPON_INFO => {
                let w = int(2);
                let h = mix(mix(eng().salt, 13), w as u64);
                log(format!("weaponinfo {} {w}", int(1)));
                let wi = &mut *(arg(3) as *mut g::weaponinfo_t);
                *wi = std::mem::zeroed();
                wi.valid = 1;
                wi.number = w;
                wi.flags = if h % 5 == 0 { 1 } else { 0 }; // WFL_FIRERELEASED
                wi.hspread = ((h >> 4) % 10) as f32;
                wi.vspread = ((h >> 8) % 10) as f32;
                wi.speed = match (h >> 12) % 4 {
                    0 => 0.0,
                    1 => 700.0,
                    2 => 900.0,
                    _ => 2000.0,
                };
                wi.offset = [((h >> 16) % 20) as f32, ((h >> 20) % 10) as f32 - 5.0, ((h >> 24) % 10) as f32 - 8.0];
                wi.proj.damage = ((h >> 28) % 120) as c_int;
                wi.proj.radius = match (h >> 36) % 3 {
                    0 => 0.0,
                    1 => 120.0,
                    _ => 150.0,
                };
                wi.proj.flags = ((h >> 40) % 8) as c_int;
                wi.proj.gravity = ((h >> 44) % 2) as f32;
                0
            }
            g::BOTLIB_AI_CHARACTERISTIC_BFLOAT | g::BOTLIB_AI_CHARACTERISTIC_FLOAT => {
                let b = n == g::BOTLIB_AI_CHARACTERISTIC_BFLOAT;
                let (lo, hi) = if b { (flt(3), flt(4)) } else { (0.0, 1.0) };
                let h = hv(14, &[], &[int(1) as i64, int(2) as i64]);
                let frac = (h % 1001) as f32 / 1000.0;
                let v = lo + frac * (hi - lo);
                log(format!("characteristic {} {} {:#x} {:#x} -> {:#x}", int(1), int(2), lo.to_bits(), hi.to_bits(), v.to_bits()));
                v.to_bits() as isize
            }
            g::BOTLIB_AI_CHARACTERISTIC_STRING => {
                log(format!("characteristic_string {} {}", int(1), int(2)));
                let h = hv(15, &[], &[int(1) as i64, int(2) as i64]);
                put_str(arg(3), int(4), ["male", "female", "it"][(h % 3) as usize]);
                0
            }
            g::BOTLIB_AI_CHOOSE_BEST_FIGHT_WEAPON => {
                let inv = std::slice::from_raw_parts(arg(2) as *const c_int, 256);
                let mut h = mix(eng().salt, 16);
                for &x in inv {
                    h = mix(h, x as u32 as u64);
                }
                let w = 1 + (h % 10) as c_int;
                log(format!("bestweapon {} -> {w}", int(1)));
                w as isize
            }
            g::BOTLIB_EA_VIEW => {
                log(format!("ea_view {} {:x?}", int(1), vbits(vp(2))));
                0
            }
            g::BOTLIB_EA_SELECT_WEAPON | g::BOTLIB_EA_ACTION => {
                log(format!("ea {n} {} {}", int(1), int(2)));
                0
            }
            g::BOTLIB_EA_ATTACK | g::BOTLIB_EA_USE | g::BOTLIB_EA_JUMP | g::BOTLIB_EA_CROUCH | g::BOTLIB_EA_GESTURE
            | g::BOTLIB_EA_TALK | g::BOTLIB_EA_RESPAWN => {
                log(format!("ea {n} {}", int(1)));
                0
            }
            g::BOTLIB_EA_COMMAND | g::BOTLIB_EA_SAY | g::BOTLIB_EA_SAY_TEAM => {
                log(format!("ea {n} {} {}", int(1), cstr(arg(2))));
                0
            }
            g::BOTLIB_EA_MOVE => {
                log(format!("ea_move {} {:x?} {:#x}", int(1), vbits(vp(2)), int(3)));
                0
            }
            g::BOTLIB_AI_MOVE_IN_DIRECTION => {
                let h = hv(17, &[vp(2)], &[int(1) as i64, int(3) as i64, int(4) as i64]);
                log(format!("moveindir {} {:x?} {:#x} {}", int(1), vbits(vp(2)), int(3), int(4)));
                (h % 3 != 0) as isize
            }
            g::BOTLIB_AI_MOVE_TO_GOAL => {
                let gl = &*(arg(3) as *const g::bot_goal_t);
                let h = hv(18, &[gl.origin.as_ptr()], &[int(2) as i64, gl.areanum as i64, int(4) as i64]);
                log(format!("movetogoal {} {} {:#x}", int(2), goal_str(arg(3)), int(4)));
                let mr = &mut *(arg(1) as *mut g::bot_moveresult_t);
                *mr = std::mem::zeroed();
                mr.failure = (h % 5 == 0) as c_int;
                mr.blocked = ((h >> 4) % 6 == 0) as c_int;
                mr.blockentity = ((h >> 8) % 64) as c_int;
                mr.traveltype = ((h >> 16) % 19) as c_int;
                mr.flags = ((h >> 24) % 512) as c_int;
                mr.weapon = ((h >> 34) % 10) as c_int;
                for k in 0..3 {
                    mr.movedir[k] = ((h >> (40 + k * 6)) % 64) as f32 / 32.0 - 1.0;
                    mr.ideal_viewangles[k] = ((h >> (20 + k * 6)) % 360) as f32;
                }
                0
            }
            g::BOTLIB_AI_INIT_MOVE_STATE => {
                let im = std::slice::from_raw_parts(arg(2) as *const u8, std::mem::size_of::<g::bot_initmove_t>());
                log(format!("initmove {} {:02x?}", int(1), im));
                0
            }
            g::BOTLIB_AI_ADD_AVOID_SPOT => {
                log(format!("avoidspot {} {:x?} {:#x} {}", int(1), vbits(vp(2)), int(3), int(4)));
                0
            }
            g::BOTLIB_AI_GET_LEVEL_ITEM_GOAL => {
                let name = cstr(arg(2));
                let idx = int(1);
                log(format!("levelitem {idx} {name}"));
                if eng().items.contains(&name) && idx < 1 {
                    fill_goal(arg(3), mix(mix(eng().salt, 19), fnv(name.as_bytes()) ^ idx as u64));
                    (idx + 1) as isize
                } else {
                    -1
                }
            }
            g::BOTLIB_AI_GET_NEXT_CAMP_SPOT_GOAL => {
                let num = int(1);
                log(format!("campspot {num}"));
                if num < 3 {
                    fill_goal(arg(2), mix(mix(eng().salt, 20), num as u64));
                    (num + 1) as isize
                } else {
                    0
                }
            }
            g::BOTLIB_AI_REMOVE_FROM_AVOID_GOALS | g::BOTLIB_AI_SET_AVOID_GOAL_TIME => {
                log(format!("avoidgoal {n} {} {}", int(1), int(2)));
                0
            }
            g::BOTLIB_GET_SNAPSHOT_ENTITY => {
                let seq = int(2);
                let r = if seq >= 0 && (seq as usize) < eng().snap.len() { eng().snap[seq as usize] } else { -1 };
                log(format!("snapshot {} {seq} -> {r}", int(1)));
                r as isize
            }
            g::BOTLIB_AI_INITIAL_CHAT => {
                let mut s = format!("initialchat {} {} {}", int(1), cstr(arg(2)), int(3));
                for i in 4..12 {
                    s += &format!(" {}", cstr(arg(i)));
                }
                log(s);
                0
            }
            g::BOTLIB_AI_ENTER_CHAT => {
                log(format!("enterchat {} {} {}", int(1), int(2), int(3)));
                0
            }
            g::BOTLIB_AI_NEXT_CONSOLE_MESSAGE => {
                let i = eng().console.iter().position(|c| !c.3);
                log(format!("nextconsole {} -> {i:?}", int(1)));
                let Some(i) = i else { return 0 };
                let c = &eng().console[i];
                let cm = &mut *(arg(2) as *mut g::bot_consolemessage_t);
                cm.handle = i as c_int + 1;
                cm.time = c.1;
                cm.type_ = c.0;
                put_str(cm.message.as_mut_ptr() as isize, 256, &c.2);
                (i + 1) as isize
            }
            g::BOTLIB_AI_REMOVE_CONSOLE_MESSAGE => {
                log(format!("removeconsole {} {}", int(1), int(2)));
                let h = int(2);
                if h >= 1 && (h as usize) <= eng().console.len() {
                    eng_mut().console[h as usize - 1].3 = true;
                }
                0
            }
            g::BOTLIB_AI_NUM_CONSOLE_MESSAGE => {
                let n = eng().console.iter().filter(|c| !c.3).count();
                log(format!("numconsole {} -> {n}", int(1)));
                n as isize
            }
            g::BOTLIB_AI_FIND_MATCH => {
                let st = cstr(arg(1));
                let ctx = int(3);
                log(format!("findmatch {st:?} {ctx}"));
                let h = mix(mix(eng().salt, 21), fnv(st.as_bytes()));
                if ctx != g::MTCONTEXT_REPLYCHAT || h % 4 == 0 {
                    return 0;
                }
                let mt = &mut *(arg(2) as *mut g::bot_match_t);
                *mt = std::mem::zeroed();
                put_str(mt.string.as_mut_ptr() as isize, 256, &st);
                mt.type_ = (h % 5) as c_int;
                mt.subtype = if (h >> 4) % 3 == 0 { g::ST_TEAM } else { 0 };
                let len = st.len().min(255);
                let colon = st.find(':').unwrap_or(len.min(5)).min(len);
                mt.variables[g::NETNAME as usize].offset = 0;
                mt.variables[g::NETNAME as usize].length = colon as c_int;
                let mo = (colon + 2).min(len).min(100);
                mt.variables[g::MESSAGE as usize].offset = mo as c_char;
                mt.variables[g::MESSAGE as usize].length = (len - mo) as c_int;
                1
            }
            g::BOTLIB_AI_MATCH_VARIABLE => {
                let mt = &*(arg(1) as *const g::bot_match_t);
                let v = int(2);
                log(format!("matchvariable {v} {}", int(4)));
                let var = &mt.variables[v as usize];
                let st = CStr::from_ptr(mt.string.as_ptr()).to_bytes();
                let off = (var.offset as usize).min(st.len());
                let end = (off + var.length.max(0) as usize).min(st.len());
                put_str(arg(3), int(4), &String::from_utf8_lossy(&st[off..end]));
                0
            }
            g::BOTLIB_AI_UNIFY_WHITE_SPACES => {
                log(format!("unify {:?}", cstr(arg(1))));
                0
            }
            g::BOTLIB_AI_REPLACE_SYNONYMS => {
                log(format!("synonyms {:?} {:#x}", cstr(arg(1)), int(2)));
                0
            }
            g::BOTLIB_AI_REPLY_CHAT => {
                let mut st = format!("replychat {} {:?} {} {}", int(1), cstr(arg(2)), int(3), int(4));
                for i in 5..13 {
                    st += &format!(" {}", cstr(arg(i)));
                }
                let h = mix(mix(eng().salt, 22), fnv(st.as_bytes()));
                log(st);
                (h % 2) as isize
            }
            g::BOTLIB_LIBVAR_SET => {
                log(format!("libvar {} {}", cstr(arg(1)), cstr(arg(2))));
                0
            }
            g::BOTLIB_AI_GET_TOP_GOAL | g::BOTLIB_AI_GET_SECOND_GOAL => {
                log(format!("topgoal {n} {}", int(1)));
                0
            }
            _ => {
                log(format!("syscall {n}"));
                0
            }
        }
    }

    /// xorshift64*: the scenes' generator
    pub struct Rng(pub u64);
    impl Rng {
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
        /// a float, mostly ordinary, sometimes an edge value
        pub fn f(&mut self, scale: f32) -> f32 {
            match self.below(40) {
                0 => 0.0,
                1 => -0.0,
                2 => (self.range(-3000, 3000)) as f32,
                3 => (self.range(-3000, 3000)) as f32 + 0.5,
                _ => ((self.next() >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0) as f32 * scale,
            }
        }
        pub fn v(&mut self, scale: f32) -> [f32; 3] {
            [self.f(scale), self.f(scale), self.f(scale)]
        }
        /// an angle triple
        pub fn ang(&mut self) -> [f32; 3] {
            [self.f(89.0), self.f(180.0) + 180.0 * (self.below(2) as f32), self.f(3.0)]
        }
    }

    pub fn fnv(s: &[u8]) -> u64 {
        let mut h = 0xcbf29ce484222325u64;
        for &b in s {
            h = (h ^ b as u64).wrapping_mul(0x100000001b3);
        }
        h
    }

    /// The first difference between two logs, for the failure message.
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

    pub fn setup_handler() {
        unsafe { q3rg_set_handler(handler) };
    }
}

mod base {
    use q3game as g;
    const MP: bool = false;
    include!("ai_dmq3_units.in");

    unsafe fn mp_scene(_m: &M, _r: &mut Rng) {}
    unsafe fn mp_snapshot(_m: &M, _out: &mut Vec<(String, Vec<u8>)>) {}
}

mod mp {
    use q3game_mp as g;
    const MP: bool = true;
    include!("ai_dmq3_units.in");

    /// Team Arena's goals and cubes.
    unsafe fn mp_scene(m: &M, r: &mut Rng) {
        for n in ["ctf_neutralflag", "redobelisk", "blueobelisk", "neutralobelisk"] {
            rand_goal(m.md.sym(n) as *mut g::bot_goal_t, r);
        }
        for i in 0..NCL {
            (*m.clients.add(i)).ps.generic1 = if r.chance(2) { 0 } else { r.range(1, 12) };
        }
    }
    unsafe fn mp_snapshot(m: &M, out: &mut Vec<(String, Vec<u8>)>) {
        for n in ["ctf_neutralflag", "redobelisk", "blueobelisk", "neutralobelisk"] {
            out.push((n.to_string(), bytes_of(m.md.sym(n) as *const g::bot_goal_t)));
        }
    }
}

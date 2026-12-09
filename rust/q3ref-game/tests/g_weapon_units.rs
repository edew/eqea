//! g_combat.c, g_items.c, g_weapon.c and g_missile.c: the Rust port against
//! id's C, both loaded as whole modules (baseq3 and missionpack), on the
//! same generated scenes.
//!
//! A scene is a deterministic function of a seed: the module's g_entities,
//! four clients, level and the cvars these files read, set the same way in
//! both modules. Then the same action runs in each (FireWeapon, G_RunMissile
//! frames, Touch_Item, G_Damage, G_RadiusDamage, player_die, ... and the
//! small pure functions), with libc's rand seeded the same way. The engine
//! is the test's syscall handler: traces, point contents and the entities
//! in a box are synthetic, derived from a hash of the exact bits of their
//! arguments, so any difference in what a module asks (a spread vector, a
//! muzzle point, the order of the traces) shows up. Compared after each
//! action: the log of syscalls, the next rand() (the number of random
//! numbers used), every entity and client byte for byte (pointers
//! normalized: entities and clients to indexes, strings to their text,
//! functions to their names from the ELF symbol table), and a few globals.
//!
//! The C globals of the Rust module (level, g_entities ...) and the static
//! functions of both are not exported: they are found in the .so's .symtab.
#![allow(non_snake_case, non_upper_case_globals, static_mut_refs, clippy::all)]

use q3ref_game::{c_module_path, q3rg_set_handler, q3rg_syscall, rust_module_path, Module};
use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void, CStr};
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

    /// The name a symbol table entry stands for: C names without GCC's
    /// clone suffixes, Rust names without the mangling.
    fn plain_name(s: &str) -> String {
        let s = s.split('.').next().unwrap();
        if s.starts_with("_R") || s.starts_with("_ZN") {
            // the last identifier: <len><name> ending the string (v0), or
            // before the 17h<hash>E of the legacy mangling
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
            let mut info = DlInfo { dli_fname: std::ptr::null(), dli_fbase: std::ptr::null_mut(), dli_sname: std::ptr::null(), dli_saddr: std::ptr::null_mut() };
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

    pub static mut LOG: Vec<String> = Vec::new();
    /// the module running: its g_entities, the size of gentity_t
    pub static mut CUR_ENTS: usize = 0;
    pub static mut ENT_SIZE: usize = 0;
    /// the entity numbers traces hit, picked by the hash
    pub static mut TARGETS: Vec<i32> = Vec::new();
    /// what trap_EntitiesInBox returns
    pub static mut IN_BOX: Vec<i32> = Vec::new();
    pub static mut SALT: u64 = 0;
    pub static mut USERINFO: Vec<u8> = Vec::new();

    pub fn log(s: String) {
        unsafe { LOG.push(s) }
    }

    pub fn mix(h: u64, v: u64) -> u64 {
        let mut x = (h ^ v).wrapping_mul(0x100000001b3);
        x ^= x >> 29;
        x.wrapping_mul(0xbf58476d1ce4e5b9) ^ (x >> 31)
    }

    unsafe fn vbits(v: *const f32) -> [u32; 3] {
        if v.is_null() {
            return [0xffff_ffff; 3];
        }
        [(*v).to_bits(), (*v.add(1)).to_bits(), (*v.add(2)).to_bits()]
    }

    unsafe fn ent_index(p: isize) -> String {
        let d = p as usize;
        if d >= CUR_ENTS && d < CUR_ENTS + ENT_SIZE * 1024 {
            format!("ent{}", (d - CUR_ENTS) / ENT_SIZE)
        } else {
            format!("ptr?")
        }
    }

    unsafe fn cstr(p: isize) -> String {
        if p == 0 {
            return "NULL".into();
        }
        CStr::from_ptr(p as *const c_char).to_string_lossy().into_owned()
    }

    unsafe fn synth_trace(res: *mut q3game::trace_t, a: *mut isize) {
        let start = *a.add(2) as *const f32;
        let mins = *a.add(3) as *const f32;
        let maxs = *a.add(4) as *const f32;
        let end = *a.add(5) as *const f32;
        let pass = *a.add(6) as i32;
        let mask = *a.add(7) as i32;
        let mut h = SALT;
        for v in [start, mins, maxs, end] {
            for b in vbits(v) {
                h = mix(h, b as u64);
            }
        }
        h = mix(h, pass as u32 as u64);
        h = mix(h, mask as u32 as u64);
        log(format!(
            "trace {:x?} {:x?} {:x?} {:x?} {pass} {mask:#x}",
            vbits(start),
            vbits(mins),
            vbits(maxs),
            vbits(end)
        ));
        let mut tr: q3game::trace_t = std::mem::zeroed();
        tr.fraction = match h % 8 {
            0 | 1 => 1.0,
            2 => 0.0,
            _ => ((h >> 8) % 1000) as f32 / 1000.0,
        };
        tr.startsolid = ((h >> 40) % 23 == 0) as q3game::qboolean;
        tr.allsolid = ((h >> 40) % 23 == 0 && (h >> 45) % 2 == 0) as q3game::qboolean;
        for k in 0..3 {
            tr.endpos[k] = *start.add(k) + tr.fraction * (*end.add(k) - *start.add(k));
        }
        let n = [
            ((h >> 16) & 0xff) as f32 - 128.0,
            ((h >> 24) & 0xff) as f32 - 128.0,
            ((h >> 32) & 0xff) as f32 - 100.0,
        ];
        let len = ((n[0] * n[0] + n[1] * n[1] + n[2] * n[2]) as f64).sqrt() as f32;
        for k in 0..3 {
            tr.plane.normal[k] = if len > 0.0 { n[k] / len } else { 0.0 };
        }
        tr.surfaceFlags = match (h >> 48) % 10 {
            0 => q3game::SURF_NOIMPACT,
            1 => q3game::SURF_METALSTEPS,
            _ => 0,
        };
        tr.contents = if (h >> 52) % 3 == 0 { q3game::CONTENTS_BODY } else { q3game::CONTENTS_SOLID };
        tr.entityNum = if tr.fraction == 1.0 {
            q3game::ENTITYNUM_NONE
        } else if TARGETS.is_empty() {
            q3game::ENTITYNUM_WORLD
        } else {
            TARGETS[((h >> 56) as usize) % TARGETS.len()]
        };
        *res = tr;
    }

    pub unsafe extern "C" fn handler(a: *mut isize) -> isize {
        use q3game as g;
        let n = *a as g::gameImport_t;
        match n {
            g::G_PRINT => {
                log(format!("print {}", cstr(*a.add(1))));
                0
            }
            g::G_ERROR => {
                let s = cstr(*a.add(1));
                eprintln!("G_Error: {s}");
                std::process::abort();
            }
            g::G_MILLISECONDS => 0,
            g::G_CVAR_VARIABLE_INTEGER_VALUE => {
                log(format!("cvar {}", cstr(*a.add(1))));
                0
            }
            g::G_LOCATE_GAME_DATA => {
                log(format!("locate {}", *a.add(2)));
                0
            }
            g::G_SEND_SERVER_COMMAND => {
                log(format!("svcmd {} {}", *a.add(1) as c_int, cstr(*a.add(2))));
                0
            }
            g::G_SET_CONFIGSTRING => {
                log(format!("cs {} {}", *a.add(1) as c_int, cstr(*a.add(2))));
                0
            }
            g::G_GET_CONFIGSTRING => {
                let buf = *a.add(2) as *mut u8;
                if *a.add(3) as c_int > 0 {
                    *buf = 0;
                }
                0
            }
            g::G_GET_USERINFO => {
                let buf = *a.add(2) as *mut u8;
                let size = *a.add(3) as c_int as usize;
                let n = USERINFO.len().min(size - 1);
                std::ptr::copy_nonoverlapping(USERINFO.as_ptr(), buf, n);
                *buf.add(n) = 0;
                log(format!("userinfo {}", *a.add(1) as c_int));
                0
            }
            g::G_LINKENTITY => {
                log(format!("link {}", ent_index(*a.add(1))));
                0
            }
            g::G_UNLINKENTITY => {
                log(format!("unlink {}", ent_index(*a.add(1))));
                0
            }
            g::G_TRACE | g::G_TRACECAPSULE => {
                synth_trace(*a.add(1) as *mut q3game::trace_t, a);
                0
            }
            g::G_POINT_CONTENTS => {
                let p = *a.add(1) as *const f32;
                let mut h = mix(SALT, 77);
                for b in vbits(p) {
                    h = mix(h, b as u64);
                }
                let c = match h % 6 {
                    0 => q3game::CONTENTS_NODROP as c_int,
                    1 => q3game::CONTENTS_LAVA,
                    _ => 0,
                };
                log(format!("contents {:x?} {} -> {c:#x}", vbits(p), *a.add(2) as c_int));
                c as isize
            }
            g::G_ENTITIES_IN_BOX => {
                let list = *a.add(3) as *mut c_int;
                let max = *a.add(4) as c_int as usize;
                log(format!(
                    "inbox {:x?} {:x?} {max}",
                    vbits(*a.add(1) as *const f32),
                    vbits(*a.add(2) as *const f32)
                ));
                let n = IN_BOX.len().min(max);
                for i in 0..n {
                    *list.add(i) = IN_BOX[i];
                }
                n as isize
            }
            g::G_FS_WRITE | g::G_FS_FOPEN_FILE | g::G_FS_FCLOSE_FILE => 0,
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
                4 => f32::from_bits(self.next() as u32 & 0x80ff_ffff), // tiny
                _ => ((self.next() >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0) as f32 * scale,
            }
        }
        pub fn v(&mut self, scale: f32) -> [f32; 3] {
            [self.f(scale), self.f(scale), self.f(scale)]
        }
    }

    pub fn fnv(s: &[u8]) -> u64 {
        let mut h = 0xcbf29ce484222325u64;
        for &b in s {
            h = (h ^ b as u64).wrapping_mul(0x100000001b3);
        }
        h
    }

    /// The first difference between two snapshots, for the failure message.
    pub fn first_diff(a: &[String], b: &[String]) -> String {
        for i in 0..a.len().max(b.len()) {
            let x = a.get(i).map(|s| s.as_str()).unwrap_or("<none>");
            let y = b.get(i).map(|s| s.as_str()).unwrap_or("<none>");
            if x != y {
                let from = i.saturating_sub(3);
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
    include!("g_weapon_units.in");

    unsafe fn mp_client(_c: &mut GClient, _r: &mut Rng, _time: c_int) {}
    fn mp_ent_fields() -> Vec<(&'static str, usize)> {
        vec![]
    }
    fn mp_client_fields() -> Vec<(&'static str, usize)> {
        vec![]
    }
    fn client_ptrs() -> Vec<(usize, P)> {
        offs!(GClient, hook: Ent, areabits: Ent)
    }
    unsafe fn mp_act(m: &M, r: &mut Rng) -> String {
        pure(m, r)
    }
}

mod mp {
    use q3game_mp as g;
    const MP: bool = true;
    include!("g_weapon_units.in");

    unsafe fn mp_client(c: &mut GClient, r: &mut Rng, time: c_int) {
        if r.chance(5) {
            c.invulnerabilityTime = time + r.range(-100, 5000);
        }
    }
    fn mp_ent_fields() -> Vec<(&'static str, usize)> {
        names!(GEnt, kamikazeTime, kamikazeShockTime)
    }
    fn mp_client_fields() -> Vec<(&'static str, usize)> {
        names!(GClient, persistantPowerup, portalID, ammoTimes, invulnerabilityTime)
    }
    fn client_ptrs() -> Vec<(usize, P)> {
        offs!(GClient, hook: Ent, persistantPowerup: Ent, areabits: Ent)
    }
    /// Team Arena's own: kamikaze, nails, prox mines, the invulnerability
    /// sphere, cubes and persistant powerups.
    unsafe fn mp_act(m: &M, r: &mut Rng) -> String {
        let e = client_ent(m, r);
        let mut a = r.v(2000.0);
        let mut b = r.v(1.0);
        let mut c = r.v(1.0);
        let mut d = r.v(1.0);
        let mut out = [[0f32; 3]; 2];
        match r.below(6) {
            0 => {
                let f: EntFn = m.f("G_StartKamikaze");
                f(e);
                "G_StartKamikaze".into()
            }
            1 => {
                let f: unsafe extern "C" fn(*mut GEnt, *mut f32, *mut f32, *mut f32, *mut f32) -> *mut GEnt =
                    m.f("fire_nail");
                f(e, a.as_mut_ptr(), b.as_mut_ptr(), c.as_mut_ptr(), d.as_mut_ptr());
                "fire_nail".into()
            }
            2 => {
                let f: FireFn = m.f("fire_prox");
                f(e, a.as_mut_ptr(), b.as_mut_ptr());
                "fire_prox".into()
            }
            3 => {
                let f: unsafe extern "C" fn(*mut GEnt, *mut f32, *mut f32, *mut f32, *mut f32) -> c_int =
                    m.f("G_InvulnerabilityEffect");
                let t = rand_ent(m, r, false);
                let n0 = r.chance(4);
                let n1 = r.chance(4);
                for k in 0..3 {
                    a[k] = (*t).r.currentOrigin[k] + r.f(80.0);
                }
                let (o0, o1) = out.split_at_mut(1);
                let p0 = if n0 { null_mut() } else { o0[0].as_mut_ptr() };
                let p1 = if n1 { null_mut() } else { o1[0].as_mut_ptr() };
                let n = f(t, b.as_mut_ptr(), a.as_mut_ptr(), p0, p1);
                log(format!("invul {n} {:x?} {:x?}", out[0].map(f32::to_bits), out[1].map(f32::to_bits)));
                "G_InvulnerabilityEffect".into()
            }
            4 => {
                let f: EntFn = m.f("TossClientCubes");
                (*(*e).client).ps.generic1 = r.range(0, 4);
                f(e);
                "TossClientCubes".into()
            }
            _ => {
                let f: EntFn = m.f("TossClientPersistantPowerups");
                f(e);
                "TossClientPersistantPowerups".into()
            }
        }
    }
}

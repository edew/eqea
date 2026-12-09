//! g_mover.c, g_misc.c, g_trigger.c and g_target.c (baseq3), the parts
//! that can run in isolation: id's C module and the Rust module, loaded
//! side by side, get the same entities, spawn variables and level state,
//! one function is called in each, and the entities, the syscalls they
//! made and the results must agree.
//!
//! The engine side is a stub (handler below): trap_SetBrushModel sets the
//! case's bounding box, trap_LinkEntity sets absmin/absmax from the origin,
//! trap_Trace and trap_EntitiesInBox answer from the case's data (the
//! trace from a hash of its arguments, so both modules see the same answer
//! to the same question), configstrings are a table per module.
use proptest::prelude::*;
use q3game as g;
use q3ref_game::*;
use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::mem::{offset_of, size_of};
use std::ptr::null_mut;
use std::sync::Mutex;

type Ent = g::gentity_t;
type EntFn = unsafe extern "C" fn(*mut Ent);

extern "C" {
    fn srand(seed: u32);
    fn dladdr(addr: *const c_void, info: *mut DlInfo) -> c_int;
}
#[repr(C)]
struct DlInfo {
    dli_fname: *const c_char,
    dli_fbase: *mut c_void,
    dli_sname: *const c_char,
    dli_saddr: *mut c_void,
}

/// A module's ELF symbol table (.symtab, not only the exported .dynsym:
/// the Rust cdylib exports only Rust's symbols, so the globals of the C
/// still compiled into it, level and g_entities, are local there).
struct Syms {
    base: usize,
    by_name: HashMap<String, u64>,
    by_addr: HashMap<u64, String>,
}

fn rd<const N: usize>(b: &[u8], at: usize) -> [u8; N] {
    b[at..at + N].try_into().unwrap()
}

/// A symbol's own name: the last identifier of a Rust v0 mangled name,
/// the C name without GCC's .isra/.constprop suffixes.
fn plain(name: &str) -> String {
    if let Some(r) = name.strip_prefix("_R") {
        let b = r.as_bytes();
        for i in 0..b.len() {
            if b[i].is_ascii_digit() && (i == 0 || !b[i - 1].is_ascii_digit()) {
                let mut j = i;
                while j < b.len() && b[j].is_ascii_digit() {
                    j += 1;
                }
                if let Ok(n) = r[i..j].parse::<usize>() {
                    if j + n == b.len() {
                        return r[j..].to_string();
                    }
                }
            }
        }
        return name.to_string();
    }
    name.split('.').next().unwrap().to_string()
}

impl Syms {
    fn load(m: &Module) -> Syms {
        let mut info: DlInfo = unsafe { std::mem::zeroed() };
        assert!(unsafe { dladdr(m.sym("dllEntry"), &mut info) } != 0);
        let b = std::fs::read(&m.path).unwrap();
        let shoff = u64::from_le_bytes(rd(&b, 0x28)) as usize;
        let shnum = u16::from_le_bytes(rd(&b, 0x3c)) as usize;
        let sh = |i: usize| shoff + i * 64;
        let (mut by_name, mut by_addr) = (HashMap::new(), HashMap::new());
        for i in 0..shnum {
            if u32::from_le_bytes(rd(&b, sh(i) + 4)) != 2 {
                continue; // SHT_SYMTAB
            }
            let off = u64::from_le_bytes(rd(&b, sh(i) + 24)) as usize;
            let size = u64::from_le_bytes(rd(&b, sh(i) + 32)) as usize;
            let link = u32::from_le_bytes(rd(&b, sh(i) + 40)) as usize;
            let stroff = u64::from_le_bytes(rd(&b, sh(link) + 24)) as usize;
            for k in 0..size / 24 {
                let at = off + k * 24;
                let name = u32::from_le_bytes(rd(&b, at)) as usize;
                let kind = b[at + 4] & 15; // STT_OBJECT 1, STT_FUNC 2
                let value = u64::from_le_bytes(rd(&b, at + 8));
                if name == 0 || value == 0 || (kind != 1 && kind != 2) {
                    continue;
                }
                let end = b[stroff + name..].iter().position(|c| *c == 0).unwrap();
                let n = String::from_utf8_lossy(&b[stroff + name..stroff + name + end]).into_owned();
                by_name.entry(n.clone()).or_insert(value);
                if kind == 2 {
                    by_addr.entry(value).or_insert_with(|| plain(&n));
                }
            }
        }
        assert!(!by_name.is_empty(), "{}: no .symtab", m.path.display());
        Syms { base: info.dli_fbase as usize, by_name, by_addr }
    }

    fn addr(&self, name: &str) -> *mut c_void {
        let v = self.by_name.get(name).unwrap_or_else(|| panic!("no symbol {name}"));
        (self.base + *v as usize) as *mut c_void
    }

    fn fn_name(&self, p: usize) -> String {
        if p == 0 {
            return "-".into();
        }
        self.by_addr.get(&((p - self.base) as u64)).cloned().unwrap_or_else(|| "?".into())
    }
}

/// One module: its globals and the clients the cases give to entities.
struct Side {
    m: Module,
    syms: Syms,
    ents: *mut Ent,
    level: *mut g::level_locals_t,
    clients: Vec<Box<g::gclient_t>>,
}

/// The engine stub's state; only touched with LOCK held.
struct Stub {
    side: usize,
    bases: [usize; 2],
    log: [Vec<String>; 2],
    cs: [HashMap<i32, CString>; 2],
    bbox: [f32; 6],
    in_box: Vec<c_int>,
    trace_seed: u64,
}
static LOCK: Mutex<()> = Mutex::new(());
static mut STUB: Option<Stub> = None;
static mut SIDES: Option<[Side; 2]> = None;

const NENTS: usize = 128;
const SUBJECT: usize = 64; // first non-client entity

unsafe fn stub() -> &'static mut Stub {
    (*std::ptr::addr_of_mut!(STUB)).as_mut().unwrap()
}
unsafe fn sides() -> &'static mut [Side; 2] {
    (*std::ptr::addr_of_mut!(SIDES)).as_mut().unwrap()
}

/// An entity pointer as "e<index>" of whichever module it belongs to.
unsafe fn ent_name(p: usize) -> String {
    if p == 0 {
        return "null".into();
    }
    for b in stub().bases {
        if p >= b && p < b + 1024 * size_of::<Ent>() {
            let off = p - b;
            let (i, f) = (off / size_of::<Ent>(), off % size_of::<Ent>());
            return if f == 0 { format!("e{i}") } else { format!("e{i}+{f}") };
        }
    }
    "foreign".into()
}

/// A float's bits, every NaN as one: which NaN an operation on two NaNs
/// gives depends on the compiler's operand order (gcc -O2 and rustc differ
/// in release), and the trace stub hashes these bits.
fn nb(x: f32) -> u32 {
    if x.is_nan() { 0x7fc0_0000 } else { x.to_bits() }
}

unsafe fn vec3(p: isize) -> [u32; 3] {
    if p == 0 {
        return [0; 3];
    }
    let v = p as *const f32;
    [nb(*v), nb(*v.add(1)), nb(*v.add(2))]
}

unsafe fn cstr(p: isize) -> String {
    if p == 0 {
        "(null)".into()
    } else {
        CStr::from_ptr(p as *const c_char).to_string_lossy().into_owned()
    }
}

fn hash(words: &[u64]) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for w in words {
        h ^= *w;
        h = h.wrapping_mul(0x100000001b3);
        h ^= h >> 29;
    }
    h
}

unsafe extern "C" fn handler(a: *mut isize) -> isize {
    let st = stub();
    let side = st.side;
    let a = std::slice::from_raw_parts(a, 16);
    let n = a[0] as g::gameImport_t;
    let rec = match n {
        g::G_PRINT => format!("print {:?}", cstr(a[1])),
        g::G_ERROR => panic!("G_Error: {}", cstr(a[1])),
        g::G_MILLISECONDS => return 0,
        g::G_LOCATE_GAME_DATA => format!("locate {}", a[2]),
        g::G_GET_CONFIGSTRING => {
            let s = st.cs[side].get(&(a[1] as i32)).cloned().unwrap_or_default();
            let b = s.as_bytes_with_nul();
            let len = b.len().min(a[3] as usize);
            std::ptr::copy_nonoverlapping(b.as_ptr() as *const c_char, a[2] as *mut c_char, len);
            *(a[2] as *mut c_char).add(len - 1) = 0;
            return 0;
        }
        g::G_SET_CONFIGSTRING => {
            st.cs[side].insert(a[1] as i32, CString::new(cstr(a[2])).unwrap());
            format!("cs {} {:?}", a[1], cstr(a[2]))
        }
        g::G_SET_BRUSH_MODEL => {
            let e = a[1] as *mut Ent;
            (*e).r.mins.copy_from_slice(&st.bbox[..3]);
            (*e).r.maxs.copy_from_slice(&st.bbox[3..]);
            (*e).r.bmodel = 1;
            (*e).r.contents = -1;
            format!("brush {} {:?}", ent_name(a[1] as usize), cstr(a[2]))
        }
        g::G_LINKENTITY => {
            let e = a[1] as *mut Ent;
            (*e).r.linked = 1;
            for i in 0..3 {
                (*e).r.absmin[i] = (*e).r.currentOrigin[i] + (*e).r.mins[i] - 1.0;
                (*e).r.absmax[i] = (*e).r.currentOrigin[i] + (*e).r.maxs[i] + 1.0;
            }
            format!("link {}", ent_name(a[1] as usize))
        }
        g::G_UNLINKENTITY => {
            (*(a[1] as *mut Ent)).r.linked = 0;
            format!("unlink {}", ent_name(a[1] as usize))
        }
        g::G_SEND_SERVER_COMMAND => format!("cmd {} {:?}", a[1] as c_int, cstr(a[2])),
        g::G_ADJUST_AREA_PORTAL_STATE => format!("portal {} {}", ent_name(a[1] as usize), a[2] as c_int),
        g::G_ENTITIES_IN_BOX => {
            let list = a[3] as *mut c_int;
            let k = st.in_box.len().min(a[4] as usize);
            for (i, x) in st.in_box[..k].iter().enumerate() {
                *list.add(i) = *x;
            }
            let r = format!("inbox {:?} {:?}", vec3(a[1]), vec3(a[2]));
            st.log[side].push(r);
            return k as isize;
        }
        g::G_TRACE => {
            let (s, mi, ma, e) = (vec3(a[2]), vec3(a[3]), vec3(a[4]), vec3(a[5]));
            let mut w: Vec<u64> = vec![st.trace_seed, a[6] as u32 as u64, a[7] as u32 as u64];
            w.extend(s.iter().chain(&mi).chain(&ma).chain(&e).map(|x| *x as u64));
            let h = hash(&w);
            let tr = a[1] as *mut g::trace_t;
            std::ptr::write_bytes(tr, 0, 1);
            (*tr).startsolid = (h % 3 == 0) as q3game::qboolean;
            (*tr).fraction = if (h >> 8) % 2 == 0 { 1.0 } else { 0.25 };
            (*tr).entityNum = ((h >> 16) % 4) as c_int + SUBJECT as c_int;
            if a[5] != 0 {
                (*tr).endpos.copy_from_slice(std::slice::from_raw_parts(a[5] as *const f32, 3));
            }
            format!("trace {s:?} {mi:?} {ma:?} {e:?} {} {}", a[6] as c_int, a[7] as c_int)
        }
        _ => format!("syscall {n}"),
    };
    st.log[side].push(rec);
    0
}

fn init() {
    unsafe {
        if (*std::ptr::addr_of!(SIDES)).is_some() {
            return;
        }
        STUB = Some(Stub {
            side: 0,
            bases: [0; 2],
            log: [vec![], vec![]],
            cs: [HashMap::new(), HashMap::new()],
            bbox: [0.0; 6],
            in_box: vec![],
            trace_seed: 0,
        });
        q3rg_set_handler(handler);
        let mk = |m: Module| {
            let de: unsafe extern "C" fn(unsafe extern "C" fn(isize, ...) -> isize) = m.func("dllEntry");
            de(q3rg_syscall);
            let syms = Syms::load(&m);
            Side {
                ents: syms.addr("g_entities") as *mut Ent,
                level: syms.addr("level") as *mut g::level_locals_t,
                clients: (0..8).map(|_| Box::new(std::mem::zeroed())).collect(),
                syms,
                m,
            }
        };
        let c = mk(Module::load(c_module_path(false)));
        let r = mk(Module::load(rust_module_path(false)));
        stub().bases = [c.ents as usize, r.ents as usize];
        SIDES = Some([c, r]);
    }
}

fn bytes<T>(v: &T) -> &[u8] {
    unsafe { std::slice::from_raw_parts(v as *const T as *const u8, size_of::<T>()) }
}

fn f(v: &[f32]) -> Vec<u32> {
    v.iter().map(|x| nb(*x)).collect()
}

fn nb3(v: &mut [f32; 3]) {
    for x in v.iter_mut() {
        *x = f32::from_bits(nb(*x));
    }
}

/// An entityState_t with every NaN of its float fields as one NaN, as nb:
/// a mover whose angles are NaN (TR_SINE with trDuration 0 divides by 0)
/// rotates its riders through AngleVectors and G_RotatePoint, whose sums
/// of NaNs give the NaN of whichever operand the compiler put first (gcc
/// -O2 and rustc commute addss differently), so only "a NaN" is the C's.
fn es_nb(s: &g::entityState_t) -> g::entityState_t {
    let mut c = *s;
    for v in [&mut c.pos.trBase, &mut c.pos.trDelta, &mut c.apos.trBase, &mut c.apos.trDelta] {
        nb3(v);
    }
    for v in [&mut c.origin, &mut c.origin2, &mut c.angles, &mut c.angles2] {
        nb3(v);
    }
    c
}

/// An entityShared_t's float fields as es_nb.
fn r_nb(r: &g::entityShared_t) -> g::entityShared_t {
    let mut c = *r;
    c.s = es_nb(&r.s);
    for v in [&mut c.mins, &mut c.maxs, &mut c.absmin, &mut c.absmax, &mut c.currentOrigin, &mut c.currentAngles] {
        nb3(v);
    }
    c
}

/// Everything g_mover.c & co. touch in an entity, pointers as names.
unsafe fn snapshot(side: usize, i: usize) -> String {
    let s = &sides()[side];
    let e = &*s.ents.add(i);
    let cl = if e.client.is_null() {
        "-".to_string()
    } else {
        let ps = &(*e.client).ps;
        format!(
            "ps origin {:?} vel {:?} da {:?} pm_time {} pm_flags {} eFlags {} powerups {:?}",
            f(&ps.origin),
            f(&ps.velocity),
            ps.delta_angles,
            ps.pm_time,
            ps.pm_flags,
            ps.eFlags,
            ps.powerups
        )
    };
    let fp = |x: Option<usize>| s.syms.fn_name(x.unwrap_or(0));
    format!(
        "e{i}: s {:?}\n r {:?}\n inuse {} class {} flags {} spawnflags {} mover {} snd {} {} {} {} {} pos1 {:?} pos2 {:?} \
         speed {:x} wait {:x} random {:x} movedir {:?} nextthink {} damage {} takedamage {} count {} health {} \
         noise {} timestamp {} fly {} parent {} nextTrain {} enemy {} activator {} teamchain {} \
         think {} reached {} blocked {} touch {} use {} die {}\n client {}",
        bytes(&es_nb(&e.s)),
        bytes(&r_nb(&e.r)),
        e.inuse,
        cstr(e.classname as isize),
        e.flags,
        e.spawnflags,
        e.moverState,
        e.soundPos1,
        e.sound1to2,
        e.sound2to1,
        e.soundPos2,
        e.soundLoop,
        f(&e.pos1),
        f(&e.pos2),
        nb(e.speed),
        nb(e.wait),
        nb(e.random),
        f(&e.movedir),
        e.nextthink,
        e.damage,
        e.takedamage,
        e.count,
        e.health,
        e.noise_index,
        e.timestamp,
        e.fly_sound_debounce_time,
        ent_name(e.parent as usize),
        ent_name(e.nextTrain as usize),
        ent_name(e.enemy as usize),
        ent_name(e.activator as usize),
        ent_name(e.teamchain as usize),
        fp(e.think.map(|x| x as usize)),
        fp(e.reached.map(|x| x as usize)),
        fp(e.blocked.map(|x| x as usize)),
        fp(e.touch.map(|x| x as usize)),
        fp(e.use_.map(|x| x as usize)),
        fp(e.die.map(|x| x as usize)),
        cl
    )
}

/// G_RunMover on the subject and its team (run_mover).
fn run_mover_case(lc: &LevelCase, ents: &[EntCase], team: bool) -> Result<(), TestCaseError> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    init();
    let nm = names(ents.len());
    unsafe {
        setup(lc, ents, &nm);
        make_team(ents.len(), team);
        run("G_RunMover", lc, ents.len(), |s| {
            let f: EntFn = s.m.func("G_RunMover");
            f(s.ents.add(SUBJECT));
            String::new()
        })
    }
}

/// run_mover's case of a full-suite run: a TR_LINEAR_STOP mover whose
/// angles are TR_SINE with trDuration 0 (0/0: NaN angles) carries an
/// entity standing on it. Rotating the rider by NaN angles left NaNs in
/// its pos.trBase whose sign bits differ (the C's +NaN, the Rust's -NaN in
/// trBase[2]); es_nb compares them as NaNs.
#[test]
fn run_mover_nan_rider() {
    let lc = LevelCase { time: 0, previous: 0, gravity: 800.0, vars: vec![], bbox: [0.0; 6], trace_seed: 3783562542570, rand_seed: 0 };
    let ent = |tr_type, tr_duration, ground, physics| EntCase {
        origin: [0.0; 3],
        angles: [0.0; 3],
        speed: 0.0,
        wait: 0.0,
        random: 0.0,
        spawnflags: 0,
        damage: 0,
        health: 0,
        count: 0,
        flags: 0,
        mover_state: 0,
        tr_type,
        tr_time: 0,
        tr_duration,
        pos1: [0.0; 3],
        pos2: [0.0; 3],
        eflags: 0,
        etype: 0,
        ground,
        has_target: false,
        has_targetname: false,
        client: false,
        client_origin: [0.0; 3],
        delta_yaw: 0,
        physics,
    };
    let ents = [ent(3, -1, -1, false), ent(0, 0, SUBJECT as i32, true)];
    run_mover_case(&lc, &ents, false).unwrap();
}

/// A random entity: what the map's spawn fields and earlier play could
/// have left in it.
#[derive(Debug, Clone)]
struct EntCase {
    origin: [f32; 3],
    angles: [f32; 3],
    speed: f32,
    wait: f32,
    random: f32,
    spawnflags: i32,
    damage: i32,
    health: i32,
    count: i32,
    flags: i32,
    mover_state: i32,
    tr_type: i32,
    tr_time: i32,
    tr_duration: i32,
    pos1: [f32; 3],
    pos2: [f32; 3],
    eflags: i32,
    etype: i32,
    ground: i32,
    has_target: bool,
    has_targetname: bool,
    client: bool,
    client_origin: [f32; 3],
    delta_yaw: i32,
    physics: bool,
}

fn small_f() -> impl Strategy<Value = f32> {
    prop_oneof![
        3 => Just(0.0f32),
        6 => -300.0f32..300.0,
        2 => (-8i32..8).prop_map(|x| x as f32 * 45.0),
        1 => prop_oneof![Just(-1.0f32), Just(1.0), Just(0.5), Just(1e7), Just(-1e-3)],
    ]
}
fn v3() -> impl Strategy<Value = [f32; 3]> {
    [small_f(), small_f(), small_f()]
}

fn ent_case() -> impl Strategy<Value = EntCase> {
    (
        (v3(), v3(), small_f(), small_f(), small_f(), 0i32..32, -2i32..10, -1i32..3),
        (0i32..3, 0i32..3, 0i32..2048, 0i32..6, -500i32..5000, -10i32..3000, v3(), v3()),
        (any::<bool>(), 0i32..6, prop_oneof![Just(-1i32), Just(SUBJECT as i32), 60i32..70], any::<bool>(), any::<bool>()),
        (any::<bool>(), v3(), -40000i32..40000, any::<bool>(), 0i32..4),
    )
        .prop_map(|(a, b, c, d)| EntCase {
            origin: a.0,
            angles: a.1,
            speed: a.2,
            wait: a.3,
            random: a.4,
            spawnflags: a.5,
            damage: a.6,
            health: a.7,
            count: b.0,
            flags: if b.1 == 1 { 1024 } else { 0 },
            mover_state: d.4,
            tr_type: b.3,
            tr_time: b.4,
            tr_duration: b.5,
            pos1: b.6,
            pos2: b.7,
            eflags: if c.0 { 1024 } else { 0 },
            etype: c.1,
            ground: c.2,
            has_target: c.3,
            has_targetname: c.4,
            client: d.0,
            client_origin: d.1,
            delta_yaw: d.2,
            physics: d.3,
        })
}

// Strings the entities point to: shared by both modules, alive for the test.
fn leak(s: &str) -> *mut c_char {
    CString::new(s).unwrap().into_raw()
}

/// The level and the spawn variables of a case.
#[derive(Debug, Clone)]
struct LevelCase {
    time: i32,
    previous: i32,
    gravity: f32,
    vars: Vec<(&'static str, String)>,
    bbox: [f32; 6],
    trace_seed: u64,
    rand_seed: u32,
}

fn level_case() -> impl Strategy<Value = LevelCase> {
    let keys = prop::sample::subsequence(
        vec!["speed", "wait", "lip", "dmg", "health", "height", "phase", "light", "color", "noise", "random", "roll", "delay"],
        0..8,
    );
    (
        0i32..100000,
        0i32..200,
        prop_oneof![Just(800.0f32), 0.0f32..2000.0, Just(-100.0)],
        keys,
        prop::collection::vec(small_f(), 3),
        (v3(), v3()),
        any::<u64>(),
        any::<u32>(),
    )
        .prop_map(|(time, dt, gravity, keys, vals, (lo, hi), trace_seed, rand_seed)| {
            let vars = keys
                .into_iter()
                .map(|k| {
                    let v = match k {
                        "color" => format!("{} {} {}", vals[0] / 300.0, vals[1] / 300.0, vals[2]),
                        "noise" if vals[0] > 0.0 => "*falling1.wav".to_string(),
                        "noise" => "sound/world/x".to_string(),
                        _ => format!("{}", vals[0]),
                    };
                    (k, v)
                })
                .collect();
            let bbox = [lo[0].min(hi[0]), lo[1].min(hi[1]), lo[2].min(hi[2]), lo[0].max(hi[0]), lo[1].max(hi[1]), lo[2].max(hi[2])];
            LevelCase { time, previous: time - dt, gravity, vars, bbox, trace_seed, rand_seed }
        })
}

/// Sets up both modules: entities SUBJECT.. from `ents` (index SUBJECT +
/// k), everything else up to NENTS zeroed, the level and the stub.
unsafe fn setup(lc: &LevelCase, ents: &[EntCase], names: &[(*mut c_char, *mut c_char)]) {
    let st = stub();
    st.bbox = lc.bbox;
    st.trace_seed = lc.trace_seed;
    st.log = [vec![], vec![]];
    st.cs = [HashMap::new(), HashMap::new()];
    st.in_box = (0..ents.len()).map(|k| (SUBJECT + k) as c_int).collect();
    let vars: Vec<(*mut c_char, *mut c_char)> = lc.vars.iter().map(|(k, v)| (leak(k), leak(v))).collect();
    for (side, s) in sides().iter_mut().enumerate() {
        std::ptr::write_bytes(s.ents, 0, NENTS);
        for c in s.clients.iter_mut() {
            std::ptr::write_bytes(&mut **c as *mut g::gclient_t, 0, 1);
        }
        let l = &mut *s.level;
        l.time = lc.time;
        l.previousTime = lc.previous;
        l.startTime = 0;
        l.spawning = 1;
        l.num_entities = (SUBJECT + ents.len()) as c_int;
        l.locationLinked = 0;
        l.numSpawnVars = vars.len() as c_int;
        for (i, (k, v)) in vars.iter().enumerate() {
            l.spawnVars[i] = [*k, *v];
        }
        (*(s.syms.addr("g_gravity") as *mut g::vmCvar_t)).value = lc.gravity;
        for i in 0..NENTS {
            (*s.ents.add(i)).s.number = i as c_int;
        }
        for (k, c) in ents.iter().enumerate() {
            let i = SUBJECT + k;
            let e = &mut *s.ents.add(i);
            e.inuse = 1;
            e.classname = names[k].0;
            e.s.origin = c.origin;
            e.s.angles = c.angles;
            e.r.currentOrigin = c.origin;
            e.r.mins = [-15.0, -15.0, -24.0];
            e.r.maxs = [15.0, 15.0, 32.0];
            e.r.absmin = [c.origin[0] - 16.0, c.origin[1] - 16.0, c.origin[2] - 25.0];
            e.r.absmax = [c.origin[0] + 16.0, c.origin[1] + 16.0, c.origin[2] + 33.0];
            e.speed = c.speed;
            e.wait = c.wait;
            e.random = c.random;
            e.spawnflags = c.spawnflags;
            e.damage = c.damage;
            e.health = c.health;
            e.count = c.count;
            e.flags = c.flags;
            e.moverState = c.mover_state;
            e.s.pos.trType = c.tr_type as q3game::trType_t;
            e.s.pos.trTime = c.tr_time;
            e.s.pos.trDuration = c.tr_duration;
            e.s.pos.trBase = c.origin;
            e.s.pos.trDelta = c.angles;
            e.s.apos.trType = ((c.tr_type + 1) % 6) as q3game::trType_t;
            e.s.apos.trBase = c.angles;
            e.s.apos.trDelta = c.pos2;
            e.s.apos.trDuration = c.tr_duration + 1;
            e.pos1 = c.pos1;
            e.pos2 = c.pos2;
            e.s.eFlags = c.eflags;
            e.s.eType = c.etype;
            e.s.groundEntityNum = c.ground;
            e.s.weapon = [0, 4, 5, 8][((c.spawnflags >> 2) & 3) as usize]; // none, GL, RL, PG
            e.physicsObject = c.physics as q3game::qboolean;
            e.target = if c.has_target { names[k].1 } else { null_mut() };
            e.targetname = if c.has_targetname { names[(k + ents.len() - 1) % ents.len()].1 } else { null_mut() };
            e.message = names[k].0;
            e.movedir = c.pos1.map(|x| x / 300.0);
            // shooters and lasers aim at their enemy, the next entity
            e.enemy = if c.has_target && c.physics { s.ents.add(SUBJECT + (k + 1) % ents.len()) } else { null_mut() };
            if c.client {
                let cl = &mut *s.clients[k % 8];
                cl.ps.origin = c.client_origin;
                cl.ps.delta_angles[1] = c.delta_yaw;
                cl.sess.sessionTeam = c.damage & 3; // free, red, blue, spectator
                cl.ps.stats[0] = c.health * 50;
                cl.ps.pm_type = c.mover_state % 4;
                e.client = cl;
            }
        }
        let _ = side;
    }
}

/// Runs `call` in each module (stub side set, rand seeded) and compares
/// the entities and the syscalls.
unsafe fn run(what: &str, lc: &LevelCase, nents: usize, call: impl Fn(&Side) -> String) -> Result<(), TestCaseError> {
    let mut out = [String::new(), String::new()];
    for side in 0..2 {
        stub().side = side;
        srand(lc.rand_seed);
        let r = call(&sides()[side]);
        let mut s = format!("{what} -> {r}\nlevel time {}\n", (*sides()[side].level).time);
        let n = ((*sides()[side].level).num_entities as usize).max(SUBJECT + nents).min(NENTS);
        for i in SUBJECT..n {
            s += &snapshot(side, i);
            s.push('\n');
        }
        s += &stub().log[side].join("\n");
        out[side] = s;
    }
    if out[0] != out[1] {
        let (c, r) = (&out[0], &out[1]);
        let diff: Vec<String> = c
            .lines()
            .zip(r.lines())
            .filter(|(a, b)| a != b)
            .take(6)
            .map(|(a, b)| format!("C:    {a}\nRust: {b}"))
            .collect();
        return Err(TestCaseError::fail(format!("{what}: modules differ\n{}\n(C has {} lines, Rust {})", diff.join("\n"), c.lines().count(), r.lines().count())));
    }
    Ok(())
}

fn names(n: usize) -> Vec<(*mut c_char, *mut c_char)> {
    let classes = ["path_corner", "path_corner", "path_corner", "target_location", "path_corner"];
    (0..n).map(|k| (leak(classes[k % classes.len()]), leak(&format!("t{}", (k + 1) % n)))).collect()
}

// The functions of the four files that take one entity: spawn functions
// and the think callbacks.
const ENT_FNS: &[&str] = &[
    "SP_func_door", "SP_func_plat", "SP_func_button", "SP_func_train", "SP_path_corner", "SP_func_static",
    "SP_func_rotating", "SP_func_bobbing", "SP_func_pendulum", "SP_info_camp", "SP_info_null", "SP_info_notnull",
    "SP_light", "SP_misc_teleporter_dest", "SP_misc_model", "SP_misc_portal_surface", "SP_misc_portal_camera",
    "SP_shooter_rocket", "SP_shooter_plasma", "SP_shooter_grenade", "SP_trigger_multiple", "SP_trigger_always",
    "SP_trigger_push", "SP_target_push", "SP_trigger_teleport", "SP_trigger_hurt", "SP_func_timer",
    "SP_target_give", "SP_target_remove_powerups", "SP_target_delay", "SP_target_score", "SP_target_print",
    "SP_target_speaker", "SP_target_laser", "SP_target_teleporter", "SP_target_relay", "SP_target_kill",
    "SP_target_position", "SP_target_location", "InitMover", "Think_SpawnNewDoorTrigger", "Think_MatchTeam",
    "SpawnPlatTrigger", "Think_BeginMoving", "Reached_Train", "Think_SetupTrainTargets", "ReturnToPos1",
    "G_RunMover", "locateCamera", "AimAtTarget", "func_timer_think", "trigger_always_think", "multi_wait",
    "target_laser_think", "target_laser_on", "target_laser_off", "target_laser_start", "Think_Target_Delay",
];

/// Links the case's entities into a team (subject first) when asked.
unsafe fn make_team(n: usize, team: bool) {
    for s in sides().iter_mut() {
        if !team {
            // a slave without a master is not a state the game makes
            for k in 0..n {
                (*s.ents.add(SUBJECT + k)).flags &= !1024;
            }
            continue;
        }
        for k in 0..n {
            let e = &mut *s.ents.add(SUBJECT + k);
            e.teammaster = s.ents.add(SUBJECT);
            e.teamchain = if k + 1 < n { s.ents.add(SUBJECT + k + 1) } else { null_mut() };
            if k > 0 {
                e.flags |= 1024;
            } else {
                e.flags &= !1024;
            }
        }
    }
}

fn config() -> ProptestConfig {
    ProptestConfig { cases: 3000, failure_persistence: None, ..ProptestConfig::default() }
}

proptest! {
    #![proptest_config(config())]

    /// A spawn or think function, then whatever it scheduled (think once,
    /// reached once), on an entity and up to three neighbours.
    #[test]
    fn entity_functions(
        which in 0..ENT_FNS.len(),
        lc in level_case(),
        ents in prop::collection::vec(ent_case(), 1..5),
        team in any::<bool>(),
        follow in any::<bool>(),
    ) {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        init();
        let name = ENT_FNS[which];
        // target_speaker G_Errors without a noise key
        let mut lc = lc;
        if name == "SP_target_speaker" && !lc.vars.iter().any(|(k, _)| *k == "noise") {
            lc.vars.push(("noise", "sound/world/hum".into()));
        }
        let nm = names(ents.len());
        unsafe {
            setup(&lc, &ents, &nm);
            make_team(ents.len(), team);
            run(name, &lc, ents.len(), |s| {
                let fnp: EntFn = s.m.func(name);
                let e = s.ents.add(SUBJECT);
                fnp(e);
                if follow && (*e).inuse != 0 {
                    // the scheduled think and the arrival, as G_RunThink
                    // and G_MoverTeam would call them
                    (*s.level).time += 100;
                    if let Some(t) = (*e).think { if (*e).nextthink > 0 { t(e); } }
                    if (*e).inuse != 0 && ((*e).moverState == 2 || (*e).moverState == 3) {
                        if let Some(r) = (*e).reached { r(e); }
                    }
                }
                String::new()
            })?;
        }
    }

    /// Use and touch callbacks: subject used/touched by a neighbour.
    #[test]
    fn use_touch(
        which in 0..24usize,
        lc in level_case(),
        ents in prop::collection::vec(ent_case(), 2..5),
        team in any::<bool>(),
    ) {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        init();
        const USE: &[&str] = &[
            "Use_BinaryMover", "Use_Shooter", "Use_Multi", "Use_target_push", "hurt_use", "func_timer_use",
            "Use_Target_Give", "Use_target_remove_powerups", "Use_Target_Delay", "Use_Target_Score",
            "Use_Target_Print", "Use_Target_Speaker", "target_laser_use", "target_teleporter_use",
            "target_relay_use",
        ];
        // touch callbacks, and Blocked_Door (other always a client: it
        // reads a non-client's item)
        const TOUCH: &[&str] = &[
            "Touch_DoorTrigger", "Touch_Plat", "Touch_PlatCenterTrigger", "Touch_Button", "Touch_Multi",
            "trigger_push_touch", "trigger_teleporter_touch", "hurt_touch",
        ];
        let name = if which < USE.len() {
            USE[which]
        } else if which < USE.len() + TOUCH.len() {
            TOUCH[which - USE.len()]
        } else {
            "Blocked_Door"
        };
        let mut ents = ents;
        if name == "Blocked_Door" {
            ents[1].client = true;
        }
        // Touch_Item, Team_ReturnFlag, AddScore and G_TeamCommand need a
        // running game: no items, scores or teams here
        if matches!(name, "Use_Target_Give" | "Use_Target_Score" | "Use_Target_Print") {
            for e in ents.iter_mut() { e.client = false; }
        }
        let nm = names(ents.len());
        unsafe {
            setup(&lc, &ents, &nm);
            make_team(ents.len(), team);
            for s in sides().iter_mut() {
                let e = s.ents.add(SUBJECT);
                (*e).parent = e;
            }
            run(name, &lc, ents.len(), |s| {
                let e = s.ents.add(SUBJECT);
                let o = s.ents.add(SUBJECT + 1);
                if which < USE.len() {
                    let f: unsafe extern "C" fn(*mut Ent, *mut Ent, *mut Ent) = s.m.func(name);
                    f(e, o, o);
                } else if name == "Blocked_Door" {
                    let f: unsafe extern "C" fn(*mut Ent, *mut Ent) = s.m.func(name);
                    f(e, o);
                } else {
                    let f: unsafe extern "C" fn(*mut Ent, *mut Ent, *mut g::trace_t) = s.m.func(name);
                    f(e, o, null_mut());
                }
                String::new()
            })?;
        }
    }

    /// SetMoverState on a random mover.
    #[test]
    fn set_mover_state(lc in level_case(), ent in ent_case(), state in 0i32..4, time in -1000i32..100000) {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        init();
        let nm = names(1);
        unsafe {
            setup(&lc, &[ent], &nm);
            run("SetMoverState", &lc, 1, |s| {
                let f: unsafe extern "C" fn(*mut Ent, c_int, c_int) = s.m.func("SetMoverState");
                f(s.ents.add(SUBJECT), state, time);
                String::new()
            })?;
        }
    }

    /// G_MoverPush: a pusher at SUBJECT and the entities in its box, some
    /// riding it, some clients, the traces answering at random.
    #[test]
    fn mover_push(
        lc in level_case(),
        ents in prop::collection::vec(ent_case(), 1..7),
        mv in v3(),
        amove in v3(),
        order in any::<u64>(),
        grid in any::<bool>(),
    ) {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        init();
        let nm = names(ents.len());
        let mut ents = ents;
        let (mut mv, mut amove) = (mv, amove);
        for e in ents.iter_mut().skip(1) {
            // pushed things carry no takedamage; G_Damage returns at once
            e.etype = [1, 1, 0, 2][(e.count as usize) % 4];
        }
        if grid {
            // everything on an 8-unit grid and no rotation, so that boxes
            // touch exactly and the bounds tests decide
            for e in ents.iter_mut() {
                e.origin = e.origin.map(|x| ((x as i32).rem_euclid(9) - 4) as f32 * 8.0);
            }
            mv = mv.map(|x| ((x as i32).rem_euclid(5) - 2) as f32 * 8.0);
            amove = [0.0; 3];
        }
        unsafe {
            setup(&lc, &ents, &nm);
            // a shuffled list, the pusher left in (the engine leaves it
            // out after the unlink; the C does not check)
            let st = stub();
            let n = st.in_box.len();
            for i in (1..n).rev() {
                let j = (hash(&[order, i as u64]) % (i as u64 + 1)) as usize;
                st.in_box.swap(i, j);
            }
            run("G_MoverPush", &lc, ents.len(), |s| {
                let f: unsafe extern "C" fn(*mut Ent, *mut f32, *mut f32, *mut *mut Ent) -> c_int = s.m.func("G_MoverPush");
                let (mut m, mut a) = (mv, amove);
                let pusher = s.ents.add(SUBJECT);
                let pushed = s.syms.addr("pushed") as usize;
                *(s.syms.addr("pushed_p") as *mut usize) = pushed;
                let mut obstacle: *mut Ent = null_mut();
                let r = f(pusher, m.as_mut_ptr(), a.as_mut_ptr(), &mut obstacle);
                let pp = *(s.syms.addr("pushed_p") as *mut usize);
                format!("{r} obstacle {} pushed {}", ent_name(obstacle as usize), (pp - pushed) / size_of::<g::pushed_t>())
            })?;
        }
    }

    /// G_RunMover on a team of movers with no callbacks: G_MoverTeam's
    /// push and back-out.
    #[test]
    fn run_mover(lc in level_case(), ents in prop::collection::vec(ent_case(), 1..5), team in any::<bool>()) {
        run_mover_case(&lc, &ents, team)?;
    }

    /// The rotation helpers.
    #[test]
    fn rotation(angles in v3(), point in v3()) {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        init();
        let mut out = vec![];
        unsafe {
            for s in sides().iter() {
                type M = unsafe extern "C" fn(*mut f32, *mut [f32; 3]);
                type T = unsafe extern "C" fn(*mut [f32; 3], *mut [f32; 3]);
                let cr: M = s.m.func("G_CreateRotationMatrix");
                let tr: T = s.m.func("G_TransposeMatrix");
                let rp: M = s.m.func("G_RotatePoint");
                let (mut a, mut p) = (angles, point);
                let mut m = [[0f32; 3]; 3];
                let mut t = [[0f32; 3]; 3];
                cr(a.as_mut_ptr(), m.as_mut_ptr());
                tr(m.as_mut_ptr(), t.as_mut_ptr());
                rp(p.as_mut_ptr(), t.as_mut_ptr());
                out.push((f(m.as_flattened()), f(t.as_flattened()), f(&p)));
            }
        }
        prop_assert_eq!(&out[0], &out[1]);
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 30000, failure_persistence: None, ..ProptestConfig::default() })]

    /// SP_func_pendulum's period, from the beam length and gravity through
    /// a double frequency: rounding the steps in float instead changes
    /// the period for about one input in 4000.
    #[test]
    fn pendulum(gravity in 0.0f32..2000.0, minz in -700.0f32..0.0, phase in 0.0f32..1.0) {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        init();
        let lc = LevelCase {
            time: 0,
            previous: 0,
            gravity,
            vars: vec![("phase", format!("{phase}"))],
            bbox: [-8.0, -8.0, minz, 8.0, 8.0, 8.0],
            trace_seed: 0,
            rand_seed: 0,
        };
        let mut out = vec![];
        unsafe {
            setup(&lc, &[], &[]);
            for (side, s) in sides().iter().enumerate() {
                stub().side = side;
                let f: EntFn = s.m.func("SP_func_pendulum");
                let e = s.ents.add(SUBJECT);
                f(e);
                out.push(((*e).s.pos.trDuration, (*e).s.apos.trDuration, (*e).s.apos.trTime));
            }
        }
        prop_assert_eq!(out[0], out[1]);
    }
}

// pushed_t is { gentity_t *ent; vec3_t origin, angles; float deltayaw; }
const _: () = assert!(size_of::<g::pushed_t>() == 40 && offset_of!(g::pushed_t, deltayaw) == 32);

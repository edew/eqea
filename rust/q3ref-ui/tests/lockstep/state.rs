//! The two modules' state, compared variable by variable and field by
//! field: every global and static variable the C module's DWARF describes
//! (dwarf.rs) is found in the Rust module by its key (see `Var::key`):
//!
//! - an external variable by its name (the Rust module's global of that
//!   name, in whichever of its modules);
//! - a static of a ported file by its Rust path: `<crate>::<file>::<name>`,
//!   or `<crate>::<file>::<function>::<name>` for a function-local static.
//!
//! The keys also name the data objects pointers point into, so pointers
//! compare across the two address spaces (`PV`).

#![allow(dead_code)]

use std::collections::HashMap;

use crate::dwarf::{Cell, PtrTo, Types, Var, T};
use crate::native::{Native, Sym};

/// A pointer, normalised. Two function pointers are equal when they share a
/// name: a compiler may fold identical functions into one body with several
/// names ("a|b"), which C (gcc -O2) doesn't do.
#[derive(Clone, Eq, Debug)]
pub enum PV {
    Null,
    Func(String),
    Str(Vec<u8>),
    Obj(String, u64),
    /// in the module but in no named object: the bytes of the pointed-to type
    Anon(Vec<u8>),
    /// outside the module (the host's memory)
    Foreign,
}

/// The classes of functions a pointer to one of which may come back as a
/// pointer to another from the Rust module, where rustc's MergeFunctions
/// folds identical functions into one (gcc keeps them apart): the
/// target's own list, and the functions of its C whose definitions are
/// alike token for token once their parameters are renamed in order.
fn classes() -> &'static Vec<Vec<String>> {
    static C: std::sync::OnceLock<Vec<Vec<String>>> = std::sync::OnceLock::new();
    C.get_or_init(|| {
        let t = q3ref_ui::target();
        let mut v: Vec<Vec<String>> =
            t.folded.iter().map(|c| c.iter().map(|s| s.to_string()).collect()).collect();
        let dir = q3ref_ui::oracle_dir().join("code").join(t.src_dir);
        let mut by_body: HashMap<String, Vec<String>> = HashMap::new();
        let mut files: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).collect();
        files.sort();
        for f in files.iter().filter(|p| p.extension().is_some_and(|x| x == "c")) {
            for (name, key) in c_functions(&std::fs::read_to_string(f).unwrap()) {
                by_body.entry(key).or_default().push(name);
            }
        }
        let mut auto: Vec<Vec<String>> = by_body.into_values().filter(|c| c.len() > 1).collect();
        auto.iter_mut().for_each(|c| c.sort());
        auto.sort();
        eprintln!("lockstep: {} classes of C functions alike: {:?}", auto.len(), auto);
        v.extend(auto);
        v
    })
}

/// The C tokens of a source without comments and preprocessor lines.
fn c_tokens(src: &str) -> Vec<String> {
    let b = src.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    let mut bol = true;
    while i < b.len() {
        let c = b[i];
        if c == b'\n' {
            bol = true;
            i += 1;
        } else if c.is_ascii_whitespace() {
            i += 1;
        } else if bol && c == b'#' {
            while i < b.len() && !(b[i] == b'\n' && b[i - 1] != b'\\') {
                i += 1;
            }
        } else if b[i..].starts_with(b"//") {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
        } else if b[i..].starts_with(b"/*") {
            i += 2;
            while i + 1 < b.len() && !b[i..].starts_with(b"*/") {
                i += 1;
            }
            i += 2;
        } else if c == b'"' || c == b'\'' {
            let st = i;
            i += 1;
            while i < b.len() && b[i] != c {
                i += if b[i] == b'\\' { 2 } else { 1 };
            }
            i += 1;
            out.push(src[st..i.min(b.len())].to_string());
            bol = false;
        } else if c.is_ascii_alphanumeric() || c == b'_' {
            let st = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_' || b[i] == b'.') {
                i += 1;
            }
            out.push(src[st..i].to_string());
            bol = false;
        } else {
            out.push((c as char).to_string());
            i += 1;
            bol = false;
        }
    }
    out
}

/// The function definitions of a C file: (name, its definition with the
/// name dropped and the parameters renamed p0, p1 ...).
fn c_functions(src: &str) -> Vec<(String, String)> {
    let t = c_tokens(src);
    let mut out = Vec::new();
    let mut depth = 0;
    let mut i = 0;
    // the tokens since the last top-level ';' or '}': a definition's head
    let mut head_start = 0;
    while i < t.len() {
        match t[i].as_str() {
            "{" if depth == 0 => {
                // name ( params ) {
                let head = &t[head_start..i];
                let close = head.iter().rposition(|x| x == ")");
                let open = close.and_then(|c| {
                    let mut d = 0;
                    (0..=c).rev().find(|&k| {
                        if head[k] == ")" {
                            d += 1;
                        } else if head[k] == "(" {
                            d -= 1;
                        }
                        d == 0
                    })
                });
                let mut j = i + 1;
                let mut d = 1;
                while j < t.len() && d > 0 {
                    if t[j] == "{" {
                        d += 1;
                    } else if t[j] == "}" {
                        d -= 1;
                    }
                    j += 1;
                }
                if let (Some(o), Some(c)) = (open, close) {
                    if c == head.len() - 1 && o > 0 && head[..o].iter().all(|x| x != "=") {
                        let name = head[o - 1].clone();
                        let mut params: Vec<String> = Vec::new();
                        for p in head[o + 1..c].split(|x| x == ",") {
                            if let Some(n) = p.iter().rev().find(|x| x.as_bytes()[0].is_ascii_alphabetic() || x.as_bytes()[0] == b'_') {
                                params.push(n.clone());
                            }
                        }
                        let ren = |x: &String| match params.iter().position(|p| p == x) {
                            Some(k) => format!("p{k}"),
                            None => x.clone(),
                        };
                        let mut key: Vec<String> = head[..o - 1].iter().filter(|x| *x != "static").cloned().collect();
                        key.extend(head[o..].iter().map(ren));
                        key.extend(t[i..j].iter().map(ren));
                        out.push((name, key.join(" ")));
                    }
                }
                i = j;
                head_start = i;
                continue;
            }
            "{" => depth += 1,
            "}" => depth -= 1,
            ";" if depth == 0 => head_start = i + 1,
            _ => {}
        }
        i += 1;
    }
    out
}

fn fold(names: String) -> String {
    let mut all: Vec<&str> = names.split('|').collect();
    for class in classes() {
        if names.split('|').any(|n| class.iter().any(|c| c == n)) {
            all.extend(class.iter().map(|s| s.as_str()));
        }
    }
    all.sort();
    all.dedup();
    all.join("|")
}

impl PartialEq for PV {
    fn eq(&self, o: &PV) -> bool {
        match (self, o) {
            (PV::Null, PV::Null) | (PV::Foreign, PV::Foreign) => true,
            (PV::Func(a), PV::Func(b)) => a.split('|').any(|x| b.split('|').any(|y| x == y)),
            (PV::Str(a), PV::Str(b)) | (PV::Anon(a), PV::Anon(b)) => a == b,
            (PV::Obj(a, i), PV::Obj(b, j)) => a == b && i == j,
            _ => false,
        }
    }
}

impl PV {
    pub fn show(&self) -> String {
        match self {
            PV::Null => "NULL".into(),
            PV::Func(f) => format!("fn {f}"),
            PV::Str(s) => format!("\"{}\"", show_bytes(s)),
            PV::Obj(k, 0) => format!("&{k}"),
            PV::Obj(k, o) => format!("&{k}+{o}"),
            PV::Anon(b) => format!("(anonymous: {})", show_bytes(b)),
            PV::Foreign => "(outside the module)".into(),
        }
    }
}

pub fn show_bytes(b: &[u8]) -> String {
    let mut s = String::new();
    for &c in b {
        match c {
            b'"' => s.push_str("\\\""),
            b'\\' => s.push_str("\\\\"),
            b'\n' => s.push_str("\\n"),
            0x20..=0x7e => s.push(c as char),
            _ => s.push_str(&format!("\\x{c:02x}")),
        }
    }
    s
}

/// The named data objects of one module, by address.
pub struct Objects {
    /// (start, end, key), sorted
    pub list: Vec<(usize, usize, String)>,
    pub by_key: HashMap<String, (usize, usize)>,
}

impl Objects {
    pub fn at(&self, addr: usize) -> Option<(&str, u64)> {
        let i = self.list.partition_point(|o| o.0 <= addr);
        let o = self.list.get(i.checked_sub(1)?)?;
        (addr < o.1.max(o.0 + 1)).then(|| (o.2.as_str(), (addr - o.0) as u64))
    }
}

/// The key of a symbol of the Rust module.
fn rust_key(s: &Sym, c_locals: &HashMap<(String, String), String>, c_globals: &std::collections::HashSet<String>) -> String {
    if s.path.len() >= 3 {
        // a C global by its name, wherever the port's module put it
        if !s.in_fn && c_globals.contains(&s.name) {
            return s.name.clone();
        }
        return s.path[1..].join("::");
    }
    if let Some(f) = &s.file {
        if let Some(k) = c_locals.get(&(f.clone(), s.raw.clone())) {
            return k.clone();
        }
        // a C global the cdylib's version script made local
        if c_globals.contains(&s.name) {
            return s.name.clone();
        }
        return format!("{}::{}", f.trim_end_matches(".c"), s.name);
    }
    s.name.clone()
}

/// When the tests compare the two modules' state (LOCKSTEP_STATE): after
/// every module call (`call`, the default with Q3H_STATE=1), after every
/// step (`step`), or never (`off`, the default: the calls, syscalls and
/// console output are still compared, so a refactor of the Rust module's
/// globals doesn't break the comparison). The state, the syscalls'
/// pointers named by the global they point into, and the baseline of C
/// globals without a Rust counterpart are the module's internal layout:
/// for diagnosis only.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StateMode {
    Call,
    Step,
    Off,
}

impl StateMode {
    pub fn from_env() -> StateMode {
        match std::env::var("LOCKSTEP_STATE").as_deref() {
            Ok("step") => StateMode::Step,
            Ok("off") => StateMode::Off,
            Ok("call") => StateMode::Call,
            Err(_) if q3testkit::state::enabled() => StateMode::Call,
            Err(_) => StateMode::Off,
            Ok(v) => panic!("LOCKSTEP_STATE must be call, step or off, not {v:?}"),
        }
    }
}

pub struct State {
    pub types: Types,
    /// the compared variables: (index into types.vars, C address, Rust address, cells)
    pub vars: Vec<(usize, usize, usize, Vec<Cell>)>,
    pub c_objs: Objects,
    pub r_objs: Objects,
    /// C variables the Rust module has no counterpart of (keys)
    pub unmatched: Vec<String>,
    /// the target's memory pools: (index into types.vars, C address, Rust
    /// address, size), compared by `compare_pool`
    pub pools: Vec<(usize, usize, usize, usize)>,
}

impl State {
    pub fn new(types: Types, c: &Native, r: &Native) -> State {
        // the C module: keys from the DWARF, by address
        let mut c_list = Vec::new();
        let mut c_locals: HashMap<(String, String), String> = HashMap::new();
        let mut c_vars: HashMap<String, usize> = HashMap::new();
        for (i, v) in types.vars.iter().enumerate() {
            let a = c.bias + v.addr as usize;
            let size = types.size(v.ty) as usize;
            c_list.push((a, a + size, v.key()));
            c_vars.insert(v.key(), i);
            if !v.external {
                if let Some((s, 0)) = c.syms.object_at(v.addr as usize) {
                    if let Some(f) = &s.file {
                        c_locals.insert((f.clone(), s.raw.clone()), v.key());
                    }
                }
            }
        }
        // C objects without DWARF (none expected): their symbol names
        for s in &c.syms.objects {
            let a = c.bias + s.value;
            if !c_list.iter().any(|o| o.0 == a) {
                c_list.push((a, a + s.size, s.name.clone()));
            }
        }
        c_list.sort();
        let c_globals: std::collections::HashSet<String> =
            types.vars.iter().filter(|v| v.external).map(|v| v.name.clone()).collect();
        let c_objs = Objects { by_key: c_list.iter().map(|o| (o.2.clone(), (o.0, o.1))).collect(), list: c_list };

        let mut r_list: Vec<(usize, usize, String)> = r
            .syms
            .objects
            .iter()
            .map(|s| (r.bias + s.value, r.bias + s.value + s.size, rust_key(s, &c_locals, &c_globals)))
            .collect();
        r_list.sort();
        let mut by_key: HashMap<String, (usize, usize)> = HashMap::new();
        for o in &r_list {
            by_key.entry(o.2.clone()).or_insert((o.0, o.1));
        }
        let r_objs = Objects { list: r_list, by_key };

        let mut vars = Vec::new();
        let mut unmatched = Vec::new();
        let mut pools = Vec::new();
        let mut bad_size = Vec::new();
        for (i, v) in types.vars.iter().enumerate() {
            let key = v.key();
            let Some(&(ra, re)) = r_objs.by_key.get(&key) else {
                unmatched.push(key);
                continue;
            };
            let size = types.size(v.ty) as usize;
            if re - ra != size {
                // q_shared.c and q_math.c are rust/q3shared's port, not this
                // one: its own layouts (com_token has a byte more)
                if v.file == "q_shared" || v.file == "q_math" {
                    unmatched.push(format!("{key} (size: C {size}, Rust {})", re - ra));
                } else {
                    bad_size.push(format!("{key}: C {size} bytes, Rust {}", re - ra));
                }
                continue;
            }
            if q3ref_ui::target().pools.contains(&key.as_str()) {
                pools.push((i, c.bias + v.addr as usize, ra, size));
                continue;
            }
            let mut cells = Vec::new();
            types.cells(v.ty, 0, &mut cells);
            vars.push((i, c.bias + v.addr as usize, ra, cells));
        }
        assert!(bad_size.is_empty(), "variables whose size differs:\n{}", bad_size.join("\n"));
        unmatched.sort();
        State { types, vars, c_objs, r_objs, unmatched, pools }
    }

    /// Fails when a C variable has no Rust counterpart that `baseline` (the
    /// target's recorded list of such variables, by key) doesn't list: a
    /// Rust global renamed or moved out of the comparison, which would
    /// otherwise only shrink what the test checks. A baseline entry that
    /// has a counterpart now is reported, to be taken off the list.
    pub fn check_unmatched(&self, baseline: &[&str]) {
        // the key without the " (size: C .., Rust ..)" note
        let key = |u: &str| u.split(" (size:").next().unwrap().to_string();
        let grown: Vec<&String> = self.unmatched.iter().filter(|u| !baseline.contains(&key(u).as_str())).collect();
        let shrunk: Vec<&&str> = baseline.iter().filter(|b| !self.unmatched.iter().any(|u| key(u) == **b)).collect();
        if !shrunk.is_empty() {
            eprintln!("lockstep: matched now, take them off the unmatched baseline: {shrunk:?}");
        }
        assert!(
            grown.is_empty(),
            "C variables without a Rust counterpart beyond the recorded baseline (a Rust global \
             renamed, moved or deleted?): {grown:?}"
        );
    }

    /// A pointer value of one module, normalised.
    pub unsafe fn ptr(&self, m: &Native, objs: &Objects, p: usize, to: PtrTo) -> PV {
        if p == 0 {
            return PV::Null;
        }
        if !m.contains(p) {
            return PV::Foreign;
        }
        match to {
            PtrTo::Func => PV::Func(fold(m.func_names(p).unwrap_or_else(|| "?".into()))),
            PtrTo::Char => {
                // into a memory pool: by where (compare_pool compares the
                // bytes there); a pointer left dangling by a pool reset
                // (ui_load: String_Init, then not every user reloaded) points
                // at whatever came next, stale pointers included
                if let Some((k, o)) = objs.at(p) {
                    if q3ref_ui::target().pools.contains(&k) {
                        return PV::Obj(k.to_string(), o);
                    }
                }
                PV::Str(read_str(m, p, 1024))
            }
            PtrTo::Void | PtrTo::Data(_) => {
                if let Some((k, o)) = objs.at(p) {
                    return PV::Obj(k.to_string(), o);
                }
                if let Some(f) = m.func_names(p) {
                    return PV::Func(fold(f));
                }
                let n = match to {
                    PtrTo::Data(t) => self.types.size(t).min(256) as usize,
                    _ => 0,
                };
                PV::Anon(read_bytes(m, p, n))
            }
        }
    }

    /// The first difference between the two modules' variables:
    /// (variable.path, C value, Rust value).
    pub unsafe fn compare(&self, c: &Native, r: &Native) -> Option<(String, String, String)> {
        for (vi, ca, ra, cells) in &self.vars {
            for cell in cells {
                match *cell {
                    Cell::Bytes(off, len) => {
                        let x = std::slice::from_raw_parts((ca + off as usize) as *const u8, len as usize);
                        let y = std::slice::from_raw_parts((ra + off as usize) as *const u8, len as usize);
                        if x != y {
                            let k = (0..len as usize).find(|&k| x[k] != y[k]).unwrap();
                            return Some(self.describe(*vi, *ca, *ra, off + k as u64));
                        }
                    }
                    Cell::Ptr(off, to) => {
                        let px = *((ca + off as usize) as *const usize);
                        let py = *((ra + off as usize) as *const usize);
                        let x = self.ptr(c, &self.c_objs, px, to);
                        let y = self.ptr(r, &self.r_objs, py, to);
                        if x != y {
                            let v = &self.types.vars[*vi];
                            let (path, _) = self.types.path_at(v.ty, off);
                            return Some((format!("{}{path}", v.key()), x.show(), y.show()));
                        }
                    }
                }
            }
        }
        for &(vi, ca, ra, size) in &self.pools {
            if let Some(d) = self.compare_pool(c, r, vi, ca, ra, size) {
                return Some(d);
            }
        }
        None
    }

    /// A memory pool (a char array the module carves structs from, with
    /// pointers in them) by 8-byte words: a word that is an address in its
    /// module in both compares by what it points to, any other by its bytes.
    unsafe fn compare_pool(&self, c: &Native, r: &Native, vi: usize, ca: usize, ra: usize, size: usize) -> Option<(String, String, String)> {
        let x = std::slice::from_raw_parts(ca as *const u8, size);
        let y = std::slice::from_raw_parts(ra as *const u8, size);
        if x == y {
            return None;
        }
        let key = self.types.vars[vi].key();
        let mut o = 0;
        while o < size {
            let n = 8.min(size - o);
            if x[o..o + n] != y[o..o + n] {
                if n == 8 {
                    let px = *((ca + o) as *const usize);
                    let py = *((ra + o) as *const usize);
                    // a stale pointer whose low bytes the module overwrote
                    // with the same data in both (a string's tail): the
                    // equal low bytes are data, the rest the old address
                    let k = (0..8).take_while(|&k| x[o + k] == y[o + k]).count();
                    if k > 0 {
                        let mask = (1usize << (8 * k)) - 1;
                        // some address with these high bytes lies in the
                        // module (any low bytes, wherever the module loaded)
                        let stale = |m: &Native, w: usize| m.mapped.iter().any(|&(s, e)| (w & !mask) < e && (w | mask) >= s);
                        if stale(c, px) && stale(r, py) {
                            o += 8;
                            continue;
                        }
                    }
                    if c.contains(px) && r.contains(py) {
                        let a = self.ptr(c, &self.c_objs, px, PtrTo::Void);
                        let b = self.ptr(r, &self.r_objs, py, PtrTo::Void);
                        // a string literal: C's has no symbol, Rust's is
                        // an `anon` one; the pool doesn't say the type, so
                        // two literals agree when their text does
                        let lit = |v: &PV| match v {
                            PV::Anon(_) => true,
                            PV::Obj(k, _) => k.contains("::anon") || k.contains(".anon."),
                            _ => false,
                        };
                        if a == b || (lit(&a) && lit(&b) && read_str(c, px, 1024) == read_str(r, py, 1024)) {
                            o += 8;
                            continue;
                        }
                        if std::env::var("LOCKSTEP_POOLDUMP").is_ok() {
                            for q in (o.saturating_sub(64)..(o + 64).min(size)).step_by(8) {
                                let wx = *((ca + q) as *const usize);
                                let wy = *((ra + q) as *const usize);
                                let f = |m: &Native, objs: &Objects, w: usize| if m.contains(w) { self.ptr(m, objs, w, PtrTo::Void).show() } else { format!("{w:#x}") };
                                eprintln!("  [{q}] C {} | R {}", f(c, &self.c_objs, wx), f(r, &self.r_objs, wy));
                            }
                        }
                        // what the two point at, as text (most pool pointers are strings)
                        let sx = show_bytes(&read_str(c, px, 64));
                        let sy = show_bytes(&read_str(r, py, 64));
                        return Some((format!("{key}[{o}] (a pointer)"), format!("{} \"{sx}\"", a.show()), format!("{} \"{sy}\"", b.show())));
                    }
                }
                let k = (o..o + n).find(|&k| x[k] != y[k]).unwrap();
                let w = |b: &[u8]| b[o..o + n].iter().map(|v| format!("{v:02x}")).collect::<String>();
                return Some((format!("{key}[{k}] (the word at {o}: bytes)"), w(x), w(y)));
            }
            o += 8;
        }
        None
    }

    /// The field at off of variable vi, and its two values.
    unsafe fn describe(&self, vi: usize, ca: usize, ra: usize, off: u64) -> (String, String, String) {
        let v: &Var = &self.types.vars[vi];
        let (path, st) = self.types.path_at(v.ty, off);
        // the scalar's start: off minus its offset within the scalar
        let (size, float, chr) = match &self.types.types[st] {
            T::Scalar { size, float, chr } => (*size, *float, *chr),
            T::Union { size } => (*size, false, false),
            _ => (1, false, false),
        };
        let start = scalar_start(&self.types, v.ty, off);
        let show = |a: usize| -> String {
            let p = (a + start as usize) as *const u8;
            match (size, float, chr) {
                (4, true, _) => {
                    let b = *(p as *const u32);
                    format!("{} ({b:#010x})", f32::from_bits(b))
                }
                (8, true, _) => format!("{}", *(p as *const f64)),
                (1, _, true) => {
                    // show the string from here, as most char arrays are
                    let s = read_bytes_until_nul(p, 64);
                    format!("{} \"{}\"", *(p as *const i8), show_bytes(&s))
                }
                (1, _, _) => format!("{}", *p),
                (2, _, _) => format!("{}", *(p as *const i16)),
                (4, _, _) => format!("{}", *(p as *const i32)),
                (8, _, _) => format!("{}", *(p as *const i64)),
                _ => format!("{:?}", std::slice::from_raw_parts(p, size.min(64) as usize)),
            }
        };
        (format!("{}{path}", v.key()), show(ca), show(ra))
    }
}

/// The offset of the start of the scalar containing off.
fn scalar_start(t: &Types, ty: usize, off: u64) -> u64 {
    match &t.types[ty] {
        T::Struct { fields, .. } => {
            for (_, foff, ft) in fields {
                let fs = t.size(*ft);
                if off >= *foff && off < foff + fs.max(1) {
                    return foff + scalar_start(t, *ft, off - foff);
                }
            }
            off
        }
        T::Array { elem, .. } => {
            let es = t.size(*elem).max(1);
            (off / es) * es + scalar_start(t, *elem, off % es)
        }
        _ => 0,
    }
}

unsafe fn read_bytes_until_nul(p: *const u8, max: usize) -> Vec<u8> {
    let mut v = Vec::new();
    for i in 0..max {
        let c = *p.add(i);
        if c == 0 {
            break;
        }
        v.push(c);
    }
    v
}

/// A NUL-terminated string in the module, at most max bytes, not past the
/// end of the module's mapping.
pub unsafe fn read_str(m: &Native, p: usize, max: usize) -> Vec<u8> {
    let end = m.mapped.iter().find(|&&(s, e)| p >= s && p < e).map(|&(_, e)| e).unwrap_or(p);
    let mut v = Vec::new();
    let mut a = p;
    while a < end && v.len() < max {
        let c = *(a as *const u8);
        if c == 0 {
            break;
        }
        v.push(c);
        a += 1;
    }
    v
}

pub unsafe fn read_bytes(m: &Native, p: usize, n: usize) -> Vec<u8> {
    let end = m.mapped.iter().find(|&&(s, e)| p >= s && p < e).map(|&(_, e)| e).unwrap_or(p);
    let n = n.min(end - p);
    std::slice::from_raw_parts(p as *const u8, n).to_vec()
}

//! The two modules' state, compared variable by variable and field by
//! field: every global and static variable the C module's DWARF describes
//! (dwarf.rs) is found in the Rust module by its key (see `Var::key`):
//!
//! - an external variable by its name (the Rust module exports those under
//!   their C names, and so does the C still compiled into it);
//! - a static of a file not yet ported (C in the Rust module) by its source
//!   file and its symbol name, which is the C module's too (same source,
//!   same compiler);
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

/// Functions with identical bodies that rustc's MergeFunctions folds into
/// one in the Rust module (gcc keeps both): a pointer to any of them names
/// the whole class.
const FOLDED: &[&[&str]] = &[
    // ui_atoms.c: both `if (!result) quit`
    &["NeedCDAction", "NeedCDKeyAction"],
    // ui_ingame.c, ui_menu.c: both `if (!result) return; UI_PopMenu(); UI_CreditMenu();`
    &["InGame_QuitAction", "MainMenu_ExitAction"],
];

fn fold(names: String) -> String {
    for class in FOLDED {
        if names.split('|').any(|n| class.contains(&n)) {
            return class.join("|");
        }
    }
    names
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

pub struct State {
    pub types: Types,
    /// the compared variables: (index into types.vars, C address, Rust address, cells)
    pub vars: Vec<(usize, usize, usize, Vec<Cell>)>,
    pub c_objs: Objects,
    pub r_objs: Objects,
    /// C variables the Rust module has no counterpart of (keys)
    pub unmatched: Vec<String>,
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
            let mut cells = Vec::new();
            types.cells(v.ty, 0, &mut cells);
            vars.push((i, c.bias + v.addr as usize, ra, cells));
        }
        assert!(bad_size.is_empty(), "variables whose size differs:\n{}", bad_size.join("\n"));
        unmatched.sort();
        State { types, vars, c_objs, r_objs, unmatched }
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
            PtrTo::Char => PV::Str(read_str(m, p, 1024)),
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

//! Field-by-field views of the game's structs, for comparing two modules'
//! state: every scalar field becomes one value, in declaration order (so
//! padding is skipped), with the pointers normalised so the two modules'
//! address spaces compare: into g_entities -> entity number, into the
//! client array -> client number, into bg_itemlist -> item number, char *
//! -> its string, function pointers -> the symbol's name, other pointers
//! -> the data object they point into, or just non-null.
//!
//! The types and field lists (fields.rs) are generated from q3game's header
//! modules and the layout tables, once with and once without missionpack;
//! the Rust types give each field's kind, and `check_layout` checks them
//! against the C's layout table.

#![allow(dead_code)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_char;

use crate::native::Native;

/// One normalised scalar.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum V {
    I(i32),
    U(u32),
    /// a float, by its bits
    F(u32),
    /// a char (of a char array)
    C(i8),
    B(u8),
    H(i16),
    UH(u16),
    L(i64),
    Null,
    Ent(i32),
    Cl(i32),
    Item(i32),
    /// interned string
    Str(u32),
    /// interned function name
    Fn(u32),
    /// interned "object+offset"
    Data(u32),
    /// some other non-null pointer
    Ptr,
}

thread_local! {
    static INTERN: RefCell<(HashMap<Vec<u8>, u32>, Vec<Vec<u8>>)> = RefCell::new((HashMap::new(), Vec::new()));
}

pub fn intern(s: &[u8]) -> u32 {
    INTERN.with(|i| {
        let mut i = i.borrow_mut();
        if let Some(&k) = i.0.get(s) {
            return k;
        }
        let k = i.1.len() as u32;
        i.1.push(s.to_vec());
        i.0.insert(s.to_vec(), k);
        k
    })
}

pub fn interned(k: u32) -> Vec<u8> {
    INTERN.with(|i| i.borrow().1[k as usize].clone())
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

impl V {
    pub fn show(&self) -> String {
        match *self {
            V::I(x) => format!("{x}"),
            V::U(x) => format!("{x}"),
            V::F(b) => format!("{} ({b:#010x})", f32::from_bits(b)),
            V::C(c) => format!("{c} '{}'", show_bytes(&[c as u8])),
            V::B(x) => format!("{x}"),
            V::H(x) => format!("{x}"),
            V::UH(x) => format!("{x}"),
            V::L(x) => format!("{x}"),
            V::Null => "NULL".into(),
            V::Ent(i) => format!("&g_entities[{i}]"),
            V::Cl(i) => format!("&clients[{i}]"),
            V::Item(i) => format!("&bg_itemlist[{i}]"),
            V::Str(k) => format!("\"{}\"", show_bytes(&interned(k))),
            V::Fn(k) => format!("fn {}", String::from_utf8_lossy(&interned(k))),
            V::Data(k) => format!("&{}", String::from_utf8_lossy(&interned(k))),
            V::Ptr => "(non-null pointer)".into(),
        }
    }
}

/// Where the arrays the pointers may point into are, in one module.
#[derive(Clone, Copy, Default)]
pub struct Bases {
    pub gents: usize,
    pub gent_size: usize,
    pub clients: usize,
    pub client_size: usize,
    pub items: usize,
    pub item_size: usize,
    pub num_items: usize,
}

pub struct Ctx<'a> {
    pub bases: Bases,
    pub module: Option<&'a Native>,
    pub fn_cache: &'a mut HashMap<usize, u32>,
    pub out: Vec<V>,
    /// field paths, when wanted
    pub names: Option<Vec<String>>,
    path: Vec<String>,
}

impl<'a> Ctx<'a> {
    pub fn new(bases: Bases, module: Option<&'a Native>, fn_cache: &'a mut HashMap<usize, u32>, names: bool) -> Self {
        Ctx { bases, module, fn_cache, out: Vec::with_capacity(4096), names: names.then(Vec::new), path: Vec::new() }
    }
    #[inline(always)]
    pub fn push(&mut self, v: V) {
        if let Some(n) = self.names.as_mut() {
            let mut s = String::new();
            for p in &self.path {
                if !p.starts_with('[') && !s.is_empty() {
                    s.push('.');
                }
                s.push_str(p);
            }
            n.push(s);
        }
        self.out.push(v);
    }
    #[inline(always)]
    pub fn enter(&mut self, f: &str) {
        if self.names.is_some() {
            self.path.push(f.trim_end_matches('_').to_string());
        }
    }
    #[inline(always)]
    pub fn enter_idx(&mut self, i: usize) {
        if self.names.is_some() {
            self.path.push(format!("[{i}]"));
        }
    }
    #[inline(always)]
    pub fn leave(&mut self) {
        if self.names.is_some() {
            self.path.pop();
        }
    }

    pub fn data_ptr(&mut self, p: usize) -> V {
        if p == 0 {
            return V::Null;
        }
        if let Some(m) = self.module {
            if let Some(n) = m.data_name(p) {
                return V::Data(intern(n.as_bytes()));
            }
        }
        V::Ptr
    }

    pub fn ent_ptr(&mut self, p: usize) -> V {
        let b = self.bases;
        if p != 0 && b.gent_size != 0 && p >= b.gents && p < b.gents + b.gent_size * 1024 && (p - b.gents) % b.gent_size == 0 {
            return V::Ent(((p - b.gents) / b.gent_size) as i32);
        }
        self.data_ptr(p)
    }

    pub fn client_ptr(&mut self, p: usize) -> V {
        let b = self.bases;
        if p != 0 && b.client_size != 0 && p >= b.clients && p < b.clients + b.client_size * 64 && (p - b.clients) % b.client_size == 0 {
            return V::Cl(((p - b.clients) / b.client_size) as i32);
        }
        self.data_ptr(p)
    }

    pub fn item_ptr(&mut self, p: usize) -> V {
        let b = self.bases;
        if p != 0 && b.item_size != 0 && p >= b.items && p < b.items + b.item_size * b.num_items.max(1) && (p - b.items) % b.item_size == 0 {
            return V::Item(((p - b.items) / b.item_size) as i32);
        }
        self.data_ptr(p)
    }

    pub fn str_ptr(&mut self, p: usize) -> V {
        if p == 0 {
            return V::Null;
        }
        let mut n = 0;
        while n < 4096 && unsafe { *(p as *const u8).add(n) } != 0 {
            n += 1;
        }
        V::Str(intern(unsafe { std::slice::from_raw_parts(p as *const u8, n) }))
    }

    pub fn fn_ptr(&mut self, p: usize) -> V {
        if p == 0 {
            return V::Null;
        }
        if let Some(&k) = self.fn_cache.get(&p) {
            return V::Fn(k);
        }
        let name = self.module.and_then(|m| m.func_name(p).map(|s| s.to_string())).unwrap_or_else(|| "fn".to_string());
        let k = intern(name.as_bytes());
        self.fn_cache.insert(p, k);
        V::Fn(k)
    }
}

pub trait Walk {
    /// # Safety
    /// p points to a valid Self.
    unsafe fn walk(p: *const Self, c: &mut Ctx);
}

macro_rules! scalar {
    ($t:ty, $v:expr) => {
        impl Walk for $t {
            #[inline(always)]
            unsafe fn walk(p: *const Self, c: &mut Ctx) {
                let x = std::ptr::read_unaligned(p);
                c.push($v(x));
            }
        }
    };
}
scalar!(i32, V::I);
scalar!(u32, V::U);
scalar!(f32, |x: f32| V::F(x.to_bits()));
scalar!(i8, V::C);
scalar!(u8, V::B);
scalar!(i16, V::H);
scalar!(u16, V::UH);
scalar!(i64, V::L);

impl<T: Walk, const N: usize> Walk for [T; N] {
    #[inline(always)]
    unsafe fn walk(p: *const Self, c: &mut Ctx) {
        for i in 0..N {
            c.enter_idx(i);
            T::walk((p as *const T).add(i), c);
            c.leave();
        }
    }
}

/// Function pointers (the only Option fields of these structs).
impl<T: Copy> Walk for Option<T> {
    unsafe fn walk(p: *const Self, c: &mut Ctx) {
        assert_eq!(std::mem::size_of::<Self>(), 8);
        let a = std::ptr::read_unaligned(p as *const usize);
        let v = c.fn_ptr(a);
        c.push(v);
    }
}

pub trait Pointee {
    fn norm(p: usize, c: &mut Ctx) -> V;
}

impl<T: Pointee> Walk for *mut T {
    unsafe fn walk(p: *const Self, c: &mut Ctx) {
        let a = std::ptr::read_unaligned(p as *const usize);
        let v = T::norm(a, c);
        c.push(v);
    }
}

impl Pointee for c_char {
    fn norm(p: usize, c: &mut Ctx) -> V {
        c.str_ptr(p)
    }
}

macro_rules! pointees {
    ($($cr:ident),*) => {$(
        impl Pointee for $cr::gentity_s {
            fn norm(p: usize, c: &mut Ctx) -> V { c.ent_ptr(p) }
        }
        impl Pointee for $cr::gclient_s {
            fn norm(p: usize, c: &mut Ctx) -> V { c.client_ptr(p) }
        }
        impl Pointee for $cr::gitem_s {
            fn norm(p: usize, c: &mut Ctx) -> V { c.item_ptr(p) }
        }
    )*};
}
pointees!(base, mp);

macro_rules! walk_struct {
    ($t:ty; $($f:ident),* $(,)?) => {
        impl Walk for $t {
            unsafe fn walk(p: *const Self, c: &mut Ctx) {
                $(
                    c.enter(stringify!($f));
                    Walk::walk(std::ptr::addr_of!((*p).$f), c);
                    c.leave();
                )*
            }
        }
    };
}

include!("fields.rs");

/// Walks one T at p.
pub unsafe fn walk_one<T: Walk>(p: usize, c: &mut Ctx) {
    T::walk(p as *const T, c);
}

thread_local! {
    static NAMES: RefCell<HashMap<std::any::TypeId, std::rc::Rc<Vec<String>>>> = RefCell::new(HashMap::new());
}

/// The field paths of T, in walk order.
pub fn names_of<T: Walk + 'static>() -> std::rc::Rc<Vec<String>> {
    let id = std::any::TypeId::of::<T>();
    if let Some(n) = NAMES.with(|m| m.borrow().get(&id).cloned()) {
        return n;
    }
    // walk zeroes: the paths do not depend on the values
    let size = std::mem::size_of::<T>();
    let buf = vec![0u64; size / 8 + 1];
    let mut cache = HashMap::new();
    let mut c = Ctx::new(Bases::default(), None, &mut cache, true);
    unsafe { T::walk(buf.as_ptr() as *const T, &mut c) };
    let n = std::rc::Rc::new(c.names.take().unwrap());
    NAMES.with(|m| m.borrow_mut().insert(id, n.clone()));
    n
}

/// The differences between two walks of the same T: up to `max` lines of
/// "path: a | b", char arrays shown whole as strings.
pub fn diff_lines<T: Walk + 'static>(prefix: &str, a: &[V], b: &[V], la: &str, lb: &str, max: usize) -> Vec<String> {
    let names = names_of::<T>();
    let mut out = Vec::new();
    let mut shown_arrays = std::collections::HashSet::new();
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (a.get(i), b.get(i));
        if x == y {
            continue;
        }
        if out.len() >= max {
            out.push("...".to_string());
            break;
        }
        let name = names.get(i).cloned().unwrap_or_else(|| format!("#{i}"));
        if let (Some(V::C(_)), Some(V::C(_))) = (x, y) {
            // a char array: show both whole
            let base = name.rsplit_once('[').map(|(s, _)| s.to_string()).unwrap_or(name.clone());
            if !shown_arrays.insert(base.clone()) {
                continue;
            }
            let idx: Vec<usize> = (0..names.len()).filter(|&k| names[k].rsplit_once('[').map(|(s, _)| s) == Some(base.as_str())).collect();
            let s = |v: &[V]| -> String {
                let bytes: Vec<u8> = idx.iter().map(|&k| if let Some(V::C(c)) = v.get(k) { *c as u8 } else { b'?' }).collect();
                let end = bytes.iter().position(|&c| c == 0).unwrap_or(bytes.len());
                let tail_nonzero = bytes[end..].iter().any(|&c| c != 0);
                format!(
                    "\"{}\"{}",
                    show_bytes(&bytes[..end]),
                    if tail_nonzero { format!(" (after the NUL: \"{}\")", show_bytes(&bytes[end..])) } else { String::new() }
                )
            };
            out.push(format!("{prefix}{base}: {la} {} | {lb} {}", s(a), s(b)));
            continue;
        }
        let sx = x.map(|v| v.show()).unwrap_or("-".into());
        let sy = y.map(|v| v.show()).unwrap_or("-".into());
        out.push(format!("{prefix}{name}: {la} {sx} | {lb} {sy}"));
    }
    out
}

/// Walks a T in each of two modules and returns the differences, or none.
pub fn compare<T: Walk + 'static>(
    prefix: &str,
    pa: usize,
    ca: &mut Ctx,
    pb: usize,
    cb: &mut Ctx,
    la: &str,
    lb: &str,
) -> Option<Vec<String>> {
    ca.out.clear();
    cb.out.clear();
    unsafe {
        walk_one::<T>(pa, ca);
        walk_one::<T>(pb, cb);
    }
    if ca.out == cb.out {
        return None;
    }
    Some(diff_lines::<T>(prefix, &ca.out, &cb.out, la, lb, 40))
}

/// The values of one T in a byte copy (for records that keep a struct's
/// bytes, which hold no pointers).
pub fn values_of<T: Walk>(bytes: &[u8]) -> Vec<V> {
    assert!(bytes.len() >= std::mem::size_of::<T>());
    let buf: Vec<u64> = {
        let mut v = vec![0u64; bytes.len() / 8 + 1];
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), v.as_mut_ptr() as *mut u8, bytes.len()) };
        v
    };
    let mut cache = HashMap::new();
    let mut c = Ctx::new(Bases::default(), None, &mut cache, false);
    unsafe { T::walk(buf.as_ptr() as *const T, &mut c) };
    c.out
}

/// The generated types' sizes and offsets against the C's layout table.
pub fn check_layout(mp: bool) {
    let c: HashMap<String, usize> = q3ref_game::c_layout(mp).into_iter().collect();
    let mine = if mp { mp::LAYOUT } else { base::LAYOUT };
    let mut bad = Vec::new();
    for (k, v) in mine {
        match c.get(*k) {
            Some(x) if x == v => {}
            x => bad.push(format!("{k}: C {x:?}, here {v}")),
        }
    }
    assert!(bad.is_empty(), "lockstep's types differ from the C's:\n{}", bad.join("\n"));
}

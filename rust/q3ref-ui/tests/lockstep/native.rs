//! A native ui module (the C reference or the Rust module) as one
//! participant: its symbol table (read from the file's .symtab, so static
//! functions and globals have names too, with the source file of each C
//! local and the module path of each Rust one), its writable data saved
//! at the start and put back to make a "fresh load" (VM_Create), and calls
//! into vmMain under q3ru_call.
//!
//! The C module is a dlopen'd copy of its .so. The Rust module (q3ui or
//! q3ui-mp with feature test-api) is linked into the test: its symbols are
//! its crate's and q3shared's in the test executable (`Native::rust`).

#![allow(dead_code)]

use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void, CStr};
use std::path::{Path, PathBuf};

use q3ref_ui::*;

/// One symbol: a function or a data object.
#[derive(Clone, Debug)]
pub struct Sym {
    /// st_value (relative to the load bias)
    pub value: usize,
    pub size: usize,
    /// the name in the file
    pub raw: String,
    /// the name as C would spell it: a Rust symbol's last path component,
    /// without the ".N" suffix the compilers give local symbols
    pub name: String,
    /// the source file a C local symbol is from (STT_FILE), "ui_menu.c"
    pub file: Option<String>,
    /// a Rust symbol's path (crate, modules, functions, name)
    pub path: Vec<String>,
    /// a Rust symbol inside a function (a function's static)
    pub in_fn: bool,
    pub global: bool,
}

pub struct Symtab {
    /// sorted by value
    pub funcs: Vec<Sym>,
    /// sorted by value
    pub objects: Vec<Sym>,
    /// exact names (raw) -> index into objects
    pub by_raw: HashMap<String, usize>,
}

fn rd<T: Copy>(b: &[u8], off: usize) -> T {
    assert!(off + std::mem::size_of::<T>() <= b.len());
    unsafe { std::ptr::read_unaligned(b.as_ptr().add(off) as *const T) }
}

/// The identifiers of a v0-mangled Rust path (`_RNvNtCs..._4q3ui7ui_main9cvarTable`
/// -> ["q3ui", "ui_main", "cvarTable"]), for the plain paths of statics and
/// functions; None for anything else (generics, impls, back references).
pub fn v0_path(raw: &str) -> Option<Vec<String>> {
    v0_path_ns(raw).map(|p| p.0)
}

/// v0_path, and whether the item is inside a function (a namespace above
/// the last is a value's: `NvNv...`).
pub fn v0_path_ns(raw: &str) -> Option<(Vec<String>, bool)> {
    let s = raw.strip_prefix("_R")?;
    let s = s.split('.').next().unwrap();
    let b = s.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    fn ident(b: &[u8], i: &mut usize, out: &mut Vec<String>) -> Option<()> {
        // [disambiguator] decimal [_] bytes
        if *i < b.len() && b[*i] == b's' {
            *i += 1;
            while *i < b.len() && b[*i] != b'_' {
                *i += 1;
            }
            *i += 1;
        }
        let mut n = 0usize;
        let st = *i;
        while *i < b.len() && b[*i].is_ascii_digit() {
            n = n * 10 + (b[*i] - b'0') as usize;
            *i += 1;
        }
        if *i == st {
            return None;
        }
        if *i < b.len() && b[*i] == b'_' {
            *i += 1;
        }
        if *i + n > b.len() {
            return None;
        }
        out.push(String::from_utf8_lossy(&b[*i..*i + n]).to_string());
        *i += n;
        Some(())
    }
    fn path(b: &[u8], i: &mut usize, out: &mut Vec<String>) -> Option<()> {
        match *b.get(*i)? {
            b'C' => {
                *i += 1;
                ident(b, i, out)
            }
            b'N' => {
                *i += 2; // N and the namespace
                path(b, i, out)?;
                ident(b, i, out)
            }
            _ => None,
        }
    }
    path(b, &mut i, &mut out)?;
    // the namespaces, outermost (the item's own) first
    let ns: Vec<u8> = b.chunks(2).take_while(|c| c[0] == b'N').map(|c| c.get(1).copied().unwrap_or(0)).collect();
    Some((out, ns.iter().skip(1).any(|&n| n == b'v')))
}

/// The crate of a v0-mangled Rust name (its root, `C[s<hash>_]<ident>`).
pub fn mangled_crate(raw: &str) -> Option<String> {
    let b = raw.strip_prefix("_R")?.as_bytes();
    let mut i = 0;
    while b.get(i) == Some(&b'N') {
        i += 2;
    }
    if b.get(i) != Some(&b'C') {
        return None;
    }
    let s = std::str::from_utf8(&b[i..]).ok()?;
    let p = v0_path(&format!("_R{s}"))?;
    p.into_iter().next()
}

/// A symbol's C spelling (see Sym::name)
fn c_name(raw: &str, path: &[String]) -> String {
    if let Some(l) = path.last() {
        return l.clone();
    }
    match raw.find('.') {
        Some(p) if p > 0 => raw[..p].to_string(),
        _ => raw.to_string(),
    }
}

impl Symtab {
    pub fn read(path: &Path) -> Symtab {
        Symtab::read_filtered(path, |raw, _, _| Some(raw.to_string()))
    }

    /// The symbols `keep` takes (by name, value and whether a function),
    /// under the name it gives (None: not this module's).
    pub fn read_filtered(path: &Path, keep: impl Fn(&str, usize, bool) -> Option<String>) -> Symtab {
        let b = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert_eq!(&b[..4], b"\x7fELF", "{}: not ELF", path.display());
        assert_eq!(b[4], 2, "{}: not ELF64", path.display());
        let shoff: u64 = rd(&b, 0x28);
        let shentsize: u16 = rd(&b, 0x3a);
        let shnum: u16 = rd(&b, 0x3c);
        let sh = |i: usize| -> (u32, u64, u64, u32, u64) {
            let o = shoff as usize + i * shentsize as usize;
            (rd(&b, o + 4), rd(&b, o + 0x18), rd(&b, o + 0x20), rd(&b, o + 0x28), rd(&b, o + 0x38))
        };
        let ti = (0..shnum as usize).find(|&i| sh(i).0 == 2).expect("no .symtab");
        let (_, off, size, link, ent) = sh(ti);
        let (_, stroff, _, _, _) = sh(link as usize);
        let mut funcs = Vec::new();
        let mut objects = Vec::new();
        let mut file: Option<String> = None;
        for k in 0..(size / ent) as usize {
            let o = off as usize + k * ent as usize;
            let st_name: u32 = rd(&b, o);
            let st_info: u8 = rd(&b, o + 4);
            let st_shndx: u16 = rd(&b, o + 6);
            let st_value: u64 = rd(&b, o + 8);
            let st_size: u64 = rd(&b, o + 16);
            let n = unsafe { CStr::from_ptr(b.as_ptr().add(stroff as usize + st_name as usize) as *const c_char) };
            let mut raw = n.to_string_lossy().to_string();
            let ty = st_info & 0xf;
            let global = (st_info >> 4) != 0;
            if ty == 4 {
                file = Some(raw);
                continue;
            }
            if st_shndx == 0 || st_value == 0 || raw.is_empty() || (ty != 1 && ty != 2) {
                continue;
            }
            match keep(&raw, st_value as usize, ty == 2) {
                Some(r) => raw = r,
                None => continue,
            }
            let (p, in_fn) = v0_path_ns(&raw).unwrap_or_default();
            let sym = Sym {
                value: st_value as usize,
                size: st_size as usize,
                name: c_name(&raw, &p),
                file: if global || !p.is_empty() { None } else { file.clone() },
                path: p,
                in_fn,
                raw,
                global,
            };
            if ty == 2 {
                funcs.push(sym);
            } else {
                objects.push(sym);
            }
        }
        // prefer global names for aliases
        funcs.sort_by(|a, b| a.value.cmp(&b.value).then(b.global.cmp(&a.global)));
        // several names at one address stay: aliases (folded identical functions)
        objects.sort_by(|a, b| a.value.cmp(&b.value).then(b.global.cmp(&a.global)));
        objects.dedup_by(|a, b| a.value == b.value);
        let by_raw = objects.iter().enumerate().map(|(i, o)| (o.raw.clone(), i)).collect();
        Symtab { funcs, objects, by_raw }
    }

    /// The function starting exactly at rel.
    pub fn func_at(&self, rel: usize) -> Option<&Sym> {
        let i = self.funcs.partition_point(|f| f.value < rel);
        self.funcs.get(i).filter(|f| f.value == rel)
    }

    /// Every function at rel: identical functions can be folded into one
    /// body with several names.
    pub fn funcs_at(&self, rel: usize) -> Vec<&Sym> {
        let i = self.funcs.partition_point(|f| f.value < rel);
        self.funcs[i..].iter().take_while(|f| f.value == rel).collect()
    }

    /// The function containing rel.
    pub fn func_containing(&self, rel: usize) -> Option<&Sym> {
        let i = self.funcs.partition_point(|f| f.value <= rel);
        let f = self.funcs.get(i.checked_sub(1)?)?;
        (rel < f.value + f.size.max(1)).then_some(f)
    }

    /// The data object containing rel, and the offset into it.
    pub fn object_at(&self, rel: usize) -> Option<(&Sym, usize)> {
        let i = self.objects.partition_point(|o| o.value <= rel);
        let o = self.objects.get(i.checked_sub(1)?)?;
        (rel < o.value + o.size.max(1)).then(|| (o, rel - o.value))
    }
}

#[repr(C)]
struct DlPhdrInfo {
    addr: usize,
    name: *const c_char,
    phdr: *const Phdr,
    phnum: u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Phdr {
    p_type: u32,
    p_flags: u32,
    p_offset: u64,
    p_vaddr: u64,
    p_paddr: u64,
    p_filesz: u64,
    p_memsz: u64,
    p_align: u64,
}

extern "C" {
    fn dl_iterate_phdr(cb: unsafe extern "C" fn(*mut DlPhdrInfo, usize, *mut c_void) -> c_int, data: *mut c_void) -> c_int;
}

struct Find {
    path: String,
    bias: usize,
    phdrs: Vec<Phdr>,
}

unsafe extern "C" fn find_cb(info: *mut DlPhdrInfo, _size: usize, data: *mut c_void) -> c_int {
    let f = &mut *(data as *mut Find);
    if (*info).name.is_null() {
        return 0;
    }
    let n = CStr::from_ptr((*info).name).to_string_lossy();
    // the executable is the first object, named ""
    if n == f.path || (f.path.is_empty() && n.is_empty()) {
        f.bias = (*info).addr;
        f.phdrs = (0..(*info).phnum as usize).map(|i| *(*info).phdr.add(i)).collect();
        return 1;
    }
    0
}

/// The load bias, the writable non-RELRO ranges, and all the mapped
/// ranges of a loaded object.
fn ranges(path: &Path) -> (usize, Vec<(usize, usize)>, Vec<(usize, usize)>) {
    let mut f = Find { path: path.to_str().unwrap().to_string(), bias: 0, phdrs: Vec::new() };
    unsafe { dl_iterate_phdr(find_cb, &mut f as *mut Find as *mut c_void) };
    assert!(!f.phdrs.is_empty(), "{} not found by dl_iterate_phdr", path.display());
    let page = 4096usize;
    let mut relro = (0usize, 0usize);
    for p in &f.phdrs {
        if p.p_type == 0x6474e552 {
            let s = (f.bias + p.p_vaddr as usize) & !(page - 1);
            let e = (f.bias + p.p_vaddr as usize + p.p_memsz as usize) & !(page - 1);
            relro = (s, e);
        }
    }
    let mut out = Vec::new();
    let mut all = Vec::new();
    for p in &f.phdrs {
        if p.p_type != 1 {
            continue;
        }
        let s = f.bias + p.p_vaddr as usize;
        let e = s + p.p_memsz as usize;
        all.push((s, e));
        if p.p_flags & 2 == 0 {
            continue;
        }
        let mut push = |a: usize, b: usize| {
            if b > a {
                out.push((a, b));
            }
        };
        if relro.1 > relro.0 && relro.0 < e && relro.1 > s {
            push(s, relro.0.max(s));
            push(relro.1.min(e), e);
        } else {
            push(s, e);
        }
    }
    (f.bias, out, all)
}

/// q3shared's #[no_mangle] globals (q_math.c's), by path.
fn q3shared_globals() -> Vec<usize> {
    use q3shared::q_math as m;
    vec![
        &raw const m::vec3_origin as usize,
        &raw const m::axisDefault as usize,
        &raw const m::colorBlack as usize,
        &raw const m::colorRed as usize,
        &raw const m::colorWhite as usize,
        &raw const m::colorMdGrey as usize,
        &raw const m::g_color_table as usize,
        &raw const m::bytedirs as usize,
    ]
}

pub type DllEntry = unsafe extern "C" fn(unsafe extern "C" fn(isize, ...) -> isize);

/// How a call into vmMain ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CallEnd {
    Returned(isize),
    /// q3ru_abort (UI_ERROR, or a crash)
    Aborted,
}

pub struct Native {
    pub label: String,
    pub module: Module,
    pub syms: Symtab,
    pub bias: usize,
    /// the module's mapped address ranges (the Rust module's: the test
    /// executable's)
    pub mapped: Vec<(usize, usize)>,
    /// the Rust module: what in `mapped` is not the module's (the other
    /// symbols of the executable: the test, qcommon ...), sorted
    pub foreign: Vec<(usize, usize)>,
    vm_main: VmMain,
    dll_entry: DllEntry,
    snapshot: Vec<(usize, Vec<u8>)>,
}

impl Native {
    pub fn load(label: &str, path: PathBuf) -> Native {
        let module = Module::load_copy(path, label);
        let (bias, w, mapped) = ranges(&module.path);
        let snapshot = w
            .iter()
            .map(|&(s, e)| (s, unsafe { std::slice::from_raw_parts(s as *const u8, e - s) }.to_vec()))
            .collect();
        let syms = Symtab::read(&module.path);
        let vm_main: VmMain = unsafe { module.func("vmMain") };
        let dll_entry: DllEntry = unsafe { module.func("dllEntry") };
        Native { label: label.to_string(), module, syms, bias, mapped, foreign: Vec::new(), vm_main, dll_entry, snapshot }
    }

    /// The Rust module linked into the test: crate `krate` (its symbols,
    /// its C-variadic entry points "<krate>_Com_Printf" under their C names)
    /// and q3shared (which the .so had a copy of: its mangled symbols, its
    /// #[no_mangle] globals, and the unmangled functions named as the C
    /// module's are, q3shared's Q_strncpyz ...); vmMain and dllEntry by
    /// path. Its globals are saved by the first Native of the crate in the
    /// process.
    pub fn rust(label: &str, krate: &'static str, vm_main: VmMain, dll_entry: DllEntry, c: &Native) -> Native {
        let exe = std::env::current_exe().unwrap();
        let (bias, w, mapped) = ranges(Path::new(""));
        let c_funcs: std::collections::HashSet<&str> = c.syms.funcs.iter().filter(|s| s.global).map(|s| s.raw.as_str()).collect();
        let shared: Vec<usize> = q3shared_globals().into_iter().map(|a| a - bias).collect();
        let ours = |raw: &str, value: usize, func: bool| -> Option<String> {
            if let Some(k) = mangled_crate(raw) {
                return (k == krate || k == "q3shared").then(|| raw.to_string());
            }
            if let Some(r) = raw.strip_prefix(krate).and_then(|r| r.strip_prefix('_')) {
                // "q3ui_Com_Printf"; not q3ui_mp's for q3ui
                if krate.ends_with("_mp") || !r.starts_with("mp_") {
                    return Some(r.to_string());
                }
            }
            let shared = if func { c_funcs.contains(raw) } else { shared.contains(&value) };
            shared.then(|| raw.to_string())
        };
        let syms = Symtab::read_filtered(&exe, &ours);
        assert!(!syms.objects.is_empty(), "no symbols of {krate} in {}", exe.display());
        // the rest of the executable's symbols: not the module's (a
        // string literal, which has none, is)
        let all = Symtab::read(&exe);
        let mut foreign: Vec<(usize, usize)> = all
            .funcs
            .iter()
            .map(|s| (s, true))
            .chain(all.objects.iter().map(|s| (s, false)))
            .filter(|(s, func)| ours(&s.raw, s.value, *func).is_none() && !s.raw.starts_with("anon."))
            .map(|(s, _)| (s.value, s.value + s.size.max(1)))
            .collect();
        foreign.sort();
        let foreign = foreign.into_iter().map(|(s, e)| (bias + s, bias + e)).collect();
        static PRISTINE: std::sync::Mutex<Vec<(&'static str, Vec<(usize, Vec<u8>)>)>> = std::sync::Mutex::new(Vec::new());
        let mut pristine = PRISTINE.lock().unwrap_or_else(|e| e.into_inner());
        if !pristine.iter().any(|p| p.0 == krate) {
            let snapshot = syms
                .objects
                .iter()
                .map(|o| (bias + o.value, o.size))
                .filter(|&(a, n)| n > 0 && w.iter().any(|&(s, e)| a >= s && a + n <= e))
                .map(|(a, n)| (a, unsafe { std::slice::from_raw_parts(a as *const u8, n) }.to_vec()))
                .collect();
            pristine.push((krate, snapshot));
        }
        let snapshot = pristine.iter().find(|p| p.0 == krate).unwrap().1.clone();
        let module = Module { handle: std::ptr::null_mut(), path: exe };
        Native { label: label.to_string(), module, syms, bias, mapped, foreign, vm_main, dll_entry, snapshot }
    }

    /// The module as freshly loaded (its globals as in the file), then
    /// dllEntry, as VM_Create does.
    pub fn fresh(&mut self) {
        // a gcov build of the C module: write out the counters before the
        // snapshot puts them back to zero
        let flush = self.module.sym_opt("q3ref_gcov_flush");
        if !flush.is_null() {
            unsafe { std::mem::transmute::<*mut std::ffi::c_void, extern "C" fn()>(flush)() };
        }
        for (s, data) in &self.snapshot {
            unsafe { std::ptr::copy_nonoverlapping(data.as_ptr(), *s as *mut u8, data.len()) };
        }
        unsafe { (self.dll_entry)(q3ru_syscall) };
    }

    pub fn call(&self, args: &[c_int; 13]) -> CallEnd {
        self.call_fn(self.vm_main, args)
    }

    /// f(args) in a q3ru_call frame, as vmMain is called.
    pub fn call_fn(&self, f: VmMain, args: &[c_int; 13]) -> CallEnd {
        let mut ret: isize = 0;
        match unsafe { q3ru_call(f, args.as_ptr(), &mut ret) } {
            0 => CallEnd::Returned(ret),
            1 => CallEnd::Aborted,
            _ => panic!("vmMain calls nested too deep"),
        }
    }

    pub fn contains(&self, addr: usize) -> bool {
        if !self.mapped.iter().any(|&(s, e)| addr >= s && addr < e) {
            return false;
        }
        let i = self.foreign.partition_point(|f| f.0 <= addr);
        !(i > 0 && addr < self.foreign[i - 1].1) && !self.foreign[..i].iter().rev().take(64).any(|f| addr < f.1)
    }

    /// The function starting at addr.
    pub fn func_name(&self, addr: usize) -> Option<&str> {
        if addr < self.bias {
            return None;
        }
        self.syms.func_at(addr - self.bias).map(|s| s.name.as_str())
    }

    /// The names of the module's functions at addr, "a|b" when the compiler
    /// folded identical functions into one.
    pub fn func_names(&self, addr: usize) -> Option<String> {
        if addr < self.bias {
            return None;
        }
        let mut v: Vec<&str> = self.syms.funcs_at(addr - self.bias).iter().map(|s| s.name.as_str()).collect();
        v.sort();
        v.dedup();
        (!v.is_empty()).then(|| v.join("|"))
    }

    /// The module's function a code address is in (a crash's pc).
    pub fn func_containing(&self, addr: usize) -> Option<&str> {
        if addr < self.bias {
            return None;
        }
        self.syms.func_containing(addr - self.bias).map(|s| s.name.as_str())
    }

    /// The data object an address is in, and the offset.
    pub fn object(&self, addr: usize) -> Option<(&Sym, usize)> {
        if addr < self.bias {
            return None;
        }
        self.syms.object_at(addr - self.bias)
    }

    /// "name+off" for an address in one of the module's data objects.
    pub fn data_name(&self, addr: usize) -> Option<String> {
        self.object(addr).map(|(s, o)| if o == 0 { s.name.clone() } else { format!("{}+{o}", s.name) })
    }
}

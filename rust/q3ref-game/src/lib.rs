//! id's game module C, built from upstream/code/game plus upstream-patches
//! (build.rs), for the tests of the Rust port in q3game and q3game-mp.
//!
//! The C module is a shared object the tests load with dlopen(RTLD_NOW |
//! RTLD_LOCAL | RTLD_DEEPBIND), so it binds to its own definitions (vmMain,
//! Com_Printf, Q_strncpyz...), and they reach its exported functions and
//! globals through dlsym. The Rust module (q3game, q3game-mp with their
//! feature test-api) is linked into the test: `Module::rust` gives the
//! same calls a table of its items taken by Rust path (tests/rust_module),
//! and `symtab` the crate's symbols in the test executable.

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::PathBuf;

extern "C" {
    fn dlopen(file: *const c_char, mode: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
    fn dlerror() -> *mut c_char;
}
const RTLD_NOW: c_int = 2;
const RTLD_LOCAL: c_int = 0;
const RTLD_DEEPBIND: c_int = 8;

/// The C reference module for baseq3 (`mp` false) or missionpack.
/// LOCKSTEP_C_DIR overrides the directory (the files have the same names),
/// e.g. with a gcov build of the same sources for the coverage check.
pub fn c_module_path(mp: bool) -> PathBuf {
    let dir = std::env::var_os("LOCKSTEP_C_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(env!("Q3REF_GAME_DIR")));
    dir.join(if mp { "qagame_missionpack.so" } else { "qagame_baseq3.so" })
}

/// A loaded module. Each path is loaded once per process (dlopen returns
/// the same handle for the same file), so a test that needs a fresh copy
/// of a module's globals copies the file first (`Module::load_copy`).
pub struct Module {
    /// null for the Rust module
    pub handle: *mut c_void,
    /// the C module's file, or the test executable
    pub path: PathBuf,
    /// the Rust module: its crate, and (C name, address) of its items the
    /// tests use, taken by path
    pub krate: Option<&'static str>,
    pub table: Vec<(&'static str, usize)>,
    /// the Rust module: its crate's symbols by C name (read when first
    /// needed)
    pub syms: std::sync::OnceLock<std::collections::HashMap<String, usize>>,
}

unsafe impl Send for Module {}
unsafe impl Sync for Module {}

impl Module {
    pub fn load(path: PathBuf) -> Module {
        let p = CString::new(path.to_str().unwrap()).unwrap();
        let handle = unsafe { dlopen(p.as_ptr(), RTLD_NOW | RTLD_LOCAL | RTLD_DEEPBIND) };
        if handle.is_null() {
            let e = unsafe { CStr::from_ptr(dlerror()) };
            panic!("dlopen {}: {}", path.display(), e.to_string_lossy());
        }
        Module { handle, path, krate: None, table: Vec::new(), syms: Default::default() }
    }

    /// The Rust module linked into the test: crate `krate`, its items the
    /// tests name in `table`.
    pub fn rust(krate: &'static str, table: Vec<(&'static str, usize)>) -> Module {
        Module { handle: std::ptr::null_mut(), path: std::env::current_exe().unwrap(), krate: Some(krate), table, syms: Default::default() }
    }

    /// Loads a private copy of the file (its own globals), named by tag.
    pub fn load_copy(path: PathBuf, tag: &str) -> Module {
        let dir = std::env::temp_dir().join(format!("q3ref-game-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let to = dir.join(format!("{tag}-{}", path.file_name().unwrap().to_str().unwrap()));
        std::fs::copy(&path, &to).unwrap();
        Module::load(to)
    }

    /// The address of an exported symbol, or null. The Rust module's: a
    /// table entry, else its crate's symbol of that C name (one the table
    /// does not list, a private one; the module-level item before a
    /// function's static of the same name).
    pub fn sym_opt(&self, name: &str) -> *mut c_void {
        if self.handle.is_null() {
            if let Some(e) = self.table.iter().find(|e| e.0 == name) {
                return e.1 as *mut c_void;
            }
            let syms = self.syms.get_or_init(|| {
                let bias = exe_bias();
                let mut best: std::collections::HashMap<String, (usize, usize)> = Default::default();
                for (raw, v, ty, _) in symtab(self) {
                    if ty != 1 && ty != 2 {
                        continue;
                    }
                    // the namespaces of a v0 path: N<tag> each
                    let b = raw.strip_prefix("_R").unwrap_or("").as_bytes();
                    let depth = (0..).take_while(|k| b.get(2 * k) == Some(&b'N')).count();
                    let e = best.entry(plain(&raw)).or_insert((usize::MAX, 0));
                    if depth < e.0 {
                        *e = (depth, bias + v);
                    }
                }
                best.into_iter().map(|(k, v)| (k, v.1)).collect()
            });
            return syms.get(name).map_or(std::ptr::null_mut(), |&a| a as *mut c_void);
        }
        let n = CString::new(name).unwrap();
        unsafe { dlsym(self.handle, n.as_ptr()) }
    }

    /// The address of an exported symbol; panics when it is missing.
    pub fn sym(&self, name: &str) -> *mut c_void {
        let p = self.sym_opt(name);
        assert!(!p.is_null(), "{} does not export {name}", self.path.display());
        p
    }

    /// An exported function as a function pointer of type F.
    ///
    /// # Safety
    /// F must be the function's C type.
    pub unsafe fn func<F: Copy>(&self, name: &str) -> F {
        assert_eq!(std::mem::size_of::<F>(), std::mem::size_of::<*mut c_void>());
        let p = self.sym(name);
        std::mem::transmute_copy(&p)
    }
}

/// The crate of a v0-mangled Rust name (`_RNvNtNtCs<hash>_9q3game_mp4game
/// ...` -> `q3game_mp`), or of a legacy one (its first path component).
pub fn mangled_crate(name: &str) -> Option<&str> {
    if let Some(s) = name.strip_prefix("_R") {
        let b = s.as_bytes();
        let mut i = 0;
        while b.get(i) == Some(&b'N') {
            i += 2;
        }
        if b.get(i) != Some(&b'C') {
            return None;
        }
        i += 1;
        if b.get(i) == Some(&b's') {
            i += b[i..].iter().position(|&c| c == b'_')? + 1;
        }
        let st = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        let n: usize = s.get(st..i)?.parse().ok()?;
        if b.get(i) == Some(&b'_') {
            i += 1;
        }
        return s.get(i..i + n);
    }
    let rest = name.strip_prefix("_ZN")?;
    let i = rest.bytes().position(|c| !c.is_ascii_digit())?;
    let n: usize = rest[..i].parse().ok()?;
    rest.get(i..i + n)
}

/// A module's ELF symbols: (raw name, value, st_info type, size) of each
/// defined function and object (value relative to the load bias). For the
/// Rust module only its crate's, its C-variadic entry points
/// ("q3game_G_Printf") under their C names.
pub fn symtab(m: &Module) -> Vec<(String, usize, u8, usize)> {
    let f = std::fs::read(&m.path).unwrap_or_else(|e| panic!("{}: {e}", m.path.display()));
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
            let (name, info, shndx, value, sz) = (u32_(e), f[e + 4], u16_(e + 6), u64_(e + 8), u64_(e + 16));
            if value == 0 || shndx == 0 {
                continue;
            }
            let s = CStr::from_bytes_until_nul(&f[stroff + name..]).unwrap().to_str().unwrap_or("");
            if s.is_empty() {
                continue;
            }
            let s = match m.krate {
                None => s,
                Some(k) => match s.strip_prefix(k).and_then(|r| r.strip_prefix('_')) {
                    // "q3game_G_Printf"; not q3game_mp's for q3game
                    Some(r) if k.ends_with("_mp") || !r.starts_with("mp_") => r,
                    _ if mangled_crate(s) == Some(k) => s,
                    _ => continue,
                },
            };
            out.push((s.to_string(), value, info & 0xf, sz));
        }
    }
    out
}

/// The last identifier of a v0-mangled plain path
/// (`_RNvNtNtCs<hash>_6q3game4game8g_target22target_location_linkup` ->
/// `target_location_linkup`; LLVM's ".llvm.<n>" suffixes dropped), else the
/// name as it is.
pub fn plain(raw: &str) -> String {
    fn v0_last(name: &str) -> Option<String> {
        let s = name.strip_prefix("_R")?.split('.').next().unwrap();
        let b = s.as_bytes();
        let mut i = 0;
        let mut tags = 0;
        while b.get(i) == Some(&b'N') {
            i += 2;
            tags += 1;
        }
        if b.get(i) != Some(&b'C') {
            return None;
        }
        i += 1;
        let mut last = None;
        for _ in 0..=tags {
            if b.get(i) == Some(&b's') {
                i += b[i..].iter().position(|&c| c == b'_')? + 1;
            }
            let st = i;
            let mut n = 0usize;
            while i < b.len() && b[i].is_ascii_digit() {
                n = n.checked_mul(10)?.checked_add((b[i] - b'0') as usize)?;
                i += 1;
            }
            if i == st {
                return None;
            }
            if b.get(i) == Some(&b'_') {
                i += 1;
            }
            last = Some(s.get(i..i.checked_add(n)?)?.to_string());
            i += n;
        }
        last
    }
    v0_last(raw).unwrap_or_else(|| raw.to_string())
}

/// The address of a Rust module item by its C name (see `sym_opt`).
pub fn rust_sym(m: &Module, name: &str) -> Option<usize> {
    let p = m.sym_opt(name);
    (!p.is_null()).then_some(p as usize)
}

/// The writable data objects of the Rust module's crate: (address, size).
/// `save` and `restore` of their bytes give a test private copies of the
/// module's globals, as copies of a C module's file do.
pub fn rust_objects(m: &Module) -> Vec<(usize, usize)> {
    assert!(m.handle.is_null(), "not the Rust module");
    let bias = exe_bias();
    let w = exe_writable();
    symtab(m)
        .into_iter()
        .filter(|s| s.2 == 1 && s.3 > 0)
        .map(|s| (bias + s.1, s.3))
        .filter(|&(a, n)| w.iter().any(|&(s, e)| a >= s && a + n <= e))
        .collect()
}

pub fn save(objs: &[(usize, usize)]) -> Vec<Vec<u8>> {
    objs.iter().map(|&(a, n)| unsafe { std::slice::from_raw_parts(a as *const u8, n) }.to_vec()).collect()
}

pub fn restore(objs: &[(usize, usize)], data: &[Vec<u8>]) {
    for (&(a, n), d) in objs.iter().zip(data) {
        assert_eq!(n, d.len());
        unsafe { std::ptr::copy_nonoverlapping(d.as_ptr(), a as *mut u8, n) };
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

/// The test executable's load bias and program headers (the first object).
fn exe_phdrs() -> (usize, Vec<Phdr>) {
    unsafe extern "C" fn cb(info: *mut DlPhdrInfo, _: usize, data: *mut c_void) -> c_int {
        let out = &mut *(data as *mut (usize, Vec<Phdr>));
        out.0 = (*info).addr;
        out.1 = (0..(*info).phnum as usize).map(|i| *(*info).phdr.add(i)).collect();
        1
    }
    let mut out = (0usize, Vec::new());
    unsafe { dl_iterate_phdr(cb, &mut out as *mut _ as *mut c_void) };
    out
}

pub fn exe_bias() -> usize {
    exe_phdrs().0
}

/// The executable's writable ranges, less RELRO.
fn exe_writable() -> Vec<(usize, usize)> {
    let (bias, phdrs) = exe_phdrs();
    let relro = phdrs
        .iter()
        .find(|p| p.p_type == 0x6474e552)
        .map(|p| (bias + p.p_vaddr as usize, bias + (p.p_vaddr + p.p_memsz) as usize));
    phdrs
        .iter()
        .filter(|p| p.p_type == 1 && p.p_flags & 2 != 0)
        .map(|p| {
            let (s, e) = (bias + p.p_vaddr as usize, bias + (p.p_vaddr + p.p_memsz) as usize);
            match relro {
                Some((rs, re)) if rs <= s && re > s => (re.min(e), e),
                _ => (s, e),
            }
        })
        .filter(|r| r.1 > r.0)
        .collect()
}

#[repr(C)]
pub struct LayoutEntry {
    pub name: *const c_char,
    pub value: std::ffi::c_long,
}

extern "C" {
    pub fn ref_layout_baseq3() -> *const LayoutEntry;
    pub fn ref_layout_missionpack() -> *const LayoutEntry;
}

/// The C's (name, value) layout table.
pub fn c_layout(mp: bool) -> Vec<(String, usize)> {
    let mut v = Vec::new();
    unsafe {
        let mut p = if mp { ref_layout_missionpack() } else { ref_layout_baseq3() };
        while !(*p).name.is_null() {
            v.push((CStr::from_ptr((*p).name).to_str().unwrap().to_string(), (*p).value as usize));
            p = p.add(1);
        }
    }
    v
}

/// Compares the Rust layout with the C's: the same entries, the same values.
pub fn compare_layout(mp: bool, rust: &[(&str, usize)]) {
    let c = c_layout(mp);
    let cm: std::collections::BTreeMap<_, _> = c.iter().map(|(k, v)| (k.as_str(), *v)).collect();
    let rm: std::collections::BTreeMap<_, _> = rust.iter().map(|(k, v)| (*k, *v)).collect();
    let mut bad = Vec::new();
    for (k, v) in &cm {
        match rm.get(k) {
            Some(r) if r == v => {}
            Some(r) => bad.push(format!("{k}: C {v}, Rust {r}")),
            None => bad.push(format!("{k}: missing in Rust")),
        }
    }
    for k in rm.keys() {
        if !cm.contains_key(k) {
            bad.push(format!("{k}: missing in C"));
        }
    }
    assert!(bad.is_empty(), "{} layout differences:\n{}", bad.len(), bad.join("\n"));
    eprintln!("{} sizes and offsets agree", c.len());
}

// src/syscall.c: the engine side of a module for the tests.
pub type SyscallHandler = unsafe extern "C" fn(args: *mut isize) -> isize;
pub type VmMain = unsafe extern "C" fn(c_int, c_int, c_int, c_int, c_int, c_int, c_int, c_int, c_int, c_int, c_int, c_int, c_int) -> isize;
extern "C" {
    /// Sets the function q3rg_syscall hands its 16 arguments to.
    pub fn q3rg_set_handler(h: SyscallHandler);
    /// The variadic entry point to pass to a module's dllEntry.
    pub fn q3rg_syscall(arg: isize, ...) -> isize;
    /// vmMain(args[0..13]) under setjmp: 0 and *ret, or 1 when q3rg_abort
    /// ended it (2: nested too deep).
    pub fn q3rg_call(vm_main: VmMain, args: *const c_int, ret: *mut isize) -> c_int;
    /// From inside a syscall: abandons the innermost q3rg_call.
    pub fn q3rg_abort() -> !;
}

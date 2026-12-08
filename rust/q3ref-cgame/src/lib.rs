//! id's cgame module C, built from upstream/code/cgame plus upstream-patches
//! (build.rs), for the tests of the Rust port in q3cgame and q3cgame-mp.
//!
//! The C module and the Rust module are both shared objects, and the tests
//! load them with dlopen(RTLD_NOW | RTLD_LOCAL | RTLD_DEEPBIND): each binds
//! to its own definitions (both define vmMain, Com_Printf, Q_strncpyz...),
//! and the tests reach any function or global of either through dlsym or
//! the file's symbol table. (The same as q3ref-game's, for cgame.)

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
pub fn c_module_path(mp: bool) -> PathBuf {
    PathBuf::from(env!("Q3REF_CGAME_DIR")).join(if mp { "cgame_missionpack.so" } else { "cgame_baseq3.so" })
}

/// The Rust module: libq3cgame.so or libq3cgame_mp.so, which cargo builds
/// next to the test binary (target/<profile>/deps) as dev-dependencies.
pub fn rust_module_path(mp: bool) -> PathBuf {
    let exe = std::env::current_exe().unwrap();
    let deps = exe.parent().unwrap();
    let name = if mp { "libq3cgame_mp.so" } else { "libq3cgame.so" };
    for d in [deps.to_path_buf(), deps.parent().unwrap().to_path_buf()] {
        if d.join(name).exists() {
            return d.join(name);
        }
    }
    panic!("{name} not found next to {}: build it (cargo build -p q3cgame -p q3cgame-mp)", exe.display());
}

/// A loaded module. Each path is loaded once per process (dlopen returns
/// the same handle for the same file), so a test that needs a fresh copy
/// of a module's globals copies the file first (`Module::load_copy`).
pub struct Module {
    pub handle: *mut c_void,
    pub path: PathBuf,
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
        Module { handle, path }
    }

    /// Loads a private copy of the file (its own globals), named by tag.
    pub fn load_copy(path: PathBuf, tag: &str) -> Module {
        let dir = std::env::temp_dir().join(format!("q3ref-cgame-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let to = dir.join(format!("{tag}-{}", path.file_name().unwrap().to_str().unwrap()));
        std::fs::copy(&path, &to).unwrap();
        Module::load(to)
    }

    /// The address of an exported symbol, or null.
    pub fn sym_opt(&self, name: &str) -> *mut c_void {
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

#[repr(C)]
pub struct LayoutEntry {
    pub name: *const c_char,
    pub value: std::ffi::c_long,
}

extern "C" {
    pub fn ref_cg_layout_baseq3() -> *const LayoutEntry;
    pub fn ref_cg_layout_missionpack() -> *const LayoutEntry;
}

/// The C's (name, value) layout table.
pub fn c_layout(mp: bool) -> Vec<(String, usize)> {
    let mut v = Vec::new();
    unsafe {
        let mut p = if mp { ref_cg_layout_missionpack() } else { ref_cg_layout_baseq3() };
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
    /// Sets the function q3rc_syscall hands its 16 arguments to.
    pub fn q3rc_set_handler(h: SyscallHandler);
    /// The variadic entry point to pass to a module's dllEntry.
    pub fn q3rc_syscall(arg: isize, ...) -> isize;
    /// vmMain(args[0..13]) under setjmp: 0 and *ret, or 1 when q3rc_abort
    /// ended it (2: nested too deep).
    pub fn q3rc_call(vm_main: VmMain, args: *const c_int, ret: *mut isize) -> c_int;
    /// From inside a syscall: abandons the innermost q3rc_call.
    pub fn q3rc_abort() -> !;
    /// src/crash.c: a crash inside a module call calls cb(sig, pc); when it
    /// returns nonzero, the innermost q3rc_call is abandoned.
    pub fn q3rc_catch_crashes(cb: unsafe extern "C" fn(c_int, usize) -> c_int);
}

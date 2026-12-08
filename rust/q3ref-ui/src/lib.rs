//! id's q3_ui module C, built from upstream/code/q3_ui plus
//! upstream-patches (build.rs), for the tests of the Rust port in q3ui.
//!
//! The C module and the Rust module are both shared objects, and the tests
//! load them with dlopen(RTLD_NOW | RTLD_LOCAL | RTLD_DEEPBIND): each binds
//! to its own definitions (both define vmMain, Com_Printf, Q_strncpyz...),
//! and the tests reach any exported function or global of either through
//! dlsym, or any symbol through the file's symbol table.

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

/// A module pair the tests compare: the C reference build.rs builds and
/// the Rust port cargo builds as a dev-dependency. LOCKSTEP_MODULE picks
/// one by name (default "q3ui"); a second module is one more entry here
/// and in build.rs's MODULES.
pub struct Target {
    pub name: &'static str,
    /// in OUT_DIR (build.rs)
    pub c_so: &'static str,
    /// next to the test binary
    pub rust_so: &'static str,
    /// the module's own C, under the oracle's code/ (its functions with
    /// identical bodies are folded classes too: state.rs)
    pub src_dir: &'static str,
    /// Functions that rustc's MergeFunctions folds into one in the Rust
    /// module (gcc keeps both) and that the C does not spell alike, so
    /// state.rs does not find them itself: a pointer to any of them names
    /// the whole class.
    pub folded: &'static [&'static [&'static str]],
    /// Untyped memory pools (char arrays the module carves its structs
    /// from): compared word by word, a word that is an address in both
    /// modules by what it points to (state.rs).
    pub pools: &'static [&'static str],
}

pub const TARGETS: &[Target] = &[Target {
    name: "q3ui",
    c_so: "ui_baseq3.so",
    rust_so: "libq3ui.so",
    src_dir: "q3_ui",
    // all alike in the C: state.rs finds them
    folded: &[],
    pools: &[],
}, Target {
    name: "mpui",
    c_so: "ui_missionpack.so",
    rust_so: "libq3ui_mp.so",
    src_dir: "ui",
    folded: &[],
    // ui_shared.c's UI_Alloc pool: menus, items and their data
    pools: &["ui_shared::memoryPool"],
}];

static TARGET: std::sync::OnceLock<&'static Target> = std::sync::OnceLock::new();

fn named(n: &str) -> &'static Target {
    TARGETS.iter().find(|t| t.name == n).unwrap_or_else(|| {
        panic!("module {n}: not one of {:?}", TARGETS.iter().map(|t| t.name).collect::<Vec<_>>())
    })
}

/// The target of this test process: the one select_target chose, else the
/// one LOCKSTEP_MODULE names (default q3ui).
pub fn target() -> &'static Target {
    TARGET.get_or_init(|| named(&std::env::var("LOCKSTEP_MODULE").unwrap_or_else(|_| "q3ui".into())))
}

/// Fixes the target of this test process (a test of one module calls it
/// first); panics if another was already in use.
pub fn select_target(name: &str) {
    let t = named(name);
    let got = TARGET.get_or_init(|| t);
    assert_eq!(got.name, name, "the target is already {}", got.name);
}

/// The target's C reference module (built with -g).
/// LOCKSTEP_C_SO overrides it, e.g. with a gcov build of the same sources
/// (build/q3ui-gen/cov) for the coverage check.
pub fn c_module_path() -> PathBuf {
    if let Some(p) = std::env::var_os("LOCKSTEP_C_SO") {
        return p.into();
    }
    PathBuf::from(env!("Q3REF_UI_DIR")).join(target().c_so)
}

/// The patched upstream sources the C references are built from.
pub fn oracle_dir() -> PathBuf {
    PathBuf::from(env!("Q3REF_UI_DIR")).join("oracle")
}

/// The target's Rust module, which cargo builds next to the test binary
/// (target/<profile>/deps) as a dev-dependency.
/// LOCKSTEP_RUST_SO=c runs the C reference against itself (a check of
/// the harness: what differs then is the C's own nondeterminism).
pub fn rust_module_path() -> PathBuf {
    if std::env::var("LOCKSTEP_RUST_SO").is_ok_and(|v| v == "c") {
        return c_module_path();
    }
    let exe = std::env::current_exe().unwrap();
    let deps = exe.parent().unwrap();
    let name = target().rust_so;
    for d in [deps.to_path_buf(), deps.parent().unwrap().to_path_buf()] {
        if d.join(name).exists() {
            return d.join(name);
        }
    }
    panic!("{name} not found next to {}: build it (cargo build -p <its crate>)", exe.display());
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
        let dir = std::env::temp_dir().join(format!("q3ref-ui-{}", std::process::id()));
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

// src/syscall.c: the engine side of a module for the tests.
pub type SyscallHandler = unsafe extern "C" fn(args: *mut isize) -> isize;
pub type VmMain = unsafe extern "C" fn(c_int, c_int, c_int, c_int, c_int, c_int, c_int, c_int, c_int, c_int, c_int, c_int, c_int) -> isize;
pub type CrashHandler = unsafe extern "C" fn(sig: c_int, pc: usize) -> c_int;
extern "C" {
    /// Sets the function q3ru_syscall hands its 16 arguments to.
    pub fn q3ru_set_handler(h: SyscallHandler);
    /// The variadic entry point to pass to a module's dllEntry.
    pub fn q3ru_syscall(arg: isize, ...) -> isize;
    /// vmMain(args[0..13]) under setjmp: 0 and *ret, or 1 when q3ru_abort
    /// ended it (2: nested too deep).
    pub fn q3ru_call(vm_main: VmMain, args: *const c_int, ret: *mut isize) -> c_int;
    /// From inside a syscall: abandons the innermost q3ru_call.
    pub fn q3ru_abort() -> !;
    /// src/crash.c: a crash inside a module call calls cb, which says
    /// whether to abandon the call (q3ru_abort).
    pub fn q3ru_catch_crashes(cb: CrashHandler);
}

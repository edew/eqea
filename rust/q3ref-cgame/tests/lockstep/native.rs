//! (Copied from q3ref-game's lockstep test; C names of function-local
//! statics lose GCC's ".N" suffix, so they match the Rust port's.)
//!
//! A native cgame module (the C reference or the Rust module) as one
//! participant: its symbol table (read from the file's .symtab, so static
//! functions and the Rust module's non-exported C globals have names too),
//! its writable segments saved right after dlopen and put back to make a
//! "fresh load" (the engine dlcloses and dlopens the module on every map
//! change and map_restart: VM_Restart for a DLL), and calls into vmMain
//! under q3rc_call.

use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void, CStr};
use std::path::{Path, PathBuf};

use q3ref_cgame::*;

/// The functions and data objects of one ELF file, by address (relative to
/// the load bias) and by name.
pub struct Symtab {
    /// (value, size, name), sorted by value: functions
    pub funcs: Vec<(usize, usize, String)>,
    /// (value, size, name), sorted by value: data objects
    pub objects: Vec<(usize, usize, String)>,
    pub by_name: HashMap<String, (usize, usize)>,
}

fn rd<T: Copy>(b: &[u8], off: usize) -> T {
    assert!(off + std::mem::size_of::<T>() <= b.len());
    unsafe { std::ptr::read_unaligned(b.as_ptr().add(off) as *const T) }
}

/// The last path component of a mangled Rust name: legacy
/// (`_ZN6q3game4game7g_mover12Blocked_Door17h0123456789abcdefE` ->
/// `Blocked_Door`) or v0 (see [`v0_last`]); other names unchanged.
pub fn demangle(name: &str) -> String {
    if name.starts_with("_R") {
        return v0_last(name).unwrap_or_else(|| name.to_string());
    }
    let Some(rest) = name.strip_prefix("_ZN") else { return name.to_string() };
    let b = rest.as_bytes();
    let mut i = 0;
    let mut parts = Vec::new();
    while i < b.len() && b[i].is_ascii_digit() {
        let mut n = 0usize;
        while i < b.len() && b[i].is_ascii_digit() {
            n = n * 10 + (b[i] - b'0') as usize;
            i += 1;
        }
        if i + n > b.len() {
            return name.to_string();
        }
        parts.push(&rest[i..i + n]);
        i += n;
    }
    if let Some(last) = parts.last() {
        if last.len() == 17 && last.starts_with('h') && parts.len() > 1 {
            parts.pop();
        }
    }
    parts.last().map(|s| s.to_string()).unwrap_or_else(|| name.to_string())
}

/// The last identifier of a v0-mangled plain path, parsed as one
/// (`_RNvNtNtCs<hash>_6q3game4game8g_target22target_location_linkup` ->
/// `target_location_linkup`): `N<namespace>` tags, the crate root
/// `C[s<base62>_]<ident>`, then one `[s<base62>_]<len>[_]<ident>` per tag,
/// so neither a digit in the crate hash nor an identifier ending in a
/// digit (`7ai_dmq315botai_waypoints`) is read as a length. LLVM's
/// suffixes (".llvm.<hash>", ".<n>") are dropped first. None for anything
/// that is not a plain path (generics, impls, back references).
pub fn v0_last(name: &str) -> Option<String> {
    let s = name.strip_prefix("_R")?.split('.').next().unwrap();
    let b = s.as_bytes();
    let mut i = 0;
    let mut tags = 0;
    while b.get(i) == Some(&b'N') {
        i += 2; // N and the namespace
        tags += 1;
    }
    if b.get(i) != Some(&b'C') {
        return None;
    }
    i += 1;
    let mut last = None;
    for _ in 0..=tags {
        // [s<base62>_] <decimal> [_] <bytes>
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

#[test]
fn demangle_v0() {
    // a crate hash with digits in it (6358982's cg_teamChatHeight)
    assert_eq!(
        demangle("_RNvNtNtCsbrxbmW2pS_10q3cgame_mp5cgame7cg_main17cg_teamChatHeight"),
        "cg_teamChatHeight"
    );
    // an identifier ending in a digit before the last one (9e0c504's)
    assert_eq!(demangle("_RNvNtCs1a2b3c_6q3game7ai_dmq315botai_waypoints.llvm.123"), "botai_waypoints");
    // a disambiguated function-local static, and a split global's ".N"
    assert_eq!(demangle("_RNvNvNtCs9_4q3cg5cg_ui4draws0_3buf.2"), "buf");
    // an identifier starting with a digit or '_' has a '_' after its length
    assert_eq!(demangle("_RNvCs0_4q3cg5__name"), "_name");
    assert_eq!(demangle("_ZN6q3game4game7g_mover12Blocked_Door17h0123456789abcdefE"), "Blocked_Door");
    assert_eq!(demangle("cg_entities"), "cg_entities");
    // not a plain path: unchanged
    assert_eq!(demangle("_RNvMNtCs0_4q3cg2abNtB2_1S3new"), "_RNvMNtCs0_4q3cg2abNtB2_1S3new");
}

/// The crate of a v0-mangled Rust name (`_RNvNtNtCs<hash>_10q3cgame_mp5cgame
/// ...` -> `q3cgame_mp`), or of a legacy one (its first path component).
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

#[test]
fn mangled_crate_names() {
    assert_eq!(mangled_crate("_RNvNtNtCsbrxbmW2pS_10q3cgame_mp5cgame7cg_main17cg_teamChatHeight"), Some("q3cgame_mp"));
    assert_eq!(mangled_crate("_RNvNtCs1a2b3c_6q3game7ai_dmq315botai_waypoints.llvm.123"), Some("q3game"));
    assert_eq!(mangled_crate("_ZN6q3game4game7g_mover12Blocked_Door17h0123456789abcdefE"), Some("q3game"));
    assert_eq!(mangled_crate("cg_entities"), None);
}

impl Symtab {
    pub fn read(path: &Path) -> Symtab {
        Symtab::read_filtered(path, None)
    }

    /// The symbols of one Rust crate linked into the file (`krate`), or all.
    pub fn read_filtered(path: &Path, krate: Option<&str>) -> Symtab {
        let b = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert_eq!(&b[..4], b"\x7fELF", "{}: not ELF", path.display());
        assert_eq!(b[4], 2, "{}: not ELF64", path.display());
        let shoff: u64 = rd(&b, 0x28);
        let shentsize: u16 = rd(&b, 0x3a);
        let shnum: u16 = rd(&b, 0x3c);
        let sh = |i: usize| -> (u32, u64, u64, u32, u64) {
            let o = shoff as usize + i * shentsize as usize;
            // sh_type, sh_offset, sh_size, sh_link, sh_entsize
            (rd(&b, o + 4), rd(&b, o + 0x18), rd(&b, o + 0x20), rd(&b, o + 0x28), rd(&b, o + 0x38))
        };
        let mut tab = None;
        for want in [2u32, 11] {
            for i in 0..shnum as usize {
                if sh(i).0 == want {
                    tab = Some((i, want == 2));
                    break;
                }
            }
            if tab.is_some() {
                break;
            }
        }
        let (ti, _full) = tab.expect("no symbol table");
        let (_, off, size, link, ent) = sh(ti);
        let (_, stroff, _, _, _) = sh(link as usize);
        let mut funcs = Vec::new();
        let mut objects = Vec::new();
        let mut by_name = HashMap::new();
        let mut prio: HashMap<usize, (u8, String)> = HashMap::new();
        for k in 0..(size / ent) as usize {
            let o = off as usize + k * ent as usize;
            let st_name: u32 = rd(&b, o);
            let st_info: u8 = rd(&b, o + 4);
            let st_shndx: u16 = rd(&b, o + 6);
            let st_value: u64 = rd(&b, o + 8);
            let st_size: u64 = rd(&b, o + 16);
            if st_shndx == 0 || st_value == 0 {
                continue;
            }
            let n = unsafe { CStr::from_ptr(b.as_ptr().add(stroff as usize + st_name as usize) as *const c_char) };
            let mut raw = n.to_string_lossy().to_string();
            if raw.is_empty() {
                continue;
            }
            if let Some(k) = krate {
                // the crate's C-variadic entry points: "<crate>_Com_Printf"
                let own = raw.strip_prefix(k).and_then(|r| r.strip_prefix('_')).filter(|r| k.ends_with("_mp") || !r.starts_with("mp_"));
                if let Some(r) = own {
                    raw = r.to_string();
                } else if mangled_crate(&raw) != Some(k) {
                    continue;
                }
            }
            let mut name = demangle(&raw);
            // GCC's function-local statics: "buf.2" -> "buf"
            if let Some((a, b)) = name.rsplit_once('.') {
                if !b.is_empty() && b.bytes().all(|c| c.is_ascii_digit()) {
                    name = a.to_string();
                }
            }
            let ty = st_info & 0xf;
            let global = (st_info >> 4) != 0;
            match ty {
                2 => {
                    // prefer global names, then unmangled ones, for aliases
                    let p = (global as u8) * 2 + (!raw.starts_with("_ZN")) as u8;
                    let e = prio.entry(st_value as usize).or_insert((0, String::new()));
                    if e.1.is_empty() || p > e.0 {
                        *e = (p, name.clone());
                    }
                    funcs.push((st_value as usize, st_size as usize, name.clone()));
                }
                1 => objects.push((st_value as usize, st_size as usize, name.clone())),
                _ => continue,
            }
            let e = by_name.entry(name).or_insert((st_value as usize, st_size as usize));
            if global {
                *e = (st_value as usize, st_size as usize);
            }
        }
        funcs.sort();
        funcs.dedup_by(|a, b| a.0 == b.0);
        for f in funcs.iter_mut() {
            f.2 = prio[&f.0].1.clone();
        }
        objects.sort();
        Symtab { funcs, objects, by_name }
    }

    /// The function starting exactly at rel.
    pub fn func_at(&self, rel: usize) -> Option<&str> {
        let i = self.funcs.partition_point(|f| f.0 < rel);
        self.funcs.get(i).filter(|f| f.0 == rel).map(|f| f.2.as_str())
    }

    /// The function containing rel.
    pub fn func_containing(&self, rel: usize) -> Option<&str> {
        let i = self.funcs.partition_point(|f| f.0 <= rel);
        let f = self.funcs.get(i.checked_sub(1)?)?;
        (rel < f.0 + f.1.max(1)).then_some(f.2.as_str())
    }

    /// The data object containing rel, and the offset into it.
    pub fn object_at(&self, rel: usize) -> Option<(&str, usize)> {
        let i = self.objects.partition_point(|o| o.0 <= rel);
        if i == 0 {
            return None;
        }
        let o = &self.objects[i - 1];
        if rel < o.0 + o.1.max(1) {
            Some((o.2.as_str(), rel - o.0))
        } else {
            None
        }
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

/// The load bias and the writable, non-RELRO ranges of a loaded object.
fn writable_ranges(path: &Path) -> (usize, Vec<(usize, usize)>) {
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
    for p in &f.phdrs {
        if p.p_type != 1 || p.p_flags & 2 == 0 {
            continue;
        }
        let s = f.bias + p.p_vaddr as usize;
        let e = s + p.p_memsz as usize;
        // minus the RELRO range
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
    (f.bias, out)
}

pub type DllEntry = unsafe extern "C" fn(unsafe extern "C" fn(isize, ...) -> isize);

/// How a call into vmMain ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CallEnd {
    Returned(isize),
    /// q3rc_abort (G_ERROR or an engine error)
    Aborted,
}

pub struct Native {
    pub label: String,
    pub module: Module,
    pub syms: Symtab,
    pub bias: usize,
    vm_main: VmMain,
    dll_entry: DllEntry,
    snapshot: Vec<(usize, Vec<u8>)>,
}

impl Native {
    /// The Rust module linked into the test: crate `krate`'s symbols in the
    /// executable, vmMain and dllEntry (their addresses, taken by path); its
    /// globals (the crate's writable data objects) saved now for `fresh`.
    pub fn rust(label: &str, krate: &str, table: Vec<(&'static str, usize)>) -> Native {
        let at = |n: &str| table.iter().find(|e| e.0 == n).unwrap_or_else(|| panic!("{n} not in the table")).1;
        let (vm_main, dll_entry): (VmMain, DllEntry) =
            unsafe { (std::mem::transmute(at("vmMain")), std::mem::transmute(at("dllEntry"))) };
        let module = Module::rust(table);
        let (bias, ranges) = writable_ranges(Path::new(""));
        let syms = Symtab::read_filtered(&module.path, Some(krate));
        assert!(!syms.objects.is_empty(), "no symbols of {krate} in {}", module.path.display());
        // the globals as linked: saved by the first Native of the crate in
        // the process (a later one finds them changed by the tests before)
        static PRISTINE: std::sync::Mutex<Vec<(String, Vec<(usize, Vec<u8>)>)>> = std::sync::Mutex::new(Vec::new());
        let mut pristine = PRISTINE.lock().unwrap_or_else(|e| e.into_inner());
        let k = krate.to_string();
        if !pristine.iter().any(|p| p.0 == k) {
            let snapshot = syms
                .objects
                .iter()
                .map(|&(v, size, _)| (bias + v, size))
                .filter(|&(a, size)| size > 0 && ranges.iter().any(|&(s, e)| a >= s && a + size <= e))
                .map(|(a, size)| (a, unsafe { std::slice::from_raw_parts(a as *const u8, size) }.to_vec()))
                .collect();
            pristine.push((k.clone(), snapshot));
        }
        let snapshot = pristine.iter().find(|p| p.0 == k).unwrap().1.clone();
        Native { label: label.to_string(), module, syms, bias, vm_main, dll_entry, snapshot }
    }

    pub fn load(label: &str, path: PathBuf) -> Native {
        let module = Module::load(path);
        let (bias, ranges) = writable_ranges(&module.path);
        let snapshot = ranges
            .iter()
            .map(|&(s, e)| (s, unsafe { std::slice::from_raw_parts(s as *const u8, e - s) }.to_vec()))
            .collect();
        let syms = Symtab::read(&module.path);
        let vm_main: VmMain = unsafe { module.func("vmMain") };
        let dll_entry: DllEntry = unsafe { module.func("dllEntry") };
        Native { label: label.to_string(), module, syms, bias, vm_main, dll_entry, snapshot }
    }

    /// The module as freshly loaded (its globals as in the file), then
    /// dllEntry, as VM_Create does.
    pub fn fresh(&mut self) {
        for (s, data) in &self.snapshot {
            unsafe { std::ptr::copy_nonoverlapping(data.as_ptr(), *s as *mut u8, data.len()) };
        }
        unsafe { (self.dll_entry)(q3rc_syscall) };
    }

    pub fn call(&self, args: &[c_int; 13]) -> CallEnd {
        let mut ret: isize = 0;
        match unsafe { q3rc_call(self.vm_main, args.as_ptr(), &mut ret) } {
            0 => CallEnd::Returned(ret),
            1 => CallEnd::Aborted,
            _ => panic!("vmMain calls nested too deep"),
        }
    }

    /// The address of a symbol (exported or not; the Rust module's table
    /// first), or 0.
    pub fn sym_addr(&self, name: &str) -> usize {
        if self.module.handle.is_null() {
            let p = self.module.sym_opt(name) as usize;
            if p != 0 {
                return p;
            }
        }
        match self.syms.by_name.get(name) {
            Some(&(v, _)) => self.bias + v,
            None => self.module.sym_opt(name) as usize,
        }
    }

    pub fn func_name(&self, addr: usize) -> Option<&str> {
        if addr < self.bias {
            return None;
        }
        self.syms.func_at(addr - self.bias)
    }

    /// The module's function a code address is in (a crash's pc).
    pub fn func_containing(&self, addr: usize) -> Option<&str> {
        if addr < self.bias {
            return None;
        }
        self.syms.func_containing(addr - self.bias)
    }

    /// "name+off" for an address in one of the module's data objects.
    pub fn data_name(&self, addr: usize) -> Option<String> {
        if addr < self.bias {
            return None;
        }
        self.syms.object_at(addr - self.bias).map(|(n, o)| if o == 0 { n.to_string() } else { format!("{n}+{o}") })
    }
}

/// Appends (C name, address) of functions, by path, to a table.
macro_rules! push_fns {
    ($t:ident; $($p:path),* $(,)?) => {
        $($t.push((stringify!($p).rsplit("::").next().unwrap().trim(), $p as *const () as usize));)*
    };
}

/// Appends (C name, address) of globals, by path, to a table.
macro_rules! push_vars {
    ($t:ident; $($p:path),* $(,)?) => {
        $($t.push((stringify!($p).rsplit("::").next().unwrap().trim(), &raw const $p as usize));)*
    };
}

/// (C name, address) of the Rust module's items the tests use by name,
/// taken by path: functions, and the globals no symbol may be left for
/// (the rest are found in the symbol table).
macro_rules! cg_table {
    ($k:ident) => {{
        use $k::cgame::{bg_misc as bm, cg_drawtools as dt, cg_info as ci, cg_main as cm, cg_scoreboard as sb, cg_syscalls as cs};
        let mut t: Vec<(&'static str, usize)> = Vec::new();
        push_fns!(t; cm::vmMain, cs::dllEntry);
        push_fns!(t; dt::CG_AdjustFrom640, dt::CG_ColorForHealth, dt::CG_DrawBigString, dt::CG_DrawBigStringColor, dt::CG_DrawChar,
           dt::CG_DrawPic, dt::CG_DrawRect, dt::CG_DrawSides, dt::CG_DrawSmallString, dt::CG_DrawSmallStringColor,
           dt::CG_DrawStringExt, dt::CG_DrawStrlen, dt::CG_DrawTopBottom, dt::CG_FadeColor, dt::CG_FillRect,
           dt::CG_GetColorForHealth, dt::CG_TileClear, dt::UI_DrawProportionalString, dt::UI_ProportionalSizeScale,
           dt::UI_ProportionalStringWidth);
        push_fns!(t; ci::CG_DrawInformation, ci::CG_LoadingClient, ci::CG_LoadingItem, sb::CG_DrawOldScoreboard, sb::CG_DrawOldTourneyScoreboard);
        push_vars!(t; bm::bg_numItems);
        t
    }};
}

/// q3cgame (or q3cgame-mp) as a participant.
pub fn rust_module(label: &str, mp: bool) -> Native {
    if mp {
        Native::rust(label, "q3cgame_mp", cg_table!(q3cgame_mp))
    } else {
        Native::rust(label, "q3cgame", cg_table!(q3cgame))
    }
}

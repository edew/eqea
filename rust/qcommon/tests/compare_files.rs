//! files.rs against the original files.c (crate q3ref). Each case builds
//! the same game tree twice, base, home and cd paths with loose files,
//! pk3s and a mod, starts each file system on its own copy and runs a
//! random sequence of opens, reads, seeks, writes, renames, listings,
//! pure-server calls, restarts and console commands on both. They must
//! return and print the same (paths aside), keep the same handles, and
//! leave the same files on disk.

use std::ffi::{c_char, c_int, c_long, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use proptest::prelude::*;
use q3ref::*;
use qcommon::files::{self, *};

static STATE: Mutex<()> = Mutex::new(());

extern "C" {
    fn srandom(seed: u32);
}

/// Names the ops and the trees draw on: every kind of extension files.c
/// treats specially, the three VM names, directories, case and separator
/// variants and names it must refuse.
const NAMES: &[&str] = &[
    "a.cfg",
    "q3config.cfg",
    "maps/q3dm1.bsp",
    "maps/test.bsp",
    "MAPS/Q3DM1.BSP",
    "maps\\test.bsp",
    "/maps/test.bsp",
    "scripts/base.shader",
    "scripts/x.arena",
    "scripts/y.txt",
    "vm/qagame.qvm",
    "vm/cgame.qvm",
    "vm/ui.qvm",
    "levelshots/a.tga",
    "gfx/2d/x.tga",
    "demos/a.dm_68",
    "x.dat",
    "ui/main.menu",
    "ui/a.game",
    "botfiles/a.bot",
    "sound/a.config",
    "a",
    "ab",
    "abc",
    "description.txt",
    "../evil.cfg",
    "a::b",
    "q3key",
    "new/dir/file.txt",
];

/// Never written or renamed: without them a restart is an error.
const KEEP: &[&str] = &["default.cfg", "productid.txt"];

fn name() -> impl Strategy<Value = String> {
    prop_oneof![
        8 => proptest::sample::select(NAMES).prop_map(str::to_string),
        1 => proptest::sample::select(KEEP).prop_map(str::to_string),
        // with an extension, and directories of 5 or 6 letters, so a name
        // read is never a directory (the C reads one as a file of length
        // -1 and writes before its buffer)
        1 => "([a-z]{5,6}/)?[a-zA-Z_]{1,8}\\.[a-z]{1,3}",
    ]
}

fn writable() -> impl Strategy<Value = String> {
    name().prop_filter("kept", |n| !KEEP.iter().any(|k| k.eq_ignore_ascii_case(n.trim_start_matches(['/', '\\']))))
}

#[derive(Debug, Clone)]
struct Pk3 {
    name: String,
    entries: Vec<(String, Vec<u8>, bool)>,
    // cut the central directory short after this many entries
    broken: Option<usize>,
}

#[derive(Debug, Clone)]
struct Tree {
    base: Vec<(String, Vec<u8>)>,
    base_paks: Vec<Pk3>,
    home: Option<Vec<(String, Vec<u8>)>>, // None: home is the base path
    cd: Option<Vec<(String, Vec<u8>)>>,
    mod_paks: Vec<Pk3>,
    mod_desc: Option<Vec<u8>>,
    game: u8,     // 0 none, 1 mymod, 2 missing mod
    basegame: u8, // 0 none, 1 mymod
    restricted: u8, // 0 no, 1 no productid.txt, 2 fs_restrict 1
    copyfiles: bool,
    debug: bool,
}

fn data() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        3 => proptest::collection::vec(any::<u8>(), 0..300),
        // x and newline from small values: each element keeps its shrinking
        // state, which a prop_oneof makes large
        1 => proptest::collection::vec(any::<bool>(), 60_000..90_000)
            .prop_map(|v| v.into_iter().map(|b| if b { b'x' } else { b'\n' }).collect()),
    ]
}

fn files() -> impl Strategy<Value = Vec<(String, Vec<u8>)>> {
    proptest::collection::vec((proptest::sample::select(NAMES).prop_map(str::to_string), data()), 0..6)
}

fn pk3() -> impl Strategy<Value = Pk3> {
    (
        proptest::sample::select(&["pak0.pk3", "pak1.pk3", "zz.pk3", "A.pk3", "a.pk3", "b.PK3", "pak8.pk3"][..]),
        proptest::collection::vec(
            (
                prop_oneof![
                    6 => proptest::sample::select(NAMES).prop_map(str::to_string),
                    1 => Just("default.cfg".to_string()),
                    1 => "[a-z]{1,8}/[a-z]{1,8}\\.[a-z]{1,3}",
                ],
                data(),
                any::<bool>(),
            ),
            0..10,
        ),
        prop_oneof![6 => Just(None), 1 => (0usize..5).prop_map(Some)],
    )
        .prop_map(|(name, entries, broken)| Pk3 { name: name.to_string(), entries, broken })
}

fn tree() -> impl Strategy<Value = Tree> {
    (
        files(),
        proptest::collection::vec(pk3(), 0..4),
        prop_oneof![Just(None), files().prop_map(Some)],
        prop_oneof![2 => Just(None), 1 => files().prop_map(Some)],
        proptest::collection::vec(pk3(), 0..2),
        prop_oneof![Just(None), proptest::collection::vec(any::<u8>(), 0..80).prop_map(Some)],
        (0u8..3, 0u8..2, prop_oneof![6 => Just(0u8), 1 => 1u8..3], any::<bool>(), any::<bool>()),
    )
        .prop_map(|(base, base_paks, home, cd, mod_paks, mod_desc, (game, basegame, restricted, copyfiles, debug))| Tree {
            base,
            base_paks,
            home,
            cd,
            mod_paks,
            mod_desc,
            game,
            basegame,
            restricted,
            copyfiles,
            debug,
        })
}

#[derive(Debug, Clone)]
enum Op {
    Exists(String),
    Open(String, bool),
    OpenMode(String, c_int),
    Read(usize, c_int),
    Read2(usize, c_int),
    Seek(usize, c_long, c_int),
    Tell(usize),
    Length(usize),
    Write(usize, Vec<u8>),
    Printf(usize, String),
    Flush(usize),
    Close(usize),
    ReadFile(String, bool),
    WriteFile(String, Vec<u8>),
    InPak(String),
    Rename(String, String),
    SvRename(String, String),
    FileExists(String),
    SvFileExists(String),
    SvOpenRead(String),
    SvOpenWrite(String),
    List(String, String),
    ListFiltered(String, String, String),
    GetFileList(String, String, c_int),
    Strings,
    ClearRefs(c_int),
    SetLoaded(Vec<usize>, Vec<c_int>, Vec<String>),
    SetReferenced(Vec<usize>, Vec<c_int>, Vec<String>),
    SetGame(u8),
    Compare(c_int, bool),
    Restart(c_int),
    ConditionalRestart(c_int),
    Command(String),
    Names(String, String),
    FullyInit(bool),
}

fn dir_arg() -> impl Strategy<Value = String> {
    proptest::sample::select(&["", "maps", "maps/", "scripts", "vm", "/", "ui", "gfx", "gfx/2d", "new", "x"][..]).prop_map(str::to_string)
}

fn ext_arg() -> impl Strategy<Value = String> {
    proptest::sample::select(&["", ".bsp", ".cfg", "/", ".pk3", "shader", ".qvm", ".TXT"][..]).prop_map(str::to_string)
}

fn filter_arg() -> impl Strategy<Value = String> {
    proptest::sample::select(&["*", "*.cfg", "maps/*", "*a*", "?a*", "[a-m]*", "*q3dm*.bsp", "vm/*.qvm", "x"][..])
        .prop_map(str::to_string)
}

fn pak_names() -> impl Strategy<Value = Vec<String>> {
    proptest::collection::vec(
        prop_oneof![
            "[a-z0-9]{1,6}(/[a-z0-9]{1,6})?",
            Just("baseq3/pak0".to_string()),
            Just("baseq3/pak3".to_string()),
            Just("mymod/zz".to_string()),
        ],
        0..6,
    )
}

fn op() -> impl Strategy<Value = Op> {
    let h = 0usize..8;
    prop_oneof![
        2 => name().prop_map(Op::Exists),
        6 => (name(), any::<bool>()).prop_map(|(n, u)| Op::Open(n, u)),
        3 => (prop_oneof![name(), writable()], 0 as c_int..4).prop_map(|(n, m)| Op::OpenMode(n, m)),
        8 => (h.clone(), prop_oneof![0 as c_int..20, 0 as c_int..70_000]).prop_map(|(h, n)| Op::Read(h, n)),
        3 => (h.clone(), 0 as c_int..5000).prop_map(|(h, n)| Op::Read2(h, n)),
        4 => (h.clone(), prop_oneof![-100 as c_long..100, 0 as c_long..65_536, Just(0)], 0 as c_int..3)
            .prop_map(|(h, o, w)| Op::Seek(h, o, w)),
        2 => h.clone().prop_map(Op::Tell),
        2 => h.clone().prop_map(Op::Length),
        4 => (h.clone(), proptest::collection::vec(any::<u8>(), 0..200)).prop_map(|(h, d)| Op::Write(h, d)),
        2 => (h.clone(), "[a-z %]{0,20}").prop_map(|(h, s)| Op::Printf(h, s.replace('%', "%%"))),
        1 => h.clone().prop_map(Op::Flush),
        4 => h.clone().prop_map(Op::Close),
        5 => (name(), any::<bool>()).prop_map(|(n, b)| Op::ReadFile(n, b)),
        2 => (writable(), proptest::collection::vec(any::<u8>(), 0..200)).prop_map(|(n, d)| Op::WriteFile(n, d)),
        2 => name().prop_map(Op::InPak),
        2 => (writable(), writable()).prop_map(|(a, b)| Op::Rename(a, b)),
        1 => (writable(), writable()).prop_map(|(a, b)| Op::SvRename(a, b)),
        1 => name().prop_map(Op::FileExists),
        1 => name().prop_map(Op::SvFileExists),
        2 => name().prop_map(Op::SvOpenRead),
        1 => writable().prop_map(Op::SvOpenWrite),
        3 => (dir_arg(), ext_arg()).prop_map(|(d, e)| Op::List(d, e)),
        2 => (dir_arg(), ext_arg(), filter_arg()).prop_map(|(d, e, f)| Op::ListFiltered(d, e, f)),
        2 => (prop_oneof![dir_arg(), Just("$modlist".to_string())], ext_arg(), prop_oneof![1 as c_int..40, 1 as c_int..4096])
            .prop_map(|(d, e, n)| Op::GetFileList(d, e, n)),
        3 => Just(Op::Strings),
        1 => (0 as c_int..16).prop_map(Op::ClearRefs),
        2 => (proptest::collection::vec(0usize..8, 0..4), proptest::collection::vec(any::<c_int>(), 0..2), pak_names())
            .prop_map(|(i, j, n)| Op::SetLoaded(i, j, n)),
        2 => (proptest::collection::vec(0usize..8, 0..4), proptest::collection::vec(any::<c_int>(), 0..2), pak_names())
            .prop_map(|(i, j, n)| Op::SetReferenced(i, j, n)),
        1 => (0u8..3).prop_map(Op::SetGame),
        2 => (prop_oneof![1 as c_int..30, Just(1024)], any::<bool>()).prop_map(|(n, d)| Op::Compare(n, d)),
        1 => prop_oneof![Just(0 as c_int), any::<c_int>()].prop_map(Op::Restart),
        1 => prop_oneof![Just(0 as c_int), any::<c_int>()].prop_map(Op::ConditionalRestart),
        3 => prop_oneof![
            Just("path".to_string()),
            (dir_arg(), ext_arg()).prop_map(|(d, e)| format!("dir \"{d}\" \"{e}\"")),
            dir_arg().prop_map(|d| format!("dir \"{d}\"")),
            Just("dir".to_string()),
            filter_arg().prop_map(|f| format!("fdir \"{f}\"")),
            Just("fdir".to_string()),
            name().prop_map(|n| format!("touchFile \"{n}\"")),
        ]
        .prop_map(Op::Command),
        2 => ("[a-zA-Z0-9/\\\\:._]{0,14}", "[a-zA-Z0-9/\\\\:._]{0,14}").prop_map(|(a, b)| Op::Names(a, b)),
        1 => any::<bool>().prop_map(Op::FullyInit),
    ]
}

fn le16(v: &mut Vec<u8>, x: u16) {
    v.extend_from_slice(&x.to_le_bytes());
}
fn le32(v: &mut Vec<u8>, x: u32) {
    v.extend_from_slice(&x.to_le_bytes());
}

fn crc32(data: &[u8]) -> u32 {
    let mut c = !0u32;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xedb88320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

fn zip_bytes(p: &Pk3) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (i, (name, data, deflate)) in p.entries.iter().enumerate() {
        // an empty default.cfg is fatal to the start of both sides
        let data = if name == "default.cfg" && data.is_empty() { &b"//\n".to_vec() } else { data };
        let packed = if *deflate { miniz_oxide::deflate::compress_to_vec(data, 6) } else { data.clone() };
        let offset = out.len() as u32;
        le32(&mut out, 0x04034b50);
        le16(&mut out, 20);
        le16(&mut out, 0);
        le16(&mut out, if *deflate { 8 } else { 0 });
        le32(&mut out, 0);
        le32(&mut out, crc32(data));
        le32(&mut out, packed.len() as u32);
        le32(&mut out, data.len() as u32);
        le16(&mut out, name.len() as u16);
        le16(&mut out, 0);
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(&packed);
        let magic = if p.broken == Some(i) { 0x12345678 } else { 0x02014b50 };
        le32(&mut central, magic);
        le16(&mut central, 20);
        le16(&mut central, 20);
        le16(&mut central, 0);
        le16(&mut central, if *deflate { 8 } else { 0 });
        le32(&mut central, 0);
        le32(&mut central, crc32(data));
        le32(&mut central, packed.len() as u32);
        le32(&mut central, data.len() as u32);
        le16(&mut central, name.len() as u16);
        le16(&mut central, 0);
        le16(&mut central, 0);
        le16(&mut central, 0);
        le16(&mut central, 0);
        le32(&mut central, 0);
        le32(&mut central, offset);
        central.extend_from_slice(name.as_bytes());
    }
    let cd = out.len() as u32;
    out.extend_from_slice(&central);
    le32(&mut out, 0x06054b50);
    le16(&mut out, 0);
    le16(&mut out, 0);
    le16(&mut out, p.entries.len() as u16);
    le16(&mut out, p.entries.len() as u16);
    le32(&mut out, central.len() as u32);
    le32(&mut out, cd);
    le16(&mut out, 0);
    out
}

/// productid.txt as id's full game has it, from files.c's scrambled copy.
fn product_id() -> Vec<u8> {
    const SCRAMBLED: [u8; 152] = [
        220, 129, 255, 108, 244, 163, 171, 55, 133, 65, 199, 36, 140, 222, 53, 99, 65, 171, 175, 232, 236, 193, 210,
        250, 169, 104, 231, 231, 21, 201, 170, 208, 135, 175, 130, 136, 85, 215, 71, 23, 96, 32, 96, 83, 44, 240,
        219, 138, 184, 215, 73, 27, 196, 247, 55, 139, 148, 68, 78, 203, 213, 238, 139, 23, 45, 205, 118, 186, 236,
        230, 231, 107, 212, 1, 10, 98, 30, 20, 116, 180, 216, 248, 166, 35, 45, 22, 215, 229, 35, 116, 250, 167, 117,
        3, 57, 55, 201, 229, 218, 222, 128, 12, 141, 149, 32, 110, 168, 215, 184, 53, 31, 147, 62, 12, 138, 67, 132,
        54, 125, 6, 221, 148, 140, 4, 21, 44, 198, 3, 126, 12, 100, 236, 61, 42, 44, 251, 15, 135, 14, 134, 89, 92,
        177, 246, 152, 106, 124, 78, 118, 80, 28, 42,
    ];
    let mut seed: i32 = 5000;
    SCRAMBLED
        .iter()
        .map(|&b| {
            let c = b ^ (seed & 255) as u8;
            seed = seed.wrapping_mul(69069).wrapping_add(1);
            c
        })
        .collect()
}

fn put(root: &Path, rel: &str, data: &[u8]) {
    let rel = rel.replace('\\', "/");
    let rel = rel.trim_start_matches('/');
    if rel.split('/').any(|c| c == ".." || c.is_empty()) || rel.contains("::") {
        return;
    }
    let p = root.join(rel);
    if let Some(d) = p.parent() {
        if std::fs::create_dir_all(d).is_err() {
            return;
        }
    }
    let _ = std::fs::write(p, data);
}

fn build(root: &Path, t: &Tree) {
    let _ = std::fs::remove_dir_all(root);
    let base = root.join("base");
    std::fs::create_dir_all(base.join("baseq3")).unwrap();
    put(&base, "baseq3/default.cfg", b"// default\n");
    if t.restricted != 1 {
        put(&base, "baseq3/productid.txt", &product_id());
    }
    put(&base, "demota/default.cfg", b"// demo\n");
    for (n, d) in &t.base {
        put(&base.join("baseq3"), n, d);
    }
    for p in &t.base_paks {
        put(&base.join("baseq3"), &p.name, &zip_bytes(p));
    }
    if let Some(h) = &t.home {
        let home = root.join("home");
        std::fs::create_dir_all(home.join("baseq3")).unwrap();
        for (n, d) in h {
            put(&home.join("baseq3"), n, d);
        }
    }
    if let Some(c) = &t.cd {
        let cd = root.join("cd");
        std::fs::create_dir_all(cd.join("baseq3")).unwrap();
        for (n, d) in c {
            put(&cd.join("baseq3"), n, d);
        }
    }
    let modroot = if t.home.is_some() { root.join("home") } else { base.clone() };
    for p in &t.mod_paks {
        put(&modroot.join("mymod"), &p.name, &zip_bytes(p));
    }
    if let Some(d) = &t.mod_desc {
        put(&modroot.join("mymod"), "description.txt", d);
    }
}

/// Every file under root, by relative path, with its bytes.
fn snapshot(root: &Path) -> Vec<(String, Vec<u8>)> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(root, &p, out);
            } else {
                out.push((p.strip_prefix(root).unwrap().display().to_string(), std::fs::read(&p).unwrap_or_default()));
            }
        }
    }
    let mut v = vec![];
    walk(root, root, &mut v);
    v.sort();
    v
}

fn cs(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap()
}

unsafe fn text(p: *const c_char) -> Vec<u8> {
    if p.is_null() {
        b"(null)".to_vec()
    } else {
        CStr::from_ptr(p).to_bytes().to_vec()
    }
}

unsafe fn list(p: *mut *mut c_char, n: c_int) -> Vec<Vec<u8>> {
    if p.is_null() {
        return vec![];
    }
    (0..n as usize).map(|i| text(*p.add(i))).collect()
}

struct Ctx {
    croot: Vec<u8>,
    rroot: Vec<u8>,
    // the handles both opened, the same numbers in each, and whether a
    // FILE may be written (zip handles may not)
    handles: Vec<(c_int, bool)>,
    seed: u32,
    // a pk3 whose central directory stops early leaves entries with no
    // name, which the C's listings dereference: no listings then
    broken: bool,
    // referenced pak checksums set with fewer names: FS_ComparePaks hands
    // the C a NULL name, which it crashes on, so no comparing then
    short_names: bool,
}

fn replace(v: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(v.len());
    let mut i = 0;
    while i < v.len() {
        if !from.is_empty() && v[i..].starts_with(from) {
            out.extend_from_slice(to);
            i += from.len();
        } else {
            out.push(v[i]);
            i += 1;
        }
    }
    out
}

fn take_output() -> Vec<u8> {
    let mut buf = vec![0 as c_char; 1 << 20];
    let n = unsafe { ref_shim_take_output(buf.as_mut_ptr(), buf.len() as c_int) };
    buf[..n as usize].iter().map(|&c| c as u8).collect()
}

impl Ctx {
    /// Runs one op on the reference, then the port, from the same random
    /// seed; their results and output must match with the roots swapped
    /// for ROOT.
    unsafe fn both<T: PartialEq + std::fmt::Debug>(
        &mut self,
        what: &str,
        c: impl FnOnce() -> T,
        r: impl FnOnce() -> T,
    ) -> Result<T, TestCaseError> {
        self.seed = self.seed.wrapping_mul(1103515245).wrapping_add(12345);
        take_output();
        srandom(self.seed);
        let a = c();
        let co = replace(&take_output(), &self.croot, b"ROOT");
        srandom(self.seed);
        let b = r();
        let ro = replace(&take_output(), &self.rroot, b"ROOT");
        prop_assert_eq!(String::from_utf8_lossy(&co), String::from_utf8_lossy(&ro), "{} output", what);
        prop_assert_eq!(&a, &b, "{}", what);
        Ok(a)
    }

    unsafe fn same_handles(&self) -> Result<(), TestCaseError> {
        for h in 0..64 {
            let mut c = [0 as c_int; 8];
            let cn = text(ref_fs_handle(h, c.as_mut_ptr()));
            let r = files::handle_for_tests(h);
            let rn = text(files::handle_name_for_tests(h));
            prop_assert_eq!((c, cn), (r, rn), "handle {}", h);
        }
        for w in 0..5 {
            prop_assert_eq!(ref_fs_counts(w), files::counts_for_tests(w), "count {}", w);
        }
        Ok(())
    }

    fn handle(&self, i: usize) -> Option<(c_int, bool)> {
        if self.handles.is_empty() {
            None
        } else {
            Some(self.handles[i % self.handles.len()])
        }
    }

    /// Closes the open handles that share their pak's unzFile. A unique
    /// open copies the shared handle's open-file state, and opening the
    /// copy frees it under the shared handle (see files.rs): the C then
    /// reads freed memory.
    unsafe fn close_shared(&mut self) -> Result<(), TestCaseError> {
        let shared: Vec<c_int> = self
            .handles
            .iter()
            .map(|&(h, _)| h)
            .filter(|&h| {
                let st = files::handle_for_tests(h);
                st[0] != 0 && st[1] == 0
            })
            .collect();
        for h in shared {
            self.handles.retain(|&(x, _)| x != h);
            self.both("close shared", || ref_FS_FCloseFile(h), || FS_FCloseFile(h))?;
        }
        Ok(())
    }

    unsafe fn close_all(&mut self) -> Result<(), TestCaseError> {
        for (h, _) in std::mem::take(&mut self.handles) {
            self.both("close", || ref_FS_FCloseFile(h), || FS_FCloseFile(h))?;
        }
        Ok(())
    }

    unsafe fn opened(&mut self, h: c_int, writable: bool) {
        if h > 0 && !self.handles.iter().any(|&(x, _)| x == h) {
            self.handles.push((h, writable));
        }
    }

    unsafe fn run(&mut self, op: &Op) -> Result<(), TestCaseError> {
        match op {
            Op::Exists(n) => {
                let n = cs(n);
                self.both("exists", || ref_FS_FOpenFileRead(n.as_ptr(), std::ptr::null_mut(), 0), || {
                    FS_FOpenFileRead(n.as_ptr(), std::ptr::null_mut(), 0)
                })?;
            }
            Op::Open(n, unique) => {
                if self.handles.len() >= 40 {
                    return Ok(());
                }
                if *unique {
                    self.close_shared()?;
                }
                let n = cs(n);
                let u = *unique as c_int;
                let (_, h) = self.both(
                    "open",
                    || {
                        let mut h = 0;
                        (ref_FS_FOpenFileRead(n.as_ptr(), &mut h, u), h)
                    },
                    || {
                        let mut h = 0;
                        (FS_FOpenFileRead(n.as_ptr(), &mut h, u), h)
                    },
                )?;
                let zip = files::handle_for_tests(h)[0] != 0;
                self.opened(h, !zip);
            }
            Op::OpenMode(n, mode) => {
                if self.handles.len() >= 40 {
                    return Ok(());
                }
                if *mode != 0 && KEEP.iter().any(|k| n.trim_start_matches(['/', '\\']).eq_ignore_ascii_case(k)) {
                    return Ok(());
                }
                if *mode == 0 {
                    // FS_READ opens unique
                    self.close_shared()?;
                }
                let n = cs(n);
                let (_, h) = self.both(
                    "open by mode",
                    || {
                        let mut h = 0;
                        (ref_FS_FOpenFileByMode(n.as_ptr(), &mut h, *mode), h)
                    },
                    || {
                        let mut h = 0;
                        (FS_FOpenFileByMode(n.as_ptr(), &mut h, *mode), h)
                    },
                )?;
                let zip = files::handle_for_tests(h)[0] != 0;
                self.opened(h, *mode != 0 && !zip);
            }
            Op::Read(i, len) | Op::Read2(i, len) => {
                let Some((h, _)) = self.handle(*i) else { return Ok(()) };
                let two = matches!(op, Op::Read2(..));
                let len = *len;
                self.both(
                    "read",
                    || {
                        let mut b = vec![0u8; len as usize];
                        let p = b.as_mut_ptr() as *mut c_void;
                        let r = if two { ref_FS_Read2(p, len, h) } else { ref_FS_Read(p, len, h) };
                        (r, b)
                    },
                    || {
                        let mut b = vec![0u8; len as usize];
                        let p = b.as_mut_ptr() as *mut c_void;
                        let r = if two { FS_Read2(p, len, h) } else { FS_Read(p, len, h) };
                        (r, b)
                    },
                )?;
            }
            Op::Seek(i, off, origin) => {
                let Some((h, writable)) = self.handle(*i) else { return Ok(()) };
                let _ = writable;
                let zip = files::handle_for_tests(h)[0] != 0;
                // a zip only seeks forward from the start, under 64 KB
                let off = if zip { off.rem_euclid(65_536) } else { *off };
                self.both("seek", || ref_FS_Seek(h, off, *origin), || FS_Seek(h, off, *origin))?;
            }
            Op::Tell(i) => {
                let Some((h, _)) = self.handle(*i) else { return Ok(()) };
                self.both("tell", || ref_FS_FTell(h), || FS_FTell(h))?;
            }
            Op::Length(i) => {
                let Some((h, _)) = self.handle(*i) else { return Ok(()) };
                if files::handle_for_tests(h)[0] != 0 {
                    return Ok(());
                }
                self.both("filelength", || ref_FS_filelength(h), || FS_filelength(h))?;
            }
            Op::Write(i, d) => {
                let Some((h, true)) = self.handle(*i) else { return Ok(()) };
                let p = d.as_ptr() as *const c_void;
                let n = d.len() as c_int;
                self.both("write", || ref_FS_Write(p, n, h), || FS_Write(p, n, h))?;
            }
            Op::Printf(i, s) => {
                let Some((h, true)) = self.handle(*i) else { return Ok(()) };
                let s = cs(s);
                self.both("printf", || ref_FS_Printf(h, s.as_ptr()), || qcommon_fs_printf(h, s.as_ptr()))?;
            }
            Op::Flush(i) => {
                let Some((h, true)) = self.handle(*i) else { return Ok(()) };
                self.both("flush", || ref_FS_Flush(h), || FS_Flush(h))?;
                self.both("force flush", || ref_FS_ForceFlush(h), || FS_ForceFlush(h))?;
            }
            Op::Close(i) => {
                let Some((h, _)) = self.handle(*i) else { return Ok(()) };
                self.handles.retain(|&(x, _)| x != h);
                self.both("close", || ref_FS_FCloseFile(h), || FS_FCloseFile(h))?;
            }
            Op::ReadFile(n, want) => {
                let n = cs(n);
                let want = *want;
                if n.as_bytes().is_empty() {
                    return Ok(());
                }
                self.both(
                    "readfile",
                    || {
                        let mut b: *mut c_void = std::ptr::null_mut();
                        let l = ref_FS_ReadFile(n.as_ptr(), if want { &mut b } else { std::ptr::null_mut() });
                        let v = if b.is_null() { None } else { Some(std::slice::from_raw_parts(b as *const u8, l as usize + 1).to_vec()) };
                        if !b.is_null() {
                            ref_FS_FreeFile(b);
                        }
                        (l, v)
                    },
                    || {
                        let mut b: *mut c_void = std::ptr::null_mut();
                        let l = FS_ReadFile(n.as_ptr(), if want { &mut b } else { std::ptr::null_mut() });
                        let v = if b.is_null() { None } else { Some(std::slice::from_raw_parts(b as *const u8, l as usize + 1).to_vec()) };
                        if !b.is_null() {
                            FS_FreeFile(b);
                        }
                        (l, v)
                    },
                )?;
            }
            Op::WriteFile(n, d) => {
                let n = cs(n);
                let p = d.as_ptr() as *const c_void;
                let l = d.len() as c_int;
                self.both("writefile", || ref_FS_WriteFile(n.as_ptr(), p, l), || FS_WriteFile(n.as_ptr(), p, l))?;
            }
            Op::InPak(n) => {
                let n = cs(n);
                self.both(
                    "in pak",
                    || {
                        let mut s = 7;
                        (ref_FS_FileIsInPAK(n.as_ptr(), &mut s), s)
                    },
                    || {
                        let mut s = 7;
                        (FS_FileIsInPAK(n.as_ptr(), &mut s), s)
                    },
                )?;
            }
            Op::Rename(a, b) | Op::SvRename(a, b) => {
                let (a, b) = (cs(a), cs(b));
                if matches!(op, Op::Rename(..)) {
                    self.both("rename", || ref_FS_Rename(a.as_ptr(), b.as_ptr()), || FS_Rename(a.as_ptr(), b.as_ptr()))?;
                } else {
                    self.both("sv rename", || ref_FS_SV_Rename(a.as_ptr(), b.as_ptr()), || FS_SV_Rename(a.as_ptr(), b.as_ptr()))?;
                }
            }
            Op::FileExists(n) => {
                let n = cs(n);
                self.both("file exists", || ref_FS_FileExists(n.as_ptr()), || FS_FileExists(n.as_ptr()))?;
            }
            Op::SvFileExists(n) => {
                let n = cs(n);
                self.both("sv file exists", || ref_FS_SV_FileExists(n.as_ptr()), || FS_SV_FileExists(n.as_ptr()))?;
            }
            Op::SvOpenRead(n) => {
                if self.handles.len() >= 40 {
                    return Ok(());
                }
                let n = cs(n);
                let (_, h) = self.both(
                    "sv open read",
                    || {
                        let mut h = 0;
                        (ref_FS_SV_FOpenFileRead(n.as_ptr(), &mut h), h)
                    },
                    || {
                        let mut h = 0;
                        (FS_SV_FOpenFileRead(n.as_ptr(), &mut h), h)
                    },
                )?;
                self.opened(h, false);
            }
            Op::SvOpenWrite(n) => {
                if self.handles.len() >= 40 {
                    return Ok(());
                }
                let n = cs(n);
                let h = self.both("sv open write", || ref_FS_SV_FOpenFileWrite(n.as_ptr()), || FS_SV_FOpenFileWrite(n.as_ptr()))?;
                self.opened(h, true);
            }
            Op::List(d, e) | Op::ListFiltered(d, e, _) => {
                if self.broken {
                    return Ok(());
                }
                let (d, e) = (cs(d), cs(e));
                let f = match op {
                    Op::ListFiltered(_, _, f) => Some(cs(f)),
                    _ => None,
                };
                let fp = f.as_ref().map_or(std::ptr::null_mut(), |f| f.as_ptr() as *mut c_char);
                self.both(
                    "list",
                    || {
                        let mut n = 0;
                        let l = ref_FS_ListFilteredFiles(d.as_ptr(), e.as_ptr(), fp, &mut n);
                        let v = list(l, n);
                        ref_FS_SortFileList(l, n);
                        let s = list(l, n);
                        ref_FS_FreeFileList(l);
                        (n, v, s)
                    },
                    || {
                        let mut n = 0;
                        let l = FS_ListFilteredFiles(d.as_ptr(), e.as_ptr(), fp, &mut n);
                        let v = list(l, n);
                        FS_SortFileList(l, n);
                        let s = list(l, n);
                        FS_FreeFileList(l);
                        (n, v, s)
                    },
                )?;
            }
            Op::GetFileList(d, e, size) => {
                if self.broken && d != "$modlist" {
                    return Ok(());
                }
                let (d, e) = (cs(d), cs(e));
                let size = *size;
                self.both(
                    "get file list",
                    || {
                        let mut b = vec![0x55 as c_char; size as usize + 1];
                        let n = ref_FS_GetFileList(d.as_ptr(), e.as_ptr(), b.as_mut_ptr(), size);
                        (n, b)
                    },
                    || {
                        let mut b = vec![0x55 as c_char; size as usize + 1];
                        let n = FS_GetFileList(d.as_ptr(), e.as_ptr(), b.as_mut_ptr(), size);
                        (n, b)
                    },
                )?;
            }
            Op::Strings => {
                self.both(
                    "pak strings",
                    || {
                        [
                            text(ref_FS_GamePureChecksum()),
                            text(ref_FS_LoadedPakChecksums()),
                            text(ref_FS_LoadedPakNames()),
                            text(ref_FS_LoadedPakPureChecksums()),
                            text(ref_FS_ReferencedPakChecksums()),
                            text(ref_FS_ReferencedPakPureChecksums()),
                            text(ref_FS_ReferencedPakNames()),
                            vec![ref_FS_Initialized() as u8, ref_FS_LoadStack() as u8],
                        ]
                    },
                    || {
                        [
                            text(FS_GamePureChecksum()),
                            text(FS_LoadedPakChecksums()),
                            text(FS_LoadedPakNames()),
                            text(FS_LoadedPakPureChecksums()),
                            text(FS_ReferencedPakChecksums()),
                            text(FS_ReferencedPakPureChecksums()),
                            text(FS_ReferencedPakNames()),
                            vec![FS_Initialized() as u8, FS_LoadStack() as u8],
                        ]
                    },
                )?;
            }
            Op::ClearRefs(f) => {
                self.both("clear refs", || ref_FS_ClearPakReferences(*f), || FS_ClearPakReferences(*f))?;
            }
            Op::SetLoaded(pick, junk, names) | Op::SetReferenced(pick, junk, names) => {
                let loaded = matches!(op, Op::SetLoaded(..));
                if loaded {
                    // may restart, which frees the paks shared handles use
                    self.close_all()?;
                }
                let sums: Vec<String> = String::from_utf8_lossy(&text(ref_FS_LoadedPakChecksums()))
                    .split_whitespace()
                    .map(str::to_string)
                    .collect();
                let mut s: Vec<String> = pick.iter().filter_map(|&i| sums.get(i).cloned()).collect();
                s.extend(junk.iter().map(|j| j.to_string()));
                // mostly a name for each checksum, padded; none at all
                // leaves the names NULL (see short_names)
                let mut names = names.clone();
                while !names.is_empty() && names.len() < s.len() {
                    names.push(format!("pad{}", names.len()));
                }
                if !loaded {
                    self.short_names = names.len() < s.len();
                }
                let s = cs(&s.join(" "));
                let n = cs(&names.join(" "));
                if loaded {
                    self.both("set loaded", || ref_FS_PureServerSetLoadedPaks(s.as_ptr(), n.as_ptr()), || {
                        FS_PureServerSetLoadedPaks(s.as_ptr(), n.as_ptr())
                    })?;
                } else {
                    self.both("set referenced", || ref_FS_PureServerSetReferencedPaks(s.as_ptr(), n.as_ptr()), || {
                        FS_PureServerSetReferencedPaks(s.as_ptr(), n.as_ptr())
                    })?;
                }
            }
            Op::Compare(len, dl) => {
                if self.short_names {
                    return Ok(());
                }
                let (len, dl) = (*len, *dl as c_int);
                self.both(
                    "compare paks",
                    || {
                        let mut b = vec![0x55 as c_char; len as usize];
                        (ref_FS_ComparePaks(b.as_mut_ptr(), len, dl), b)
                    },
                    || {
                        let mut b = vec![0x55 as c_char; len as usize];
                        (FS_ComparePaks(b.as_mut_ptr(), len, dl), b)
                    },
                )?;
            }
            Op::Restart(feed) | Op::ConditionalRestart(feed) => {
                self.close_all()?;
                if matches!(op, Op::Restart(..)) {
                    self.both("restart", || ref_FS_Restart(*feed), || FS_Restart(*feed))?;
                } else {
                    self.both("conditional restart", || ref_FS_ConditionalRestart(*feed), || FS_ConditionalRestart(*feed))?;
                }
                // FS_Restart may queue "exec q3config.cfg"
                self.both("execute", || ref_Cbuf_Execute(), || qcommon::cmd::Cbuf_Execute())?;
            }
            Op::Command(c) => {
                if self.broken && (c.starts_with("dir") || c.starts_with("fdir")) {
                    return Ok(());
                }
                let c = cs(c);
                self.both("command", || ref_Cmd_ExecuteString(c.as_ptr()), || qcommon::cmd::Cmd_ExecuteString(c.as_ptr()))?;
            }
            Op::Names(a, b) => {
                let (a, b) = (cs(a), cs(b));
                self.both(
                    "names",
                    || {
                        (
                            ref_FS_FilenameCompare(a.as_ptr(), b.as_ptr()),
                            ref_FS_PathCmp(a.as_ptr(), b.as_ptr()),
                            ref_FS_idPak(a.as_ptr() as *mut c_char, c"baseq3".as_ptr() as *mut c_char),
                        )
                    },
                    || {
                        (
                            FS_FilenameCompare(a.as_ptr(), b.as_ptr()),
                            FS_PathCmp(a.as_ptr(), b.as_ptr()),
                            FS_idPak(a.as_ptr() as *mut c_char, c"baseq3".as_ptr() as *mut c_char),
                        )
                    },
                )?;
            }
            Op::SetGame(g) => {
                let v = [&b""[..], b"mymod", b"nomod"][*g as usize];
                set(true, "fs_game", v);
                set(false, "fs_game", v);
                take_output();
            }
            Op::FullyInit(on) => {
                ref_shim_set_fully_initialized(*on as c_int);
            }
        }
        self.same_handles()
    }
}

/// The port's FS_Printf is fs_printf.c's, C like the reference's.
unsafe fn qcommon_fs_printf(h: c_int, s: *const c_char) {
    extern "C" {
        fn FS_Printf(h: c_int, fmt: *const c_char, ...);
    }
    FS_Printf(h, s)
}

unsafe fn set(c: bool, name: &str, value: &[u8]) {
    let n = cs(name);
    let v = CString::new(value).unwrap();
    if c {
        ref_Cvar_Set(n.as_ptr(), v.as_ptr());
    } else {
        qcommon::cvar::Cvar_Set(n.as_ptr(), v.as_ptr());
    }
}

fn root() -> PathBuf {
    std::env::temp_dir().join(format!("q3files-{}", std::process::id()))
}

fn check(t: &Tree, ops: &[Op]) -> Result<(), TestCaseError> {
    let _g = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if let Ok(p) = std::env::var("FILES_TRACE") {
        std::fs::write(p, format!("{t:#?}\n{ops:#?}")).unwrap();
    }
    let (croot, rroot) = (root().join("c"), root().join("r"));
    build(&croot, t);
    build(&rroot, t);
    let mut cx = Ctx {
        croot: croot.display().to_string().into_bytes(),
        rroot: rroot.display().to_string().into_bytes(),
        handles: vec![],
        seed: 1,
        short_names: false,
        broken: t.base_paks.iter().chain(&t.mod_paks).any(|p| p.broken.is_some_and(|b| b < p.entries.len())),
    };
    unsafe {
        ref_fs_reset();
        files::reset_for_tests();
        ref_cvar_reset();
        ref_cmd_reset();
        qcommon::cvar::reset_for_tests();
        qcommon::cmd::reset_for_tests();
        qcommon::cmd::Cbuf_Init();
        ref_shim_set_fully_initialized(0);
        ref_Cmd_Init();
        ref_Cvar_Init();
        qcommon::cmd::Cmd_Init();
        qcommon::cvar::Cvar_Init();
        for (c, r) in [(true, &croot), (false, &rroot)] {
            let home = if t.home.is_some() { r.join("home") } else { r.join("base") };
            set(c, "fs_basepath", r.join("base").display().to_string().as_bytes());
            set(c, "fs_homepath", home.display().to_string().as_bytes());
            if t.cd.is_some() {
                set(c, "fs_cdpath", r.join("cd").display().to_string().as_bytes());
            }
            set(c, "fs_game", [&b""[..], b"mymod", b"nomod"][t.game as usize]);
            set(c, "fs_basegame", [&b""[..], b"mymod"][t.basegame as usize]);
            set(c, "fs_copyfiles", if t.copyfiles { b"1" } else { b"0" });
            set(c, "fs_debug", if t.debug { b"1" } else { b"0" });
            if t.restricted == 2 {
                set(c, "fs_restrict", b"1");
            }
        }
        take_output();
        cx.both("init", || ref_FS_InitFilesystem(), || FS_InitFilesystem())?;
        cx.same_handles()?;
        for (i, op) in ops.iter().enumerate() {
            cx.run(op).map_err(|e| TestCaseError::fail(format!("op {i} {op:?}: {e}")))?;
        }
        cx.close_all()?;
        cx.both("shutdown", || ref_FS_Shutdown(0), || FS_Shutdown(0))?;
    }
    prop_assert_eq!(snapshot(&croot), snapshot(&rroot), "files on disk");
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    #[test]
    fn file_system(t in tree(), ops in proptest::collection::vec(op(), 0..40)) {
        check(&t, &ops)?;
    }
}

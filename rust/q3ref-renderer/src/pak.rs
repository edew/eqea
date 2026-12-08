//! The baseq3 pak files (pak0.pk3 .. pak8.pk3), read only, as the test's
//! file system: the central directories are indexed once, entries are
//! inflated on demand. Lookups go as the engine's FS does: later paks first,
//! case-insensitive, `\` as `/`.
//!
//! Where the paks are: `$Q3H_PAKS` (a directory), else
//! build/reference/game/baseq3 in the repository, else the Steam install
//! (the snap's or ~/.steam's). Nothing here ever writes there.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void, CStr};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

struct Entry {
    pak: usize,
    name: String, // as in the zip
    method: u16,
    csize: u64,
    usize: u64,
    local: u64,
}

pub struct Paks {
    files: Vec<PathBuf>,
    /// every entry, paks in search order (pak8 first), zip order within a pak
    entries: Vec<Entry>,
    /// lower-cased name -> index into entries (the first in search order)
    by_name: HashMap<String, usize>,
}

/// The directory with pak0.pk3, if there is one.
pub fn pak_dir() -> Option<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(d) = std::env::var_os("Q3H_PAKS") {
        dirs.push(PathBuf::from(d));
    }
    dirs.push(root.join("build/reference/game/baseq3"));
    if let Some(h) = std::env::var_os("HOME") {
        let h = PathBuf::from(h);
        dirs.push(h.join("snap/steam/common/.local/share/Steam/steamapps/common/Quake 3 Arena/baseq3"));
        dirs.push(h.join(".steam/steam/steamapps/common/Quake 3 Arena/baseq3"));
        dirs.push(h.join(".local/share/Steam/steamapps/common/Quake 3 Arena/baseq3"));
    }
    dirs.into_iter().find(|d| d.join("pak0.pk3").is_file())
}

fn u16le(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
fn u32le(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn central_directory(path: &Path, pak: usize, out: &mut Vec<Entry>) -> std::io::Result<()> {
    let mut f = File::open(path)?;
    let len = f.metadata()?.len();
    let tail = len.min(65536 + 22);
    f.seek(SeekFrom::Start(len - tail))?;
    let mut t = vec![0u8; tail as usize];
    f.read_exact(&mut t)?;
    let eocd = (0..=t.len() - 22)
        .rev()
        .find(|&i| u32le(&t, i) == 0x0605_4b50)
        .ok_or_else(|| std::io::Error::other(format!("{}: no zip directory", path.display())))?;
    let count = u16le(&t, eocd + 10) as usize;
    let size = u32le(&t, eocd + 12) as u64;
    let start = u32le(&t, eocd + 16) as u64;
    f.seek(SeekFrom::Start(start))?;
    let mut cd = vec![0u8; size as usize];
    f.read_exact(&mut cd)?;
    let mut o = 0;
    for _ in 0..count {
        if u32le(&cd, o) != 0x0201_4b50 {
            return Err(std::io::Error::other(format!("{}: bad zip directory", path.display())));
        }
        let method = u16le(&cd, o + 10);
        let csize = u32le(&cd, o + 20) as u64;
        let usize = u32le(&cd, o + 24) as u64;
        let nlen = u16le(&cd, o + 28) as usize;
        let xlen = u16le(&cd, o + 30) as usize;
        let clen = u16le(&cd, o + 32) as usize;
        let local = u32le(&cd, o + 42) as u64;
        let name = String::from_utf8_lossy(&cd[o + 46..o + 46 + nlen]).into_owned();
        o += 46 + nlen + xlen + clen;
        if name.ends_with('/') {
            continue; // a directory
        }
        out.push(Entry { pak, name, method, csize, usize, local });
    }
    Ok(())
}

fn key(name: &str) -> String {
    name.replace('\\', "/").to_ascii_lowercase()
}

impl Paks {
    /// pak0.pk3 .. pak8.pk3 (those present) of a directory.
    pub fn open(dir: &Path) -> std::io::Result<Paks> {
        let mut files = Vec::new();
        for i in 0..9 {
            let p = dir.join(format!("pak{i}.pk3"));
            if p.is_file() {
                files.push(p);
            }
        }
        let mut entries = Vec::new();
        // the engine searches the last pak first
        for (i, p) in files.iter().enumerate().rev() {
            central_directory(p, i, &mut entries)?;
        }
        let mut by_name = HashMap::new();
        for (i, e) in entries.iter().enumerate() {
            by_name.entry(key(&e.name)).or_insert(i);
        }
        Ok(Paks { files, entries, by_name })
    }

    fn entry(&self, name: &str) -> Option<&Entry> {
        self.by_name.get(&key(name)).map(|&i| &self.entries[i])
    }

    /// The size of a file, if there is one.
    pub fn len(&self, name: &str) -> Option<usize> {
        if let Some(v) = overlay_get(name) {
            return Some(v.len());
        }
        self.entry(name).map(|e| e.usize as usize)
    }

    /// A file's contents.
    pub fn read(&self, name: &str) -> Option<Vec<u8>> {
        if let Some(v) = overlay_get(name) {
            return Some(v);
        }
        let e = self.entry(name)?;
        let mut f = File::open(&self.files[e.pak]).ok()?;
        let mut h = [0u8; 30];
        f.seek(SeekFrom::Start(e.local)).ok()?;
        f.read_exact(&mut h).ok()?;
        let data = e.local + 30 + u16le(&h, 26) as u64 + u16le(&h, 28) as u64;
        f.seek(SeekFrom::Start(data)).ok()?;
        let mut c = vec![0u8; e.csize as usize];
        f.read_exact(&mut c).ok()?;
        let out = match e.method {
            0 => c,
            8 => miniz_oxide::inflate::decompress_to_vec(&c).ok()?,
            m => panic!("{}: zip method {m}", e.name),
        };
        assert_eq!(out.len() as u64, e.usize, "{}: inflated size", e.name);
        Some(out)
    }

    /// FS_ListFiles over the paks, as files.c's FS_ListFilteredFiles does
    /// it for pak files: names up to two directories below `dir` (the
    /// engine's depth check) that start with `dir` (case-insensitive, a
    /// prefix compare) and end in `ext`, relative to `dir`, in search
    /// order, each name once.
    pub fn list(&self, dir: &str, ext: &str) -> Vec<String> {
        fn return_path(z: &[u8]) -> (usize, i32) {
            let (mut len, mut depth) = (0, 0);
            for (at, &c) in z.iter().enumerate() {
                if c == b'/' || c == b'\\' {
                    len = at;
                    depth += 1;
                }
            }
            (len, depth)
        }
        let path = dir.as_bytes();
        let mut path_len = path.len();
        if path_len > 0 && (path[path_len - 1] == b'\\' || path[path_len - 1] == b'/') {
            path_len -= 1;
        }
        let (_, path_depth) = return_path(path);
        let ext = ext.as_bytes();
        let mut out: Vec<String> = Vec::new();
        let over: Vec<String> = OVERLAY.lock().unwrap().iter().map(|(n, _)| n.clone()).collect();
        for name in over.iter().map(|n| n.as_str()).chain(self.entries.iter().map(|e| e.name.as_str())) {
            let e_name = name;
            let name = e_name.as_bytes();
            let (zlen, depth) = return_path(name);
            if depth - path_depth > 2
                || path_len > zlen
                || !name[..path_len].eq_ignore_ascii_case(&path[..path_len])
            {
                continue;
            }
            if name.len() < ext.len() || !name[name.len() - ext.len()..].eq_ignore_ascii_case(ext) {
                continue;
            }
            let rel = &e_name[if path_len > 0 { path_len + 1 } else { 0 }..];
            if out.len() == 4096 - 1 {
                continue; // MAX_FOUND_FILES
            }
            if !out.iter().any(|o| o.eq_ignore_ascii_case(rel)) {
                out.push(rel.to_string());
            }
        }
        out
    }

    /// Every file name (lower case) matching a filter.
    pub fn names(&self, filter: impl Fn(&str) -> bool) -> Vec<String> {
        let mut v: Vec<String> = self.by_name.keys().filter(|k| filter(k)).cloned().collect();
        v.sort();
        v
    }
}

/// Files the tests add in front of the paks (as a directory in the search
/// path would be): synthetic images, models, fonts, shader scripts.
static OVERLAY: std::sync::Mutex<Vec<(String, Vec<u8>)>> = std::sync::Mutex::new(Vec::new());

fn overlay_get(name: &str) -> Option<Vec<u8>> {
    let k = key(name);
    OVERLAY.lock().unwrap().iter().find(|(n, _)| key(n) == k).map(|(_, v)| v.clone())
}

/// Adds (or replaces) a file in front of the paks.
pub fn overlay_add(name: &str, data: Vec<u8>) {
    let mut o = OVERLAY.lock().unwrap();
    let k = key(name);
    o.retain(|(n, _)| key(n) != k);
    o.push((name.to_string(), data));
}

/// Removes every added file.
pub fn overlay_clear() {
    OVERLAY.lock().unwrap().clear();
}

static PAKS: OnceLock<Option<Paks>> = OnceLock::new();

/// The paks, opened once; None (and a note on stderr) if there are none.
pub fn paks() -> Option<&'static Paks> {
    PAKS.get_or_init(|| match pak_dir() {
        Some(d) => Some(Paks::open(&d).expect("reading the pak files")),
        None => {
            eprintln!("pak0.pk3 not found (set Q3H_PAKS); skipping");
            None
        }
    })
    .as_ref()
}

/// Zero bytes allocated after each file read (see fs_read).
pub const FILE_PAD: usize = 128 * 128 * 3;

unsafe extern "C" fn fs_read(name: *const c_char, data: *mut *mut c_void) -> c_int {
    let Some(p) = paks() else { return -1 };
    let name = CStr::from_ptr(name).to_string_lossy();
    if data.is_null() {
        return p.len(&name).map_or(-1, |n| n as c_int);
    }
    match p.read(&name) {
        Some(v) => {
            // zeroed padding after the file: where the C reads past the end
            // of a file (tr_bsp's one-lightmap hack reads a whole 128x128
            // lightmap past it), it reads zeros, as the port does
            let b = q3shared::libc::calloc(v.len() + 1 + FILE_PAD, 1) as *mut u8;
            std::ptr::copy_nonoverlapping(v.as_ptr(), b, v.len());
            *data = b as *mut c_void;
            v.len() as c_int
        }
        None => -1,
    }
}

unsafe extern "C" fn fs_list(dir: *const c_char, ext: *const c_char, count: *mut c_int) -> *mut c_char {
    *count = 0;
    let Some(p) = paks() else { return std::ptr::null_mut() };
    let l = p.list(&CStr::from_ptr(dir).to_string_lossy(), &CStr::from_ptr(ext).to_string_lossy());
    if l.is_empty() {
        return std::ptr::null_mut();
    }
    let total: usize = l.iter().map(|s| s.len() + 1).sum();
    let b = q3shared::libc::malloc(total) as *mut u8;
    let mut o = 0;
    for s in &l {
        std::ptr::copy_nonoverlapping(s.as_ptr(), b.add(o), s.len());
        *b.add(o + s.len()) = 0;
        o += s.len() + 1;
    }
    *count = l.len() as c_int;
    b as *mut c_char
}

/// Serves the support code's FS_* from the paks. False if there are none.
pub fn install() -> bool {
    if paks().is_none() {
        return false;
    }
    unsafe { crate::test_set_fs(Some(fs_read), Some(fs_list)) };
    true
}

/// The entity string of a map's .bsp (lump 0), from the paks.
pub fn entity_string(map: &str) -> Option<String> {
    let b = paks()?.read(map)?;
    if b.len() < 8 + 17 * 8 || &b[0..4] != b"IBSP" {
        return None;
    }
    let ofs = u32le(&b, 8) as usize;
    let len = u32le(&b, 12) as usize;
    let s = b.get(ofs..ofs + len)?;
    Some(String::from_utf8_lossy(s).trim_end_matches('\0').to_string())
}

/// The entities of a map as key/value lists (a plain parse of the entity
/// string: quoted keys and values in braces).
pub fn entities(map: &str) -> Vec<Vec<(String, String)>> {
    let Some(s) = entity_string(map) else { return Vec::new() };
    let mut out = Vec::new();
    let mut cur: Option<Vec<(String, String)>> = None;
    let mut toks = Vec::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' => cur = Some(Vec::new()),
            '}' => {
                if let Some(e) = cur.take() {
                    out.push(e);
                }
                toks.clear();
            }
            '"' => {
                let mut t = String::new();
                for c in chars.by_ref() {
                    if c == '"' {
                        break;
                    }
                    t.push(c);
                }
                toks.push(t);
                if toks.len() == 2 {
                    if let Some(e) = cur.as_mut() {
                        let v = toks.pop().unwrap();
                        let k = toks.pop().unwrap();
                        e.push((k, v));
                    }
                    toks.clear();
                }
            }
            _ => {}
        }
    }
    out
}

/// The origins and yaw angles of a map's entities of one class (e.g.
/// info_player_deathmatch).
pub fn entity_origins(map: &str, class: &str) -> Vec<([f32; 3], f32)> {
    let mut v = Vec::new();
    for e in entities(map) {
        let get = |k: &str| e.iter().find(|(a, _)| a == k).map(|(_, b)| b.clone());
        if get("classname").as_deref() != Some(class) {
            continue;
        }
        let Some(o) = get("origin") else { continue };
        let f: Vec<f32> = o.split_whitespace().filter_map(|x| x.parse().ok()).collect();
        if f.len() != 3 {
            continue;
        }
        let yaw = get("angle").and_then(|a| a.parse().ok()).unwrap_or(0.0);
        v.push(([f[0], f[1], f[2]], yaw));
    }
    v
}

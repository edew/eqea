//! unix_shared.c: time, the FPU snap, directory listing, the install, CD
//! and home paths, the user name and the processor count.
//!
//! Not built (as in the x64 build): Sys_XTimeToSysTime (X11 only; under
//! USE_SDL, SDL timestamps its own events) and fastftol (Apple only).
//!
//! Kept as the C has it: `st.st_mode & S_IFDIR` is also true for block
//! devices and sockets, which Sys_ListFiles and Sys_ListFilteredFiles
//! therefore take for directories.

use std::ffi::{c_int, c_ulong, CStr, CString, OsStr};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::sync::atomic::{AtomicI32, AtomicU64, Ordering::Relaxed};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use q3shared::global::Global;

use crate::engine::*;
use crate::sys::*;
use q3types::vec3_t;

//=============================================================================

/// unix_shared.c's homePath (used to determine where to store
/// user-specific files), once found.
struct Paths {
    home_path: Option<CString>,
}

q3shared::global!(static PATHS: Paths = Paths { home_path: None };);

/* base time in seconds, that's our origin
timeval:tv_sec is an int:
assuming this wraps every 0x7fffffff - ~68 years since the Epoch (1970) - we're safe till 2038
using unsigned long data type to work right with Sys_XTimeToSysTime */
/// (an atomic: the sound callback's thread reads the clock too)
pub static sys_timeBase: AtomicU64 = AtomicU64::new(0);
/* current time in ms, using sys_timeBase as origin
NOTE: sys_timeBase*1000 + curtime -> ms since the Epoch
  0x7fffffff ms - ~24 days
although timeval:tv_usec is an int, I'm not sure wether it is actually used as an unsigned int
  (which would affect the wrap period) */
pub static curtime: AtomicI32 = AtomicI32::new(0);

pub fn Sys_Milliseconds() -> c_int {
    let tp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let (tv_sec, tv_usec) = (tp.as_secs(), tp.subsec_micros() as c_ulong);

    let base = sys_timeBase.load(Relaxed) as c_ulong;
    if base == 0 {
        sys_timeBase.store(tv_sec, Relaxed);
        return (tv_usec / 1000) as c_int;
    }

    // (tv_sec - sys_timeBase) is unsigned long arithmetic, then * 1000 and
    // + tv_usec/1000 (long, converted to unsigned long), stored to an int
    let t = (tv_sec as c_ulong).wrapping_sub(base).wrapping_mul(1000).wrapping_add(tv_usec / 1000) as c_int;
    curtime.store(t, Relaxed);
    t
}

/// Round each component to the nearest integer, ties to even (lrintf in the
/// default rounding mode). This replaces snapvector.nasm, which did the same
/// with fistp under x87 control word 0x037F.
/// It must never truncate: the server and the client's movement prediction both
/// snap with it, and they have to agree with each other and with 1.32.
pub fn Sys_SnapVector(v: &mut vec3_t) {
    for x in v.iter_mut() {
        *x = x.round_ties_even();
    }
}

/// A C string's bytes, as a path
fn c_path(s: &CStr) -> &Path {
    Path::new(OsStr::from_bytes(s.to_bytes()))
}

pub fn Sys_Mkdir(path: &CStr) {
    let _ = std::fs::create_dir(c_path(path));
}

//============================================

pub const MAX_FOUND_FILES: c_int = 0x1000;

/// `S_IFDIR`
const S_IFDIR: u32 = 0o040000;

/// The entries of `dir` sorted by name (readdir's order is the filesystem's,
/// and differs between machines and runs of a journal's replay), each with whether stat(2) has
/// `S_IFDIR` in its mode; an entry stat fails on is left out, as are "."
/// and ".." (which the C listed, and its callers skipped).
fn dir_entries(dir: &Path) -> Vec<(Vec<u8>, bool)> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut v: Vec<_> = rd
        .filter_map(|e| {
            let e = e.ok()?;
            let st = std::fs::metadata(e.path()).ok()?;
            Some((e.file_name().into_vec(), st.mode() & S_IFDIR != 0))
        })
        .collect();
    v.sort();
    v
}

/// bk001129 - new in 1.26
fn Sys_ListFilteredFiles(basedir: &[u8], subdirs: &[u8], filter: &CStr, list: &mut Vec<CString>) {
    if list.len() >= MAX_FOUND_FILES as usize - 1 {
        return;
    }

    let search = if subdirs.is_empty() { basedir.to_vec() } else { [basedir, b"/", subdirs].concat() };

    for (name, is_dir) in dir_entries(Path::new(OsStr::from_bytes(&search))) {
        if is_dir {
            let newsubdirs = if subdirs.is_empty() { name.clone() } else { [subdirs, b"/", &name].concat() };
            Sys_ListFilteredFiles(basedir, &newsubdirs, filter, list);
        }
        if list.len() >= MAX_FOUND_FILES as usize - 1 {
            break;
        }
        // "/name" at the top, as the C's "%s/%s"
        let filename = CString::new([subdirs, b"/", &name].concat()).unwrap_or_default();
        if !Com_FilterPath(filter, &filename, false) {
            continue;
        }
        list.push(filename);
    }
}

/// bk001129 - in 1.17 this used to be
/// char **Sys_ListFiles( const char *directory, const char *extension, int *numfiles, qboolean wantsubs )
pub fn Sys_ListFiles(
    directory: &CStr,
    extension: Option<&CStr>,
    filter: Option<&CStr>,
    wantsubs: bool,
) -> Vec<CString> {
    let directory = directory.to_bytes();
    let mut list = Vec::new();

    if let Some(filter) = filter {
        Sys_ListFilteredFiles(directory, b"", filter, &mut list);
    } else {
        let mut extension = extension.map_or(&b""[..], |e| e.to_bytes());
        let mut dironly = wantsubs;
        if extension == b"/" {
            extension = b"";
            dironly = true;
        }

        for (name, is_dir) in dir_entries(Path::new(OsStr::from_bytes(directory))) {
            if is_dir != dironly {
                continue;
            }
            if !extension.is_empty()
                && (name.len() < extension.len()
                    || !name[name.len() - extension.len()..].eq_ignore_ascii_case(extension))
            {
                continue; // didn't match
            }
            if list.len() == MAX_FOUND_FILES as usize - 1 {
                break;
            }
            list.push(CString::new(name).unwrap_or_default());
        }
    }
    list
}

/// The current directory, cut to fit a MAX_OSPATH buffer
pub fn Sys_Cwd() -> CString {
    let mut cwd = std::env::current_dir().map(|d| d.into_os_string().into_vec()).unwrap_or_default();
    cwd.truncate(MAX_OSPATH as usize - 1);
    CString::new(cwd).unwrap_or_default()
}

pub fn Sys_DefaultInstallPath() -> CString {
    // id's Sys_SetDefaultInstallPath, which nothing calls, could set another
    Sys_Cwd()
}

pub fn Sys_DefaultHomePath() -> CString {
    if let Some(h) = &PATHS.enter().home_path {
        return h.clone();
    }

    if let Some(h) = std::env::var_os("HOME") {
        let mut path = [h.as_bytes(), b"/.q3a"].concat();
        path.truncate(MAX_OSPATH as usize - 1);
        let home = CString::new(path).unwrap_or_default();
        if let Err(e) = std::fs::create_dir(c_path(&home)) {
            if e.kind() != std::io::ErrorKind::AlreadyExists {
                let msg = format!(
                    "Unable to create directory \"{}\", error is {}\n",
                    home.to_string_lossy(),
                    e
                );
                crate::unix_main::Sys_Error(&CString::new(msg).unwrap_or_default());
            }
        }
        if !home.as_bytes().is_empty() {
            PATHS.enter().home_path = Some(home.clone());
        }
        return home;
    }
    CString::default() // assume current dir
}

//============================================

/// $USER (the C asked getpwuid), or "player"
pub fn Sys_GetCurrentUser() -> &'static CStr {
    static USER: OnceLock<CString> = OnceLock::new();
    USER.get_or_init(|| {
        std::env::var_os("USER")
            .and_then(|u| CString::new(u.into_vec()).ok())
            .filter(|u| !u.is_empty())
            .unwrap_or_else(|| c"player".into())
    })
}

/// time(NULL) and the local time (zero if there is none)
pub fn Sys_RealTime() -> (c_int, q3types::qtime_t) {
    let t = q3core::libc::c_time();
    let mut q = q3types::qtime_t::default();
    if let Some(tm) = q3core::libc::c_localtime(t) {
        q.tm_sec = tm[0];
        q.tm_min = tm[1];
        q.tm_hour = tm[2];
        q.tm_mday = tm[3];
        q.tm_mon = tm[4];
        q.tm_year = tm[5];
        q.tm_wday = tm[6];
        q.tm_yday = tm[7];
        q.tm_isdst = tm[8];
    }
    (t as c_int, q)
}

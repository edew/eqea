//! unix_shared.c: time, the FPU snap, directory listing, the install, CD
//! and home paths, the user name and the processor count.
//!
//! Not built (as in the x64 build): Sys_XTimeToSysTime (X11 only; under
//! USE_SDL, SDL timestamps its own events) and fastftol (Apple only).
//!
//! Kept as the C has it: `st.st_mode & S_IFDIR` is also true for block
//! devices and sockets, which Sys_ListFiles and Sys_ListFilteredFiles
//! therefore take for directories.

use std::ffi::{c_char, c_int, c_ulong, c_void, CStr, CString, OsStr};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::sync::atomic::{AtomicI32, AtomicU64, Ordering::Relaxed};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use q3shared::global::Global;
use std::ptr::null_mut;

use crate::engine::*;
use crate::sys::*;

//=============================================================================

/// unix_shared.c's path buffers: homePath (used to determine where to
/// store user-specific files) and Sys_Cwd's result.
struct Paths {
    home_path: [c_char; MAX_OSPATH as usize],
    cwd: [c_char; MAX_OSPATH as usize],
}

static PATHS: Global<Paths> = Global::new(Paths { home_path: [0; MAX_OSPATH as usize], cwd: [0; MAX_OSPATH as usize] });

#[inline(always)]
fn paths() -> &'static mut Paths {
    // SAFETY: the engine's thread only, short borrows
    unsafe { PATHS.get() }
}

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

pub extern "C-unwind" fn Sys_Milliseconds() -> c_int {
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
pub unsafe extern "C-unwind" fn Sys_SnapVector(v: *mut f32) {
    for i in 0..3 {
        *v.add(i) = (*v.add(i)).round_ties_even();
    }
}

/// A C string's bytes, as a path
unsafe fn c_path<'a>(s: *const c_char) -> &'a Path {
    Path::new(OsStr::from_bytes(CStr::from_ptr(s).to_bytes()))
}

pub unsafe extern "C-unwind" fn Sys_Mkdir(path: *const c_char) {
    let _ = std::fs::create_dir(c_path(path));
}

//============================================

pub const MAX_FOUND_FILES: c_int = 0x1000;

/// `S_IFDIR`
const S_IFDIR: u32 = 0o040000;

/// The entries of `dir` in readdir's order, each with whether stat(2) has
/// `S_IFDIR` in its mode; an entry stat fails on is left out, as are "."
/// and ".." (which the C listed, and its callers skipped).
fn dir_entries(dir: &Path) -> Vec<(Vec<u8>, bool)> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    rd.filter_map(|e| {
        let e = e.ok()?;
        let st = std::fs::metadata(e.path()).ok()?;
        Some((e.file_name().into_vec(), st.mode() & S_IFDIR != 0))
    })
    .collect()
}

/// CopyString of `s` (a file name: no NUL in it)
unsafe fn copy_string(s: &[u8]) -> *mut c_char {
    CopyString(CString::new(s).unwrap_or_default().as_ptr())
}

/// bk001129 - new in 1.26
unsafe fn Sys_ListFilteredFiles(basedir: &[u8], subdirs: &[u8], filter: *mut c_char, list: &mut Vec<*mut c_char>) {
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
        let mut filename = CString::new([subdirs, b"/", &name].concat()).unwrap_or_default().into_bytes_with_nul();
        if Com_FilterPath(filter, filename.as_mut_ptr() as *mut c_char, 0) == 0 {
            continue;
        }
        list.push(CopyString(filename.as_ptr() as *const c_char));
    }
}

/// bk001129 - in 1.17 this used to be
/// char **Sys_ListFiles( const char *directory, const char *extension, int *numfiles, qboolean wantsubs )
pub unsafe extern "C-unwind" fn Sys_ListFiles(
    directory: *const c_char,
    extension: *const c_char,
    filter: *mut c_char,
    numfiles: *mut c_int,
    wantsubs: c_int,
) -> *mut *mut c_char {
    let directory = CStr::from_ptr(directory).to_bytes();
    let mut list = Vec::new();

    if !filter.is_null() {
        Sys_ListFilteredFiles(directory, b"", filter, &mut list);
    } else {
        let mut extension = if extension.is_null() { &b""[..] } else { CStr::from_ptr(extension).to_bytes() };
        let mut dironly = wantsubs != 0;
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
            list.push(copy_string(&name));
        }
    }

    // return a copy of the list
    *numfiles = list.len() as c_int;
    if list.is_empty() {
        return null_mut();
    }

    let listCopy = Z_Malloc(((list.len() + 1) * std::mem::size_of::<*mut c_char>()) as c_int) as *mut *mut c_char;
    for (i, &f) in list.iter().enumerate() {
        *listCopy.add(i) = f;
    }
    *listCopy.add(list.len()) = null_mut();

    listCopy
}

pub unsafe extern "C-unwind" fn Sys_FreeFileList(list: *mut *mut c_char) {
    if list.is_null() {
        return;
    }

    let mut i = 0;
    while !(*list.offset(i)).is_null() {
        Z_Free(*list.offset(i) as *mut c_void);
        i += 1;
    }

    Z_Free(list as *mut c_void);
}

/// `bytes`, cut to fit, NUL-terminated in `buf`
fn copy_to(buf: &mut [c_char], bytes: &[u8]) {
    let n = bytes.len().min(buf.len() - 1);
    for (d, &b) in buf.iter_mut().zip(&bytes[..n]) {
        *d = b as c_char;
    }
    buf[n] = 0;
}

pub extern "C-unwind" fn Sys_Cwd() -> *mut c_char {
    let cwd = std::env::current_dir().map(|d| d.into_os_string().into_vec()).unwrap_or_default();
    copy_to(&mut paths().cwd, &cwd);
    paths().cwd.as_mut_ptr()
}

pub unsafe extern "C-unwind" fn Sys_DefaultInstallPath() -> *mut c_char {
    // id's Sys_SetDefaultInstallPath, which nothing calls, could set another
    Sys_Cwd()
}

pub unsafe extern "C-unwind" fn Sys_DefaultHomePath() -> *mut c_char {
    let home = paths().home_path.as_mut_ptr();

    if *home != 0 {
        return home;
    }

    if let Some(h) = std::env::var_os("HOME") {
        copy_to(&mut paths().home_path, &[h.as_bytes(), b"/.q3a"].concat());
        if let Err(e) = std::fs::create_dir(c_path(home)) {
            if e.kind() != std::io::ErrorKind::AlreadyExists {
                let e = CString::new(e.to_string()).unwrap_or_default();
                crate::unix_main::sys_error_fmt(q3shared::cfmt!(
                    c"Unable to create directory \"%s\", error is %s\n".as_ptr(),
                    home,
                    e.as_ptr(),
                ));
            }
        }
        return home;
    }
    c"".as_ptr() as *mut c_char // assume current dir
}

//============================================

/// $USER (the C asked getpwuid), or "player"
pub extern "C-unwind" fn Sys_GetCurrentUser() -> *mut c_char {
    static USER: OnceLock<CString> = OnceLock::new();
    USER.get_or_init(|| {
        std::env::var_os("USER")
            .and_then(|u| CString::new(u.into_vec()).ok())
            .filter(|u| !u.is_empty())
            .unwrap_or_else(|| c"player".into())
    })
    .as_ptr() as *mut c_char
}

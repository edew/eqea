//! unix_shared.c: time, the FPU snap, directory listing, the install, CD
//! and home paths, the user name and the processor count.
//!
//! Not built (as in the x64 build): Sys_XTimeToSysTime (X11 only; under
//! USE_SDL, SDL timestamps its own events) and fastftol (Apple only).
//!
//! Kept as the C has it: `st.st_mode & S_IFDIR` is also true for block
//! devices and sockets, which Sys_ListFiles and Sys_ListFilteredFiles
//! therefore take for directories.

use std::ffi::{c_char, c_int, c_long, c_uint, c_ulong, c_void};
use std::ptr::{addr_of_mut, null_mut};

use crate::engine::*;
use crate::sys::*;

extern "C" {
    // unix_main.rs's variadic entry point, for calling from Rust
    #[link_name = "Sys_Error"]
    fn sys_error(error: *const c_char, ...) -> !;
}

//=============================================================================

// Used to determine CD Path
pub static mut cdPath: [c_char; MAX_OSPATH] = [0; MAX_OSPATH];

// Used to determine local installation path
pub static mut installPath: [c_char; MAX_OSPATH] = [0; MAX_OSPATH];

// Used to determine where to store user-specific files
pub static mut homePath: [c_char; MAX_OSPATH] = [0; MAX_OSPATH];

/* base time in seconds, that's our origin
   timeval:tv_sec is an int:
   assuming this wraps every 0x7fffffff - ~68 years since the Epoch (1970) - we're safe till 2038
   using unsigned long data type to work right with Sys_XTimeToSysTime */
#[no_mangle]
pub static mut sys_timeBase: c_ulong = 0;
/* current time in ms, using sys_timeBase as origin
   NOTE: sys_timeBase*1000 + curtime -> ms since the Epoch
     0x7fffffff ms - ~24 days
   although timeval:tv_usec is an int, I'm not sure wether it is actually used as an unsigned int
     (which would affect the wrap period) */
#[no_mangle]
pub static mut curtime: c_int = 0;

#[no_mangle]
pub unsafe extern "C" fn Sys_Milliseconds() -> c_int {
    let mut tp: libc::timeval = std::mem::zeroed();

    libc::gettimeofday(&mut tp, null_mut());

    if sys_timeBase == 0 {
        sys_timeBase = tp.tv_sec as c_ulong;
        return (tp.tv_usec / 1000) as c_int;
    }

    // (tv_sec - sys_timeBase) is unsigned long arithmetic, then * 1000 and
    // + tv_usec/1000 (long, converted to unsigned long), stored to an int
    curtime = ((tp.tv_sec as c_ulong).wrapping_sub(sys_timeBase))
        .wrapping_mul(1000)
        .wrapping_add((tp.tv_usec / 1000) as c_ulong) as c_int;

    curtime
}

/// Round each component to the nearest integer, ties to even. This replaces
/// snapvector.nasm, which did the same with fistp under x87 control word 0x037F.
/// It must never truncate: the server and the client's movement prediction both
/// snap with it, and they have to agree with each other and with 1.32.
#[no_mangle]
pub unsafe extern "C" fn Sys_SnapVector(v: *mut f32) {
    *v = lrintf(*v) as f32;
    *v.add(1) = lrintf(*v.add(1)) as f32;
    *v.add(2) = lrintf(*v.add(2)) as f32;
}

#[no_mangle]
pub unsafe extern "C" fn Sys_Mkdir(path: *const c_char) {
    libc::mkdir(path, 0o777);
}

#[no_mangle]
pub unsafe extern "C" fn strlwr(mut s: *mut c_char) -> *mut c_char {
    if s.is_null() {
        // bk001204 - paranoia
        if cfg!(debug_assertions) {
            eprintln!("Assertion `0' failed.");
            libc::abort();
        }
        return s;
    }
    while *s != 0 {
        *s = libc::tolower(*s as c_int) as c_char;
        s = s.add(1);
    }
    s // bk001204 - duh
}

//============================================

pub const MAX_FOUND_FILES: c_int = 0x1000;

const S_IFDIR: libc::mode_t = libc::S_IFDIR;

/// bk001129 - new in 1.26
#[no_mangle]
pub unsafe extern "C" fn Sys_ListFilteredFiles(
    basedir: *const c_char,
    subdirs: *mut c_char,
    filter: *mut c_char,
    list: *mut *mut c_char,
    numfiles: *mut c_int,
) {
    let mut search = [0 as c_char; MAX_OSPATH];
    let mut newsubdirs = [0 as c_char; MAX_OSPATH];
    let mut filename = [0 as c_char; MAX_OSPATH];
    let mut st: libc::stat = std::mem::zeroed();

    if *numfiles >= MAX_FOUND_FILES - 1 {
        return;
    }

    if libc::strlen(subdirs) != 0 {
        Com_sprintf(search.as_mut_ptr(), MAX_OSPATH as c_int, c"%s/%s".as_ptr(), basedir, subdirs);
    } else {
        Com_sprintf(search.as_mut_ptr(), MAX_OSPATH as c_int, c"%s".as_ptr(), basedir);
    }

    let fdir = libc::opendir(search.as_ptr());
    if fdir.is_null() {
        return;
    }

    loop {
        let d = libc::readdir(fdir);
        if d.is_null() {
            break;
        }
        let d_name = (*d).d_name.as_ptr();
        Com_sprintf(filename.as_mut_ptr(), MAX_OSPATH as c_int, c"%s/%s".as_ptr(), search.as_ptr(), d_name);
        if libc::stat(filename.as_ptr(), &mut st) == -1 {
            continue;
        }

        if st.st_mode & S_IFDIR != 0 && Q_stricmp(d_name, c".".as_ptr()) != 0 && Q_stricmp(d_name, c"..".as_ptr()) != 0
        {
            if libc::strlen(subdirs) != 0 {
                Com_sprintf(newsubdirs.as_mut_ptr(), MAX_OSPATH as c_int, c"%s/%s".as_ptr(), subdirs, d_name);
            } else {
                Com_sprintf(newsubdirs.as_mut_ptr(), MAX_OSPATH as c_int, c"%s".as_ptr(), d_name);
            }
            Sys_ListFilteredFiles(basedir, newsubdirs.as_mut_ptr(), filter, list, numfiles);
        }
        if *numfiles >= MAX_FOUND_FILES - 1 {
            break;
        }
        Com_sprintf(filename.as_mut_ptr(), MAX_OSPATH as c_int, c"%s/%s".as_ptr(), subdirs, d_name);
        if Com_FilterPath(filter, filename.as_mut_ptr(), 0) == 0 {
            continue;
        }
        *list.offset(*numfiles as isize) = CopyString(filename.as_ptr());
        *numfiles += 1;
    }

    libc::closedir(fdir);
}

/// bk001129 - in 1.17 this used to be
/// char **Sys_ListFiles( const char *directory, const char *extension, int *numfiles, qboolean wantsubs )
#[no_mangle]
pub unsafe extern "C" fn Sys_ListFiles(
    directory: *const c_char,
    mut extension: *const c_char,
    filter: *mut c_char,
    numfiles: *mut c_int,
    wantsubs: c_int,
) -> *mut *mut c_char {
    let mut dironly = wantsubs;
    let mut search = [0 as c_char; MAX_OSPATH];
    let mut nfiles: c_int;
    let listCopy: *mut *mut c_char;
    let mut list: [*mut c_char; MAX_FOUND_FILES as usize] = [null_mut(); MAX_FOUND_FILES as usize];
    let mut i: c_int;
    let mut st: libc::stat = std::mem::zeroed();

    if !filter.is_null() {
        nfiles = 0;
        Sys_ListFilteredFiles(directory, c"".as_ptr() as *mut c_char, filter, list.as_mut_ptr(), &mut nfiles);

        list[nfiles as usize] = null_mut();
        *numfiles = nfiles;

        if nfiles == 0 {
            return null_mut();
        }

        listCopy = Z_Malloc((nfiles + 1) * std::mem::size_of::<*mut c_char>() as c_int) as *mut *mut c_char;
        i = 0;
        while i < nfiles {
            *listCopy.offset(i as isize) = list[i as usize];
            i += 1;
        }
        *listCopy.offset(i as isize) = null_mut();

        return listCopy;
    }

    if extension.is_null() {
        extension = c"".as_ptr();
    }

    if *extension == b'/' as c_char && *extension.add(1) == 0 {
        extension = c"".as_ptr();
        dironly = 1;
    }

    let _extLen = libc::strlen(extension) as c_int;

    // search
    nfiles = 0;

    let fdir = libc::opendir(directory);
    if fdir.is_null() {
        *numfiles = 0;
        return null_mut();
    }

    loop {
        let d = libc::readdir(fdir);
        if d.is_null() {
            break;
        }
        let d_name = (*d).d_name.as_ptr();
        Com_sprintf(search.as_mut_ptr(), MAX_OSPATH as c_int, c"%s/%s".as_ptr(), directory, d_name);
        if libc::stat(search.as_ptr(), &mut st) == -1 {
            continue;
        }
        if (dironly != 0 && st.st_mode & S_IFDIR == 0) || (dironly == 0 && st.st_mode & S_IFDIR != 0) {
            continue;
        }

        if *extension != 0
            && (libc::strlen(d_name) < libc::strlen(extension)
                || Q_stricmp(d_name.add(libc::strlen(d_name) - libc::strlen(extension)), extension) != 0)
        {
            continue; // didn't match
        }

        if nfiles == MAX_FOUND_FILES - 1 {
            break;
        }
        list[nfiles as usize] = CopyString(d_name);
        nfiles += 1;
    }

    list[nfiles as usize] = null_mut();

    libc::closedir(fdir);

    // return a copy of the list
    *numfiles = nfiles;

    if nfiles == 0 {
        return null_mut();
    }

    listCopy = Z_Malloc((nfiles + 1) * std::mem::size_of::<*mut c_char>() as c_int) as *mut *mut c_char;
    i = 0;
    while i < nfiles {
        *listCopy.offset(i as isize) = list[i as usize];
        i += 1;
    }
    *listCopy.offset(i as isize) = null_mut();

    listCopy
}

#[no_mangle]
pub unsafe extern "C" fn Sys_FreeFileList(list: *mut *mut c_char) {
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

static mut cwd: [c_char; MAX_OSPATH] = [0; MAX_OSPATH];

#[no_mangle]
pub unsafe extern "C" fn Sys_Cwd() -> *mut c_char {
    let cwd_ = addr_of_mut!(cwd) as *mut c_char;

    libc::getcwd(cwd_, MAX_OSPATH - 1);
    *cwd_.add(MAX_OSPATH - 1) = 0;

    cwd_
}

#[no_mangle]
pub unsafe extern "C" fn Sys_SetDefaultCDPath(path: *const c_char) {
    Q_strncpyz(addr_of_mut!(cdPath) as *mut c_char, path, MAX_OSPATH as c_int);
}

#[no_mangle]
pub unsafe extern "C" fn Sys_DefaultCDPath() -> *mut c_char {
    addr_of_mut!(cdPath) as *mut c_char
}

#[no_mangle]
pub unsafe extern "C" fn Sys_SetDefaultInstallPath(path: *const c_char) {
    Q_strncpyz(addr_of_mut!(installPath) as *mut c_char, path, MAX_OSPATH as c_int);
}

#[no_mangle]
pub unsafe extern "C" fn Sys_DefaultInstallPath() -> *mut c_char {
    if installPath[0] != 0 {
        addr_of_mut!(installPath) as *mut c_char
    } else {
        Sys_Cwd()
    }
}

#[no_mangle]
pub unsafe extern "C" fn Sys_SetDefaultHomePath(path: *const c_char) {
    Q_strncpyz(addr_of_mut!(homePath) as *mut c_char, path, MAX_OSPATH as c_int);
}

#[no_mangle]
pub unsafe extern "C" fn Sys_DefaultHomePath() -> *mut c_char {
    let home = addr_of_mut!(homePath) as *mut c_char;

    if *home != 0 {
        return home;
    }

    let p = libc::getenv(c"HOME".as_ptr());
    if !p.is_null() {
        Q_strncpyz(home, p, MAX_OSPATH as c_int);
        Q_strcat(home, MAX_OSPATH as c_int, c"/.q3a".as_ptr());
        if libc::mkdir(home, 0o777) != 0 && errno() != libc::EEXIST {
            sys_error(
                c"Unable to create directory \"%s\", error is %s(%d)\n".as_ptr(),
                home,
                libc::strerror(errno()),
                errno(),
            );
        }
        return home;
    }
    c"".as_ptr() as *mut c_char // assume current dir
}

//============================================

#[no_mangle]
pub extern "C" fn Sys_GetProcessorId() -> c_int {
    CPUID_GENERIC as c_int
}

#[no_mangle]
pub extern "C" fn Sys_ShowConsole(_visLevel: c_int, _quitOnClose: c_int) {}

#[no_mangle]
pub unsafe extern "C" fn Sys_GetCurrentUser() -> *mut c_char {
    let p = libc::getpwuid(libc::getuid());
    if p.is_null() {
        return c"player".as_ptr() as *mut c_char;
    }
    (*p).pw_name
}

/// TTimo
/// sysconf() in libc, POSIX.1 compliant
#[no_mangle]
pub unsafe extern "C" fn Sys_ProcessorCount() -> c_uint {
    libc::sysconf(libc::_SC_NPROCESSORS_ONLN) as c_long as c_uint
}

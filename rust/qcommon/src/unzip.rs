//! unzip.c: reading pk3 (zip) files, minizip 0.15 as id modified it. The
//! zip structures (unz_s, unz_file_info) keep the C layout, from bindgen,
//! because files.c copies and reads them; the zipfile is a C `FILE *` that
//! files.c also reads; the handles and the 64 KB read buffer come from the
//! zone as before. The zlib 1.1.3 inflate the C embeds is ported in
//! inflate.rs.
//!
//! The C's quirks are kept. Every 16- and 32-bit field is read as a signed
//! short or int and widened to unsigned long, so values with the top bit
//! set sign-extend (a CRC of 0x8xxxxxxx reads as 0xffffffff8xxxxxxx). The
//! CRC of the data is never checked (id commented it out).
//!
//! Differences, none reachable with a well-formed pk3:
//! - Where the C reads a field past the end of the file it is left with an
//!   uninitialized value; here the bytes not read are 0. Fields the C
//!   leaves uninitialized in unzOpen are 0 here too.
//! - A stored file whose central directory claims more data than its
//!   compressed size holds makes the C loop forever in unzReadCurrentFile;
//!   here the read ends with what there was.
//! - unzGetLocalExtrafield (unused) reads at most the buffer's length.

#![allow(clippy::missing_safety_doc)] // the C callers' pointers, as in unzip.c

use std::ffi::{c_char, c_int, c_long, c_ulong, c_void};
use std::mem::size_of;
use std::ptr::null_mut;


use crate::engine::{strcmp, strlen, Z_Free};
use crate::inflate::{inflate, inflate_end, inflate_init2, MAX_WBITS, Z_OK, Z_STREAM_END, Z_SYNC_FLUSH};
use crate::sys::{file_in_zip_read_info_s, tm_unz, z_stream, unz_file_info, unz_file_info_internal, unz_global_info, unz_s};

pub const UNZ_OK: c_int = 0;
pub const UNZ_END_OF_LIST_OF_FILE: c_int = -100;
pub const UNZ_ERRNO: c_int = -1;
pub const UNZ_EOF: c_int = 0;
pub const UNZ_PARAMERROR: c_int = -102;
pub const UNZ_BADZIPFILE: c_int = -103;
pub const UNZ_INTERNALERROR: c_int = -104;

const Z_DEFLATED: c_ulong = 8;

const UNZ_BUFSIZE: usize = 65536;
const UNZ_MAXFILENAMEINZIP: usize = 256;
const SIZECENTRALDIRITEM: c_ulong = 0x2e;
const SIZEZIPLOCALHEADER: c_ulong = 0x1e;
const BUFREADCOMMENT: c_ulong = 0x400;
// The engine is built as gnu90, which defines `unix`, so unzip.c leaves
// CASESENSITIVITYDEFAULT_NO undefined: case-sensitive by default.
const CASESENSITIVITYDEFAULTVALUE: c_int = 1;

const SEEK_SET: c_int = 0;
const SEEK_CUR: c_int = 1;
const SEEK_END: c_int = 2;

type File = c_void;

extern "C" {
    fn Z_Malloc(size: c_int) -> *mut c_void;
    fn fopen(path: *const c_char, mode: *const c_char) -> *mut File;
    fn fclose(f: *mut File) -> c_int;
    fn fread(ptr: *mut c_void, size: usize, n: usize, f: *mut File) -> usize;
    fn fseek(f: *mut File, offset: c_long, whence: c_int) -> c_int;
    fn ftell(f: *mut File) -> c_long;
}

/// fread of a little-endian short, sign-extended to unsigned long.
unsafe fn get_short(fin: *mut File, px: *mut c_ulong) -> c_int {
    let mut v = [0u8; 2];
    fread(v.as_mut_ptr() as *mut c_void, 2, 1, fin);
    *px = i16::from_le_bytes(v) as c_long as c_ulong;
    UNZ_OK
}

/// fread of a little-endian int, sign-extended to unsigned long.
unsafe fn get_long(fin: *mut File, px: *mut c_ulong) -> c_int {
    let mut v = [0u8; 4];
    fread(v.as_mut_ptr() as *mut c_void, 4, 1, fin);
    *px = i32::from_le_bytes(v) as c_long as c_ulong;
    UNZ_OK
}

unsafe fn strcmp_case_insensitive(mut a: *const c_char, mut b: *const c_char) -> c_int {
    loop {
        let mut c1 = *a;
        let mut c2 = *b;
        a = a.add(1);
        b = b.add(1);
        if (b'a' as c_char..=b'z' as c_char).contains(&c1) {
            c1 -= 0x20;
        }
        if (b'a' as c_char..=b'z' as c_char).contains(&c2) {
            c2 -= 0x20;
        }
        if c1 == 0 {
            return if c2 == 0 { 0 } else { -1 };
        }
        if c2 == 0 {
            return 1;
        }
        if c1 < c2 {
            return -1;
        }
        if c1 > c2 {
            return 1;
        }
    }
}

/// Compares two file names: case-sensitive for 1, not for 2; 0 means 1
/// on this (unix) build.
#[no_mangle]
pub unsafe extern "C" fn unzStringFileNameCompare(a: *const c_char, b: *const c_char, mut case: c_int) -> c_int {
    if case == 0 {
        case = CASESENSITIVITYDEFAULTVALUE;
    }
    if case == 1 {
        return strcmp(a, b);
    }
    strcmp_case_insensitive(a, b)
}

/// The position of the end-of-central-directory record, searching back
/// over at most 64 KB of comment; 0 if there is none.
#[no_mangle]
pub unsafe extern "C" fn unzlocal_SearchCentralDir(fin: *mut File) -> c_ulong {
    let mut u_max_back: c_ulong = 0xffff;
    let mut u_pos_found: c_ulong = 0;

    if fseek(fin, 0, SEEK_END) != 0 {
        return 0;
    }
    let u_size_file = ftell(fin) as c_ulong;
    if u_max_back > u_size_file {
        u_max_back = u_size_file;
    }
    let buf = Z_Malloc((BUFREADCOMMENT + 4) as c_int) as *mut u8;
    if buf.is_null() {
        return 0;
    }
    let mut u_back_read: c_ulong = 4;
    while u_back_read < u_max_back {
        if u_back_read + BUFREADCOMMENT > u_max_back {
            u_back_read = u_max_back;
        } else {
            u_back_read += BUFREADCOMMENT;
        }
        let u_read_pos = u_size_file.wrapping_sub(u_back_read);
        let u_read_size = (BUFREADCOMMENT + 4).min(u_size_file.wrapping_sub(u_read_pos));
        if fseek(fin, u_read_pos as c_long, SEEK_SET) != 0 {
            break;
        }
        if fread(buf as *mut c_void, u_read_size as u32 as usize, 1, fin) != 1 {
            break;
        }
        let mut i = u_read_size as c_int - 3;
        loop {
            let test = i;
            i -= 1;
            if test <= 0 {
                break;
            }
            let b = buf.offset(i as isize);
            if *b == 0x50 && *b.add(1) == 0x4b && *b.add(2) == 0x05 && *b.add(3) == 0x06 {
                u_pos_found = u_read_pos.wrapping_add(i as c_long as c_ulong);
                break;
            }
        }
        if u_pos_found != 0 {
            break;
        }
    }
    Z_Free(buf as *mut c_void);
    u_pos_found
}

/// A second handle on an open zipfile, with its own FILE.
#[no_mangle]
pub unsafe extern "C" fn unzReOpen(path: *const c_char, file: *mut c_void) -> *mut c_void {
    let fin = fopen(path, c"rb".as_ptr());
    if fin.is_null() {
        return null_mut();
    }
    let s = Z_Malloc(size_of::<unz_s>() as c_int) as *mut unz_s;
    std::ptr::copy_nonoverlapping(file as *const unz_s, s, 1);
    (*s).file = fin as *mut _;
    s as *mut c_void
}

/// Opens a zipfile; NULL if it can't be opened or isn't a zip.
#[no_mangle]
pub unsafe extern "C" fn unzOpen(path: *const c_char) -> *mut c_void {
    let mut us: unz_s = std::mem::zeroed();
    let mut u_l: c_ulong = 0;
    let mut number_disk: c_ulong = 0;
    let mut number_disk_with_cd: c_ulong = 0;
    let mut number_entry_cd: c_ulong = 0;
    let mut err = UNZ_OK;

    let fin = fopen(path, c"rb".as_ptr());
    if fin.is_null() {
        return null_mut();
    }
    let central_pos = unzlocal_SearchCentralDir(fin);
    if central_pos == 0 {
        err = UNZ_ERRNO;
    }
    if fseek(fin, central_pos as c_long, SEEK_SET) != 0 {
        err = UNZ_ERRNO;
    }
    // the signature, already checked
    get_long(fin, &mut u_l);
    // number of this disk, and of the disk with the central directory
    get_short(fin, &mut number_disk);
    get_short(fin, &mut number_disk_with_cd);
    // entries in the central dir on this disk, and in all
    get_short(fin, &mut us.gi.number_entry);
    get_short(fin, &mut number_entry_cd);
    if number_entry_cd != us.gi.number_entry || number_disk_with_cd != 0 || number_disk != 0 {
        err = UNZ_BADZIPFILE;
    }
    get_long(fin, &mut us.size_central_dir);
    get_long(fin, &mut us.offset_central_dir);
    get_short(fin, &mut us.gi.size_comment);
    if central_pos < us.offset_central_dir.wrapping_add(us.size_central_dir) && err == UNZ_OK {
        err = UNZ_BADZIPFILE;
    }
    if err != UNZ_OK {
        fclose(fin);
        return null_mut();
    }
    us.file = fin as *mut _;
    us.byte_before_the_zipfile = central_pos.wrapping_sub(us.offset_central_dir.wrapping_add(us.size_central_dir));
    us.central_pos = central_pos;
    us.pfile_in_zip_read = null_mut();

    let s = Z_Malloc(size_of::<unz_s>() as c_int) as *mut unz_s;
    *s = us;
    s as *mut c_void
}

/// Closes a zipfile, and the file in it being read.
#[no_mangle]
pub unsafe extern "C" fn unzClose(file: *mut c_void) -> c_int {
    if file.is_null() {
        return UNZ_PARAMERROR;
    }
    let s = file as *mut unz_s;
    if !(*s).pfile_in_zip_read.is_null() {
        unzCloseCurrentFile(file);
    }
    fclose((*s).file as *mut File);
    Z_Free(s as *mut c_void);
    UNZ_OK
}

#[no_mangle]
pub unsafe extern "C" fn unzGetGlobalInfo(file: *mut c_void, pglobal_info: *mut unz_global_info) -> c_int {
    if file.is_null() {
        return UNZ_PARAMERROR;
    }
    *pglobal_info = (*(file as *mut unz_s)).gi;
    UNZ_OK
}

fn dos_date_to_tmu_date(ul_dos_date: c_ulong, ptm: &mut tm_unz) {
    let u_date = ul_dos_date >> 16;
    ptm.tm_mday = (u_date & 0x1f) as u32;
    ptm.tm_mon = (((u_date & 0x1E0) / 0x20).wrapping_sub(1)) as u32;
    ptm.tm_year = (((u_date & 0x0FE00) / 0x0200) + 1980) as u32;
    ptm.tm_hour = ((ul_dos_date & 0xF800) / 0x800) as u32;
    ptm.tm_min = ((ul_dos_date & 0x7E0) / 0x20) as u32;
    ptm.tm_sec = (2 * (ul_dos_date & 0x1f)) as u32;
}

/// Reads the central directory entry at pos_in_central_dir.
#[allow(clippy::too_many_arguments)]
unsafe fn get_current_file_info_internal(
    file: *mut c_void,
    pfile_info: *mut unz_file_info,
    pfile_info_internal: *mut unz_file_info_internal,
    sz_file_name: *mut c_char,
    file_name_buffer_size: c_ulong,
    extra_field: *mut c_void,
    extra_field_buffer_size: c_ulong,
    sz_comment: *mut c_char,
    comment_buffer_size: c_ulong,
) -> c_int {
    if file.is_null() {
        return UNZ_PARAMERROR;
    }
    let s = file as *mut unz_s;
    let f = (*s).file as *mut File;
    let mut fi: unz_file_info = std::mem::zeroed();
    let mut fii: unz_file_info_internal = std::mem::zeroed();
    let mut err = UNZ_OK;
    let mut u_magic: c_ulong = 0;
    let mut l_seek: c_long = 0;

    if fseek(f, (*s).pos_in_central_dir.wrapping_add((*s).byte_before_the_zipfile) as c_long, SEEK_SET) != 0 {
        err = UNZ_ERRNO;
    }
    // the magic
    if err == UNZ_OK {
        get_long(f, &mut u_magic);
        if u_magic != 0x02014b50 {
            err = UNZ_BADZIPFILE;
        }
    }
    get_short(f, &mut fi.version);
    get_short(f, &mut fi.version_needed);
    get_short(f, &mut fi.flag);
    get_short(f, &mut fi.compression_method);
    get_long(f, &mut fi.dosDate);
    dos_date_to_tmu_date(fi.dosDate, &mut fi.tmu_date);
    get_long(f, &mut fi.crc);
    get_long(f, &mut fi.compressed_size);
    get_long(f, &mut fi.uncompressed_size);
    get_short(f, &mut fi.size_filename);
    get_short(f, &mut fi.size_file_extra);
    get_short(f, &mut fi.size_file_comment);
    get_short(f, &mut fi.disk_num_start);
    get_short(f, &mut fi.internal_fa);
    get_long(f, &mut fi.external_fa);
    get_long(f, &mut fii.offset_curfile);

    l_seek = l_seek.wrapping_add(fi.size_filename as c_long);
    if err == UNZ_OK && !sz_file_name.is_null() {
        let u_size_read;
        if fi.size_filename < file_name_buffer_size {
            *sz_file_name.add(fi.size_filename as usize) = 0;
            u_size_read = fi.size_filename;
        } else {
            u_size_read = file_name_buffer_size;
        }
        if fi.size_filename > 0
            && file_name_buffer_size > 0
            && fread(sz_file_name as *mut c_void, u_size_read as u32 as usize, 1, f) != 1
        {
            err = UNZ_ERRNO;
        }
        l_seek = l_seek.wrapping_sub(u_size_read as c_long);
    }

    if err == UNZ_OK && !extra_field.is_null() {
        let u_size_read = if fi.size_file_extra < extra_field_buffer_size {
            fi.size_file_extra
        } else {
            extra_field_buffer_size
        };
        if l_seek != 0 {
            if fseek(f, l_seek, SEEK_CUR) == 0 {
                l_seek = 0;
            } else {
                err = UNZ_ERRNO;
            }
        }
        if fi.size_file_extra > 0
            && extra_field_buffer_size > 0
            && fread(extra_field, u_size_read as u32 as usize, 1, f) != 1
        {
            err = UNZ_ERRNO;
        }
        l_seek = l_seek.wrapping_add(fi.size_file_extra.wrapping_sub(u_size_read) as c_long);
    } else {
        l_seek = l_seek.wrapping_add(fi.size_file_extra as c_long);
    }

    if err == UNZ_OK && !sz_comment.is_null() {
        let u_size_read;
        if fi.size_file_comment < comment_buffer_size {
            *sz_comment.add(fi.size_file_comment as usize) = 0;
            u_size_read = fi.size_file_comment;
        } else {
            u_size_read = comment_buffer_size;
        }
        if l_seek != 0 {
            if fseek(f, l_seek, SEEK_CUR) == 0 {
                // the C sets it to 0 and adds the rest below
                l_seek = 0;
            } else {
                err = UNZ_ERRNO;
            }
        }
        if fi.size_file_comment > 0
            && comment_buffer_size > 0
            && fread(sz_comment as *mut c_void, u_size_read as u32 as usize, 1, f) != 1
        {
            err = UNZ_ERRNO;
        }
        let _ = l_seek.wrapping_add(fi.size_file_comment.wrapping_sub(u_size_read) as c_long);
    }

    if err == UNZ_OK && !pfile_info.is_null() {
        *pfile_info = fi;
    }
    if err == UNZ_OK && !pfile_info_internal.is_null() {
        *pfile_info_internal = fii;
    }
    err
}

#[no_mangle]
pub unsafe extern "C" fn unzGetCurrentFileInfo(
    file: *mut c_void,
    pfile_info: *mut unz_file_info,
    sz_file_name: *mut c_char,
    file_name_buffer_size: c_ulong,
    extra_field: *mut c_void,
    extra_field_buffer_size: c_ulong,
    sz_comment: *mut c_char,
    comment_buffer_size: c_ulong,
) -> c_int {
    get_current_file_info_internal(
        file,
        pfile_info,
        null_mut(),
        sz_file_name,
        file_name_buffer_size,
        extra_field,
        extra_field_buffer_size,
        sz_comment,
        comment_buffer_size,
    )
}

unsafe fn read_current(s: *mut unz_s) -> c_int {
    let err = get_current_file_info_internal(
        s as *mut c_void,
        &mut (*s).cur_file_info,
        &mut (*s).cur_file_info_internal,
        null_mut(),
        0,
        null_mut(),
        0,
        null_mut(),
        0,
    );
    (*s).current_file_ok = (err == UNZ_OK) as c_ulong;
    err
}

#[no_mangle]
pub unsafe extern "C" fn unzGoToFirstFile(file: *mut c_void) -> c_int {
    if file.is_null() {
        return UNZ_PARAMERROR;
    }
    let s = file as *mut unz_s;
    (*s).pos_in_central_dir = (*s).offset_central_dir;
    (*s).num_file = 0;
    read_current(s)
}

#[no_mangle]
pub unsafe extern "C" fn unzGoToNextFile(file: *mut c_void) -> c_int {
    if file.is_null() {
        return UNZ_PARAMERROR;
    }
    let s = file as *mut unz_s;
    if (*s).current_file_ok == 0 {
        return UNZ_END_OF_LIST_OF_FILE;
    }
    if (*s).num_file.wrapping_add(1) == (*s).gi.number_entry {
        return UNZ_END_OF_LIST_OF_FILE;
    }
    let ci = &(*s).cur_file_info;
    (*s).pos_in_central_dir = (*s)
        .pos_in_central_dir
        .wrapping_add(SIZECENTRALDIRITEM)
        .wrapping_add(ci.size_filename)
        .wrapping_add(ci.size_file_extra)
        .wrapping_add(ci.size_file_comment);
    (*s).num_file = (*s).num_file.wrapping_add(1);
    read_current(s)
}

#[no_mangle]
pub unsafe extern "C" fn unzGetCurrentFileInfoPosition(file: *mut c_void, pos: *mut c_ulong) -> c_int {
    if file.is_null() {
        return UNZ_PARAMERROR;
    }
    *pos = (*(file as *mut unz_s)).pos_in_central_dir;
    UNZ_OK
}

#[no_mangle]
pub unsafe extern "C" fn unzSetCurrentFileInfoPosition(file: *mut c_void, pos: c_ulong) -> c_int {
    if file.is_null() {
        return UNZ_PARAMERROR;
    }
    let s = file as *mut unz_s;
    (*s).pos_in_central_dir = pos;
    read_current(s);
    UNZ_OK
}

/// Makes the named file the current one; UNZ_END_OF_LIST_OF_FILE if it
/// isn't there.
#[no_mangle]
pub unsafe extern "C" fn unzLocateFile(file: *mut c_void, sz_file_name: *const c_char, case: c_int) -> c_int {
    if file.is_null() {
        return UNZ_PARAMERROR;
    }
    if strlen(sz_file_name) >= UNZ_MAXFILENAMEINZIP {
        return UNZ_PARAMERROR;
    }
    let s = file as *mut unz_s;
    if (*s).current_file_ok == 0 {
        return UNZ_END_OF_LIST_OF_FILE;
    }
    let num_file_saved = (*s).num_file;
    let pos_saved = (*s).pos_in_central_dir;
    let mut err = unzGoToFirstFile(file);
    while err == UNZ_OK {
        let mut name = [0 as c_char; UNZ_MAXFILENAMEINZIP + 1];
        unzGetCurrentFileInfo(
            file,
            null_mut(),
            name.as_mut_ptr(),
            UNZ_MAXFILENAMEINZIP as c_ulong,
            null_mut(),
            0,
            null_mut(),
            0,
        );
        if unzStringFileNameCompare(name.as_ptr(), sz_file_name, case) == 0 {
            return UNZ_OK;
        }
        err = unzGoToNextFile(file);
    }
    (*s).num_file = num_file_saved;
    (*s).pos_in_central_dir = pos_saved;
    err
}

/// Checks the local header of the current file against its central
/// directory entry; gives the size of its name and extra field.
unsafe fn check_coherency_header(
    s: *mut unz_s,
    pi_size_var: &mut u32,
    poffset_local_extrafield: &mut c_ulong,
    psize_local_extrafield: &mut u32,
) -> c_int {
    let f = (*s).file as *mut File;
    let ci = &(*s).cur_file_info;
    let (mut u_magic, mut u_data, mut u_flags, mut size_filename, mut size_extra_field): (c_ulong, c_ulong, c_ulong, c_ulong, c_ulong) =
        (0, 0, 0, 0, 0);
    let mut err = UNZ_OK;

    *pi_size_var = 0;
    *poffset_local_extrafield = 0;
    *psize_local_extrafield = 0;

    if fseek(f, (*s).cur_file_info_internal.offset_curfile.wrapping_add((*s).byte_before_the_zipfile) as c_long, SEEK_SET) != 0 {
        return UNZ_ERRNO;
    }
    get_long(f, &mut u_magic);
    if u_magic != 0x04034b50 {
        err = UNZ_BADZIPFILE;
    }
    get_short(f, &mut u_data); // version
    get_short(f, &mut u_flags);
    get_short(f, &mut u_data);
    if err == UNZ_OK && u_data != ci.compression_method {
        err = UNZ_BADZIPFILE;
    }
    if err == UNZ_OK && ci.compression_method != 0 && ci.compression_method != Z_DEFLATED {
        err = UNZ_BADZIPFILE;
    }
    get_long(f, &mut u_data); // date/time
    get_long(f, &mut u_data); // crc
    if err == UNZ_OK && u_data != ci.crc && u_flags & 8 == 0 {
        err = UNZ_BADZIPFILE;
    }
    get_long(f, &mut u_data); // compressed size
    if err == UNZ_OK && u_data != ci.compressed_size && u_flags & 8 == 0 {
        err = UNZ_BADZIPFILE;
    }
    get_long(f, &mut u_data); // uncompressed size
    if err == UNZ_OK && u_data != ci.uncompressed_size && u_flags & 8 == 0 {
        err = UNZ_BADZIPFILE;
    }
    get_short(f, &mut size_filename);
    if err == UNZ_OK && size_filename != ci.size_filename {
        err = UNZ_BADZIPFILE;
    }
    *pi_size_var = pi_size_var.wrapping_add(size_filename as u32);
    get_short(f, &mut size_extra_field);
    *poffset_local_extrafield = (*s)
        .cur_file_info_internal
        .offset_curfile
        .wrapping_add(SIZEZIPLOCALHEADER)
        .wrapping_add(size_filename);
    *psize_local_extrafield = size_extra_field as u32;
    *pi_size_var = pi_size_var.wrapping_add(size_extra_field as u32);
    err
}

/// Opens the current file for reading.
#[no_mangle]
pub unsafe extern "C" fn unzOpenCurrentFile(file: *mut c_void) -> c_int {
    if file.is_null() {
        return UNZ_PARAMERROR;
    }
    let s = file as *mut unz_s;
    if (*s).current_file_ok == 0 {
        return UNZ_PARAMERROR;
    }
    if !(*s).pfile_in_zip_read.is_null() {
        unzCloseCurrentFile(file);
    }
    let (mut i_size_var, mut offset_local_extrafield, mut size_local_extrafield) = (0u32, 0 as c_ulong, 0u32);
    if check_coherency_header(s, &mut i_size_var, &mut offset_local_extrafield, &mut size_local_extrafield) != UNZ_OK {
        return UNZ_BADZIPFILE;
    }
    let p = Z_Malloc(size_of::<file_in_zip_read_info_s>() as c_int) as *mut file_in_zip_read_info_s;
    if p.is_null() {
        return UNZ_INTERNALERROR;
    }
    (*p).read_buffer = Z_Malloc(UNZ_BUFSIZE as c_int) as *mut c_char;
    (*p).offset_local_extrafield = offset_local_extrafield;
    (*p).size_local_extrafield = size_local_extrafield;
    (*p).pos_local_extrafield = 0;
    if (*p).read_buffer.is_null() {
        Z_Free(p as *mut c_void);
        return UNZ_INTERNALERROR;
    }
    (*p).stream_initialised = 0;

    // the C sets UNZ_BADZIPFILE here for a method other than stored or
    // deflated, then returns UNZ_OK anyway and inflates it
    let ci = &(*s).cur_file_info;
    let store = ci.compression_method == 0;
    (*p).crc32_wait = ci.crc;
    (*p).crc32 = 0;
    (*p).compression_method = ci.compression_method;
    (*p).file = (*s).file;
    (*p).byte_before_the_zipfile = (*s).byte_before_the_zipfile;
    (*p).stream.total_out = 0;

    if !store {
        (*p).stream.zalloc = None;
        (*p).stream.zfree = None;
        (*p).stream.opaque = null_mut();
        // raw deflate, no zlib header
        if inflate_init2(&mut (*p).stream, -MAX_WBITS) == Z_OK {
            (*p).stream_initialised = 1;
        }
    }
    (*p).rest_read_compressed = ci.compressed_size;
    (*p).rest_read_uncompressed = ci.uncompressed_size;
    (*p).pos_in_zipfile = (*s)
        .cur_file_info_internal
        .offset_curfile
        .wrapping_add(SIZEZIPLOCALHEADER)
        .wrapping_add(i_size_var as c_ulong);
    (*p).stream.avail_in = 0;

    (*s).pfile_in_zip_read = p;
    UNZ_OK
}

/// Reads up to len bytes of the current file: the count read, 0 at the end,
/// or a negative error.
#[no_mangle]
pub unsafe extern "C" fn unzReadCurrentFile(file: *mut c_void, buf: *mut c_void, len: u32) -> c_int {
    if file.is_null() {
        return UNZ_PARAMERROR;
    }
    let s = file as *mut unz_s;
    let p = (*s).pfile_in_zip_read;
    if p.is_null() {
        return UNZ_PARAMERROR;
    }
    if (*p).read_buffer.is_null() {
        return UNZ_END_OF_LIST_OF_FILE;
    }
    if len == 0 {
        return 0;
    }
    let mut err = UNZ_OK;
    let mut i_read: u32 = 0;
    let st = &mut (*p).stream as *mut z_stream;

    (*st).next_out = buf as *mut u8;
    (*st).avail_out = len;
    if len as c_ulong > (*p).rest_read_uncompressed {
        (*st).avail_out = (*p).rest_read_uncompressed as u32;
    }

    while (*st).avail_out > 0 {
        if (*st).avail_in == 0 && (*p).rest_read_compressed > 0 {
            let mut u_read_this = UNZ_BUFSIZE as u32;
            if (*p).rest_read_compressed < u_read_this as c_ulong {
                u_read_this = (*p).rest_read_compressed as u32;
            }
            if u_read_this == 0 {
                return UNZ_EOF;
            }
            if (*s).cur_file_info.compressed_size == (*p).rest_read_compressed
                && fseek(
                    (*p).file as *mut File,
                    (*p).pos_in_zipfile.wrapping_add((*p).byte_before_the_zipfile) as c_long,
                    SEEK_SET,
                ) != 0
            {
                return UNZ_ERRNO;
            }
            if fread((*p).read_buffer as *mut c_void, u_read_this as usize, 1, (*p).file as *mut File) != 1 {
                return UNZ_ERRNO;
            }
            (*p).pos_in_zipfile = (*p).pos_in_zipfile.wrapping_add(u_read_this as c_ulong);
            (*p).rest_read_compressed -= u_read_this as c_ulong;
            (*st).next_in = (*p).read_buffer as *mut u8;
            (*st).avail_in = u_read_this;
        }

        if (*p).compression_method == 0 {
            let do_copy = (*st).avail_out.min((*st).avail_in);
            if do_copy == 0 {
                // a stored file whose sizes say there is more to come than
                // there is: the C loops here forever
                break;
            }
            std::ptr::copy_nonoverlapping((*st).next_in, (*st).next_out, do_copy as usize);
            (*p).rest_read_uncompressed = (*p).rest_read_uncompressed.wrapping_sub(do_copy as c_ulong);
            (*st).avail_in -= do_copy;
            (*st).avail_out -= do_copy;
            (*st).next_out = (*st).next_out.add(do_copy as usize);
            (*st).next_in = (*st).next_in.add(do_copy as usize);
            (*st).total_out = (*st).total_out.wrapping_add(do_copy as c_ulong);
            i_read += do_copy;
        } else {
            let total_out_before = (*st).total_out;
            err = inflate(st, Z_SYNC_FLUSH);
            let out_this = (*st).total_out.wrapping_sub(total_out_before);
            (*p).rest_read_uncompressed = (*p).rest_read_uncompressed.wrapping_sub(out_this);
            i_read = i_read.wrapping_add(out_this as u32);
            if err == Z_STREAM_END {
                return if i_read == 0 { UNZ_EOF } else { i_read as c_int };
            }
            if err != Z_OK {
                break;
            }
        }
    }
    if err == Z_OK {
        return i_read as c_int;
    }
    err
}

/// The position in the uncompressed data.
#[no_mangle]
pub unsafe extern "C" fn unztell(file: *mut c_void) -> c_long {
    if file.is_null() {
        return UNZ_PARAMERROR as c_long;
    }
    let p = (*(file as *mut unz_s)).pfile_in_zip_read;
    if p.is_null() {
        return UNZ_PARAMERROR as c_long;
    }
    (*p).stream.total_out as c_long
}

/// 1 at the end of the current file, else 0.
#[no_mangle]
pub unsafe extern "C" fn unzeof(file: *mut c_void) -> c_int {
    if file.is_null() {
        return UNZ_PARAMERROR;
    }
    let p = (*(file as *mut unz_s)).pfile_in_zip_read;
    if p.is_null() {
        return UNZ_PARAMERROR;
    }
    ((*p).rest_read_uncompressed == 0) as c_int
}

/// The current file's local extra field: its size if buf is NULL, else
/// the bytes copied.
#[no_mangle]
pub unsafe extern "C" fn unzGetLocalExtrafield(file: *mut c_void, buf: *mut c_void, len: u32) -> c_int {
    if file.is_null() {
        return UNZ_PARAMERROR;
    }
    let p = (*(file as *mut unz_s)).pfile_in_zip_read;
    if p.is_null() {
        return UNZ_PARAMERROR;
    }
    let p = &mut *p;
    let size_to_read = (p.size_local_extrafield as c_ulong).wrapping_sub(p.pos_local_extrafield);
    if buf.is_null() {
        return size_to_read as c_int;
    }
    let read_now = if len as c_ulong > size_to_read { size_to_read as u32 } else { len };
    if read_now == 0 {
        return 0;
    }
    if fseek(p.file as *mut File, p.offset_local_extrafield.wrapping_add(p.pos_local_extrafield) as c_long, SEEK_SET) != 0 {
        return UNZ_ERRNO;
    }
    // the C reads size_to_read bytes, past the end of a buffer smaller than
    // that; nothing in the engine calls this
    if fread(buf, read_now as usize, 1, p.file as *mut File) != 1 {
        return UNZ_ERRNO;
    }
    read_now as c_int
}

#[no_mangle]
pub unsafe extern "C" fn unzCloseCurrentFile(file: *mut c_void) -> c_int {
    if file.is_null() {
        return UNZ_PARAMERROR;
    }
    let s = file as *mut unz_s;
    let p = (*s).pfile_in_zip_read;
    if p.is_null() {
        return UNZ_PARAMERROR;
    }
    // the CRC check is commented out in the C
    if !(*p).read_buffer.is_null() {
        Z_Free((*p).read_buffer as *mut c_void);
    }
    (*p).read_buffer = null_mut();
    if (*p).stream_initialised != 0 {
        inflate_end(&mut (*p).stream);
    }
    (*p).stream_initialised = 0;
    Z_Free(p as *mut c_void);
    (*s).pfile_in_zip_read = null_mut();
    UNZ_OK
}

/// The zipfile's comment into szComment: the count copied, or an error.
#[no_mangle]
pub unsafe extern "C" fn unzGetGlobalComment(file: *mut c_void, sz_comment: *mut c_char, u_size_buf: c_ulong) -> c_int {
    if file.is_null() {
        return UNZ_PARAMERROR;
    }
    let s = file as *mut unz_s;
    let u_read_this = u_size_buf.min((*s).gi.size_comment);
    if fseek((*s).file as *mut File, (*s).central_pos.wrapping_add(22) as c_long, SEEK_SET) != 0 {
        return UNZ_ERRNO;
    }
    if u_read_this > 0 {
        *sz_comment = 0;
        if fread(sz_comment as *mut c_void, u_read_this as u32 as usize, 1, (*s).file as *mut File) != 1 {
            return UNZ_ERRNO;
        }
    }
    if !sz_comment.is_null() && u_size_buf > (*s).gi.size_comment {
        *sz_comment.add((*s).gi.size_comment as usize) = 0;
    }
    u_read_this as c_int
}

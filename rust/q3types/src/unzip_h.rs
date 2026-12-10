//! the types and constants of `qcommon/unzip.h` (under code/).
//! Generated once from id's header by bindgen; edited by hand since.

use crate::*;

pub const UNZ_OK: i32 = 0;
pub const UNZ_END_OF_LIST_OF_FILE: i32 = -100;
pub const UNZ_EOF: i32 = 0;
pub const UNZ_PARAMERROR: i32 = -102;
pub const UNZ_BADZIPFILE: i32 = -103;
pub const UNZ_INTERNALERROR: i32 = -104;
pub const UNZ_CRCERROR: i32 = -105;
pub const UNZ_CASESENSITIVE: i32 = 1;
pub const UNZ_NOTCASESENSITIVE: i32 = 2;
pub const UNZ_OSDEFAULTCASE: i32 = 0;
pub type unzFile = *mut ::core::ffi::c_void;
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct tm_unz_s {
    pub tm_sec: ::core::ffi::c_uint,
    pub tm_min: ::core::ffi::c_uint,
    pub tm_hour: ::core::ffi::c_uint,
    pub tm_mday: ::core::ffi::c_uint,
    pub tm_mon: ::core::ffi::c_uint,
    pub tm_year: ::core::ffi::c_uint,
}
pub type tm_unz = tm_unz_s;
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct unz_global_info_s {
    pub number_entry: ::core::ffi::c_ulong,
    pub size_comment: ::core::ffi::c_ulong,
}
pub type unz_global_info = unz_global_info_s;
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct unz_file_info_s {
    pub version: ::core::ffi::c_ulong,
    pub version_needed: ::core::ffi::c_ulong,
    pub flag: ::core::ffi::c_ulong,
    pub compression_method: ::core::ffi::c_ulong,
    pub dosDate: ::core::ffi::c_ulong,
    pub crc: ::core::ffi::c_ulong,
    pub compressed_size: ::core::ffi::c_ulong,
    pub uncompressed_size: ::core::ffi::c_ulong,
    pub size_filename: ::core::ffi::c_ulong,
    pub size_file_extra: ::core::ffi::c_ulong,
    pub size_file_comment: ::core::ffi::c_ulong,
    pub disk_num_start: ::core::ffi::c_ulong,
    pub internal_fa: ::core::ffi::c_ulong,
    pub external_fa: ::core::ffi::c_ulong,
    pub tmu_date: tm_unz,
}
pub type unz_file_info = unz_file_info_s;
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct unz_file_info_internal_s {
    pub offset_curfile: ::core::ffi::c_ulong,
}
pub type unz_file_info_internal = unz_file_info_internal_s;
pub type alloc_func = ::core::option::Option<
    unsafe extern "C" fn(
        opaque: *mut ::core::ffi::c_void,
        items: ::core::ffi::c_uint,
        size: ::core::ffi::c_uint,
    ) -> *mut ::core::ffi::c_void,
>;
pub type free_func = ::core::option::Option<
    unsafe extern "C" fn(opaque: *mut ::core::ffi::c_void, address: *mut ::core::ffi::c_void),
>;
#[repr(C)]
#[derive(Debug)]
pub struct internal_state {
    _unused: [u8; 0],
}
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct z_stream_s {
    pub next_in: *mut ::core::ffi::c_uchar,
    pub avail_in: ::core::ffi::c_uint,
    pub total_in: ::core::ffi::c_ulong,
    pub next_out: *mut ::core::ffi::c_uchar,
    pub avail_out: ::core::ffi::c_uint,
    pub total_out: ::core::ffi::c_ulong,
    pub msg: *mut ::core::ffi::c_char,
    pub state: *mut internal_state,
    pub zalloc: alloc_func,
    pub zfree: free_func,
    pub opaque: *mut ::core::ffi::c_uchar,
    pub data_type: ::core::ffi::c_int,
    pub adler: ::core::ffi::c_ulong,
    pub reserved: ::core::ffi::c_ulong,
}
impl Default for z_stream_s {
    fn default() -> Self {
        let mut s = ::core::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::core::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type z_stream = z_stream_s;
pub type z_streamp = *mut z_stream;
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct file_in_zip_read_info_s {
    pub read_buffer: *mut ::core::ffi::c_char,
    pub stream: z_stream,
    pub pos_in_zipfile: ::core::ffi::c_ulong,
    pub stream_initialised: ::core::ffi::c_ulong,
    pub offset_local_extrafield: ::core::ffi::c_ulong,
    pub size_local_extrafield: ::core::ffi::c_uint,
    pub pos_local_extrafield: ::core::ffi::c_ulong,
    pub crc32: ::core::ffi::c_ulong,
    pub crc32_wait: ::core::ffi::c_ulong,
    pub rest_read_compressed: ::core::ffi::c_ulong,
    pub rest_read_uncompressed: ::core::ffi::c_ulong,
    pub file: *mut FILE,
    pub compression_method: ::core::ffi::c_ulong,
    pub byte_before_the_zipfile: ::core::ffi::c_ulong,
}
impl Default for file_in_zip_read_info_s {
    fn default() -> Self {
        let mut s = ::core::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::core::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct unz_s {
    pub file: *mut FILE,
    pub gi: unz_global_info,
    pub byte_before_the_zipfile: ::core::ffi::c_ulong,
    pub num_file: ::core::ffi::c_ulong,
    pub pos_in_central_dir: ::core::ffi::c_ulong,
    pub current_file_ok: ::core::ffi::c_ulong,
    pub central_pos: ::core::ffi::c_ulong,
    pub size_central_dir: ::core::ffi::c_ulong,
    pub offset_central_dir: ::core::ffi::c_ulong,
    pub cur_file_info: unz_file_info,
    pub cur_file_info_internal: unz_file_info_internal,
    pub pfile_in_zip_read: *mut file_in_zip_read_info_s,
    pub tmpFile: *mut ::core::ffi::c_uchar,
    pub tmpPos: ::core::ffi::c_int,
    pub tmpSize: ::core::ffi::c_int,
}
impl Default for unz_s {
    fn default() -> Self {
        let mut s = ::core::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::core::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}

/// stdio.h's `FILE`, opaque
pub type FILE = ::core::ffi::c_void;

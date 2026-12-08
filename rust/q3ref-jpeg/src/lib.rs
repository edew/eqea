//! The original C IJG jpeg-6 library, built from upstream/code/jpeg-6 as
//! CMakeLists.txt builds code/jpeg-6, every exported name prefixed `ref_`
//! (src/rename.h), for the q3jpeg comparison tests. Not linked into the game.
//!
//! Also the test side: the `ri` (port) and `ref_ri` (oracle) refimport_t
//! both libraries call (src/support.c: per-thread log, tracked ri.Malloc,
//! ri.Error longjmps back to the driver), and the drivers (src/driver.c):
//! tr_image.c's LoadJPG and SaveJPG plus the options they leave alone, built
//! once against the oracle (`ref_jt_*`) and once against the port
//! (`port_jt_*`, calling through `jt_port`, which the tests fill).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The jpeg
//! library is the Independent JPEG Group's software (see q3jpeg/README.IJG).
#![allow(non_snake_case, non_camel_case_types, clippy::missing_safety_doc)]

use std::ffi::{c_char, c_int, c_uint, c_void};

pub const JT_STATE: usize = 4096;

/// jt.h's jt_dparams
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct jt_dparams {
    pub out_color_space: c_int,
    pub dct_method: c_int,
    pub do_fancy_upsampling: c_int,
    pub scale_num: c_int,
    pub scale_denom: c_int,
    pub quantize_colors: c_int,
    pub buffered_image: c_int,
    pub raw_data_out: c_int,
    pub lines_per_call: c_int,
    pub trace_level: c_int,
    pub require_image: c_int,
    pub src_len: c_int,
    pub load_jpg: c_int,
}

impl Default for jt_dparams {
    /// exactly LoadJPG
    fn default() -> Self {
        jt_dparams {
            out_color_space: -1,
            dct_method: -1,
            do_fancy_upsampling: -1,
            scale_num: 0,
            scale_denom: 0,
            quantize_colors: -1,
            buffered_image: -1,
            raw_data_out: 0,
            lines_per_call: 1,
            trace_level: -1,
            require_image: 1,
            src_len: -1,
            load_jpg: 1,
        }
    }
}

/// jt.h's jt_dresult
#[repr(C)]
pub struct jt_dresult {
    pub pic: *mut u8,
    pub pic_size: c_int,
    pub width: c_int,
    pub height: c_int,
    pub components: c_int,
    pub header_ret: c_int,
    pub stage: c_int,
    pub error: c_int,
    pub lines: c_int,
    pub num_warnings: c_int,
    pub msg_code: c_int,
    pub msg_parm: [c_int; 8],
    pub nstate: c_int,
    pub state: [c_int; JT_STATE],
}

/// jt.h's jt_cparams
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct jt_cparams {
    pub width: c_int,
    pub height: c_int,
    pub input_components: c_int,
    pub in_color_space: c_int,
    pub quality: c_int,
    pub force_baseline: c_int,
    pub linear_scale: c_int,
    pub jpeg_color_space: c_int,
    pub optimize_coding: c_int,
    pub smoothing_factor: c_int,
    pub restart_interval: c_int,
    pub restart_in_rows: c_int,
    pub progressive: c_int,
    pub dct_method: c_int,
    pub h_samp: [c_int; 4],
    pub v_samp: [c_int; 4],
    pub write_JFIF_header: c_int,
    pub write_Adobe_marker: c_int,
    pub density_unit: c_int,
    pub X_density: c_int,
    pub Y_density: c_int,
    pub CCIR601_sampling: c_int,
    pub lines_per_call: c_int,
    pub bottom_up: c_int,
    pub comment: *const u8,
    pub comment_len: c_int,
    pub tables_only: c_int,
    pub suppress_tables: c_int,
    pub stdio_dest: c_int,
    pub out_size: c_int,
    pub trace_level: c_int,
}

impl Default for jt_cparams {
    /// SaveJPG at quality 90 of an empty image: set width, height, out_size
    fn default() -> Self {
        jt_cparams {
            width: 0,
            height: 0,
            input_components: 4,
            in_color_space: 2, /* JCS_RGB */
            quality: 90,
            force_baseline: 1,
            linear_scale: -1,
            jpeg_color_space: -1,
            optimize_coding: -1,
            smoothing_factor: -1,
            restart_interval: -1,
            restart_in_rows: -1,
            progressive: 0,
            dct_method: -1,
            h_samp: [0; 4],
            v_samp: [0; 4],
            write_JFIF_header: -1,
            write_Adobe_marker: -1,
            density_unit: -1,
            X_density: -1,
            Y_density: -1,
            CCIR601_sampling: -1,
            lines_per_call: 1,
            bottom_up: 1,
            comment: std::ptr::null(),
            comment_len: 0,
            tables_only: 0,
            suppress_tables: 0,
            stdio_dest: 0,
            out_size: 0,
            trace_level: -1,
        }
    }
}

/// jt.h's jt_cresult
#[repr(C)]
pub struct jt_cresult {
    pub out: *mut u8,
    pub out_len: c_int,
    pub error: c_int,
    pub stage: c_int,
    pub lines: c_int,
    pub num_warnings: c_int,
    pub msg_code: c_int,
    pub msg_parm: [c_int; 8],
    pub nstate: c_int,
    pub state: [c_int; JT_STATE],
}

#[repr(C)]
pub struct Layout {
    pub name: *const c_char,
    pub value: usize,
}

extern "C" {
    // support.c
    pub fn jt_init();
    pub fn jt_reset(fill_byte: c_int, log_alloc: c_int) -> c_int;
    pub fn jt_take_output(len: *mut c_int) -> *mut c_char;
    pub fn jt_live_blocks() -> c_int;

    // driver.c, against the oracle
    pub fn ref_jt_load(fbuffer: *mut u8, p: *const jt_dparams, r: *mut jt_dresult) -> c_int;
    pub fn ref_jt_save(p: *const jt_cparams, image: *const u8, r: *mut jt_cresult) -> c_int;
    pub fn ref_jt_transcode(
        fbuffer: *mut u8,
        mode: c_int,
        optimize: c_int,
        progressive: c_int,
        seed: c_uint,
        out_size: c_int,
        r: *mut jt_cresult,
    ) -> c_int;

    // driver.c, against the port
    pub fn port_jt_load(fbuffer: *mut u8, p: *const jt_dparams, r: *mut jt_dresult) -> c_int;
    pub fn port_jt_save(p: *const jt_cparams, image: *const u8, r: *mut jt_cresult) -> c_int;
    pub fn port_jt_transcode(
        fbuffer: *mut u8,
        mode: c_int,
        optimize: c_int,
        progressive: c_int,
        seed: c_uint,
        out_size: c_int,
        r: *mut jt_cresult,
    ) -> c_int;
    /// the port's functions the port driver calls, in driver.c's JT_API order
    pub static mut jt_port: [*const c_void; 28];
    pub static jt_port_count: c_int;

    // layout.c
    pub static jt_layout: [Layout; 0];
}

/// The names of jt_port's entries, in order (driver.c's JT_API)
pub const JT_PORT_NAMES: [&str; 28] = [
    "jpeg_std_error",
    "jpeg_create_decompress",
    "jpeg_stdio_src",
    "jpeg_read_header",
    "jpeg_start_decompress",
    "jpeg_read_scanlines",
    "jpeg_read_raw_data",
    "jpeg_finish_decompress",
    "jpeg_destroy_decompress",
    "jpeg_create_compress",
    "jpeg_set_defaults",
    "jpeg_set_quality",
    "jpeg_set_linear_quality",
    "jpeg_set_colorspace",
    "jpeg_simple_progression",
    "jpeg_suppress_tables",
    "jinit_compress_master",
    "jpeg_finish_compress",
    "jpeg_destroy_compress",
    "jpeg_write_marker",
    "jpeg_write_tables",
    "jpeg_read_coefficients",
    "jpeg_copy_critical_parameters",
    "jpeg_write_coefficients",
    "jpeg_stdio_dest",
    "jpeg_q3_mem_src",
    "jpeg_has_multiple_scans",
    "jpeg_abort_decompress",
];

/// The log since the last call (prints, errors, allocations)
pub fn take_output() -> String {
    unsafe {
        let mut n = 0;
        let p = jt_take_output(&mut n);
        let s = String::from_utf8_lossy(std::slice::from_raw_parts(p as *const u8, n as usize)).into_owned();
        libc_free(p as *mut c_void);
        s
    }
}

extern "C" {
    #[link_name = "free"]
    fn libc_free(p: *mut c_void);
}

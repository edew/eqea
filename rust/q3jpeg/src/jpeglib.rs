//! The jpeg library's types and constants: jpeglib.h, jpegint.h, jmorecfg.h,
//! jconfig.h, jerror.h's message codes, jdct.h and jmemsys.h, as this tree
//! configures them (8-bit samples, RGB_PIXELSIZE 4, the float DCT only, no
//! multi-scan or progressive decoding, no quantization). Generated once by
//! bindgen from upstream/code/jpeg-6 (with JPEG_INTERNALS) and kept by hand:
//! the C headers go when the C does. tests/layout.rs checks every struct's
//! size and every field's offset against the oracle's compiler.
//!
//! Note `INT32` is `long`: 64 bits here, as in the C on x86-64.
#![allow(non_camel_case_types, non_upper_case_globals, non_snake_case)]

use std::ffi::{c_char, c_int, c_long, c_short, c_uchar, c_uint, c_ushort, c_void};

pub use libc::FILE;

pub const BITS_IN_JSAMPLE: c_int = 8;
pub const MAX_COMPONENTS: c_int = 10;
pub const MAXJSAMPLE: c_int = 255;
pub const CENTERJSAMPLE: c_int = 128;
pub const JPEG_MAX_DIMENSION: c_long = 65500;
pub const FALSE: boolean = 0;
pub const TRUE: boolean = 1;
pub const RGB_RED: c_int = 0;
pub const RGB_GREEN: c_int = 1;
pub const RGB_BLUE: c_int = 2;
pub const RGB_PIXELSIZE: c_int = 4;
pub const JPEG_LIB_VERSION: c_int = 60;
pub const DCTSIZE: c_int = 8;
pub const DCTSIZE2: c_int = 64;
pub const NUM_QUANT_TBLS: c_int = 4;
pub const NUM_HUFF_TBLS: c_int = 4;
pub const NUM_ARITH_TBLS: c_int = 16;
pub const MAX_COMPS_IN_SCAN: c_int = 4;
pub const MAX_SAMP_FACTOR: c_int = 4;
pub const C_MAX_BLOCKS_IN_MCU: c_int = 10;
pub const D_MAX_BLOCKS_IN_MCU: c_int = 10;
pub const JMSG_LENGTH_MAX: c_int = 200;
pub const JMSG_STR_PARM_MAX: c_int = 80;
pub const JPOOL_PERMANENT: c_int = 0;
pub const JPOOL_IMAGE: c_int = 1;
pub const JPOOL_NUMPOOLS: c_int = 2;
pub const JPEG_SUSPENDED: c_int = 0;
pub const JPEG_HEADER_OK: c_int = 1;
pub const JPEG_HEADER_TABLES_ONLY: c_int = 2;
pub const JPEG_REACHED_SOS: c_int = 1;
pub const JPEG_REACHED_EOI: c_int = 2;
pub const JPEG_ROW_COMPLETED: c_int = 3;
pub const JPEG_SCAN_COMPLETED: c_int = 4;
pub const JPEG_RST0: c_int = 208;
pub const JPEG_EOI: c_int = 217;
pub const JPEG_APP0: c_int = 224;
pub const JPEG_COM: c_int = 254;
pub const CSTATE_START: c_int = 100;
pub const CSTATE_SCANNING: c_int = 101;
pub const CSTATE_RAW_OK: c_int = 102;
pub const CSTATE_WRCOEFS: c_int = 103;
pub const DSTATE_START: c_int = 200;
pub const DSTATE_INHEADER: c_int = 201;
pub const DSTATE_READY: c_int = 202;
pub const DSTATE_PRELOAD: c_int = 203;
pub const DSTATE_PRESCAN: c_int = 204;
pub const DSTATE_SCANNING: c_int = 205;
pub const DSTATE_RAW_OK: c_int = 206;
pub const DSTATE_BUFIMAGE: c_int = 207;
pub const DSTATE_BUFPOST: c_int = 208;
pub const DSTATE_RDCOEFS: c_int = 209;
pub const DSTATE_STOPPING: c_int = 210;
pub const IFAST_SCALE_BITS: c_int = 2;
pub const RANGE_MASK: c_int = 1023;
pub const MAX_ALLOC_CHUNK: c_long = 1000000000;
pub const TEMP_NAME_LENGTH: c_int = 64;
pub type boolean = c_uchar;
pub type JSAMPLE = c_uchar;
pub type JCOEF = c_short;
pub type JOCTET = c_uchar;
pub type UINT8 = c_uchar;
pub type UINT16 = c_ushort;
pub type INT32 = c_long;
pub type INT16 = c_short;
pub type JDIMENSION = c_uint;
pub type JSAMPROW = *mut JSAMPLE;
pub type JSAMPARRAY = *mut JSAMPROW;
pub type JSAMPIMAGE = *mut JSAMPARRAY;
pub type JBLOCK = [JCOEF; 64];
pub type JBLOCKROW = *mut JBLOCK;
pub type JBLOCKARRAY = *mut JBLOCKROW;
pub type JBLOCKIMAGE = *mut JBLOCKARRAY;
pub type JCOEFPTR = *mut JCOEF;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct JQUANT_TBL {
    pub quantval: [UINT16; 64],
    pub sent_table: boolean,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct JHUFF_TBL {
    pub bits: [UINT8; 17],
    pub huffval: [UINT8; 256],
    pub sent_table: boolean,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct jpeg_component_info {
    pub component_id: c_int,
    pub component_index: c_int,
    pub h_samp_factor: c_int,
    pub v_samp_factor: c_int,
    pub quant_tbl_no: c_int,
    pub dc_tbl_no: c_int,
    pub ac_tbl_no: c_int,
    pub width_in_blocks: JDIMENSION,
    pub height_in_blocks: JDIMENSION,
    pub DCT_scaled_size: c_int,
    pub downsampled_width: JDIMENSION,
    pub downsampled_height: JDIMENSION,
    pub component_needed: boolean,
    pub MCU_width: c_int,
    pub MCU_height: c_int,
    pub MCU_blocks: c_int,
    pub MCU_sample_width: c_int,
    pub last_col_width: c_int,
    pub last_row_height: c_int,
    pub quant_table: *mut JQUANT_TBL,
    pub dct_table: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct jpeg_scan_info {
    pub comps_in_scan: c_int,
    pub component_index: [c_int; 4],
    pub Ss: c_int,
    pub Se: c_int,
    pub Ah: c_int,
    pub Al: c_int,
}
pub const JCS_UNKNOWN: J_COLOR_SPACE = 0;
pub const JCS_GRAYSCALE: J_COLOR_SPACE = 1;
pub const JCS_RGB: J_COLOR_SPACE = 2;
pub const JCS_YCbCr: J_COLOR_SPACE = 3;
pub const JCS_CMYK: J_COLOR_SPACE = 4;
pub const JCS_YCCK: J_COLOR_SPACE = 5;
pub type J_COLOR_SPACE = c_uint;
pub const JDCT_ISLOW: J_DCT_METHOD = 0;
pub const JDCT_IFAST: J_DCT_METHOD = 1;
pub const JDCT_FLOAT: J_DCT_METHOD = 2;
pub type J_DCT_METHOD = c_uint;
/* jconfig.h */
pub const JDCT_DEFAULT: J_DCT_METHOD = JDCT_FLOAT;
pub const JDCT_FASTEST: J_DCT_METHOD = JDCT_FLOAT;
pub const JDITHER_NONE: J_DITHER_MODE = 0;
pub const JDITHER_ORDERED: J_DITHER_MODE = 1;
pub const JDITHER_FS: J_DITHER_MODE = 2;
pub type J_DITHER_MODE = c_uint;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct jpeg_common_struct {
    pub err: *mut jpeg_error_mgr,
    pub mem: *mut jpeg_memory_mgr,
    pub progress: *mut jpeg_progress_mgr,
    pub is_decompressor: boolean,
    pub global_state: c_int,
}
pub type j_common_ptr = *mut jpeg_common_struct;
pub type j_compress_ptr = *mut jpeg_compress_struct;
pub type j_decompress_ptr = *mut jpeg_decompress_struct;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct jpeg_compress_struct {
    pub err: *mut jpeg_error_mgr,
    pub mem: *mut jpeg_memory_mgr,
    pub progress: *mut jpeg_progress_mgr,
    pub is_decompressor: boolean,
    pub global_state: c_int,
    pub dest: *mut jpeg_destination_mgr,
    pub image_width: JDIMENSION,
    pub image_height: JDIMENSION,
    pub input_components: c_int,
    pub in_color_space: J_COLOR_SPACE,
    pub input_gamma: f64,
    pub data_precision: c_int,
    pub num_components: c_int,
    pub jpeg_color_space: J_COLOR_SPACE,
    pub comp_info: *mut jpeg_component_info,
    pub quant_tbl_ptrs: [*mut JQUANT_TBL; 4],
    pub dc_huff_tbl_ptrs: [*mut JHUFF_TBL; 4],
    pub ac_huff_tbl_ptrs: [*mut JHUFF_TBL; 4],
    pub arith_dc_L: [UINT8; 16],
    pub arith_dc_U: [UINT8; 16],
    pub arith_ac_K: [UINT8; 16],
    pub num_scans: c_int,
    pub scan_info: *const jpeg_scan_info,
    pub raw_data_in: boolean,
    pub arith_code: boolean,
    pub optimize_coding: boolean,
    pub CCIR601_sampling: boolean,
    pub smoothing_factor: c_int,
    pub dct_method: J_DCT_METHOD,
    pub restart_interval: c_uint,
    pub restart_in_rows: c_int,
    pub write_JFIF_header: boolean,
    pub density_unit: UINT8,
    pub X_density: UINT16,
    pub Y_density: UINT16,
    pub write_Adobe_marker: boolean,
    pub next_scanline: JDIMENSION,
    pub progressive_mode: boolean,
    pub max_h_samp_factor: c_int,
    pub max_v_samp_factor: c_int,
    pub total_iMCU_rows: JDIMENSION,
    pub comps_in_scan: c_int,
    pub cur_comp_info: [*mut jpeg_component_info; 4],
    pub MCUs_per_row: JDIMENSION,
    pub MCU_rows_in_scan: JDIMENSION,
    pub blocks_in_MCU: c_int,
    pub MCU_membership: [c_int; 10],
    pub Ss: c_int,
    pub Se: c_int,
    pub Ah: c_int,
    pub Al: c_int,
    pub master: *mut jpeg_comp_master,
    pub main: *mut jpeg_c_main_controller,
    pub prep: *mut jpeg_c_prep_controller,
    pub coef: *mut jpeg_c_coef_controller,
    pub marker: *mut jpeg_marker_writer,
    pub cconvert: *mut jpeg_color_converter,
    pub downsample: *mut jpeg_downsampler,
    pub fdct: *mut jpeg_forward_dct,
    pub entropy: *mut jpeg_entropy_encoder,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct jpeg_decompress_struct {
    pub err: *mut jpeg_error_mgr,
    pub mem: *mut jpeg_memory_mgr,
    pub progress: *mut jpeg_progress_mgr,
    pub is_decompressor: boolean,
    pub global_state: c_int,
    pub src: *mut jpeg_source_mgr,
    pub image_width: JDIMENSION,
    pub image_height: JDIMENSION,
    pub num_components: c_int,
    pub jpeg_color_space: J_COLOR_SPACE,
    pub out_color_space: J_COLOR_SPACE,
    pub scale_num: c_uint,
    pub scale_denom: c_uint,
    pub output_gamma: f64,
    pub buffered_image: boolean,
    pub raw_data_out: boolean,
    pub dct_method: J_DCT_METHOD,
    pub do_fancy_upsampling: boolean,
    pub do_block_smoothing: boolean,
    pub quantize_colors: boolean,
    pub dither_mode: J_DITHER_MODE,
    pub two_pass_quantize: boolean,
    pub desired_number_of_colors: c_int,
    pub enable_1pass_quant: boolean,
    pub enable_external_quant: boolean,
    pub enable_2pass_quant: boolean,
    pub output_width: JDIMENSION,
    pub output_height: JDIMENSION,
    pub out_color_components: c_int,
    pub output_components: c_int,
    pub rec_outbuf_height: c_int,
    pub actual_number_of_colors: c_int,
    pub colormap: JSAMPARRAY,
    pub output_scanline: JDIMENSION,
    pub input_scan_number: c_int,
    pub input_iMCU_row: JDIMENSION,
    pub output_scan_number: c_int,
    pub output_iMCU_row: JDIMENSION,
    pub coef_bits: *mut [c_int; 64],
    pub quant_tbl_ptrs: [*mut JQUANT_TBL; 4],
    pub dc_huff_tbl_ptrs: [*mut JHUFF_TBL; 4],
    pub ac_huff_tbl_ptrs: [*mut JHUFF_TBL; 4],
    pub data_precision: c_int,
    pub comp_info: *mut jpeg_component_info,
    pub progressive_mode: boolean,
    pub arith_code: boolean,
    pub arith_dc_L: [UINT8; 16],
    pub arith_dc_U: [UINT8; 16],
    pub arith_ac_K: [UINT8; 16],
    pub restart_interval: c_uint,
    pub saw_JFIF_marker: boolean,
    pub density_unit: UINT8,
    pub X_density: UINT16,
    pub Y_density: UINT16,
    pub saw_Adobe_marker: boolean,
    pub Adobe_transform: UINT8,
    pub CCIR601_sampling: boolean,
    pub max_h_samp_factor: c_int,
    pub max_v_samp_factor: c_int,
    pub min_DCT_scaled_size: c_int,
    pub total_iMCU_rows: JDIMENSION,
    pub sample_range_limit: *mut JSAMPLE,
    pub comps_in_scan: c_int,
    pub cur_comp_info: [*mut jpeg_component_info; 4],
    pub MCUs_per_row: JDIMENSION,
    pub MCU_rows_in_scan: JDIMENSION,
    pub blocks_in_MCU: c_int,
    pub MCU_membership: [c_int; 10],
    pub Ss: c_int,
    pub Se: c_int,
    pub Ah: c_int,
    pub Al: c_int,
    pub unread_marker: c_int,
    pub master: *mut jpeg_decomp_master,
    pub main: *mut jpeg_d_main_controller,
    pub coef: *mut jpeg_d_coef_controller,
    pub post: *mut jpeg_d_post_controller,
    pub inputctl: *mut jpeg_input_controller,
    pub marker: *mut jpeg_marker_reader,
    pub entropy: *mut jpeg_entropy_decoder,
    pub idct: *mut jpeg_inverse_dct,
    pub upsample: *mut jpeg_upsampler,
    pub cconvert: *mut jpeg_color_deconverter,
    pub cquantize: *mut jpeg_color_quantizer,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct jpeg_error_mgr {
    pub error_exit: Option<unsafe extern "C" fn(cinfo: j_common_ptr)>,
    pub emit_message: Option<
        unsafe extern "C" fn(cinfo: j_common_ptr, msg_level: c_int),
    >,
    pub output_message: Option<unsafe extern "C" fn(cinfo: j_common_ptr)>,
    pub format_message: Option<
        unsafe extern "C" fn(cinfo: j_common_ptr, buffer: *mut c_char),
    >,
    pub reset_error_mgr: Option<unsafe extern "C" fn(cinfo: j_common_ptr)>,
    pub msg_code: c_int,
    pub msg_parm: jpeg_error_mgr_msg_parm,
    pub trace_level: c_int,
    pub num_warnings: c_long,
    pub jpeg_message_table: *const *const c_char,
    pub last_jpeg_message: c_int,
    pub addon_message_table: *const *const c_char,
    pub first_addon_message: c_int,
    pub last_addon_message: c_int,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub union jpeg_error_mgr_msg_parm {
    pub i: [c_int; 8],
    pub s: [c_char; 80],
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct jpeg_progress_mgr {
    pub progress_monitor: Option<unsafe extern "C" fn(cinfo: j_common_ptr)>,
    pub pass_counter: c_long,
    pub pass_limit: c_long,
    pub completed_passes: c_int,
    pub total_passes: c_int,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct jpeg_destination_mgr {
    pub next_output_byte: *mut JOCTET,
    pub free_in_buffer: usize,
    pub init_destination: Option<unsafe extern "C" fn(cinfo: j_compress_ptr)>,
    pub empty_output_buffer:
        Option<unsafe extern "C" fn(cinfo: j_compress_ptr) -> boolean>,
    pub term_destination: Option<unsafe extern "C" fn(cinfo: j_compress_ptr)>,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct jpeg_source_mgr {
    pub next_input_byte: *const JOCTET,
    pub bytes_in_buffer: usize,
    pub init_source: Option<unsafe extern "C" fn(cinfo: j_decompress_ptr)>,
    pub fill_input_buffer:
        Option<unsafe extern "C" fn(cinfo: j_decompress_ptr) -> boolean>,
    pub skip_input_data: Option<
        unsafe extern "C" fn(cinfo: j_decompress_ptr, num_bytes: c_long),
    >,
    pub resync_to_restart: Option<
        unsafe extern "C" fn(cinfo: j_decompress_ptr, desired: c_int) -> boolean,
    >,
    pub term_source: Option<unsafe extern "C" fn(cinfo: j_decompress_ptr)>,
}
#[repr(C)]
#[derive(Debug)]
pub struct jvirt_sarray_control {
    _unused: [u8; 0],
}
pub type jvirt_sarray_ptr = *mut jvirt_sarray_control;
#[repr(C)]
#[derive(Debug)]
pub struct jvirt_barray_control {
    _unused: [u8; 0],
}
pub type jvirt_barray_ptr = *mut jvirt_barray_control;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct jpeg_memory_mgr {
    pub alloc_small: Option<
        unsafe extern "C" fn(
            cinfo: j_common_ptr,
            pool_id: c_int,
            sizeofobject: usize,
        ) -> *mut c_void,
    >,
    pub alloc_large: Option<
        unsafe extern "C" fn(
            cinfo: j_common_ptr,
            pool_id: c_int,
            sizeofobject: usize,
        ) -> *mut c_void,
    >,
    pub alloc_sarray: Option<
        unsafe extern "C" fn(
            cinfo: j_common_ptr,
            pool_id: c_int,
            samplesperrow: JDIMENSION,
            numrows: JDIMENSION,
        ) -> JSAMPARRAY,
    >,
    pub alloc_barray: Option<
        unsafe extern "C" fn(
            cinfo: j_common_ptr,
            pool_id: c_int,
            blocksperrow: JDIMENSION,
            numrows: JDIMENSION,
        ) -> JBLOCKARRAY,
    >,
    pub request_virt_sarray: Option<
        unsafe extern "C" fn(
            cinfo: j_common_ptr,
            pool_id: c_int,
            pre_zero: boolean,
            samplesperrow: JDIMENSION,
            numrows: JDIMENSION,
            maxaccess: JDIMENSION,
        ) -> jvirt_sarray_ptr,
    >,
    pub request_virt_barray: Option<
        unsafe extern "C" fn(
            cinfo: j_common_ptr,
            pool_id: c_int,
            pre_zero: boolean,
            blocksperrow: JDIMENSION,
            numrows: JDIMENSION,
            maxaccess: JDIMENSION,
        ) -> jvirt_barray_ptr,
    >,
    pub realize_virt_arrays: Option<unsafe extern "C" fn(cinfo: j_common_ptr)>,
    pub access_virt_sarray: Option<
        unsafe extern "C" fn(
            cinfo: j_common_ptr,
            ptr: jvirt_sarray_ptr,
            start_row: JDIMENSION,
            num_rows: JDIMENSION,
            writable: boolean,
        ) -> JSAMPARRAY,
    >,
    pub access_virt_barray: Option<
        unsafe extern "C" fn(
            cinfo: j_common_ptr,
            ptr: jvirt_barray_ptr,
            start_row: JDIMENSION,
            num_rows: JDIMENSION,
            writable: boolean,
        ) -> JBLOCKARRAY,
    >,
    pub free_pool: Option<
        unsafe extern "C" fn(cinfo: j_common_ptr, pool_id: c_int),
    >,
    pub self_destruct: Option<unsafe extern "C" fn(cinfo: j_common_ptr)>,
    pub max_memory_to_use: c_long,
}
pub type jpeg_marker_parser_method =
    Option<unsafe extern "C" fn(cinfo: j_decompress_ptr) -> boolean>;
pub const JBUF_PASS_THRU: J_BUF_MODE = 0;
pub const JBUF_SAVE_SOURCE: J_BUF_MODE = 1;
pub const JBUF_CRANK_DEST: J_BUF_MODE = 2;
pub const JBUF_SAVE_AND_PASS: J_BUF_MODE = 3;
pub type J_BUF_MODE = c_uint;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct jpeg_comp_master {
    pub prepare_for_pass: Option<unsafe extern "C" fn(cinfo: j_compress_ptr)>,
    pub pass_startup: Option<unsafe extern "C" fn(cinfo: j_compress_ptr)>,
    pub finish_pass: Option<unsafe extern "C" fn(cinfo: j_compress_ptr)>,
    pub call_pass_startup: boolean,
    pub is_last_pass: boolean,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct jpeg_c_main_controller {
    pub start_pass:
        Option<unsafe extern "C" fn(cinfo: j_compress_ptr, pass_mode: J_BUF_MODE)>,
    pub process_data: Option<
        unsafe extern "C" fn(
            cinfo: j_compress_ptr,
            input_buf: JSAMPARRAY,
            in_row_ctr: *mut JDIMENSION,
            in_rows_avail: JDIMENSION,
        ),
    >,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct jpeg_c_prep_controller {
    pub start_pass:
        Option<unsafe extern "C" fn(cinfo: j_compress_ptr, pass_mode: J_BUF_MODE)>,
    pub pre_process_data: Option<
        unsafe extern "C" fn(
            cinfo: j_compress_ptr,
            input_buf: JSAMPARRAY,
            in_row_ctr: *mut JDIMENSION,
            in_rows_avail: JDIMENSION,
            output_buf: JSAMPIMAGE,
            out_row_group_ctr: *mut JDIMENSION,
            out_row_groups_avail: JDIMENSION,
        ),
    >,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct jpeg_c_coef_controller {
    pub start_pass:
        Option<unsafe extern "C" fn(cinfo: j_compress_ptr, pass_mode: J_BUF_MODE)>,
    pub compress_data: Option<
        unsafe extern "C" fn(cinfo: j_compress_ptr, input_buf: JSAMPIMAGE) -> boolean,
    >,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct jpeg_color_converter {
    pub start_pass: Option<unsafe extern "C" fn(cinfo: j_compress_ptr)>,
    pub color_convert: Option<
        unsafe extern "C" fn(
            cinfo: j_compress_ptr,
            input_buf: JSAMPARRAY,
            output_buf: JSAMPIMAGE,
            output_row: JDIMENSION,
            num_rows: c_int,
        ),
    >,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct jpeg_downsampler {
    pub start_pass: Option<unsafe extern "C" fn(cinfo: j_compress_ptr)>,
    pub downsample: Option<
        unsafe extern "C" fn(
            cinfo: j_compress_ptr,
            input_buf: JSAMPIMAGE,
            in_row_index: JDIMENSION,
            output_buf: JSAMPIMAGE,
            out_row_group_index: JDIMENSION,
        ),
    >,
    pub need_context_rows: boolean,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct jpeg_forward_dct {
    pub start_pass: Option<unsafe extern "C" fn(cinfo: j_compress_ptr)>,
    pub forward_DCT: Option<
        unsafe extern "C" fn(
            cinfo: j_compress_ptr,
            compptr: *mut jpeg_component_info,
            sample_data: JSAMPARRAY,
            coef_blocks: JBLOCKROW,
            start_row: JDIMENSION,
            start_col: JDIMENSION,
            num_blocks: JDIMENSION,
        ),
    >,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct jpeg_entropy_encoder {
    pub start_pass: Option<
        unsafe extern "C" fn(cinfo: j_compress_ptr, gather_statistics: boolean),
    >,
    pub encode_mcu: Option<
        unsafe extern "C" fn(cinfo: j_compress_ptr, MCU_data: *mut JBLOCKROW) -> boolean,
    >,
    pub finish_pass: Option<unsafe extern "C" fn(cinfo: j_compress_ptr)>,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct jpeg_marker_writer {
    pub write_any_marker: Option<
        unsafe extern "C" fn(
            cinfo: j_compress_ptr,
            marker: c_int,
            dataptr: *const JOCTET,
            datalen: c_uint,
        ),
    >,
    pub write_file_header: Option<unsafe extern "C" fn(cinfo: j_compress_ptr)>,
    pub write_frame_header: Option<unsafe extern "C" fn(cinfo: j_compress_ptr)>,
    pub write_scan_header: Option<unsafe extern "C" fn(cinfo: j_compress_ptr)>,
    pub write_file_trailer: Option<unsafe extern "C" fn(cinfo: j_compress_ptr)>,
    pub write_tables_only: Option<unsafe extern "C" fn(cinfo: j_compress_ptr)>,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct jpeg_decomp_master {
    pub prepare_for_output_pass:
        Option<unsafe extern "C" fn(cinfo: j_decompress_ptr)>,
    pub finish_output_pass: Option<unsafe extern "C" fn(cinfo: j_decompress_ptr)>,
    pub is_dummy_pass: boolean,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct jpeg_input_controller {
    pub consume_input: Option<
        unsafe extern "C" fn(cinfo: j_decompress_ptr) -> c_int,
    >,
    pub reset_input_controller:
        Option<unsafe extern "C" fn(cinfo: j_decompress_ptr)>,
    pub start_input_pass: Option<unsafe extern "C" fn(cinfo: j_decompress_ptr)>,
    pub finish_input_pass: Option<unsafe extern "C" fn(cinfo: j_decompress_ptr)>,
    pub has_multiple_scans: boolean,
    pub eoi_reached: boolean,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct jpeg_d_main_controller {
    pub start_pass:
        Option<unsafe extern "C" fn(cinfo: j_decompress_ptr, pass_mode: J_BUF_MODE)>,
    pub process_data: Option<
        unsafe extern "C" fn(
            cinfo: j_decompress_ptr,
            output_buf: JSAMPARRAY,
            out_row_ctr: *mut JDIMENSION,
            out_rows_avail: JDIMENSION,
        ),
    >,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct jpeg_d_coef_controller {
    pub start_input_pass: Option<unsafe extern "C" fn(cinfo: j_decompress_ptr)>,
    pub consume_data: Option<
        unsafe extern "C" fn(cinfo: j_decompress_ptr) -> c_int,
    >,
    pub start_output_pass: Option<unsafe extern "C" fn(cinfo: j_decompress_ptr)>,
    pub decompress_data: Option<
        unsafe extern "C" fn(
            cinfo: j_decompress_ptr,
            output_buf: JSAMPIMAGE,
        ) -> c_int,
    >,
    pub coef_arrays: *mut jvirt_barray_ptr,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct jpeg_d_post_controller {
    pub start_pass:
        Option<unsafe extern "C" fn(cinfo: j_decompress_ptr, pass_mode: J_BUF_MODE)>,
    pub post_process_data: Option<
        unsafe extern "C" fn(
            cinfo: j_decompress_ptr,
            input_buf: JSAMPIMAGE,
            in_row_group_ctr: *mut JDIMENSION,
            in_row_groups_avail: JDIMENSION,
            output_buf: JSAMPARRAY,
            out_row_ctr: *mut JDIMENSION,
            out_rows_avail: JDIMENSION,
        ),
    >,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct jpeg_marker_reader {
    pub reset_marker_reader: Option<unsafe extern "C" fn(cinfo: j_decompress_ptr)>,
    pub read_markers: Option<
        unsafe extern "C" fn(cinfo: j_decompress_ptr) -> c_int,
    >,
    pub read_restart_marker: jpeg_marker_parser_method,
    pub process_COM: jpeg_marker_parser_method,
    pub process_APPn: [jpeg_marker_parser_method; 16],
    pub saw_SOI: boolean,
    pub saw_SOF: boolean,
    pub next_restart_num: c_int,
    pub discarded_bytes: c_uint,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct jpeg_entropy_decoder {
    pub start_pass: Option<unsafe extern "C" fn(cinfo: j_decompress_ptr)>,
    pub decode_mcu: Option<
        unsafe extern "C" fn(cinfo: j_decompress_ptr, MCU_data: *mut JBLOCKROW) -> boolean,
    >,
}
pub type inverse_DCT_method_ptr = Option<
    unsafe extern "C" fn(
        cinfo: j_decompress_ptr,
        compptr: *mut jpeg_component_info,
        coef_block: JCOEFPTR,
        output_buf: JSAMPARRAY,
        output_col: JDIMENSION,
    ),
>;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct jpeg_inverse_dct {
    pub start_pass: Option<unsafe extern "C" fn(cinfo: j_decompress_ptr)>,
    pub inverse_DCT: [inverse_DCT_method_ptr; 10],
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct jpeg_upsampler {
    pub start_pass: Option<unsafe extern "C" fn(cinfo: j_decompress_ptr)>,
    pub upsample: Option<
        unsafe extern "C" fn(
            cinfo: j_decompress_ptr,
            input_buf: JSAMPIMAGE,
            in_row_group_ctr: *mut JDIMENSION,
            in_row_groups_avail: JDIMENSION,
            output_buf: JSAMPARRAY,
            out_row_ctr: *mut JDIMENSION,
            out_rows_avail: JDIMENSION,
        ),
    >,
    pub need_context_rows: boolean,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct jpeg_color_deconverter {
    pub start_pass: Option<unsafe extern "C" fn(cinfo: j_decompress_ptr)>,
    pub color_convert: Option<
        unsafe extern "C" fn(
            cinfo: j_decompress_ptr,
            input_buf: JSAMPIMAGE,
            input_row: JDIMENSION,
            output_buf: JSAMPARRAY,
            num_rows: c_int,
        ),
    >,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct jpeg_color_quantizer {
    pub start_pass:
        Option<unsafe extern "C" fn(cinfo: j_decompress_ptr, is_pre_scan: boolean)>,
    pub color_quantize: Option<
        unsafe extern "C" fn(
            cinfo: j_decompress_ptr,
            input_buf: JSAMPARRAY,
            output_buf: JSAMPARRAY,
            num_rows: c_int,
        ),
    >,
    pub finish_pass: Option<unsafe extern "C" fn(cinfo: j_decompress_ptr)>,
    pub new_color_map: Option<unsafe extern "C" fn(cinfo: j_decompress_ptr)>,
}
pub const JMSG_NOMESSAGE: J_MESSAGE_CODE = 0;
pub const JERR_ARITH_NOTIMPL: J_MESSAGE_CODE = 1;
pub const JERR_BAD_ALIGN_TYPE: J_MESSAGE_CODE = 2;
pub const JERR_BAD_ALLOC_CHUNK: J_MESSAGE_CODE = 3;
pub const JERR_BAD_BUFFER_MODE: J_MESSAGE_CODE = 4;
pub const JERR_BAD_COMPONENT_ID: J_MESSAGE_CODE = 5;
pub const JERR_BAD_DCTSIZE: J_MESSAGE_CODE = 6;
pub const JERR_BAD_IN_COLORSPACE: J_MESSAGE_CODE = 7;
pub const JERR_BAD_J_COLORSPACE: J_MESSAGE_CODE = 8;
pub const JERR_BAD_LENGTH: J_MESSAGE_CODE = 9;
pub const JERR_BAD_MCU_SIZE: J_MESSAGE_CODE = 10;
pub const JERR_BAD_POOL_ID: J_MESSAGE_CODE = 11;
pub const JERR_BAD_PRECISION: J_MESSAGE_CODE = 12;
pub const JERR_BAD_PROGRESSION: J_MESSAGE_CODE = 13;
pub const JERR_BAD_PROG_SCRIPT: J_MESSAGE_CODE = 14;
pub const JERR_BAD_SAMPLING: J_MESSAGE_CODE = 15;
pub const JERR_BAD_SCAN_SCRIPT: J_MESSAGE_CODE = 16;
pub const JERR_BAD_STATE: J_MESSAGE_CODE = 17;
pub const JERR_BAD_VIRTUAL_ACCESS: J_MESSAGE_CODE = 18;
pub const JERR_BUFFER_SIZE: J_MESSAGE_CODE = 19;
pub const JERR_CANT_SUSPEND: J_MESSAGE_CODE = 20;
pub const JERR_CCIR601_NOTIMPL: J_MESSAGE_CODE = 21;
pub const JERR_COMPONENT_COUNT: J_MESSAGE_CODE = 22;
pub const JERR_CONVERSION_NOTIMPL: J_MESSAGE_CODE = 23;
pub const JERR_DAC_INDEX: J_MESSAGE_CODE = 24;
pub const JERR_DAC_VALUE: J_MESSAGE_CODE = 25;
pub const JERR_DHT_COUNTS: J_MESSAGE_CODE = 26;
pub const JERR_DHT_INDEX: J_MESSAGE_CODE = 27;
pub const JERR_DQT_INDEX: J_MESSAGE_CODE = 28;
pub const JERR_EMPTY_IMAGE: J_MESSAGE_CODE = 29;
pub const JERR_EMS_READ: J_MESSAGE_CODE = 30;
pub const JERR_EMS_WRITE: J_MESSAGE_CODE = 31;
pub const JERR_EOI_EXPECTED: J_MESSAGE_CODE = 32;
pub const JERR_FILE_READ: J_MESSAGE_CODE = 33;
pub const JERR_FILE_WRITE: J_MESSAGE_CODE = 34;
pub const JERR_FRACT_SAMPLE_NOTIMPL: J_MESSAGE_CODE = 35;
pub const JERR_HUFF_CLEN_OVERFLOW: J_MESSAGE_CODE = 36;
pub const JERR_HUFF_MISSING_CODE: J_MESSAGE_CODE = 37;
pub const JERR_IMAGE_TOO_BIG: J_MESSAGE_CODE = 38;
pub const JERR_INPUT_EMPTY: J_MESSAGE_CODE = 39;
pub const JERR_INPUT_EOF: J_MESSAGE_CODE = 40;
pub const JERR_MISMATCHED_QUANT_TABLE: J_MESSAGE_CODE = 41;
pub const JERR_MISSING_DATA: J_MESSAGE_CODE = 42;
pub const JERR_MODE_CHANGE: J_MESSAGE_CODE = 43;
pub const JERR_NOTIMPL: J_MESSAGE_CODE = 44;
pub const JERR_NOT_COMPILED: J_MESSAGE_CODE = 45;
pub const JERR_NO_BACKING_STORE: J_MESSAGE_CODE = 46;
pub const JERR_NO_HUFF_TABLE: J_MESSAGE_CODE = 47;
pub const JERR_NO_IMAGE: J_MESSAGE_CODE = 48;
pub const JERR_NO_QUANT_TABLE: J_MESSAGE_CODE = 49;
pub const JERR_NO_SOI: J_MESSAGE_CODE = 50;
pub const JERR_OUT_OF_MEMORY: J_MESSAGE_CODE = 51;
pub const JERR_QUANT_COMPONENTS: J_MESSAGE_CODE = 52;
pub const JERR_QUANT_FEW_COLORS: J_MESSAGE_CODE = 53;
pub const JERR_QUANT_MANY_COLORS: J_MESSAGE_CODE = 54;
pub const JERR_SOF_DUPLICATE: J_MESSAGE_CODE = 55;
pub const JERR_SOF_NO_SOS: J_MESSAGE_CODE = 56;
pub const JERR_SOF_UNSUPPORTED: J_MESSAGE_CODE = 57;
pub const JERR_SOI_DUPLICATE: J_MESSAGE_CODE = 58;
pub const JERR_SOS_NO_SOF: J_MESSAGE_CODE = 59;
pub const JERR_TFILE_CREATE: J_MESSAGE_CODE = 60;
pub const JERR_TFILE_READ: J_MESSAGE_CODE = 61;
pub const JERR_TFILE_SEEK: J_MESSAGE_CODE = 62;
pub const JERR_TFILE_WRITE: J_MESSAGE_CODE = 63;
pub const JERR_TOO_LITTLE_DATA: J_MESSAGE_CODE = 64;
pub const JERR_UNKNOWN_MARKER: J_MESSAGE_CODE = 65;
pub const JERR_VIRTUAL_BUG: J_MESSAGE_CODE = 66;
pub const JERR_WIDTH_OVERFLOW: J_MESSAGE_CODE = 67;
pub const JERR_XMS_READ: J_MESSAGE_CODE = 68;
pub const JERR_XMS_WRITE: J_MESSAGE_CODE = 69;
pub const JMSG_COPYRIGHT: J_MESSAGE_CODE = 70;
pub const JMSG_VERSION: J_MESSAGE_CODE = 71;
pub const JTRC_16BIT_TABLES: J_MESSAGE_CODE = 72;
pub const JTRC_ADOBE: J_MESSAGE_CODE = 73;
pub const JTRC_APP0: J_MESSAGE_CODE = 74;
pub const JTRC_APP14: J_MESSAGE_CODE = 75;
pub const JTRC_DAC: J_MESSAGE_CODE = 76;
pub const JTRC_DHT: J_MESSAGE_CODE = 77;
pub const JTRC_DQT: J_MESSAGE_CODE = 78;
pub const JTRC_DRI: J_MESSAGE_CODE = 79;
pub const JTRC_EMS_CLOSE: J_MESSAGE_CODE = 80;
pub const JTRC_EMS_OPEN: J_MESSAGE_CODE = 81;
pub const JTRC_EOI: J_MESSAGE_CODE = 82;
pub const JTRC_HUFFBITS: J_MESSAGE_CODE = 83;
pub const JTRC_JFIF: J_MESSAGE_CODE = 84;
pub const JTRC_JFIF_BADTHUMBNAILSIZE: J_MESSAGE_CODE = 85;
pub const JTRC_JFIF_MINOR: J_MESSAGE_CODE = 86;
pub const JTRC_JFIF_THUMBNAIL: J_MESSAGE_CODE = 87;
pub const JTRC_MISC_MARKER: J_MESSAGE_CODE = 88;
pub const JTRC_PARMLESS_MARKER: J_MESSAGE_CODE = 89;
pub const JTRC_QUANTVALS: J_MESSAGE_CODE = 90;
pub const JTRC_QUANT_3_NCOLORS: J_MESSAGE_CODE = 91;
pub const JTRC_QUANT_NCOLORS: J_MESSAGE_CODE = 92;
pub const JTRC_QUANT_SELECTED: J_MESSAGE_CODE = 93;
pub const JTRC_RECOVERY_ACTION: J_MESSAGE_CODE = 94;
pub const JTRC_RST: J_MESSAGE_CODE = 95;
pub const JTRC_SMOOTH_NOTIMPL: J_MESSAGE_CODE = 96;
pub const JTRC_SOF: J_MESSAGE_CODE = 97;
pub const JTRC_SOF_COMPONENT: J_MESSAGE_CODE = 98;
pub const JTRC_SOI: J_MESSAGE_CODE = 99;
pub const JTRC_SOS: J_MESSAGE_CODE = 100;
pub const JTRC_SOS_COMPONENT: J_MESSAGE_CODE = 101;
pub const JTRC_SOS_PARAMS: J_MESSAGE_CODE = 102;
pub const JTRC_TFILE_CLOSE: J_MESSAGE_CODE = 103;
pub const JTRC_TFILE_OPEN: J_MESSAGE_CODE = 104;
pub const JTRC_UNKNOWN_IDS: J_MESSAGE_CODE = 105;
pub const JTRC_XMS_CLOSE: J_MESSAGE_CODE = 106;
pub const JTRC_XMS_OPEN: J_MESSAGE_CODE = 107;
pub const JWRN_ADOBE_XFORM: J_MESSAGE_CODE = 108;
pub const JWRN_BOGUS_PROGRESSION: J_MESSAGE_CODE = 109;
pub const JWRN_EXTRANEOUS_DATA: J_MESSAGE_CODE = 110;
pub const JWRN_HIT_MARKER: J_MESSAGE_CODE = 111;
pub const JWRN_HUFF_BAD_CODE: J_MESSAGE_CODE = 112;
pub const JWRN_JFIF_MAJOR: J_MESSAGE_CODE = 113;
pub const JWRN_JPEG_EOF: J_MESSAGE_CODE = 114;
pub const JWRN_MUST_RESYNC: J_MESSAGE_CODE = 115;
pub const JWRN_NOT_SEQUENTIAL: J_MESSAGE_CODE = 116;
pub const JWRN_TOO_MUCH_DATA: J_MESSAGE_CODE = 117;
pub const JMSG_LASTMSGCODE: J_MESSAGE_CODE = 118;
pub type J_MESSAGE_CODE = c_uint;
pub type DCTELEM = c_int;
pub type forward_DCT_method_ptr = Option<unsafe extern "C" fn(data: *mut DCTELEM)>;
pub type float_DCT_method_ptr = Option<unsafe extern "C" fn(data: *mut f32)>;
pub type ISLOW_MULT_TYPE = c_int;
pub type IFAST_MULT_TYPE = c_int;
pub type FLOAT_MULT_TYPE = f32;
pub type backing_store_ptr = *mut backing_store_struct;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct backing_store_struct {
    pub read_backing_store: Option<
        unsafe extern "C" fn(
            cinfo: j_common_ptr,
            info: backing_store_ptr,
            buffer_address: *mut c_void,
            file_offset: c_long,
            byte_count: c_long,
        ),
    >,
    pub write_backing_store: Option<
        unsafe extern "C" fn(
            cinfo: j_common_ptr,
            info: backing_store_ptr,
            buffer_address: *mut c_void,
            file_offset: c_long,
            byte_count: c_long,
        ),
    >,
    pub close_backing_store:
        Option<unsafe extern "C" fn(cinfo: j_common_ptr, info: backing_store_ptr)>,
    pub temp_file: *mut FILE,
    pub temp_name: [c_char; 64],
}
pub type backing_store_info = backing_store_struct;

/* jdct.h */
pub type FAST_FLOAT = f32;

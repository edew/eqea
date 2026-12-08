//! jcmarker.c: routines to write JPEG datastream markers.
//!
//! Copyright (C) 1991-1995, Thomas G. Lane. This file is part of the
//! Independent JPEG Group's software; see README.IJG.
//!
//! C_ARITH_CODING_SUPPORTED is not defined, so emit_dac's body is empty, as
//! the C's preprocessed one is.
//!
//! Found in the C:
//! - emit_dht writes `length` = the sum of bits[1..16] entries of
//!   huffval[256] without a bound: a table whose bits[] add up to more
//!   than 256 (only an application's own table can) reads past the array.
//!   On the image path jchuff's jpeg_make_c_derived_tbl stops on such a
//!   table first; jpeg_write_tables reaches emit_dht directly. The port
//!   indexes huffval, so it stops at the first read past the end (a panic,
//!   which aborts in an extern "C" fn).
//! - emit_dqt and emit_dht index quant_tbl_ptrs[]/dc_huff_tbl_ptrs[]/
//!   ac_huff_tbl_ptrs[] with the component's table number before any check
//!   of its range here (jcdctmgr and the entropy coders check it first on
//!   the image path). The port's indexing stops on an out-of-range number
//!   as above.

use std::ffi::{c_int, c_uint};

use crate::*;

/* JPEG marker codes */
type JPEG_MARKER = c_int;

#[allow(dead_code)]
mod markers {
    use super::JPEG_MARKER;
    pub const M_SOF0: JPEG_MARKER = 0xc0;
    pub const M_SOF1: JPEG_MARKER = 0xc1;
    pub const M_SOF2: JPEG_MARKER = 0xc2;
    pub const M_SOF3: JPEG_MARKER = 0xc3;

    pub const M_SOF5: JPEG_MARKER = 0xc5;
    pub const M_SOF6: JPEG_MARKER = 0xc6;
    pub const M_SOF7: JPEG_MARKER = 0xc7;

    pub const M_JPG: JPEG_MARKER = 0xc8;
    pub const M_SOF9: JPEG_MARKER = 0xc9;
    pub const M_SOF10: JPEG_MARKER = 0xca;
    pub const M_SOF11: JPEG_MARKER = 0xcb;

    pub const M_SOF13: JPEG_MARKER = 0xcd;
    pub const M_SOF14: JPEG_MARKER = 0xce;
    pub const M_SOF15: JPEG_MARKER = 0xcf;

    pub const M_DHT: JPEG_MARKER = 0xc4;

    pub const M_DAC: JPEG_MARKER = 0xcc;

    pub const M_RST0: JPEG_MARKER = 0xd0;
    pub const M_RST1: JPEG_MARKER = 0xd1;
    pub const M_RST2: JPEG_MARKER = 0xd2;
    pub const M_RST3: JPEG_MARKER = 0xd3;
    pub const M_RST4: JPEG_MARKER = 0xd4;
    pub const M_RST5: JPEG_MARKER = 0xd5;
    pub const M_RST6: JPEG_MARKER = 0xd6;
    pub const M_RST7: JPEG_MARKER = 0xd7;

    pub const M_SOI: JPEG_MARKER = 0xd8;
    pub const M_EOI: JPEG_MARKER = 0xd9;
    pub const M_SOS: JPEG_MARKER = 0xda;
    pub const M_DQT: JPEG_MARKER = 0xdb;
    pub const M_DNL: JPEG_MARKER = 0xdc;
    pub const M_DRI: JPEG_MARKER = 0xdd;
    pub const M_DHP: JPEG_MARKER = 0xde;
    pub const M_EXP: JPEG_MARKER = 0xdf;

    pub const M_APP0: JPEG_MARKER = 0xe0;
    pub const M_APP1: JPEG_MARKER = 0xe1;
    pub const M_APP2: JPEG_MARKER = 0xe2;
    pub const M_APP3: JPEG_MARKER = 0xe3;
    pub const M_APP4: JPEG_MARKER = 0xe4;
    pub const M_APP5: JPEG_MARKER = 0xe5;
    pub const M_APP6: JPEG_MARKER = 0xe6;
    pub const M_APP7: JPEG_MARKER = 0xe7;
    pub const M_APP8: JPEG_MARKER = 0xe8;
    pub const M_APP9: JPEG_MARKER = 0xe9;
    pub const M_APP10: JPEG_MARKER = 0xea;
    pub const M_APP11: JPEG_MARKER = 0xeb;
    pub const M_APP12: JPEG_MARKER = 0xec;
    pub const M_APP13: JPEG_MARKER = 0xed;
    pub const M_APP14: JPEG_MARKER = 0xee;
    pub const M_APP15: JPEG_MARKER = 0xef;

    pub const M_JPG0: JPEG_MARKER = 0xf0;
    pub const M_JPG13: JPEG_MARKER = 0xfd;
    pub const M_COM: JPEG_MARKER = 0xfe;

    pub const M_TEM: JPEG_MARKER = 0x01;

    pub const M_ERROR: JPEG_MARKER = 0x100;
}
use markers::*;

/*
 * Basic output routines.
 *
 * Note that we do not support suspension while writing a marker.
 * Therefore, an application using suspension must ensure that there is
 * enough buffer space for the initial markers (typ. 600-700 bytes) before
 * calling jpeg_start_compress, and enough space to write the trailing EOI
 * (a few bytes) before calling jpeg_finish_compress.  Multipass compression
 * modes are not supported at all with suspension, so those two are the only
 * points where markers will be written.
 */

/// Emit a byte
unsafe fn emit_byte(cinfo: j_compress_ptr, val: c_int) {
    let dest: *mut jpeg_destination_mgr = (*cinfo).dest;

    *(*dest).next_output_byte = val as JOCTET;
    (*dest).next_output_byte = (*dest).next_output_byte.add(1);
    (*dest).free_in_buffer -= 1;
    if (*dest).free_in_buffer == 0 {
        if ((*dest).empty_output_buffer.unwrap())(cinfo) == 0 {
            ERREXIT!(cinfo, JERR_CANT_SUSPEND);
        }
    }
}

/// Emit a marker code
unsafe fn emit_marker(cinfo: j_compress_ptr, mark: JPEG_MARKER) {
    emit_byte(cinfo, 0xFF);
    emit_byte(cinfo, mark as c_int);
}

/// Emit a 2-byte integer; these are always MSB first in JPEG files
unsafe fn emit_2bytes(cinfo: j_compress_ptr, value: c_int) {
    emit_byte(cinfo, (value >> 8) & 0xFF);
    emit_byte(cinfo, value & 0xFF);
}

/*
 * Routines to write specific marker types.
 */

/// Emit a DQT marker
/// Returns the precision used (0 = 8bits, 1 = 16bits) for baseline checking
unsafe fn emit_dqt(cinfo: j_compress_ptr, index: c_int) -> c_int {
    let qtbl: *mut JQUANT_TBL = (*cinfo).quant_tbl_ptrs[index as usize];
    let mut prec: c_int;
    let mut i: c_int;

    if qtbl.is_null() {
        ERREXIT1!(cinfo, JERR_NO_QUANT_TABLE, index);
    }

    prec = 0;
    i = 0;
    while i < DCTSIZE2 {
        if (*qtbl).quantval[i as usize] > 255 {
            prec = 1;
        }
        i += 1;
    }

    if (*qtbl).sent_table == 0 {
        emit_marker(cinfo, M_DQT);

        emit_2bytes(cinfo, if prec != 0 { DCTSIZE2 * 2 + 1 + 2 } else { DCTSIZE2 + 1 + 2 });

        emit_byte(cinfo, index + (prec << 4));

        i = 0;
        while i < DCTSIZE2 {
            if prec != 0 {
                emit_byte(cinfo, ((*qtbl).quantval[i as usize] >> 8) as c_int);
            }
            emit_byte(cinfo, ((*qtbl).quantval[i as usize] & 0xFF) as c_int);
            i += 1;
        }

        (*qtbl).sent_table = TRUE;
    }

    prec
}

/// Emit a DHT marker
unsafe fn emit_dht(cinfo: j_compress_ptr, mut index: c_int, is_ac: boolean) {
    let htbl: *mut JHUFF_TBL;
    let mut length: c_int;
    let mut i: c_int;

    if is_ac != 0 {
        htbl = (*cinfo).ac_huff_tbl_ptrs[index as usize];
        index += 0x10; /* output index has AC bit set */
    } else {
        htbl = (*cinfo).dc_huff_tbl_ptrs[index as usize];
    }

    if htbl.is_null() {
        ERREXIT1!(cinfo, JERR_NO_HUFF_TABLE, index);
    }

    if (*htbl).sent_table == 0 {
        emit_marker(cinfo, M_DHT);

        length = 0;
        i = 1;
        while i <= 16 {
            length += (*htbl).bits[i as usize] as c_int;
            i += 1;
        }

        emit_2bytes(cinfo, length + 2 + 1 + 16);
        emit_byte(cinfo, index);

        i = 1;
        while i <= 16 {
            emit_byte(cinfo, (*htbl).bits[i as usize] as c_int);
            i += 1;
        }

        i = 0;
        while i < length {
            emit_byte(cinfo, (*htbl).huffval[i as usize] as c_int);
            i += 1;
        }

        (*htbl).sent_table = TRUE;
    }
}

/// Emit a DAC marker
/// Since the useful info is so small, we want to emit all the tables in
/// one DAC marker.  Therefore this routine does its own scan of the table.
unsafe fn emit_dac(_cinfo: j_compress_ptr) {
    /* C_ARITH_CODING_SUPPORTED is not defined: nothing to emit. */
}

/// Emit a DRI marker
unsafe fn emit_dri(cinfo: j_compress_ptr) {
    emit_marker(cinfo, M_DRI);

    emit_2bytes(cinfo, 4); /* fixed length */

    emit_2bytes(cinfo, (*cinfo).restart_interval as c_int);
}

/// Emit a SOF marker
unsafe fn emit_sof(cinfo: j_compress_ptr, code: JPEG_MARKER) {
    let mut ci: c_int;
    let mut compptr: *mut jpeg_component_info;

    emit_marker(cinfo, code);

    emit_2bytes(cinfo, 3 * (*cinfo).num_components + 2 + 5 + 1); /* length */

    /* Make sure image isn't bigger than SOF field can handle */
    if (*cinfo).image_height as std::ffi::c_long > 65535 || (*cinfo).image_width as std::ffi::c_long > 65535 {
        ERREXIT1!(cinfo, JERR_IMAGE_TOO_BIG, 65535 as c_uint);
    }

    emit_byte(cinfo, (*cinfo).data_precision);
    emit_2bytes(cinfo, (*cinfo).image_height as c_int);
    emit_2bytes(cinfo, (*cinfo).image_width as c_int);

    emit_byte(cinfo, (*cinfo).num_components);

    ci = 0;
    compptr = (*cinfo).comp_info;
    while ci < (*cinfo).num_components {
        emit_byte(cinfo, (*compptr).component_id);
        emit_byte(cinfo, ((*compptr).h_samp_factor << 4) + (*compptr).v_samp_factor);
        emit_byte(cinfo, (*compptr).quant_tbl_no);
        ci += 1;
        compptr = compptr.add(1);
    }
}

/// Emit a SOS marker
unsafe fn emit_sos(cinfo: j_compress_ptr) {
    let mut i: c_int;
    let mut td: c_int;
    let mut ta: c_int;
    let mut compptr: *mut jpeg_component_info;

    emit_marker(cinfo, M_SOS);

    emit_2bytes(cinfo, 2 * (*cinfo).comps_in_scan + 2 + 1 + 3); /* length */

    emit_byte(cinfo, (*cinfo).comps_in_scan);

    i = 0;
    while i < (*cinfo).comps_in_scan {
        compptr = (*cinfo).cur_comp_info[i as usize];
        emit_byte(cinfo, (*compptr).component_id);
        td = (*compptr).dc_tbl_no;
        ta = (*compptr).ac_tbl_no;
        if (*cinfo).progressive_mode != 0 {
            /* Progressive mode: only DC or only AC tables are used in one scan;
             * furthermore, Huffman coding of DC refinement uses no table at all.
             * We emit 0 for unused field(s); this is recommended by the P&M text
             * but does not seem to be specified in the standard.
             */
            if (*cinfo).Ss == 0 {
                ta = 0; /* DC scan */
                if (*cinfo).Ah != 0 && (*cinfo).arith_code == 0 {
                    td = 0; /* no DC table either */
                }
            } else {
                td = 0; /* AC scan */
            }
        }
        emit_byte(cinfo, (td << 4) + ta);
        i += 1;
    }

    emit_byte(cinfo, (*cinfo).Ss);
    emit_byte(cinfo, (*cinfo).Se);
    emit_byte(cinfo, ((*cinfo).Ah << 4) + (*cinfo).Al);
}

/// Emit a JFIF-compliant APP0 marker
unsafe fn emit_jfif_app0(cinfo: j_compress_ptr) {
    /*
     * Length of APP0 block       (2 bytes)
     * Block ID                   (4 bytes - ASCII "JFIF")
     * Zero byte                  (1 byte to terminate the ID string)
     * Version Major, Minor       (2 bytes - 0x01, 0x01)
     * Units                      (1 byte - 0x00 = none, 0x01 = inch, 0x02 = cm)
     * Xdpu                       (2 bytes - dots per unit horizontal)
     * Ydpu                       (2 bytes - dots per unit vertical)
     * Thumbnail X size           (1 byte)
     * Thumbnail Y size           (1 byte)
     */

    emit_marker(cinfo, M_APP0);

    emit_2bytes(cinfo, 2 + 4 + 1 + 2 + 1 + 2 + 2 + 1 + 1); /* length */

    emit_byte(cinfo, 0x4A); /* Identifier: ASCII "JFIF" */
    emit_byte(cinfo, 0x46);
    emit_byte(cinfo, 0x49);
    emit_byte(cinfo, 0x46);
    emit_byte(cinfo, 0);
    /* We currently emit version code 1.01 since we use no 1.02 features.
     * This may avoid complaints from some older decoders.
     */
    emit_byte(cinfo, 1); /* Major version */
    emit_byte(cinfo, 1); /* Minor version */
    emit_byte(cinfo, (*cinfo).density_unit as c_int); /* Pixel size information */
    emit_2bytes(cinfo, (*cinfo).X_density as c_int);
    emit_2bytes(cinfo, (*cinfo).Y_density as c_int);
    emit_byte(cinfo, 0); /* No thumbnail image */
    emit_byte(cinfo, 0);
}

/// Emit an Adobe APP14 marker
unsafe fn emit_adobe_app14(cinfo: j_compress_ptr) {
    /*
     * Length of APP14 block      (2 bytes)
     * Block ID                   (5 bytes - ASCII "Adobe")
     * Version Number             (2 bytes - currently 100)
     * Flags0                     (2 bytes - currently 0)
     * Flags1                     (2 bytes - currently 0)
     * Color transform            (1 byte)
     *
     * Although Adobe TN 5116 mentions Version = 101, all the Adobe files
     * now in circulation seem to use Version = 100, so that's what we write.
     *
     * We write the color transform byte as 1 if the JPEG color space is
     * YCbCr, 2 if it's YCCK, 0 otherwise.  Adobe's definition has to do with
     * whether the encoder performed a transformation, which is pretty useless.
     */

    emit_marker(cinfo, M_APP14);

    emit_2bytes(cinfo, 2 + 5 + 2 + 2 + 2 + 1); /* length */

    emit_byte(cinfo, 0x41); /* Identifier: ASCII "Adobe" */
    emit_byte(cinfo, 0x64);
    emit_byte(cinfo, 0x6F);
    emit_byte(cinfo, 0x62);
    emit_byte(cinfo, 0x65);
    emit_2bytes(cinfo, 100); /* Version */
    emit_2bytes(cinfo, 0); /* Flags0 */
    emit_2bytes(cinfo, 0); /* Flags1 */
    match (*cinfo).jpeg_color_space {
        JCS_YCbCr => {
            emit_byte(cinfo, 1); /* Color transform = 1 */
        }
        JCS_YCCK => {
            emit_byte(cinfo, 2); /* Color transform = 2 */
        }
        _ => {
            emit_byte(cinfo, 0); /* Color transform = 0 */
        }
    }
}

/// This routine is exported for possible use by applications.
/// The intended use is to emit COM or APPn markers after calling
/// jpeg_start_compress() and before the first jpeg_write_scanlines() call
/// (hence, after write_file_header but before write_frame_header).
/// Other uses are not guaranteed to produce desirable results.
unsafe extern "C" fn write_any_marker(
    cinfo: j_compress_ptr,
    marker: c_int,
    mut dataptr: *const JOCTET,
    mut datalen: c_uint,
) {
    if datalen <= 65533 as c_uint {
        /* safety check */
        emit_marker(cinfo, marker as JPEG_MARKER);

        emit_2bytes(cinfo, datalen.wrapping_add(2) as c_int); /* total length */

        loop {
            let d = datalen;
            datalen = datalen.wrapping_sub(1);
            if d == 0 {
                break;
            }
            emit_byte(cinfo, *dataptr as c_int);
            dataptr = dataptr.add(1);
        }
    }
}

/// Write datastream header.
/// This consists of an SOI and optional APPn markers.
/// We recommend use of the JFIF marker, but not the Adobe marker,
/// when using YCbCr or grayscale data.  The JFIF marker should NOT
/// be used for any other JPEG colorspace.  The Adobe marker is helpful
/// to distinguish RGB, CMYK, and YCCK colorspaces.
/// Note that an application can write additional header markers after
/// jpeg_start_compress returns.
unsafe extern "C" fn write_file_header(cinfo: j_compress_ptr) {
    emit_marker(cinfo, M_SOI); /* first the SOI */

    if (*cinfo).write_JFIF_header != 0 {
        /* next an optional JFIF APP0 */
        emit_jfif_app0(cinfo);
    }
    if (*cinfo).write_Adobe_marker != 0 {
        /* next an optional Adobe APP14 */
        emit_adobe_app14(cinfo);
    }
}

/// Write frame header.
/// This consists of DQT and SOFn markers.
/// Note that we do not emit the SOF until we have emitted the DQT(s).
/// This avoids compatibility problems with incorrect implementations that
/// try to error-check the quant table numbers as soon as they see the SOF.
unsafe extern "C" fn write_frame_header(cinfo: j_compress_ptr) {
    let mut ci: c_int;
    let mut prec: c_int;
    let mut is_baseline: boolean;
    let mut compptr: *mut jpeg_component_info;

    /* Emit DQT for each quantization table.
     * Note that emit_dqt() suppresses any duplicate tables.
     */
    prec = 0;
    ci = 0;
    compptr = (*cinfo).comp_info;
    while ci < (*cinfo).num_components {
        prec += emit_dqt(cinfo, (*compptr).quant_tbl_no);
        ci += 1;
        compptr = compptr.add(1);
    }
    /* now prec is nonzero iff there are any 16-bit quant tables. */

    /* Check for a non-baseline specification.
     * Note we assume that Huffman table numbers won't be changed later.
     */
    if (*cinfo).arith_code != 0 || (*cinfo).progressive_mode != 0 || (*cinfo).data_precision != 8 {
        is_baseline = FALSE;
    } else {
        is_baseline = TRUE;
        ci = 0;
        compptr = (*cinfo).comp_info;
        while ci < (*cinfo).num_components {
            if (*compptr).dc_tbl_no > 1 || (*compptr).ac_tbl_no > 1 {
                is_baseline = FALSE;
            }
            ci += 1;
            compptr = compptr.add(1);
        }
        if prec != 0 && is_baseline != 0 {
            is_baseline = FALSE;
            /* If it's baseline except for quantizer size, warn the user */
            TRACEMS!(cinfo, 0, JTRC_16BIT_TABLES);
        }
    }

    /* Emit the proper SOF marker */
    if (*cinfo).arith_code != 0 {
        emit_sof(cinfo, M_SOF9); /* SOF code for arithmetic coding */
    } else if (*cinfo).progressive_mode != 0 {
        emit_sof(cinfo, M_SOF2); /* SOF code for progressive Huffman */
    } else if is_baseline != 0 {
        emit_sof(cinfo, M_SOF0); /* SOF code for baseline implementation */
    } else {
        emit_sof(cinfo, M_SOF1); /* SOF code for non-baseline Huffman file */
    }
}

/// Write scan header.
/// This consists of DHT or DAC markers, optional DRI, and SOS.
/// Compressed data will be written following the SOS.
unsafe extern "C" fn write_scan_header(cinfo: j_compress_ptr) {
    let mut i: c_int;
    let mut compptr: *mut jpeg_component_info;

    if (*cinfo).arith_code != 0 {
        /* Emit arith conditioning info.  We may have some duplication
         * if the file has multiple scans, but it's so small it's hardly
         * worth worrying about.
         */
        emit_dac(cinfo);
    } else {
        /* Emit Huffman tables.
         * Note that emit_dht() suppresses any duplicate tables.
         */
        i = 0;
        while i < (*cinfo).comps_in_scan {
            compptr = (*cinfo).cur_comp_info[i as usize];
            if (*cinfo).progressive_mode != 0 {
                /* Progressive mode: only DC or only AC tables are used in one scan */
                if (*cinfo).Ss == 0 {
                    if (*cinfo).Ah == 0 {
                        /* DC needs no table for refinement scan */
                        emit_dht(cinfo, (*compptr).dc_tbl_no, FALSE);
                    }
                } else {
                    emit_dht(cinfo, (*compptr).ac_tbl_no, TRUE);
                }
            } else {
                /* Sequential mode: need both DC and AC tables */
                emit_dht(cinfo, (*compptr).dc_tbl_no, FALSE);
                emit_dht(cinfo, (*compptr).ac_tbl_no, TRUE);
            }
            i += 1;
        }
    }

    /* Emit DRI if required --- note that DRI value could change for each scan.
     * If it doesn't, a tiny amount of space is wasted in multiple-scan files.
     * We assume DRI will never be nonzero for one scan and zero for a later one.
     */
    if (*cinfo).restart_interval != 0 {
        emit_dri(cinfo);
    }

    emit_sos(cinfo);
}

/// Write datastream trailer.
unsafe extern "C" fn write_file_trailer(cinfo: j_compress_ptr) {
    emit_marker(cinfo, M_EOI);
}

/// Write an abbreviated table-specification datastream.
/// This consists of SOI, DQT and DHT tables, and EOI.
/// Any table that is defined and not marked sent_table = TRUE will be
/// emitted.  Note that all tables will be marked sent_table = TRUE at exit.
unsafe extern "C" fn write_tables_only(cinfo: j_compress_ptr) {
    let mut i: c_int;

    emit_marker(cinfo, M_SOI);

    i = 0;
    while i < NUM_QUANT_TBLS {
        if !(*cinfo).quant_tbl_ptrs[i as usize].is_null() {
            let _ = emit_dqt(cinfo, i);
        }
        i += 1;
    }

    if (*cinfo).arith_code == 0 {
        i = 0;
        while i < NUM_HUFF_TBLS {
            if !(*cinfo).dc_huff_tbl_ptrs[i as usize].is_null() {
                emit_dht(cinfo, i, FALSE);
            }
            if !(*cinfo).ac_huff_tbl_ptrs[i as usize].is_null() {
                emit_dht(cinfo, i, TRUE);
            }
            i += 1;
        }
    }

    emit_marker(cinfo, M_EOI);
}

/// Initialize the marker writer module.
#[no_mangle]
pub unsafe extern "C" fn jinit_marker_writer(cinfo: j_compress_ptr) {
    /* Create the subobject */
    (*cinfo).marker = ((*(*cinfo).mem).alloc_small.unwrap())(
        cinfo as j_common_ptr,
        JPOOL_IMAGE,
        SIZEOF::<jpeg_marker_writer>(),
    ) as *mut jpeg_marker_writer;
    /* Initialize method pointers */
    (*(*cinfo).marker).write_any_marker = Some(write_any_marker);
    (*(*cinfo).marker).write_file_header = Some(write_file_header);
    (*(*cinfo).marker).write_frame_header = Some(write_frame_header);
    (*(*cinfo).marker).write_scan_header = Some(write_scan_header);
    (*(*cinfo).marker).write_file_trailer = Some(write_file_trailer);
    (*(*cinfo).marker).write_tables_only = Some(write_tables_only);
}

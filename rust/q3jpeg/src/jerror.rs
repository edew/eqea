//! jerror.c: the standard error manager. Messages go to the renderer:
//! error_exit ends in `ri.Error(ERR_FATAL, "%s\n", msg)` (which does not
//! return) and output_message in `ri.Printf(PRINT_ALL, "%s\n", msg)`.
//! format_message formats with the C library's sprintf, as the C does.
//!
//! Copyright (C) 1991-1995, Thomas G. Lane. This file is part of the
//! Independent JPEG Group's software; see README.IJG.

use std::ffi::{c_char, c_int};

use crate::*;

/// A message table entry (the table is `const char * const []` in C)
#[repr(transparent)]
pub struct SyncPtr(pub *const c_char);
unsafe impl Sync for SyncPtr {}

/// The message string table: jerror.h's JMESSAGE list, then NULL
pub static jpeg_std_message_table: [SyncPtr; JMSG_LASTMSGCODE as usize + 1] = [
    /* JMSG_NOMESSAGE */ SyncPtr(c"Bogus message code %d".as_ptr()),
    /* JERR_ARITH_NOTIMPL */ SyncPtr(c"Sorry, there are legal restrictions on arithmetic coding".as_ptr()),
    /* JERR_BAD_ALIGN_TYPE */ SyncPtr(c"ALIGN_TYPE is wrong, please fix".as_ptr()),
    /* JERR_BAD_ALLOC_CHUNK */ SyncPtr(c"MAX_ALLOC_CHUNK is wrong, please fix".as_ptr()),
    /* JERR_BAD_BUFFER_MODE */ SyncPtr(c"Bogus buffer control mode".as_ptr()),
    /* JERR_BAD_COMPONENT_ID */ SyncPtr(c"Invalid component ID %d in SOS".as_ptr()),
    /* JERR_BAD_DCTSIZE */ SyncPtr(c"IDCT output block size %d not supported".as_ptr()),
    /* JERR_BAD_IN_COLORSPACE */ SyncPtr(c"Bogus input colorspace".as_ptr()),
    /* JERR_BAD_J_COLORSPACE */ SyncPtr(c"Bogus JPEG colorspace".as_ptr()),
    /* JERR_BAD_LENGTH */ SyncPtr(c"Bogus marker length".as_ptr()),
    /* JERR_BAD_MCU_SIZE */ SyncPtr(c"Sampling factors too large for interleaved scan".as_ptr()),
    /* JERR_BAD_POOL_ID */ SyncPtr(c"Invalid memory pool code %d".as_ptr()),
    /* JERR_BAD_PRECISION */ SyncPtr(c"Unsupported JPEG data precision %d".as_ptr()),
    /* JERR_BAD_PROGRESSION */ SyncPtr(c"Invalid progressive parameters Ss=%d Se=%d Ah=%d Al=%d".as_ptr()),
    /* JERR_BAD_PROG_SCRIPT */ SyncPtr(c"Invalid progressive parameters at scan script entry %d".as_ptr()),
    /* JERR_BAD_SAMPLING */ SyncPtr(c"Bogus sampling factors".as_ptr()),
    /* JERR_BAD_SCAN_SCRIPT */ SyncPtr(c"Invalid scan script at entry %d".as_ptr()),
    /* JERR_BAD_STATE */ SyncPtr(c"Improper call to JPEG library in state %d".as_ptr()),
    /* JERR_BAD_VIRTUAL_ACCESS */ SyncPtr(c"Bogus virtual array access".as_ptr()),
    /* JERR_BUFFER_SIZE */ SyncPtr(c"Buffer passed to JPEG library is too small".as_ptr()),
    /* JERR_CANT_SUSPEND */ SyncPtr(c"Suspension not allowed here".as_ptr()),
    /* JERR_CCIR601_NOTIMPL */ SyncPtr(c"CCIR601 sampling not implemented yet".as_ptr()),
    /* JERR_COMPONENT_COUNT */ SyncPtr(c"Too many color components: %d, max %d".as_ptr()),
    /* JERR_CONVERSION_NOTIMPL */ SyncPtr(c"Unsupported color conversion request".as_ptr()),
    /* JERR_DAC_INDEX */ SyncPtr(c"Bogus DAC index %d".as_ptr()),
    /* JERR_DAC_VALUE */ SyncPtr(c"Bogus DAC value 0x%x".as_ptr()),
    /* JERR_DHT_COUNTS */ SyncPtr(c"Bogus DHT counts".as_ptr()),
    /* JERR_DHT_INDEX */ SyncPtr(c"Bogus DHT index %d".as_ptr()),
    /* JERR_DQT_INDEX */ SyncPtr(c"Bogus DQT index %d".as_ptr()),
    /* JERR_EMPTY_IMAGE */ SyncPtr(c"Empty JPEG image (DNL not supported)".as_ptr()),
    /* JERR_EMS_READ */ SyncPtr(c"Read from EMS failed".as_ptr()),
    /* JERR_EMS_WRITE */ SyncPtr(c"Write to EMS failed".as_ptr()),
    /* JERR_EOI_EXPECTED */ SyncPtr(c"Didn't expect more than one scan".as_ptr()),
    /* JERR_FILE_READ */ SyncPtr(c"Input file read error".as_ptr()),
    /* JERR_FILE_WRITE */ SyncPtr(c"Output file write error --- out of disk space?".as_ptr()),
    /* JERR_FRACT_SAMPLE_NOTIMPL */ SyncPtr(c"Fractional sampling not implemented yet".as_ptr()),
    /* JERR_HUFF_CLEN_OVERFLOW */ SyncPtr(c"Huffman code size table overflow".as_ptr()),
    /* JERR_HUFF_MISSING_CODE */ SyncPtr(c"Missing Huffman code table entry".as_ptr()),
    /* JERR_IMAGE_TOO_BIG */ SyncPtr(c"Maximum supported image dimension is %u pixels".as_ptr()),
    /* JERR_INPUT_EMPTY */ SyncPtr(c"Empty input file".as_ptr()),
    /* JERR_INPUT_EOF */ SyncPtr(c"Premature end of input file".as_ptr()),
    /* JERR_MISMATCHED_QUANT_TABLE */ SyncPtr(c"Cannot transcode due to multiple use of quantization table %d".as_ptr()),
    /* JERR_MISSING_DATA */ SyncPtr(c"Scan script does not transmit all data".as_ptr()),
    /* JERR_MODE_CHANGE */ SyncPtr(c"Invalid color quantization mode change".as_ptr()),
    /* JERR_NOTIMPL */ SyncPtr(c"Not implemented yet".as_ptr()),
    /* JERR_NOT_COMPILED */ SyncPtr(c"Requested feature was omitted at compile time".as_ptr()),
    /* JERR_NO_BACKING_STORE */ SyncPtr(c"Backing store not supported".as_ptr()),
    /* JERR_NO_HUFF_TABLE */ SyncPtr(c"Huffman table 0x%02x was not defined".as_ptr()),
    /* JERR_NO_IMAGE */ SyncPtr(c"JPEG datastream contains no image".as_ptr()),
    /* JERR_NO_QUANT_TABLE */ SyncPtr(c"Quantization table 0x%02x was not defined".as_ptr()),
    /* JERR_NO_SOI */ SyncPtr(c"Not a JPEG file: starts with 0x%02x 0x%02x".as_ptr()),
    /* JERR_OUT_OF_MEMORY */ SyncPtr(c"Insufficient memory (case %d)".as_ptr()),
    /* JERR_QUANT_COMPONENTS */ SyncPtr(c"Cannot quantize more than %d color components".as_ptr()),
    /* JERR_QUANT_FEW_COLORS */ SyncPtr(c"Cannot quantize to fewer than %d colors".as_ptr()),
    /* JERR_QUANT_MANY_COLORS */ SyncPtr(c"Cannot quantize to more than %d colors".as_ptr()),
    /* JERR_SOF_DUPLICATE */ SyncPtr(c"Invalid JPEG file structure: two SOF markers".as_ptr()),
    /* JERR_SOF_NO_SOS */ SyncPtr(c"Invalid JPEG file structure: missing SOS marker".as_ptr()),
    /* JERR_SOF_UNSUPPORTED */ SyncPtr(c"Unsupported JPEG process: SOF type 0x%02x".as_ptr()),
    /* JERR_SOI_DUPLICATE */ SyncPtr(c"Invalid JPEG file structure: two SOI markers".as_ptr()),
    /* JERR_SOS_NO_SOF */ SyncPtr(c"Invalid JPEG file structure: SOS before SOF".as_ptr()),
    /* JERR_TFILE_CREATE */ SyncPtr(c"Failed to create temporary file %s".as_ptr()),
    /* JERR_TFILE_READ */ SyncPtr(c"Read failed on temporary file".as_ptr()),
    /* JERR_TFILE_SEEK */ SyncPtr(c"Seek failed on temporary file".as_ptr()),
    /* JERR_TFILE_WRITE */ SyncPtr(c"Write failed on temporary file --- out of disk space?".as_ptr()),
    /* JERR_TOO_LITTLE_DATA */ SyncPtr(c"Application transferred too few scanlines".as_ptr()),
    /* JERR_UNKNOWN_MARKER */ SyncPtr(c"Unsupported marker type 0x%02x".as_ptr()),
    /* JERR_VIRTUAL_BUG */ SyncPtr(c"Virtual array controller messed up".as_ptr()),
    /* JERR_WIDTH_OVERFLOW */ SyncPtr(c"Image too wide for this implementation".as_ptr()),
    /* JERR_XMS_READ */ SyncPtr(c"Read from XMS failed".as_ptr()),
    /* JERR_XMS_WRITE */ SyncPtr(c"Write to XMS failed".as_ptr()),
    /* JMSG_COPYRIGHT */ SyncPtr(c"Copyright (C) 1995, Thomas G. Lane".as_ptr()),
    /* JMSG_VERSION */ SyncPtr(c"6  2-Aug-95".as_ptr()),
    /* JTRC_16BIT_TABLES */ SyncPtr(c"Caution: quantization tables are too coarse for baseline JPEG".as_ptr()),
    /* JTRC_ADOBE */ SyncPtr(c"Adobe APP14 marker: version %d, flags 0x%04x 0x%04x, transform %d".as_ptr()),
    /* JTRC_APP0 */ SyncPtr(c"Unknown APP0 marker (not JFIF), length %u".as_ptr()),
    /* JTRC_APP14 */ SyncPtr(c"Unknown APP14 marker (not Adobe), length %u".as_ptr()),
    /* JTRC_DAC */ SyncPtr(c"Define Arithmetic Table 0x%02x: 0x%02x".as_ptr()),
    /* JTRC_DHT */ SyncPtr(c"Define Huffman Table 0x%02x".as_ptr()),
    /* JTRC_DQT */ SyncPtr(c"Define Quantization Table %d  precision %d".as_ptr()),
    /* JTRC_DRI */ SyncPtr(c"Define Restart Interval %u".as_ptr()),
    /* JTRC_EMS_CLOSE */ SyncPtr(c"Freed EMS handle %u".as_ptr()),
    /* JTRC_EMS_OPEN */ SyncPtr(c"Obtained EMS handle %u".as_ptr()),
    /* JTRC_EOI */ SyncPtr(c"End Of Image".as_ptr()),
    /* JTRC_HUFFBITS */ SyncPtr(c"        %3d %3d %3d %3d %3d %3d %3d %3d".as_ptr()),
    /* JTRC_JFIF */ SyncPtr(c"JFIF APP0 marker, density %dx%d  %d".as_ptr()),
    /* JTRC_JFIF_BADTHUMBNAILSIZE */ SyncPtr(c"Warning: thumbnail image size does not match data length %u".as_ptr()),
    /* JTRC_JFIF_MINOR */ SyncPtr(c"Unknown JFIF minor revision number %d.%02d".as_ptr()),
    /* JTRC_JFIF_THUMBNAIL */ SyncPtr(c"    with %d x %d thumbnail image".as_ptr()),
    /* JTRC_MISC_MARKER */ SyncPtr(c"Skipping marker 0x%02x, length %u".as_ptr()),
    /* JTRC_PARMLESS_MARKER */ SyncPtr(c"Unexpected marker 0x%02x".as_ptr()),
    /* JTRC_QUANTVALS */ SyncPtr(c"        %4u %4u %4u %4u %4u %4u %4u %4u".as_ptr()),
    /* JTRC_QUANT_3_NCOLORS */ SyncPtr(c"Quantizing to %d = %d*%d*%d colors".as_ptr()),
    /* JTRC_QUANT_NCOLORS */ SyncPtr(c"Quantizing to %d colors".as_ptr()),
    /* JTRC_QUANT_SELECTED */ SyncPtr(c"Selected %d colors for quantization".as_ptr()),
    /* JTRC_RECOVERY_ACTION */ SyncPtr(c"At marker 0x%02x, recovery action %d".as_ptr()),
    /* JTRC_RST */ SyncPtr(c"RST%d".as_ptr()),
    /* JTRC_SMOOTH_NOTIMPL */ SyncPtr(c"Smoothing not supported with nonstandard sampling ratios".as_ptr()),
    /* JTRC_SOF */ SyncPtr(c"Start Of Frame 0x%02x: width=%u, height=%u, components=%d".as_ptr()),
    /* JTRC_SOF_COMPONENT */ SyncPtr(c"    Component %d: %dhx%dv q=%d".as_ptr()),
    /* JTRC_SOI */ SyncPtr(c"Start of Image".as_ptr()),
    /* JTRC_SOS */ SyncPtr(c"Start Of Scan: %d components".as_ptr()),
    /* JTRC_SOS_COMPONENT */ SyncPtr(c"    Component %d: dc=%d ac=%d".as_ptr()),
    /* JTRC_SOS_PARAMS */ SyncPtr(c"  Ss=%d, Se=%d, Ah=%d, Al=%d".as_ptr()),
    /* JTRC_TFILE_CLOSE */ SyncPtr(c"Closed temporary file %s".as_ptr()),
    /* JTRC_TFILE_OPEN */ SyncPtr(c"Opened temporary file %s".as_ptr()),
    /* JTRC_UNKNOWN_IDS */ SyncPtr(c"Unrecognized component IDs %d %d %d, assuming YCbCr".as_ptr()),
    /* JTRC_XMS_CLOSE */ SyncPtr(c"Freed XMS handle %u".as_ptr()),
    /* JTRC_XMS_OPEN */ SyncPtr(c"Obtained XMS handle %u".as_ptr()),
    /* JWRN_ADOBE_XFORM */ SyncPtr(c"Unknown Adobe color transform code %d".as_ptr()),
    /* JWRN_BOGUS_PROGRESSION */ SyncPtr(c"Inconsistent progression sequence for component %d coefficient %d".as_ptr()),
    /* JWRN_EXTRANEOUS_DATA */ SyncPtr(c"Corrupt JPEG data: %u extraneous bytes before marker 0x%02x".as_ptr()),
    /* JWRN_HIT_MARKER */ SyncPtr(c"Corrupt JPEG data: premature end of data segment".as_ptr()),
    /* JWRN_HUFF_BAD_CODE */ SyncPtr(c"Corrupt JPEG data: bad Huffman code".as_ptr()),
    /* JWRN_JFIF_MAJOR */ SyncPtr(c"Warning: unknown JFIF revision number %d.%02d".as_ptr()),
    /* JWRN_JPEG_EOF */ SyncPtr(c"Premature end of JPEG file".as_ptr()),
    /* JWRN_MUST_RESYNC */ SyncPtr(c"Corrupt JPEG data: found marker 0x%02x instead of RST%d".as_ptr()),
    /* JWRN_NOT_SEQUENTIAL */ SyncPtr(c"Invalid SOS parameters for sequential JPEG".as_ptr()),
    /* JWRN_TOO_MUCH_DATA */ SyncPtr(c"Application transferred too many scanlines".as_ptr()),
    SyncPtr(std::ptr::null()),
];

/// Error exit handler: must not return to caller.
unsafe extern "C" fn error_exit(cinfo: j_common_ptr) {
    let mut buffer: [c_char; JMSG_LENGTH_MAX as usize] = [0; JMSG_LENGTH_MAX as usize];

    /* Create the message */
    ((*(*cinfo).err).format_message.unwrap())(cinfo, buffer.as_mut_ptr());

    /* Let the memory manager delete any temp files before we die */
    crate::jcomapi::jpeg_destroy(cinfo);

    // ri.Error takes the message formatted (into the engine's MAXPRINTMSG)
    let mut msg = [0 as c_char; 4096];
    libc::snprintf(msg.as_mut_ptr(), msg.len(), c"%s\n".as_ptr(), buffer.as_ptr());
    (ri.Error.unwrap())(ERR_FATAL, msg.as_ptr());
}

/// Actual output of an error or trace message.
unsafe extern "C" fn output_message(cinfo: j_common_ptr) {
    let mut buffer: [c_char; JMSG_LENGTH_MAX as usize] = [0; JMSG_LENGTH_MAX as usize];

    /* Create the message */
    ((*(*cinfo).err).format_message.unwrap())(cinfo, buffer.as_mut_ptr());

    /* Send it to stderr, adding a newline */
    // ri.Printf takes the message formatted (into the engine's MAXPRINTMSG)
    let mut msg = [0 as c_char; 4096];
    libc::snprintf(msg.as_mut_ptr(), msg.len(), c"%s\n".as_ptr(), buffer.as_ptr());
    (ri.Printf.unwrap())(PRINT_ALL, msg.as_ptr());
}

/// Decide whether to emit a trace or warning message.
unsafe extern "C" fn emit_message(cinfo: j_common_ptr, msg_level: c_int) {
    let err = (*cinfo).err;

    if msg_level < 0 {
        /* It's a warning message.  Since corrupt files may generate many warnings,
         * the policy implemented here is to show only the first warning,
         * unless trace_level >= 3.
         */
        if (*err).num_warnings == 0 || (*err).trace_level >= 3 {
            ((*err).output_message.unwrap())(cinfo);
        }
        /* Always count warnings in num_warnings. */
        (*err).num_warnings = (*err).num_warnings.wrapping_add(1);
    } else {
        /* It's a trace message.  Show it if trace_level >= msg_level. */
        if (*err).trace_level >= msg_level {
            ((*err).output_message.unwrap())(cinfo);
        }
    }
}

/// Format a message string for the most recent JPEG error or message.
/// The message is stored into buffer, which should be at least
/// JMSG_LENGTH_MAX characters.
unsafe extern "C" fn format_message(cinfo: j_common_ptr, buffer: *mut c_char) {
    let err = (*cinfo).err;
    let msg_code = (*err).msg_code;
    let mut msgtext: *const c_char = std::ptr::null();
    let mut msgptr: *const c_char;
    let mut ch: c_char;
    let mut isstring: boolean;

    /* Look up message string in proper table */
    if msg_code > 0 && msg_code <= (*err).last_jpeg_message {
        msgtext = *(*err).jpeg_message_table.offset(msg_code as isize);
    } else if !(*err).addon_message_table.is_null()
        && msg_code >= (*err).first_addon_message
        && msg_code <= (*err).last_addon_message
    {
        msgtext = *(*err)
            .addon_message_table
            .offset((msg_code - (*err).first_addon_message) as isize);
    }

    /* Defend against bogus message number */
    if msgtext.is_null() {
        (*err).msg_parm.i[0] = msg_code;
        msgtext = *(*err).jpeg_message_table.offset(0);
    }

    /* Check for string parameter, as indicated by %s in the message text */
    isstring = FALSE;
    msgptr = msgtext;
    loop {
        ch = *msgptr;
        msgptr = msgptr.add(1);
        if ch == 0 {
            break;
        }
        if ch == b'%' as c_char {
            if *msgptr == b's' as c_char {
                isstring = TRUE;
            }
            break;
        }
    }

    /* Format the message into the passed buffer */
    if isstring != 0 {
        libc::sprintf(buffer, msgtext, (*err).msg_parm.s.as_ptr());
    } else {
        let i = (*err).msg_parm.i;
        libc::sprintf(buffer, msgtext, i[0], i[1], i[2], i[3], i[4], i[5], i[6], i[7]);
    }
}

/// Reset error state variables at start of a new image.
unsafe extern "C" fn reset_error_mgr(cinfo: j_common_ptr) {
    (*(*cinfo).err).num_warnings = 0;
    /* trace_level is not reset since it is an application-supplied parameter */
    (*(*cinfo).err).msg_code = 0; /* may be useful as a flag for "no error" */
}

/// Fill in the standard error-handling methods in a jpeg_error_mgr object.
pub unsafe extern "C" fn jpeg_std_error(err: *mut jpeg_error_mgr) -> *mut jpeg_error_mgr {
    (*err).error_exit = Some(error_exit);
    (*err).emit_message = Some(emit_message);
    (*err).output_message = Some(output_message);
    (*err).format_message = Some(format_message);
    (*err).reset_error_mgr = Some(reset_error_mgr);

    (*err).trace_level = 0; /* default = no tracing */
    (*err).num_warnings = 0; /* no warnings emitted yet */
    (*err).msg_code = 0; /* may be useful as a flag for "no error" */

    /* Initialize message table pointers */
    (*err).jpeg_message_table = jpeg_std_message_table.as_ptr() as *const *const c_char;
    (*err).last_jpeg_message = JMSG_LASTMSGCODE as c_int - 1;

    (*err).addon_message_table = std::ptr::null();
    (*err).first_addon_message = 0; /* for safety */
    (*err).last_addon_message = 0;

    err
}

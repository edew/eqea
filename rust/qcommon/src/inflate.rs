//! The raw-deflate inflate unzip needs, on miniz_oxide. unzip.c embeds
//! zlib 1.1.3's inflate and calls it through a z_stream; this keeps that
//! interface (inflateInit2 with negative window bits, inflate with
//! Z_SYNC_FLUSH, inflateEnd) so unzip's reading loop is unchanged.
//!
//! On a valid stream the bytes out are zlib's. On a broken one both stop
//! with an error, but not necessarily after the same bytes or with the
//! same code. The state lives on the Rust heap, not in the zone as zlib's
//! did through Z_Malloc.

use std::ffi::c_int;
use std::ptr::null_mut;

use miniz_oxide::inflate::stream::InflateState;
use miniz_oxide::{DataFormat, MZError, MZFlush, MZStatus};

use crate::sys::{internal_state, z_stream};

pub const Z_OK: c_int = 0;
pub const Z_STREAM_END: c_int = 1;
pub const Z_STREAM_ERROR: c_int = -2;
pub const Z_DATA_ERROR: c_int = -3;
pub const Z_BUF_ERROR: c_int = -5;
pub const Z_SYNC_FLUSH: c_int = 2;
pub const MAX_WBITS: c_int = 15;

/// inflateInit2: w is the window size in bits, negative for raw deflate,
/// the only kind unzip opens.
pub unsafe fn inflate_init2(z: *mut z_stream, w: c_int) -> c_int {
    if z.is_null() || !(-15..=-8).contains(&w) {
        return Z_STREAM_ERROR;
    }
    (*z).msg = null_mut();
    (*z).total_in = 0;
    (*z).total_out = 0;
    (*z).state = Box::into_raw(InflateState::new_boxed(DataFormat::Raw)) as *mut internal_state;
    Z_OK
}

/// inflate: decompresses as much as the input and output allow.
pub unsafe fn inflate(z: *mut z_stream, _flush: c_int) -> c_int {
    if z.is_null() || (*z).state.is_null() {
        return Z_STREAM_ERROR;
    }
    let st = &mut *((*z).state as *mut InflateState);
    let input: &[u8] = if (*z).avail_in == 0 {
        &[]
    } else {
        std::slice::from_raw_parts((*z).next_in, (*z).avail_in as usize)
    };
    let output: &mut [u8] = if (*z).avail_out == 0 {
        &mut []
    } else {
        std::slice::from_raw_parts_mut((*z).next_out, (*z).avail_out as usize)
    };
    let r = miniz_oxide::inflate::stream::inflate(st, input, output, MZFlush::Sync);
    (*z).next_in = (*z).next_in.wrapping_add(r.bytes_consumed);
    (*z).avail_in -= r.bytes_consumed as u32;
    (*z).total_in = (*z).total_in.wrapping_add(r.bytes_consumed as _);
    (*z).next_out = (*z).next_out.wrapping_add(r.bytes_written);
    (*z).avail_out -= r.bytes_written as u32;
    (*z).total_out = (*z).total_out.wrapping_add(r.bytes_written as _);
    match r.status {
        Ok(MZStatus::Ok) => Z_OK,
        Ok(MZStatus::StreamEnd) => Z_STREAM_END,
        Ok(MZStatus::NeedDict) | Err(MZError::Data) => Z_DATA_ERROR,
        Err(MZError::Buf) => Z_BUF_ERROR,
        Err(_) => Z_STREAM_ERROR,
    }
}

/// inflateEnd: frees the state.
pub unsafe fn inflate_end(z: *mut z_stream) -> c_int {
    if z.is_null() || (*z).state.is_null() {
        return Z_STREAM_ERROR;
    }
    drop(Box::from_raw((*z).state as *mut InflateState));
    (*z).state = null_mut();
    Z_OK
}

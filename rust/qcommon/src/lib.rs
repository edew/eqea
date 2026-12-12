//! Quake III Arena's qcommon, ported from C one file at a time. Each module
//! replaces one C file and keeps its functions' names.
//!
//! Part of the GPL Quake III Arena source port: GNU General Public License,
//! version 2 or later. The C it replaces is Copyright (C) 1999-2005 Id
//! Software, Inc.

// the C's names, kept
#![forbid(unsafe_code)]
#![deny(unused_must_use)]
#![allow(non_snake_case, non_upper_case_globals)]

// q3shared's va!, com_printf!, com_error! ...
#[macro_use]
extern crate q3shared;

/// files.c's `FS_Printf(h, fmt, ...)`
#[macro_export]
macro_rules! fs_printf {
    ($h:expr, $($t:tt)*) => {
        $crate::files::fs_printf_fmt($h, q3shared::cfmt!($($t)*))
    };
}

/// net_chan.c's `NET_OutOfBandPrint(sock, adr, fmt, ...)`
#[macro_export]
macro_rules! net_out_of_band_print {
    ($sock:expr, $adr:expr, $($t:tt)*) => {
        $crate::net_chan::net_out_of_band_print_fmt($sock, $adr, q3shared::cfmt!($($t)*))
    };
}

pub mod cm;
pub mod cmd;
pub mod common;
pub mod cvar;
pub mod files;
pub mod host;
pub mod huffman;
pub mod journal;
pub mod md4;
pub mod msg;
pub mod net_chan;
pub mod raising;
pub mod sys;
pub mod vm;
pub mod vm_interpreted;
pub mod vm_marshal;
pub mod zip;

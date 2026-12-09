//! The quake3 executable: the client (SDL3 window, input and sound, the
//! Vulkan renderer). main() is unix_main.c's, the #[no_mangle] one in this
//! package's library (q3platform's sys_main), as in the C build, so the bin
//! has no Rust main: C's runtime calls it, and Rust's std is not set up by
//! lang_start (SIGPIPE stays as the C had it).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![no_main]

use q3client as _;

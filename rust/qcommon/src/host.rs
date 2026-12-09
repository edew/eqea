//! What qcommon calls upward: q3host's traits and accessors, re-exported.
//! The executable installs its host before Com_Init (q3host::install).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

pub use q3host::{
    client, devices, install, installed, is_dedicated, platform, renderer, server, Client, Devices, DrawPoly, Host,
    Platform, Renderer, Server, SyscallFn, VmMainFn,
};

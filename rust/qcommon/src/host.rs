//! What qcommon calls upward: q3host's traits and accessors, re-exported.
//! The executable installs its host before Com_Init (q3host::install).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

pub use q3host::{
    client, devices, install, install_modules, installed, is_dedicated, native_module, platform, renderer, server,
    Client, Devices, DllEntryFn, DrawPoly, Host, ModuleEntry, ModuleImports, ModuleMainFn, NativeModule, Platform,
    Renderer, Server, SyscallFn, MAX_VMSYSCALL_ARGS,
};

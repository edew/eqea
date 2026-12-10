//! The quake3 executable: the client (SDL3 window, input and sound, the Vulkan renderer).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

fn main() {
    std::process::exit(q3client::run())
}

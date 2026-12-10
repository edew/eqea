//! The q3ded executable: the dedicated server.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

fn main() {
    std::process::exit(q3server::run())
}

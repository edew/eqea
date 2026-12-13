//! Small safe primitives the crates share (`#![forbid(unsafe_code)]`):
//!
//! - [`global`]: a subsystem's state in a thread-local cell (`Global`,
//!   entered once at an engine entry point) and the module's import slot
//!   (`Slot`).
//! - [`engine`]: the engine as a value, lent to the thread that runs it.
//! - [`cvar`]: a registered cvar's table (atomics).
//! - [`local`]: per-thread counters and flags with `Atomic*`'s methods.
//! - [`dump`]: a state as `path = value` lines and the per-frame change stream of them.
//! - [`libc`]: glibc's `rand`, `atof`, `atoi`, `ctime` and `localtime` ([`tz`]) in
//!   safe Rust, and `raise` as an abort.
//! - [`libm`]: pinned `sin`, `cos`, `tan`, `atan2`, `acos`, `pow` and `hypot` (musl/fdlibm
//!   in safe Rust), so results do not depend on the system libm.
//! - [`ldouble`]: x87 `long double` in software, tested against the x87
//!   instructions (tests/ldouble.rs).
//! - [`cstr_raw`]: `[c_char]` as `[u8]` and a C string as `[c_char]`.
//! - [`c_div`]: C int division (through `libc::c_raise`).
//!
#![forbid(unsafe_code)]

pub mod c_div;
pub mod cstr_raw;
pub mod cvar;
pub mod dump;
pub mod engine;
pub mod global;
pub mod hash;
pub mod ldouble;
pub mod libc;
pub mod local;
pub mod libm;
pub mod prng;
pub mod shared;
pub mod tz;

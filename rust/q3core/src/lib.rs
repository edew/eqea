//! The irreducible `unsafe` under the safe-Rust crates: a few small,
//! audited primitives that the `#![forbid(unsafe_code)]` crates (q3types,
//! q3shared, the game modules) build on. Everything else is safe code in
//! those crates. This crate has no dependencies beyond q3types and only
//! shrinks: each item says what would replace it.
//!
//! - [`global`]: a subsystem's state in a `static` (`Global`: one claim, that
//!   the engine's main thread is the only one to touch it) and the module's
//!   import slot (`Slot`, which is safe).
//! - [`cvar`]: a registered cvar's table (safe: atomics).
//! - [`libc`]: glibc's `rand`, `atof`, `atoi` and `ctime` in safe Rust, and
//!   the two C calls std lacks (`localtime_r`, `raise`).
//! - [`ldouble`]: x87 `long double` in software (safe), tested against the
//!   x87 instructions.
//! - [`region`]: a game module's arrays the engine reaches by address.
//! - [`modreset`]: putting a native module's globals back to startup values.
//! - [`cstr_raw`]: `[c_char]` as `[u8]`, and the string a `char *` argument
//!   of `cfmt!` points to.
//! - [`c_div`]: C int division (safe, through `libc::c_raise`).
//!
#![allow(clippy::missing_safety_doc)]

pub mod c_div;
pub mod cstr_raw;
pub mod cvar;
pub mod global;
pub mod ldouble;
pub mod libc;
pub mod modreset;
pub mod region;

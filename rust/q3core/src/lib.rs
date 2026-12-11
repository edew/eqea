//! The irreducible `unsafe` under the safe-Rust crates: a few small,
//! audited primitives that the `#![forbid(unsafe_code)]` crates (q3types,
//! q3shared, the game modules) build on. Everything else is safe code in
//! those crates. This crate has no dependencies and only shrinks: each
//! item says what would replace it.
//!
//! - [`global`]: a subsystem's state in a `static` (`Global`), memory shared
//!   with the engine (`Shared`), the module's import slot (`Slot`).
//! - [`cvar`]: `CvarRef`, a registered cvar's never-freed pointer.
//! - [`libc`]: the C library calls the legacy ports make.
//!
#![allow(clippy::missing_safety_doc)]

pub mod global;
pub mod libc;
pub mod cstr_raw;
pub mod cvar;

//! The engine's C structs and constants: q3types' (generated once from
//! id's headers by `cargo xtask gen-types`), re-exported here so the
//! engine's code and tests keep their `crate::sys` paths.
pub use q3types::*;

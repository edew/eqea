//! The Rust ports against the original C (crate q3ref) on random input.

use std::ffi::{c_int, c_void};

use proptest::prelude::*;
use q3ref::*;
use qcommon::md4;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    #[test]
    fn block_checksum(data in proptest::collection::vec(any::<u8>(), 0..1500), key in any::<i32>()) {
        unsafe {
            let p = data.as_ptr() as *const c_void;
            let n = data.len() as c_int;
            prop_assert_eq!(md4::Com_BlockChecksum(p, n), ref_Com_BlockChecksum(p, n));
            prop_assert_eq!(md4::Com_BlockChecksumKey(p, n, key), ref_Com_BlockChecksumKey(p, n, key));
        }
    }
}

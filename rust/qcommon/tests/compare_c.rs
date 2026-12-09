//! The Rust ports against the original C (crate q3ref) on random input.

use std::ffi::{c_int, c_void};

use proptest::prelude::*;
use q3ref::*;
use qcommon::huffman::{self, Huffman};
use qcommon::md4;
use qcommon::sys::msg_t as Msg;

/// The C keeps its bit position in a file-level static, so tests running in
/// parallel must take turns with it. (The Rust keeps it per call.)
static C_STATE: std::sync::Mutex<()> = std::sync::Mutex::new(());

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

    /// msg.c's use: seed both trees with a frequency table, then code bytes
    /// one at a time at a running bit offset, adapting as it goes.
    #[test]
    fn adaptive_coding(seed in proptest::collection::vec(any::<u8>(), 0..600),
                       data in proptest::collection::vec(any::<u8>(), 1..400)) {
        let _c = C_STATE.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let size = ref_sizeof_huffman_t();
            prop_assert_eq!(size, std::mem::size_of::<Huffman>());
            let mut ours: Box<Huffman> = Box::new(std::mem::zeroed());
            let mut theirs = vec![0u64; size / 8 + 1];
            let theirs_p = theirs.as_mut_ptr() as *mut c_void;
            huffman::Huff_Init(&mut *ours);
            ref_Huff_Init(theirs_p);
            // every symbol must be in the tree for offsetTransmit
            for b in (0..=255u8).chain(seed.iter().copied()) {
                huffman::Huff_addRef(&mut ours.compressor, b);
                huffman::Huff_addRef(&mut ours.decompressor, b);
                // compressor is at offset 0 of huffman_t in both
                ref_Huff_addRef(theirs_p, b);
                ref_Huff_addRef((theirs_p as *mut u8).add(size / 2) as *mut c_void, b);
            }
            let mut out_a = vec![0u8; data.len() * 4 + 16];
            let mut out_b = out_a.clone();
            let (mut off_a, mut off_b) = (0 as c_int, 0 as c_int);
            for &b in &data {
                huffman::Huff_offsetTransmit(&mut ours.compressor, b as c_int, out_a.as_mut_ptr(), &mut off_a);
                ref_Huff_offsetTransmit(theirs_p, b as c_int, out_b.as_mut_ptr(), &mut off_b);
                prop_assert_eq!(off_a, off_b);
                // raw bits too, as msg.c mixes them in
                huffman::Huff_putBit((b & 1) as c_int, out_a.as_mut_ptr(), &mut off_a);
                ref_Huff_putBit((b & 1) as c_int, out_b.as_mut_ptr(), &mut off_b);
            }
            prop_assert_eq!(&out_a[..(off_a as usize).div_ceil(8)], &out_b[..(off_b as usize).div_ceil(8)]);

            // decode it back with the Rust tree
            let mut at = 0 as c_int;
            for &b in &data {
                let mut ch = -1;
                huffman::Huff_offsetReceive(ours.decompressor.tree, &mut ch, out_a.as_mut_ptr(), &mut at);
                prop_assert_eq!(ch, b as c_int);
                prop_assert_eq!(huffman::Huff_getBit(out_a.as_mut_ptr(), &mut at), (b & 1) as c_int);
            }
            prop_assert_eq!(at, off_a);
        }
    }

    /// Whole-message compression, and decompression of anything at all.
    #[test]
    fn whole_messages(data in proptest::collection::vec(any::<u8>(), 0..3000), offset in 0usize..4,
                      junk in proptest::collection::vec(any::<u8>(), 2..300)) {
        let _c = C_STATE.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let max = 16384;
            let run = |f: unsafe extern "C" fn(*mut Msg, c_int), g: unsafe extern "C" fn(*mut c_void, c_int), bytes: &[u8], off: usize| {
                let mut a = vec![0u8; max];
                a[..bytes.len()].copy_from_slice(bytes);
                let mut b = a.clone();
                let mut ma = Msg { allowoverflow: 0, overflowed: 0, oob: 0, data: a.as_mut_ptr(), maxsize: max as c_int, cursize: bytes.len() as c_int, readcount: 0, bit: 0 };
                let mut mb = Msg { data: b.as_mut_ptr(), ..ma };
                f(&mut ma, off as c_int);
                g(&mut mb as *mut Msg as *mut c_void, off as c_int);
                (ma.cursize, mb.cursize, a[..ma.cursize.max(0) as usize].to_vec(), b[..mb.cursize.max(0) as usize].to_vec())
            };
            let offset = offset.min(data.len());
            let (ca, cb, a, b) = run(huffman::Huff_Compress, ref_Huff_Compress, &data, offset);
            prop_assert_eq!(ca, cb);
            // the C copies one byte past the code that it never writes when
            // the code ends on a byte boundary (stack garbage; ours is 0)
            let coded = a.len().saturating_sub(1);
            prop_assert_eq!(&a[..coded], &b[..coded]);
            if data.len() > offset {
                // round trip; the C's last byte past the code is unwritten,
                // so compare what the code covers
                let (da, _, d, _) = run(huffman::Huff_Decompress, ref_Huff_Decompress, &a, offset);
                prop_assert_eq!(da as usize, data.len());
                prop_assert_eq!(&d, &data);
            }
            // arbitrary input: the C's reads stay in bounds for these sizes
            let (ja, jb, a, b) = run(huffman::Huff_Decompress, ref_Huff_Decompress, &junk, 0);
            prop_assert_eq!(ja, jb);
            let n = (ja.max(0) as usize).min(junk.len().saturating_sub(2));
            prop_assert_eq!(&a[..n.min(a.len())], &b[..n.min(b.len())]);
        }
    }
}

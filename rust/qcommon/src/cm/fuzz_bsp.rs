//! Fuzzing CM_LoadMap's parser (`load_bsp` over the BSP's bytes): mutated
//! and random BSPs must load or give an error, never panic, hang or
//! allocate absurdly. (These tests are in the crate, not under tests/,
//! because the loader is private.) Every failing assertion prints its seed
//! and iteration. Run the long version with
//!
//!     Q3_FUZZ_ITERS=100000 cargo test --release -p qcommon --lib fuzz_bsp

use super::test::CM_PointLeafnum_r;
use super::*;
use q3core::prng::{iterations, seed, Rng};

const SURF: usize = size_of::<dsurface_t>();

/// A small BSP that check_bsp accepts (as tests::bsp builds it): a node
/// over two leafs, a brush with six sides, a 3x3 patch, one cluster of
/// visibility.
fn bsp() -> Vec<u8> {
    let int = |v: &[i32]| v.iter().flat_map(|i| i.to_le_bytes()).collect::<Vec<u8>>();
    let mut surface = vec![0u8; SURF];
    for (field, v) in [
        (offset_of!(dsurface_t, surfaceType), MST_PATCH),
        (offset_of!(dsurface_t, patchWidth), 3),
        (offset_of!(dsurface_t, patchHeight), 3),
    ] {
        surface[field..field + 4].copy_from_slice(&v.to_le_bytes());
    }
    let mut lumps: [Vec<u8>; 17] = Default::default();
    lumps[LUMP_ENTITIES] = b"{}\0".to_vec();
    lumps[LUMP_SHADERS] = vec![0; size_of::<dshader_t>()];
    lumps[LUMP_PLANES] = vec![0; size_of::<dplane_t>()];
    lumps[LUMP_NODES] = [int(&[0, -1, -2]), vec![0; 24]].concat();
    lumps[LUMP_LEAFS] = [int(&[0, 0]), vec![0; 24], int(&[0, 1, 0, 1]), int(&[-1, -1]), vec![0; 40]].concat();
    lumps[LUMP_LEAFSURFACES] = int(&[0]);
    lumps[LUMP_LEAFBRUSHES] = int(&[0]);
    lumps[LUMP_MODELS] = [vec![0; 24], int(&[0, 1, 0, 1])].concat();
    lumps[LUMP_BRUSHES] = int(&[0, 6, 0]);
    lumps[LUMP_BRUSHSIDES] = vec![0; 6 * size_of::<dbrushside_t>()];
    lumps[LUMP_DRAWVERTS] = vec![0; 9 * size_of::<drawVert_t>()];
    lumps[LUMP_SURFACES] = surface;
    lumps[LUMP_VISIBILITY] = [int(&[1, 1]), vec![1]].concat();

    let mut d = vec![0u8; size_of::<dheader_t>()];
    d[4..8].copy_from_slice(&BSP_VERSION.to_le_bytes());
    for (n, l) in lumps.iter().enumerate() {
        let at = offset_of!(dheader_t, lumps) + n * size_of::<lump_t>();
        let entry = int(&[d.len() as i32, l.len() as i32]);
        d[at..at + 8].copy_from_slice(&entry);
        d.extend_from_slice(l);
    }
    d
}

/// Loads `file`: whether it did. An error is fine; a panic is the bug.
fn try_load(file: &[u8]) -> bool {
    let mut cm = clipMap_t::empty();
    match load_bsp(&mut cm, file, c"maps/fuzz.bsp", 1) {
        Ok(()) => {
            // what a loaded map is queried with must hold up too
            let _ = CM_PointLeafnum_r(&cm, &[1.0, 2.0, 3.0], 0);
            true
        }
        Err(e) => {
            assert!(e.code == 0 || e.code == 1, "odd error code {}", e.code);
            false
        }
    }
}

#[test]
fn the_base_bsp_loads() {
    assert!(try_load(&bsp()));
}

#[test]
fn mutated_bsps_load_or_fail_cleanly() {
    let base = bsp();
    let n = iterations(3000);
    let mut loaded = 0;
    for i in 0..n {
        let s = seed(0xb59, i);
        let mut r = Rng::new(s);
        let file = r.mutate(&base);
        match std::panic::catch_unwind(|| try_load(&file)) {
            Ok(true) => loaded += 1,
            Ok(false) => {}
            Err(_) => panic!("load_bsp panicked: seed={s:#x} iter={i} ({} bytes)", file.len()),
        }
    }
    eprintln!("{loaded} of {n} mutated BSPs still loaded");
}

/// Mutations of the ints a BSP is made of, not of its bytes: ints of the
/// header and the lumps set to boundary values.
#[test]
fn bsps_with_hostile_ints() {
    let base = bsp();
    let n = iterations(3000);
    for i in 0..n {
        let s = seed(0xb5a, i);
        let mut r = Rng::new(s);
        let mut file = base.clone();
        for _ in 0..1 + r.below(4) {
            let at = r.below(file.len() / 4) * 4;
            let v: i32 = match r.below(7) {
                0 => -1,
                1 => i32::MAX,
                2 => i32::MIN,
                3 => r.below(20) as i32,
                4 => file.len() as i32 + r.below(8) as i32 - 4,
                5 => r.next_u32() as i32,
                _ => 1 << r.below(31),
            };
            file[at..at + 4].copy_from_slice(&v.to_le_bytes());
        }
        let ok = std::panic::catch_unwind(|| try_load(&file));
        assert!(ok.is_ok(), "load_bsp panicked: seed={s:#x} iter={i}");
    }
}

#[test]
fn random_bytes_are_not_a_bsp() {
    let n = iterations(2000);
    for i in 0..n {
        let s = seed(0xb5b, i);
        let mut r = Rng::new(s);
        let len = r.below(1000);
        let mut file = r.bytes(len);
        if len >= 8 && r.bool() {
            file[4..8].copy_from_slice(&BSP_VERSION.to_le_bytes());
        }
        let ok = std::panic::catch_unwind(|| try_load(&file));
        assert!(ok.is_ok(), "load_bsp panicked: seed={s:#x} iter={i}");
    }
}

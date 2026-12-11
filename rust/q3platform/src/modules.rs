//! The native game modules linked into the executable (q3host's
//! NativeModule): what id dlopened as `<name>x86_64.so` from the game
//! directory, now one rlib per module and game (q3game, q3game-mp, q3cgame,
//! q3cgame-mp, q3ui, q3ui-mp).
//!
//! A module's globals start over at every VM_Create, as they did when id
//! dlclosed the .so (VM_Free) and dlopened it again: the linker script
//! modules.ld (each executable's build script passes it) gathers each
//! module crate's writable data and bss into ranges of their own,
//! `q3mod_<crate>_{data,bss}_{start,end}`, and [`native_module!`]'s reset
//! copies the data range back from a copy taken before the module first
//! ran, and zeroes the bss range.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::sync::OnceLock;

pub use q3host::NativeModule;

/// The path of the linker script, for the executables' build scripts
pub const LINKER_SCRIPT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/modules.ld");

/// One module crate's writable globals, as modules.ld lays them out
pub struct Globals {
    pub data: (*mut u8, *mut u8),
    pub bss: (*mut u8, *mut u8),
}

/// Puts the globals back: the data range from `saved` (taken now, at the
/// first call, when the module has not run yet), the bss range zeroed.
/// The copies are `rep movsb`/`rep stosb`, so a sanitizer's redzones
/// between globals are written with what they held, unchecked.
///
/// # Safety
/// `g` must be the ranges of one module crate's globals, and none of its
/// code may be running.
pub unsafe fn reset(g: &Globals, saved: &OnceLock<Box<[u8]>>) {
    let n = g.data.1 as usize - g.data.0 as usize;
    let image = saved.get_or_init(|| {
        let mut b = vec![0u8; n].into_boxed_slice();
        copy(b.as_mut_ptr(), g.data.0, n);
        b
    });
    copy(g.data.0, image.as_ptr(), n);
    let n = g.bss.1 as usize - g.bss.0 as usize;
    std::arch::asm!("rep stosb", inout("rdi") g.bss.0 => _, inout("rcx") n => _, in("al") 0u8, options(nostack));
}

unsafe fn copy(dst: *mut u8, src: *const u8, n: usize) {
    std::arch::asm!(
        "rep movsb",
        inout("rdi") dst => _,
        inout("rsi") src => _,
        inout("rcx") n => _,
        options(nostack, preserves_flags)
    );
}

/// `native_module!("qagame", "baseq3", q3game)`: the q3host NativeModule of
/// module crate `q3game` (its root's vmMain and dllEntry) as VM_Create's
/// `qagame` for game directory `baseq3`, with its globals' reset
/// (modules.ld's `q3mod_q3game_*` ranges). The executable links the crate.
#[macro_export]
macro_rules! native_module {
    ($name:literal, $game:literal, $krate:ident) => {{
        unsafe fn reset() {
            // modules.ld's symbols: only their addresses are used (as
            // reset's bounds), so they are zero-sized and not mut
            extern "C-unwind" {
                #[link_name = concat!("q3mod_", stringify!($krate), "_data_start")]
                static DATA_START: [u8; 0];
                #[link_name = concat!("q3mod_", stringify!($krate), "_data_end")]
                static DATA_END: [u8; 0];
                #[link_name = concat!("q3mod_", stringify!($krate), "_bss_start")]
                static BSS_START: [u8; 0];
                #[link_name = concat!("q3mod_", stringify!($krate), "_bss_end")]
                static BSS_END: [u8; 0];
            }
            let g = $crate::modules::Globals {
                data: ((&raw const DATA_START).cast_mut().cast(), (&raw const DATA_END).cast_mut().cast()),
                bss: ((&raw const BSS_START).cast_mut().cast(), (&raw const BSS_END).cast_mut().cast()),
            };
            static SAVED: ::std::sync::OnceLock<Box<[u8]>> = ::std::sync::OnceLock::new();
            $crate::modules::reset(&g, &SAVED)
        }
        $crate::modules::NativeModule {
            name: $name,
            game: $game,
            dll_entry: $krate::dllEntry,
            vm_main: $krate::vmMain,
            reset,
        }
    }};
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The data range goes back to what it held at the first reset, the
    /// bss range to zeroes, and nothing around them is touched.
    #[test]
    fn reset_restores_data_and_zeroes_bss() {
        let mut mem: Vec<u8> = (0..64u8).collect();
        let p = mem.as_mut_ptr();
        let g = unsafe { Globals { data: (p.add(8), p.add(24)), bss: (p.add(40), p.add(56)) } };
        let saved = OnceLock::new();
        unsafe { reset(&g, &saved) };
        let first: Vec<u8> = (0..64u8).map(|i| if (40..56).contains(&i) { 0 } else { i }).collect();
        assert_eq!(mem, first);
        // the module runs: its globals change, and so does memory outside them
        (0..64).for_each(|i| unsafe { *p.add(i) = 0xee });
        unsafe { reset(&g, &saved) };
        let want: Vec<u8> = (0..64u8)
            .map(|i| match i {
                8..24 => i,
                40..56 => 0,
                _ => 0xee,
            })
            .collect();
        assert_eq!(mem, want);
    }
}

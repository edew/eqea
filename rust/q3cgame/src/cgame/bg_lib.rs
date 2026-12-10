//! bg_lib.c's rand() and srand(), the ones 1.32's cgame.qvm links (the QVM
//! has no libc: code/cgame/cgame.q3asm links bg_lib, whose LCG keeps its
//! seed in the module's own data). A native build of id's C would call
//! libc's rand() instead, whose sequence differs and is shared with the
//! engine, so every particle, spark, gib and smoke puff lands elsewhere
//! and four.dm_68 draws differently from the QVM. The module emulates
//! 1.32's QVM: this LCG, its seed private to the module, starting at 0 as
//! the QVM's data does when the engine loads it (CG_Init resets it, as a
//! native module may stay loaded across a VM restart).

use super::*;

/// the LCG's seed: a Global of its own, as q3bg's code calls rand() too,
/// without a Cx
static randSeed: q3shared::global::Global<c_int> = q3shared::global::Global::new(0);

/// `srand`: bg_lib.c's, not libc's
pub unsafe fn srand(seed: c_uint) {
    *randSeed.get() = seed as c_int;
}

/// `rand`: bg_lib.c's LCG (69069 * seed + 1, int arithmetic, wrapping as
/// the QVM's 32-bit multiply does), low 15 bits
pub unsafe fn rand() -> c_int {
    let r = randSeed.get();
    *r = 69069_i32.wrapping_mul(*r).wrapping_add(1);
    *r & 0x7fff
}

/// `crandom()` as the QVM computes it: in float, lcc's double being a float
/// (q_shared.h's macro, `2.0 * (random() - 0.5)`, is a double natively)
pub unsafe fn crandom_qvm() -> f32 {
    2.0 * (random() - 0.5)
}

/// `cos()` as the QVM calls it: cg_syscalls.asm maps it to the engine's
/// CG_COS trap, which takes a float and returns one
pub fn cos_qvm(x: f32) -> f32 {
    (x as f64).cos() as f32
}

//! be_ai_gen.c: genetic selection, for the game's bot evolution
//! (BotGeneticParentsAndChildSelection).
//!
//! Found in the C: `random()` is 1.0 when `rand() & 0x7fff` is 0x7fff, so
//! the random fallback in `GeneticSelection` can pick index `numranks`, one
//! past the rankings; from `GeneticParentsAndChildSelection` that reads
//! (and then writes -1 to) `rankings[numranks]` of its 256-float array,
//! uninitialised, and past the array when
//! `numranks` is 256. The port's array has a 257th, zeroed float, so every
//! such read stays inside it.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::c_int;

use crate::be_interface::BotLibState;
use crate::shared::*;

/// q_shared.h's `random()`: `((rand () & 0x7fff) / ((float)0x7fff))`
#[inline]
fn random() -> f32 {
    (c_rand() & 0x7fff) as f32 / 0x7fff as f32
}

/// `rankings` has at least `numranks + 1` floats (see the module doc)
pub(crate) fn GeneticSelection(numranks: c_int, rankings: &[f32]) -> c_int {
    let mut sum: f32 = 0.0;
    for i in 0..numranks.max(0) as usize {
        if rankings[i] < 0.0 {
            continue;
        }
        sum += rankings[i];
    }
    if sum > 0.0 {
        //select a bot where the ones with the higest rankings have
        //the highest chance of being selected
        let _select = random() * sum;
        for i in 0..numranks.max(0) {
            if rankings[i as usize] < 0.0 {
                continue;
            }
            sum -= rankings[i as usize];
            if sum <= 0.0 {
                return i;
            }
        }
    }
    //select a bot randomly
    let mut index = q3shared::c_ftoi(random() * numranks as f32);
    for _ in 0..numranks.max(0) {
        if rankings[index as usize] >= 0.0 {
            return index;
        }
        index = (index + 1) % numranks;
    }
    0
}

/// numranks = ranks.len(); the state is not used
pub(crate) fn GeneticParentsAndChildSelection(
    ranks: &mut [f32],
    parent1: &mut c_int,
    parent2: &mut c_int,
    child: &mut c_int,
    _bl: &mut BotLibState,
) -> c_int {
    // one float more than the C's 256 (see the module doc)
    let mut rankings = [0f32; 257];
    let mut max: f32;
    let numranks = ranks.len() as c_int;

    if numranks > 256 {
        bprint!(PRT_WARNING, c"GeneticParentsAndChildSelection: too many bots\n");
        *child = 0;
        *parent2 = 0;
        *parent1 = 0;
        return qfalse;
    }
    max = 0.0;
    for i in 0..ranks.len() {
        if ranks[i] < 0.0 {
            continue;
        }
        max += 1.0;
    }
    if max < 3.0 {
        bprint!(PRT_WARNING, c"GeneticParentsAndChildSelection: too few valid bots\n");
        *child = 0;
        *parent2 = 0;
        *parent1 = 0;
        return qfalse;
    }
    rankings[..ranks.len()].copy_from_slice(ranks);
    //select first parent
    *parent1 = GeneticSelection(numranks, &rankings);
    rankings[*parent1 as usize] = -1.0;
    //select second parent
    *parent2 = GeneticSelection(numranks, &rankings);
    rankings[*parent2 as usize] = -1.0;
    //reverse the rankings
    max = 0.0;
    for i in 0..numranks as usize {
        if rankings[i] < 0.0 {
            continue;
        }
        if rankings[i] > max {
            max = rankings[i];
        }
    }
    for i in 0..numranks as usize {
        if rankings[i] < 0.0 {
            continue;
        }
        rankings[i] = max - rankings[i];
    }
    //select child
    *child = GeneticSelection(numranks, &rankings);
    qtrue
}

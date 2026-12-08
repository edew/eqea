//! be_ai_weight.c: fuzzy weights, the switch/case trees over inventory
//! values that rate items and weapons (botfiles/bots/*_i.c, *_w.c), read
//! with the precompiler, evaluated, evolved and interbred.
//!
//! Found in the C (kept): `InterbreedFuzzySeperator_r` recurses into
//! `fs2->child` twice (not `fs1->child`), and keeps `minweight` at the new
//! weight when the weight is above it. `ReadFuzzySeperators_r` leaks the
//! separators read so far on an invalid name after `case`/`default`.
//! Neither is undefined; both are what the game has always run.
//! Undefined: the scale in `FuzzyWeight_r` divides ints that can overflow
//! (inventory and case values far apart); the port wraps.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int};

use crate::l_libvar::LibVarGetValue;
use crate::l_memory::{FreeMemory, GetClearedMemory};
use crate::l_precomp::*;
use crate::l_script::StripDoubleQuotes;
use crate::shared::*;

const MAX_INVENTORYVALUE: c_int = 999999;
const MAX_WEIGHT_FILES: usize = 128;
const BOTFILESBASEFOLDER: *mut c_char = cs!("botfiles");

#[no_mangle]
pub static mut weightFileList: [*mut weightconfig_t; MAX_WEIGHT_FILES] = [null_mut(); MAX_WEIGHT_FILES];

/// q_shared.h's `random()`: `((rand () & 0x7fff) / ((float)0x7fff))`
#[inline]
unsafe fn random() -> f32 {
    (rand() & 0x7fff) as f32 / 0x7fff as f32
}

/// q_shared.h's `crandom()`: `(2.0 * (random() - 0.5))`, a double
#[inline]
unsafe fn crandom() -> f64 {
    2.0 * (random() as f64 - 0.5)
}

#[inline]
unsafe fn streq(a: *const c_char, b: &std::ffi::CStr) -> bool {
    strcmp(a, b.as_ptr()) == 0
}

#[no_mangle]
pub unsafe extern "C" fn ReadValue(source: *mut source_t, value: *mut f32) -> c_int {
    let mut token: token_t = std::mem::zeroed();

    if PC_ExpectAnyToken(source, &mut token) == 0 {
        return qfalse;
    }
    if streq(token.string.as_ptr(), c"-") {
        source_warning(source, c"negative value set to zero\n".as_ptr());
        if PC_ExpectTokenType(source, TT_NUMBER, 0, &mut token) == 0 {
            return qfalse;
        }
    }
    if token.type_ != TT_NUMBER {
        source_error(source, c"invalid return value %s\n".as_ptr(), token.string.as_ptr());
        return qfalse;
    }
    *value = token.floatvalue.to_f32();
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn ReadFuzzyWeight(source: *mut source_t, fs: *mut fuzzyseperator_t) -> c_int {
    if PC_CheckTokenString(source, cs!("balance")) != 0 {
        (*fs).type_ = WT_BALANCE;
        if PC_ExpectTokenString(source, cs!("(")) == 0 {
            return qfalse;
        }
        if ReadValue(source, &mut (*fs).weight) == 0 {
            return qfalse;
        }
        if PC_ExpectTokenString(source, cs!(",")) == 0 {
            return qfalse;
        }
        if ReadValue(source, &mut (*fs).minweight) == 0 {
            return qfalse;
        }
        if PC_ExpectTokenString(source, cs!(",")) == 0 {
            return qfalse;
        }
        if ReadValue(source, &mut (*fs).maxweight) == 0 {
            return qfalse;
        }
        if PC_ExpectTokenString(source, cs!(")")) == 0 {
            return qfalse;
        }
    } else {
        (*fs).type_ = 0;
        if ReadValue(source, &mut (*fs).weight) == 0 {
            return qfalse;
        }
        (*fs).minweight = (*fs).weight;
        (*fs).maxweight = (*fs).weight;
    }
    if PC_ExpectTokenString(source, cs!(";")) == 0 {
        return qfalse;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn FreeFuzzySeperators_r(fs: *mut fuzzyseperator_t) {
    if fs.is_null() {
        return;
    }
    if !(*fs).child.is_null() {
        FreeFuzzySeperators_r((*fs).child);
    }
    if !(*fs).next.is_null() {
        FreeFuzzySeperators_r((*fs).next);
    }
    FreeMemory(fs as _);
}

#[no_mangle]
pub unsafe extern "C" fn FreeWeightConfig2(config: *mut weightconfig_t) {
    for i in 0..(*config).numweights.max(0) as usize {
        FreeFuzzySeperators_r((*config).weights[i].firstseperator);
        if !(*config).weights[i].name.is_null() {
            FreeMemory((*config).weights[i].name as _);
        }
    }
    FreeMemory(config as _);
}

#[no_mangle]
pub unsafe extern "C" fn FreeWeightConfig(config: *mut weightconfig_t) {
    if LibVarGetValue(cs!("bot_reloadcharacters")) == 0.0 {
        return;
    }
    FreeWeightConfig2(config);
}

#[no_mangle]
pub unsafe extern "C" fn ReadFuzzySeperators_r(source: *mut source_t) -> *mut fuzzyseperator_t {
    let mut token: token_t = std::mem::zeroed();
    let mut fs: *mut fuzzyseperator_t;
    let mut founddefault = qfalse;
    let mut firstfs: *mut fuzzyseperator_t = null_mut();
    let mut lastfs: *mut fuzzyseperator_t = null_mut();

    if PC_ExpectTokenString(source, cs!("(")) == 0 {
        return null_mut();
    }
    if PC_ExpectTokenType(source, TT_NUMBER, TT_INTEGER, &mut token) == 0 {
        return null_mut();
    }
    let index = token.intvalue as c_int;
    if PC_ExpectTokenString(source, cs!(")")) == 0 {
        return null_mut();
    }
    if PC_ExpectTokenString(source, cs!("{")) == 0 {
        return null_mut();
    }
    if PC_ExpectAnyToken(source, &mut token) == 0 {
        return null_mut();
    }
    loop {
        let def = streq(token.string.as_ptr(), c"default");
        if def || streq(token.string.as_ptr(), c"case") {
            fs = GetClearedMemory(std::mem::size_of::<fuzzyseperator_t>() as _) as *mut fuzzyseperator_t;
            (*fs).index = index;
            if !lastfs.is_null() {
                (*lastfs).next = fs;
            } else {
                firstfs = fs;
            }
            lastfs = fs;
            if def {
                if founddefault != 0 {
                    source_error(source, c"switch already has a default\n".as_ptr());
                    FreeFuzzySeperators_r(firstfs);
                    return null_mut();
                }
                (*fs).value = MAX_INVENTORYVALUE;
                founddefault = qtrue;
            } else {
                if PC_ExpectTokenType(source, TT_NUMBER, TT_INTEGER, &mut token) == 0 {
                    FreeFuzzySeperators_r(firstfs);
                    return null_mut();
                }
                (*fs).value = token.intvalue as c_int;
            }
            if PC_ExpectTokenString(source, cs!(":")) == 0 || PC_ExpectAnyToken(source, &mut token) == 0 {
                FreeFuzzySeperators_r(firstfs);
                return null_mut();
            }
            let mut newindent = qfalse;
            if streq(token.string.as_ptr(), c"{") {
                newindent = qtrue;
                if PC_ExpectAnyToken(source, &mut token) == 0 {
                    FreeFuzzySeperators_r(firstfs);
                    return null_mut();
                }
            }
            if streq(token.string.as_ptr(), c"return") {
                if ReadFuzzyWeight(source, fs) == 0 {
                    FreeFuzzySeperators_r(firstfs);
                    return null_mut();
                }
            } else if streq(token.string.as_ptr(), c"switch") {
                (*fs).child = ReadFuzzySeperators_r(source);
                if (*fs).child.is_null() {
                    FreeFuzzySeperators_r(firstfs);
                    return null_mut();
                }
            } else {
                source_error(source, c"invalid name %s\n".as_ptr(), token.string.as_ptr());
                return null_mut();
            }
            if newindent != 0 && PC_ExpectTokenString(source, cs!("}")) == 0 {
                FreeFuzzySeperators_r(firstfs);
                return null_mut();
            }
        } else {
            FreeFuzzySeperators_r(firstfs);
            source_error(source, c"invalid name %s\n".as_ptr(), token.string.as_ptr());
            return null_mut();
        }
        if PC_ExpectAnyToken(source, &mut token) == 0 {
            FreeFuzzySeperators_r(firstfs);
            return null_mut();
        }
        if streq(token.string.as_ptr(), c"}") {
            break;
        }
    }
    //
    if founddefault == 0 {
        source_warning(source, c"switch without default\n".as_ptr());
        fs = GetClearedMemory(std::mem::size_of::<fuzzyseperator_t>() as _) as *mut fuzzyseperator_t;
        (*fs).index = index;
        (*fs).value = MAX_INVENTORYVALUE;
        (*fs).weight = 0.0;
        (*fs).next = null_mut();
        (*fs).child = null_mut();
        if !lastfs.is_null() {
            (*lastfs).next = fs;
        } else {
            firstfs = fs;
        }
    }
    //
    firstfs
}

#[no_mangle]
pub unsafe extern "C" fn ReadWeightConfig(filename: *mut c_char) -> *mut weightconfig_t {
    let mut avail: c_int = 0;
    let mut token: token_t = std::mem::zeroed();
    let mut config: *mut weightconfig_t;

    if LibVarGetValue(cs!("bot_reloadcharacters")) == 0.0 {
        avail = -1;
        for n in 0..MAX_WEIGHT_FILES {
            config = weightFileList[n];
            if config.is_null() {
                if avail == -1 {
                    avail = n as c_int;
                }
                continue;
            }
            if strcmp(filename, (*config).filename.as_ptr()) == 0 {
                //botimport.Print( PRT_MESSAGE, "retained %s\n", filename );
                return config;
            }
        }

        if avail == -1 {
            bprint!(PRT_ERROR, "weightFileList was full trying to load %s\n", filename);
            return null_mut();
        }
    }

    PC_SetBaseFolder(BOTFILESBASEFOLDER);
    let source = LoadSourceFile(filename);
    if source.is_null() {
        bprint!(PRT_ERROR, "counldn't load %s\n", filename);
        return null_mut();
    }
    //
    config = GetClearedMemory(std::mem::size_of::<weightconfig_t>() as _) as *mut weightconfig_t;
    (*config).numweights = 0;
    Q_strncpyz((*config).filename.as_mut_ptr(), filename, (*config).filename.len() as c_int);
    //parse the item config file
    while PC_ReadToken(source, &mut token) != 0 {
        if streq(token.string.as_ptr(), c"weight") {
            if (*config).numweights >= MAX_WEIGHTS {
                source_warning(source, c"too many fuzzy weights\n".as_ptr());
                break;
            }
            if PC_ExpectTokenType(source, TT_STRING, 0, &mut token) == 0 {
                FreeWeightConfig(config);
                FreeSource(source);
                return null_mut();
            }
            StripDoubleQuotes(token.string.as_mut_ptr());
            let w = &mut (*config).weights[(*config).numweights as usize];
            w.name = GetClearedMemory((strlen(token.string.as_ptr()) + 1) as _) as *mut c_char;
            strcpy(w.name, token.string.as_ptr());
            if PC_ExpectAnyToken(source, &mut token) == 0 {
                FreeWeightConfig(config);
                FreeSource(source);
                return null_mut();
            }
            let mut newindent = qfalse;
            if streq(token.string.as_ptr(), c"{") {
                newindent = qtrue;
                if PC_ExpectAnyToken(source, &mut token) == 0 {
                    FreeWeightConfig(config);
                    FreeSource(source);
                    return null_mut();
                }
            }
            if streq(token.string.as_ptr(), c"switch") {
                let fs = ReadFuzzySeperators_r(source);
                if fs.is_null() {
                    FreeWeightConfig(config);
                    FreeSource(source);
                    return null_mut();
                }
                (*config).weights[(*config).numweights as usize].firstseperator = fs;
            } else if streq(token.string.as_ptr(), c"return") {
                let fs = GetClearedMemory(std::mem::size_of::<fuzzyseperator_t>() as _) as *mut fuzzyseperator_t;
                (*fs).index = 0;
                (*fs).value = MAX_INVENTORYVALUE;
                (*fs).next = null_mut();
                (*fs).child = null_mut();
                if ReadFuzzyWeight(source, fs) == 0 {
                    FreeMemory(fs as _);
                    FreeWeightConfig(config);
                    FreeSource(source);
                    return null_mut();
                }
                (*config).weights[(*config).numweights as usize].firstseperator = fs;
            } else {
                source_error(source, c"invalid name %s\n".as_ptr(), token.string.as_ptr());
                FreeWeightConfig(config);
                FreeSource(source);
                return null_mut();
            }
            if newindent != 0 && PC_ExpectTokenString(source, cs!("}")) == 0 {
                FreeWeightConfig(config);
                FreeSource(source);
                return null_mut();
            }
            (*config).numweights += 1;
        } else {
            source_error(source, c"invalid name %s\n".as_ptr(), token.string.as_ptr());
            FreeWeightConfig(config);
            FreeSource(source);
            return null_mut();
        }
    }
    //free the source at the end of a pass
    FreeSource(source);
    //if the file was located in a pak file
    bprint!(PRT_MESSAGE, "loaded %s\n", filename);
    //
    if LibVarGetValue(cs!("bot_reloadcharacters")) == 0.0 {
        weightFileList[avail as usize] = config;
    }
    //
    config
}

#[no_mangle]
pub unsafe extern "C" fn FindFuzzyWeight(wc: *mut weightconfig_t, name: *mut c_char) -> c_int {
    for i in 0..(*wc).numweights.max(0) {
        if strcmp((*wc).weights[i as usize].name, name) == 0 {
            return i;
        }
    }
    -1
}

#[inline]
unsafe fn inv(inventory: *mut c_int, index: c_int) -> c_int {
    *inventory.offset(index as isize)
}

#[no_mangle]
pub unsafe extern "C" fn FuzzyWeight_r(inventory: *mut c_int, fs: *mut fuzzyseperator_t) -> f32 {
    if inv(inventory, (*fs).index) < (*fs).value {
        if !(*fs).child.is_null() {
            return FuzzyWeight_r(inventory, (*fs).child);
        } else {
            return (*fs).weight;
        }
    } else if !(*fs).next.is_null() {
        let next = (*fs).next;
        if inv(inventory, (*fs).index) < (*next).value {
            //first weight
            let w1 = if !(*fs).child.is_null() { FuzzyWeight_r(inventory, (*fs).child) } else { (*fs).weight };
            //second weight
            let w2 = if !(*next).child.is_null() { FuzzyWeight_r(inventory, (*next).child) } else { (*next).weight };
            //the scale factor (an int division)
            let scale = inv(inventory, (*fs).index)
                .wrapping_sub((*fs).value)
                .wrapping_div((*next).value.wrapping_sub((*fs).value)) as f32;
            //scale between the two weights
            return scale * w1 + (1.0 - scale) * w2;
        }
        return FuzzyWeight_r(inventory, next);
    }
    (*fs).weight
}

#[no_mangle]
pub unsafe extern "C" fn FuzzyWeightUndecided_r(inventory: *mut c_int, fs: *mut fuzzyseperator_t) -> f32 {
    if inv(inventory, (*fs).index) < (*fs).value {
        if !(*fs).child.is_null() {
            return FuzzyWeightUndecided_r(inventory, (*fs).child);
        } else {
            return (*fs).minweight + random() * ((*fs).maxweight - (*fs).minweight);
        }
    } else if !(*fs).next.is_null() {
        let next = (*fs).next;
        if inv(inventory, (*fs).index) < (*next).value {
            //first weight
            let w1 = if !(*fs).child.is_null() {
                FuzzyWeightUndecided_r(inventory, (*fs).child)
            } else {
                (*fs).minweight + random() * ((*fs).maxweight - (*fs).minweight)
            };
            //second weight
            let w2 = if !(*next).child.is_null() {
                FuzzyWeight_r(inventory, (*next).child)
            } else {
                (*next).minweight + random() * ((*next).maxweight - (*next).minweight)
            };
            //the scale factor (an int division)
            let scale = inv(inventory, (*fs).index)
                .wrapping_sub((*fs).value)
                .wrapping_div((*next).value.wrapping_sub((*fs).value)) as f32;
            //scale between the two weights
            return scale * w1 + (1.0 - scale) * w2;
        }
        return FuzzyWeightUndecided_r(inventory, next);
    }
    (*fs).weight
}

/// `&wc->weights[weightnum]`, unchecked as in the C
#[inline]
unsafe fn weight(wc: *mut weightconfig_t, weightnum: c_int) -> *mut weight_t {
    (std::ptr::addr_of_mut!((*wc).weights) as *mut weight_t).offset(weightnum as isize)
}

#[no_mangle]
pub unsafe extern "C" fn FuzzyWeight(inventory: *mut c_int, wc: *mut weightconfig_t, weightnum: c_int) -> f32 {
    FuzzyWeight_r(inventory, (*weight(wc, weightnum)).firstseperator)
}

#[no_mangle]
pub unsafe extern "C" fn FuzzyWeightUndecided(inventory: *mut c_int, wc: *mut weightconfig_t, weightnum: c_int) -> f32 {
    FuzzyWeightUndecided_r(inventory, (*weight(wc, weightnum)).firstseperator)
}

#[no_mangle]
pub unsafe extern "C" fn EvolveFuzzySeperator_r(fs: *mut fuzzyseperator_t) {
    if !(*fs).child.is_null() {
        EvolveFuzzySeperator_r((*fs).child);
    } else if (*fs).type_ == WT_BALANCE {
        //every once in a while an evolution leap occurs, mutation
        if (random() as f64) < 0.01 {
            (*fs).weight = ((*fs).weight as f64 + crandom() * ((*fs).maxweight - (*fs).minweight) as f64) as f32;
        } else {
            (*fs).weight = ((*fs).weight as f64 + crandom() * ((*fs).maxweight - (*fs).minweight) as f64 * 0.5) as f32;
        }
        //modify bounds if necesary because of mutation
        if (*fs).weight < (*fs).minweight {
            (*fs).minweight = (*fs).weight;
        } else if (*fs).weight > (*fs).maxweight {
            (*fs).maxweight = (*fs).weight;
        }
    }
    if !(*fs).next.is_null() {
        EvolveFuzzySeperator_r((*fs).next);
    }
}

#[no_mangle]
pub unsafe extern "C" fn EvolveWeightConfig(config: *mut weightconfig_t) {
    for i in 0..(*config).numweights.max(0) as usize {
        EvolveFuzzySeperator_r((*config).weights[i].firstseperator);
    }
}

#[no_mangle]
pub unsafe extern "C" fn ScaleFuzzySeperator_r(fs: *mut fuzzyseperator_t, scale: f32) {
    if !(*fs).child.is_null() {
        ScaleFuzzySeperator_r((*fs).child, scale);
    } else if (*fs).type_ == WT_BALANCE {
        //
        (*fs).weight = ((*fs).maxweight + (*fs).minweight) * scale;
        //get the weight between bounds
        if (*fs).weight < (*fs).minweight {
            (*fs).weight = (*fs).minweight;
        } else if (*fs).weight > (*fs).maxweight {
            (*fs).weight = (*fs).maxweight;
        }
    }
    if !(*fs).next.is_null() {
        ScaleFuzzySeperator_r((*fs).next, scale);
    }
}

#[no_mangle]
pub unsafe extern "C" fn ScaleWeight(config: *mut weightconfig_t, name: *mut c_char, mut scale: f32) {
    if scale < 0.0 {
        scale = 0.0;
    } else if scale > 1.0 {
        scale = 1.0;
    }
    for i in 0..(*config).numweights.max(0) as usize {
        if strcmp(name, (*config).weights[i].name) == 0 {
            ScaleFuzzySeperator_r((*config).weights[i].firstseperator, scale);
            break;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn ScaleFuzzySeperatorBalanceRange_r(fs: *mut fuzzyseperator_t, scale: f32) {
    if !(*fs).child.is_null() {
        ScaleFuzzySeperatorBalanceRange_r((*fs).child, scale);
    } else if (*fs).type_ == WT_BALANCE {
        let mid: f32 = (((*fs).minweight + (*fs).maxweight) as f64 * 0.5) as f32;
        //get the weight between bounds
        (*fs).maxweight = mid + ((*fs).maxweight - mid) * scale;
        (*fs).minweight = mid + ((*fs).minweight - mid) * scale;
        if (*fs).maxweight < (*fs).minweight {
            (*fs).maxweight = (*fs).minweight;
        }
    }
    if !(*fs).next.is_null() {
        ScaleFuzzySeperatorBalanceRange_r((*fs).next, scale);
    }
}

#[no_mangle]
pub unsafe extern "C" fn ScaleFuzzyBalanceRange(config: *mut weightconfig_t, mut scale: f32) {
    if scale < 0.0 {
        scale = 0.0;
    } else if scale > 100.0 {
        scale = 100.0;
    }
    for i in 0..(*config).numweights.max(0) as usize {
        ScaleFuzzySeperatorBalanceRange_r((*config).weights[i].firstseperator, scale);
    }
}

#[no_mangle]
pub unsafe extern "C" fn InterbreedFuzzySeperator_r(
    fs1: *mut fuzzyseperator_t,
    fs2: *mut fuzzyseperator_t,
    fsout: *mut fuzzyseperator_t,
) -> c_int {
    if !(*fs1).child.is_null() {
        if (*fs2).child.is_null() || (*fsout).child.is_null() {
            bprint!(PRT_ERROR, "cannot interbreed weight configs, unequal child\n");
            return qfalse;
        }
        // fs2->child twice, as the C
        if InterbreedFuzzySeperator_r((*fs2).child, (*fs2).child, (*fsout).child) == 0 {
            return qfalse;
        }
    } else if (*fs1).type_ == WT_BALANCE {
        if (*fs2).type_ != WT_BALANCE || (*fsout).type_ != WT_BALANCE {
            bprint!(PRT_ERROR, "cannot interbreed weight configs, unequal balance\n");
            return qfalse;
        }
        (*fsout).weight = ((*fs1).weight + (*fs2).weight) / 2.0;
        if (*fsout).weight > (*fsout).maxweight {
            (*fsout).maxweight = (*fsout).weight;
        }
        if (*fsout).weight > (*fsout).minweight {
            (*fsout).minweight = (*fsout).weight;
        }
    }
    if !(*fs1).next.is_null() {
        if (*fs2).next.is_null() || (*fsout).next.is_null() {
            bprint!(PRT_ERROR, "cannot interbreed weight configs, unequal next\n");
            return qfalse;
        }
        if InterbreedFuzzySeperator_r((*fs1).next, (*fs2).next, (*fsout).next) == 0 {
            return qfalse;
        }
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn InterbreedWeightConfigs(
    config1: *mut weightconfig_t,
    config2: *mut weightconfig_t,
    configout: *mut weightconfig_t,
) {
    if (*config1).numweights != (*config2).numweights || (*config1).numweights != (*configout).numweights {
        bprint!(PRT_ERROR, "cannot interbreed weight configs, unequal numweights\n");
        return;
    }
    for i in 0..(*config1).numweights.max(0) as usize {
        InterbreedFuzzySeperator_r(
            (*config1).weights[i].firstseperator,
            (*config2).weights[i].firstseperator,
            (*configout).weights[i].firstseperator,
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn BotShutdownWeights() {
    for i in 0..MAX_WEIGHT_FILES {
        if !weightFileList[i].is_null() {
            FreeWeightConfig2(weightFileList[i]);
            weightFileList[i] = null_mut();
        }
    }
}

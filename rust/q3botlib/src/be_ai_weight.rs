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

use std::ffi::{c_char, c_int, CStr, CString};

use crate::l_libvar::LibVarGetValue;
use crate::l_precomp::*;
use crate::l_script::StripDoubleQuotes;
use crate::shared::*;

const MAX_INVENTORYVALUE: c_int = 999999;
const MAX_WEIGHT_FILES: usize = 128;
const BOTFILESBASEFOLDER: &CStr = c"botfiles";

/// be_ai_weight.c's globals (`BotLibState::weight`): the weight
/// configurations read so far. A [`WeightCfg`] is an index into
/// `weightFileList`; a slot is None when free. With `bot_reloadcharacters`
/// set the C did not keep its configurations in the list (the one who
/// loaded one owned it and freed it); here they take a slot too, without
/// the limit of MAX_WEIGHT_FILES, and FreeWeightConfig empties it.
#[derive(Clone, Default)]
pub struct WeightState {
    pub weightFileList: Vec<Option<weightconfig_t>>,
}

impl WeightState {
    /// the configuration a handle stands for (None once freed)
    pub fn config(&self, cfg: WeightCfg) -> Option<&weightconfig_t> {
        self.weightFileList.get(cfg).and_then(|c| c.as_ref())
    }
}

/// q_shared.h's `random()`: `((rand () & 0x7fff) / ((float)0x7fff))`
#[inline]
fn random() -> f32 {
    (c_rand() & 0x7fff) as f32 / 0x7fff as f32
}

/// q_shared.h's `crandom()`: `(2.0 * (random() - 0.5))`, a double
#[inline]
fn crandom() -> f64 {
    2.0 * (random() as f64 - 0.5)
}

#[inline]
fn streq(a: &[c_char], b: &CStr) -> bool {
    cstr(a) == b
}

pub(crate) fn ReadValue(source: &mut source_t, value: &mut f32) -> c_int {
    let mut token: token_t = q3zero::zeroed();

    if PC_ExpectAnyToken(source, &mut token) == 0 {
        return qfalse;
    }
    if streq(&token.string, c"-") {
        SourceWarning!(source, c"negative value set to zero\n");
        if PC_ExpectTokenType(source, TT_NUMBER, 0, &mut token) == 0 {
            return qfalse;
        }
    }
    if token.type_ != TT_NUMBER {
        SourceError!(source, c"invalid return value %s\n", token.string);
        return qfalse;
    }
    *value = token.floatvalue.to_f32();
    qtrue
}

pub(crate) fn ReadFuzzyWeight(source: &mut source_t, fs: &mut fuzzyseperator_t) -> c_int {
    if PC_CheckTokenString(source, c"balance") != 0 {
        fs.type_ = WT_BALANCE;
        if PC_ExpectTokenString(source, c"(") == 0 {
            return qfalse;
        }
        if ReadValue(source, &mut fs.weight) == 0 {
            return qfalse;
        }
        if PC_ExpectTokenString(source, c",") == 0 {
            return qfalse;
        }
        if ReadValue(source, &mut fs.minweight) == 0 {
            return qfalse;
        }
        if PC_ExpectTokenString(source, c",") == 0 {
            return qfalse;
        }
        if ReadValue(source, &mut fs.maxweight) == 0 {
            return qfalse;
        }
        if PC_ExpectTokenString(source, c")") == 0 {
            return qfalse;
        }
    } else {
        fs.type_ = 0;
        if ReadValue(source, &mut fs.weight) == 0 {
            return qfalse;
        }
        fs.minweight = fs.weight;
        fs.maxweight = fs.weight;
    }
    if PC_ExpectTokenString(source, c";") == 0 {
        return qfalse;
    }
    qtrue
}

/// frees the configuration if bot_reloadcharacters is set (else it is kept
/// for the next load of the file)
pub(crate) fn FreeWeightConfig(config: WeightCfg, weight: &mut WeightState) {
    if LibVarGetValue(c"bot_reloadcharacters") == 0.0 {
        return;
    }
    if let Some(slot) = weight.weightFileList.get_mut(config) {
        *slot = None;
    }
}

/// the separators `case`/`default` ... of one `switch (index)`, linked in order
pub(crate) fn ReadFuzzySeperators_r(source: &mut source_t) -> Option<Box<fuzzyseperator_t>> {
    read_fuzzy_seperators(source, 0)
}

/// Switches inside switches go this deep: id's files have three, and the
/// C's recursion has no limit (a file of nothing but `switch(1){default:`
/// overflows the stack).
const MAX_SWITCH_DEPTH: usize = 64;

fn read_fuzzy_seperators(source: &mut source_t, depth: usize) -> Option<Box<fuzzyseperator_t>> {
    if depth >= MAX_SWITCH_DEPTH {
        SourceError!(source, c"switches nested more than %d deep\n", MAX_SWITCH_DEPTH as c_int);
        return None;
    }
    let mut token: token_t = q3zero::zeroed();
    let mut founddefault = qfalse;
    let mut seps: Vec<fuzzyseperator_t> = Vec::new();

    if PC_ExpectTokenString(source, c"(") == 0 {
        return None;
    }
    if PC_ExpectTokenType(source, TT_NUMBER, TT_INTEGER, &mut token) == 0 {
        return None;
    }
    let index = token.intvalue as c_int;
    if PC_ExpectTokenString(source, c")") == 0 {
        return None;
    }
    if PC_ExpectTokenString(source, c"{") == 0 {
        return None;
    }
    if PC_ExpectAnyToken(source, &mut token) == 0 {
        return None;
    }
    loop {
        let def = streq(&token.string, c"default");
        if def || streq(&token.string, c"case") {
            let mut fs = fuzzyseperator_t { index, ..Default::default() };
            if def {
                if founddefault != 0 {
                    SourceError!(source, c"switch already has a default\n");
                    return None;
                }
                fs.value = MAX_INVENTORYVALUE;
                founddefault = qtrue;
            } else {
                if PC_ExpectTokenType(source, TT_NUMBER, TT_INTEGER, &mut token) == 0 {
                    return None;
                }
                fs.value = token.intvalue as c_int;
            }
            if PC_ExpectTokenString(source, c":") == 0 || PC_ExpectAnyToken(source, &mut token) == 0 {
                return None;
            }
            let mut newindent = qfalse;
            if streq(&token.string, c"{") {
                newindent = qtrue;
                if PC_ExpectAnyToken(source, &mut token) == 0 {
                    return None;
                }
            }
            if streq(&token.string, c"return") {
                if ReadFuzzyWeight(source, &mut fs) == 0 {
                    return None;
                }
            } else if streq(&token.string, c"switch") {
                fs.child = Some(read_fuzzy_seperators(source, depth + 1)?);
            } else {
                SourceError!(source, c"invalid name %s\n", token.string);
                return None;
            }
            if newindent != 0 && PC_ExpectTokenString(source, c"}") == 0 {
                return None;
            }
            seps.push(fs);
        } else {
            SourceError!(source, c"invalid name %s\n", token.string);
            return None;
        }
        if PC_ExpectAnyToken(source, &mut token) == 0 {
            return None;
        }
        if streq(&token.string, c"}") {
            break;
        }
    }
    //
    if founddefault == 0 {
        SourceWarning!(source, c"switch without default\n");
        seps.push(fuzzyseperator_t { index, value: MAX_INVENTORYVALUE, weight: 0.0, ..Default::default() });
    }
    //
    let mut first: Option<Box<fuzzyseperator_t>> = None;
    while let Some(mut fs) = seps.pop() {
        fs.next = first;
        first = Some(Box::new(fs));
    }
    first
}

pub(crate) fn ReadWeightConfig(
    filename: &CStr,
    weightai: &mut WeightState,
    precomp: &mut Precomp,
) -> Option<WeightCfg> {
    let mut token: token_t = q3zero::zeroed();
    let reload = LibVarGetValue(c"bot_reloadcharacters") != 0.0;

    if !reload {
        let found = weightai.weightFileList.iter().position(|c| c.as_ref().is_some_and(|c| cstr(&c.filename) == filename));
        if found.is_some() {
            //botimport.Print( PRT_MESSAGE, "retained %s\n", filename );
            return found;
        }
        let full = weightai.weightFileList.len() >= MAX_WEIGHT_FILES
            && weightai.weightFileList.iter().all(|c| c.is_some());
        if full {
            bprint!(PRT_ERROR, c"weightFileList was full trying to load %s\n", filename);
            return None;
        }
    }

    PC_SetBaseFolder(BOTFILESBASEFOLDER, precomp);
    let Some(mut source) = LoadSourceFile(filename, precomp) else {
        bprint!(PRT_ERROR, c"counldn't load %s\n", filename);
        return None;
    };
    //
    let mut config = weightconfig_t {
        numweights: 0,
        weights: vec![weight_t::default(); MAX_WEIGHTS as usize],
        filename: [0; MAX_QPATH],
    };
    Q_strncpyz(&mut config.filename, filename);
    //parse the item config file
    while PC_ReadToken(&mut source, &mut token) != 0 {
        if streq(&token.string, c"weight") {
            if config.numweights >= MAX_WEIGHTS {
                SourceWarning!(&source, c"too many fuzzy weights\n");
                break;
            }
            if PC_ExpectTokenType(&mut source, TT_STRING, 0, &mut token) == 0 {
                return None;
            }
            StripDoubleQuotes(&mut token.string);
            let numweights = config.numweights as usize;
            config.weights[numweights].name = Some(CString::from(cstr(&token.string)));
            if PC_ExpectAnyToken(&mut source, &mut token) == 0 {
                return None;
            }
            let mut newindent = qfalse;
            if streq(&token.string, c"{") {
                newindent = qtrue;
                if PC_ExpectAnyToken(&mut source, &mut token) == 0 {
                    return None;
                }
            }
            if streq(&token.string, c"switch") {
                let fs = ReadFuzzySeperators_r(&mut source)?;
                config.weights[numweights].firstseperator = Some(fs);
            } else if streq(&token.string, c"return") {
                let mut fs = fuzzyseperator_t { index: 0, value: MAX_INVENTORYVALUE, ..Default::default() };
                if ReadFuzzyWeight(&mut source, &mut fs) == 0 {
                    return None;
                }
                config.weights[numweights].firstseperator = Some(Box::new(fs));
            } else {
                SourceError!(&source, c"invalid name %s\n", token.string);
                return None;
            }
            if newindent != 0 && PC_ExpectTokenString(&mut source, c"}") == 0 {
                return None;
            }
            config.numweights += 1;
        } else {
            SourceError!(&source, c"invalid name %s\n", token.string);
            return None;
        }
    }
    //free the source at the end of a pass
    drop(source);
    //if the file was located in a pak file
    bprint!(PRT_MESSAGE, c"loaded %s\n", filename);
    //
    let slot = match weightai.weightFileList.iter().position(|c| c.is_none()) {
        Some(n) => n,
        None => {
            weightai.weightFileList.push(None);
            weightai.weightFileList.len() - 1
        }
    };
    weightai.weightFileList[slot] = Some(config);
    //
    Some(slot)
}

/// the weight number of the weight called `name` in the configuration, or -1
pub(crate) fn FindFuzzyWeight(wc: &weightconfig_t, name: &CStr) -> c_int {
    for i in 0..wc.numweights.max(0) {
        if wc.weights[i as usize].name.as_deref() == Some(name) {
            return i;
        }
    }
    -1
}

/// `inventory[index]` (the C reads past the array for an index outside it: 0 here)
#[inline]
fn inv(inventory: &[c_int], index: c_int) -> c_int {
    usize::try_from(index).ok().and_then(|i| inventory.get(i)).copied().unwrap_or(0)
}

pub(crate) fn FuzzyWeight_r(inventory: &[c_int], fs: &fuzzyseperator_t) -> f32 {
    if inv(inventory, fs.index) < fs.value {
        if let Some(child) = &fs.child {
            return FuzzyWeight_r(inventory, child);
        } else {
            return fs.weight;
        }
    } else if let Some(next) = &fs.next {
        if inv(inventory, fs.index) < next.value {
            //first weight
            let w1 = if let Some(child) = &fs.child { FuzzyWeight_r(inventory, child) } else { fs.weight };
            //second weight
            let w2 = if let Some(child) = &next.child { FuzzyWeight_r(inventory, child) } else { next.weight };
            //the scale factor (an int division)
            let scale = inv(inventory, fs.index).wrapping_sub(fs.value).wrapping_div(next.value.wrapping_sub(fs.value))
                as f32;
            //scale between the two weights
            return scale * w1 + (1.0 - scale) * w2;
        }
        return FuzzyWeight_r(inventory, next);
    }
    fs.weight
}

pub(crate) fn FuzzyWeightUndecided_r(inventory: &[c_int], fs: &fuzzyseperator_t) -> f32 {
    if inv(inventory, fs.index) < fs.value {
        if let Some(child) = &fs.child {
            return FuzzyWeightUndecided_r(inventory, child);
        } else {
            return fs.minweight + random() * (fs.maxweight - fs.minweight);
        }
    } else if let Some(next) = &fs.next {
        if inv(inventory, fs.index) < next.value {
            //first weight
            let w1 = if let Some(child) = &fs.child {
                FuzzyWeightUndecided_r(inventory, child)
            } else {
                fs.minweight + random() * (fs.maxweight - fs.minweight)
            };
            //second weight
            let w2 = if let Some(child) = &next.child {
                FuzzyWeight_r(inventory, child)
            } else {
                next.minweight + random() * (next.maxweight - next.minweight)
            };
            //the scale factor (an int division)
            let scale = inv(inventory, fs.index).wrapping_sub(fs.value).wrapping_div(next.value.wrapping_sub(fs.value))
                as f32;
            //scale between the two weights
            return scale * w1 + (1.0 - scale) * w2;
        }
        return FuzzyWeightUndecided_r(inventory, next);
    }
    fs.weight
}

/// the weight `weightnum` of the configuration (the C does not check the
/// number; one with no weight gives 0)
pub(crate) fn FuzzyWeight(inventory: &[c_int], wc: &weightconfig_t, weightnum: c_int) -> f32 {
    match usize::try_from(weightnum).ok().and_then(|i| wc.weights.get(i)).and_then(|w| w.firstseperator.as_deref()) {
        Some(fs) => FuzzyWeight_r(inventory, fs),
        None => 0.0,
    }
}

pub(crate) fn FuzzyWeightUndecided(inventory: &[c_int], wc: &weightconfig_t, weightnum: c_int) -> f32 {
    match usize::try_from(weightnum).ok().and_then(|i| wc.weights.get(i)).and_then(|w| w.firstseperator.as_deref()) {
        Some(fs) => FuzzyWeightUndecided_r(inventory, fs),
        None => 0.0,
    }
}

pub(crate) fn EvolveFuzzySeperator_r(fs: &mut fuzzyseperator_t) {
    if let Some(child) = &mut fs.child {
        EvolveFuzzySeperator_r(child);
    } else if fs.type_ == WT_BALANCE {
        //every once in a while an evolution leap occurs, mutation
        if (random() as f64) < 0.01 {
            fs.weight = (fs.weight as f64 + crandom() * (fs.maxweight - fs.minweight) as f64) as f32;
        } else {
            fs.weight = (fs.weight as f64 + crandom() * (fs.maxweight - fs.minweight) as f64 * 0.5) as f32;
        }
        //modify bounds if necesary because of mutation
        if fs.weight < fs.minweight {
            fs.minweight = fs.weight;
        } else if fs.weight > fs.maxweight {
            fs.maxweight = fs.weight;
        }
    }
    if let Some(next) = &mut fs.next {
        EvolveFuzzySeperator_r(next);
    }
}

pub(crate) fn EvolveWeightConfig(config: &mut weightconfig_t) {
    for i in 0..config.numweights.max(0) as usize {
        if let Some(fs) = &mut config.weights[i].firstseperator {
            EvolveFuzzySeperator_r(fs);
        }
    }
}

pub(crate) fn InterbreedFuzzySeperator_r(
    fs1: &fuzzyseperator_t,
    fs2: &fuzzyseperator_t,
    fsout: &mut fuzzyseperator_t,
) -> c_int {
    if fs1.child.is_some() {
        let (Some(c2), Some(cout)) = (&fs2.child, &mut fsout.child) else {
            bprint!(PRT_ERROR, c"cannot interbreed weight configs, unequal child\n");
            return qfalse;
        };
        // fs2->child twice, as the C
        if InterbreedFuzzySeperator_r(c2, c2, cout) == 0 {
            return qfalse;
        }
    } else if fs1.type_ == WT_BALANCE {
        if fs2.type_ != WT_BALANCE || fsout.type_ != WT_BALANCE {
            bprint!(PRT_ERROR, c"cannot interbreed weight configs, unequal balance\n");
            return qfalse;
        }
        fsout.weight = (fs1.weight + fs2.weight) / 2.0;
        if fsout.weight > fsout.maxweight {
            fsout.maxweight = fsout.weight;
        }
        if fsout.weight > fsout.minweight {
            fsout.minweight = fsout.weight;
        }
    }
    if let Some(n1) = &fs1.next {
        let (Some(n2), Some(nout)) = (&fs2.next, &mut fsout.next) else {
            bprint!(PRT_ERROR, c"cannot interbreed weight configs, unequal next\n");
            return qfalse;
        };
        if InterbreedFuzzySeperator_r(n1, n2, nout) == 0 {
            return qfalse;
        }
    }
    qtrue
}

/// (the parents are copied first: the child may be one of them)
pub(crate) fn InterbreedWeightConfigs(
    config1: WeightCfg,
    config2: WeightCfg,
    configout: WeightCfg,
    weightai: &mut WeightState,
) {
    let (Some(c1), Some(c2)) = (weightai.config(config1).cloned(), weightai.config(config2).cloned()) else {
        return;
    };
    let Some(out) = weightai.weightFileList.get_mut(configout).and_then(|c| c.as_mut()) else {
        return;
    };
    if c1.numweights != c2.numweights || c1.numweights != out.numweights {
        bprint!(PRT_ERROR, c"cannot interbreed weight configs, unequal numweights\n");
        return;
    }
    for i in 0..c1.numweights.max(0) as usize {
        if let (Some(f1), Some(f2), Some(fo)) =
            (&c1.weights[i].firstseperator, &c2.weights[i].firstseperator, &mut out.weights[i].firstseperator)
        {
            InterbreedFuzzySeperator_r(f1, f2, fo);
        }
    }
}

pub(crate) fn BotShutdownWeights(weightai: &mut WeightState) {
    weightai.weightFileList.clear();
}

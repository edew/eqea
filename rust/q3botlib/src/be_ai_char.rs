//! be_ai_char.c: bot characters, the characteristics (skill-dependent
//! numbers and strings) read from botfiles/bots/*_c.c, cached per file and
//! skill, interpolated between skills.
//!
//! Found in the C:
//! - `BotDumpCharacter` logs the float skill with `%d` (a float passed to
//!   an int conversion: what it prints is whatever the int register held);
//!   the port logs `(int)skill`.
//! - `Characteristic_String` with a size of 0 or less copies with a
//!   negative (huge) bound and writes before the buffer; the port copies
//!   nothing then.
//! - A characteristic index of 80 (`MAX_CHARACTERISTICS`) passes the range
//!   check and is stored in the allocation's 81st slot, which nothing reads
//!   (and `BotFreeCharacterStrings` never freed): kept, the port's
//!   `c` has 81 entries.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int, CStr, CString};

use crate::be_interface::BotLibState;
use crate::l_libvar::LibVarGetValue;
use crate::l_precomp::*;
use crate::l_script::StripDoubleQuotes;
use crate::shared::*;
use q3shared::{c_dtoi, c_ftoi};

const MAX_CHARACTERISTICS: c_int = 80;

const CT_INTEGER: c_char = 1;
const CT_FLOAT: c_char = 2;
const CT_STRING: c_char = 3;

const DEFAULT_CHARACTER: &CStr = c"bots/default_c.c";
const BOTFILESBASEFOLDER: &CStr = c"botfiles";
const MAX_CLIENTS: c_int = 64;

/// be_ai_char.c's globals (`BotLibState::character`): the characters,
/// handles 1 to MAX_CLIENTS (slot 0 is unused).
pub struct CharState {
    pub botcharacters: [Option<bot_character_t>; MAX_CLIENTS as usize + 1],
}

impl CharState {
    pub const fn new() -> Self {
        CharState { botcharacters: [const { None }; MAX_CLIENTS as usize + 1] }
    }
}

/// a new character: no characteristics set (the C's cleared allocation: the
/// struct and 80 more characteristics)
fn new_character() -> bot_character_t {
    bot_character_t {
        filename: [0; MAX_QPATH],
        skill: 0.0,
        c: vec![bot_characteristic_t::default(); MAX_CHARACTERISTICS as usize + 1],
    }
}

pub(crate) fn BotCharacterFromHandle(handle: c_int, charai: &CharState) -> Option<&bot_character_t> {
    if handle <= 0 || handle > MAX_CLIENTS {
        bprint!(PRT_FATAL, c"character handle %d out of range\n", handle);
        return None;
    }
    let ch = charai.botcharacters[handle as usize].as_ref();
    if ch.is_none() {
        bprint!(PRT_FATAL, c"invalid character %d\n", handle);
    }
    ch
}

pub(crate) fn BotDumpCharacter(ch: &bot_character_t) {
    Log_Write!(c"%s", ch.filename);
    Log_Write!(c"skill %d\n", c_ftoi(ch.skill));
    Log_Write!(c"{\n");
    for i in 0..MAX_CHARACTERISTICS {
        let c = &ch.c[i as usize];
        match (c.type_, &c.value) {
            (CT_INTEGER, cvalue::Integer(v)) => Log_Write!(c" %4d %d\n", i, *v),
            (CT_FLOAT, cvalue::Float(v)) => Log_Write!(c" %4d %f\n", i, *v),
            (CT_STRING, cvalue::String(v)) => Log_Write!(c" %4d %s\n", i, v.as_c_str()),
            _ => {}
        }
    }
    Log_Write!(c"}\n");
}

pub(crate) fn BotFreeCharacter2(handle: c_int, charai: &mut CharState) {
    if handle <= 0 || handle > MAX_CLIENTS {
        bprint!(PRT_FATAL, c"character handle %d out of range\n", handle);
        return;
    }
    if charai.botcharacters[handle as usize].is_none() {
        bprint!(PRT_FATAL, c"invalid character %d\n", handle);
        return;
    }
    charai.botcharacters[handle as usize] = None;
}

pub(crate) fn BotFreeCharacter(handle: c_int, charai: &mut CharState) {
    if LibVarGetValue(c"bot_reloadcharacters") == 0.0 {
        return;
    }
    BotFreeCharacter2(handle, charai);
}

pub(crate) fn BotDefaultCharacteristics(ch: &mut bot_character_t, defaultch: &bot_character_t) {
    for i in 0..MAX_CHARACTERISTICS as usize {
        let c = &mut ch.c[i];
        let d = &defaultch.c[i];
        if c.type_ != 0 {
            continue;
        }
        if d.type_ == CT_FLOAT || d.type_ == CT_INTEGER || d.type_ == CT_STRING {
            c.type_ = d.type_;
            c.value = d.value.clone();
        }
    }
}

pub(crate) fn BotLoadCharacterFromFile(charfile: &CStr, skill: c_int, precomp: &mut Precomp) -> Option<bot_character_t> {
    let mut token: token_t = q3zero::zeroed();
    let mut foundcharacter = qfalse;

    //a bot character is parsed in two phases
    PC_SetBaseFolder(BOTFILESBASEFOLDER, precomp);
    let Some(mut source) = LoadSourceFile(charfile, precomp) else {
        bprint!(PRT_ERROR, c"counldn't load %s\n", charfile);
        return None;
    };
    let mut ch = new_character();
    strcpy_bounded(&mut ch.filename, &chars(charfile));
    while PC_ReadToken(&mut source, &mut token) != 0 {
        if streq(&token.string, c"skill") {
            if PC_ExpectTokenType(&mut source, TT_NUMBER, 0, &mut token) == 0 {
                return None;
            }
            if PC_ExpectTokenString(&mut source, c"{") == 0 {
                return None;
            }
            //if it's the correct skill
            if skill < 0 || token.intvalue == skill as i64 as u64 {
                foundcharacter = qtrue;
                ch.skill = token.intvalue as f32;
                while PC_ExpectAnyToken(&mut source, &mut token) != 0 {
                    if streq(&token.string, c"}") {
                        break;
                    }
                    if token.type_ != TT_NUMBER || token.subtype & TT_INTEGER == 0 {
                        SourceError!(&source, c"expected integer index, found %s\n", token.string);
                        return None;
                    }
                    let index = token.intvalue as c_int;
                    if index < 0 || index > MAX_CHARACTERISTICS {
                        SourceError!(&source, c"characteristic index out of range [0, %d]\n", MAX_CHARACTERISTICS);
                        return None;
                    }
                    if ch.c[index as usize].type_ != 0 {
                        SourceError!(&source, c"characteristic %d already initialized\n", index);
                        return None;
                    }
                    if PC_ExpectAnyToken(&mut source, &mut token) == 0 {
                        return None;
                    }
                    let c = &mut ch.c[index as usize];
                    if token.type_ == TT_NUMBER {
                        if token.subtype & TT_FLOAT != 0 {
                            c.value = cvalue::Float(token.floatvalue.to_f32());
                            c.type_ = CT_FLOAT;
                        } else {
                            c.value = cvalue::Integer(token.intvalue as c_int);
                            c.type_ = CT_INTEGER;
                        }
                    } else if token.type_ == TT_STRING {
                        StripDoubleQuotes(&mut token.string);
                        c.value = cvalue::String(CString::from(cstr(&token.string)));
                        c.type_ = CT_STRING;
                    } else {
                        SourceError!(&source, c"expected integer, float or string, found %s\n", token.string);
                        return None;
                    }
                }
                break;
            } else {
                let mut indent = 1;
                while indent != 0 {
                    if PC_ExpectAnyToken(&mut source, &mut token) == 0 {
                        return None;
                    }
                    if streq(&token.string, c"{") {
                        indent += 1;
                    } else if streq(&token.string, c"}") {
                        indent -= 1;
                    }
                }
            }
        } else {
            SourceError!(&source, c"unknown definition %s\n", token.string);
            return None;
        }
    }
    drop(source);
    //
    if foundcharacter == 0 {
        return None;
    }
    Some(ch)
}

#[inline]
fn streq(a: &[c_char], b: &CStr) -> bool {
    cstr(a) == b
}

pub(crate) fn BotFindCachedCharacter(charfile: &CStr, skill: f32, charai: &CharState) -> c_int {
    for handle in 1..=MAX_CLIENTS {
        let Some(c) = &charai.botcharacters[handle as usize] else {
            continue;
        };
        if cstr(&c.filename) == charfile && (skill < 0.0 || ((c.skill - skill) as f64).abs() < 0.01) {
            return handle;
        }
    }
    0
}

/// the first free handle, 0 if none
fn free_handle(charai: &CharState) -> c_int {
    let mut handle = 1;
    while handle <= MAX_CLIENTS {
        if charai.botcharacters[handle as usize].is_none() {
            return handle;
        }
        handle += 1;
    }
    0
}

pub(crate) fn BotLoadCachedCharacter(charfile: &CStr, skill: f32, reload: c_int, bl: &mut BotLibState) -> c_int {
    let mut cachedhandle;
    let charai = &mut bl.character;

    //find a free spot for a character
    let handle = free_handle(charai);
    if handle == 0 {
        return 0;
    }
    //try to load a cached character with the given skill
    if reload == 0 {
        cachedhandle = BotFindCachedCharacter(charfile, skill, charai);
        if cachedhandle != 0 {
            bprint!(PRT_MESSAGE, c"loaded cached skill %f from %s\n", skill, charfile);
            return cachedhandle;
        }
    }
    //
    let intskill = c_dtoi(skill as f64 + 0.5);
    //try to load the character with the given skill
    if let Some(ch) = BotLoadCharacterFromFile(charfile, intskill, &mut bl.precomp) {
        bl.character.botcharacters[handle as usize] = Some(ch);
        //
        bprint!(PRT_MESSAGE, c"loaded skill %d from %s\n", intskill, charfile);
        return handle;
    }
    //
    bprint!(PRT_WARNING, c"couldn't find skill %d in %s\n", intskill, charfile);
    //
    if reload == 0 {
        //try to load a cached default character with the given skill
        cachedhandle = BotFindCachedCharacter(DEFAULT_CHARACTER, skill, &bl.character);
        if cachedhandle != 0 {
            bprint!(PRT_MESSAGE, c"loaded cached default skill %d from %s\n", intskill, charfile);
            return cachedhandle;
        }
    }
    //try to load the default character with the given skill
    if let Some(ch) = BotLoadCharacterFromFile(DEFAULT_CHARACTER, intskill, &mut bl.precomp) {
        bl.character.botcharacters[handle as usize] = Some(ch);
        bprint!(PRT_MESSAGE, c"loaded default skill %d from %s\n", intskill, charfile);
        return handle;
    }
    //
    if reload == 0 {
        //try to load a cached character with any skill
        cachedhandle = BotFindCachedCharacter(charfile, -1.0, &bl.character);
        if cachedhandle != 0 {
            let skill = bl.character.botcharacters[cachedhandle as usize].as_ref().map_or(0.0, |c| c.skill);
            bprint!(PRT_MESSAGE, c"loaded cached skill %f from %s\n", skill, charfile);
            return cachedhandle;
        }
    }
    //try to load a character with any skill
    if let Some(ch) = BotLoadCharacterFromFile(charfile, -1, &mut bl.precomp) {
        let skill = ch.skill;
        bl.character.botcharacters[handle as usize] = Some(ch);
        bprint!(PRT_MESSAGE, c"loaded skill %f from %s\n", skill, charfile);
        return handle;
    }
    //
    if reload == 0 {
        //try to load a cached character with any skill
        cachedhandle = BotFindCachedCharacter(DEFAULT_CHARACTER, -1.0, &bl.character);
        if cachedhandle != 0 {
            let skill = bl.character.botcharacters[cachedhandle as usize].as_ref().map_or(0.0, |c| c.skill);
            bprint!(PRT_MESSAGE, c"loaded cached default skill %f from %s\n", skill, charfile);
            return cachedhandle;
        }
    }
    //try to load a character with any skill
    if let Some(ch) = BotLoadCharacterFromFile(DEFAULT_CHARACTER, -1, &mut bl.precomp) {
        let skill = ch.skill;
        bl.character.botcharacters[handle as usize] = Some(ch);
        bprint!(PRT_MESSAGE, c"loaded default skill %f from %s\n", skill, charfile);
        return handle;
    }
    //
    bprint!(PRT_WARNING, c"couldn't load any skill from %s\n", charfile);
    //couldn't load any character
    0
}

pub(crate) fn BotLoadCharacterSkill(charfile: &CStr, skill: f32, bl: &mut BotLibState) -> c_int {
    let defaultch = BotLoadCachedCharacter(DEFAULT_CHARACTER, skill, qfalse, bl);
    let ch = BotLoadCachedCharacter(charfile, skill, c_ftoi(LibVarGetValue(c"bot_reloadcharacters")), bl);

    if defaultch != 0 && ch != 0 && defaultch != ch {
        let charai = &mut bl.character;
        // (the same character: nothing to take over)
        if let (Some(mut c), Some(d)) =
            (charai.botcharacters[ch as usize].take(), charai.botcharacters[defaultch as usize].as_ref())
        {
            BotDefaultCharacteristics(&mut c, d);
            charai.botcharacters[ch as usize] = Some(c);
        }
    }

    ch
}

pub(crate) fn BotInterpolateCharacters(handle1: c_int, handle2: c_int, desiredskill: f32, charai: &mut CharState) -> c_int {
    let ch1 = BotCharacterFromHandle(handle1, charai);
    let ch2 = BotCharacterFromHandle(handle2, charai);
    let (Some(ch1), Some(ch2)) = (ch1, ch2) else {
        return 0;
    };
    //find a free spot for a character
    let handle = free_handle(charai);
    if handle == 0 {
        return 0;
    }
    let mut out = new_character();
    out.skill = desiredskill;
    out.filename = ch1.filename;

    let scale: f32 = (desiredskill - ch1.skill) / (ch2.skill - ch1.skill);
    for i in 0..MAX_CHARACTERISTICS as usize {
        let (c1, c2, o) = (&ch1.c[i], &ch2.c[i], &mut out.c[i]);
        //
        if let (CT_FLOAT, CT_FLOAT, cvalue::Float(f1), cvalue::Float(f2)) = (c1.type_, c2.type_, &c1.value, &c2.value) {
            o.type_ = CT_FLOAT;
            o.value = cvalue::Float(*f1 + (*f2 - *f1) * scale);
        } else if c1.type_ == CT_INTEGER || c1.type_ == CT_STRING {
            o.type_ = c1.type_;
            o.value = c1.value.clone();
        }
    }
    charai.botcharacters[handle as usize] = Some(out);
    handle
}

pub(crate) fn BotLoadCharacter(charfile: &CStr, mut skill: f32, bl: &mut BotLibState) -> c_int {
    let firstskill;
    let secondskill;

    //make sure the skill is in the valid range
    if skill < 1.0 {
        skill = 1.0;
    } else if skill > 5.0 {
        skill = 5.0;
    }
    //skill 1, 4 and 5 should be available in the character files
    if skill == 1.0 || skill == 4.0 || skill == 5.0 {
        return BotLoadCharacterSkill(charfile, skill, bl);
    }
    //check if there's a cached skill
    let mut handle = BotFindCachedCharacter(charfile, skill, &bl.character);
    if handle != 0 {
        bprint!(PRT_MESSAGE, c"loaded cached skill %f from %s\n", skill, charfile);
        return handle;
    }
    if skill < 4.0 {
        //load skill 1 and 4
        firstskill = BotLoadCharacterSkill(charfile, 1.0, bl);
        if firstskill == 0 {
            return 0;
        }
        secondskill = BotLoadCharacterSkill(charfile, 4.0, bl);
        if secondskill == 0 {
            return firstskill;
        }
    } else {
        //load skill 4 and 5
        firstskill = BotLoadCharacterSkill(charfile, 4.0, bl);
        if firstskill == 0 {
            return 0;
        }
        secondskill = BotLoadCharacterSkill(charfile, 5.0, bl);
        if secondskill == 0 {
            return firstskill;
        }
    }
    //interpolate between the two skills
    handle = BotInterpolateCharacters(firstskill, secondskill, skill, &mut bl.character);
    if handle == 0 {
        return 0;
    }
    //write the character to the log file
    if let Some(ch) = &bl.character.botcharacters[handle as usize] {
        BotDumpCharacter(ch);
    }
    //
    handle
}

/// the characteristic of a valid character and index, None (the error
/// printed) otherwise
pub(crate) fn CheckCharacteristicIndex(character: c_int, index: c_int, charai: &CharState) -> Option<&bot_characteristic_t> {
    let ch = BotCharacterFromHandle(character, charai)?;
    if index < 0 || index >= MAX_CHARACTERISTICS {
        bprint!(PRT_ERROR, c"characteristic %d does not exist\n", index);
        return None;
    }
    let c = &ch.c[index as usize];
    if c.type_ == 0 {
        bprint!(PRT_ERROR, c"characteristic %d is not initialized\n", index);
        return None;
    }
    Some(c)
}

pub(crate) fn Characteristic_Float(character: c_int, index: c_int, charai: &mut CharState) -> f32 {
    if BotCharacterFromHandle(character, charai).is_none() {
        return 0.0;
    }
    //check if the index is in range
    let Some(c) = CheckCharacteristicIndex(character, index, charai) else {
        return 0.0;
    };
    match c.value {
        //an integer will be converted to a float
        cvalue::Integer(v) if c.type_ == CT_INTEGER => v as f32,
        //floats are just returned
        cvalue::Float(v) if c.type_ == CT_FLOAT => v,
        //cannot convert a string pointer to a float
        _ => {
            bprint!(PRT_ERROR, c"characteristic %d is not a float\n", index);
            0.0
        }
    }
}

pub(crate) fn Characteristic_BFloat(character: c_int, index: c_int, min: f32, max: f32, charai: &mut CharState) -> f32 {
    if BotCharacterFromHandle(character, charai).is_none() {
        return 0.0;
    }
    if min > max {
        bprint!(PRT_ERROR, c"cannot bound characteristic %d between %f and %f\n", index, min, max);
        return 0.0;
    }
    let value = Characteristic_Float(character, index, charai);
    if value < min {
        return min;
    }
    if value > max {
        return max;
    }
    value
}

pub(crate) fn Characteristic_Integer(character: c_int, index: c_int, charai: &mut CharState) -> c_int {
    if BotCharacterFromHandle(character, charai).is_none() {
        return 0;
    }
    //check if the index is in range
    let Some(c) = CheckCharacteristicIndex(character, index, charai) else {
        return 0;
    };
    match c.value {
        //an integer will just be returned
        cvalue::Integer(v) if c.type_ == CT_INTEGER => v,
        //floats are casted to integers
        cvalue::Float(v) if c.type_ == CT_FLOAT => c_ftoi(v),
        _ => {
            bprint!(PRT_ERROR, c"characteristic %d is not a integer\n", index);
            0
        }
    }
}

pub(crate) fn Characteristic_BInteger(character: c_int, index: c_int, min: c_int, max: c_int, charai: &mut CharState) -> c_int {
    if BotCharacterFromHandle(character, charai).is_none() {
        return 0;
    }
    if min > max {
        bprint!(PRT_ERROR, c"cannot bound characteristic %d between %d and %d\n", index, min, max);
        return 0;
    }
    let value = Characteristic_Integer(character, index, charai);
    if value < min {
        return min;
    }
    if value > max {
        return max;
    }
    value
}

/// size = buf.len()
pub(crate) fn Characteristic_String(character: c_int, index: c_int, buf: &mut [c_char], charai: &mut CharState) {
    if BotCharacterFromHandle(character, charai).is_none() {
        return;
    }
    //check if the index is in range
    let Some(c) = CheckCharacteristicIndex(character, index, charai) else {
        return;
    };
    if let (CT_STRING, cvalue::String(s)) = (c.type_, &c.value) {
        // a size of 0 or less: the C writes before the buffer (module doc)
        if let Some(last) = buf.len().checked_sub(1) {
            // strncpy(buf, string, size - 1), buf[size - 1] = 0
            let src = chars(s);
            for (i, d) in buf[..last].iter_mut().enumerate() {
                *d = if i < src.len() { src[i] } else { 0 };
            }
            buf[last] = 0;
        }
    } else {
        bprint!(PRT_ERROR, c"characteristic %d is not a string\n", index);
    }
}

pub(crate) fn BotShutdownCharacters(charai: &mut CharState) {
    for handle in 1..=MAX_CLIENTS {
        if charai.botcharacters[handle as usize].is_some() {
            BotFreeCharacter2(handle, charai);
        }
    }
}

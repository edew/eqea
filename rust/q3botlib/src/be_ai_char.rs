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
//!   check and is stored in the allocation's 81st slot, which
//!   `BotFreeCharacterStrings` never frees: kept.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int};

use crate::l_libvar::LibVarGetValue;
use crate::l_memory::{FreeMemory, GetClearedMemory, GetMemory};
use crate::l_precomp::*;
use crate::l_script::StripDoubleQuotes;
use crate::shared::*;
use q3shared::{c_dtoi, c_ftoi};

const MAX_CHARACTERISTICS: c_int = 80;

const CT_INTEGER: c_char = 1;
const CT_FLOAT: c_char = 2;
const CT_STRING: c_char = 3;

const DEFAULT_CHARACTER: *mut c_char = cs!("bots/default_c.c");
const BOTFILESBASEFOLDER: *mut c_char = cs!("botfiles");
const MAX_CLIENTS: c_int = 64;

/// be_ai_char.c's globals: the subsystem's state, taken from
/// [`CHARAI`] by its entry points and passed down as the last parameter.
pub struct CharState {
    pub botcharacters: [*mut bot_character_t; MAX_CLIENTS as usize + 1],
}

impl CharState {
    pub const fn new() -> Self {
        CharState { botcharacters: [null_mut(); MAX_CLIENTS as usize + 1] }
    }
}

pub static CHARAI: q3shared::global::Global<CharState> = q3shared::global::Global::new(CharState::new());

/// `&ch->c[i]` (the array runs past the struct, into its allocation)
#[inline]
unsafe fn cc(ch: *mut bot_character_t, i: c_int) -> *mut bot_characteristic_t {
    (std::ptr::addr_of_mut!((*ch).c) as *mut bot_characteristic_t).offset(i as isize)
}

pub(crate) unsafe fn BotCharacterFromHandle(handle: c_int, charai: &mut CharState) -> *mut bot_character_t {
    if handle <= 0 || handle > MAX_CLIENTS {
        bprint!(PRT_FATAL, "character handle %d out of range\n", handle);
        return null_mut();
    }
    if charai.botcharacters[handle as usize].is_null() {
        bprint!(PRT_FATAL, "invalid character %d\n", handle);
        return null_mut();
    }
    charai.botcharacters[handle as usize]
}

pub(crate) unsafe fn BotDumpCharacter(ch: *mut bot_character_t) {
    Log_Write!(c"%s".as_ptr(), (*ch).filename.as_ptr());
    Log_Write!(c"skill %d\n".as_ptr(), c_ftoi((*ch).skill));
    Log_Write!(c"{\n".as_ptr());
    for i in 0..MAX_CHARACTERISTICS {
        let c = cc(ch, i);
        match (*c).type_ {
            CT_INTEGER => Log_Write!(c" %4d %d\n".as_ptr(), i, (*c).value.integer),
            CT_FLOAT => Log_Write!(c" %4d %f\n".as_ptr(), i, (*c).value._float as f64),
            CT_STRING => Log_Write!(c" %4d %s\n".as_ptr(), i, (*c).value.string),
            _ => {}
        }
    }
    Log_Write!(c"}\n".as_ptr());
}

pub(crate) unsafe fn BotFreeCharacterStrings(ch: *mut bot_character_t) {
    for i in 0..MAX_CHARACTERISTICS {
        let c = cc(ch, i);
        if (*c).type_ == CT_STRING {
            FreeMemory((*c).value.string as _);
        }
    }
}

pub(crate) unsafe fn BotFreeCharacter2(handle: c_int, charai: &mut CharState) {
    if handle <= 0 || handle > MAX_CLIENTS {
        bprint!(PRT_FATAL, "character handle %d out of range\n", handle);
        return;
    }
    if charai.botcharacters[handle as usize].is_null() {
        bprint!(PRT_FATAL, "invalid character %d\n", handle);
        return;
    }
    BotFreeCharacterStrings(charai.botcharacters[handle as usize]);
    FreeMemory(charai.botcharacters[handle as usize] as _);
    charai.botcharacters[handle as usize] = null_mut();
}

pub(crate) unsafe fn bot_free_character(handle: c_int, charai: &mut CharState) {
    if LibVarGetValue(cs!("bot_reloadcharacters")) == 0.0 {
        return;
    }
    BotFreeCharacter2(handle, charai);
}

/// `bot_free_character` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotFreeCharacter(handle: c_int) {
    bot_free_character(handle, crate::be_ai_char::CHARAI.get())
}

pub(crate) unsafe fn BotDefaultCharacteristics(ch: *mut bot_character_t, defaultch: *mut bot_character_t) {
    for i in 0..MAX_CHARACTERISTICS {
        let c = cc(ch, i);
        let d = cc(defaultch, i);
        if (*c).type_ != 0 {
            continue;
        }
        if (*d).type_ == CT_FLOAT {
            (*c).type_ = CT_FLOAT;
            (*c).value._float = (*d).value._float;
        } else if (*d).type_ == CT_INTEGER {
            (*c).type_ = CT_INTEGER;
            (*c).value.integer = (*d).value.integer;
        } else if (*d).type_ == CT_STRING {
            (*c).type_ = CT_STRING;
            (*c).value.string = GetMemory((strlen((*d).value.string) + 1) as _) as *mut c_char;
            strcpy((*c).value.string, (*d).value.string);
        }
    }
}

/// The size the C allocates for a character: the struct and 80 more
/// characteristics.
const CHARACTER_SIZE: usize =
    std::mem::size_of::<bot_character_t>() + MAX_CHARACTERISTICS as usize * std::mem::size_of::<bot_characteristic_t>();

unsafe fn fail(source: *mut source_t, ch: *mut bot_character_t) -> *mut bot_character_t {
    FreeSource(source);
    BotFreeCharacterStrings(ch);
    FreeMemory(ch as _);
    null_mut()
}

pub(crate) unsafe fn BotLoadCharacterFromFile(charfile: *mut c_char, skill: c_int) -> *mut bot_character_t {
    let mut token: token_t = std::mem::zeroed();
    let mut foundcharacter = qfalse;

    //a bot character is parsed in two phases
    PC_SetBaseFolder(BOTFILESBASEFOLDER);
    let source = LoadSourceFile(charfile);
    if source.is_null() {
        bprint!(PRT_ERROR, "counldn't load %s\n", charfile);
        return null_mut();
    }
    let ch = GetClearedMemory(CHARACTER_SIZE as _) as *mut bot_character_t;
    strcpy((*ch).filename.as_mut_ptr(), charfile);
    while PC_ReadToken(source, &mut token) != 0 {
        if strcmp(token.string.as_ptr(), c"skill".as_ptr()) == 0 {
            if PC_ExpectTokenType(source, TT_NUMBER, 0, &mut token) == 0 {
                return fail(source, ch);
            }
            if PC_ExpectTokenString(source, cs!("{")) == 0 {
                return fail(source, ch);
            }
            //if it's the correct skill
            if skill < 0 || token.intvalue == skill as i64 as u64 {
                foundcharacter = qtrue;
                (*ch).skill = token.intvalue as f32;
                while PC_ExpectAnyToken(source, &mut token) != 0 {
                    if strcmp(token.string.as_ptr(), c"}".as_ptr()) == 0 {
                        break;
                    }
                    if token.type_ != TT_NUMBER || token.subtype & TT_INTEGER == 0 {
                        SourceError!(source, c"expected integer index, found %s\n".as_ptr(), token.string.as_ptr());
                        return fail(source, ch);
                    }
                    let index = token.intvalue as c_int;
                    if index < 0 || index > MAX_CHARACTERISTICS {
                        SourceError!(
                            source,
                            c"characteristic index out of range [0, %d]\n".as_ptr(),
                            MAX_CHARACTERISTICS
                        );
                        return fail(source, ch);
                    }
                    let c = cc(ch, index);
                    if (*c).type_ != 0 {
                        SourceError!(source, c"characteristic %d already initialized\n".as_ptr(), index);
                        return fail(source, ch);
                    }
                    if PC_ExpectAnyToken(source, &mut token) == 0 {
                        return fail(source, ch);
                    }
                    if token.type_ == TT_NUMBER {
                        if token.subtype & TT_FLOAT != 0 {
                            (*c).value._float = token.floatvalue.to_f32();
                            (*c).type_ = CT_FLOAT;
                        } else {
                            (*c).value.integer = token.intvalue as c_int;
                            (*c).type_ = CT_INTEGER;
                        }
                    } else if token.type_ == TT_STRING {
                        StripDoubleQuotes(token.string.as_mut_ptr());
                        (*c).value.string = GetMemory((strlen(token.string.as_ptr()) + 1) as _) as *mut c_char;
                        strcpy((*c).value.string, token.string.as_ptr());
                        (*c).type_ = CT_STRING;
                    } else {
                        SourceError!(
                            source,
                            c"expected integer, float or string, found %s\n".as_ptr(),
                            token.string.as_ptr()
                        );
                        return fail(source, ch);
                    }
                }
                break;
            } else {
                let mut indent = 1;
                while indent != 0 {
                    if PC_ExpectAnyToken(source, &mut token) == 0 {
                        return fail(source, ch);
                    }
                    if strcmp(token.string.as_ptr(), c"{".as_ptr()) == 0 {
                        indent += 1;
                    } else if strcmp(token.string.as_ptr(), c"}".as_ptr()) == 0 {
                        indent -= 1;
                    }
                }
            }
        } else {
            SourceError!(source, c"unknown definition %s\n".as_ptr(), token.string.as_ptr());
            return fail(source, ch);
        }
    }
    FreeSource(source);
    //
    if foundcharacter == 0 {
        BotFreeCharacterStrings(ch);
        FreeMemory(ch as _);
        return null_mut();
    }
    ch
}

pub(crate) unsafe fn BotFindCachedCharacter(charfile: *mut c_char, skill: f32, charai: &mut CharState) -> c_int {
    for handle in 1..=MAX_CLIENTS {
        let c = charai.botcharacters[handle as usize];
        if c.is_null() {
            continue;
        }
        if strcmp((*c).filename.as_ptr(), charfile) == 0 && (skill < 0.0 || (((*c).skill - skill) as f64).abs() < 0.01)
        {
            return handle;
        }
    }
    0
}

pub(crate) unsafe fn BotLoadCachedCharacter(
    charfile: *mut c_char,
    skill: f32,
    reload: c_int,
    charai: &mut CharState,
) -> c_int {
    let mut cachedhandle;

    //find a free spot for a character
    let mut handle = 1;
    while handle <= MAX_CLIENTS {
        if charai.botcharacters[handle as usize].is_null() {
            break;
        }
        handle += 1;
    }
    if handle > MAX_CLIENTS {
        return 0;
    }
    //try to load a cached character with the given skill
    if reload == 0 {
        cachedhandle = BotFindCachedCharacter(charfile, skill, charai);
        if cachedhandle != 0 {
            bprint!(PRT_MESSAGE, "loaded cached skill %f from %s\n", skill as f64, charfile);
            return cachedhandle;
        }
    }
    //
    let intskill = c_dtoi(skill as f64 + 0.5);
    //try to load the character with the given skill
    let mut ch = BotLoadCharacterFromFile(charfile, intskill);
    if !ch.is_null() {
        charai.botcharacters[handle as usize] = ch;
        //
        bprint!(PRT_MESSAGE, "loaded skill %d from %s\n", intskill, charfile);
        return handle;
    }
    //
    bprint!(PRT_WARNING, "couldn't find skill %d in %s\n", intskill, charfile);
    //
    if reload == 0 {
        //try to load a cached default character with the given skill
        cachedhandle = BotFindCachedCharacter(DEFAULT_CHARACTER, skill, charai);
        if cachedhandle != 0 {
            bprint!(PRT_MESSAGE, "loaded cached default skill %d from %s\n", intskill, charfile);
            return cachedhandle;
        }
    }
    //try to load the default character with the given skill
    ch = BotLoadCharacterFromFile(DEFAULT_CHARACTER, intskill);
    if !ch.is_null() {
        charai.botcharacters[handle as usize] = ch;
        bprint!(PRT_MESSAGE, "loaded default skill %d from %s\n", intskill, charfile);
        return handle;
    }
    //
    if reload == 0 {
        //try to load a cached character with any skill
        cachedhandle = BotFindCachedCharacter(charfile, -1.0, charai);
        if cachedhandle != 0 {
            bprint!(
                PRT_MESSAGE,
                "loaded cached skill %f from %s\n",
                (*charai.botcharacters[cachedhandle as usize]).skill as f64,
                charfile
            );
            return cachedhandle;
        }
    }
    //try to load a character with any skill
    ch = BotLoadCharacterFromFile(charfile, -1);
    if !ch.is_null() {
        charai.botcharacters[handle as usize] = ch;
        bprint!(PRT_MESSAGE, "loaded skill %f from %s\n", (*ch).skill as f64, charfile);
        return handle;
    }
    //
    if reload == 0 {
        //try to load a cached character with any skill
        cachedhandle = BotFindCachedCharacter(DEFAULT_CHARACTER, -1.0, charai);
        if cachedhandle != 0 {
            bprint!(
                PRT_MESSAGE,
                "loaded cached default skill %f from %s\n",
                (*charai.botcharacters[cachedhandle as usize]).skill as f64,
                charfile
            );
            return cachedhandle;
        }
    }
    //try to load a character with any skill
    ch = BotLoadCharacterFromFile(DEFAULT_CHARACTER, -1);
    if !ch.is_null() {
        charai.botcharacters[handle as usize] = ch;
        bprint!(PRT_MESSAGE, "loaded default skill %f from %s\n", (*ch).skill as f64, charfile);
        return handle;
    }
    //
    bprint!(PRT_WARNING, "couldn't load any skill from %s\n", charfile);
    //couldn't load any character
    0
}

pub(crate) unsafe fn BotLoadCharacterSkill(charfile: *mut c_char, skill: f32, charai: &mut CharState) -> c_int {
    let defaultch = BotLoadCachedCharacter(DEFAULT_CHARACTER, skill, qfalse, charai);
    let ch = BotLoadCachedCharacter(charfile, skill, c_ftoi(LibVarGetValue(cs!("bot_reloadcharacters"))), charai);

    if defaultch != 0 && ch != 0 {
        BotDefaultCharacteristics(charai.botcharacters[ch as usize], charai.botcharacters[defaultch as usize]);
    }

    ch
}

pub(crate) unsafe fn BotInterpolateCharacters(
    handle1: c_int,
    handle2: c_int,
    desiredskill: f32,
    charai: &mut CharState,
) -> c_int {
    let ch1 = BotCharacterFromHandle(handle1, charai);
    let ch2 = BotCharacterFromHandle(handle2, charai);
    if ch1.is_null() || ch2.is_null() {
        return 0;
    }
    //find a free spot for a character
    let mut handle = 1;
    while handle <= MAX_CLIENTS {
        if charai.botcharacters[handle as usize].is_null() {
            break;
        }
        handle += 1;
    }
    if handle > MAX_CLIENTS {
        return 0;
    }
    let out = GetClearedMemory(CHARACTER_SIZE as _) as *mut bot_character_t;
    (*out).skill = desiredskill;
    strcpy((*out).filename.as_mut_ptr(), (*ch1).filename.as_ptr());
    charai.botcharacters[handle as usize] = out;

    let scale: f32 = (desiredskill - (*ch1).skill) / ((*ch2).skill - (*ch1).skill);
    for i in 0..MAX_CHARACTERISTICS {
        let (c1, c2, o) = (cc(ch1, i), cc(ch2, i), cc(out, i));
        //
        if (*c1).type_ == CT_FLOAT && (*c2).type_ == CT_FLOAT {
            (*o).type_ = CT_FLOAT;
            (*o).value._float = (*c1).value._float + ((*c2).value._float - (*c1).value._float) * scale;
        } else if (*c1).type_ == CT_INTEGER {
            (*o).type_ = CT_INTEGER;
            (*o).value.integer = (*c1).value.integer;
        } else if (*c1).type_ == CT_STRING {
            (*o).type_ = CT_STRING;
            (*o).value.string = GetMemory((strlen((*c1).value.string) + 1) as _) as *mut c_char;
            strcpy((*o).value.string, (*c1).value.string);
        }
    }
    handle
}

pub(crate) unsafe fn bot_load_character(charfile: *mut c_char, mut skill: f32, charai: &mut CharState) -> c_int {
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
        return BotLoadCharacterSkill(charfile, skill, charai);
    }
    //check if there's a cached skill
    let mut handle = BotFindCachedCharacter(charfile, skill, charai);
    if handle != 0 {
        bprint!(PRT_MESSAGE, "loaded cached skill %f from %s\n", skill as f64, charfile);
        return handle;
    }
    if skill < 4.0 {
        //load skill 1 and 4
        firstskill = BotLoadCharacterSkill(charfile, 1.0, charai);
        if firstskill == 0 {
            return 0;
        }
        secondskill = BotLoadCharacterSkill(charfile, 4.0, charai);
        if secondskill == 0 {
            return firstskill;
        }
    } else {
        //load skill 4 and 5
        firstskill = BotLoadCharacterSkill(charfile, 4.0, charai);
        if firstskill == 0 {
            return 0;
        }
        secondskill = BotLoadCharacterSkill(charfile, 5.0, charai);
        if secondskill == 0 {
            return firstskill;
        }
    }
    //interpolate between the two skills
    handle = BotInterpolateCharacters(firstskill, secondskill, skill, charai);
    if handle == 0 {
        return 0;
    }
    //write the character to the log file
    BotDumpCharacter(charai.botcharacters[handle as usize]);
    //
    handle
}

/// `bot_load_character` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotLoadCharacter(charfile: *mut c_char, skill: f32) -> c_int {
    bot_load_character(charfile, skill, crate::be_ai_char::CHARAI.get())
}

pub(crate) unsafe fn CheckCharacteristicIndex(character: c_int, index: c_int, charai: &mut CharState) -> c_int {
    let ch = BotCharacterFromHandle(character, charai);
    if ch.is_null() {
        return qfalse;
    }
    if index < 0 || index >= MAX_CHARACTERISTICS {
        bprint!(PRT_ERROR, "characteristic %d does not exist\n", index);
        return qfalse;
    }
    if (*cc(ch, index)).type_ == 0 {
        bprint!(PRT_ERROR, "characteristic %d is not initialized\n", index);
        return qfalse;
    }
    qtrue
}

pub(crate) unsafe fn characteristic_float(character: c_int, index: c_int, charai: &mut CharState) -> f32 {
    let ch = BotCharacterFromHandle(character, charai);
    if ch.is_null() {
        return 0.0;
    }
    //check if the index is in range
    if CheckCharacteristicIndex(character, index, charai) == 0 {
        return 0.0;
    }
    let c = cc(ch, index);
    //an integer will be converted to a float
    if (*c).type_ == CT_INTEGER {
        (*c).value.integer as f32
    }
    //floats are just returned
    else if (*c).type_ == CT_FLOAT {
        (*c).value._float
    }
    //cannot convert a string pointer to a float
    else {
        bprint!(PRT_ERROR, "characteristic %d is not a float\n", index);
        0.0
    }
}

/// `characteristic_float` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn Characteristic_Float(character: c_int, index: c_int) -> f32 {
    characteristic_float(character, index, crate::be_ai_char::CHARAI.get())
}

pub(crate) unsafe fn characteristic_b_float(
    character: c_int,
    index: c_int,
    min: f32,
    max: f32,
    charai: &mut CharState,
) -> f32 {
    let ch = BotCharacterFromHandle(character, charai);
    if ch.is_null() {
        return 0.0;
    }
    if min > max {
        bprint!(PRT_ERROR, "cannot bound characteristic %d between %f and %f\n", index, min as f64, max as f64);
        return 0.0;
    }
    let value = characteristic_float(character, index, charai);
    if value < min {
        return min;
    }
    if value > max {
        return max;
    }
    value
}

/// `characteristic_b_float` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn Characteristic_BFloat(character: c_int, index: c_int, min: f32, max: f32) -> f32 {
    characteristic_b_float(character, index, min, max, crate::be_ai_char::CHARAI.get())
}

pub(crate) unsafe fn characteristic_integer(character: c_int, index: c_int, charai: &mut CharState) -> c_int {
    let ch = BotCharacterFromHandle(character, charai);
    if ch.is_null() {
        return 0;
    }
    //check if the index is in range
    if CheckCharacteristicIndex(character, index, charai) == 0 {
        return 0;
    }
    let c = cc(ch, index);
    //an integer will just be returned
    if (*c).type_ == CT_INTEGER {
        (*c).value.integer
    }
    //floats are casted to integers
    else if (*c).type_ == CT_FLOAT {
        c_ftoi((*c).value._float)
    } else {
        bprint!(PRT_ERROR, "characteristic %d is not a integer\n", index);
        0
    }
}

/// `characteristic_integer` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn Characteristic_Integer(character: c_int, index: c_int) -> c_int {
    characteristic_integer(character, index, crate::be_ai_char::CHARAI.get())
}

pub(crate) unsafe fn characteristic_b_integer(
    character: c_int,
    index: c_int,
    min: c_int,
    max: c_int,
    charai: &mut CharState,
) -> c_int {
    let ch = BotCharacterFromHandle(character, charai);
    if ch.is_null() {
        return 0;
    }
    if min > max {
        bprint!(PRT_ERROR, "cannot bound characteristic %d between %d and %d\n", index, min, max);
        return 0;
    }
    let value = characteristic_integer(character, index, charai);
    if value < min {
        return min;
    }
    if value > max {
        return max;
    }
    value
}

/// `characteristic_b_integer` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn Characteristic_BInteger(character: c_int, index: c_int, min: c_int, max: c_int) -> c_int {
    characteristic_b_integer(character, index, min, max, crate::be_ai_char::CHARAI.get())
}

pub(crate) unsafe fn characteristic_string(
    character: c_int,
    index: c_int,
    buf: *mut c_char,
    size: c_int,
    charai: &mut CharState,
) {
    let ch = BotCharacterFromHandle(character, charai);
    if ch.is_null() {
        return;
    }
    //check if the index is in range
    if CheckCharacteristicIndex(character, index, charai) == 0 {
        return;
    }
    let c = cc(ch, index);
    //an integer will be converted to a float
    if (*c).type_ == CT_STRING {
        // a size of 0 or less: the C writes before the buffer (module doc)
        if size > 0 {
            strncpy(buf, (*c).value.string, (size - 1) as usize);
            *buf.offset((size - 1) as isize) = 0;
        }
    } else {
        bprint!(PRT_ERROR, "characteristic %d is not a string\n", index);
    }
}

/// `characteristic_string` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn Characteristic_String(character: c_int, index: c_int, buf: *mut c_char, size: c_int) {
    characteristic_string(character, index, buf, size, crate::be_ai_char::CHARAI.get())
}

pub(crate) unsafe fn bot_shutdown_characters(charai: &mut CharState) {
    for handle in 1..=MAX_CLIENTS {
        if !charai.botcharacters[handle as usize].is_null() {
            BotFreeCharacter2(handle, charai);
        }
    }
}

/// `bot_shutdown_characters` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotShutdownCharacters() {
    bot_shutdown_characters(crate::be_ai_char::CHARAI.get())
}

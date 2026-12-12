//! be_ai_weap.c: the weapon AI: the weapon and projectile configuration
//! (botfiles/weapons.c, read with l_struct), per-bot weapon states with
//! their fuzzy weapon weights, and the choice of the best fight weapon.
//!
//! Found in the C:
//! - The projectile table's "model" field uses `WEAPON_OFS(model)` (the
//!   offset in weaponinfo_t, 88) for a projectileinfo_t; kept, so a
//!   projectile's model string lands across the end of its name and into
//!   its model, as in the C.
//! - `LoadWeaponConfig` copies the file name with `strncpy` into 64 bytes,
//!   unterminated for a longer name; the port cuts it at 63.
//! - `BotValidWeaponNumber` (and so `BotGetWeaponInfo`) reads
//!   `weaponconfig->numweapons` with no config loaded (a NULL pointer);
//!   the port reports the weapon number out of range. A weapon number
//!   equal to `numweapons` passes the check and reads the weapon info
//!   after the last, which is the projectile infos of the same allocation;
//!   the port (its weapon and projectile infos are two `Vec`s) copies
//!   nothing then.
//! - `BotFreeWeaponWeights` leaves `weaponweightindex` pointing at the
//!   freed block; when `BotLoadWeaponWeights` then fails to read the
//!   weights, freeing the weapon state frees it again. The port clears the
//!   index (and the configuration handle) once freed.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int, CStr};

use crate::be_ai_weight::{FindFuzzyWeight, FreeWeightConfig, FuzzyWeight, ReadWeightConfig, WeightState};
use crate::be_interface::BotLibState;
use crate::l_libvar::{LibVarSet, LibVarString, LibVarValue};
use crate::l_precomp::*;
use crate::l_struct::ReadStructure;
use crate::shared::*;
use q3shared::c_ftoi;

const MAX_CLIENTS: usize = 64;
const BOTFILESBASEFOLDER: &CStr = c"botfiles";

macro_rules! fdef {
    ($name:expr, $t:expr, $max:expr, $set:expr) => {
        fielddef_t { name: $name, type_: $t, maxarray: $max, floatmin: 0.0, floatmax: 0.0, set: $set }
    };
}

/// the field `$f` of a struct, set from a read int, float or string
macro_rules! set_int {
    ($f:ident) => {
        |w, _, v| {
            if let FieldValue::Int(x) = v {
                w.$f = x
            }
        }
    };
}
macro_rules! set_float {
    ($f:ident) => {
        |w, _, v| {
            if let FieldValue::Float(x) = v {
                w.$f = x
            }
        }
    };
}
macro_rules! set_string {
    ($f:ident) => {
        |w, _, v| {
            if let FieldValue::String(x) = v {
                w.$f = x
            }
        }
    };
}
macro_rules! set_vec {
    ($f:ident) => {
        |w, i, v| {
            if let FieldValue::Float(x) = v {
                w.$f[i] = x
            }
        }
    };
}

/// The projectile table's "model" field, whose offset the C takes from
/// weaponinfo_t (`WEAPON_OFS(model)`, 88; module doc): the 80 bytes land
/// at byte 88 of the projectileinfo_t, i.e. in `model[8..80]`, `flags` and
/// `gravity`.
fn set_projectile_model(p: &mut projectileinfo_t, _i: usize, v: FieldValue) {
    if let FieldValue::String(s) = v {
        p.model[8..].copy_from_slice(&s[..72]);
        p.flags = c_int::from_ne_bytes([s[72] as u8, s[73] as u8, s[74] as u8, s[75] as u8]);
        p.gravity = f32::from_ne_bytes([s[76] as u8, s[77] as u8, s[78] as u8, s[79] as u8]);
    }
}

//weapon definition
static weaponinfo_fields: [fielddef_t<weaponinfo_t>; 22] = [
    fdef!(c"number", FT_INT, 0, set_int!(number)),                //weapon number
    fdef!(c"name", FT_STRING, 0, set_string!(name)),              //name of the weapon
    fdef!(c"level", FT_INT, 0, set_int!(level)),
    fdef!(c"model", FT_STRING, 0, set_string!(model)),            //model of the weapon
    fdef!(c"weaponindex", FT_INT, 0, set_int!(weaponindex)),      //index of weapon in inventory
    fdef!(c"flags", FT_INT, 0, set_int!(flags)),                  //special flags
    fdef!(c"projectile", FT_STRING, 0, set_string!(projectile)),  //projectile used by the weapon
    fdef!(c"numprojectiles", FT_INT, 0, set_int!(numprojectiles)), //number of projectiles
    fdef!(c"hspread", FT_FLOAT, 0, set_float!(hspread)),          //horizontal spread of projectiles (degrees from middle)
    fdef!(c"vspread", FT_FLOAT, 0, set_float!(vspread)),          //vertical spread of projectiles (degrees from middle)
    fdef!(c"speed", FT_FLOAT, 0, set_float!(speed)),              //speed of the projectile (0 = instant hit)
    fdef!(c"acceleration", FT_FLOAT, 0, set_float!(acceleration)), //"acceleration" * time (in seconds) + "speed" = projectile speed
    fdef!(c"recoil", FT_FLOAT | FT_ARRAY, 3, set_vec!(recoil)),   //amount of recoil the player gets from the weapon
    fdef!(c"offset", FT_FLOAT | FT_ARRAY, 3, set_vec!(offset)),   //projectile start offset relative to eye and view angles
    fdef!(c"angleoffset", FT_FLOAT | FT_ARRAY, 3, set_vec!(angleoffset)), //offset of the shoot angles relative to the view angles
    fdef!(c"extrazvelocity", FT_FLOAT, 0, set_float!(extrazvelocity)), //extra z velocity the projectile gets
    fdef!(c"ammoamount", FT_INT, 0, set_int!(ammoamount)),        //ammo amount used per shot
    fdef!(c"ammoindex", FT_INT, 0, set_int!(ammoindex)),          //index of ammo in inventory
    fdef!(c"activate", FT_FLOAT, 0, set_float!(activate)),        //time it takes to select the weapon
    fdef!(c"reload", FT_FLOAT, 0, set_float!(reload)),            //time it takes to reload the weapon
    fdef!(c"spinup", FT_FLOAT, 0, set_float!(spinup)),            //time it takes before first shot
    fdef!(c"spindown", FT_FLOAT, 0, set_float!(spindown)),        //time it takes before weapon stops firing
];

//projectile definition
static projectileinfo_fields: [fielddef_t<projectileinfo_t>; 14] = [
    fdef!(c"name", FT_STRING, 0, set_string!(name)),             //name of the projectile
    fdef!(c"model", FT_STRING, 0, set_projectile_model),         //model of the projectile (WEAPON_OFS, as the C)
    fdef!(c"flags", FT_INT, 0, set_int!(flags)),                 //special flags
    fdef!(c"gravity", FT_FLOAT, 0, set_float!(gravity)),         //amount of gravity applied to the projectile [0,1]
    fdef!(c"damage", FT_INT, 0, set_int!(damage)),               //damage of the projectile
    fdef!(c"radius", FT_FLOAT, 0, set_float!(radius)),           //radius of damage
    fdef!(c"visdamage", FT_INT, 0, set_int!(visdamage)),         //damage of the projectile to visible entities
    fdef!(c"damagetype", FT_INT, 0, set_int!(damagetype)),       //type of damage (combination of the DAMAGETYPE_? flags)
    fdef!(c"healthinc", FT_INT, 0, set_int!(healthinc)),         //health increase the owner gets
    fdef!(c"push", FT_FLOAT, 0, set_float!(push)),               //amount a player is pushed away from the projectile impact
    fdef!(c"detonation", FT_FLOAT, 0, set_float!(detonation)),   //time before projectile explodes after fire pressed
    fdef!(c"bounce", FT_FLOAT, 0, set_float!(bounce)),           //amount the projectile bounces
    fdef!(c"bouncefric", FT_FLOAT, 0, set_float!(bouncefric)),   //amount the bounce decreases per bounce
    fdef!(c"bouncestop", FT_FLOAT, 0, set_float!(bouncestop)),   //minimum bounce value before bouncing stops
];

static weaponinfo_struct: structdef_t<weaponinfo_t> = structdef_t { fields: &weaponinfo_fields };
static projectileinfo_struct: structdef_t<projectileinfo_t> = structdef_t { fields: &projectileinfo_fields };

/// be_ai_weap.c's globals (`BotLibState::weap`): the weapon states (handles
/// 1 to MAX_CLIENTS) and the weapon configuration.
pub struct WeapState {
    pub botweaponstates: [Option<bot_weaponstate_t>; MAX_CLIENTS + 1],
    pub weaponconfig: Option<weaponconfig_t>,
}

impl WeapState {
    pub const fn new() -> Self {
        WeapState { botweaponstates: [const { None }; MAX_CLIENTS + 1], weaponconfig: None }
    }
}

pub(crate) fn BotValidWeaponNumber(weaponnum: c_int, weapai: &WeapState) -> c_int {
    // no config: the C reads through NULL (module doc)
    match &weapai.weaponconfig {
        Some(wc) if weaponnum > 0 && weaponnum <= wc.numweapons => qtrue,
        _ => {
            bprint!(PRT_ERROR, "weapon number out of range\n");
            qfalse
        }
    }
}

/// the handle's slot in `botweaponstates`, None (the error printed) if not a weapon state
pub(crate) fn BotWeaponStateFromHandle(handle: c_int, weapai: &WeapState) -> Option<usize> {
    if handle <= 0 || handle > MAX_CLIENTS as c_int {
        bprint!(PRT_FATAL, "move state handle %d out of range\n", handle);
        return None;
    }
    if weapai.botweaponstates[handle as usize].is_none() {
        bprint!(PRT_FATAL, "invalid move state %d\n", handle);
        return None;
    }
    Some(handle as usize)
}

/// the weapon state of a handle `BotWeaponStateFromHandle` gave
#[inline]
fn wstate(weapai: &mut WeapState, h: usize) -> &mut bot_weaponstate_t {
    match weapai.botweaponstates[h].as_mut() {
        Some(ws) => ws,
        None => panic!("weapon state {h} is not allocated"),
    }
}

pub(crate) fn LoadWeaponConfig(filename: &CStr, precomp: &mut Precomp) -> Option<weaponconfig_t> {
    let mut token: token_t = q3zero::zeroed();
    let mut path = [0 as c_char; MAX_PATH as usize];

    let mut max_weaponinfo = c_ftoi(LibVarValue(cs!("max_weaponinfo"), cs!("32")));
    if max_weaponinfo < 0 {
        bprint!(PRT_ERROR, "max_weaponinfo = %d\n", max_weaponinfo);
        max_weaponinfo = 32;
        LibVarSet(cs!("max_weaponinfo"), cs!("32"));
    }
    let mut max_projectileinfo = c_ftoi(LibVarValue(cs!("max_projectileinfo"), cs!("32")));
    if max_projectileinfo < 0 {
        bprint!(PRT_ERROR, "max_projectileinfo = %d\n", max_projectileinfo);
        max_projectileinfo = 32;
        LibVarSet(cs!("max_projectileinfo"), cs!("32"));
    }
    // strncpy into 64 bytes: a longer name is unterminated in the C (module doc)
    strcpy_bounded(&mut path, &chars(filename));
    let path = cstr(&path);
    PC_SetBaseFolder(BOTFILESBASEFOLDER, precomp);
    let Some(mut source) = LoadSourceFile(&path, precomp) else {
        bprint!(PRT_ERROR, "counldn't load %s\n", path);
        return None;
    };
    //initialize weapon config
    let mut wc = weaponconfig_t {
        numweapons: max_weaponinfo,
        numprojectiles: 0,
        projectileinfo: vec![projectileinfo_t::default(); max_projectileinfo as usize],
        weaponinfo: vec![weaponinfo_t::default(); max_weaponinfo as usize],
    };
    //parse the source file
    while PC_ReadToken(&mut source, &mut token) != 0 {
        if cstr(&token.string) == c"weaponinfo" {
            let mut weaponinfo = weaponinfo_t::default();
            if ReadStructure(&mut source, &weaponinfo_struct, &mut weaponinfo) == 0 {
                return None;
            }
            if weaponinfo.number < 0 || weaponinfo.number >= max_weaponinfo {
                bprint!(PRT_ERROR, "weapon info number %d out of range in %s\n", weaponinfo.number, path);
                return None;
            }
            let w = &mut wc.weaponinfo[weaponinfo.number as usize];
            *w = weaponinfo;
            w.valid = qtrue;
        } else if cstr(&token.string) == c"projectileinfo" {
            if wc.numprojectiles >= max_projectileinfo {
                bprint!(PRT_ERROR, "more than %d projectiles defined in %s\n", max_projectileinfo, path);
                return None;
            }
            let p = &mut wc.projectileinfo[wc.numprojectiles as usize];
            *p = projectileinfo_t::default();
            if ReadStructure(&mut source, &projectileinfo_struct, p) == 0 {
                return None;
            }
            wc.numprojectiles += 1;
        } else {
            bprint!(PRT_ERROR, "unknown definition %s in %s\n", token.string, path);
            return None;
        }
    }
    drop(source);
    //fix up weapons
    for i in 0..wc.numweapons as usize {
        if wc.weaponinfo[i].valid == 0 {
            continue;
        }
        if wc.weaponinfo[i].name[0] == 0 {
            bprint!(PRT_ERROR, "weapon %d has no name in %s\n", i as c_int, path);
            return None;
        }
        if wc.weaponinfo[i].projectile[0] == 0 {
            bprint!(PRT_ERROR, "weapon %s has no projectile in %s\n", wc.weaponinfo[i].name, path);
            return None;
        }
        //find the projectile info and copy it to the weapon info
        let mut j = 0;
        while j < wc.numprojectiles {
            let p = wc.projectileinfo[j as usize];
            if cstr(&p.name) == cstr(&wc.weaponinfo[i].projectile) {
                wc.weaponinfo[i].proj = p;
                break;
            }
            j += 1;
        }
        if j == wc.numprojectiles {
            bprint!(PRT_ERROR, "weapon %s uses undefined projectile in %s\n", wc.weaponinfo[i].name, path);
            return None;
        }
    }
    if wc.numweapons == 0 {
        bprint!(PRT_WARNING, "no weapon info loaded\n");
    }
    bprint!(PRT_MESSAGE, "loaded %s\n", path);
    Some(wc)
}

/// per weapon, the index of its fuzzy weight in the weight configuration
pub(crate) fn WeaponWeightIndex(wwc: &weightconfig_t, wc: &weaponconfig_t) -> Vec<c_int> {
    //initialize item weight index
    let mut index = vec![0 as c_int; wc.numweapons.max(0) as usize];

    for i in 0..wc.numweapons.max(0) as usize {
        index[i] = FindFuzzyWeight(wwc, &cstr(&wc.weaponinfo[i].name));
    }
    index
}

pub(crate) fn BotFreeWeaponWeights(weaponstate: c_int, weapai: &mut WeapState, weightai: &mut WeightState) {
    let Some(h) = BotWeaponStateFromHandle(weaponstate, weapai) else {
        return;
    };
    free_weapon_weights(wstate(weapai, h), weightai);
}

fn free_weapon_weights(ws: &mut bot_weaponstate_t, weightai: &mut WeightState) {
    if let Some(cfg) = ws.weaponweightconfig.take() {
        FreeWeightConfig(cfg, weightai);
    }
    // left dangling in the C (module doc)
    ws.weaponweightindex = Vec::new();
}

pub(crate) fn BotLoadWeaponWeights(weaponstate: c_int, filename: &CStr, bl: &mut BotLibState) -> c_int {
    let Some(h) = BotWeaponStateFromHandle(weaponstate, &bl.weap) else {
        return BLERR_CANNOTLOADWEAPONWEIGHTS;
    };
    free_weapon_weights(wstate(&mut bl.weap, h), &mut bl.weight);
    //
    let cfg = ReadWeightConfig(filename, &mut bl.weight, &mut bl.precomp);
    wstate(&mut bl.weap, h).weaponweightconfig = cfg;
    let Some(cfg) = cfg else {
        bprint!(PRT_FATAL, "couldn't load weapon config %s\n", filename);
        return BLERR_CANNOTLOADWEAPONWEIGHTS;
    };
    let Some(wc) = &bl.weap.weaponconfig else {
        return BLERR_CANNOTLOADWEAPONCONFIG;
    };
    let Some(wwc) = bl.weight.config(cfg) else {
        return BLERR_CANNOTLOADWEAPONWEIGHTS;
    };
    let index = WeaponWeightIndex(wwc, wc);
    wstate(&mut bl.weap, h).weaponweightindex = index;
    BLERR_NOERROR
}

pub(crate) fn BotGetWeaponInfo(weaponstate: c_int, weapon: c_int, weaponinfo: &mut weaponinfo_t, weapai: &mut WeapState) {
    if BotValidWeaponNumber(weapon, weapai) == 0 {
        return;
    }
    if BotWeaponStateFromHandle(weaponstate, weapai).is_none() {
        return;
    }
    let Some(wc) = &weapai.weaponconfig else {
        return;
    };
    // numweapons itself passes BotValidWeaponNumber: nothing there (module doc)
    if let Some(w) = wc.weaponinfo.get(weapon as usize) {
        *weaponinfo = *w;
    }
}

pub(crate) fn BotChooseBestFightWeapon(weaponstate: c_int, inventory: &[c_int], bl: &mut BotLibState) -> c_int {
    let Some(h) = BotWeaponStateFromHandle(weaponstate, &bl.weap) else {
        return 0;
    };
    let Some(wc) = &bl.weap.weaponconfig else {
        return 0;
    };
    let Some(ws) = bl.weap.botweaponstates[h].as_ref() else {
        return 0;
    };

    //if the bot has no weapon weight configuration
    let Some(weightcfg) = ws.weaponweightconfig else {
        return 0;
    };
    let Some(weightcfg) = bl.weight.config(weightcfg) else {
        return 0;
    };

    let mut bestweight: f32 = 0.0;
    let mut bestweapon = 0;
    for i in 0..wc.numweapons {
        if wc.weaponinfo[i as usize].valid == 0 {
            continue;
        }
        let Some(&index) = ws.weaponweightindex.get(i as usize) else {
            continue;
        };
        if index < 0 {
            continue;
        }
        let weight = FuzzyWeight(inventory, weightcfg, index);
        if weight > bestweight {
            bestweight = weight;
            bestweapon = i;
        }
    }
    bestweapon
}

pub(crate) fn BotResetWeaponState(weaponstate: c_int, weapai: &mut WeapState) {
    let Some(_h) = BotWeaponStateFromHandle(weaponstate, weapai) else {
        return;
    };
    //Com_Memset(ws, 0, sizeof(bot_weaponstate_t)); (the weight configuration and index are kept)
}

pub(crate) fn BotAllocWeaponState(weapai: &mut WeapState) -> c_int {
    for i in 1..=MAX_CLIENTS {
        if weapai.botweaponstates[i].is_none() {
            weapai.botweaponstates[i] = Some(bot_weaponstate_t::default());
            return i as c_int;
        }
    }
    0
}

pub(crate) fn BotFreeWeaponState(handle: c_int, bl: &mut BotLibState) {
    if handle <= 0 || handle > MAX_CLIENTS as c_int {
        bprint!(PRT_FATAL, "move state handle %d out of range\n", handle);
        return;
    }
    if bl.weap.botweaponstates[handle as usize].is_none() {
        bprint!(PRT_FATAL, "invalid move state %d\n", handle);
        return;
    }
    BotFreeWeaponWeights(handle, &mut bl.weap, &mut bl.weight);
    bl.weap.botweaponstates[handle as usize] = None;
}

pub(crate) fn BotSetupWeaponAI(bl: &mut BotLibState) -> c_int {
    let file = LibVarString(cs!("weaponconfig"), cs!("weapons.c"));
    bl.weap.weaponconfig = LoadWeaponConfig(&file, &mut bl.precomp);
    if bl.weap.weaponconfig.is_none() {
        bprint!(PRT_FATAL, "couldn't load the weapon config\n");
        return BLERR_CANNOTLOADWEAPONCONFIG;
    }
    //
    BLERR_NOERROR
}

pub(crate) fn BotShutdownWeaponAI(bl: &mut BotLibState) {
    bl.weap.weaponconfig = None;

    for i in 1..=MAX_CLIENTS {
        if bl.weap.botweaponstates[i].is_some() {
            BotFreeWeaponState(i as c_int, bl);
        }
    }
}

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
//!   after the last, which is the projectile infos of the same allocation:
//!   kept.
//! - `BotFreeWeaponWeights` leaves `weaponweightindex` pointing at the
//!   freed block; when `BotLoadWeaponWeights` then fails to read the
//!   weights, freeing the weapon state frees it again. The port clears the
//!   pointer once freed.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int, CStr};
use std::mem::{offset_of, size_of};

use crate::l_libvar::{LibVarSet, LibVarString, LibVarValue};
use crate::l_memory::{FreeMemory, GetClearedHunkMemory, GetClearedMemory};
use crate::l_precomp::*;
use crate::l_struct::ReadStructure;
use crate::shared::*;
use q3shared::global::Global;
use q3shared::c_ftoi;

// defined in other botlib files
use crate::be_ai_weight::{FindFuzzyWeight, FreeWeightConfig, FuzzyWeight, ReadWeightConfig};

const MAX_CLIENTS: usize = 64;
const BOTFILESBASEFOLDER: *mut c_char = cs!("botfiles");

const fn fd(name: &'static CStr, offset: usize, type_: c_int, maxarray: c_int) -> fielddef_t {
    fielddef_t {
        name: name.as_ptr() as *mut c_char,
        offset: offset as c_int,
        type_,
        maxarray,
        floatmin: 0.0,
        floatmax: 0.0,
        substruct: null_mut(),
    }
}

const FD_END: fielddef_t = fielddef_t {
    name: null_mut(),
    offset: 0,
    type_: 0,
    maxarray: 0,
    floatmin: 0.0,
    floatmax: 0.0,
    substruct: null_mut(),
};

macro_rules! wofs {
    ($f:ident) => {
        offset_of!(weaponinfo_t, $f)
    };
}
macro_rules! pofs {
    ($f:ident) => {
        offset_of!(projectileinfo_t, $f)
    };
}

// The field tables are Globals only for their address (structdef_t points
// to its fields): ReadStructure reads them, nothing writes them.
//weapon definition
static weaponinfo_fields: Global<[fielddef_t; 23]> = Global::new([
    fd(c"number", wofs!(number), FT_INT, 0),                         //weapon number
    fd(c"name", wofs!(name), FT_STRING, 0),                          //name of the weapon
    fd(c"level", wofs!(level), FT_INT, 0),
    fd(c"model", wofs!(model), FT_STRING, 0),                        //model of the weapon
    fd(c"weaponindex", wofs!(weaponindex), FT_INT, 0),               //index of weapon in inventory
    fd(c"flags", wofs!(flags), FT_INT, 0),                           //special flags
    fd(c"projectile", wofs!(projectile), FT_STRING, 0),              //projectile used by the weapon
    fd(c"numprojectiles", wofs!(numprojectiles), FT_INT, 0),         //number of projectiles
    fd(c"hspread", wofs!(hspread), FT_FLOAT, 0),                     //horizontal spread of projectiles (degrees from middle)
    fd(c"vspread", wofs!(vspread), FT_FLOAT, 0),                     //vertical spread of projectiles (degrees from middle)
    fd(c"speed", wofs!(speed), FT_FLOAT, 0),                         //speed of the projectile (0 = instant hit)
    fd(c"acceleration", wofs!(acceleration), FT_FLOAT, 0),           //"acceleration" * time (in seconds) + "speed" = projectile speed
    fd(c"recoil", wofs!(recoil), FT_FLOAT | FT_ARRAY, 3),            //amount of recoil the player gets from the weapon
    fd(c"offset", wofs!(offset), FT_FLOAT | FT_ARRAY, 3),            //projectile start offset relative to eye and view angles
    fd(c"angleoffset", wofs!(angleoffset), FT_FLOAT | FT_ARRAY, 3),  //offset of the shoot angles relative to the view angles
    fd(c"extrazvelocity", wofs!(extrazvelocity), FT_FLOAT, 0),       //extra z velocity the projectile gets
    fd(c"ammoamount", wofs!(ammoamount), FT_INT, 0),                 //ammo amount used per shot
    fd(c"ammoindex", wofs!(ammoindex), FT_INT, 0),                   //index of ammo in inventory
    fd(c"activate", wofs!(activate), FT_FLOAT, 0),                   //time it takes to select the weapon
    fd(c"reload", wofs!(reload), FT_FLOAT, 0),                       //time it takes to reload the weapon
    fd(c"spinup", wofs!(spinup), FT_FLOAT, 0),                       //time it takes before first shot
    fd(c"spindown", wofs!(spindown), FT_FLOAT, 0),                   //time it takes before weapon stops firing
    FD_END,
]);

//projectile definition
static projectileinfo_fields: Global<[fielddef_t; 15]> = Global::new([
    fd(c"name", pofs!(name), FT_STRING, 0),              //name of the projectile
    fd(c"model", wofs!(model), FT_STRING, 0),            //model of the projectile (WEAPON_OFS, as the C)
    fd(c"flags", pofs!(flags), FT_INT, 0),               //special flags
    fd(c"gravity", pofs!(gravity), FT_FLOAT, 0),         //amount of gravity applied to the projectile [0,1]
    fd(c"damage", pofs!(damage), FT_INT, 0),             //damage of the projectile
    fd(c"radius", pofs!(radius), FT_FLOAT, 0),           //radius of damage
    fd(c"visdamage", pofs!(visdamage), FT_INT, 0),       //damage of the projectile to visible entities
    fd(c"damagetype", pofs!(damagetype), FT_INT, 0),     //type of damage (combination of the DAMAGETYPE_? flags)
    fd(c"healthinc", pofs!(healthinc), FT_INT, 0),       //health increase the owner gets
    fd(c"push", pofs!(push), FT_FLOAT, 0),               //amount a player is pushed away from the projectile impact
    fd(c"detonation", pofs!(detonation), FT_FLOAT, 0),   //time before projectile explodes after fire pressed
    fd(c"bounce", pofs!(bounce), FT_FLOAT, 0),           //amount the projectile bounces
    fd(c"bouncefric", pofs!(bouncefric), FT_FLOAT, 0),   //amount the bounce decreases per bounce
    fd(c"bouncestop", pofs!(bouncestop), FT_FLOAT, 0),   //minimum bounce value before bouncing stops
    FD_END,
]);

static weaponinfo_struct: Global<structdef_t> = Global::new(structdef_t {
    size: size_of::<weaponinfo_t>() as c_int,
    fields: weaponinfo_fields.as_ptr() as *mut fielddef_t,
});
static projectileinfo_struct: Global<structdef_t> = Global::new(structdef_t {
    size: size_of::<projectileinfo_t>() as c_int,
    fields: projectileinfo_fields.as_ptr() as *mut fielddef_t,
});

/// be_ai_weap.c's globals: the subsystem's state, taken from
/// [`WEAPAI`] by its entry points and passed down as the last parameter.
pub struct WeapState {
    pub botweaponstates: [*mut bot_weaponstate_t; MAX_CLIENTS + 1],
    pub weaponconfig: *mut weaponconfig_t,
}

impl WeapState {
    pub const fn new() -> Self {
        WeapState {
            botweaponstates: [null_mut(); MAX_CLIENTS + 1],
            weaponconfig: null_mut(),
        }
    }
}

pub static WEAPAI: q3shared::global::Global<WeapState> = q3shared::global::Global::new(WeapState::new());


pub(crate) unsafe fn BotValidWeaponNumber(weaponnum: c_int, weapai: &mut WeapState) -> c_int {
    // no config: the C reads through NULL (module doc)
    if weapai.weaponconfig.is_null() || weaponnum <= 0 || weaponnum > (*weapai.weaponconfig).numweapons {
        bprint!(PRT_ERROR, "weapon number out of range\n");
        return qfalse;
    }
    qtrue
}

pub(crate) unsafe fn BotWeaponStateFromHandle(handle: c_int, weapai: &mut WeapState) -> *mut bot_weaponstate_t {
    if handle <= 0 || handle > MAX_CLIENTS as c_int {
        bprint!(PRT_FATAL, "move state handle %d out of range\n", handle);
        return null_mut();
    }
    if weapai.botweaponstates[handle as usize].is_null() {
        bprint!(PRT_FATAL, "invalid move state %d\n", handle);
        return null_mut();
    }
    weapai.botweaponstates[handle as usize]
}

pub(crate) unsafe fn LoadWeaponConfig(filename: *mut c_char) -> *mut weaponconfig_t {
    let mut token: token_t = std::mem::zeroed();
    let mut path = [0 as c_char; MAX_PATH as usize];
    let mut weaponinfo: weaponinfo_t = std::mem::zeroed();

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
    strncpy(path.as_mut_ptr(), filename, MAX_PATH as usize);
    // a longer name: unterminated in the C (module doc)
    path[MAX_PATH as usize - 1] = 0;
    let path = path.as_mut_ptr();
    PC_SetBaseFolder(BOTFILESBASEFOLDER);
    let source = LoadSourceFile(path);
    if source.is_null() {
        bprint!(PRT_ERROR, "counldn't load %s\n", path);
        return null_mut();
    }
    //initialize weapon config
    let wc = GetClearedHunkMemory(
        (size_of::<weaponconfig_t>()
            + (max_weaponinfo as usize) * size_of::<weaponinfo_t>()
            + (max_projectileinfo as usize) * size_of::<projectileinfo_t>()) as _,
    ) as *mut weaponconfig_t;
    (*wc).weaponinfo = (wc as *mut u8).add(size_of::<weaponconfig_t>()) as *mut weaponinfo_t;
    (*wc).projectileinfo =
        ((*wc).weaponinfo as *mut u8).add(max_weaponinfo as usize * size_of::<weaponinfo_t>()) as *mut projectileinfo_t;
    (*wc).numweapons = max_weaponinfo;
    (*wc).numprojectiles = 0;
    //parse the source file
    while PC_ReadToken(source, &mut token) != 0 {
        if strcmp(token.string.as_ptr(), c"weaponinfo".as_ptr()) == 0 {
            memzero(&mut weaponinfo);
            if ReadStructure(source, weaponinfo_struct.as_ptr(), &mut weaponinfo as *mut _ as *mut c_char) == 0 {
                FreeMemory(wc as _);
                FreeSource(source);
                return null_mut();
            }
            if weaponinfo.number < 0 || weaponinfo.number >= max_weaponinfo {
                bprint!(PRT_ERROR, "weapon info number %d out of range in %s\n", weaponinfo.number, path);
                FreeMemory(wc as _);
                FreeSource(source);
                return null_mut();
            }
            let w = (*wc).weaponinfo.add(weaponinfo.number as usize);
            std::ptr::copy_nonoverlapping(&weaponinfo, w, 1);
            (*w).valid = qtrue;
        } else if strcmp(token.string.as_ptr(), c"projectileinfo".as_ptr()) == 0 {
            if (*wc).numprojectiles >= max_projectileinfo {
                bprint!(PRT_ERROR, "more than %d projectiles defined in %s\n", max_projectileinfo, path);
                FreeMemory(wc as _);
                FreeSource(source);
                return null_mut();
            }
            let p = (*wc).projectileinfo.add((*wc).numprojectiles as usize);
            memzero(p);
            if ReadStructure(source, projectileinfo_struct.as_ptr(), p as *mut c_char) == 0 {
                FreeMemory(wc as _);
                FreeSource(source);
                return null_mut();
            }
            (*wc).numprojectiles += 1;
        } else {
            bprint!(PRT_ERROR, "unknown definition %s in %s\n", token.string.as_ptr(), path);
            FreeMemory(wc as _);
            FreeSource(source);
            return null_mut();
        }
    }
    FreeSource(source);
    //fix up weapons
    for i in 0..(*wc).numweapons {
        let w = (*wc).weaponinfo.add(i as usize);
        if (*w).valid == 0 {
            continue;
        }
        if (*w).name[0] == 0 {
            bprint!(PRT_ERROR, "weapon %d has no name in %s\n", i, path);
            FreeMemory(wc as _);
            return null_mut();
        }
        if (*w).projectile[0] == 0 {
            bprint!(PRT_ERROR, "weapon %s has no projectile in %s\n", (*w).name.as_ptr(), path);
            FreeMemory(wc as _);
            return null_mut();
        }
        //find the projectile info and copy it to the weapon info
        let mut j = 0;
        while j < (*wc).numprojectiles {
            let p = (*wc).projectileinfo.add(j as usize);
            if strcmp((*p).name.as_ptr(), (*w).projectile.as_ptr()) == 0 {
                std::ptr::copy_nonoverlapping(p, &mut (*w).proj, 1);
                break;
            }
            j += 1;
        }
        if j == (*wc).numprojectiles {
            bprint!(PRT_ERROR, "weapon %s uses undefined projectile in %s\n", (*w).name.as_ptr(), path);
            FreeMemory(wc as _);
            return null_mut();
        }
    }
    if (*wc).numweapons == 0 {
        bprint!(PRT_WARNING, "no weapon info loaded\n");
    }
    bprint!(PRT_MESSAGE, "loaded %s\n", path);
    wc
}

pub(crate) unsafe fn WeaponWeightIndex(wwc: *mut weightconfig_t, wc: *mut weaponconfig_t) -> *mut c_int {
    //initialize item weight index
    let index = GetClearedMemory((size_of::<c_int>() as u64).wrapping_mul((*wc).numweapons as i64 as u64) as _) as *mut c_int;

    for i in 0..(*wc).numweapons.max(0) as usize {
        *index.add(i) = FindFuzzyWeight(wwc, (*(*wc).weaponinfo.add(i)).name.as_mut_ptr());
    }
    index
}

pub(crate) unsafe fn BotFreeWeaponWeights(weaponstate: c_int, weapai: &mut WeapState) {
    let ws = BotWeaponStateFromHandle(weaponstate, weapai);
    if ws.is_null() {
        return;
    }
    if !(*ws).weaponweightconfig.is_null() {
        FreeWeightConfig((*ws).weaponweightconfig);
    }
    if !(*ws).weaponweightindex.is_null() {
        FreeMemory((*ws).weaponweightindex as _);
        // left dangling in the C (module doc)
        (*ws).weaponweightindex = null_mut();
    }
}

pub(crate) unsafe fn bot_load_weapon_weights(weaponstate: c_int, filename: *mut c_char, weapai: &mut WeapState) -> c_int {
    let ws = BotWeaponStateFromHandle(weaponstate, weapai);
    if ws.is_null() {
        return BLERR_CANNOTLOADWEAPONWEIGHTS;
    }
    BotFreeWeaponWeights(weaponstate, weapai);
    //
    (*ws).weaponweightconfig = ReadWeightConfig(filename);
    if (*ws).weaponweightconfig.is_null() {
        bprint!(PRT_FATAL, "couldn't load weapon config %s\n", filename);
        return BLERR_CANNOTLOADWEAPONWEIGHTS;
    }
    if weapai.weaponconfig.is_null() {
        return BLERR_CANNOTLOADWEAPONCONFIG;
    }
    (*ws).weaponweightindex = WeaponWeightIndex((*ws).weaponweightconfig, weapai.weaponconfig);
    BLERR_NOERROR
}

/// `bot_load_weapon_weights` with the state from the Global: an entry to the subsystem
pub(crate) unsafe fn BotLoadWeaponWeights(weaponstate: c_int, filename: *mut c_char) -> c_int {
    bot_load_weapon_weights(weaponstate, filename, unsafe { crate::be_ai_weap::WEAPAI.get() })
}

pub(crate) unsafe fn bot_get_weapon_info(weaponstate: c_int, weapon: c_int, weaponinfo: *mut weaponinfo_t, weapai: &mut WeapState) {
    if BotValidWeaponNumber(weapon, weapai) == 0 {
        return;
    }
    let ws = BotWeaponStateFromHandle(weaponstate, weapai);
    if ws.is_null() {
        return;
    }
    if weapai.weaponconfig.is_null() {
        return;
    }
    std::ptr::copy((*weapai.weaponconfig).weaponinfo.offset(weapon as isize), weaponinfo, 1);
}

/// `bot_get_weapon_info` with the state from the Global: an entry to the subsystem
pub(crate) unsafe fn BotGetWeaponInfo(weaponstate: c_int, weapon: c_int, weaponinfo: *mut weaponinfo_t)  {
    bot_get_weapon_info(weaponstate, weapon, weaponinfo, unsafe { crate::be_ai_weap::WEAPAI.get() })
}

pub(crate) unsafe fn bot_choose_best_fight_weapon(weaponstate: c_int, inventory: *mut c_int, weapai: &mut WeapState) -> c_int {
    let ws = BotWeaponStateFromHandle(weaponstate, weapai);
    if ws.is_null() {
        return 0;
    }
    let wc = weapai.weaponconfig;
    if weapai.weaponconfig.is_null() {
        return 0;
    }

    //if the bot has no weapon weight configuration
    if (*ws).weaponweightconfig.is_null() {
        return 0;
    }

    let mut bestweight: f32 = 0.0;
    let mut bestweapon = 0;
    for i in 0..(*wc).numweapons {
        if (*(*wc).weaponinfo.add(i as usize)).valid == 0 {
            continue;
        }
        let index = *(*ws).weaponweightindex.add(i as usize);
        if index < 0 {
            continue;
        }
        let weight = FuzzyWeight(inventory, (*ws).weaponweightconfig, index);
        if weight > bestweight {
            bestweight = weight;
            bestweapon = i;
        }
    }
    bestweapon
}

/// `bot_choose_best_fight_weapon` with the state from the Global: an entry to the subsystem
pub(crate) unsafe fn BotChooseBestFightWeapon(weaponstate: c_int, inventory: *mut c_int) -> c_int {
    bot_choose_best_fight_weapon(weaponstate, inventory, unsafe { crate::be_ai_weap::WEAPAI.get() })
}

pub(crate) unsafe fn bot_reset_weapon_state(weaponstate: c_int, weapai: &mut WeapState) {
    let ws = BotWeaponStateFromHandle(weaponstate, weapai);
    if ws.is_null() {
        return;
    }
    let weaponweightconfig = (*ws).weaponweightconfig;
    let weaponweightindex = (*ws).weaponweightindex;

    //Com_Memset(ws, 0, sizeof(bot_weaponstate_t));
    (*ws).weaponweightconfig = weaponweightconfig;
    (*ws).weaponweightindex = weaponweightindex;
}

/// `bot_reset_weapon_state` with the state from the Global: an entry to the subsystem
pub(crate) unsafe fn BotResetWeaponState(weaponstate: c_int)  {
    bot_reset_weapon_state(weaponstate, unsafe { crate::be_ai_weap::WEAPAI.get() })
}

pub(crate) unsafe fn bot_alloc_weapon_state(weapai: &mut WeapState) -> c_int {
    for i in 1..=MAX_CLIENTS {
        if weapai.botweaponstates[i].is_null() {
            weapai.botweaponstates[i] = GetClearedMemory(size_of::<bot_weaponstate_t>() as _) as *mut bot_weaponstate_t;
            return i as c_int;
        }
    }
    0
}

/// `bot_alloc_weapon_state` with the state from the Global: an entry to the subsystem
pub(crate) unsafe fn BotAllocWeaponState() -> c_int {
    bot_alloc_weapon_state(unsafe { crate::be_ai_weap::WEAPAI.get() })
}

pub(crate) unsafe fn bot_free_weapon_state(handle: c_int, weapai: &mut WeapState) {
    if handle <= 0 || handle > MAX_CLIENTS as c_int {
        bprint!(PRT_FATAL, "move state handle %d out of range\n", handle);
        return;
    }
    if weapai.botweaponstates[handle as usize].is_null() {
        bprint!(PRT_FATAL, "invalid move state %d\n", handle);
        return;
    }
    BotFreeWeaponWeights(handle, weapai);
    FreeMemory(weapai.botweaponstates[handle as usize] as _);
    weapai.botweaponstates[handle as usize] = null_mut();
}

/// `bot_free_weapon_state` with the state from the Global: an entry to the subsystem
pub(crate) unsafe fn BotFreeWeaponState(handle: c_int)  {
    bot_free_weapon_state(handle, unsafe { crate::be_ai_weap::WEAPAI.get() })
}

pub(crate) unsafe fn bot_setup_weapon_ai(weapai: &mut WeapState) -> c_int {
    let file = LibVarString(cs!("weaponconfig"), cs!("weapons.c"));
    weapai.weaponconfig = LoadWeaponConfig(file);
    if weapai.weaponconfig.is_null() {
        bprint!(PRT_FATAL, "couldn't load the weapon config\n");
        return BLERR_CANNOTLOADWEAPONCONFIG;
    }
    //
    BLERR_NOERROR
}

/// `bot_setup_weapon_ai` with the state from the Global: an entry to the subsystem
pub(crate) unsafe fn BotSetupWeaponAI() -> c_int {
    bot_setup_weapon_ai(unsafe { crate::be_ai_weap::WEAPAI.get() })
}

pub(crate) unsafe fn bot_shutdown_weapon_ai(weapai: &mut WeapState) {
    if !weapai.weaponconfig.is_null() {
        FreeMemory(weapai.weaponconfig as _);
    }
    weapai.weaponconfig = null_mut();

    for i in 1..=MAX_CLIENTS {
        if !weapai.botweaponstates[i].is_null() {
            bot_free_weapon_state(i as c_int, weapai);
        }
    }
}

/// `bot_shutdown_weapon_ai` with the state from the Global: an entry to the subsystem
pub(crate) unsafe fn BotShutdownWeaponAI()  {
    bot_shutdown_weapon_ai(unsafe { crate::be_ai_weap::WEAPAI.get() })
}

//! g_spawn.c: spawning the level's entities from the entity string. The
//! G_Spawn* key lookups in level.spawnVars, the field table that turns
//! key / value pairs into gentity_t fields (`fields`, offsets as the C's
//! FOFS), the table of spawn functions by classname (`spawns`, most of
//! them defined in other files), the parsing of the spawn vars, and
//! worldspawn.
//!
//! Found in the C:
//! - G_ParseField's F_VECTOR case reads the three floats of its local
//!   `vec` whether or not sscanf filled them: a value with fewer than
//!   three numbers stores uninitialised stack. Here `vec` starts at zero,
//!   so the missing components are 0.
//! - G_NewString, on a string ending in a backslash, skips the
//!   terminating NUL (`\` then NUL becomes `\`) and leaves the copy
//!   unterminated in the G_Alloc pool, so whatever follows in the pool
//!   is read as part of it. Defined (the pool is static memory); kept.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

#[no_mangle]
pub unsafe extern "C" fn G_SpawnString(key: *const c_char, defaultString: *const c_char, out: *mut *mut c_char) -> qboolean {
    if level.spawning == 0 {
        *out = defaultString as *mut c_char;
        //		G_Error( "G_SpawnString() called while not spawning" );
    }

    let mut i: c_int = 0;
    while i < level.numSpawnVars {
        if Q_stricmp(key, level.spawnVars[i as usize][0]) == 0 {
            *out = level.spawnVars[i as usize][1];
            return qtrue;
        }
        i += 1;
    }

    *out = defaultString as *mut c_char;
    qfalse
}

#[no_mangle]
pub unsafe extern "C" fn G_SpawnFloat(key: *const c_char, defaultString: *const c_char, out: *mut f32) -> qboolean {
    let mut s: *mut c_char = null_mut();

    let present = G_SpawnString(key, defaultString, &mut s);
    *out = atof(s) as f32;
    present
}

#[no_mangle]
pub unsafe extern "C" fn G_SpawnInt(key: *const c_char, defaultString: *const c_char, out: *mut c_int) -> qboolean {
    let mut s: *mut c_char = null_mut();

    let present = G_SpawnString(key, defaultString, &mut s);
    *out = atoi(s);
    present
}

#[no_mangle]
pub unsafe extern "C" fn G_SpawnVector(key: *const c_char, defaultString: *const c_char, out: *mut f32) -> qboolean {
    let mut s: *mut c_char = null_mut();

    let present = G_SpawnString(key, defaultString, &mut s);
    sscanf(s, c!("%f %f %f"), out, out.add(1), out.add(2));
    present
}

//
// fields are needed for spawning from the entity string
//
pub type fieldtype_t = c_int;
pub const F_INT: fieldtype_t = 0;
pub const F_FLOAT: fieldtype_t = 1;
/// string on disk, pointer in memory, TAG_LEVEL
pub const F_LSTRING: fieldtype_t = 2;
/// string on disk, pointer in memory, TAG_GAME
pub const F_GSTRING: fieldtype_t = 3;
pub const F_VECTOR: fieldtype_t = 4;
pub const F_ANGLEHACK: fieldtype_t = 5;
/// index on disk, pointer in memory
pub const F_ENTITY: fieldtype_t = 6;
/// index on disk, pointer in memory
pub const F_ITEM: fieldtype_t = 7;
/// index on disk, pointer in memory
pub const F_CLIENT: fieldtype_t = 8;
pub const F_IGNORE: fieldtype_t = 9;

#[repr(C)]
#[derive(Copy, Clone)]
pub struct field_t {
    pub name: *mut c_char,
    pub ofs: c_int,
    pub type_: fieldtype_t,
    pub flags: c_int,
}

/// FOFS(x): the offset of a gentity_t field
macro_rules! FOFS {
    ($($f:tt)+) => {
        core::mem::offset_of!(gentity_t, $($f)+) as c_int
    };
}

macro_rules! field {
    ($name:literal, $ofs:expr, $type:expr) => {
        field_t { name: c!($name) as *mut c_char, ofs: $ofs, type_: $type, flags: 0 }
    };
}

#[no_mangle]
pub static mut fields: [field_t; 21] = [
    field!("classname", FOFS!(classname), F_LSTRING),
    field!("origin", FOFS!(s.origin), F_VECTOR),
    field!("model", FOFS!(model), F_LSTRING),
    field!("model2", FOFS!(model2), F_LSTRING),
    field!("spawnflags", FOFS!(spawnflags), F_INT),
    field!("speed", FOFS!(speed), F_FLOAT),
    field!("target", FOFS!(target), F_LSTRING),
    field!("targetname", FOFS!(targetname), F_LSTRING),
    field!("message", FOFS!(message), F_LSTRING),
    field!("team", FOFS!(team), F_LSTRING),
    field!("wait", FOFS!(wait), F_FLOAT),
    field!("random", FOFS!(random), F_FLOAT),
    field!("count", FOFS!(count), F_INT),
    field!("health", FOFS!(health), F_INT),
    field!("light", 0, F_IGNORE),
    field!("dmg", FOFS!(damage), F_INT),
    field!("angles", FOFS!(s.angles), F_VECTOR),
    field!("angle", FOFS!(s.angles), F_ANGLEHACK),
    field!("targetShaderName", FOFS!(targetShaderName), F_LSTRING),
    field!("targetShaderNewName", FOFS!(targetShaderNewName), F_LSTRING),
    field_t { name: null_mut(), ofs: 0, type_: 0, flags: 0 },
];

#[repr(C)]
#[derive(Copy, Clone)]
pub struct spawn_t {
    pub name: *mut c_char,
    pub spawn: Option<unsafe extern "C" fn(ent: *mut gentity_t)>,
}

// The spawn functions of the other C files. No header declares them (the
// C declares them here); they are non-static in their files, so they are
// declared here until those files' ports export them.
extern "C" {
    fn SP_info_player_start(ent: *mut gentity_t);
    fn SP_info_player_deathmatch(ent: *mut gentity_t);
    fn SP_info_player_intermission(ent: *mut gentity_t);

    fn SP_func_plat(ent: *mut gentity_t);
    fn SP_func_static(ent: *mut gentity_t);
    fn SP_func_rotating(ent: *mut gentity_t);
    fn SP_func_bobbing(ent: *mut gentity_t);
    fn SP_func_pendulum(ent: *mut gentity_t);
    fn SP_func_button(ent: *mut gentity_t);
    fn SP_func_door(ent: *mut gentity_t);
    fn SP_func_train(ent: *mut gentity_t);
    fn SP_func_timer(self_: *mut gentity_t);

    fn SP_trigger_always(ent: *mut gentity_t);
    fn SP_trigger_multiple(ent: *mut gentity_t);
    fn SP_trigger_push(ent: *mut gentity_t);
    fn SP_trigger_teleport(ent: *mut gentity_t);
    fn SP_trigger_hurt(ent: *mut gentity_t);

    fn SP_target_remove_powerups(ent: *mut gentity_t);
    fn SP_target_give(ent: *mut gentity_t);
    fn SP_target_delay(ent: *mut gentity_t);
    fn SP_target_speaker(ent: *mut gentity_t);
    fn SP_target_print(ent: *mut gentity_t);
    fn SP_target_laser(self_: *mut gentity_t);
    fn SP_target_score(ent: *mut gentity_t);
    fn SP_target_teleporter(ent: *mut gentity_t);
    fn SP_target_relay(ent: *mut gentity_t);
    fn SP_target_kill(ent: *mut gentity_t);
    fn SP_target_position(ent: *mut gentity_t);
    fn SP_target_location(ent: *mut gentity_t);
    fn SP_target_push(ent: *mut gentity_t);

    fn SP_light(self_: *mut gentity_t);
    fn SP_info_null(self_: *mut gentity_t);
    fn SP_info_notnull(self_: *mut gentity_t);
    fn SP_info_camp(self_: *mut gentity_t);
    fn SP_path_corner(self_: *mut gentity_t);

    fn SP_misc_teleporter_dest(self_: *mut gentity_t);
    fn SP_misc_model(ent: *mut gentity_t);
    fn SP_misc_portal_camera(ent: *mut gentity_t);
    fn SP_misc_portal_surface(ent: *mut gentity_t);

    fn SP_shooter_rocket(ent: *mut gentity_t);
    fn SP_shooter_plasma(ent: *mut gentity_t);
    fn SP_shooter_grenade(ent: *mut gentity_t);
}

#[no_mangle]
pub unsafe extern "C" fn SP_item_botroam(_ent: *mut gentity_t) {}

macro_rules! spawn {
    ($name:literal, $f:expr) => {
        spawn_t { name: c!($name) as *mut c_char, spawn: Some($f) }
    };
}

#[cfg(not(missionpack))]
const NUM_SPAWNS: usize = 49;
#[cfg(missionpack)]
const NUM_SPAWNS: usize = 52;

#[no_mangle]
pub static mut spawns: [spawn_t; NUM_SPAWNS] = [
    // info entities don't do anything at all, but provide positional
    // information for things controlled by other processes
    spawn!("info_player_start", SP_info_player_start),
    spawn!("info_player_deathmatch", SP_info_player_deathmatch),
    spawn!("info_player_intermission", SP_info_player_intermission),
    spawn!("info_null", SP_info_null),
    spawn!("info_notnull", SP_info_notnull), // use target_position instead
    spawn!("info_camp", SP_info_camp),
    spawn!("func_plat", SP_func_plat),
    spawn!("func_button", SP_func_button),
    spawn!("func_door", SP_func_door),
    spawn!("func_static", SP_func_static),
    spawn!("func_rotating", SP_func_rotating),
    spawn!("func_bobbing", SP_func_bobbing),
    spawn!("func_pendulum", SP_func_pendulum),
    spawn!("func_train", SP_func_train),
    spawn!("func_group", SP_info_null),
    spawn!("func_timer", SP_func_timer), // rename trigger_timer?
    // Triggers are brush objects that cause an effect when contacted
    // by a living player, usually involving firing targets.
    // While almost everything could be done with
    // a single trigger class and different targets, triggered effects
    // could not be client side predicted (push and teleport).
    spawn!("trigger_always", SP_trigger_always),
    spawn!("trigger_multiple", SP_trigger_multiple),
    spawn!("trigger_push", SP_trigger_push),
    spawn!("trigger_teleport", SP_trigger_teleport),
    spawn!("trigger_hurt", SP_trigger_hurt),
    // targets perform no action by themselves, but must be triggered
    // by another entity
    spawn!("target_give", SP_target_give),
    spawn!("target_remove_powerups", SP_target_remove_powerups),
    spawn!("target_delay", SP_target_delay),
    spawn!("target_speaker", SP_target_speaker),
    spawn!("target_print", SP_target_print),
    spawn!("target_laser", SP_target_laser),
    spawn!("target_score", SP_target_score),
    spawn!("target_teleporter", SP_target_teleporter),
    spawn!("target_relay", SP_target_relay),
    spawn!("target_kill", SP_target_kill),
    spawn!("target_position", SP_target_position),
    spawn!("target_location", SP_target_location),
    spawn!("target_push", SP_target_push),
    spawn!("light", SP_light),
    spawn!("path_corner", SP_path_corner),
    spawn!("misc_teleporter_dest", SP_misc_teleporter_dest),
    spawn!("misc_model", SP_misc_model),
    spawn!("misc_portal_surface", SP_misc_portal_surface),
    spawn!("misc_portal_camera", SP_misc_portal_camera),
    spawn!("shooter_rocket", SP_shooter_rocket),
    spawn!("shooter_grenade", SP_shooter_grenade),
    spawn!("shooter_plasma", SP_shooter_plasma),
    spawn!("team_CTF_redplayer", SP_team_CTF_redplayer),
    spawn!("team_CTF_blueplayer", SP_team_CTF_blueplayer),
    spawn!("team_CTF_redspawn", SP_team_CTF_redspawn),
    spawn!("team_CTF_bluespawn", SP_team_CTF_bluespawn),
    #[cfg(missionpack)]
    spawn!("team_redobelisk", SP_team_redobelisk),
    #[cfg(missionpack)]
    spawn!("team_blueobelisk", SP_team_blueobelisk),
    #[cfg(missionpack)]
    spawn!("team_neutralobelisk", SP_team_neutralobelisk),
    spawn!("item_botroam", SP_item_botroam),
    spawn_t { name: null_mut(), spawn: None },
];

/*
===============
G_CallSpawn

Finds the spawn function for the entity and calls it,
returning qfalse if not found
===============
*/
#[no_mangle]
pub unsafe extern "C" fn G_CallSpawn(ent: *mut gentity_t) -> qboolean {
    if (*ent).classname.is_null() {
        G_Printf(c!("G_CallSpawn: NULL classname\n"));
        return qfalse;
    }

    // check item spawn functions
    let mut item = (addr_of_mut!(bg_itemlist) as *mut gitem_t).add(1);
    while !(*item).classname.is_null() {
        if strcmp((*item).classname, (*ent).classname) == 0 {
            G_SpawnItem(ent, item);
            return qtrue;
        }
        item = item.add(1);
    }

    // check normal spawn functions
    let mut s = addr_of_mut!(spawns) as *mut spawn_t;
    while !(*s).name.is_null() {
        if strcmp((*s).name, (*ent).classname) == 0 {
            // found it
            if let Some(spawn) = (*s).spawn {
                spawn(ent);
            }
            return qtrue;
        }
        s = s.add(1);
    }
    G_Printf(c!("%s doesn't have a spawn function\n"), (*ent).classname);
    qfalse
}

/*
=============
G_NewString

Builds a copy of the string, translating \n to real linefeeds
so message texts can be multi-line
=============
*/
#[no_mangle]
pub unsafe extern "C" fn G_NewString(string: *const c_char) -> *mut c_char {
    let l: c_int = (strlen(string) + 1) as c_int;

    let newb = G_Alloc(l) as *mut c_char;

    let mut new_p = newb;

    // turn \n into a real linefeed
    let mut i: c_int = 0;
    while i < l {
        if *string.add(i as usize) == b'\\' as c_char && i < l - 1 {
            i += 1;
            if *string.add(i as usize) == b'n' as c_char {
                *new_p = b'\n' as c_char;
            } else {
                *new_p = b'\\' as c_char;
            }
            new_p = new_p.add(1);
        } else {
            *new_p = *string.add(i as usize);
            new_p = new_p.add(1);
        }
        i += 1;
    }

    newb
}

/*
===============
G_ParseField

Takes a key/value pair and sets the binary values
in a gentity
===============
*/
#[no_mangle]
pub unsafe extern "C" fn G_ParseField(key: *const c_char, value: *const c_char, ent: *mut gentity_t) {
    // the C leaves vec uninitialised (see the module doc)
    let mut vec: vec3_t = [0.0; 3];

    let mut f = addr_of_mut!(fields) as *mut field_t;
    while !(*f).name.is_null() {
        if Q_stricmp((*f).name, key) == 0 {
            // found it
            let b = (ent as *mut u8).offset((*f).ofs as isize);

            match (*f).type_ {
                F_LSTRING => {
                    *(b as *mut *mut c_char) = G_NewString(value);
                }
                F_VECTOR => {
                    sscanf(value, c!("%f %f %f"), &mut vec[0] as *mut f32, &mut vec[1] as *mut f32, &mut vec[2] as *mut f32);
                    *(b as *mut f32) = vec[0];
                    *(b as *mut f32).add(1) = vec[1];
                    *(b as *mut f32).add(2) = vec[2];
                }
                F_INT => {
                    *(b as *mut c_int) = atoi(value);
                }
                F_FLOAT => {
                    *(b as *mut f32) = atof(value) as f32;
                }
                F_ANGLEHACK => {
                    let v: f32 = atof(value) as f32;
                    *(b as *mut f32) = 0.0;
                    *(b as *mut f32).add(1) = v;
                    *(b as *mut f32).add(2) = 0.0;
                }
                _ => {}
            }
            return;
        }
        f = f.add(1);
    }
}

static gametypeNames: [&[u8]; 9] = [
    b"ffa\0",
    b"tournament\0",
    b"single\0",
    b"team\0",
    b"ctf\0",
    b"oneflag\0",
    b"obelisk\0",
    b"harvester\0",
    b"teamtournament\0",
];

/*
===================
G_SpawnGEntityFromSpawnVars

Spawn an entity and fill in all of the level fields from
level.spawnVars[], then call the class specfic spawn function
===================
*/
#[no_mangle]
pub unsafe extern "C" fn G_SpawnGEntityFromSpawnVars() {
    let mut i: c_int;
    let mut value: *mut c_char = null_mut();

    // get the next free entity
    let ent = G_Spawn();

    i = 0;
    while i < level.numSpawnVars {
        G_ParseField(level.spawnVars[i as usize][0], level.spawnVars[i as usize][1], ent);
        i += 1;
    }

    // check for "notsingle" flag
    if g_gametype.integer == GT_SINGLE_PLAYER as c_int {
        G_SpawnInt(c!("notsingle"), c!("0"), &mut i);
        if i != 0 {
            G_FreeEntity(ent);
            return;
        }
    }
    // check for "notteam" flag (GT_FFA, GT_TOURNAMENT, GT_SINGLE_PLAYER)
    if g_gametype.integer >= GT_TEAM as c_int {
        G_SpawnInt(c!("notteam"), c!("0"), &mut i);
        if i != 0 {
            G_FreeEntity(ent);
            return;
        }
    } else {
        G_SpawnInt(c!("notfree"), c!("0"), &mut i);
        if i != 0 {
            G_FreeEntity(ent);
            return;
        }
    }

    #[cfg(missionpack)]
    {
        G_SpawnInt(c!("notta"), c!("0"), &mut i);
        if i != 0 {
            G_FreeEntity(ent);
            return;
        }
    }
    #[cfg(not(missionpack))]
    {
        G_SpawnInt(c!("notq3a"), c!("0"), &mut i);
        if i != 0 {
            G_FreeEntity(ent);
            return;
        }
    }

    if G_SpawnString(c!("gametype"), null(), &mut value) != 0 {
        if g_gametype.integer >= GT_FFA as c_int && g_gametype.integer < GT_MAX_GAME_TYPE as c_int {
            let gametypeName = gametypeNames[g_gametype.integer as usize].as_ptr() as *const c_char;

            let s = strstr(value, gametypeName);
            if s.is_null() {
                G_FreeEntity(ent);
                return;
            }
        }
    }

    // move editor origin to pos
    VectorCopy((*ent).s.origin.as_ptr(), (*ent).s.pos.trBase.as_mut_ptr());
    VectorCopy((*ent).s.origin.as_ptr(), (*ent).r.currentOrigin.as_mut_ptr());

    // if we didn't get a classname, don't bother spawning anything
    if G_CallSpawn(ent) == 0 {
        G_FreeEntity(ent);
    }
}

/*
====================
G_AddSpawnVarToken
====================
*/
#[no_mangle]
pub unsafe extern "C" fn G_AddSpawnVarToken(string: *const c_char) -> *mut c_char {
    let l: c_int = strlen(string) as c_int;
    if level.numSpawnVarChars + l + 1 > MAX_SPAWN_VARS_CHARS {
        G_Error(c!("G_AddSpawnVarToken: MAX_SPAWN_CHARS"));
    }

    let dest = (addr_of_mut!(level.spawnVarChars) as *mut c_char).add(level.numSpawnVarChars as usize);
    memcpy(dest as *mut c_void, string as *const c_void, (l + 1) as usize);

    level.numSpawnVarChars += l + 1;

    dest
}

/*
====================
G_ParseSpawnVars

Parses a brace bounded set of key / value pairs out of the
level's entity strings into level.spawnVars[]

This does not actually spawn an entity.
====================
*/
#[no_mangle]
pub unsafe extern "C" fn G_ParseSpawnVars() -> qboolean {
    let mut keyname = [0 as c_char; MAX_TOKEN_CHARS as usize];
    let mut com_token = [0 as c_char; MAX_TOKEN_CHARS as usize];

    level.numSpawnVars = 0;
    level.numSpawnVarChars = 0;

    // parse the opening brace
    if trap_GetEntityToken(com_token.as_mut_ptr(), size_of_val(&com_token) as c_int) == 0 {
        // end of spawn string
        return qfalse;
    }
    if com_token[0] != b'{' as c_char {
        G_Error(c!("G_ParseSpawnVars: found %s when expecting {"), com_token.as_ptr());
    }

    // go through all the key / value pairs
    loop {
        // parse key
        if trap_GetEntityToken(keyname.as_mut_ptr(), size_of_val(&keyname) as c_int) == 0 {
            G_Error(c!("G_ParseSpawnVars: EOF without closing brace"));
        }

        if keyname[0] == b'}' as c_char {
            break;
        }

        // parse value
        if trap_GetEntityToken(com_token.as_mut_ptr(), size_of_val(&com_token) as c_int) == 0 {
            G_Error(c!("G_ParseSpawnVars: EOF without closing brace"));
        }

        if com_token[0] == b'}' as c_char {
            G_Error(c!("G_ParseSpawnVars: closing brace without data"));
        }
        if level.numSpawnVars == MAX_SPAWN_VARS {
            G_Error(c!("G_ParseSpawnVars: MAX_SPAWN_VARS"));
        }
        let n = level.numSpawnVars as usize;
        level.spawnVars[n][0] = G_AddSpawnVarToken(keyname.as_ptr());
        level.spawnVars[n][1] = G_AddSpawnVarToken(com_token.as_ptr());
        level.numSpawnVars += 1;
    }

    qtrue
}

/*QUAKED worldspawn (0 0 0) ?

Every map should have exactly one worldspawn.
"music"		music wav file
"gravity"	800 is default gravity
"message"	Text to print during connection process
*/
#[no_mangle]
pub unsafe extern "C" fn SP_worldspawn() {
    let mut s: *mut c_char = null_mut();

    G_SpawnString(c!("classname"), c!(""), &mut s);
    if Q_stricmp(s, c!("worldspawn")) != 0 {
        G_Error(c!("SP_worldspawn: The first entity isn't 'worldspawn'"));
    }

    // make some data visible to connecting client
    trap_SetConfigstring(CS_GAME_VERSION as c_int, GAME_VERSION.as_ptr() as *const c_char);

    trap_SetConfigstring(CS_LEVEL_START_TIME as c_int, va(c!("%i"), level.startTime));

    G_SpawnString(c!("music"), c!(""), &mut s);
    trap_SetConfigstring(CS_MUSIC as c_int, s);

    G_SpawnString(c!("message"), c!(""), &mut s);
    trap_SetConfigstring(CS_MESSAGE as c_int, s); // map specific message

    trap_SetConfigstring(CS_MOTD as c_int, addr_of!(g_motd.string) as *const c_char); // message of the day

    G_SpawnString(c!("gravity"), c!("800"), &mut s);
    trap_Cvar_Set(c!("g_gravity"), s);

    G_SpawnString(c!("enableDust"), c!("0"), &mut s);
    trap_Cvar_Set(c!("g_enableDust"), s);

    G_SpawnString(c!("enableBreath"), c!("0"), &mut s);
    trap_Cvar_Set(c!("g_enableBreath"), s);

    let world = (addr_of_mut!(g_entities) as *mut gentity_t).add(ENTITYNUM_WORLD as usize);
    (*world).s.number = ENTITYNUM_WORLD;
    (*world).classname = c!("worldspawn") as *mut c_char;

    // see if we want a warmup time
    trap_SetConfigstring(CS_WARMUP as c_int, c!(""));
    if g_restarted.integer != 0 {
        trap_Cvar_Set(c!("g_restarted"), c!("0"));
        level.warmupTime = 0;
    } else if g_doWarmup.integer != 0 {
        // Turn it on
        level.warmupTime = -1;
        trap_SetConfigstring(CS_WARMUP as c_int, va(c!("%i"), level.warmupTime));
        G_LogPrintf(c!("Warmup:\n"));
    }
}

/*
==============
G_SpawnEntitiesFromString

Parses textual entity definitions out of an entstring and spawns gentities.
==============
*/
#[no_mangle]
pub unsafe extern "C" fn G_SpawnEntitiesFromString() {
    // allow calls to G_Spawn*()
    level.spawning = qtrue;
    level.numSpawnVars = 0;

    // the worldspawn is not an actual entity, but it still
    // has a "spawn" function to perform any global setup
    // needed by a level (setting configstrings or cvars, etc)
    if G_ParseSpawnVars() == 0 {
        G_Error(c!("SpawnEntities: no entities"));
    }
    SP_worldspawn();

    // parse ents
    while G_ParseSpawnVars() != 0 {
        G_SpawnGEntityFromSpawnVars();
    }

    level.spawning = qfalse; // any future calls to G_Spawn*() will be errors
}

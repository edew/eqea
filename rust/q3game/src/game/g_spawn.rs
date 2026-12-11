//! g_spawn.c: spawning the level's entities from the entity string. The
//! G_Spawn* key lookups in level.spawnVars, the field table that turns
//! key / value pairs into gentity_t fields (`fields`, a setter per field
//! where the C has FOFS offsets), the table of spawn functions by classname (`spawns`, most of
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
//!   is read as part of it. Here the copy is terminated (there is no pool
//!   to read on): the string, then nothing.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;
use bg_lib::ScanArg;
use q3core::cstr_raw::cstr;

/// A key or value of the spawn vars: the string at `off` in level.spawnVarChars
fn spawn_str(g: &Game, off: usize) -> &CStr {
    cstr(&g.level.spawnVarChars[off..])
}

pub fn G_SpawnString(key: &CStr, defaultString: &CStr, out: &mut CString, g: &Game) -> qboolean {
    if g.level.spawning == 0 {
        *out = defaultString.to_owned();
        //		G_Error( "G_SpawnString() called while not spawning" );
    }

    let mut i: c_int = 0;
    while i < g.level.numSpawnVars {
        if Q_stricmp(key, spawn_str(g, g.level.spawnVars[i as usize][0])) == 0 {
            *out = spawn_str(g, g.level.spawnVars[i as usize][1]).to_owned();
            return qtrue;
        }
        i += 1;
    }

    *out = defaultString.to_owned();
    qfalse
}

pub fn G_SpawnFloat(key: &CStr, defaultString: &CStr, out: &mut f32, g: &Game) -> qboolean {
    let mut s = CString::default();

    let present = G_SpawnString(key, defaultString, &mut s, g);
    *out = atof(&s);
    present
}

pub fn G_SpawnInt(key: &CStr, defaultString: &CStr, out: &mut c_int, g: &Game) -> qboolean {
    let mut s = CString::default();

    let present = G_SpawnString(key, defaultString, &mut s, g);
    *out = atoi(&s);
    present
}

pub fn G_SpawnVector(key: &CStr, defaultString: &CStr, out: &mut vec3_t, g: &Game) -> qboolean {
    let mut s = CString::default();

    let present = G_SpawnString(key, defaultString, &mut s, g);
    let [x, y, z] = out;
    sscanf(&s, c"%f %f %f", &mut [ScanArg::Float(x), ScanArg::Float(y), ScanArg::Float(z)]);
    present
}

//
// fields are needed for spawning from the entity string
//
/// How a field of gentity_t is set from the string: the C's fieldtype_t
/// with the field's FOFS as a function giving the field.
#[derive(Copy, Clone)]
pub enum fieldtype_t {
    F_INT(fn(&mut gentity_t) -> &mut c_int),
    F_FLOAT(fn(&mut gentity_t) -> &mut f32),
    /// string on disk, pointer in memory, TAG_LEVEL
    F_LSTRING(fn(&mut gentity_t) -> &mut Option<&'static CStr>),
    F_VECTOR(fn(&mut gentity_t) -> &mut vec3_t),
    F_ANGLEHACK(fn(&mut gentity_t) -> &mut vec3_t),
    F_IGNORE,
}
use fieldtype_t::*;

#[derive(Copy, Clone)]
pub struct field_t {
    pub name: &'static CStr,
    pub type_: fieldtype_t,
}

macro_rules! field {
    ($name:literal, $type:expr) => {
        field_t { name: $name, type_: $type }
    };
}

pub static fields: [field_t; 20] = [
    field!(c"classname", F_LSTRING(|e| &mut e.classname)),
    field!(c"origin", F_VECTOR(|e| &mut e.s.origin)),
    field!(c"model", F_LSTRING(|e| &mut e.model)),
    field!(c"model2", F_LSTRING(|e| &mut e.model2)),
    field!(c"spawnflags", F_INT(|e| &mut e.spawnflags)),
    field!(c"speed", F_FLOAT(|e| &mut e.speed)),
    field!(c"target", F_LSTRING(|e| &mut e.target)),
    field!(c"targetname", F_LSTRING(|e| &mut e.targetname)),
    field!(c"message", F_LSTRING(|e| &mut e.message)),
    field!(c"team", F_LSTRING(|e| &mut e.team)),
    field!(c"wait", F_FLOAT(|e| &mut e.wait)),
    field!(c"random", F_FLOAT(|e| &mut e.random)),
    field!(c"count", F_INT(|e| &mut e.count)),
    field!(c"health", F_INT(|e| &mut e.health)),
    field!(c"light", F_IGNORE),
    field!(c"dmg", F_INT(|e| &mut e.damage)),
    field!(c"angles", F_VECTOR(|e| &mut e.s.angles)),
    field!(c"angle", F_ANGLEHACK(|e| &mut e.s.angles)),
    field!(c"targetShaderName", F_LSTRING(|e| &mut e.targetShaderName)),
    field!(c"targetShaderNewName", F_LSTRING(|e| &mut e.targetShaderNewName)),
];

#[derive(Copy, Clone)]
pub struct spawn_t {
    pub name: &'static CStr,
    pub spawn: fn(ent: EntNum, g: &mut Game),
}

pub fn SP_item_botroam(_ent: EntNum, _g: &mut Game) {}

macro_rules! spawn {
    ($name:literal, $f:expr) => {
        spawn_t { name: $name, spawn: $f }
    };
}

pub static spawns: &[spawn_t] = &[
    // info entities don't do anything at all, but provide positional
    // information for things controlled by other processes
    spawn!(c"info_player_start", SP_info_player_start),
    spawn!(c"info_player_deathmatch", SP_info_player_deathmatch),
    spawn!(c"info_player_intermission", SP_info_player_intermission),
    spawn!(c"info_null", SP_info_null),
    spawn!(c"info_notnull", SP_info_notnull), // use target_position instead
    spawn!(c"info_camp", SP_info_camp),
    spawn!(c"func_plat", SP_func_plat),
    spawn!(c"func_button", SP_func_button),
    spawn!(c"func_door", SP_func_door),
    spawn!(c"func_static", SP_func_static),
    spawn!(c"func_rotating", SP_func_rotating),
    spawn!(c"func_bobbing", SP_func_bobbing),
    spawn!(c"func_pendulum", SP_func_pendulum),
    spawn!(c"func_train", SP_func_train),
    spawn!(c"func_group", SP_info_null),
    spawn!(c"func_timer", SP_func_timer), // rename trigger_timer?
    // Triggers are brush objects that cause an effect when contacted
    // by a living player, usually involving firing targets.
    // While almost everything could be done with
    // a single trigger class and different targets, triggered effects
    // could not be client side predicted (push and teleport).
    spawn!(c"trigger_always", SP_trigger_always),
    spawn!(c"trigger_multiple", SP_trigger_multiple),
    spawn!(c"trigger_push", SP_trigger_push),
    spawn!(c"trigger_teleport", SP_trigger_teleport),
    spawn!(c"trigger_hurt", SP_trigger_hurt),
    // targets perform no action by themselves, but must be triggered
    // by another entity
    spawn!(c"target_give", SP_target_give),
    spawn!(c"target_remove_powerups", SP_target_remove_powerups),
    spawn!(c"target_delay", SP_target_delay),
    spawn!(c"target_speaker", SP_target_speaker),
    spawn!(c"target_print", SP_target_print),
    spawn!(c"target_laser", SP_target_laser),
    spawn!(c"target_score", SP_target_score),
    spawn!(c"target_teleporter", SP_target_teleporter),
    spawn!(c"target_relay", SP_target_relay),
    spawn!(c"target_kill", SP_target_kill),
    spawn!(c"target_position", SP_target_position),
    spawn!(c"target_location", SP_target_location),
    spawn!(c"target_push", SP_target_push),
    spawn!(c"light", SP_light),
    spawn!(c"path_corner", SP_path_corner),
    spawn!(c"misc_teleporter_dest", SP_misc_teleporter_dest),
    spawn!(c"misc_model", SP_misc_model),
    spawn!(c"misc_portal_surface", SP_misc_portal_surface),
    spawn!(c"misc_portal_camera", SP_misc_portal_camera),
    spawn!(c"shooter_rocket", SP_shooter_rocket),
    spawn!(c"shooter_grenade", SP_shooter_grenade),
    spawn!(c"shooter_plasma", SP_shooter_plasma),
    spawn!(c"team_CTF_redplayer", SP_team_CTF_redplayer),
    spawn!(c"team_CTF_blueplayer", SP_team_CTF_blueplayer),
    spawn!(c"team_CTF_redspawn", SP_team_CTF_redspawn),
    spawn!(c"team_CTF_bluespawn", SP_team_CTF_bluespawn),
    #[cfg(missionpack)]
    spawn!(c"team_redobelisk", SP_team_redobelisk),
    #[cfg(missionpack)]
    spawn!(c"team_blueobelisk", SP_team_blueobelisk),
    #[cfg(missionpack)]
    spawn!(c"team_neutralobelisk", SP_team_neutralobelisk),
    spawn!(c"item_botroam", SP_item_botroam),
];

/*
===============
G_CallSpawn

Finds the spawn function for the entity and calls it,
returning qfalse if not found
===============
*/
pub fn G_CallSpawn(ent: EntNum, g: &mut Game) -> qboolean {
    let Some(classname) = g.ents[ent].classname else {
        g_printf!(c"G_CallSpawn: NULL classname\n");
        return qfalse;
    };

    // check item spawn functions
    for (item, it) in bg_itemlist.iter().enumerate().skip(1) {
        let Some(item_classname) = it.classname else {
            break;
        };
        if item_classname == classname {
            G_SpawnItem(ent, item, g);
            return qtrue;
        }
    }

    // check normal spawn functions
    for s in spawns {
        if s.name == classname {
            // found it
            (s.spawn)(ent, g);
            return qtrue;
        }
    }
    g_printf!(c"%s doesn't have a spawn function\n", classname);
    qfalse
}

/*
=============
G_NewString

Builds a copy of the string, translating \n to real linefeeds
so message texts can be multi-line
=============
*/
pub fn G_NewString(string: &CStr, g: &mut Game) -> &'static CStr {
    let bytes = string.to_bytes();
    let l: c_int = (bytes.len() + 1) as c_int;

    G_Alloc(l, g);

    let mut newb: Vec<u8> = Vec::with_capacity(bytes.len());

    // turn \n into a real linefeed
    let mut i: usize = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            i += 1;
            if bytes.get(i) == Some(&b'n') {
                newb.push(b'\n');
            } else {
                // (a backslash ending the string ends the copy: see the module doc)
                newb.push(b'\\');
            }
        } else {
            newb.push(bytes[i]);
        }
        i += 1;
    }

    g_mem::intern(&CString::new(newb).unwrap_or_default())
}

/*
===============
G_ParseField

Takes a key/value pair and sets the binary values
in a gentity
===============
*/
pub fn G_ParseField(key: &CStr, value: &CStr, ent: EntNum, g: &mut Game) {
    // the C leaves vec uninitialised (see the module doc)
    let mut vec: vec3_t = [0.0; 3];

    for f in &fields {
        if Q_stricmp(f.name, key) == 0 {
            // found it
            match f.type_ {
                F_LSTRING(field) => {
                    let s = G_NewString(value, g);
                    *field(&mut g.ents[ent]) = Some(s);
                }
                F_VECTOR(field) => {
                    let [x, y, z] = &mut vec;
                    sscanf(value, c"%f %f %f", &mut [ScanArg::Float(x), ScanArg::Float(y), ScanArg::Float(z)]);
                    *field(&mut g.ents[ent]) = vec;
                }
                F_INT(field) => {
                    *field(&mut g.ents[ent]) = atoi(value);
                }
                F_FLOAT(field) => {
                    *field(&mut g.ents[ent]) = atof(value);
                }
                F_ANGLEHACK(field) => {
                    let v: f32 = atof(value);
                    *field(&mut g.ents[ent]) = [0.0, v, 0.0];
                }
                F_IGNORE => {}
            }
            return;
        }
    }
}

static gametypeNames: [&CStr; 9] =
    [c"ffa", c"tournament", c"single", c"team", c"ctf", c"oneflag", c"obelisk", c"harvester", c"teamtournament"];

/*
===================
G_SpawnGEntityFromSpawnVars

Spawn an entity and fill in all of the level fields from
level.spawnVars[], then call the class specfic spawn function
===================
*/
pub fn G_SpawnGEntityFromSpawnVars(g: &mut Game) {
    let mut i: c_int;
    let mut value = CString::default();

    // get the next free entity
    let ent = G_Spawn(g);

    i = 0;
    while i < g.level.numSpawnVars {
        let key = spawn_str(g, g.level.spawnVars[i as usize][0]).to_owned();
        let val = spawn_str(g, g.level.spawnVars[i as usize][1]).to_owned();
        G_ParseField(&key, &val, ent, g);
        i += 1;
    }

    // check for "notsingle" flag
    if g.cv.g_gametype.integer == GT_SINGLE_PLAYER as c_int {
        G_SpawnInt(c"notsingle", c"0", &mut i, g);
        if i != 0 {
            G_FreeEntity(ent, g);
            return;
        }
    }
    // check for "notteam" flag (GT_FFA, GT_TOURNAMENT, GT_SINGLE_PLAYER)
    if g.cv.g_gametype.integer >= GT_TEAM as c_int {
        G_SpawnInt(c"notteam", c"0", &mut i, g);
        if i != 0 {
            G_FreeEntity(ent, g);
            return;
        }
    } else {
        G_SpawnInt(c"notfree", c"0", &mut i, g);
        if i != 0 {
            G_FreeEntity(ent, g);
            return;
        }
    }

    #[cfg(missionpack)]
    {
        G_SpawnInt(c"notta", c"0", &mut i, g);
        if i != 0 {
            G_FreeEntity(ent, g);
            return;
        }
    }
    #[cfg(not(missionpack))]
    {
        G_SpawnInt(c"notq3a", c"0", &mut i, g);
        if i != 0 {
            G_FreeEntity(ent, g);
            return;
        }
    }

    if G_SpawnString(c"gametype", c"", &mut value, g) != 0 {
        if g.cv.g_gametype.integer >= GT_FFA as c_int && g.cv.g_gametype.integer < GT_MAX_GAME_TYPE as c_int {
            let gametypeName = gametypeNames[g.cv.g_gametype.integer as usize].to_bytes();

            // strstr(value, gametypeName)
            let found =
                gametypeName.is_empty() || value.to_bytes().windows(gametypeName.len()).any(|w| w == gametypeName);
            if !found {
                G_FreeEntity(ent, g);
                return;
            }
        }
    }

    // move editor origin to pos
    g.ents[ent].s.pos.trBase = g.ents[ent].s.origin;
    g.ents[ent].r.currentOrigin = g.ents[ent].s.origin;

    // if we didn't get a classname, don't bother spawning anything
    if G_CallSpawn(ent, g) == 0 {
        G_FreeEntity(ent, g);
    }
}

/*
====================
G_AddSpawnVarToken
====================
*/
/// The string's offset in level.spawnVarChars
pub fn G_AddSpawnVarToken(string: &CStr, g: &mut Game) -> usize {
    let l: c_int = string.to_bytes().len() as c_int;
    if g.level.numSpawnVarChars + l + 1 > MAX_SPAWN_VARS_CHARS {
        g_error!(c"G_AddSpawnVarToken: MAX_SPAWN_CHARS");
        return 0;
    }

    let dest = g.level.numSpawnVarChars as usize;
    for (k, b) in string.to_bytes_with_nul().iter().enumerate() {
        g.level.spawnVarChars[dest + k] = *b as c_char;
    }

    g.level.numSpawnVarChars += l + 1;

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
pub fn G_ParseSpawnVars(g: &mut Game) -> qboolean {
    let mut keyname = [0 as c_char; MAX_TOKEN_CHARS as usize];
    let mut com_token = [0 as c_char; MAX_TOKEN_CHARS as usize];

    g.level.numSpawnVars = 0;
    g.level.numSpawnVarChars = 0;

    // parse the opening brace
    if !trap_GetEntityToken(&mut com_token) {
        // end of spawn string
        return qfalse;
    }
    if com_token[0] != b'{' as c_char {
        g_error!(c"G_ParseSpawnVars: found %s when expecting {", cstr(&com_token));
    }

    // go through all the key / value pairs
    loop {
        // parse key
        if !trap_GetEntityToken(&mut keyname) {
            g_error!(c"G_ParseSpawnVars: EOF without closing brace");
        }

        if keyname[0] == b'}' as c_char {
            break;
        }

        // parse value
        if !trap_GetEntityToken(&mut com_token) {
            g_error!(c"G_ParseSpawnVars: EOF without closing brace");
        }

        if com_token[0] == b'}' as c_char {
            g_error!(c"G_ParseSpawnVars: closing brace without data");
        }
        if g.level.numSpawnVars == MAX_SPAWN_VARS {
            g_error!(c"G_ParseSpawnVars: MAX_SPAWN_VARS");
        }
        let n = g.level.numSpawnVars as usize;
        g.level.spawnVars[n][0] = G_AddSpawnVarToken(cstr(&keyname), g);
        g.level.spawnVars[n][1] = G_AddSpawnVarToken(cstr(&com_token), g);
        g.level.numSpawnVars += 1;
    }

    qtrue
}

/*QUAKED worldspawn (0 0 0) ?

Every map should have exactly one worldspawn.
"music"		music wav file
"gravity"	800 is default gravity
"message"	Text to print during connection process
*/
pub fn SP_worldspawn(g: &mut Game) {
    let mut s = CString::default();

    G_SpawnString(c"classname", c"", &mut s, g);
    if Q_stricmp(&s, c"worldspawn") != 0 {
        g_error!(c"SP_worldspawn: The first entity isn't 'worldspawn'");
    }

    // make some data visible to connecting client
    trap_SetConfigstring(CS_GAME_VERSION as c_int, CStr::from_bytes_until_nul(GAME_VERSION).unwrap_or(c""));

    trap_SetConfigstring(CS_LEVEL_START_TIME as c_int, va!(c"%i", g.level.startTime).as_c_str());

    G_SpawnString(c"music", c"", &mut s, g);
    trap_SetConfigstring(CS_MUSIC as c_int, s.as_c_str());

    G_SpawnString(c"message", c"", &mut s, g);
    trap_SetConfigstring(CS_MESSAGE as c_int, s.as_c_str()); // map specific message

    trap_SetConfigstring(CS_MOTD as c_int, cstr(&g.cv.g_motd.string)); // message of the day

    G_SpawnString(c"gravity", c"800", &mut s, g);
    trap_Cvar_Set(c"g_gravity", &s);

    G_SpawnString(c"enableDust", c"0", &mut s, g);
    trap_Cvar_Set(c"g_enableDust", &s);

    G_SpawnString(c"enableBreath", c"0", &mut s, g);
    trap_Cvar_Set(c"g_enableBreath", &s);

    let world = ENTITYNUM_WORLD as usize;
    g.ents[world].s.number = ENTITYNUM_WORLD;
    g.ents[world].classname = Some(c"worldspawn");

    // see if we want a warmup time
    trap_SetConfigstring(CS_WARMUP as c_int, c"");
    if g.cv.g_restarted.integer != 0 {
        trap_Cvar_Set(c"g_restarted", c"0");
        g.level.warmupTime = 0;
    } else if g.cv.g_doWarmup.integer != 0 {
        // Turn it on
        g.level.warmupTime = -1;
        trap_SetConfigstring(CS_WARMUP as c_int, va!(c"%i", g.level.warmupTime).as_c_str());
        g_logprintf!(g, c"Warmup:\n");
    }
}

/*
==============
G_SpawnEntitiesFromString

Parses textual entity definitions out of an entstring and spawns gentities.
==============
*/
pub fn G_SpawnEntitiesFromString(g: &mut Game) {
    // allow calls to G_Spawn*()
    g.level.spawning = qtrue;
    g.level.numSpawnVars = 0;

    // the worldspawn is not an actual entity, but it still
    // has a "spawn" function to perform any global setup
    // needed by a level (setting configstrings or cvars, etc)
    if G_ParseSpawnVars(g) == 0 {
        g_error!(c"SpawnEntities: no entities");
    }
    SP_worldspawn(g);

    // parse ents
    while G_ParseSpawnVars(g) != 0 {
        G_SpawnGEntityFromSpawnVars(g);
    }

    g.level.spawning = qfalse; // any future calls to G_Spawn*() will be errors
}

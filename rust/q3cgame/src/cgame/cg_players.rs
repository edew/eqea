//! cg_players.c: handle the media and animation for player entities. The
//! client info (models, skins, animation.cfg, sounds) parsed from the
//! CS_PLAYERS config strings, loaded now or deferred; the lerped legs,
//! torso and flag animations; the hierarchical angles; and the player's
//! refentities with their powerups, sprites, shadow and splash.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.
//!
//! Found in the C:
//! - CG_ResetPlayerEntity prints the float yaw with `%i`, which reads a
//!   register the call did not set; the port casts it to int.
//! - CG_LoadClientInfo takes the
//!   client number as `ci - cgs.clientinfo`, but CG_NewClientInfo passes it
//!   its `newInfo` on the stack (through CG_SetDeferredClientInfo too), for
//!   which the difference is undefined: in practice a garbage number that no
//!   entity's clientNum is, so that no entity is reset. The port
//!   resets no entity for a ci outside cgs.clientinfo.
//! - The medkit usage fade in CG_Player (missionpack) puts `0xff - c` with c
//!   from -1530 to -1275 in a byte: out of range, undefined; gcc converts it
//!   through int (cvttss2si) and keeps the low byte, as `c_ftoi(..) as byte`
//!   does here.

use super::*;

pub const cg_customSoundNames: [*mut c_char; MAX_CUSTOM_SOUNDS as usize] = {
    let mut a: [*mut c_char; MAX_CUSTOM_SOUNDS as usize] = [null_mut(); MAX_CUSTOM_SOUNDS as usize];
    a[0] = c!("*death1.wav") as *mut c_char;
    a[1] = c!("*death2.wav") as *mut c_char;
    a[2] = c!("*death3.wav") as *mut c_char;
    a[3] = c!("*jump1.wav") as *mut c_char;
    a[4] = c!("*pain25_1.wav") as *mut c_char;
    a[5] = c!("*pain50_1.wav") as *mut c_char;
    a[6] = c!("*pain75_1.wav") as *mut c_char;
    a[7] = c!("*pain100_1.wav") as *mut c_char;
    a[8] = c!("*falling1.wav") as *mut c_char;
    a[9] = c!("*gasp.wav") as *mut c_char;
    a[10] = c!("*drown.wav") as *mut c_char;
    a[11] = c!("*fall1.wav") as *mut c_char;
    a[12] = c!("*taunt.wav") as *mut c_char;
    a
};

/// `&cgs.clientinfo[n]`, unchecked as in C
#[inline(always)]
unsafe fn clientinfo(mut cx: Cx, n: c_int) -> *mut clientInfo_t {
    // wrapping: CG_BreathPuffs forms &cgs.clientinfo[65] for a corpse and
    // never reads it (the C's pointer; .offset() past the array is UB in Rust)
    (addr_of_mut!(cx.cgs.clientinfo) as *mut clientInfo_t).wrapping_offset(n as isize)
}

/// `&cg_entities[n]`
#[inline(always)]
unsafe fn entity(mut cx: Cx, n: c_int) -> *mut centity_t {
    (addr_of_mut!(cx.cg_entities) as *mut centity_t).offset(n as isize)
}

/// the head of a vec3_t inside a struct, as the C's array decays
macro_rules! v {
    ($e:expr) => {
        addr_of_mut!($e) as *mut vec_t
    };
}

pub unsafe extern "C-unwind" fn CG_CustomSound(cx: Cx, mut clientNum: c_int, soundName: *const c_char) -> sfxHandle_t {
    let ci: *mut clientInfo_t;
    let mut i: c_int;

    if *soundName != b'*' as c_char {
        return trap_S_RegisterSound(cstr(soundName), false);
    }

    if clientNum < 0 || clientNum >= MAX_CLIENTS {
        clientNum = 0;
    }
    ci = clientinfo(cx, clientNum);

    i = 0;
    while i < MAX_CUSTOM_SOUNDS && !cg_customSoundNames[i as usize].is_null() {
        if strcmp(soundName, cg_customSoundNames[i as usize]) == 0 {
            return (*ci).sounds[i as usize];
        }
        i += 1;
    }

    cg_error!(c!("Unknown custom sound: %s"), soundName);
    0
}

/*
=============================================================================

CLIENT INFO

=============================================================================
*/

/// Read a configuration file containing animation coutns and rates
/// models/players/visor/animation.cfg, etc
unsafe fn CG_ParseAnimationFile(filename: *const c_char, ci: *mut clientInfo_t) -> qboolean {
    let mut text_p: *mut c_char;
    let mut prev: *mut c_char;
    let len: c_int;
    let mut i: c_int;
    let mut token: *mut c_char;
    let mut fps: f32;
    let mut skip: c_int;
    let mut text = [0 as c_char; 20000];
    let mut f: fileHandle_t = 0;
    let animations: *mut animation_t;

    animations = addr_of_mut!((*ci).animations) as *mut animation_t;
    let anim = |n: c_int| animations.offset(n as isize);

    // load the file
    len = trap_FS_FOpenFile(cstr(filename), Some(&mut f), FS_READ);
    if len <= 0 {
        return qfalse;
    }
    if len as usize >= size_of_val(&text) - 1 {
        cg_printf!(c!("File %s too long\n"), filename);
        return qfalse;
    }
    trap_FS_Read(&mut text[..len as usize], f);
    text[len as usize] = 0;
    trap_FS_FCloseFile(f);

    // parse the text
    text_p = text.as_mut_ptr();
    skip = 0; // quite the compiler warning

    (*ci).footsteps = FOOTSTEP_NORMAL;
    VectorClear(v!((*ci).headOffset));
    (*ci).gender = GENDER_MALE;
    (*ci).fixedlegs = qfalse;
    (*ci).fixedtorso = qfalse;

    // read optional parameters
    loop {
        prev = text_p; // so we can unget
        token = COM_Parse(&mut text_p);
        if token.is_null() {
            break;
        }
        if Q_stricmp(token, c!("footsteps")) == 0 {
            token = COM_Parse(&mut text_p);
            if token.is_null() {
                break;
            }
            if Q_stricmp(token, c!("default")) == 0 || Q_stricmp(token, c!("normal")) == 0 {
                (*ci).footsteps = FOOTSTEP_NORMAL;
            } else if Q_stricmp(token, c!("boot")) == 0 {
                (*ci).footsteps = FOOTSTEP_BOOT;
            } else if Q_stricmp(token, c!("flesh")) == 0 {
                (*ci).footsteps = FOOTSTEP_FLESH;
            } else if Q_stricmp(token, c!("mech")) == 0 {
                (*ci).footsteps = FOOTSTEP_MECH;
            } else if Q_stricmp(token, c!("energy")) == 0 {
                (*ci).footsteps = FOOTSTEP_ENERGY;
            } else {
                cg_printf!(c!("Bad footsteps parm in %s: %s\n"), filename, token);
            }
            continue;
        } else if Q_stricmp(token, c!("headoffset")) == 0 {
            i = 0;
            while i < 3 {
                token = COM_Parse(&mut text_p);
                if token.is_null() {
                    break;
                }
                (*ci).headOffset[i as usize] = atof(token) as f32;
                i += 1;
            }
            continue;
        } else if Q_stricmp(token, c!("sex")) == 0 {
            token = COM_Parse(&mut text_p);
            if token.is_null() {
                break;
            }
            if *token == b'f' as c_char || *token == b'F' as c_char {
                (*ci).gender = GENDER_FEMALE;
            } else if *token == b'n' as c_char || *token == b'N' as c_char {
                (*ci).gender = GENDER_NEUTER;
            } else {
                (*ci).gender = GENDER_MALE;
            }
            continue;
        } else if Q_stricmp(token, c!("fixedlegs")) == 0 {
            (*ci).fixedlegs = qtrue;
            continue;
        } else if Q_stricmp(token, c!("fixedtorso")) == 0 {
            (*ci).fixedtorso = qtrue;
            continue;
        }

        // if it is a number, start parsing animations
        if *token >= b'0' as c_char && *token <= b'9' as c_char {
            text_p = prev; // unget the token
            break;
        }
        com_printf!(c!("unknown token '%s' is %s\n"), token, filename);
    }

    // read information for each frame
    i = 0;
    while i < MAX_ANIMATIONS {
        token = COM_Parse(&mut text_p);
        if *token == 0 {
            if i >= TORSO_GETFLAG && i <= TORSO_NEGATIVE {
                (*anim(i)).firstFrame = (*anim(TORSO_GESTURE)).firstFrame;
                (*anim(i)).frameLerp = (*anim(TORSO_GESTURE)).frameLerp;
                (*anim(i)).initialLerp = (*anim(TORSO_GESTURE)).initialLerp;
                (*anim(i)).loopFrames = (*anim(TORSO_GESTURE)).loopFrames;
                (*anim(i)).numFrames = (*anim(TORSO_GESTURE)).numFrames;
                (*anim(i)).reversed = qfalse as c_int;
                (*anim(i)).flipflop = qfalse as c_int;
                i += 1;
                continue;
            }
            break;
        }
        (*anim(i)).firstFrame = atoi(token);
        // leg only frames are adjusted to not count the upper body only frames
        if i == LEGS_WALKCR {
            skip = (*anim(LEGS_WALKCR)).firstFrame.wrapping_sub((*anim(TORSO_GESTURE)).firstFrame);
        }
        if i >= LEGS_WALKCR && i < TORSO_GETFLAG {
            (*anim(i)).firstFrame = (*anim(i)).firstFrame.wrapping_sub(skip);
        }

        token = COM_Parse(&mut text_p);
        if *token == 0 {
            break;
        }
        (*anim(i)).numFrames = atoi(token);

        (*anim(i)).reversed = qfalse as c_int;
        (*anim(i)).flipflop = qfalse as c_int;
        // if numFrames is negative the animation is reversed
        if (*anim(i)).numFrames < 0 {
            (*anim(i)).numFrames = (*anim(i)).numFrames.wrapping_neg();
            (*anim(i)).reversed = qtrue as c_int;
        }

        token = COM_Parse(&mut text_p);
        if *token == 0 {
            break;
        }
        (*anim(i)).loopFrames = atoi(token);

        token = COM_Parse(&mut text_p);
        if *token == 0 {
            break;
        }
        fps = atof(token) as f32;
        if fps == 0.0 {
            fps = 1.0;
        }
        (*anim(i)).frameLerp = c_ftoi(1000.0 / fps);
        (*anim(i)).initialLerp = c_ftoi(1000.0 / fps);
        i += 1;
    }

    if i != MAX_ANIMATIONS {
        cg_printf!(c!("Error parsing animation file: %s"), filename);
        return qfalse;
    }

    // crouch backward animation
    *anim(LEGS_BACKCR) = *anim(LEGS_WALKCR);
    (*anim(LEGS_BACKCR)).reversed = qtrue as c_int;
    // walk backward animation
    *anim(LEGS_BACKWALK) = *anim(LEGS_WALK);
    (*anim(LEGS_BACKWALK)).reversed = qtrue as c_int;
    // flag moving fast
    (*anim(FLAG_RUN)).firstFrame = 0;
    (*anim(FLAG_RUN)).numFrames = 16;
    (*anim(FLAG_RUN)).loopFrames = 16;
    (*anim(FLAG_RUN)).frameLerp = 1000 / 15;
    (*anim(FLAG_RUN)).initialLerp = 1000 / 15;
    (*anim(FLAG_RUN)).reversed = qfalse as c_int;
    // flag not moving or moving slowly
    (*anim(FLAG_STAND)).firstFrame = 16;
    (*anim(FLAG_STAND)).numFrames = 5;
    (*anim(FLAG_STAND)).loopFrames = 0;
    (*anim(FLAG_STAND)).frameLerp = 1000 / 20;
    (*anim(FLAG_STAND)).initialLerp = 1000 / 20;
    (*anim(FLAG_STAND)).reversed = qfalse as c_int;
    // flag speeding up
    (*anim(FLAG_STAND2RUN)).firstFrame = 16;
    (*anim(FLAG_STAND2RUN)).numFrames = 5;
    (*anim(FLAG_STAND2RUN)).loopFrames = 1;
    (*anim(FLAG_STAND2RUN)).frameLerp = 1000 / 15;
    (*anim(FLAG_STAND2RUN)).initialLerp = 1000 / 15;
    (*anim(FLAG_STAND2RUN)).reversed = qtrue as c_int;
    //
    // new anims changes
    //
    //	animations[TORSO_GETFLAG].flipflop = qtrue;
    //	animations[TORSO_GUARDBASE].flipflop = qtrue;
    //	animations[TORSO_PATROL].flipflop = qtrue;
    //	animations[TORSO_AFFIRMATIVE].flipflop = qtrue;
    //	animations[TORSO_NEGATIVE].flipflop = qtrue;
    //
    qtrue
}

unsafe fn CG_FileExists(filename: *const c_char) -> qboolean {
    let len: c_int;

    len = trap_FS_FOpenFile(cstr(filename), None, FS_READ);
    if len > 0 {
        return qtrue;
    }
    qfalse
}

unsafe fn CG_FindClientModelFile(
    cx: Cx,
    filename: *mut c_char,
    length: c_int,
    ci: *mut clientInfo_t,
    teamName: *const c_char,
    modelName: *const c_char,
    skinName: *const c_char,
    base: *const c_char,
    ext: *const c_char,
) -> qboolean {
    let team: *const c_char;
    let mut charactersFolder: *const c_char;
    let mut i: c_int;

    if cx.cgs.gametype >= GT_TEAM {
        match (*ci).team {
            TEAM_BLUE => {
                team = c!("blue");
            }
            _ => {
                team = c!("red");
            }
        }
    } else {
        team = c!("default");
    }
    let hasTeam = || !teamName.is_null() && *teamName != 0;
    charactersFolder = c!("");
    loop {
        i = 0;
        while i < 2 {
            if i == 0 && hasTeam() {
                //								"models/players/characters/james/stroggs/lower_lily_red.skin"
                com_sprintf!(
                    filename,
                    length,
                    c!("models/players/%s%s/%s%s_%s_%s.%s"),
                    charactersFolder,
                    modelName,
                    teamName,
                    base,
                    skinName,
                    team,
                    ext,
                );
            } else {
                //								"models/players/characters/james/lower_lily_red.skin"
                com_sprintf!(
                    filename,
                    length,
                    c!("models/players/%s%s/%s_%s_%s.%s"),
                    charactersFolder,
                    modelName,
                    base,
                    skinName,
                    team,
                    ext,
                );
            }
            if CG_FileExists(filename) != 0 {
                return qtrue;
            }
            if cx.cgs.gametype >= GT_TEAM {
                if i == 0 && hasTeam() {
                    //								"models/players/characters/james/stroggs/lower_red.skin"
                    com_sprintf!(
                        filename,
                        length,
                        c!("models/players/%s%s/%s%s_%s.%s"),
                        charactersFolder,
                        modelName,
                        teamName,
                        base,
                        team,
                        ext,
                    );
                } else {
                    //								"models/players/characters/james/lower_red.skin"
                    com_sprintf!(
                        filename,
                        length,
                        c!("models/players/%s%s/%s_%s.%s"),
                        charactersFolder,
                        modelName,
                        base,
                        team,
                        ext,
                    );
                }
            } else if i == 0 && hasTeam() {
                //								"models/players/characters/james/stroggs/lower_lily.skin"
                com_sprintf!(
                    filename,
                    length,
                    c!("models/players/%s%s/%s%s_%s.%s"),
                    charactersFolder,
                    modelName,
                    teamName,
                    base,
                    skinName,
                    ext,
                );
            } else {
                //								"models/players/characters/james/lower_lily.skin"
                com_sprintf!(
                    filename,
                    length,
                    c!("models/players/%s%s/%s_%s.%s"),
                    charactersFolder,
                    modelName,
                    base,
                    skinName,
                    ext,
                );
            }
            if CG_FileExists(filename) != 0 {
                return qtrue;
            }
            if !hasTeam() {
                break;
            }
            i += 1;
        }
        // if tried the heads folder first
        if *charactersFolder != 0 {
            break;
        }
        charactersFolder = c!("characters/");
    }

    qfalse
}

unsafe fn CG_FindClientHeadFile(
    cx: Cx,
    filename: *mut c_char,
    length: c_int,
    ci: *mut clientInfo_t,
    teamName: *const c_char,
    mut headModelName: *const c_char,
    headSkinName: *const c_char,
    base: *const c_char,
    ext: *const c_char,
) -> qboolean {
    let team: *const c_char;
    let mut headsFolder: *const c_char;
    let mut i: c_int;

    if cx.cgs.gametype >= GT_TEAM {
        match (*ci).team {
            TEAM_BLUE => {
                team = c!("blue");
            }
            _ => {
                team = c!("red");
            }
        }
    } else {
        team = c!("default");
    }

    if *headModelName == b'*' as c_char {
        headsFolder = c!("heads/");
        headModelName = headModelName.add(1);
    } else {
        headsFolder = c!("");
    }
    let hasTeam = || !teamName.is_null() && *teamName != 0;
    loop {
        i = 0;
        while i < 2 {
            if i == 0 && hasTeam() {
                com_sprintf!(
                    filename,
                    length,
                    c!("models/players/%s%s/%s/%s%s_%s.%s"),
                    headsFolder,
                    headModelName,
                    headSkinName,
                    teamName,
                    base,
                    team,
                    ext,
                );
            } else {
                com_sprintf!(
                    filename,
                    length,
                    c!("models/players/%s%s/%s/%s_%s.%s"),
                    headsFolder,
                    headModelName,
                    headSkinName,
                    base,
                    team,
                    ext,
                );
            }
            if CG_FileExists(filename) != 0 {
                return qtrue;
            }
            if cx.cgs.gametype >= GT_TEAM {
                if i == 0 && hasTeam() {
                    com_sprintf!(
                        filename,
                        length,
                        c!("models/players/%s%s/%s%s_%s.%s"),
                        headsFolder,
                        headModelName,
                        teamName,
                        base,
                        team,
                        ext,
                    );
                } else {
                    com_sprintf!(
                        filename,
                        length,
                        c!("models/players/%s%s/%s_%s.%s"),
                        headsFolder,
                        headModelName,
                        base,
                        team,
                        ext,
                    );
                }
            } else if i == 0 && hasTeam() {
                com_sprintf!(
                    filename,
                    length,
                    c!("models/players/%s%s/%s%s_%s.%s"),
                    headsFolder,
                    headModelName,
                    teamName,
                    base,
                    headSkinName,
                    ext,
                );
            } else {
                com_sprintf!(
                    filename,
                    length,
                    c!("models/players/%s%s/%s_%s.%s"),
                    headsFolder,
                    headModelName,
                    base,
                    headSkinName,
                    ext,
                );
            }
            if CG_FileExists(filename) != 0 {
                return qtrue;
            }
            if !hasTeam() {
                break;
            }
            i += 1;
        }
        // if tried the heads folder first
        if *headsFolder != 0 {
            break;
        }
        headsFolder = c!("heads/");
    }

    qfalse
}

unsafe fn CG_RegisterClientSkin(
    cx: Cx,
    ci: *mut clientInfo_t,
    teamName: *const c_char,
    modelName: *const c_char,
    skinName: *const c_char,
    headModelName: *const c_char,
    headSkinName: *const c_char,
) -> qboolean {
    let mut filename = [0 as c_char; MAX_QPATH as usize];
    let size = size_of_val(&filename) as c_int;

    if CG_FindClientModelFile(
        cx,
        filename.as_mut_ptr(),
        size,
        ci,
        teamName,
        modelName,
        skinName,
        c!("lower"),
        c!("skin"),
    ) != 0
    {
        (*ci).legsSkin = trap_R_RegisterSkin(cstr(filename.as_ptr()));
    }
    if (*ci).legsSkin == 0 {
        com_printf!(c!("Leg skin load failure: %s\n"), filename.as_ptr());
    }

    if CG_FindClientModelFile(
        cx,
        filename.as_mut_ptr(),
        size,
        ci,
        teamName,
        modelName,
        skinName,
        c!("upper"),
        c!("skin"),
    ) != 0
    {
        (*ci).torsoSkin = trap_R_RegisterSkin(cstr(filename.as_ptr()));
    }
    if (*ci).torsoSkin == 0 {
        com_printf!(c!("Torso skin load failure: %s\n"), filename.as_ptr());
    }

    if CG_FindClientHeadFile(
        cx,
        filename.as_mut_ptr(),
        size,
        ci,
        teamName,
        headModelName,
        headSkinName,
        c!("head"),
        c!("skin"),
    ) != 0
    {
        (*ci).headSkin = trap_R_RegisterSkin(cstr(filename.as_ptr()));
    }
    if (*ci).headSkin == 0 {
        com_printf!(c!("Head skin load failure: %s\n"), filename.as_ptr());
    }

    // if any skins failed to load
    if (*ci).legsSkin == 0 || (*ci).torsoSkin == 0 || (*ci).headSkin == 0 {
        return qfalse;
    }
    qtrue
}

unsafe fn CG_RegisterClientModelname(
    cx: Cx,
    ci: *mut clientInfo_t,
    modelName: *const c_char,
    skinName: *const c_char,
    headModelName: *const c_char,
    headSkinName: *const c_char,
    teamName: *const c_char,
) -> qboolean {
    let mut filename = [0 as c_char; MAX_QPATH as usize * 2];
    let headName: *const c_char;
    let mut newTeamName = [0 as c_char; MAX_QPATH as usize * 2];
    let fp = filename.as_mut_ptr();
    let size = size_of_val(&filename) as c_int;

    if *headModelName == 0 {
        headName = modelName;
    } else {
        headName = headModelName;
    }
    com_sprintf!(fp, size, c!("models/players/%s/lower.md3"), modelName);
    (*ci).legsModel = trap_R_RegisterModel(cstr(fp));
    if (*ci).legsModel == 0 {
        com_sprintf!(fp, size, c!("models/players/characters/%s/lower.md3"), modelName);
        (*ci).legsModel = trap_R_RegisterModel(cstr(fp));
        if (*ci).legsModel == 0 {
            com_printf!(c!("Failed to load model file %s\n"), fp);
            return qfalse;
        }
    }

    com_sprintf!(fp, size, c!("models/players/%s/upper.md3"), modelName);
    (*ci).torsoModel = trap_R_RegisterModel(cstr(fp));
    if (*ci).torsoModel == 0 {
        com_sprintf!(fp, size, c!("models/players/characters/%s/upper.md3"), modelName);
        (*ci).torsoModel = trap_R_RegisterModel(cstr(fp));
        if (*ci).torsoModel == 0 {
            com_printf!(c!("Failed to load model file %s\n"), fp);
            return qfalse;
        }
    }

    if *headName == b'*' as c_char {
        com_sprintf!(fp, size, c!("models/players/heads/%s/%s.md3"), headModelName.add(1), headModelName.add(1));
    } else {
        com_sprintf!(fp, size, c!("models/players/%s/head.md3"), headName);
    }
    (*ci).headModel = trap_R_RegisterModel(cstr(fp));
    // if the head model could not be found and we didn't load from the heads folder try to load from there
    if (*ci).headModel == 0 && *headName != b'*' as c_char {
        com_sprintf!(fp, size, c!("models/players/heads/%s/%s.md3"), headModelName, headModelName);
        (*ci).headModel = trap_R_RegisterModel(cstr(fp));
    }
    if (*ci).headModel == 0 {
        com_printf!(c!("Failed to load model file %s\n"), fp);
        return qfalse;
    }

    // if any skins failed to load, return failure
    if CG_RegisterClientSkin(cx, ci, teamName, modelName, skinName, headName, headSkinName) == 0 {
        if !teamName.is_null() && *teamName != 0 {
            com_printf!(
                c!("Failed to load skin file: %s : %s : %s, %s : %s\n"),
                teamName,
                modelName,
                skinName,
                headName,
                headSkinName,
            );
            if (*ci).team == TEAM_BLUE {
                com_sprintf!(
                    newTeamName.as_mut_ptr(),
                    size_of_val(&newTeamName) as c_int,
                    c!("%s/"),
                    DEFAULT_BLUETEAM_NAME.as_ptr() as *const c_char,
                );
            } else {
                com_sprintf!(
                    newTeamName.as_mut_ptr(),
                    size_of_val(&newTeamName) as c_int,
                    c!("%s/"),
                    DEFAULT_REDTEAM_NAME.as_ptr() as *const c_char,
                );
            }
            if CG_RegisterClientSkin(cx, ci, newTeamName.as_ptr(), modelName, skinName, headName, headSkinName) == 0 {
                com_printf!(
                    c!("Failed to load skin file: %s : %s : %s, %s : %s\n"),
                    newTeamName.as_ptr(),
                    modelName,
                    skinName,
                    headName,
                    headSkinName,
                );
                return qfalse;
            }
        } else {
            com_printf!(
                c!("Failed to load skin file: %s : %s, %s : %s\n"),
                modelName,
                skinName,
                headName,
                headSkinName
            );
            return qfalse;
        }
    }

    // load the animations
    com_sprintf!(fp, size, c!("models/players/%s/animation.cfg"), modelName);
    if CG_ParseAnimationFile(fp, ci) == 0 {
        com_sprintf!(fp, size, c!("models/players/characters/%s/animation.cfg"), modelName);
        if CG_ParseAnimationFile(fp, ci) == 0 {
            com_printf!(c!("Failed to load animation file %s\n"), fp);
            return qfalse;
        }
    }

    if CG_FindClientHeadFile(cx, fp, size, ci, teamName, headName, headSkinName, c!("icon"), c!("skin")) != 0 {
        (*ci).modelIcon = trap_R_RegisterShaderNoMip(cstr(fp));
    } else if CG_FindClientHeadFile(cx, fp, size, ci, teamName, headName, headSkinName, c!("icon"), c!("tga")) != 0 {
        (*ci).modelIcon = trap_R_RegisterShaderNoMip(cstr(fp));
    }

    if (*ci).modelIcon == 0 {
        return qfalse;
    }

    qtrue
}

unsafe fn CG_ColorFromString(v: *const c_char, color: *mut vec_t) {
    let val: c_int;

    VectorClear(color);

    val = atoi(v);

    if val < 1 || val > 7 {
        VectorSet(color, 1.0, 1.0, 1.0);
        return;
    }

    if val & 1 != 0 {
        *color.add(2) = 1.0;
    }
    if val & 2 != 0 {
        *color.add(1) = 1.0;
    }
    if val & 4 != 0 {
        *color = 1.0;
    }
}

/// Load it now, taking the disk hits.
/// This will usually be deferred to a safe time
unsafe fn CG_LoadClientInfo(cx: Cx, ci: *mut clientInfo_t) {
    let dir: *const c_char;
    let fallback: *const c_char;
    let mut i: c_int;
    let mut modelloaded: c_int;
    let mut s: *const c_char;
    let clientNum: c_int;
    let mut teamname = [0 as c_char; MAX_QPATH as usize];

    teamname[0] = 0;
    #[cfg(missionpack)]
    {
        if cx.cgs.gametype >= GT_TEAM {
            if (*ci).team == TEAM_BLUE {
                Q_strncpyz(
                    teamname.as_mut_ptr(),
                    cx.cv.cg_blueTeamName.string.as_ptr(),
                    size_of_val(&teamname) as c_int,
                );
            } else {
                Q_strncpyz(
                    teamname.as_mut_ptr(),
                    cx.cv.cg_redTeamName.string.as_ptr(),
                    size_of_val(&teamname) as c_int,
                );
            }
        }
        if teamname[0] != 0 {
            strcat(teamname.as_mut_ptr(), c!("/"));
        }
    }
    modelloaded = qtrue as c_int;
    if CG_RegisterClientModelname(
        cx,
        ci,
        (*ci).modelName.as_ptr(),
        (*ci).skinName.as_ptr(),
        (*ci).headModelName.as_ptr(),
        (*ci).headSkinName.as_ptr(),
        teamname.as_ptr(),
    ) == 0
    {
        if cx.cv.cg_buildScript.integer != 0 {
            cg_error!(
                c!("CG_RegisterClientModelname( %s, %s, %s, %s %s ) failed"),
                (*ci).modelName.as_ptr(),
                (*ci).skinName.as_ptr(),
                (*ci).headModelName.as_ptr(),
                (*ci).headSkinName.as_ptr(),
                teamname.as_ptr(),
            );
        }

        // fall back to default team name
        if cx.cgs.gametype >= GT_TEAM {
            // keep skin name
            if (*ci).team == TEAM_BLUE {
                Q_strncpyz(
                    teamname.as_mut_ptr(),
                    DEFAULT_BLUETEAM_NAME.as_ptr() as *const c_char,
                    size_of_val(&teamname) as c_int,
                );
            } else {
                Q_strncpyz(
                    teamname.as_mut_ptr(),
                    DEFAULT_REDTEAM_NAME.as_ptr() as *const c_char,
                    size_of_val(&teamname) as c_int,
                );
            }
            if CG_RegisterClientModelname(
                cx,
                ci,
                DEFAULT_TEAM_MODEL.as_ptr() as *const c_char,
                (*ci).skinName.as_ptr(),
                DEFAULT_TEAM_HEAD.as_ptr() as *const c_char,
                (*ci).skinName.as_ptr(),
                teamname.as_ptr(),
            ) == 0
            {
                cg_error!(
                    c!("DEFAULT_TEAM_MODEL / skin (%s/%s) failed to register"),
                    DEFAULT_TEAM_MODEL.as_ptr() as *const c_char,
                    (*ci).skinName.as_ptr(),
                );
            }
        } else if CG_RegisterClientModelname(
            cx,
            ci,
            DEFAULT_MODEL.as_ptr() as *const c_char,
            c!("default"),
            DEFAULT_MODEL.as_ptr() as *const c_char,
            c!("default"),
            teamname.as_ptr(),
        ) == 0
        {
            cg_error!(c!("DEFAULT_MODEL (%s) failed to register"), DEFAULT_MODEL.as_ptr() as *const c_char);
        }
        modelloaded = qfalse as c_int;
    }

    (*ci).newAnims = qfalse;
    if (*ci).torsoModel != 0 {
        let mut tag: orientation_t = core::mem::zeroed();
        // if the torso model has the "tag_flag"
        if trap_R_LerpTag(&mut tag, (*ci).torsoModel, 0, 0, 1.0, c"tag_flag") != 0 {
            (*ci).newAnims = qtrue;
        }
    }

    // sounds
    dir = (*ci).modelName.as_ptr();
    fallback = if cx.cgs.gametype >= GT_TEAM {
        DEFAULT_TEAM_MODEL.as_ptr() as *const c_char
    } else {
        DEFAULT_MODEL.as_ptr() as *const c_char
    };

    i = 0;
    while i < MAX_CUSTOM_SOUNDS {
        s = cg_customSoundNames[i as usize];
        if s.is_null() {
            break;
        }
        (*ci).sounds[i as usize] = 0;
        // if the model didn't load use the sounds of the default model
        if modelloaded != 0 {
            (*ci).sounds[i as usize] = trap_S_RegisterSound(cstr(va!(c!("sound/player/%s/%s"), dir, s.add(1))), false);
        }
        if (*ci).sounds[i as usize] == 0 {
            (*ci).sounds[i as usize] =
                trap_S_RegisterSound(cstr(va!(c!("sound/player/%s/%s"), fallback, s.add(1))), false);
        }
        i += 1;
    }

    (*ci).deferred = qfalse;

    // reset any existing players and bodies, because they might be in bad
    // frames for this new model
    // (ci may be CG_NewClientInfo's newInfo, outside
    // cgs.clientinfo, which no entity is reset for)
    if (ci as usize).wrapping_sub(addr_of!(cx.cgs.clientinfo) as usize)
        >= size_of::<[clientInfo_t; MAX_CLIENTS as usize]>()
    {
        return;
    }
    clientNum = ci.offset_from(clientinfo(cx, 0)) as c_int;
    i = 0;
    while i < MAX_GENTITIES {
        if (*entity(cx, i)).currentState.clientNum == clientNum && (*entity(cx, i)).currentState.eType == ET_PLAYER {
            CG_ResetPlayerEntity(cx, entity(cx, i));
        }
        i += 1;
    }
}

unsafe fn CG_CopyClientInfoModel(from: *mut clientInfo_t, to: *mut clientInfo_t) {
    VectorCopy(v!((*from).headOffset), v!((*to).headOffset));
    (*to).footsteps = (*from).footsteps;
    (*to).gender = (*from).gender;

    (*to).legsModel = (*from).legsModel;
    (*to).legsSkin = (*from).legsSkin;
    (*to).torsoModel = (*from).torsoModel;
    (*to).torsoSkin = (*from).torsoSkin;
    (*to).headModel = (*from).headModel;
    (*to).headSkin = (*from).headSkin;
    (*to).modelIcon = (*from).modelIcon;

    (*to).newAnims = (*from).newAnims;

    (*to).animations = (*from).animations;
    (*to).sounds = (*from).sounds;
}

unsafe fn CG_ScanForExistingClientInfo(cx: Cx, ci: *mut clientInfo_t) -> qboolean {
    let mut i: c_int;
    let mut match_: *mut clientInfo_t;

    i = 0;
    while i < cx.cgs.maxclients {
        match_ = clientinfo(cx, i);
        i += 1;
        if (*match_).infoValid == 0 {
            continue;
        }
        if (*match_).deferred != 0 {
            continue;
        }
        if Q_stricmp((*ci).modelName.as_ptr(), (*match_).modelName.as_ptr()) == 0
            && Q_stricmp((*ci).skinName.as_ptr(), (*match_).skinName.as_ptr()) == 0
            && Q_stricmp((*ci).headModelName.as_ptr(), (*match_).headModelName.as_ptr()) == 0
            && Q_stricmp((*ci).headSkinName.as_ptr(), (*match_).headSkinName.as_ptr()) == 0
            && Q_stricmp((*ci).blueTeam.as_ptr(), (*match_).blueTeam.as_ptr()) == 0
            && Q_stricmp((*ci).redTeam.as_ptr(), (*match_).redTeam.as_ptr()) == 0
            && (cx.cgs.gametype < GT_TEAM || (*ci).team == (*match_).team)
        {
            // this clientinfo is identical, so use it's handles

            (*ci).deferred = qfalse;

            CG_CopyClientInfoModel(match_, ci);

            return qtrue;
        }
    }

    // nothing matches, so defer the load
    qfalse
}

/// We aren't going to load it now, so grab some other
/// client's info to use until we have some spare time.
unsafe fn CG_SetDeferredClientInfo(cx: Cx, ci: *mut clientInfo_t) {
    let mut i: c_int;
    let mut match_: *mut clientInfo_t;

    // if someone else is already the same models and skins we
    // can just load the client info
    i = 0;
    while i < cx.cgs.maxclients {
        match_ = clientinfo(cx, i);
        i += 1;
        if (*match_).infoValid == 0 || (*match_).deferred != 0 {
            continue;
        }
        if Q_stricmp((*ci).skinName.as_ptr(), (*match_).skinName.as_ptr()) != 0
            || Q_stricmp((*ci).modelName.as_ptr(), (*match_).modelName.as_ptr()) != 0
            //			 Q_stricmp( ci->headModelName, match->headModelName ) ||
            //			 Q_stricmp( ci->headSkinName, match->headSkinName ) ||
            || (cx.cgs.gametype >= GT_TEAM && (*ci).team != (*match_).team)
        {
            continue;
        }
        // just load the real info cause it uses the same models and skins
        CG_LoadClientInfo(cx, ci);
        return;
    }

    // if we are in teamplay, only grab a model if the skin is correct
    if cx.cgs.gametype >= GT_TEAM {
        i = 0;
        while i < cx.cgs.maxclients {
            match_ = clientinfo(cx, i);
            i += 1;
            if (*match_).infoValid == 0 || (*match_).deferred != 0 {
                continue;
            }
            if Q_stricmp((*ci).skinName.as_ptr(), (*match_).skinName.as_ptr()) != 0
                || (cx.cgs.gametype >= GT_TEAM && (*ci).team != (*match_).team)
            {
                continue;
            }
            (*ci).deferred = qtrue;
            CG_CopyClientInfoModel(match_, ci);
            return;
        }
        // load the full model, because we don't ever want to show
        // an improper team skin.  This will cause a hitch for the first
        // player, when the second enters.  Combat shouldn't be going on
        // yet, so it shouldn't matter
        CG_LoadClientInfo(cx, ci);
        return;
    }

    // find the first valid clientinfo and grab its stuff
    i = 0;
    while i < cx.cgs.maxclients {
        match_ = clientinfo(cx, i);
        i += 1;
        if (*match_).infoValid == 0 {
            continue;
        }

        (*ci).deferred = qtrue;
        CG_CopyClientInfoModel(match_, ci);
        return;
    }

    // we should never get here...
    cg_printf!(c!("CG_SetDeferredClientInfo: no valid clients!\n"));

    CG_LoadClientInfo(cx, ci);
}

pub unsafe extern "C-unwind" fn CG_NewClientInfo(cx: Cx, clientNum: c_int) {
    let ci: *mut clientInfo_t;
    let mut newInfo: clientInfo_t;
    let configstring: *const c_char;
    let mut v: *const c_char;
    let mut slash: *mut c_char;

    ci = clientinfo(cx, clientNum);

    configstring = CG_ConfigString(cx, clientNum.wrapping_add(CS_PLAYERS));
    if *configstring == 0 {
        memset(ci as *mut c_void, 0, size_of::<clientInfo_t>());
        return; // player just left
    }

    // build into a temp buffer so the defer checks can use
    // the old value
    newInfo = core::mem::zeroed();

    // isolate the player's name
    v = Info_ValueForKey(configstring, c!("n"));
    Q_strncpyz(newInfo.name.as_mut_ptr(), v, size_of_val(&newInfo.name) as c_int);

    // colors
    v = Info_ValueForKey(configstring, c!("c1"));
    CG_ColorFromString(v, newInfo.color1.as_mut_ptr());

    v = Info_ValueForKey(configstring, c!("c2"));
    CG_ColorFromString(v, newInfo.color2.as_mut_ptr());

    // bot skill
    v = Info_ValueForKey(configstring, c!("skill"));
    newInfo.botSkill = atoi(v);

    // handicap
    v = Info_ValueForKey(configstring, c!("hc"));
    newInfo.handicap = atoi(v);

    // wins
    v = Info_ValueForKey(configstring, c!("w"));
    newInfo.wins = atoi(v);

    // losses
    v = Info_ValueForKey(configstring, c!("l"));
    newInfo.losses = atoi(v);

    // team
    v = Info_ValueForKey(configstring, c!("t"));
    newInfo.team = atoi(v);

    // team task
    v = Info_ValueForKey(configstring, c!("tt"));
    newInfo.teamTask = atoi(v);

    // team leader
    v = Info_ValueForKey(configstring, c!("tl"));
    newInfo.teamLeader = atoi(v) as qboolean;

    v = Info_ValueForKey(configstring, c!("g_redteam"));
    Q_strncpyz(newInfo.redTeam.as_mut_ptr(), v, MAX_TEAMNAME);

    v = Info_ValueForKey(configstring, c!("g_blueteam"));
    Q_strncpyz(newInfo.blueTeam.as_mut_ptr(), v, MAX_TEAMNAME);

    // model
    v = Info_ValueForKey(configstring, c!("model"));
    if cx.cv.cg_forceModel.integer != 0 {
        // forcemodel makes everyone use a single model
        // to prevent load hitches
        let mut modelStr = [0 as c_char; MAX_QPATH as usize];
        let mut skin: *mut c_char;

        if cx.cgs.gametype >= GT_TEAM {
            Q_strncpyz(
                newInfo.modelName.as_mut_ptr(),
                DEFAULT_TEAM_MODEL.as_ptr() as *const c_char,
                size_of_val(&newInfo.modelName) as c_int,
            );
            Q_strncpyz(newInfo.skinName.as_mut_ptr(), c!("default"), size_of_val(&newInfo.skinName) as c_int);
        } else {
            trap_Cvar_VariableStringBuffer(c"model", &mut modelStr);
            skin = strchr(modelStr.as_ptr(), b'/' as c_int);
            if skin.is_null() {
                skin = c!("default") as *mut c_char;
            } else {
                *skin = 0;
                skin = skin.add(1);
            }

            Q_strncpyz(newInfo.skinName.as_mut_ptr(), skin, size_of_val(&newInfo.skinName) as c_int);
            Q_strncpyz(newInfo.modelName.as_mut_ptr(), modelStr.as_ptr(), size_of_val(&newInfo.modelName) as c_int);
        }

        if cx.cgs.gametype >= GT_TEAM {
            // keep skin name
            slash = strchr(v, b'/' as c_int);
            if !slash.is_null() {
                Q_strncpyz(newInfo.skinName.as_mut_ptr(), slash.add(1), size_of_val(&newInfo.skinName) as c_int);
            }
        }
    } else {
        Q_strncpyz(newInfo.modelName.as_mut_ptr(), v, size_of_val(&newInfo.modelName) as c_int);

        slash = strchr(newInfo.modelName.as_ptr(), b'/' as c_int);
        if slash.is_null() {
            // modelName didn not include a skin name
            Q_strncpyz(newInfo.skinName.as_mut_ptr(), c!("default"), size_of_val(&newInfo.skinName) as c_int);
        } else {
            Q_strncpyz(newInfo.skinName.as_mut_ptr(), slash.add(1), size_of_val(&newInfo.skinName) as c_int);
            // truncate modelName
            *slash = 0;
        }
    }

    // head model
    v = Info_ValueForKey(configstring, c!("hmodel"));
    if cx.cv.cg_forceModel.integer != 0 {
        // forcemodel makes everyone use a single model
        // to prevent load hitches
        let mut modelStr = [0 as c_char; MAX_QPATH as usize];
        let mut skin: *mut c_char;

        if cx.cgs.gametype >= GT_TEAM {
            Q_strncpyz(
                newInfo.headModelName.as_mut_ptr(),
                DEFAULT_TEAM_MODEL.as_ptr() as *const c_char,
                size_of_val(&newInfo.headModelName) as c_int,
            );
            Q_strncpyz(newInfo.headSkinName.as_mut_ptr(), c!("default"), size_of_val(&newInfo.headSkinName) as c_int);
        } else {
            trap_Cvar_VariableStringBuffer(c"headmodel", &mut modelStr);
            skin = strchr(modelStr.as_ptr(), b'/' as c_int);
            if skin.is_null() {
                skin = c!("default") as *mut c_char;
            } else {
                *skin = 0;
                skin = skin.add(1);
            }

            Q_strncpyz(newInfo.headSkinName.as_mut_ptr(), skin, size_of_val(&newInfo.headSkinName) as c_int);
            Q_strncpyz(
                newInfo.headModelName.as_mut_ptr(),
                modelStr.as_ptr(),
                size_of_val(&newInfo.headModelName) as c_int,
            );
        }

        if cx.cgs.gametype >= GT_TEAM {
            // keep skin name
            slash = strchr(v, b'/' as c_int);
            if !slash.is_null() {
                Q_strncpyz(
                    newInfo.headSkinName.as_mut_ptr(),
                    slash.add(1),
                    size_of_val(&newInfo.headSkinName) as c_int,
                );
            }
        }
    } else {
        Q_strncpyz(newInfo.headModelName.as_mut_ptr(), v, size_of_val(&newInfo.headModelName) as c_int);

        slash = strchr(newInfo.headModelName.as_ptr(), b'/' as c_int);
        if slash.is_null() {
            // modelName didn not include a skin name
            Q_strncpyz(newInfo.headSkinName.as_mut_ptr(), c!("default"), size_of_val(&newInfo.headSkinName) as c_int);
        } else {
            Q_strncpyz(newInfo.headSkinName.as_mut_ptr(), slash.add(1), size_of_val(&newInfo.headSkinName) as c_int);
            // truncate modelName
            *slash = 0;
        }
    }

    // scan for an existing clientinfo that matches this modelname
    // so we can avoid loading checks if possible
    if CG_ScanForExistingClientInfo(cx, &mut newInfo) == 0 {
        let forceDefer: qboolean;

        forceDefer = (trap_MemoryRemaining() < 4000000) as qboolean;

        // if we are defering loads, just have it pick the first valid
        if forceDefer != 0
            || (cx.cv.cg_deferPlayers.integer != 0 && cx.cv.cg_buildScript.integer == 0 && cx.cg.loading == 0)
        {
            // keep whatever they had if it won't violate team skins
            CG_SetDeferredClientInfo(cx, &mut newInfo);
            // if we are low on memory, leave them with this model
            if forceDefer != 0 {
                cg_printf!(c!("Memory is low.  Using deferred model.\n"));
                newInfo.deferred = qfalse;
            }
        } else {
            CG_LoadClientInfo(cx, &mut newInfo);
        }
    }

    // replace whatever was there with the new one
    newInfo.infoValid = qtrue;
    *ci = newInfo;
}

/// Called each frame when a player is dead
/// and the scoreboard is up
/// so deferred players can be loaded
pub unsafe extern "C-unwind" fn CG_LoadDeferredPlayers(cx: Cx) {
    let mut i: c_int;
    let mut ci: *mut clientInfo_t;

    // scan for a deferred player to load
    i = 0;
    ci = clientinfo(cx, 0);
    while i < cx.cgs.maxclients {
        if (*ci).infoValid != 0 && (*ci).deferred != 0 {
            // if we are low on memory, leave it deferred
            if trap_MemoryRemaining() < 4000000 {
                cg_printf!(c!("Memory is low.  Using deferred model.\n"));
                (*ci).deferred = qfalse;
                i += 1;
                ci = ci.add(1);
                continue;
            }
            CG_LoadClientInfo(cx, ci);
            //			break;
        }
        i += 1;
        ci = ci.add(1);
    }
}

/*
=============================================================================

PLAYER ANIMATION

=============================================================================
*/

/// may include ANIM_TOGGLEBIT
unsafe fn CG_SetLerpFrameAnimation(cx: Cx, ci: *mut clientInfo_t, lf: *mut lerpFrame_t, mut newAnimation: c_int) {
    let anim: *mut animation_t;

    (*lf).animationNumber = newAnimation;
    newAnimation &= !ANIM_TOGGLEBIT;

    if newAnimation < 0 || newAnimation >= MAX_TOTALANIMATIONS {
        cg_error!(c!("Bad animation number: %i"), newAnimation);
    }

    anim = addr_of_mut!((*ci).animations[newAnimation as usize]);

    (*lf).animation = Idx::some(newAnimation as usize);
    (*lf).animationTime = (*lf).frameTime.wrapping_add((*anim).initialLerp);

    if cx.cv.cg_debugAnim.integer != 0 {
        cg_printf!(c!("Anim: %i\n"), newAnimation);
    }
}

/// Sets cg.snap, cg.oldFrame, and cg.backlerp
/// cg.time should be between oldFrameTime and frameTime after exit
unsafe fn CG_RunLerpFrame(cx: Cx, ci: *mut clientInfo_t, lf: *mut lerpFrame_t, newAnimation: c_int, speedScale: f32) {
    let mut f: c_int;
    let mut numFrames: c_int;
    let anim: *mut animation_t;

    // debugging tool to get no animations
    if cx.cv.cg_animSpeed.integer == 0 {
        (*lf).backlerp = 0.0;
        (*lf).frame = 0;
        (*lf).oldFrame = 0;
        return;
    }

    // see if the animation sequence is switching
    if newAnimation != (*lf).animationNumber || (*lf).animation.is_none() {
        CG_SetLerpFrameAnimation(cx, ci, lf, newAnimation);
    }

    // if we have passed the current frame, move it to
    // oldFrame and calculate a new frame
    if cx.cg.time >= (*lf).frameTime {
        (*lf).oldFrame = (*lf).frame;
        (*lf).oldFrameTime = (*lf).frameTime;

        // get the next frame based on the animation
        anim = addr_of_mut!((*ci).animations[(*lf).animation.get().unwrap()]);
        if (*anim).frameLerp == 0 {
            return; // shouldn't happen
        }
        if cx.cg.time < (*lf).animationTime {
            (*lf).frameTime = (*lf).animationTime; // initial lerp
        } else {
            (*lf).frameTime = (*lf).oldFrameTime.wrapping_add((*anim).frameLerp);
        }
        f = (*lf).frameTime.wrapping_sub((*lf).animationTime).wrapping_div((*anim).frameLerp);
        f = c_ftoi(f as f32 * speedScale); // adjust for haste, etc

        numFrames = (*anim).numFrames;
        if (*anim).flipflop != 0 {
            numFrames = numFrames.wrapping_mul(2);
        }
        if f >= numFrames {
            f = f.wrapping_sub(numFrames);
            if (*anim).loopFrames != 0 {
                f = f.wrapping_rem((*anim).loopFrames);
                f = f.wrapping_add((*anim).numFrames.wrapping_sub((*anim).loopFrames));
            } else {
                f = numFrames.wrapping_sub(1);
                // the animation is stuck at the end, so it
                // can immediately transition to another sequence
                (*lf).frameTime = cx.cg.time;
            }
        }
        if (*anim).reversed != 0 {
            (*lf).frame = (*anim).firstFrame.wrapping_add((*anim).numFrames).wrapping_sub(1).wrapping_sub(f);
        } else if (*anim).flipflop != 0 && f >= (*anim).numFrames {
            (*lf).frame = (*anim)
                .firstFrame
                .wrapping_add((*anim).numFrames)
                .wrapping_sub(1)
                .wrapping_sub(f.wrapping_rem((*anim).numFrames));
        } else {
            (*lf).frame = (*anim).firstFrame.wrapping_add(f);
        }
        if cx.cg.time > (*lf).frameTime {
            (*lf).frameTime = cx.cg.time;
            if cx.cv.cg_debugAnim.integer != 0 {
                cg_printf!(c!("Clamp lf->frameTime\n"));
            }
        }
    }

    if (*lf).frameTime > cx.cg.time.wrapping_add(200) {
        (*lf).frameTime = cx.cg.time;
    }

    if (*lf).oldFrameTime > cx.cg.time {
        (*lf).oldFrameTime = cx.cg.time;
    }
    // calculate current lerp value
    if (*lf).frameTime == (*lf).oldFrameTime {
        (*lf).backlerp = 0.0;
    } else {
        (*lf).backlerp = (1.0
            - (cx.cg.time.wrapping_sub((*lf).oldFrameTime) as f32
                / (*lf).frameTime.wrapping_sub((*lf).oldFrameTime) as f32) as f64) as f32;
    }
}

unsafe fn CG_ClearLerpFrame(cx: Cx, ci: *mut clientInfo_t, lf: *mut lerpFrame_t, animationNumber: c_int) {
    (*lf).oldFrameTime = cx.cg.time;
    (*lf).frameTime = (*lf).oldFrameTime;
    CG_SetLerpFrameAnimation(cx, ci, lf, animationNumber);
    (*lf).frame = (*ci).animations[(*lf).animation.get().unwrap()].firstFrame;
    (*lf).oldFrame = (*lf).frame;
}

unsafe fn CG_PlayerAnimation(
    cx: Cx,
    cent: *mut centity_t,
    legsOld: *mut c_int,
    legs: *mut c_int,
    legsBackLerp: *mut f32,
    torsoOld: *mut c_int,
    torso: *mut c_int,
    torsoBackLerp: *mut f32,
) {
    let ci: *mut clientInfo_t;
    let clientNum: c_int;
    let speedScale: f32;

    clientNum = (*cent).currentState.clientNum;

    if cx.cv.cg_noPlayerAnims.integer != 0 {
        *torso = 0;
        *torsoOld = 0;
        *legs = 0;
        *legsOld = 0;
        return;
    }

    if (*cent).currentState.powerups & (1 << PW_HASTE) != 0 {
        speedScale = 1.5;
    } else {
        speedScale = 1.0;
    }

    ci = clientinfo(cx, clientNum);

    // do the shuffle turn frames locally
    if (*cent).pe.legs.yawing != 0 && ((*cent).currentState.legsAnim & !ANIM_TOGGLEBIT) == LEGS_IDLE {
        CG_RunLerpFrame(cx, ci, addr_of_mut!((*cent).pe.legs), LEGS_TURN, speedScale);
    } else {
        CG_RunLerpFrame(cx, ci, addr_of_mut!((*cent).pe.legs), (*cent).currentState.legsAnim, speedScale);
    }

    *legsOld = (*cent).pe.legs.oldFrame;
    *legs = (*cent).pe.legs.frame;
    *legsBackLerp = (*cent).pe.legs.backlerp;

    CG_RunLerpFrame(cx, ci, addr_of_mut!((*cent).pe.torso), (*cent).currentState.torsoAnim, speedScale);

    *torsoOld = (*cent).pe.torso.oldFrame;
    *torso = (*cent).pe.torso.frame;
    *torsoBackLerp = (*cent).pe.torso.backlerp;
}

/*
=============================================================================

PLAYER ANGLES

=============================================================================
*/

unsafe fn CG_SwingAngles(
    cx: Cx,
    destination: f32,
    swingTolerance: f32,
    clampTolerance: f32,
    speed: f32,
    angle: *mut f32,
    swinging: *mut qboolean,
) {
    let mut swing: f32;
    let mut move_: f32;
    let mut scale: f32;

    if *swinging == 0 {
        // see if a swing should be started
        swing = AngleSubtract(*angle, destination);
        if swing > swingTolerance || swing < -swingTolerance {
            *swinging = qtrue;
        }
    }

    if *swinging == 0 {
        return;
    }

    // modify the speed depending on the delta
    // so it doesn't seem so linear
    swing = AngleSubtract(destination, *angle);
    scale = (swing as f64).abs() as f32;
    if (scale as f64) < swingTolerance as f64 * 0.5 {
        scale = 0.5;
    } else if scale < swingTolerance {
        scale = 1.0;
    } else {
        scale = 2.0;
    }

    // swing towards the destination angle
    if swing >= 0.0 {
        move_ = cx.cg.frametime as f32 * scale * speed;
        if move_ >= swing {
            move_ = swing;
            *swinging = qfalse;
        }
        *angle = AngleMod(*angle + move_);
    } else if swing < 0.0 {
        move_ = cx.cg.frametime as f32 * scale * -speed;
        if move_ <= swing {
            move_ = swing;
            *swinging = qfalse;
        }
        *angle = AngleMod(*angle + move_);
    }

    // clamp to no more than tolerance
    swing = AngleSubtract(destination, *angle);
    if swing > clampTolerance {
        *angle = AngleMod(destination - (clampTolerance - 1.0));
    } else if swing < -clampTolerance {
        *angle = AngleMod(destination + (clampTolerance - 1.0));
    }
}

unsafe fn CG_AddPainTwitch(cx: Cx, cent: *mut centity_t, torsoAngles: *mut vec_t) {
    let t: c_int;
    let f: f32;

    t = cx.cg.time.wrapping_sub((*cent).pe.painTime);
    if t >= PAIN_TWITCH_TIME {
        return;
    }

    f = (1.0 - (t as f32 / PAIN_TWITCH_TIME as f32) as f64) as f32;

    if (*cent).pe.painDirection != 0 {
        *torsoAngles.add(ROLL) += 20.0 * f;
    } else {
        *torsoAngles.add(ROLL) -= 20.0 * f;
    }
}

static movementOffsets: [c_int; 8] = [0, 22, 45, -22, 0, 22, -45, -22];

/// Handles seperate torso motion
///
///   legs pivot based on direction of movement
///
///   head always looks exactly at cent->lerpAngles
///
///   if motion < 20 degrees, show in head only
///   if < 45 degrees, also show in torso
unsafe fn CG_PlayerAngles(cx: Cx, cent: *mut centity_t, legs: *mut vec3_t, torso: *mut vec3_t, head: *mut vec3_t) {
    let mut legsAngles: vec3_t = [0.0; 3];
    let mut torsoAngles: vec3_t = [0.0; 3];
    let mut headAngles: vec3_t = [0.0; 3];
    let dest: f32;
    let mut velocity: vec3_t = [0.0; 3];
    let mut speed: f32;
    let dir: c_int;
    let mut clientNum: c_int;
    let mut ci: *mut clientInfo_t;

    VectorCopy(v!((*cent).lerpAngles), headAngles.as_mut_ptr());
    headAngles[YAW] = AngleMod(headAngles[YAW]);
    VectorClear(legsAngles.as_mut_ptr());
    VectorClear(torsoAngles.as_mut_ptr());

    // --------- yaw -------------

    // allow yaw to drift a bit
    if ((*cent).currentState.legsAnim & !ANIM_TOGGLEBIT) != LEGS_IDLE
        || ((*cent).currentState.torsoAnim & !ANIM_TOGGLEBIT) != TORSO_STAND
    {
        // if not standing still, always point all in the same direction
        (*cent).pe.torso.yawing = qtrue; // always center
        (*cent).pe.torso.pitching = qtrue; // always center
        (*cent).pe.legs.yawing = qtrue; // always center
    }

    // adjust legs for movement dir
    if (*cent).currentState.eFlags & EF_DEAD != 0 {
        // don't let dead bodies twitch
        dir = 0;
    } else {
        dir = c_ftoi((*cent).currentState.angles2[YAW]);
        if dir < 0 || dir > 7 {
            cg_error!(c!("Bad player movement angle"));
        }
    }
    let offset = *movementOffsets.as_ptr().offset(dir as isize);
    legsAngles[YAW] = headAngles[YAW] + offset as f32;
    torsoAngles[YAW] = (headAngles[YAW] as f64 + 0.25 * offset as f64) as f32;

    // torso
    CG_SwingAngles(
        cx,
        torsoAngles[YAW],
        25.0,
        90.0,
        cx.cv.cg_swingSpeed.value,
        addr_of_mut!((*cent).pe.torso.yawAngle),
        addr_of_mut!((*cent).pe.torso.yawing),
    );
    CG_SwingAngles(
        cx,
        legsAngles[YAW],
        40.0,
        90.0,
        cx.cv.cg_swingSpeed.value,
        addr_of_mut!((*cent).pe.legs.yawAngle),
        addr_of_mut!((*cent).pe.legs.yawing),
    );

    torsoAngles[YAW] = (*cent).pe.torso.yawAngle;
    legsAngles[YAW] = (*cent).pe.legs.yawAngle;

    // --------- pitch -------------

    // only show a fraction of the pitch angle in the torso
    if headAngles[PITCH] > 180.0 {
        dest = (-360.0 + headAngles[PITCH]) * 0.75f32;
    } else {
        dest = headAngles[PITCH] * 0.75f32;
    }
    CG_SwingAngles(
        cx,
        dest,
        15.0,
        30.0,
        0.1f32,
        addr_of_mut!((*cent).pe.torso.pitchAngle),
        addr_of_mut!((*cent).pe.torso.pitching),
    );
    torsoAngles[PITCH] = (*cent).pe.torso.pitchAngle;

    //
    clientNum = (*cent).currentState.clientNum;
    if clientNum >= 0 && clientNum < MAX_CLIENTS {
        ci = clientinfo(cx, clientNum);
        if (*ci).fixedtorso != 0 {
            torsoAngles[PITCH] = 0.0;
        }
    }

    // --------- roll -------------

    // lean towards the direction of travel
    VectorCopy(v!((*cent).currentState.pos.trDelta), velocity.as_mut_ptr());
    speed = VectorNormalize(velocity.as_mut_ptr());
    if speed != 0.0 {
        let mut axis: [vec3_t; 3] = [[0.0; 3]; 3];
        let mut side: f32;

        speed *= 0.05f32;

        AnglesToAxis(legsAngles.as_ptr(), axis.as_mut_ptr());
        side = speed * DotProduct(velocity.as_ptr(), axis[1].as_ptr());
        legsAngles[ROLL] -= side;

        side = speed * DotProduct(velocity.as_ptr(), axis[0].as_ptr());
        legsAngles[PITCH] += side;
    }

    //
    clientNum = (*cent).currentState.clientNum;
    if clientNum >= 0 && clientNum < MAX_CLIENTS {
        ci = clientinfo(cx, clientNum);
        if (*ci).fixedlegs != 0 {
            legsAngles[YAW] = torsoAngles[YAW];
            legsAngles[PITCH] = 0.0;
            legsAngles[ROLL] = 0.0;
        }
    }

    // pain twitch
    CG_AddPainTwitch(cx, cent, torsoAngles.as_mut_ptr());

    // pull the angles back out of the hierarchial chain
    AnglesSubtract(headAngles.as_ptr(), torsoAngles.as_ptr(), headAngles.as_mut_ptr());
    AnglesSubtract(torsoAngles.as_ptr(), legsAngles.as_ptr(), torsoAngles.as_mut_ptr());
    AnglesToAxis(legsAngles.as_ptr(), legs);
    AnglesToAxis(torsoAngles.as_ptr(), torso);
    AnglesToAxis(headAngles.as_ptr(), head);
}

//==========================================================================

unsafe fn CG_HasteTrail(cx: Cx, cent: *mut centity_t) {
    let smoke: *mut localEntity_t;
    let mut origin: vec3_t = [0.0; 3];
    let anim: c_int;

    if (*cent).trailTime > cx.cg.time {
        return;
    }
    anim = (*cent).pe.legs.animationNumber & !ANIM_TOGGLEBIT;
    if anim != LEGS_RUN && anim != LEGS_BACK {
        return;
    }

    (*cent).trailTime = (*cent).trailTime.wrapping_add(100);
    if (*cent).trailTime < cx.cg.time {
        (*cent).trailTime = cx.cg.time;
    }

    VectorCopy(v!((*cent).lerpOrigin), origin.as_mut_ptr());
    origin[2] -= 16.0;

    smoke = CG_SmokePuff(
        cx,
        origin.as_ptr(),
        addr_of!(vec3_origin) as *const vec_t,
        8.0,
        1.0,
        1.0,
        1.0,
        1.0,
        500.0,
        cx.cg.time,
        0,
        0,
        cx.cgs.media.hastePuffShader,
    );

    // use the optimized local entity add
    (*smoke).leType = LE_SCALE_FADE;
}

#[cfg(missionpack)]
unsafe fn CG_BreathPuffs(cx: Cx, cent: *mut centity_t, head: *mut refEntity_t) {
    let ci: *mut clientInfo_t;
    let mut up: vec3_t = [0.0; 3];
    let mut origin: vec3_t = [0.0; 3];
    let contents: c_int;

    ci = clientinfo(cx, (*cent).currentState.number);

    if cx.cv.cg_enableBreath.integer == 0 {
        return;
    }
    if (*cent).currentState.number == cx.cg.snap().ps.clientNum && cx.cg.renderingThirdPerson == 0 {
        return;
    }
    if (*cent).currentState.eFlags & EF_DEAD != 0 {
        return;
    }
    contents = trap_CM_PointContents(&(*head).origin, 0);
    if contents & (CONTENTS_WATER | CONTENTS_SLIME | CONTENTS_LAVA) != 0 {
        return;
    }
    if (*ci).breathPuffTime > cx.cg.time {
        return;
    }

    VectorSet(up.as_mut_ptr(), 0.0, 0.0, 8.0);
    VectorMA(v!((*head).origin), 8.0, v!((*head).axis[0]), origin.as_mut_ptr());
    VectorMA(origin.as_ptr(), -4.0, v!((*head).axis[2]), origin.as_mut_ptr());
    CG_SmokePuff(
        cx,
        origin.as_ptr(),
        up.as_ptr(),
        16.0,
        1.0,
        1.0,
        1.0,
        0.66f32,
        1500.0,
        cx.cg.time,
        cx.cg.time.wrapping_add(400),
        LEF_PUFF_DONT_SCALE,
        cx.cgs.media.shotgunSmokePuffShader,
    );
    (*ci).breathPuffTime = cx.cg.time.wrapping_add(2000);
}

#[cfg(missionpack)]
unsafe fn CG_DustTrail(cx: Cx, cent: *mut centity_t) {
    let anim: c_int;
    let mut end: vec3_t = [0.0; 3];
    let mut vel: vec3_t = [0.0; 3];
    let mut tr: trace_t = core::mem::zeroed();

    if cx.cv.cg_enableDust.integer == 0 {
        return;
    }

    if (*cent).dustTrailTime > cx.cg.time {
        return;
    }

    anim = (*cent).pe.legs.animationNumber & !ANIM_TOGGLEBIT;
    if anim != LEGS_LANDB && anim != LEGS_LAND {
        return;
    }

    (*cent).dustTrailTime = (*cent).dustTrailTime.wrapping_add(40);
    if (*cent).dustTrailTime < cx.cg.time {
        (*cent).dustTrailTime = cx.cg.time;
    }

    VectorCopy(v!((*cent).currentState.pos.trBase), end.as_mut_ptr());
    end[2] -= 64.0;
    CG_Trace(
        cx,
        &mut tr,
        v!((*cent).currentState.pos.trBase),
        null(),
        null(),
        end.as_ptr(),
        (*cent).currentState.number,
        MASK_PLAYERSOLID,
    );

    if tr.surfaceFlags & SURF_DUST == 0 {
        return;
    }

    VectorCopy(v!((*cent).currentState.pos.trBase), end.as_mut_ptr());
    end[2] -= 16.0;

    VectorSet(vel.as_mut_ptr(), 0.0, 0.0, -30.0);
    let _dust = CG_SmokePuff(
        cx,
        end.as_ptr(),
        vel.as_ptr(),
        24.0,
        0.8f32,
        0.8f32,
        0.7f32,
        0.33f32,
        500.0,
        cx.cg.time,
        0,
        0,
        cx.cgs.media.dustPuffShader,
    );
}

unsafe fn CG_TrailItem(cent: *mut centity_t, hModel: qhandle_t) {
    let mut ent: refEntity_t;
    let mut angles: vec3_t = [0.0; 3];
    let mut axis: [vec3_t; 3] = [[0.0; 3]; 3];

    VectorCopy(v!((*cent).lerpAngles), angles.as_mut_ptr());
    angles[PITCH] = 0.0;
    angles[ROLL] = 0.0;
    AnglesToAxis(angles.as_ptr(), axis.as_mut_ptr());

    ent = core::mem::zeroed();
    VectorMA(v!((*cent).lerpOrigin), -16.0, axis[0].as_ptr(), ent.origin.as_mut_ptr());
    ent.origin[2] += 16.0;
    angles[YAW] += 90.0;
    AnglesToAxis(angles.as_ptr(), ent.axis.as_mut_ptr());

    ent.hModel = hModel;
    trap_R_AddRefEntityToScene(&ent);
}

unsafe fn CG_PlayerFlag(cx: Cx, cent: *mut centity_t, hSkin: qhandle_t, torso: *mut refEntity_t) {
    let ci: *mut clientInfo_t;
    let mut pole: refEntity_t;
    let mut flag: refEntity_t;
    let mut angles: vec3_t = [0.0; 3];
    let mut dir: vec3_t = [0.0; 3];
    let legsAnim: c_int;
    let flagAnim: c_int;
    let updateangles: c_int;
    let angle: f32;
    let mut d: f32;

    // show the flag pole model
    pole = core::mem::zeroed();
    pole.hModel = cx.cgs.media.flagPoleModel;
    VectorCopy(v!((*torso).lightingOrigin), pole.lightingOrigin.as_mut_ptr());
    pole.shadowPlane = (*torso).shadowPlane;
    pole.renderfx = (*torso).renderfx;
    CG_PositionEntityOnTag(&mut pole, torso, (*torso).hModel, c!("tag_flag") as *mut c_char);
    trap_R_AddRefEntityToScene(&pole);

    // show the flag model
    flag = core::mem::zeroed();
    flag.hModel = cx.cgs.media.flagFlapModel;
    flag.customSkin = hSkin;
    VectorCopy(v!((*torso).lightingOrigin), flag.lightingOrigin.as_mut_ptr());
    flag.shadowPlane = (*torso).shadowPlane;
    flag.renderfx = (*torso).renderfx;

    VectorClear(angles.as_mut_ptr());

    legsAnim = (*cent).currentState.legsAnim & !ANIM_TOGGLEBIT;
    if legsAnim == LEGS_IDLE || legsAnim == LEGS_IDLECR {
        flagAnim = FLAG_STAND;
        updateangles = qfalse as c_int;
    } else if legsAnim == LEGS_WALK || legsAnim == LEGS_WALKCR {
        flagAnim = FLAG_STAND;
        updateangles = qtrue as c_int;
    } else {
        flagAnim = FLAG_RUN;
        updateangles = qtrue as c_int;
    }

    if updateangles != 0 {
        VectorCopy(v!((*cent).currentState.pos.trDelta), dir.as_mut_ptr());
        // add gravity
        dir[2] += 100.0;
        VectorNormalize(dir.as_mut_ptr());
        d = DotProduct(pole.axis[2].as_ptr(), dir.as_ptr());
        // if there is anough movement orthogonal to the flag pole
        if (d as f64).abs() < 0.9 {
            //
            d = DotProduct(pole.axis[0].as_ptr(), dir.as_ptr());
            if d > 1.0 {
                d = 1.0;
            } else if d < -1.0 {
                d = -1.0;
            }
            angle = (d as f64).acos() as f32;

            d = DotProduct(pole.axis[1].as_ptr(), dir.as_ptr());
            if d < 0.0 {
                angles[YAW] = (360.0 - (angle * 180.0) as f64 / M_PI) as f32;
            } else {
                angles[YAW] = ((angle * 180.0) as f64 / M_PI) as f32;
            }
            if angles[YAW] < 0.0 {
                angles[YAW] += 360.0;
            }
            if angles[YAW] > 360.0 {
                angles[YAW] -= 360.0;
            }

            //vectoangles( cent->currentState.pos.trDelta, tmpangles );
            //angles[YAW] = tmpangles[YAW] + 45 - cent->pe.torso.yawAngle;
            // change the yaw angle
            CG_SwingAngles(
                cx,
                angles[YAW],
                25.0,
                90.0,
                0.15f32,
                addr_of_mut!((*cent).pe.flag.yawAngle),
                addr_of_mut!((*cent).pe.flag.yawing),
            );
        }
    }

    // set the yaw angle
    angles[YAW] = (*cent).pe.flag.yawAngle;
    // lerp the flag animation frames
    ci = clientinfo(cx, (*cent).currentState.clientNum);
    CG_RunLerpFrame(cx, ci, addr_of_mut!((*cent).pe.flag), flagAnim, 1.0);
    flag.oldframe = (*cent).pe.flag.oldFrame;
    flag.frame = (*cent).pe.flag.frame;
    flag.backlerp = (*cent).pe.flag.backlerp;

    AnglesToAxis(angles.as_ptr(), flag.axis.as_mut_ptr());
    CG_PositionRotatedEntityOnTag(&mut flag, &pole, pole.hModel, c!("tag_flag") as *mut c_char);

    trap_R_AddRefEntityToScene(&flag);
}

#[cfg(missionpack)]
unsafe fn CG_PlayerTokens(mut cx: Cx, cent: *mut centity_t, renderfx: c_int) {
    let mut tokens: c_int;
    let mut i: c_int;
    let mut j: c_int;
    let mut angle: f32;
    let mut ent: refEntity_t;
    let mut dir: vec3_t = [0.0; 3];
    let mut origin: vec3_t = [0.0; 3];
    let trail: *mut skulltrail_t;
    trail = (addr_of_mut!(cx.cg.skulltrails) as *mut skulltrail_t).offset((*cent).currentState.number as isize);
    let positions = addr_of_mut!((*trail).positions) as *mut vec3_t;
    let pos = |n: c_int| positions.offset(n as isize) as *mut vec_t;
    tokens = (*cent).currentState.generic1;
    if tokens == 0 {
        (*trail).numpositions = 0;
        return;
    }

    if tokens > MAX_SKULLTRAIL {
        tokens = MAX_SKULLTRAIL;
    }

    // add skulls if there are more than last time
    i = 0;
    while i < tokens.wrapping_sub((*trail).numpositions) {
        j = (*trail).numpositions;
        while j > 0 {
            VectorCopy(pos(j - 1), pos(j));
            j -= 1;
        }
        VectorCopy(v!((*cent).lerpOrigin), pos(0));
        i += 1;
    }
    (*trail).numpositions = tokens;

    // move all the skulls along the trail
    VectorCopy(v!((*cent).lerpOrigin), origin.as_mut_ptr());
    i = 0;
    while i < (*trail).numpositions {
        VectorSubtract(pos(i), origin.as_ptr(), dir.as_mut_ptr());
        if VectorNormalize(dir.as_mut_ptr()) > 30.0 {
            VectorMA(origin.as_ptr(), 30.0, dir.as_ptr(), pos(i));
        }
        VectorCopy(pos(i), origin.as_mut_ptr());
        i += 1;
    }

    ent = core::mem::zeroed();
    if (*clientinfo(cx, (*cent).currentState.clientNum)).team == TEAM_BLUE {
        ent.hModel = cx.cgs.media.redCubeModel;
    } else {
        ent.hModel = cx.cgs.media.blueCubeModel;
    }
    ent.renderfx = renderfx;

    VectorCopy(v!((*cent).lerpOrigin), origin.as_mut_ptr());
    i = 0;
    while i < (*trail).numpositions {
        VectorSubtract(origin.as_ptr(), pos(i), ent.axis[0].as_mut_ptr());
        ent.axis[0][2] = 0.0;
        VectorNormalize(ent.axis[0].as_mut_ptr());
        VectorSet(ent.axis[2].as_mut_ptr(), 0.0, 0.0, 1.0);
        CrossProduct(ent.axis[0].as_ptr(), ent.axis[2].as_ptr(), ent.axis[1].as_mut_ptr());

        VectorCopy(pos(i), ent.origin.as_mut_ptr());
        angle = ((cx.cg.time.wrapping_add(500 * MAX_SKULLTRAIL).wrapping_sub(500i32.wrapping_mul(i)) / 16 & 255) as f64
            * (M_PI * 2.0)
            / 255.0) as f32;
        ent.origin[2] = (ent.origin[2] as f64 + (angle as f64).sin() * 10.0) as f32;
        trap_R_AddRefEntityToScene(&ent);
        VectorCopy(pos(i), origin.as_mut_ptr());
        i += 1;
    }
}

unsafe fn CG_PlayerPowerups(cx: Cx, cent: *mut centity_t, torso: *mut refEntity_t) {
    let powerups: c_int;
    let ci: *mut clientInfo_t;

    powerups = (*cent).currentState.powerups;
    if powerups == 0 {
        return;
    }

    // quad gives a dlight
    if powerups & (1 << PW_QUAD) != 0 {
        trap_R_AddLightToScene(&(*cent).lerpOrigin, (200 + (rand() & 31)) as f32, 0.2f32, 0.2f32, 1.0);
    }

    // flight plays a looped sound
    if powerups & (1 << PW_FLIGHT) != 0 {
        trap_S_AddLoopingSound(
            (*cent).currentState.number,
            &(*cent).lerpOrigin,
            &vec3_origin,
            cx.cgs.media.flightSound,
        );
    }

    ci = clientinfo(cx, (*cent).currentState.clientNum);
    // redflag
    if powerups & (1 << PW_REDFLAG) != 0 {
        if (*ci).newAnims != 0 {
            CG_PlayerFlag(cx, cent, cx.cgs.media.redFlagFlapSkin, torso);
        } else {
            CG_TrailItem(cent, cx.cgs.media.redFlagModel);
        }
        trap_R_AddLightToScene(&(*cent).lerpOrigin, (200 + (rand() & 31)) as f32, 1.0, 0.2f32, 0.2f32);
    }

    // blueflag
    if powerups & (1 << PW_BLUEFLAG) != 0 {
        if (*ci).newAnims != 0 {
            CG_PlayerFlag(cx, cent, cx.cgs.media.blueFlagFlapSkin, torso);
        } else {
            CG_TrailItem(cent, cx.cgs.media.blueFlagModel);
        }
        trap_R_AddLightToScene(&(*cent).lerpOrigin, (200 + (rand() & 31)) as f32, 0.2f32, 0.2f32, 1.0);
    }

    // neutralflag
    if powerups & (1 << PW_NEUTRALFLAG) != 0 {
        if (*ci).newAnims != 0 {
            CG_PlayerFlag(cx, cent, cx.cgs.media.neutralFlagFlapSkin, torso);
        } else {
            CG_TrailItem(cent, cx.cgs.media.neutralFlagModel);
        }
        trap_R_AddLightToScene(&(*cent).lerpOrigin, (200 + (rand() & 31)) as f32, 1.0, 1.0, 1.0);
    }

    // haste leaves smoke trails
    if powerups & (1 << PW_HASTE) != 0 {
        CG_HasteTrail(cx, cent);
    }
}

/// Float a sprite over the player's head
unsafe fn CG_PlayerFloatSprite(cx: Cx, cent: *mut centity_t, shader: qhandle_t) {
    let rf: c_int;
    let mut ent: refEntity_t;

    if (*cent).currentState.number == cx.cg.snap().ps.clientNum && cx.cg.renderingThirdPerson == 0 {
        rf = RF_THIRD_PERSON; // only show in mirrors
    } else {
        rf = 0;
    }

    ent = core::mem::zeroed();
    VectorCopy(v!((*cent).lerpOrigin), ent.origin.as_mut_ptr());
    ent.origin[2] += 48.0;
    ent.reType = RT_SPRITE;
    ent.customShader = shader;
    ent.radius = 10.0;
    ent.renderfx = rf;
    ent.shaderRGBA[0] = 255;
    ent.shaderRGBA[1] = 255;
    ent.shaderRGBA[2] = 255;
    ent.shaderRGBA[3] = 255;
    trap_R_AddRefEntityToScene(&ent);
}

/// Float sprites over the player's head
unsafe fn CG_PlayerSprites(cx: Cx, cent: *mut centity_t) {
    let team: c_int;

    if (*cent).currentState.eFlags & EF_CONNECTION != 0 {
        CG_PlayerFloatSprite(cx, cent, cx.cgs.media.connectionShader);
        return;
    }

    if (*cent).currentState.eFlags & EF_TALK != 0 {
        CG_PlayerFloatSprite(cx, cent, cx.cgs.media.balloonShader);
        return;
    }

    if (*cent).currentState.eFlags & EF_AWARD_IMPRESSIVE != 0 {
        CG_PlayerFloatSprite(cx, cent, cx.cgs.media.medalImpressive);
        return;
    }

    if (*cent).currentState.eFlags & EF_AWARD_EXCELLENT != 0 {
        CG_PlayerFloatSprite(cx, cent, cx.cgs.media.medalExcellent);
        return;
    }

    if (*cent).currentState.eFlags & EF_AWARD_GAUNTLET != 0 {
        CG_PlayerFloatSprite(cx, cent, cx.cgs.media.medalGauntlet);
        return;
    }

    if (*cent).currentState.eFlags & EF_AWARD_DEFEND != 0 {
        CG_PlayerFloatSprite(cx, cent, cx.cgs.media.medalDefend);
        return;
    }

    if (*cent).currentState.eFlags & EF_AWARD_ASSIST != 0 {
        CG_PlayerFloatSprite(cx, cent, cx.cgs.media.medalAssist);
        return;
    }

    if (*cent).currentState.eFlags & EF_AWARD_CAP != 0 {
        CG_PlayerFloatSprite(cx, cent, cx.cgs.media.medalCapture);
        return;
    }

    team = (*clientinfo(cx, (*cent).currentState.clientNum)).team;
    if (*cent).currentState.eFlags & EF_DEAD == 0
        && cx.cg.snap().ps.persistant[PERS_TEAM as usize] == team
        && cx.cgs.gametype >= GT_TEAM
    {
        if cx.cv.cg_drawFriend.integer != 0 {
            CG_PlayerFloatSprite(cx, cent, cx.cgs.media.friendShader);
        }
        return;
    }
}

const SHADOW_DISTANCE: f32 = 128.0;

/// Returns the Z component of the surface being shadowed
///
///   should it return a full plane instead of a Z?
unsafe fn CG_PlayerShadow(cx: Cx, cent: *mut centity_t, shadowPlane: *mut f32) -> qboolean {
    let mut end: vec3_t = [0.0; 3];
    let mins: vec3_t = [-15.0, -15.0, 0.0];
    let maxs: vec3_t = [15.0, 15.0, 2.0];
    let mut trace: trace_t = core::mem::zeroed();
    let alpha: f32;

    *shadowPlane = 0.0;

    if cx.cv.cg_shadows.integer == 0 {
        return qfalse;
    }

    // no shadows when invisible
    if (*cent).currentState.powerups & (1 << PW_INVIS) != 0 {
        return qfalse;
    }

    // send a trace down from the player to the ground
    VectorCopy(v!((*cent).lerpOrigin), end.as_mut_ptr());
    end[2] -= SHADOW_DISTANCE;

    trap_CM_BoxTrace(&mut trace, &(*cent).lerpOrigin, &end, Some(&mins), Some(&maxs), 0, MASK_PLAYERSOLID);

    // no shadow if too high
    if trace.fraction == 1.0 || trace.startsolid != 0 || trace.allsolid != 0 {
        return qfalse;
    }

    *shadowPlane = trace.endpos[2] + 1.0;

    if cx.cv.cg_shadows.integer != 1 {
        // no mark for stencil or projection shadows
        return qtrue;
    }

    // fade the shadow out with height
    alpha = (1.0 - trace.fraction as f64) as f32;

    // bk0101022 - hack / FPE - bogus planes?
    //assert( DotProduct( trace.plane.normal, trace.plane.normal ) != 0.0f )

    // add the mark as a temporary, so it goes directly to the renderer
    // without taking a spot in the cg_marks array
    CG_ImpactMark(
        cx,
        cx.cgs.media.shadowMarkShader,
        trace.endpos.as_ptr(),
        trace.plane.normal.as_ptr(),
        (*cent).pe.legs.yawAngle,
        alpha,
        alpha,
        alpha,
        1.0,
        qfalse,
        24.0,
        qtrue,
    );

    qtrue
}

/// Draw a mark at the water surface
unsafe fn CG_PlayerSplash(cx: Cx, cent: *mut centity_t) {
    let mut start: vec3_t = [0.0; 3];
    let mut end: vec3_t = [0.0; 3];
    let mut trace: trace_t = core::mem::zeroed();
    let mut contents: c_int;
    let mut verts: [polyVert_t; 4] = core::mem::zeroed();

    if cx.cv.cg_shadows.integer == 0 {
        return;
    }

    VectorCopy(v!((*cent).lerpOrigin), end.as_mut_ptr());
    end[2] -= 24.0;

    // if the feet aren't in liquid, don't make a mark
    // this won't handle moving water brushes, but they wouldn't draw right anyway...
    contents = trap_CM_PointContents(&end, 0);
    if contents & (CONTENTS_WATER | CONTENTS_SLIME | CONTENTS_LAVA) == 0 {
        return;
    }

    VectorCopy(v!((*cent).lerpOrigin), start.as_mut_ptr());
    start[2] += 32.0;

    // if the head isn't out of liquid, don't make a mark
    contents = trap_CM_PointContents(&start, 0);
    if contents & (CONTENTS_SOLID | CONTENTS_WATER | CONTENTS_SLIME | CONTENTS_LAVA) != 0 {
        return;
    }

    // trace down to find the surface
    trap_CM_BoxTrace(&mut trace, &start, &end, None, None, 0, CONTENTS_WATER | CONTENTS_SLIME | CONTENTS_LAVA);

    if trace.fraction == 1.0 {
        return;
    }

    // create a mark polygon
    VectorCopy(trace.endpos.as_ptr(), verts[0].xyz.as_mut_ptr());
    verts[0].xyz[0] -= 32.0;
    verts[0].xyz[1] -= 32.0;
    verts[0].st[0] = 0.0;
    verts[0].st[1] = 0.0;
    verts[0].modulate[0] = 255;
    verts[0].modulate[1] = 255;
    verts[0].modulate[2] = 255;
    verts[0].modulate[3] = 255;

    VectorCopy(trace.endpos.as_ptr(), verts[1].xyz.as_mut_ptr());
    verts[1].xyz[0] -= 32.0;
    verts[1].xyz[1] += 32.0;
    verts[1].st[0] = 0.0;
    verts[1].st[1] = 1.0;
    verts[1].modulate[0] = 255;
    verts[1].modulate[1] = 255;
    verts[1].modulate[2] = 255;
    verts[1].modulate[3] = 255;

    VectorCopy(trace.endpos.as_ptr(), verts[2].xyz.as_mut_ptr());
    verts[2].xyz[0] += 32.0;
    verts[2].xyz[1] += 32.0;
    verts[2].st[0] = 1.0;
    verts[2].st[1] = 1.0;
    verts[2].modulate[0] = 255;
    verts[2].modulate[1] = 255;
    verts[2].modulate[2] = 255;
    verts[2].modulate[3] = 255;

    VectorCopy(trace.endpos.as_ptr(), verts[3].xyz.as_mut_ptr());
    verts[3].xyz[0] += 32.0;
    verts[3].xyz[1] -= 32.0;
    verts[3].st[0] = 1.0;
    verts[3].st[1] = 0.0;
    verts[3].modulate[0] = 255;
    verts[3].modulate[1] = 255;
    verts[3].modulate[2] = 255;
    verts[3].modulate[3] = 255;

    trap_R_AddPolyToScene(cx.cgs.media.wakeMarkShader, &verts);
}

/// Adds a piece with modifications or duplications for powerups
/// Also called by CG_Missile for quad rockets, but nobody can tell...
pub unsafe extern "C-unwind" fn CG_AddRefEntityWithPowerups(
    cx: Cx,
    ent: *mut refEntity_t,
    state: *mut entityState_t,
    team: c_int,
) {
    if (*state).powerups & (1 << PW_INVIS) != 0 {
        (*ent).customShader = cx.cgs.media.invisShader;
        trap_R_AddRefEntityToScene(&*ent);
    } else {
        /*
        if ( state->eFlags & EF_KAMIKAZE ) {
            if (team == TEAM_BLUE)
                ent->customShader = cgs.media.blueKamikazeShader;
            else
                ent->customShader = cgs.media.redKamikazeShader;
            trap_R_AddRefEntityToScene( &*ent );
        }
        else {*/
        trap_R_AddRefEntityToScene(&*ent);
        //}

        if (*state).powerups & (1 << PW_QUAD) != 0 {
            if team == TEAM_RED {
                (*ent).customShader = cx.cgs.media.redQuadShader;
            } else {
                (*ent).customShader = cx.cgs.media.quadShader;
            }
            trap_R_AddRefEntityToScene(&*ent);
        }
        if (*state).powerups & (1 << PW_REGEN) != 0 {
            if (cx.cg.time / 100) % 10 == 1 {
                (*ent).customShader = cx.cgs.media.regenShader;
                trap_R_AddRefEntityToScene(&*ent);
            }
        }
        if (*state).powerups & (1 << PW_BATTLESUIT) != 0 {
            (*ent).customShader = cx.cgs.media.battleSuitShader;
            trap_R_AddRefEntityToScene(&*ent);
        }
    }
}

pub unsafe extern "C-unwind" fn CG_Player(cx: Cx, cent: *mut centity_t) {
    let ci: *mut clientInfo_t;
    let mut legs: refEntity_t;
    let mut torso: refEntity_t;
    let mut head: refEntity_t;
    let clientNum: c_int;
    let mut renderfx: c_int;
    let shadow: qboolean;
    let mut shadowPlane: f32 = 0.0;
    #[cfg(missionpack)]
    let mut skull: refEntity_t;
    #[cfg(missionpack)]
    let mut powerup: refEntity_t;
    #[cfg(missionpack)]
    let t: c_int;
    #[cfg(missionpack)]
    let mut c: f32;
    #[cfg(missionpack)]
    let mut angle: f32;
    #[cfg(missionpack)]
    let mut dir: vec3_t = [0.0; 3];
    #[cfg(missionpack)]
    let mut angles: vec3_t = [0.0; 3];

    // the client number is stored in clientNum.  It can't be derived
    // from the entity number, because a single client may have
    // multiple corpses on the level using the same clientinfo
    clientNum = (*cent).currentState.clientNum;
    if clientNum < 0 || clientNum >= MAX_CLIENTS {
        cg_error!(c!("Bad clientNum on player entity"));
    }
    ci = clientinfo(cx, clientNum);

    // it is possible to see corpses from disconnected players that may
    // not have valid clientinfo
    if (*ci).infoValid == 0 {
        return;
    }

    // get the player model information
    renderfx = 0;
    if (*cent).currentState.number == cx.cg.snap().ps.clientNum {
        if cx.cg.renderingThirdPerson == 0 {
            renderfx = RF_THIRD_PERSON; // only draw in mirrors
        } else if cx.cv.cg_cameraMode.integer != 0 {
            return;
        }
    }

    legs = core::mem::zeroed();
    torso = core::mem::zeroed();
    head = core::mem::zeroed();

    // get the rotation information
    CG_PlayerAngles(cx, cent, legs.axis.as_mut_ptr(), torso.axis.as_mut_ptr(), head.axis.as_mut_ptr());

    // get the animation state (after rotation, to allow feet shuffle)
    CG_PlayerAnimation(
        cx,
        cent,
        &mut legs.oldframe,
        &mut legs.frame,
        &mut legs.backlerp,
        &mut torso.oldframe,
        &mut torso.frame,
        &mut torso.backlerp,
    );

    // add the talk baloon or disconnect icon
    CG_PlayerSprites(cx, cent);

    // add the shadow
    shadow = CG_PlayerShadow(cx, cent, &mut shadowPlane);

    // add a water splash if partially in and out of water
    CG_PlayerSplash(cx, cent);

    if cx.cv.cg_shadows.integer == 3 && shadow != 0 {
        renderfx |= RF_SHADOW_PLANE;
    }
    renderfx |= RF_LIGHTING_ORIGIN; // use the same origin for all
    #[cfg(missionpack)]
    {
        if cx.cgs.gametype == GT_HARVESTER {
            CG_PlayerTokens(cx, cent, renderfx);
        }
    }
    //
    // add the legs
    //
    legs.hModel = (*ci).legsModel;
    legs.customSkin = (*ci).legsSkin;

    VectorCopy(v!((*cent).lerpOrigin), legs.origin.as_mut_ptr());

    VectorCopy(v!((*cent).lerpOrigin), legs.lightingOrigin.as_mut_ptr());
    legs.shadowPlane = shadowPlane;
    legs.renderfx = renderfx;
    VectorCopy(legs.origin.as_ptr(), legs.oldorigin.as_mut_ptr()); // don't positionally lerp at all

    CG_AddRefEntityWithPowerups(cx, &mut legs, addr_of_mut!((*cent).currentState), (*ci).team);

    // if the model failed, allow the default nullmodel to be displayed
    if legs.hModel == 0 {
        return;
    }

    //
    // add the torso
    //
    torso.hModel = (*ci).torsoModel;
    if torso.hModel == 0 {
        return;
    }

    torso.customSkin = (*ci).torsoSkin;

    VectorCopy(v!((*cent).lerpOrigin), torso.lightingOrigin.as_mut_ptr());

    CG_PositionRotatedEntityOnTag(&mut torso, &legs, (*ci).legsModel, c!("tag_torso") as *mut c_char);

    torso.shadowPlane = shadowPlane;
    torso.renderfx = renderfx;

    CG_AddRefEntityWithPowerups(cx, &mut torso, addr_of_mut!((*cent).currentState), (*ci).team);

    #[cfg(missionpack)]
    {
        if (*cent).currentState.eFlags & EF_KAMIKAZE != 0 {
            skull = core::mem::zeroed();

            VectorCopy(v!((*cent).lerpOrigin), skull.lightingOrigin.as_mut_ptr());
            skull.shadowPlane = shadowPlane;
            skull.renderfx = renderfx;

            if (*cent).currentState.eFlags & EF_DEAD != 0 {
                // one skull bobbing above the dead body
                angle = (((cx.cg.time / 7) & 255) as f64 * (M_PI * 2.0) / 255.0) as f32;
                if angle as f64 > M_PI * 2.0 {
                    angle -= M_PI as f32 * 2.0;
                }
                dir[0] = ((angle as f64).sin() * 20.0) as f32;
                dir[1] = ((angle as f64).cos() * 20.0) as f32;
                angle = (((cx.cg.time / 4) & 255) as f64 * (M_PI * 2.0) / 255.0) as f32;
                dir[2] = (15.0 + (angle as f64).sin() * 8.0) as f32;
                VectorAdd(torso.origin.as_ptr(), dir.as_ptr(), skull.origin.as_mut_ptr());

                dir[2] = 0.0;
                VectorCopy(dir.as_ptr(), skull.axis[1].as_mut_ptr());
                VectorNormalize(skull.axis[1].as_mut_ptr());
                VectorSet(skull.axis[2].as_mut_ptr(), 0.0, 0.0, 1.0);
                CrossProduct(skull.axis[1].as_ptr(), skull.axis[2].as_ptr(), skull.axis[0].as_mut_ptr());

                skull.hModel = cx.cgs.media.kamikazeHeadModel;
                trap_R_AddRefEntityToScene(&skull);
                skull.hModel = cx.cgs.media.kamikazeHeadTrail;
                trap_R_AddRefEntityToScene(&skull);
            } else {
                // three skulls spinning around the player
                angle = (((cx.cg.time / 4) & 255) as f64 * (M_PI * 2.0) / 255.0) as f32;
                dir[0] = ((angle as f64).cos() * 20.0) as f32;
                dir[1] = ((angle as f64).sin() * 20.0) as f32;
                dir[2] = ((angle as f64).cos() * 20.0) as f32;
                VectorAdd(torso.origin.as_ptr(), dir.as_ptr(), skull.origin.as_mut_ptr());

                angles[0] = ((angle as f64).sin() * 30.0) as f32;
                angles[1] = ((angle * 180.0) as f64 / M_PI + 90.0) as f32;
                if angles[1] > 360.0 {
                    angles[1] -= 360.0;
                }
                angles[2] = 0.0;
                AnglesToAxis(angles.as_ptr(), skull.axis.as_mut_ptr());

                /*
                dir[2] = 0;
                VectorInverse(dir);
                VectorCopy(dir, skull.axis[1]);
                VectorNormalize(skull.axis[1]);
                VectorSet(skull.axis[2], 0, 0, 1);
                CrossProduct(skull.axis[1], skull.axis[2], skull.axis[0]);
                */

                skull.hModel = cx.cgs.media.kamikazeHeadModel;
                trap_R_AddRefEntityToScene(&skull);
                // flip the trail because this skull is spinning in the other direction
                VectorInverse(skull.axis[1].as_mut_ptr());
                skull.hModel = cx.cgs.media.kamikazeHeadTrail;
                trap_R_AddRefEntityToScene(&skull);

                angle = (((cx.cg.time / 4) & 255) as f64 * (M_PI * 2.0) / 255.0 + M_PI) as f32;
                if angle as f64 > M_PI * 2.0 {
                    angle -= M_PI as f32 * 2.0;
                }
                dir[0] = ((angle as f64).sin() * 20.0) as f32;
                dir[1] = ((angle as f64).cos() * 20.0) as f32;
                dir[2] = ((angle as f64).cos() * 20.0) as f32;
                VectorAdd(torso.origin.as_ptr(), dir.as_ptr(), skull.origin.as_mut_ptr());

                angles[0] = ((angle as f64 - 0.5 * M_PI).cos() * 30.0) as f32;
                angles[1] = (360.0 - (angle * 180.0) as f64 / M_PI) as f32;
                if angles[1] > 360.0 {
                    angles[1] -= 360.0;
                }
                angles[2] = 0.0;
                AnglesToAxis(angles.as_ptr(), skull.axis.as_mut_ptr());

                /*
                dir[2] = 0;
                VectorCopy(dir, skull.axis[1]);
                VectorNormalize(skull.axis[1]);
                VectorSet(skull.axis[2], 0, 0, 1);
                CrossProduct(skull.axis[1], skull.axis[2], skull.axis[0]);
                */

                skull.hModel = cx.cgs.media.kamikazeHeadModel;
                trap_R_AddRefEntityToScene(&skull);
                skull.hModel = cx.cgs.media.kamikazeHeadTrail;
                trap_R_AddRefEntityToScene(&skull);

                angle = (((cx.cg.time / 3) & 255) as f64 * (M_PI * 2.0) / 255.0 + 0.5 * M_PI) as f32;
                if angle as f64 > M_PI * 2.0 {
                    angle -= M_PI as f32 * 2.0;
                }
                dir[0] = ((angle as f64).sin() * 20.0) as f32;
                dir[1] = ((angle as f64).cos() * 20.0) as f32;
                dir[2] = 0.0;
                VectorAdd(torso.origin.as_ptr(), dir.as_ptr(), skull.origin.as_mut_ptr());

                VectorCopy(dir.as_ptr(), skull.axis[1].as_mut_ptr());
                VectorNormalize(skull.axis[1].as_mut_ptr());
                VectorSet(skull.axis[2].as_mut_ptr(), 0.0, 0.0, 1.0);
                CrossProduct(skull.axis[1].as_ptr(), skull.axis[2].as_ptr(), skull.axis[0].as_mut_ptr());

                skull.hModel = cx.cgs.media.kamikazeHeadModel;
                trap_R_AddRefEntityToScene(&skull);
                skull.hModel = cx.cgs.media.kamikazeHeadTrail;
                trap_R_AddRefEntityToScene(&skull);
            }
        }

        if (*cent).currentState.powerups & (1 << PW_GUARD) != 0 {
            powerup = torso;
            powerup.hModel = cx.cgs.media.guardPowerupModel;
            powerup.frame = 0;
            powerup.oldframe = 0;
            powerup.customSkin = 0;
            trap_R_AddRefEntityToScene(&powerup);
        }
        if (*cent).currentState.powerups & (1 << PW_SCOUT) != 0 {
            powerup = torso;
            powerup.hModel = cx.cgs.media.scoutPowerupModel;
            powerup.frame = 0;
            powerup.oldframe = 0;
            powerup.customSkin = 0;
            trap_R_AddRefEntityToScene(&powerup);
        }
        if (*cent).currentState.powerups & (1 << PW_DOUBLER) != 0 {
            powerup = torso;
            powerup.hModel = cx.cgs.media.doublerPowerupModel;
            powerup.frame = 0;
            powerup.oldframe = 0;
            powerup.customSkin = 0;
            trap_R_AddRefEntityToScene(&powerup);
        }
        if (*cent).currentState.powerups & (1 << PW_AMMOREGEN) != 0 {
            powerup = torso;
            powerup.hModel = cx.cgs.media.ammoRegenPowerupModel;
            powerup.frame = 0;
            powerup.oldframe = 0;
            powerup.customSkin = 0;
            trap_R_AddRefEntityToScene(&powerup);
        }
        if (*cent).currentState.powerups & (1 << PW_INVULNERABILITY) != 0 {
            if (*ci).invulnerabilityStartTime == 0 {
                (*ci).invulnerabilityStartTime = cx.cg.time;
            }
            (*ci).invulnerabilityStopTime = cx.cg.time;
        } else {
            (*ci).invulnerabilityStartTime = 0;
        }
        if ((*cent).currentState.powerups & (1 << PW_INVULNERABILITY)) != 0
            || cx.cg.time.wrapping_sub((*ci).invulnerabilityStopTime) < 250
        {
            powerup = torso;
            powerup.hModel = cx.cgs.media.invulnerabilityPowerupModel;
            powerup.customSkin = 0;
            // always draw
            powerup.renderfx &= !RF_THIRD_PERSON;
            VectorCopy(v!((*cent).lerpOrigin), powerup.origin.as_mut_ptr());

            if cx.cg.time.wrapping_sub((*ci).invulnerabilityStartTime) < 250 {
                c = cx.cg.time.wrapping_sub((*ci).invulnerabilityStartTime) as f32 / 250.0;
            } else if cx.cg.time.wrapping_sub((*ci).invulnerabilityStopTime) < 250 {
                c = 250i32.wrapping_sub(cx.cg.time.wrapping_sub((*ci).invulnerabilityStopTime)) as f32 / 250.0;
            } else {
                c = 1.0;
            }
            VectorSet(powerup.axis[0].as_mut_ptr(), c, 0.0, 0.0);
            VectorSet(powerup.axis[1].as_mut_ptr(), 0.0, c, 0.0);
            VectorSet(powerup.axis[2].as_mut_ptr(), 0.0, 0.0, c);
            trap_R_AddRefEntityToScene(&powerup);
        }

        t = cx.cg.time.wrapping_sub((*ci).medkitUsageTime);
        if (*ci).medkitUsageTime != 0 && t < 500 {
            powerup = torso;
            powerup.hModel = cx.cgs.media.medkitUsageModel;
            powerup.customSkin = 0;
            // always draw
            powerup.renderfx &= !RF_THIRD_PERSON;
            VectorClear(angles.as_mut_ptr());
            AnglesToAxis(angles.as_ptr(), powerup.axis.as_mut_ptr());
            VectorCopy(v!((*cent).lerpOrigin), powerup.origin.as_mut_ptr());
            powerup.origin[2] += -24.0 + t as f32 * 80.0 / 500.0;
            if t > 400 {
                c = t.wrapping_sub(1000) as f32 * 255.0 / 100.0;
                // out of range for the byte (see the module's doc)
                powerup.shaderRGBA[0] = c_ftoi(255.0 - c) as byte;
                powerup.shaderRGBA[1] = c_ftoi(255.0 - c) as byte;
                powerup.shaderRGBA[2] = c_ftoi(255.0 - c) as byte;
                powerup.shaderRGBA[3] = c_ftoi(255.0 - c) as byte;
            } else {
                powerup.shaderRGBA[0] = 0xff;
                powerup.shaderRGBA[1] = 0xff;
                powerup.shaderRGBA[2] = 0xff;
                powerup.shaderRGBA[3] = 0xff;
            }
            trap_R_AddRefEntityToScene(&powerup);
        }
    }

    //
    // add the head
    //
    head.hModel = (*ci).headModel;
    if head.hModel == 0 {
        return;
    }
    head.customSkin = (*ci).headSkin;

    VectorCopy(v!((*cent).lerpOrigin), head.lightingOrigin.as_mut_ptr());

    CG_PositionRotatedEntityOnTag(&mut head, &torso, (*ci).torsoModel, c!("tag_head") as *mut c_char);

    head.shadowPlane = shadowPlane;
    head.renderfx = renderfx;

    CG_AddRefEntityWithPowerups(cx, &mut head, addr_of_mut!((*cent).currentState), (*ci).team);

    #[cfg(missionpack)]
    {
        CG_BreathPuffs(cx, cent, &mut head);

        CG_DustTrail(cx, cent);
    }

    //
    // add the gun / barrel / flash
    //
    CG_AddPlayerWeapon(cx, &mut torso, null_mut(), cent, (*ci).team);

    // add powerups floating behind the player
    CG_PlayerPowerups(cx, cent, &mut torso);
}

//=====================================================================

/// A player just came into view or teleported, so reset all animation info
pub unsafe extern "C-unwind" fn CG_ResetPlayerEntity(cx: Cx, cent: *mut centity_t) {
    (*cent).errorTime = -99999; // guarantee no error decay added
    (*cent).extrapolated = qfalse;

    CG_ClearLerpFrame(
        cx,
        clientinfo(cx, (*cent).currentState.clientNum),
        addr_of_mut!((*cent).pe.legs),
        (*cent).currentState.legsAnim,
    );
    CG_ClearLerpFrame(
        cx,
        clientinfo(cx, (*cent).currentState.clientNum),
        addr_of_mut!((*cent).pe.torso),
        (*cent).currentState.torsoAnim,
    );

    BG_EvaluateTrajectory(addr_of!((*cent).currentState.pos), cx.cg.time, v!((*cent).lerpOrigin));
    BG_EvaluateTrajectory(addr_of!((*cent).currentState.apos), cx.cg.time, v!((*cent).lerpAngles));

    VectorCopy(v!((*cent).lerpOrigin), v!((*cent).rawOrigin));
    VectorCopy(v!((*cent).lerpAngles), v!((*cent).rawAngles));

    (*cent).pe.legs = core::mem::zeroed();
    (*cent).pe.legs.yawAngle = (*cent).rawAngles[YAW];
    (*cent).pe.legs.yawing = qfalse;
    (*cent).pe.legs.pitchAngle = 0.0;
    (*cent).pe.legs.pitching = qfalse;

    (*cent).pe.torso = core::mem::zeroed();
    (*cent).pe.torso.yawAngle = (*cent).rawAngles[YAW];
    (*cent).pe.torso.yawing = qfalse;
    (*cent).pe.torso.pitchAngle = (*cent).rawAngles[PITCH];
    (*cent).pe.torso.pitching = qfalse;

    if cx.cv.cg_debugPosition.integer != 0 {
        // the yaw cast to int (see the module's doc)
        cg_printf!(c!("%i ResetPlayerEntity yaw=%i\n"), (*cent).currentState.number, c_ftoi((*cent).pe.torso.yawAngle),);
    }
}

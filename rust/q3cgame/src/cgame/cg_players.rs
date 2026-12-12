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
use std::ffi::CString;

q3zero::zeroable!(clientInfo_t);
q3zero::zeroable!(lerpFrame_t);

pub const cg_customSoundNames: [&CStr; 13] = [
    c"*death1.wav",
    c"*death2.wav",
    c"*death3.wav",
    c"*jump1.wav",
    c"*pain25_1.wav",
    c"*pain50_1.wav",
    c"*pain75_1.wav",
    c"*pain100_1.wav",
    c"*falling1.wav",
    c"*gasp.wav",
    c"*drown.wav",
    c"*fall1.wav",
    c"*taunt.wav",
];

/// the C string without its first character (`s + 1`)
fn after_first(s: &CStr) -> &CStr {
    CStr::from_bytes_with_nul(&s.to_bytes_with_nul()[1..]).unwrap_or(c"")
}

fn cstring(b: &[u8]) -> CString {
    CString::new(b).unwrap_or_default()
}

/// `strchr(buf, '/')` on a string buffer, and the split the C does there:
/// the buffer is cut at the slash (`*slash = 0`), and what followed it is
/// returned (`slash + 1`)
fn split_at_slash(buf: &mut [c_char]) -> Option<CString> {
    let owned = cstr(buf);
    let bytes = owned.to_bytes();
    let p = bytes.iter().position(|&b| b == b'/')?;
    let rest = cstring(&bytes[p + 1..]);
    buf[p] = 0;
    Some(rest)
}

pub fn CG_CustomSound(cx: Cx, mut clientNum: c_int, soundName: &CStr) -> sfxHandle_t {
    if soundName.to_bytes().first() != Some(&b'*') {
        return trap_S_RegisterSound(soundName, false);
    }

    if clientNum < 0 || clientNum >= MAX_CLIENTS {
        clientNum = 0;
    }

    let mut i = 0;
    while i < cg_customSoundNames.len() {
        if soundName == cg_customSoundNames[i] {
            return cx.cgs.clientinfo[clientNum as usize].sounds[i];
        }
        i += 1;
    }

    cg_error!(c"Unknown custom sound: %s", soundName);
    0
}

/*
=============================================================================

CLIENT INFO

=============================================================================
*/

/// Read a configuration file containing animation coutns and rates
/// models/players/visor/animation.cfg, etc
fn CG_ParseAnimationFile(filename: &CStr, ci: &mut clientInfo_t) -> qboolean {
    let mut i: c_int;
    let mut fps: f32;
    let mut skip: c_int;
    let mut text = [0 as c_char; 20000];
    let mut f: fileHandle_t = 0;

    let anim = &mut ci.animations;

    // load the file
    let len = trap_FS_FOpenFile(filename, Some(&mut f), FS_READ);
    if len <= 0 {
        return qfalse;
    }
    if len as usize >= size_of_val(&text) - 1 {
        cg_printf!(c"File %s too long\n", filename);
        return qfalse;
    }
    trap_FS_Read(&mut text[..len as usize], f);
    text[len as usize] = 0;
    trap_FS_FCloseFile(f);

    // parse the text
    let mut text_p: Option<&[c_char]> = Some(&text[..]);
    skip = 0; // quite the compiler warning

    ci.footsteps = FOOTSTEP_NORMAL;
    VectorClear(&mut ci.headOffset);
    ci.gender = GENDER_MALE;
    ci.fixedlegs = qfalse;
    ci.fixedtorso = qfalse;

    // read optional parameters
    loop {
        let prev = text_p; // so we can unget
        let mut token = COM_Parse(&mut text_p);
        if Q_stricmp(&token, c"footsteps") == 0 {
            token = COM_Parse(&mut text_p);
            if Q_stricmp(&token, c"default") == 0 || Q_stricmp(&token, c"normal") == 0 {
                ci.footsteps = FOOTSTEP_NORMAL;
            } else if Q_stricmp(&token, c"boot") == 0 {
                ci.footsteps = FOOTSTEP_BOOT;
            } else if Q_stricmp(&token, c"flesh") == 0 {
                ci.footsteps = FOOTSTEP_FLESH;
            } else if Q_stricmp(&token, c"mech") == 0 {
                ci.footsteps = FOOTSTEP_MECH;
            } else if Q_stricmp(&token, c"energy") == 0 {
                ci.footsteps = FOOTSTEP_ENERGY;
            } else {
                cg_printf!(c"Bad footsteps parm in %s: %s\n", filename, &token);
            }
            continue;
        } else if Q_stricmp(&token, c"headoffset") == 0 {
            i = 0;
            while i < 3 {
                token = COM_Parse(&mut text_p);
                ci.headOffset[i as usize] = atof(&token) as f32;
                i += 1;
            }
            continue;
        } else if Q_stricmp(&token, c"sex") == 0 {
            token = COM_Parse(&mut text_p);
            let c0 = token.to_bytes().first().copied().unwrap_or(0);
            if c0 == b'f' || c0 == b'F' {
                ci.gender = GENDER_FEMALE;
            } else if c0 == b'n' || c0 == b'N' {
                ci.gender = GENDER_NEUTER;
            } else {
                ci.gender = GENDER_MALE;
            }
            continue;
        } else if Q_stricmp(&token, c"fixedlegs") == 0 {
            ci.fixedlegs = qtrue;
            continue;
        } else if Q_stricmp(&token, c"fixedtorso") == 0 {
            ci.fixedtorso = qtrue;
            continue;
        }

        // if it is a number, start parsing animations
        let c0 = token.to_bytes().first().copied().unwrap_or(0);
        if c0 >= b'0' && c0 <= b'9' {
            text_p = prev; // unget the token
            break;
        }
        com_printf!(c"unknown token '%s' is %s\n", &token, filename);
    }

    // read information for each frame
    i = 0;
    while i < MAX_ANIMATIONS {
        let mut token = COM_Parse(&mut text_p);
        if token.to_bytes().is_empty() {
            if i >= TORSO_GETFLAG && i <= TORSO_NEGATIVE {
                let g = anim[TORSO_GESTURE as usize];
                anim[i as usize].firstFrame = g.firstFrame;
                anim[i as usize].frameLerp = g.frameLerp;
                anim[i as usize].initialLerp = g.initialLerp;
                anim[i as usize].loopFrames = g.loopFrames;
                anim[i as usize].numFrames = g.numFrames;
                anim[i as usize].reversed = qfalse as c_int;
                anim[i as usize].flipflop = qfalse as c_int;
                i += 1;
                continue;
            }
            break;
        }
        anim[i as usize].firstFrame = atoi(&token);
        // leg only frames are adjusted to not count the upper body only frames
        if i == LEGS_WALKCR {
            skip = anim[LEGS_WALKCR as usize].firstFrame.wrapping_sub(anim[TORSO_GESTURE as usize].firstFrame);
        }
        if i >= LEGS_WALKCR && i < TORSO_GETFLAG {
            anim[i as usize].firstFrame = anim[i as usize].firstFrame.wrapping_sub(skip);
        }

        token = COM_Parse(&mut text_p);
        if token.to_bytes().is_empty() {
            break;
        }
        anim[i as usize].numFrames = atoi(&token);

        anim[i as usize].reversed = qfalse as c_int;
        anim[i as usize].flipflop = qfalse as c_int;
        // if numFrames is negative the animation is reversed
        if anim[i as usize].numFrames < 0 {
            anim[i as usize].numFrames = anim[i as usize].numFrames.wrapping_neg();
            anim[i as usize].reversed = qtrue as c_int;
        }

        token = COM_Parse(&mut text_p);
        if token.to_bytes().is_empty() {
            break;
        }
        anim[i as usize].loopFrames = atoi(&token);

        token = COM_Parse(&mut text_p);
        if token.to_bytes().is_empty() {
            break;
        }
        fps = atof(&token) as f32;
        if fps == 0.0 {
            fps = 1.0;
        }
        anim[i as usize].frameLerp = c_ftoi(1000.0 / fps);
        anim[i as usize].initialLerp = c_ftoi(1000.0 / fps);
        i += 1;
    }

    if i != MAX_ANIMATIONS {
        cg_printf!(c"Error parsing animation file: %s", filename);
        return qfalse;
    }

    // crouch backward animation
    anim[LEGS_BACKCR as usize] = anim[LEGS_WALKCR as usize];
    anim[LEGS_BACKCR as usize].reversed = qtrue as c_int;
    // walk backward animation
    anim[LEGS_BACKWALK as usize] = anim[LEGS_WALK as usize];
    anim[LEGS_BACKWALK as usize].reversed = qtrue as c_int;
    // flag moving fast
    anim[FLAG_RUN as usize].firstFrame = 0;
    anim[FLAG_RUN as usize].numFrames = 16;
    anim[FLAG_RUN as usize].loopFrames = 16;
    anim[FLAG_RUN as usize].frameLerp = 1000 / 15;
    anim[FLAG_RUN as usize].initialLerp = 1000 / 15;
    anim[FLAG_RUN as usize].reversed = qfalse as c_int;
    // flag not moving or moving slowly
    anim[FLAG_STAND as usize].firstFrame = 16;
    anim[FLAG_STAND as usize].numFrames = 5;
    anim[FLAG_STAND as usize].loopFrames = 0;
    anim[FLAG_STAND as usize].frameLerp = 1000 / 20;
    anim[FLAG_STAND as usize].initialLerp = 1000 / 20;
    anim[FLAG_STAND as usize].reversed = qfalse as c_int;
    // flag speeding up
    anim[FLAG_STAND2RUN as usize].firstFrame = 16;
    anim[FLAG_STAND2RUN as usize].numFrames = 5;
    anim[FLAG_STAND2RUN as usize].loopFrames = 1;
    anim[FLAG_STAND2RUN as usize].frameLerp = 1000 / 15;
    anim[FLAG_STAND2RUN as usize].initialLerp = 1000 / 15;
    anim[FLAG_STAND2RUN as usize].reversed = qtrue as c_int;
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

fn CG_FileExists(filename: &CStr) -> qboolean {
    let len: c_int;

    len = trap_FS_FOpenFile(filename, None, FS_READ);
    if len > 0 {
        return qtrue;
    }
    qfalse
}

fn CG_FindClientModelFile(
    cx: Cx,
    filename: &mut [c_char],
    ci: &clientInfo_t,
    teamName: &CStr,
    modelName: &CStr,
    skinName: &CStr,
    base: &CStr,
    ext: &CStr,
) -> qboolean {
    let team: &CStr;
    let mut charactersFolder: &CStr;
    let mut i: c_int;

    if cx.cgs.gametype >= GT_TEAM {
        match ci.team {
            TEAM_BLUE => {
                team = c"blue";
            }
            _ => {
                team = c"red";
            }
        }
    } else {
        team = c"default";
    }
    let hasTeam = !teamName.to_bytes().is_empty();
    charactersFolder = c"";
    loop {
        i = 0;
        while i < 2 {
            if i == 0 && hasTeam {
                //								"models/players/characters/james/stroggs/lower_lily_red.skin"
                com_sprintf!(
                    filename,
                    c"models/players/%s%s/%s%s_%s_%s.%s",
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
                    c"models/players/%s%s/%s_%s_%s.%s",
                    charactersFolder,
                    modelName,
                    base,
                    skinName,
                    team,
                    ext,
                );
            }
            if CG_FileExists(&cstr(filename)) != 0 {
                return qtrue;
            }
            if cx.cgs.gametype >= GT_TEAM {
                if i == 0 && hasTeam {
                    //								"models/players/characters/james/stroggs/lower_red.skin"
                    com_sprintf!(
                        filename,
                        c"models/players/%s%s/%s%s_%s.%s",
                        charactersFolder,
                        modelName,
                        teamName,
                        base,
                        team,
                        ext,
                    );
                } else {
                    //								"models/players/characters/james/lower_red.skin"
                    com_sprintf!(filename, c"models/players/%s%s/%s_%s.%s", charactersFolder, modelName, base, team, ext,);
                }
            } else if i == 0 && hasTeam {
                //								"models/players/characters/james/stroggs/lower_lily.skin"
                com_sprintf!(
                    filename,
                    c"models/players/%s%s/%s%s_%s.%s",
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
                    c"models/players/%s%s/%s_%s.%s",
                    charactersFolder,
                    modelName,
                    base,
                    skinName,
                    ext,
                );
            }
            if CG_FileExists(&cstr(filename)) != 0 {
                return qtrue;
            }
            if !hasTeam {
                break;
            }
            i += 1;
        }
        // if tried the heads folder first
        if !charactersFolder.to_bytes().is_empty() {
            break;
        }
        charactersFolder = c"characters/";
    }

    qfalse
}

fn CG_FindClientHeadFile(
    cx: Cx,
    filename: &mut [c_char],
    ci: &clientInfo_t,
    teamName: &CStr,
    mut headModelName: &CStr,
    headSkinName: &CStr,
    base: &CStr,
    ext: &CStr,
) -> qboolean {
    let team: &CStr;
    let mut headsFolder: &CStr;
    let mut i: c_int;

    if cx.cgs.gametype >= GT_TEAM {
        match ci.team {
            TEAM_BLUE => {
                team = c"blue";
            }
            _ => {
                team = c"red";
            }
        }
    } else {
        team = c"default";
    }

    if headModelName.to_bytes().first() == Some(&b'*') {
        headsFolder = c"heads/";
        headModelName = after_first(headModelName);
    } else {
        headsFolder = c"";
    }
    let hasTeam = !teamName.to_bytes().is_empty();
    loop {
        i = 0;
        while i < 2 {
            if i == 0 && hasTeam {
                com_sprintf!(
                    filename,
                    c"models/players/%s%s/%s/%s%s_%s.%s",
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
                    c"models/players/%s%s/%s/%s_%s.%s",
                    headsFolder,
                    headModelName,
                    headSkinName,
                    base,
                    team,
                    ext,
                );
            }
            if CG_FileExists(&cstr(filename)) != 0 {
                return qtrue;
            }
            if cx.cgs.gametype >= GT_TEAM {
                if i == 0 && hasTeam {
                    com_sprintf!(
                        filename,
                        c"models/players/%s%s/%s%s_%s.%s",
                        headsFolder,
                        headModelName,
                        teamName,
                        base,
                        team,
                        ext,
                    );
                } else {
                    com_sprintf!(filename, c"models/players/%s%s/%s_%s.%s", headsFolder, headModelName, base, team, ext,);
                }
            } else if i == 0 && hasTeam {
                com_sprintf!(
                    filename,
                    c"models/players/%s%s/%s%s_%s.%s",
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
                    c"models/players/%s%s/%s_%s.%s",
                    headsFolder,
                    headModelName,
                    base,
                    headSkinName,
                    ext,
                );
            }
            if CG_FileExists(&cstr(filename)) != 0 {
                return qtrue;
            }
            if !hasTeam {
                break;
            }
            i += 1;
        }
        // if tried the heads folder first
        if !headsFolder.to_bytes().is_empty() {
            break;
        }
        headsFolder = c"heads/";
    }

    qfalse
}

fn CG_RegisterClientSkin(
    cx: Cx,
    ci: &mut clientInfo_t,
    teamName: &CStr,
    modelName: &CStr,
    skinName: &CStr,
    headModelName: &CStr,
    headSkinName: &CStr,
) -> qboolean {
    let mut filename = [0 as c_char; MAX_QPATH as usize];

    if CG_FindClientModelFile(cx, &mut filename, ci, teamName, modelName, skinName, c"lower", c"skin") != 0 {
        ci.legsSkin = trap_R_RegisterSkin(&cstr(&filename));
    }
    if ci.legsSkin == 0 {
        com_printf!(c"Leg skin load failure: %s\n", cstr(&filename));
    }

    if CG_FindClientModelFile(cx, &mut filename, ci, teamName, modelName, skinName, c"upper", c"skin") != 0 {
        ci.torsoSkin = trap_R_RegisterSkin(&cstr(&filename));
    }
    if ci.torsoSkin == 0 {
        com_printf!(c"Torso skin load failure: %s\n", cstr(&filename));
    }

    if CG_FindClientHeadFile(cx, &mut filename, ci, teamName, headModelName, headSkinName, c"head", c"skin") != 0 {
        ci.headSkin = trap_R_RegisterSkin(&cstr(&filename));
    }
    if ci.headSkin == 0 {
        com_printf!(c"Head skin load failure: %s\n", cstr(&filename));
    }

    // if any skins failed to load
    if ci.legsSkin == 0 || ci.torsoSkin == 0 || ci.headSkin == 0 {
        return qfalse;
    }
    qtrue
}

fn CG_RegisterClientModelname(
    cx: Cx,
    ci: &mut clientInfo_t,
    modelName: &CStr,
    skinName: &CStr,
    headModelName: &CStr,
    headSkinName: &CStr,
    teamName: &CStr,
) -> qboolean {
    let mut filename = [0 as c_char; MAX_QPATH as usize * 2];
    let headName: &CStr;
    let mut newTeamName = [0 as c_char; MAX_QPATH as usize * 2];

    if headModelName.to_bytes().is_empty() {
        headName = modelName;
    } else {
        headName = headModelName;
    }
    com_sprintf!(&mut filename, c"models/players/%s/lower.md3", modelName);
    ci.legsModel = trap_R_RegisterModel(&cstr(&filename));
    if ci.legsModel == 0 {
        com_sprintf!(&mut filename, c"models/players/characters/%s/lower.md3", modelName);
        ci.legsModel = trap_R_RegisterModel(&cstr(&filename));
        if ci.legsModel == 0 {
            com_printf!(c"Failed to load model file %s\n", cstr(&filename));
            return qfalse;
        }
    }

    com_sprintf!(&mut filename, c"models/players/%s/upper.md3", modelName);
    ci.torsoModel = trap_R_RegisterModel(&cstr(&filename));
    if ci.torsoModel == 0 {
        com_sprintf!(&mut filename, c"models/players/characters/%s/upper.md3", modelName);
        ci.torsoModel = trap_R_RegisterModel(&cstr(&filename));
        if ci.torsoModel == 0 {
            com_printf!(c"Failed to load model file %s\n", cstr(&filename));
            return qfalse;
        }
    }

    if headName.to_bytes().first() == Some(&b'*') {
        com_sprintf!(
            &mut filename,
            c"models/players/heads/%s/%s.md3",
            after_first(headModelName),
            after_first(headModelName)
        );
    } else {
        com_sprintf!(&mut filename, c"models/players/%s/head.md3", headName);
    }
    ci.headModel = trap_R_RegisterModel(&cstr(&filename));
    // if the head model could not be found and we didn't load from the heads folder try to load from there
    if ci.headModel == 0 && headName.to_bytes().first() != Some(&b'*') {
        com_sprintf!(&mut filename, c"models/players/heads/%s/%s.md3", headModelName, headModelName);
        ci.headModel = trap_R_RegisterModel(&cstr(&filename));
    }
    if ci.headModel == 0 {
        com_printf!(c"Failed to load model file %s\n", cstr(&filename));
        return qfalse;
    }

    // if any skins failed to load, return failure
    if CG_RegisterClientSkin(cx, ci, teamName, modelName, skinName, headName, headSkinName) == 0 {
        if !teamName.to_bytes().is_empty() {
            com_printf!(
                c"Failed to load skin file: %s : %s : %s, %s : %s\n",
                teamName,
                modelName,
                skinName,
                headName,
                headSkinName,
            );
            if ci.team == TEAM_BLUE {
                com_sprintf!(&mut newTeamName, c"%s/", DEFAULT_BLUETEAM_NAME);
            } else {
                com_sprintf!(&mut newTeamName, c"%s/", DEFAULT_REDTEAM_NAME);
            }
            if CG_RegisterClientSkin(cx, ci, &cstr(&newTeamName), modelName, skinName, headName, headSkinName) == 0 {
                com_printf!(
                    c"Failed to load skin file: %s : %s : %s, %s : %s\n",
                    cstr(&newTeamName),
                    modelName,
                    skinName,
                    headName,
                    headSkinName,
                );
                return qfalse;
            }
        } else {
            com_printf!(c"Failed to load skin file: %s : %s, %s : %s\n", modelName, skinName, headName, headSkinName);
            return qfalse;
        }
    }

    // load the animations
    com_sprintf!(&mut filename, c"models/players/%s/animation.cfg", modelName);
    if CG_ParseAnimationFile(&cstr(&filename), ci) == 0 {
        com_sprintf!(&mut filename, c"models/players/characters/%s/animation.cfg", modelName);
        if CG_ParseAnimationFile(&cstr(&filename), ci) == 0 {
            com_printf!(c"Failed to load animation file %s\n", cstr(&filename));
            return qfalse;
        }
    }

    if CG_FindClientHeadFile(cx, &mut filename, ci, teamName, headName, headSkinName, c"icon", c"skin") != 0 {
        ci.modelIcon = trap_R_RegisterShaderNoMip(&cstr(&filename));
    } else if CG_FindClientHeadFile(cx, &mut filename, ci, teamName, headName, headSkinName, c"icon", c"tga") != 0 {
        ci.modelIcon = trap_R_RegisterShaderNoMip(&cstr(&filename));
    }

    if ci.modelIcon == 0 {
        return qfalse;
    }

    qtrue
}

fn CG_ColorFromString(v: &CStr, color: &mut vec3_t) {
    let val: c_int;

    VectorClear(color);

    val = atoi(v);

    if val < 1 || val > 7 {
        VectorSet(color, 1.0, 1.0, 1.0);
        return;
    }

    if val & 1 != 0 {
        color[2] = 1.0;
    }
    if val & 2 != 0 {
        color[1] = 1.0;
    }
    if val & 4 != 0 {
        color[0] = 1.0;
    }
}

/// Load it now, taking the disk hits.
/// This will usually be deferred to a safe time.
///
/// `ci` is a copy of the client's info (CG_NewClientInfo's `newInfo`, or
/// one of cgs.clientinfo taken out for the call: CG_LoadDeferredPlayers
/// writes it back and resets the entities)
fn CG_LoadClientInfo(cx: Cx, ci: &mut clientInfo_t) {
    let mut i: usize;
    let mut modelloaded: c_int;
    let mut teamname = [0 as c_char; MAX_QPATH as usize];

    teamname[0] = 0;
    #[cfg(missionpack)]
    {
        if cx.cgs.gametype >= GT_TEAM {
            if ci.team == TEAM_BLUE {
                Q_strncpyz(&mut teamname, &cstr(&cx.cv.cg_blueTeamName.string));
            } else {
                Q_strncpyz(&mut teamname, &cstr(&cx.cv.cg_redTeamName.string));
            }
        }
        if teamname[0] != 0 {
            Q_strcat(&mut teamname, c"/");
        }
    }
    modelloaded = qtrue as c_int;
    let (modelName, skinName, headModelName, headSkinName) = (ci.modelName, ci.skinName, ci.headModelName, ci.headSkinName);
    if CG_RegisterClientModelname(
        cx,
        ci,
        &cstr(&modelName),
        &cstr(&skinName),
        &cstr(&headModelName),
        &cstr(&headSkinName),
        &cstr(&teamname),
    ) == 0
    {
        if cx.cv.cg_buildScript.integer != 0 {
            cg_error!(
                c"CG_RegisterClientModelname( %s, %s, %s, %s %s ) failed",
                cstr(&ci.modelName),
                cstr(&ci.skinName),
                cstr(&ci.headModelName),
                cstr(&ci.headSkinName),
                cstr(&teamname),
            );
        }

        // fall back to default team name
        if cx.cgs.gametype >= GT_TEAM {
            // keep skin name
            if ci.team == TEAM_BLUE {
                Q_strncpyz(&mut teamname, DEFAULT_BLUETEAM_NAME);
            } else {
                Q_strncpyz(&mut teamname, DEFAULT_REDTEAM_NAME);
            }
            let skinName = ci.skinName;
            if CG_RegisterClientModelname(
                cx,
                ci,
                DEFAULT_TEAM_MODEL,
                &cstr(&skinName),
                DEFAULT_TEAM_HEAD,
                &cstr(&skinName),
                &cstr(&teamname),
            ) == 0
            {
                cg_error!(
                    c"DEFAULT_TEAM_MODEL / skin (%s/%s) failed to register",
                    DEFAULT_TEAM_MODEL,
                    cstr(&ci.skinName),
                );
            }
        } else if CG_RegisterClientModelname(
            cx,
            ci,
            DEFAULT_MODEL,
            c"default",
            DEFAULT_MODEL,
            c"default",
            &cstr(&teamname),
        ) == 0
        {
            cg_error!(c"DEFAULT_MODEL (%s) failed to register", DEFAULT_MODEL);
        }
        modelloaded = qfalse as c_int;
    }

    ci.newAnims = qfalse;
    if ci.torsoModel != 0 {
        let mut tag = orientation_t::default();
        // if the torso model has the "tag_flag"
        if trap_R_LerpTag(&mut tag, ci.torsoModel, 0, 0, 1.0, c"tag_flag") != 0 {
            ci.newAnims = qtrue;
        }
    }

    // sounds
    let dirBuf = ci.modelName;
    let dir = cstr(&dirBuf);
    let fallback = if cx.cgs.gametype >= GT_TEAM { DEFAULT_TEAM_MODEL } else { DEFAULT_MODEL };

    i = 0;
    while i < cg_customSoundNames.len() {
        let s = cg_customSoundNames[i];
        ci.sounds[i] = 0;
        // if the model didn't load use the sounds of the default model
        if modelloaded != 0 {
            ci.sounds[i] = trap_S_RegisterSound(&va!(c"sound/player/%s/%s", dir, after_first(s)), false);
        }
        if ci.sounds[i] == 0 {
            ci.sounds[i] = trap_S_RegisterSound(&va!(c"sound/player/%s/%s", fallback, after_first(s)), false);
        }
        i += 1;
    }

    ci.deferred = qfalse;
}

/// Reset any existing players and bodies of client `clientNum`, because
/// they might be in bad frames for the new model
fn CG_ResetClientEntities(cx: Cx, clientNum: c_int) {
    let mut i: usize = 0;
    while i < MAX_GENTITIES as usize {
        if cx.cg_entities[i].currentState.clientNum == clientNum && cx.cg_entities[i].currentState.eType == ET_PLAYER {
            CG_ResetPlayerEntity(cx, EntRef::Ent(i));
        }
        i += 1;
    }
}

fn CG_CopyClientInfoModel(from: &clientInfo_t, to: &mut clientInfo_t) {
    VectorCopy(&from.headOffset, &mut to.headOffset);
    to.footsteps = from.footsteps;
    to.gender = from.gender;

    to.legsModel = from.legsModel;
    to.legsSkin = from.legsSkin;
    to.torsoModel = from.torsoModel;
    to.torsoSkin = from.torsoSkin;
    to.headModel = from.headModel;
    to.headSkin = from.headSkin;
    to.modelIcon = from.modelIcon;

    to.newAnims = from.newAnims;

    to.animations = from.animations;
    to.sounds = from.sounds;
}

fn CG_ScanForExistingClientInfo(cx: Cx, ci: &mut clientInfo_t) -> qboolean {
    let mut i: c_int;

    i = 0;
    while i < cx.cgs.maxclients {
        let match_ = &cx.cgs.clientinfo[i as usize];
        i += 1;
        if match_.infoValid == 0 {
            continue;
        }
        if match_.deferred != 0 {
            continue;
        }
        if Q_stricmp(&cstr(&ci.modelName), &cstr(&match_.modelName)) == 0
            && Q_stricmp(&cstr(&ci.skinName), &cstr(&match_.skinName)) == 0
            && Q_stricmp(&cstr(&ci.headModelName), &cstr(&match_.headModelName)) == 0
            && Q_stricmp(&cstr(&ci.headSkinName), &cstr(&match_.headSkinName)) == 0
            && Q_stricmp(&cstr(&ci.blueTeam), &cstr(&match_.blueTeam)) == 0
            && Q_stricmp(&cstr(&ci.redTeam), &cstr(&match_.redTeam)) == 0
            && (cx.cgs.gametype < GT_TEAM || ci.team == match_.team)
        {
            // this clientinfo is identical, so use it's handles

            ci.deferred = qfalse;

            CG_CopyClientInfoModel(match_, ci);

            return qtrue;
        }
    }

    // nothing matches, so defer the load
    qfalse
}

/// We aren't going to load it now, so grab some other
/// client's info to use until we have some spare time.
fn CG_SetDeferredClientInfo(cx: Cx, ci: &mut clientInfo_t) {
    let mut i: c_int;

    // if someone else is already the same models and skins we
    // can just load the client info
    i = 0;
    while i < cx.cgs.maxclients {
        let match_ = &cx.cgs.clientinfo[i as usize];
        i += 1;
        if match_.infoValid == 0 || match_.deferred != 0 {
            continue;
        }
        if Q_stricmp(&cstr(&ci.skinName), &cstr(&match_.skinName)) != 0
            || Q_stricmp(&cstr(&ci.modelName), &cstr(&match_.modelName)) != 0
            //			 Q_stricmp( ci->headModelName, match->headModelName ) ||
            //			 Q_stricmp( ci->headSkinName, match->headSkinName ) ||
            || (cx.cgs.gametype >= GT_TEAM && ci.team != match_.team)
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
            let match_ = &cx.cgs.clientinfo[i as usize];
            i += 1;
            if match_.infoValid == 0 || match_.deferred != 0 {
                continue;
            }
            if Q_stricmp(&cstr(&ci.skinName), &cstr(&match_.skinName)) != 0
                || (cx.cgs.gametype >= GT_TEAM && ci.team != match_.team)
            {
                continue;
            }
            ci.deferred = qtrue;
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
        let match_ = &cx.cgs.clientinfo[i as usize];
        i += 1;
        if match_.infoValid == 0 {
            continue;
        }

        ci.deferred = qtrue;
        CG_CopyClientInfoModel(match_, ci);
        return;
    }

    // we should never get here...
    cg_printf!(c"CG_SetDeferredClientInfo: no valid clients!\n");

    CG_LoadClientInfo(cx, ci);
}

pub fn CG_NewClientInfo(cx: Cx, clientNum: c_int) {
    let mut newInfo: clientInfo_t;
    let mut v: CString;

    let ci = clientNum as usize;

    let configstring: CString = CG_ConfigString(cx, clientNum.wrapping_add(CS_PLAYERS)).to_owned();
    if configstring.to_bytes().is_empty() {
        cx.cgs.clientinfo[ci] = q3zero::zeroed(); // player just left
        return;
    }

    // build into a temp buffer so the defer checks can use
    // the old value
    newInfo = q3zero::zeroed();

    // isolate the player's name
    v = Info_ValueForKey(&configstring, c"n");
    Q_strncpyz(&mut newInfo.name, &v);

    // colors
    v = Info_ValueForKey(&configstring, c"c1");
    CG_ColorFromString(&v, &mut newInfo.color1);

    v = Info_ValueForKey(&configstring, c"c2");
    CG_ColorFromString(&v, &mut newInfo.color2);

    // bot skill
    v = Info_ValueForKey(&configstring, c"skill");
    newInfo.botSkill = atoi(&v);

    // handicap
    v = Info_ValueForKey(&configstring, c"hc");
    newInfo.handicap = atoi(&v);

    // wins
    v = Info_ValueForKey(&configstring, c"w");
    newInfo.wins = atoi(&v);

    // losses
    v = Info_ValueForKey(&configstring, c"l");
    newInfo.losses = atoi(&v);

    // team
    v = Info_ValueForKey(&configstring, c"t");
    newInfo.team = atoi(&v);

    // team task
    v = Info_ValueForKey(&configstring, c"tt");
    newInfo.teamTask = atoi(&v);

    // team leader
    v = Info_ValueForKey(&configstring, c"tl");
    newInfo.teamLeader = atoi(&v) as qboolean;

    v = Info_ValueForKey(&configstring, c"g_redteam");
    Q_strncpyz(&mut newInfo.redTeam, &v);

    v = Info_ValueForKey(&configstring, c"g_blueteam");
    Q_strncpyz(&mut newInfo.blueTeam, &v);

    // model
    v = Info_ValueForKey(&configstring, c"model");
    if cx.cv.cg_forceModel.integer != 0 {
        // forcemodel makes everyone use a single model
        // to prevent load hitches
        let mut modelStr = [0 as c_char; MAX_QPATH as usize];

        if cx.cgs.gametype >= GT_TEAM {
            Q_strncpyz(&mut newInfo.modelName, DEFAULT_TEAM_MODEL);
            Q_strncpyz(&mut newInfo.skinName, c"default");
        } else {
            trap_Cvar_VariableStringBuffer(c"model", &mut modelStr);
            let skin = split_at_slash(&mut modelStr).unwrap_or_else(|| c"default".to_owned());

            Q_strncpyz(&mut newInfo.skinName, &skin);
            Q_strncpyz(&mut newInfo.modelName, &cstr(&modelStr));
        }

        if cx.cgs.gametype >= GT_TEAM {
            // keep skin name
            if let Some(i) = v.to_bytes().iter().position(|&b| b == b'/') {
                Q_strncpyz(&mut newInfo.skinName, &cstring(&v.to_bytes()[i + 1..]));
            }
        }
    } else {
        Q_strncpyz(&mut newInfo.modelName, &v);

        match split_at_slash(&mut newInfo.modelName) {
            None => {
                // modelName didn not include a skin name
                Q_strncpyz(&mut newInfo.skinName, c"default");
            }
            Some(skin) => {
                Q_strncpyz(&mut newInfo.skinName, &skin);
                // (modelName is truncated)
            }
        }
    }

    // head model
    v = Info_ValueForKey(&configstring, c"hmodel");
    if cx.cv.cg_forceModel.integer != 0 {
        // forcemodel makes everyone use a single model
        // to prevent load hitches
        let mut modelStr = [0 as c_char; MAX_QPATH as usize];

        if cx.cgs.gametype >= GT_TEAM {
            Q_strncpyz(&mut newInfo.headModelName, DEFAULT_TEAM_MODEL);
            Q_strncpyz(&mut newInfo.headSkinName, c"default");
        } else {
            trap_Cvar_VariableStringBuffer(c"headmodel", &mut modelStr);
            let skin = split_at_slash(&mut modelStr).unwrap_or_else(|| c"default".to_owned());

            Q_strncpyz(&mut newInfo.headSkinName, &skin);
            Q_strncpyz(&mut newInfo.headModelName, &cstr(&modelStr));
        }

        if cx.cgs.gametype >= GT_TEAM {
            // keep skin name
            if let Some(i) = v.to_bytes().iter().position(|&b| b == b'/') {
                Q_strncpyz(&mut newInfo.headSkinName, &cstring(&v.to_bytes()[i + 1..]));
            }
        }
    } else {
        Q_strncpyz(&mut newInfo.headModelName, &v);

        match split_at_slash(&mut newInfo.headModelName) {
            None => {
                // modelName didn not include a skin name
                Q_strncpyz(&mut newInfo.headSkinName, c"default");
            }
            Some(skin) => {
                Q_strncpyz(&mut newInfo.headSkinName, &skin);
                // (modelName is truncated)
            }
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
                cg_printf!(c"Memory is low.  Using deferred model.\n");
                newInfo.deferred = qfalse;
            }
        } else {
            CG_LoadClientInfo(cx, &mut newInfo);
        }
    }

    // replace whatever was there with the new one
    newInfo.infoValid = qtrue;
    cx.cgs.clientinfo[ci] = newInfo;
}

/// Called each frame when a player is dead
/// and the scoreboard is up
/// so deferred players can be loaded
pub fn CG_LoadDeferredPlayers(cx: Cx) {
    let mut i: c_int;

    // scan for a deferred player to load
    i = 0;
    while i < cx.cgs.maxclients {
        let n = i as usize;
        if cx.cgs.clientinfo[n].infoValid != 0 && cx.cgs.clientinfo[n].deferred != 0 {
            // if we are low on memory, leave it deferred
            if trap_MemoryRemaining() < 4000000 {
                cg_printf!(c"Memory is low.  Using deferred model.\n");
                cx.cgs.clientinfo[n].deferred = qfalse;
                i += 1;
                continue;
            }
            let mut ci = cx.cgs.clientinfo[n];
            CG_LoadClientInfo(cx, &mut ci);
            cx.cgs.clientinfo[n] = ci;
            // reset any existing players and bodies, because they might be in bad
            // frames for this new model
            CG_ResetClientEntities(cx, i);
            //			break;
        }
        i += 1;
    }
}

/*
=============================================================================

PLAYER ANIMATION

=============================================================================
*/

/// may include ANIM_TOGGLEBIT
fn CG_SetLerpFrameAnimation(cx: Cx, ci: usize, lf: &mut lerpFrame_t, mut newAnimation: c_int) {
    lf.animationNumber = newAnimation;
    newAnimation &= !ANIM_TOGGLEBIT;

    if newAnimation < 0 || newAnimation >= MAX_TOTALANIMATIONS {
        cg_error!(c"Bad animation number: %i", newAnimation);
    }

    let initialLerp = cx.cgs.clientinfo[ci].animations[newAnimation as usize].initialLerp;

    lf.animation = Idx::some(newAnimation as usize);
    lf.animationTime = lf.frameTime.wrapping_add(initialLerp);

    if cx.cv.cg_debugAnim.integer != 0 {
        cg_printf!(c"Anim: %i\n", newAnimation);
    }
}

/// Sets cg.snap, cg.oldFrame, and cg.backlerp
/// cg.time should be between oldFrameTime and frameTime after exit
fn CG_RunLerpFrame(cx: Cx, ci: usize, lf: &mut lerpFrame_t, newAnimation: c_int, speedScale: f32) {
    let mut f: c_int;
    let mut numFrames: c_int;

    // debugging tool to get no animations
    if cx.cv.cg_animSpeed.integer == 0 {
        lf.backlerp = 0.0;
        lf.frame = 0;
        lf.oldFrame = 0;
        return;
    }

    // see if the animation sequence is switching
    if newAnimation != lf.animationNumber || lf.animation.is_none() {
        CG_SetLerpFrameAnimation(cx, ci, lf, newAnimation);
    }

    // if we have passed the current frame, move it to
    // oldFrame and calculate a new frame
    if cx.cg.time >= lf.frameTime {
        lf.oldFrame = lf.frame;
        lf.oldFrameTime = lf.frameTime;

        // get the next frame based on the animation
        let anim = cx.cgs.clientinfo[ci].animations[lf.animation.get().unwrap()];
        if anim.frameLerp == 0 {
            return; // shouldn't happen
        }
        if cx.cg.time < lf.animationTime {
            lf.frameTime = lf.animationTime; // initial lerp
        } else {
            lf.frameTime = lf.oldFrameTime.wrapping_add(anim.frameLerp);
        }
        f = lf.frameTime.wrapping_sub(lf.animationTime).wrapping_div(anim.frameLerp);
        f = c_ftoi(f as f32 * speedScale); // adjust for haste, etc

        numFrames = anim.numFrames;
        if anim.flipflop != 0 {
            numFrames = numFrames.wrapping_mul(2);
        }
        if f >= numFrames {
            f = f.wrapping_sub(numFrames);
            if anim.loopFrames != 0 {
                f = f.wrapping_rem(anim.loopFrames);
                f = f.wrapping_add(anim.numFrames.wrapping_sub(anim.loopFrames));
            } else {
                f = numFrames.wrapping_sub(1);
                // the animation is stuck at the end, so it
                // can immediately transition to another sequence
                lf.frameTime = cx.cg.time;
            }
        }
        if anim.reversed != 0 {
            lf.frame = anim.firstFrame.wrapping_add(anim.numFrames).wrapping_sub(1).wrapping_sub(f);
        } else if anim.flipflop != 0 && f >= anim.numFrames {
            lf.frame =
                anim.firstFrame.wrapping_add(anim.numFrames).wrapping_sub(1).wrapping_sub(f.wrapping_rem(anim.numFrames));
        } else {
            lf.frame = anim.firstFrame.wrapping_add(f);
        }
        if cx.cg.time > lf.frameTime {
            lf.frameTime = cx.cg.time;
            if cx.cv.cg_debugAnim.integer != 0 {
                cg_printf!(c"Clamp lf->frameTime\n");
            }
        }
    }

    if lf.frameTime > cx.cg.time.wrapping_add(200) {
        lf.frameTime = cx.cg.time;
    }

    if lf.oldFrameTime > cx.cg.time {
        lf.oldFrameTime = cx.cg.time;
    }
    // calculate current lerp value
    if lf.frameTime == lf.oldFrameTime {
        lf.backlerp = 0.0;
    } else {
        lf.backlerp = 1.0 - cx.cg.time.wrapping_sub(lf.oldFrameTime) as f32 / lf.frameTime.wrapping_sub(lf.oldFrameTime) as f32;
    }
}

fn CG_ClearLerpFrame(cx: Cx, ci: usize, lf: &mut lerpFrame_t, animationNumber: c_int) {
    lf.oldFrameTime = cx.cg.time;
    lf.frameTime = lf.oldFrameTime;
    CG_SetLerpFrameAnimation(cx, ci, lf, animationNumber);
    lf.frame = cx.cgs.clientinfo[ci].animations[lf.animation.get().unwrap()].firstFrame;
    lf.oldFrame = lf.frame;
}

/// the frames of the legs and torso into `legs` and `torso`
fn CG_PlayerAnimation(cx: Cx, cent: EntRef, legs: &mut refEntity_t, torso: &mut refEntity_t) {
    let speedScale: f32;

    let clientNum = cx.cent(cent).currentState.clientNum;

    if cx.cv.cg_noPlayerAnims.integer != 0 {
        torso.frame = 0;
        torso.oldframe = 0;
        legs.frame = 0;
        legs.oldframe = 0;
        return;
    }

    if cx.cent(cent).currentState.powerups & (1 << PW_HASTE) != 0 {
        speedScale = 1.5;
    } else {
        speedScale = 1.0;
    }

    let ci = clientNum as usize;

    // the lerp frames are taken out of the entity for the calls and put back
    let legsAnim = cx.cent(cent).currentState.legsAnim;
    let torsoAnim = cx.cent(cent).currentState.torsoAnim;
    let mut pe = cx.cent(cent).pe;

    // do the shuffle turn frames locally
    if pe.legs.yawing != 0 && (legsAnim & !ANIM_TOGGLEBIT) == LEGS_IDLE {
        CG_RunLerpFrame(cx, ci, &mut pe.legs, LEGS_TURN, speedScale);
    } else {
        CG_RunLerpFrame(cx, ci, &mut pe.legs, legsAnim, speedScale);
    }

    legs.oldframe = pe.legs.oldFrame;
    legs.frame = pe.legs.frame;
    legs.backlerp = pe.legs.backlerp;

    CG_RunLerpFrame(cx, ci, &mut pe.torso, torsoAnim, speedScale);

    torso.oldframe = pe.torso.oldFrame;
    torso.frame = pe.torso.frame;
    torso.backlerp = pe.torso.backlerp;

    cx.cent_mut(cent).pe = pe;
}

/*
=============================================================================

PLAYER ANGLES

=============================================================================
*/

fn CG_SwingAngles(
    frametime: c_int,
    destination: f32,
    swingTolerance: f32,
    clampTolerance: f32,
    speed: f32,
    angle: &mut f32,
    swinging: &mut qboolean,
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
    scale = swing.abs();
    if scale < swingTolerance * 0.5 {
        scale = 0.5;
    } else if scale < swingTolerance {
        scale = 1.0;
    } else {
        scale = 2.0;
    }

    // swing towards the destination angle
    if swing >= 0.0 {
        move_ = frametime as f32 * scale * speed;
        if move_ >= swing {
            move_ = swing;
            *swinging = qfalse;
        }
        *angle = AngleMod(*angle + move_);
    } else if swing < 0.0 {
        move_ = frametime as f32 * scale * -speed;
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

fn CG_AddPainTwitch(time: c_int, cent: &centity_t, torsoAngles: &mut vec3_t) {
    let t: c_int;
    let f: f32;

    t = time.wrapping_sub(cent.pe.painTime);
    if t >= PAIN_TWITCH_TIME {
        return;
    }

    f = 1.0 - t as f32 / PAIN_TWITCH_TIME as f32;

    if cent.pe.painDirection != 0 {
        torsoAngles[ROLL] += 20.0 * f;
    } else {
        torsoAngles[ROLL] -= 20.0 * f;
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
fn CG_PlayerAngles(cx: Cx, cent: EntRef, legs: &mut [vec3_t; 3], torso: &mut [vec3_t; 3], head: &mut [vec3_t; 3]) {
    let mut legsAngles: vec3_t = [0.0; 3];
    let mut torsoAngles: vec3_t = [0.0; 3];
    let mut headAngles: vec3_t = [0.0; 3];
    let dest: f32;
    let mut velocity: vec3_t = [0.0; 3];
    let mut speed: f32;
    let dir: c_int;
    let mut clientNum: c_int;

    // the entity is taken out for the angles, and its player entity put back
    let mut c = *cx.cent(cent);

    VectorCopy(&c.lerpAngles, &mut headAngles);
    headAngles[YAW] = AngleMod(headAngles[YAW]);
    VectorClear(&mut legsAngles);
    VectorClear(&mut torsoAngles);

    // --------- yaw -------------

    // allow yaw to drift a bit
    if (c.currentState.legsAnim & !ANIM_TOGGLEBIT) != LEGS_IDLE
        || (c.currentState.torsoAnim & !ANIM_TOGGLEBIT) != TORSO_STAND
    {
        // if not standing still, always point all in the same direction
        c.pe.torso.yawing = qtrue; // always center
        c.pe.torso.pitching = qtrue; // always center
        c.pe.legs.yawing = qtrue; // always center
    }

    // adjust legs for movement dir
    if c.currentState.eFlags & EF_DEAD != 0 {
        // don't let dead bodies twitch
        dir = 0;
    } else {
        dir = c_ftoi(c.currentState.angles2[YAW]);
        if dir < 0 || dir > 7 {
            cg_error!(c"Bad player movement angle");
        }
    }
    let offset = movementOffsets[dir as usize];
    legsAngles[YAW] = headAngles[YAW] + offset as f32;
    torsoAngles[YAW] = headAngles[YAW] + 0.25 * offset as f32;

    // torso
    let frametime = cx.cg.frametime;
    let swingSpeed = cx.cv.cg_swingSpeed.value;
    CG_SwingAngles(
        frametime,
        torsoAngles[YAW],
        25.0,
        90.0,
        swingSpeed,
        &mut c.pe.torso.yawAngle,
        &mut c.pe.torso.yawing,
    );
    CG_SwingAngles(frametime, legsAngles[YAW], 40.0, 90.0, swingSpeed, &mut c.pe.legs.yawAngle, &mut c.pe.legs.yawing);

    torsoAngles[YAW] = c.pe.torso.yawAngle;
    legsAngles[YAW] = c.pe.legs.yawAngle;

    // --------- pitch -------------

    // only show a fraction of the pitch angle in the torso
    if headAngles[PITCH] > 180.0 {
        dest = (-360.0 + headAngles[PITCH]) * 0.75f32;
    } else {
        dest = headAngles[PITCH] * 0.75f32;
    }
    CG_SwingAngles(frametime, dest, 15.0, 30.0, 0.1f32, &mut c.pe.torso.pitchAngle, &mut c.pe.torso.pitching);
    torsoAngles[PITCH] = c.pe.torso.pitchAngle;

    //
    clientNum = c.currentState.clientNum;
    if clientNum >= 0 && clientNum < MAX_CLIENTS {
        if cx.cgs.clientinfo[clientNum as usize].fixedtorso != 0 {
            torsoAngles[PITCH] = 0.0;
        }
    }

    // --------- roll -------------

    // lean towards the direction of travel
    VectorCopy(&c.currentState.pos.trDelta, &mut velocity);
    speed = VectorNormalize(&mut velocity);
    if speed != 0.0 {
        let mut axis: [vec3_t; 3] = [[0.0; 3]; 3];
        let mut side: f32;

        speed *= 0.05f32;

        AnglesToAxis(&legsAngles, &mut axis);
        side = speed * DotProduct(&velocity, &axis[1]);
        legsAngles[ROLL] -= side;

        side = speed * DotProduct(&velocity, &axis[0]);
        legsAngles[PITCH] += side;
    }

    //
    clientNum = c.currentState.clientNum;
    if clientNum >= 0 && clientNum < MAX_CLIENTS {
        if cx.cgs.clientinfo[clientNum as usize].fixedlegs != 0 {
            legsAngles[YAW] = torsoAngles[YAW];
            legsAngles[PITCH] = 0.0;
            legsAngles[ROLL] = 0.0;
        }
    }

    // pain twitch
    CG_AddPainTwitch(cx.cg.time, &c, &mut torsoAngles);

    // pull the angles back out of the hierarchial chain
    let h = headAngles;
    AnglesSubtract(&h, &torsoAngles, &mut headAngles);
    let t = torsoAngles;
    AnglesSubtract(&t, &legsAngles, &mut torsoAngles);
    AnglesToAxis(&legsAngles, legs);
    AnglesToAxis(&torsoAngles, torso);
    AnglesToAxis(&headAngles, head);

    cx.cent_mut(cent).pe = c.pe;
}

//==========================================================================

fn CG_HasteTrail(cx: Cx, cent: EntRef) {
    let mut origin: vec3_t = [0.0; 3];
    let anim: c_int;

    let time = cx.cg.time;
    if cx.cent(cent).trailTime > time {
        return;
    }
    anim = cx.cent(cent).pe.legs.animationNumber & !ANIM_TOGGLEBIT;
    if anim != LEGS_RUN && anim != LEGS_BACK {
        return;
    }

    {
        let c = cx.cent_mut(cent);
        c.trailTime = c.trailTime.wrapping_add(100);
        if c.trailTime < time {
            c.trailTime = time;
        }
    }

    VectorCopy(&cx.cent(cent).lerpOrigin, &mut origin);
    origin[2] -= 16.0;

    let shader = cx.cgs.media.hastePuffShader;
    let smoke = CG_SmokePuff(cx, &origin, &vec3_origin, 8.0, 1.0, 1.0, 1.0, 1.0, 500.0, time, 0, 0, shader);

    // use the optimized local entity add
    cx.cg_localEntities[smoke].leType = LE_SCALE_FADE;
}

#[cfg(missionpack)]
fn CG_BreathPuffs(cx: Cx, cent: EntRef, head: &refEntity_t) {
    let mut up: vec3_t = [0.0; 3];
    let mut origin: vec3_t = [0.0; 3];
    let contents: c_int;

    let number = cx.cent(cent).currentState.number;

    if cx.cv.cg_enableBreath.integer == 0 {
        return;
    }
    if number == cx.cg.snap().ps.clientNum && cx.cg.renderingThirdPerson == 0 {
        return;
    }
    if cx.cent(cent).currentState.eFlags & EF_DEAD != 0 {
        return;
    }
    contents = trap_CM_PointContents(&head.origin, 0);
    if contents & (CONTENTS_WATER | CONTENTS_SLIME | CONTENTS_LAVA) != 0 {
        return;
    }
    // (the C's pointer for a corpse is past cgs.clientinfo, and never read)
    let ci = number as usize;
    if cx.cgs.clientinfo[ci].breathPuffTime > cx.cg.time {
        return;
    }

    VectorSet(&mut up, 0.0, 0.0, 8.0);
    VectorMA(&head.origin, 8.0, &head.axis[0], &mut origin);
    let o = origin;
    VectorMA(&o, -4.0, &head.axis[2], &mut origin);
    let time = cx.cg.time;
    let shader = cx.cgs.media.shotgunSmokePuffShader;
    CG_SmokePuff(
        cx,
        &origin,
        &up,
        16.0,
        1.0,
        1.0,
        1.0,
        0.66f32,
        1500.0,
        time,
        time.wrapping_add(400),
        LEF_PUFF_DONT_SCALE,
        shader,
    );
    cx.cgs.clientinfo[ci].breathPuffTime = time.wrapping_add(2000);
}

#[cfg(missionpack)]
fn CG_DustTrail(cx: Cx, cent: EntRef) {
    let anim: c_int;
    let mut end: vec3_t = [0.0; 3];
    let mut vel: vec3_t = [0.0; 3];
    let tr: trace_t;

    if cx.cv.cg_enableDust.integer == 0 {
        return;
    }

    let time = cx.cg.time;
    if cx.cent(cent).dustTrailTime > time {
        return;
    }

    anim = cx.cent(cent).pe.legs.animationNumber & !ANIM_TOGGLEBIT;
    if anim != LEGS_LANDB && anim != LEGS_LAND {
        return;
    }

    {
        let c = cx.cent_mut(cent);
        c.dustTrailTime = c.dustTrailTime.wrapping_add(40);
        if c.dustTrailTime < time {
            c.dustTrailTime = time;
        }
    }

    let trBase = cx.cent(cent).currentState.pos.trBase;
    let number = cx.cent(cent).currentState.number;
    VectorCopy(&trBase, &mut end);
    end[2] -= 64.0;
    tr = CG_Trace(cx, &trBase, None, None, &end, number, MASK_PLAYERSOLID);

    if tr.surfaceFlags & SURF_DUST == 0 {
        return;
    }

    VectorCopy(&trBase, &mut end);
    end[2] -= 16.0;

    VectorSet(&mut vel, 0.0, 0.0, -30.0);
    let shader = cx.cgs.media.dustPuffShader;
    let _dust = CG_SmokePuff(cx, &end, &vel, 24.0, 0.8f32, 0.8f32, 0.7f32, 0.33f32, 500.0, time, 0, 0, shader);
}

fn CG_TrailItem(cent: &centity_t, hModel: qhandle_t) {
    let mut ent: refEntity_t;
    let mut angles: vec3_t = [0.0; 3];
    let mut axis: [vec3_t; 3] = [[0.0; 3]; 3];

    VectorCopy(&cent.lerpAngles, &mut angles);
    angles[PITCH] = 0.0;
    angles[ROLL] = 0.0;
    AnglesToAxis(&angles, &mut axis);

    ent = refEntity_t::default();
    VectorMA(&cent.lerpOrigin, -16.0, &axis[0], &mut ent.origin);
    ent.origin[2] += 16.0;
    angles[YAW] += 90.0;
    AnglesToAxis(&angles, &mut ent.axis);

    ent.hModel = hModel;
    trap_R_AddRefEntityToScene(&ent);
}

fn CG_PlayerFlag(cx: Cx, cent: EntRef, hSkin: qhandle_t, torso: &refEntity_t) {
    let mut pole: refEntity_t;
    let mut flag: refEntity_t;
    let mut angles: vec3_t = [0.0; 3];
    let mut dir: vec3_t = [0.0; 3];
    let legsAnim: c_int;
    let flagAnim: c_int;
    let updateangles: c_int;
    let angle: f32;
    let mut d: f32;

    // the flag's lerp frame is taken out of the entity, and put back
    let mut peFlag = cx.cent(cent).pe.flag;

    // show the flag pole model
    pole = refEntity_t::default();
    pole.hModel = cx.cgs.media.flagPoleModel;
    VectorCopy(&torso.lightingOrigin, &mut pole.lightingOrigin);
    pole.shadowPlane = torso.shadowPlane;
    pole.renderfx = torso.renderfx;
    CG_PositionEntityOnTag(&mut pole, torso, torso.hModel, c"tag_flag");
    trap_R_AddRefEntityToScene(&pole);

    // show the flag model
    flag = refEntity_t::default();
    flag.hModel = cx.cgs.media.flagFlapModel;
    flag.customSkin = hSkin;
    VectorCopy(&torso.lightingOrigin, &mut flag.lightingOrigin);
    flag.shadowPlane = torso.shadowPlane;
    flag.renderfx = torso.renderfx;

    VectorClear(&mut angles);

    legsAnim = cx.cent(cent).currentState.legsAnim & !ANIM_TOGGLEBIT;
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
        VectorCopy(&cx.cent(cent).currentState.pos.trDelta, &mut dir);
        // add gravity
        dir[2] += 100.0;
        VectorNormalize(&mut dir);
        d = DotProduct(&pole.axis[2], &dir);
        // if there is anough movement orthogonal to the flag pole
        if d.abs() < 0.9 {
            //
            d = DotProduct(&pole.axis[0], &dir);
            if d > 1.0 {
                d = 1.0;
            } else if d < -1.0 {
                d = -1.0;
            }
            angle = acos(d);

            d = DotProduct(&pole.axis[1], &dir);
            if d < 0.0 {
                angles[YAW] = 360.0 - angle * 180.0 / M_PI as f32;
            } else {
                angles[YAW] = angle * 180.0 / M_PI as f32;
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
            CG_SwingAngles(cx.cg.frametime, angles[YAW], 25.0, 90.0, 0.15f32, &mut peFlag.yawAngle, &mut peFlag.yawing);
        }
    }

    // set the yaw angle
    angles[YAW] = peFlag.yawAngle;
    // lerp the flag animation frames
    let ci = cx.cent(cent).currentState.clientNum as usize;
    CG_RunLerpFrame(cx, ci, &mut peFlag, flagAnim, 1.0);
    cx.cent_mut(cent).pe.flag = peFlag;
    flag.oldframe = peFlag.oldFrame;
    flag.frame = peFlag.frame;
    flag.backlerp = peFlag.backlerp;

    AnglesToAxis(&angles, &mut flag.axis);
    CG_PositionRotatedEntityOnTag(&mut flag, &pole, pole.hModel, c"tag_flag");

    trap_R_AddRefEntityToScene(&flag);
}

#[cfg(missionpack)]
fn CG_PlayerTokens(cx: Cx, cent: EntRef, renderfx: c_int) {
    let mut tokens: c_int;
    let mut i: c_int;
    let mut j: c_int;
    let mut angle: f32;
    let mut ent: refEntity_t;
    let mut dir: vec3_t = [0.0; 3];
    let mut origin: vec3_t = [0.0; 3];
    let c = *cx.cent(cent);
    // the trail is taken out of cg.skulltrails, and put back
    let mut trail = cx.cg.skulltrails[c.currentState.number as usize];
    tokens = c.currentState.generic1;
    if tokens == 0 {
        trail.numpositions = 0;
        cx.cg.skulltrails[c.currentState.number as usize] = trail;
        return;
    }

    if tokens > MAX_SKULLTRAIL {
        tokens = MAX_SKULLTRAIL;
    }

    // add skulls if there are more than last time
    i = 0;
    while i < tokens.wrapping_sub(trail.numpositions) {
        j = trail.numpositions;
        while j > 0 {
            trail.positions[j as usize] = trail.positions[(j - 1) as usize];
            j -= 1;
        }
        trail.positions[0] = c.lerpOrigin;
        i += 1;
    }
    trail.numpositions = tokens;

    // move all the skulls along the trail
    VectorCopy(&c.lerpOrigin, &mut origin);
    i = 0;
    while i < trail.numpositions {
        VectorSubtract(&trail.positions[i as usize], &origin, &mut dir);
        if VectorNormalize(&mut dir) > 30.0 {
            VectorMA(&origin, 30.0, &dir, &mut trail.positions[i as usize]);
        }
        VectorCopy(&trail.positions[i as usize], &mut origin);
        i += 1;
    }
    cx.cg.skulltrails[c.currentState.number as usize] = trail;

    ent = refEntity_t::default();
    if cx.cgs.clientinfo[c.currentState.clientNum as usize].team == TEAM_BLUE {
        ent.hModel = cx.cgs.media.redCubeModel;
    } else {
        ent.hModel = cx.cgs.media.blueCubeModel;
    }
    ent.renderfx = renderfx;

    VectorCopy(&c.lerpOrigin, &mut origin);
    i = 0;
    while i < trail.numpositions {
        let pos = trail.positions[i as usize];
        VectorSubtract(&origin, &pos, &mut ent.axis[0]);
        ent.axis[0][2] = 0.0;
        VectorNormalize(&mut ent.axis[0]);
        VectorSet(&mut ent.axis[2], 0.0, 0.0, 1.0);
        let (a0, a2) = (ent.axis[0], ent.axis[2]);
        CrossProduct(&a0, &a2, &mut ent.axis[1]);

        VectorCopy(&pos, &mut ent.origin);
        angle = (cx.cg.time.wrapping_add(500 * MAX_SKULLTRAIL).wrapping_sub(500i32.wrapping_mul(i)) / 16 & 255) as f32
            * (M_PI * 2.0) as f32
            / 255.0;
        ent.origin[2] += sin(angle) * 10.0;
        trap_R_AddRefEntityToScene(&ent);
        VectorCopy(&pos, &mut origin);
        i += 1;
    }
}

fn CG_PlayerPowerups(cx: Cx, cent: EntRef, torso: &refEntity_t) {
    let powerups: c_int;

    let c = *cx.cent(cent);
    powerups = c.currentState.powerups;
    if powerups == 0 {
        return;
    }

    // quad gives a dlight
    if powerups & (1 << PW_QUAD) != 0 {
        trap_R_AddLightToScene(&c.lerpOrigin, (200 + (rand() & 31)) as f32, 0.2f32, 0.2f32, 1.0);
    }

    // flight plays a looped sound
    if powerups & (1 << PW_FLIGHT) != 0 {
        trap_S_AddLoopingSound(c.currentState.number, &c.lerpOrigin, &vec3_origin, cx.cgs.media.flightSound);
    }

    let ci = c.currentState.clientNum as usize;
    // redflag
    if powerups & (1 << PW_REDFLAG) != 0 {
        if cx.cgs.clientinfo[ci].newAnims != 0 {
            let skin = cx.cgs.media.redFlagFlapSkin;
            CG_PlayerFlag(cx, cent, skin, torso);
        } else {
            CG_TrailItem(cx.cent(cent), cx.cgs.media.redFlagModel);
        }
        trap_R_AddLightToScene(&c.lerpOrigin, (200 + (rand() & 31)) as f32, 1.0, 0.2f32, 0.2f32);
    }

    // blueflag
    if powerups & (1 << PW_BLUEFLAG) != 0 {
        if cx.cgs.clientinfo[ci].newAnims != 0 {
            let skin = cx.cgs.media.blueFlagFlapSkin;
            CG_PlayerFlag(cx, cent, skin, torso);
        } else {
            CG_TrailItem(cx.cent(cent), cx.cgs.media.blueFlagModel);
        }
        trap_R_AddLightToScene(&c.lerpOrigin, (200 + (rand() & 31)) as f32, 0.2f32, 0.2f32, 1.0);
    }

    // neutralflag
    if powerups & (1 << PW_NEUTRALFLAG) != 0 {
        if cx.cgs.clientinfo[ci].newAnims != 0 {
            let skin = cx.cgs.media.neutralFlagFlapSkin;
            CG_PlayerFlag(cx, cent, skin, torso);
        } else {
            CG_TrailItem(cx.cent(cent), cx.cgs.media.neutralFlagModel);
        }
        trap_R_AddLightToScene(&c.lerpOrigin, (200 + (rand() & 31)) as f32, 1.0, 1.0, 1.0);
    }

    // haste leaves smoke trails
    if powerups & (1 << PW_HASTE) != 0 {
        CG_HasteTrail(cx, cent);
    }
}

/// Float a sprite over the player's head
fn CG_PlayerFloatSprite(cx: Cx, cent: EntRef, shader: qhandle_t) {
    let rf: c_int;
    let mut ent: refEntity_t;

    if cx.cent(cent).currentState.number == cx.cg.snap().ps.clientNum && cx.cg.renderingThirdPerson == 0 {
        rf = RF_THIRD_PERSON; // only show in mirrors
    } else {
        rf = 0;
    }

    ent = refEntity_t::default();
    VectorCopy(&cx.cent(cent).lerpOrigin, &mut ent.origin);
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
fn CG_PlayerSprites(cx: Cx, cent: EntRef) {
    let team: c_int;

    let eFlags = cx.cent(cent).currentState.eFlags;

    if eFlags & EF_CONNECTION != 0 {
        let shader = cx.cgs.media.connectionShader;
        CG_PlayerFloatSprite(cx, cent, shader);
        return;
    }

    if eFlags & EF_TALK != 0 {
        let shader = cx.cgs.media.balloonShader;
        CG_PlayerFloatSprite(cx, cent, shader);
        return;
    }

    if eFlags & EF_AWARD_IMPRESSIVE != 0 {
        let shader = cx.cgs.media.medalImpressive;
        CG_PlayerFloatSprite(cx, cent, shader);
        return;
    }

    if eFlags & EF_AWARD_EXCELLENT != 0 {
        let shader = cx.cgs.media.medalExcellent;
        CG_PlayerFloatSprite(cx, cent, shader);
        return;
    }

    if eFlags & EF_AWARD_GAUNTLET != 0 {
        let shader = cx.cgs.media.medalGauntlet;
        CG_PlayerFloatSprite(cx, cent, shader);
        return;
    }

    if eFlags & EF_AWARD_DEFEND != 0 {
        let shader = cx.cgs.media.medalDefend;
        CG_PlayerFloatSprite(cx, cent, shader);
        return;
    }

    if eFlags & EF_AWARD_ASSIST != 0 {
        let shader = cx.cgs.media.medalAssist;
        CG_PlayerFloatSprite(cx, cent, shader);
        return;
    }

    if eFlags & EF_AWARD_CAP != 0 {
        let shader = cx.cgs.media.medalCapture;
        CG_PlayerFloatSprite(cx, cent, shader);
        return;
    }

    team = cx.cgs.clientinfo[cx.cent(cent).currentState.clientNum as usize].team;
    if eFlags & EF_DEAD == 0 && cx.cg.snap().ps.persistant[PERS_TEAM as usize] == team && cx.cgs.gametype >= GT_TEAM {
        if cx.cv.cg_drawFriend.integer != 0 {
            let shader = cx.cgs.media.friendShader;
            CG_PlayerFloatSprite(cx, cent, shader);
        }
        return;
    }
}

const SHADOW_DISTANCE: f32 = 128.0;

/// Returns the Z component of the surface being shadowed
///
///   should it return a full plane instead of a Z?
fn CG_PlayerShadow(cx: Cx, cent: EntRef, shadowPlane: &mut f32) -> qboolean {
    let mut end: vec3_t = [0.0; 3];
    let mins: vec3_t = [-15.0, -15.0, 0.0];
    let maxs: vec3_t = [15.0, 15.0, 2.0];
    let mut trace = trace_t::default();
    let alpha: f32;

    *shadowPlane = 0.0;

    if cx.cv.cg_shadows.integer == 0 {
        return qfalse;
    }

    // no shadows when invisible
    if cx.cent(cent).currentState.powerups & (1 << PW_INVIS) != 0 {
        return qfalse;
    }

    // send a trace down from the player to the ground
    let lerpOrigin = cx.cent(cent).lerpOrigin;
    VectorCopy(&lerpOrigin, &mut end);
    end[2] -= SHADOW_DISTANCE;

    trap_CM_BoxTrace(&mut trace, &lerpOrigin, &end, Some(&mins), Some(&maxs), 0, MASK_PLAYERSOLID);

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
    alpha = 1.0 - trace.fraction;

    // bk0101022 - hack / FPE - bogus planes?
    //assert( DotProduct( trace.plane.normal, trace.plane.normal ) != 0.0f )

    // add the mark as a temporary, so it goes directly to the renderer
    // without taking a spot in the cg_marks array
    let shader = cx.cgs.media.shadowMarkShader;
    let yawAngle = cx.cent(cent).pe.legs.yawAngle;
    CG_ImpactMark(
        cx,
        shader,
        &trace.endpos,
        &trace.plane.normal,
        yawAngle,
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
fn CG_PlayerSplash(cx: Cx, cent: EntRef) {
    let mut start: vec3_t = [0.0; 3];
    let mut end: vec3_t = [0.0; 3];
    let mut trace = trace_t::default();
    let mut contents: c_int;
    let mut verts: [polyVert_t; 4] = Default::default();

    if cx.cv.cg_shadows.integer == 0 {
        return;
    }

    let lerpOrigin = cx.cent(cent).lerpOrigin;
    VectorCopy(&lerpOrigin, &mut end);
    end[2] -= 24.0;

    // if the feet aren't in liquid, don't make a mark
    // this won't handle moving water brushes, but they wouldn't draw right anyway...
    contents = trap_CM_PointContents(&end, 0);
    if contents & (CONTENTS_WATER | CONTENTS_SLIME | CONTENTS_LAVA) == 0 {
        return;
    }

    VectorCopy(&lerpOrigin, &mut start);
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
    VectorCopy(&trace.endpos, &mut verts[0].xyz);
    verts[0].xyz[0] -= 32.0;
    verts[0].xyz[1] -= 32.0;
    verts[0].st[0] = 0.0;
    verts[0].st[1] = 0.0;
    verts[0].modulate[0] = 255;
    verts[0].modulate[1] = 255;
    verts[0].modulate[2] = 255;
    verts[0].modulate[3] = 255;

    VectorCopy(&trace.endpos, &mut verts[1].xyz);
    verts[1].xyz[0] -= 32.0;
    verts[1].xyz[1] += 32.0;
    verts[1].st[0] = 0.0;
    verts[1].st[1] = 1.0;
    verts[1].modulate[0] = 255;
    verts[1].modulate[1] = 255;
    verts[1].modulate[2] = 255;
    verts[1].modulate[3] = 255;

    VectorCopy(&trace.endpos, &mut verts[2].xyz);
    verts[2].xyz[0] += 32.0;
    verts[2].xyz[1] += 32.0;
    verts[2].st[0] = 1.0;
    verts[2].st[1] = 1.0;
    verts[2].modulate[0] = 255;
    verts[2].modulate[1] = 255;
    verts[2].modulate[2] = 255;
    verts[2].modulate[3] = 255;

    VectorCopy(&trace.endpos, &mut verts[3].xyz);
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
pub fn CG_AddRefEntityWithPowerups(cx: Cx, ent: &mut refEntity_t, state: &entityState_t, team: c_int) {
    if state.powerups & (1 << PW_INVIS) != 0 {
        ent.customShader = cx.cgs.media.invisShader;
        trap_R_AddRefEntityToScene(ent);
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
        trap_R_AddRefEntityToScene(ent);
        //}

        if state.powerups & (1 << PW_QUAD) != 0 {
            if team == TEAM_RED {
                ent.customShader = cx.cgs.media.redQuadShader;
            } else {
                ent.customShader = cx.cgs.media.quadShader;
            }
            trap_R_AddRefEntityToScene(ent);
        }
        if state.powerups & (1 << PW_REGEN) != 0 {
            if (cx.cg.time / 100) % 10 == 1 {
                ent.customShader = cx.cgs.media.regenShader;
                trap_R_AddRefEntityToScene(ent);
            }
        }
        if state.powerups & (1 << PW_BATTLESUIT) != 0 {
            ent.customShader = cx.cgs.media.battleSuitShader;
            trap_R_AddRefEntityToScene(ent);
        }
    }
}

pub fn CG_Player(cx: Cx, cent: EntRef) {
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

    // what this reads of the entity, nothing below changes but its player
    // entity and trail times
    let ent = *cx.cent(cent);

    // the client number is stored in clientNum.  It can't be derived
    // from the entity number, because a single client may have
    // multiple corpses on the level using the same clientinfo
    clientNum = ent.currentState.clientNum;
    if clientNum < 0 || clientNum >= MAX_CLIENTS {
        cg_error!(c"Bad clientNum on player entity");
    }
    let ci = clientNum as usize;

    // it is possible to see corpses from disconnected players that may
    // not have valid clientinfo
    if cx.cgs.clientinfo[ci].infoValid == 0 {
        return;
    }
    let (legsModel, legsSkin, torsoModel, torsoSkin, headModel, headSkin, team) = {
        let i = &cx.cgs.clientinfo[ci];
        (i.legsModel, i.legsSkin, i.torsoModel, i.torsoSkin, i.headModel, i.headSkin, i.team)
    };

    // get the player model information
    renderfx = 0;
    if ent.currentState.number == cx.cg.snap().ps.clientNum {
        if cx.cg.renderingThirdPerson == 0 {
            renderfx = RF_THIRD_PERSON; // only draw in mirrors
        } else if cx.cv.cg_cameraMode.integer != 0 {
            return;
        }
    }

    legs = refEntity_t::default();
    torso = refEntity_t::default();
    head = refEntity_t::default();

    // get the rotation information
    CG_PlayerAngles(cx, cent, &mut legs.axis, &mut torso.axis, &mut head.axis);

    // get the animation state (after rotation, to allow feet shuffle)
    CG_PlayerAnimation(cx, cent, &mut legs, &mut torso);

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
    legs.hModel = legsModel;
    legs.customSkin = legsSkin;

    VectorCopy(&ent.lerpOrigin, &mut legs.origin);

    VectorCopy(&ent.lerpOrigin, &mut legs.lightingOrigin);
    legs.shadowPlane = shadowPlane;
    legs.renderfx = renderfx;
    VectorCopy(&legs.origin, &mut legs.oldorigin); // don't positionally lerp at all

    CG_AddRefEntityWithPowerups(cx, &mut legs, &ent.currentState, team);

    // if the model failed, allow the default nullmodel to be displayed
    if legs.hModel == 0 {
        return;
    }

    //
    // add the torso
    //
    torso.hModel = torsoModel;
    if torso.hModel == 0 {
        return;
    }

    torso.customSkin = torsoSkin;

    VectorCopy(&ent.lerpOrigin, &mut torso.lightingOrigin);

    CG_PositionRotatedEntityOnTag(&mut torso, &legs, legsModel, c"tag_torso");

    torso.shadowPlane = shadowPlane;
    torso.renderfx = renderfx;

    CG_AddRefEntityWithPowerups(cx, &mut torso, &ent.currentState, team);

    #[cfg(missionpack)]
    {
        if ent.currentState.eFlags & EF_KAMIKAZE != 0 {
            skull = refEntity_t::default();

            VectorCopy(&ent.lerpOrigin, &mut skull.lightingOrigin);
            skull.shadowPlane = shadowPlane;
            skull.renderfx = renderfx;

            if ent.currentState.eFlags & EF_DEAD != 0 {
                // one skull bobbing above the dead body
                angle = ((cx.cg.time / 7) & 255) as f32 * (M_PI * 2.0) as f32 / 255.0;
                if angle > (M_PI * 2.0) as f32 {
                    angle -= (M_PI * 2.0) as f32;
                }
                dir[0] = sin(angle) * 20.0;
                dir[1] = cos(angle) * 20.0;
                angle = ((cx.cg.time / 4) & 255) as f32 * (M_PI * 2.0) as f32 / 255.0;
                dir[2] = 15.0 + sin(angle) * 8.0;
                VectorAdd(&torso.origin, &dir, &mut skull.origin);

                dir[2] = 0.0;
                VectorCopy(&dir, &mut skull.axis[1]);
                VectorNormalize(&mut skull.axis[1]);
                VectorSet(&mut skull.axis[2], 0.0, 0.0, 1.0);
                let (a1, a2) = (skull.axis[1], skull.axis[2]);
                CrossProduct(&a1, &a2, &mut skull.axis[0]);

                skull.hModel = cx.cgs.media.kamikazeHeadModel;
                trap_R_AddRefEntityToScene(&skull);
                skull.hModel = cx.cgs.media.kamikazeHeadTrail;
                trap_R_AddRefEntityToScene(&skull);
            } else {
                // three skulls spinning around the player
                angle = ((cx.cg.time / 4) & 255) as f32 * (M_PI * 2.0) as f32 / 255.0;
                dir[0] = cos(angle) * 20.0;
                dir[1] = sin(angle) * 20.0;
                dir[2] = cos(angle) * 20.0;
                VectorAdd(&torso.origin, &dir, &mut skull.origin);

                angles[0] = sin(angle) * 30.0;
                angles[1] = angle * 180.0 / M_PI as f32 + 90.0;
                if angles[1] > 360.0 {
                    angles[1] -= 360.0;
                }
                angles[2] = 0.0;
                AnglesToAxis(&angles, &mut skull.axis);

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
                VectorInverse(&mut skull.axis[1]);
                skull.hModel = cx.cgs.media.kamikazeHeadTrail;
                trap_R_AddRefEntityToScene(&skull);

                angle = ((cx.cg.time / 4) & 255) as f32 * (M_PI * 2.0) as f32 / 255.0 + M_PI as f32;
                if angle > (M_PI * 2.0) as f32 {
                    angle -= (M_PI * 2.0) as f32;
                }
                dir[0] = sin(angle) * 20.0;
                dir[1] = cos(angle) * 20.0;
                dir[2] = cos(angle) * 20.0;
                VectorAdd(&torso.origin, &dir, &mut skull.origin);

                angles[0] = cos(angle - 0.5 * M_PI as f32) * 30.0;
                angles[1] = 360.0 - angle * 180.0 / M_PI as f32;
                if angles[1] > 360.0 {
                    angles[1] -= 360.0;
                }
                angles[2] = 0.0;
                AnglesToAxis(&angles, &mut skull.axis);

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

                angle = ((cx.cg.time / 3) & 255) as f32 * (M_PI * 2.0) as f32 / 255.0 + 0.5 * M_PI as f32;
                if angle > (M_PI * 2.0) as f32 {
                    angle -= (M_PI * 2.0) as f32;
                }
                dir[0] = sin(angle) * 20.0;
                dir[1] = cos(angle) * 20.0;
                dir[2] = 0.0;
                VectorAdd(&torso.origin, &dir, &mut skull.origin);

                VectorCopy(&dir, &mut skull.axis[1]);
                VectorNormalize(&mut skull.axis[1]);
                VectorSet(&mut skull.axis[2], 0.0, 0.0, 1.0);
                let (a1, a2) = (skull.axis[1], skull.axis[2]);
                CrossProduct(&a1, &a2, &mut skull.axis[0]);

                skull.hModel = cx.cgs.media.kamikazeHeadModel;
                trap_R_AddRefEntityToScene(&skull);
                skull.hModel = cx.cgs.media.kamikazeHeadTrail;
                trap_R_AddRefEntityToScene(&skull);
            }
        }

        if ent.currentState.powerups & (1 << PW_GUARD) != 0 {
            powerup = torso;
            powerup.hModel = cx.cgs.media.guardPowerupModel;
            powerup.frame = 0;
            powerup.oldframe = 0;
            powerup.customSkin = 0;
            trap_R_AddRefEntityToScene(&powerup);
        }
        if ent.currentState.powerups & (1 << PW_SCOUT) != 0 {
            powerup = torso;
            powerup.hModel = cx.cgs.media.scoutPowerupModel;
            powerup.frame = 0;
            powerup.oldframe = 0;
            powerup.customSkin = 0;
            trap_R_AddRefEntityToScene(&powerup);
        }
        if ent.currentState.powerups & (1 << PW_DOUBLER) != 0 {
            powerup = torso;
            powerup.hModel = cx.cgs.media.doublerPowerupModel;
            powerup.frame = 0;
            powerup.oldframe = 0;
            powerup.customSkin = 0;
            trap_R_AddRefEntityToScene(&powerup);
        }
        if ent.currentState.powerups & (1 << PW_AMMOREGEN) != 0 {
            powerup = torso;
            powerup.hModel = cx.cgs.media.ammoRegenPowerupModel;
            powerup.frame = 0;
            powerup.oldframe = 0;
            powerup.customSkin = 0;
            trap_R_AddRefEntityToScene(&powerup);
        }
        if ent.currentState.powerups & (1 << PW_INVULNERABILITY) != 0 {
            if cx.cgs.clientinfo[ci].invulnerabilityStartTime == 0 {
                cx.cgs.clientinfo[ci].invulnerabilityStartTime = cx.cg.time;
            }
            cx.cgs.clientinfo[ci].invulnerabilityStopTime = cx.cg.time;
        } else {
            cx.cgs.clientinfo[ci].invulnerabilityStartTime = 0;
        }
        let (invulnStart, invulnStop) =
            (cx.cgs.clientinfo[ci].invulnerabilityStartTime, cx.cgs.clientinfo[ci].invulnerabilityStopTime);
        if (ent.currentState.powerups & (1 << PW_INVULNERABILITY)) != 0 || cx.cg.time.wrapping_sub(invulnStop) < 250 {
            powerup = torso;
            powerup.hModel = cx.cgs.media.invulnerabilityPowerupModel;
            powerup.customSkin = 0;
            // always draw
            powerup.renderfx &= !RF_THIRD_PERSON;
            VectorCopy(&ent.lerpOrigin, &mut powerup.origin);

            if cx.cg.time.wrapping_sub(invulnStart) < 250 {
                c = cx.cg.time.wrapping_sub(invulnStart) as f32 / 250.0;
            } else if cx.cg.time.wrapping_sub(invulnStop) < 250 {
                c = 250i32.wrapping_sub(cx.cg.time.wrapping_sub(invulnStop)) as f32 / 250.0;
            } else {
                c = 1.0;
            }
            VectorSet(&mut powerup.axis[0], c, 0.0, 0.0);
            VectorSet(&mut powerup.axis[1], 0.0, c, 0.0);
            VectorSet(&mut powerup.axis[2], 0.0, 0.0, c);
            trap_R_AddRefEntityToScene(&powerup);
        }

        let medkitUsageTime = cx.cgs.clientinfo[ci].medkitUsageTime;
        t = cx.cg.time.wrapping_sub(medkitUsageTime);
        if medkitUsageTime != 0 && t < 500 {
            powerup = torso;
            powerup.hModel = cx.cgs.media.medkitUsageModel;
            powerup.customSkin = 0;
            // always draw
            powerup.renderfx &= !RF_THIRD_PERSON;
            VectorClear(&mut angles);
            AnglesToAxis(&angles, &mut powerup.axis);
            VectorCopy(&ent.lerpOrigin, &mut powerup.origin);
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
    head.hModel = headModel;
    if head.hModel == 0 {
        return;
    }
    head.customSkin = headSkin;

    VectorCopy(&ent.lerpOrigin, &mut head.lightingOrigin);

    CG_PositionRotatedEntityOnTag(&mut head, &torso, torsoModel, c"tag_head");

    head.shadowPlane = shadowPlane;
    head.renderfx = renderfx;

    CG_AddRefEntityWithPowerups(cx, &mut head, &ent.currentState, team);

    #[cfg(missionpack)]
    {
        CG_BreathPuffs(cx, cent, &head);

        CG_DustTrail(cx, cent);
    }

    //
    // add the gun / barrel / flash
    //
    CG_AddPlayerWeapon(cx, &mut torso, None, cent, team);

    // add powerups floating behind the player
    CG_PlayerPowerups(cx, cent, &torso);
}

//=====================================================================

/// A player just came into view or teleported, so reset all animation info
pub fn CG_ResetPlayerEntity(cx: Cx, cent: EntRef) {
    {
        let c = cx.cent_mut(cent);
        c.errorTime = -99999; // guarantee no error decay added
        c.extrapolated = qfalse;
    }

    let clientNum = cx.cent(cent).currentState.clientNum as usize;
    let legsAnim = cx.cent(cent).currentState.legsAnim;
    let torsoAnim = cx.cent(cent).currentState.torsoAnim;

    let mut lf = cx.cent(cent).pe.legs;
    CG_ClearLerpFrame(cx, clientNum, &mut lf, legsAnim);
    cx.cent_mut(cent).pe.legs = lf;
    let mut lf = cx.cent(cent).pe.torso;
    CG_ClearLerpFrame(cx, clientNum, &mut lf, torsoAnim);
    cx.cent_mut(cent).pe.torso = lf;

    let time = cx.cg.time;
    let debugPosition = cx.cv.cg_debugPosition.integer;
    let c = cx.cent_mut(cent);
    BG_EvaluateTrajectory(&c.currentState.pos, time, &mut c.lerpOrigin);
    BG_EvaluateTrajectory(&c.currentState.apos, time, &mut c.lerpAngles);

    VectorCopy(&c.lerpOrigin, &mut c.rawOrigin);
    VectorCopy(&c.lerpAngles, &mut c.rawAngles);

    c.pe.legs = q3zero::zeroed();
    c.pe.legs.yawAngle = c.rawAngles[YAW];
    c.pe.legs.yawing = qfalse;
    c.pe.legs.pitchAngle = 0.0;
    c.pe.legs.pitching = qfalse;

    c.pe.torso = q3zero::zeroed();
    c.pe.torso.yawAngle = c.rawAngles[YAW];
    c.pe.torso.yawing = qfalse;
    c.pe.torso.pitchAngle = c.rawAngles[PITCH];
    c.pe.torso.pitching = qfalse;

    if debugPosition != 0 {
        // the yaw cast to int (see the module's doc)
        cg_printf!(c"%i ResetPlayerEntity yaw=%i\n", c.currentState.number, c_ftoi(c.pe.torso.yawAngle),);
    }
}

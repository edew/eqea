//! ai_main.c: the bot AI's entry points (BotAISetup, BotAILoadMap,
//! BotAIStartFrame, BotAISetupClient, BotAIShutdownClient ...), the bot
//! states (`botstates`, allocated with G_Alloc), the botlib entity updates,
//! turning the bot's view (BotChangeViewAngles), turning the botlib's input
//! into a usercmd, the server commands a bot gets, the bot session data,
//! the bot info config strings, interbreeding, and BotAI_Print and
//! BotAI_BotInitialChat.
//!
//! BotAI_Print and BotAI_BotInitialChat are variadic: they are defined with
//! `q3shared::variadic!` in the private module `def`; Rust code calls them
//! through the `extern "C"` declarations in ai_main_h.rs.
//!
//! Found in the C:
//! (The oracle's ub-patches 10 in rust/q3ref-game/ub-patches make
//! id's C do what the port does at the undefined reads and writes below.)
//! - BotAI_Print formats with vsprintf into a 2048-byte buffer, which a
//!   longer message overruns. Here it formats with vsnprintf, so a longer
//!   message is cut to fit.
//! - BotSetInfoConfigString reads `goal` after trap_BotGetTopGoal even when
//!   that found no goal (the default case): `goal` is then uninitialised.
//!   Here it starts zeroed, so the goal name is that of goal number 0.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

const MAX_PATH: usize = 144;

//bot states
#[no_mangle]
pub static mut botstates: [*mut bot_state_t; MAX_CLIENTS as usize] = [null_mut(); MAX_CLIENTS as usize];
//number of bots
#[no_mangle]
pub static mut numbots: c_int = 0;
//floating point time
#[no_mangle]
pub static mut floattime: f32 = 0.0;
//time to do a regular update
#[no_mangle]
pub static mut regularupdate_time: f32 = 0.0;
//
#[no_mangle]
pub static mut bot_interbreed: c_int = 0;
#[no_mangle]
pub static mut bot_interbreedmatchcount: c_int = 0;
//
#[no_mangle]
pub static mut bot_thinktime: vmCvar_t = unsafe { core::mem::zeroed() };
#[no_mangle]
pub static mut bot_memorydump: vmCvar_t = unsafe { core::mem::zeroed() };
#[no_mangle]
pub static mut bot_saveroutingcache: vmCvar_t = unsafe { core::mem::zeroed() };
#[no_mangle]
pub static mut bot_pause: vmCvar_t = unsafe { core::mem::zeroed() };
#[no_mangle]
pub static mut bot_report: vmCvar_t = unsafe { core::mem::zeroed() };
#[no_mangle]
pub static mut bot_testsolid: vmCvar_t = unsafe { core::mem::zeroed() };
#[no_mangle]
pub static mut bot_testclusters: vmCvar_t = unsafe { core::mem::zeroed() };
#[no_mangle]
pub static mut bot_developer: vmCvar_t = unsafe { core::mem::zeroed() };
#[no_mangle]
pub static mut bot_interbreedchar: vmCvar_t = unsafe { core::mem::zeroed() };
#[no_mangle]
pub static mut bot_interbreedbots: vmCvar_t = unsafe { core::mem::zeroed() };
#[no_mangle]
pub static mut bot_interbreedcycle: vmCvar_t = unsafe { core::mem::zeroed() };
#[no_mangle]
pub static mut bot_interbreedwrite: vmCvar_t = unsafe { core::mem::zeroed() };

mod def {
    use super::*;

    /*
    ==================
    BotAI_Print
    ==================
    */
    unsafe extern "C" fn botai_print(type_: c_int, fmt: *const c_char, ap: VaList) {
        let mut str = [0 as c_char; 2048];

        vsnprintf(str.as_mut_ptr(), str.len(), fmt, ap);

        match type_ {
            PRT_MESSAGE => {
                G_Printf(c!("%s"), str.as_ptr());
            }
            PRT_WARNING => {
                G_Printf(c!("^3Warning: %s"), str.as_ptr());
            }
            PRT_ERROR => {
                G_Printf(c!("^1Error: %s"), str.as_ptr());
            }
            PRT_FATAL => {
                G_Printf(c!("^1Fatal: %s"), str.as_ptr());
            }
            PRT_EXIT => {
                G_Error(c!("^1Exit: %s"), str.as_ptr());
            }
            _ => {
                G_Printf(c!("unknown print type\n"));
            }
        }
    }
    q3shared::variadic!(BotAI_Print / 2 => botai_print);

    /*
    ==================
    BotAI_BotInitialChat
    ==================
    */
    unsafe extern "C" fn botai_botinitialchat(bs: *mut bot_state_t, type_: *mut c_char, ap: VaList) {
        let mcontext: c_int;
        let mut p: *mut c_char;
        let mut vars: [*mut c_char; MAX_MATCHVARIABLES as usize] = [null_mut(); MAX_MATCHVARIABLES as usize];

        p = (*ap).arg_i64() as *mut c_char;
        for i in 0..MAX_MATCHVARIABLES as usize {
            if p.is_null() {
                break;
            }
            vars[i] = p;
            p = (*ap).arg_i64() as *mut c_char;
        }

        mcontext = BotSynonymContext(bs);

        trap_BotInitialChat(
            (*bs).cs, type_, mcontext, vars[0], vars[1], vars[2], vars[3], vars[4], vars[5], vars[6], vars[7],
        );
    }
    q3shared::variadic!(BotAI_BotInitialChat / 2 => botai_botinitialchat);
}

/*
==================
BotAI_Trace
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotAI_Trace(
    bsptrace: *mut bsp_trace_t,
    start: *mut vec_t,
    mins: *mut vec_t,
    maxs: *mut vec_t,
    end: *mut vec_t,
    passent: c_int,
    contentmask: c_int,
) {
    let mut trace: trace_t = core::mem::zeroed();

    trap_Trace(&mut trace, start, mins, maxs, end, passent, contentmask);
    //copy the trace information
    (*bsptrace).allsolid = trace.allsolid;
    (*bsptrace).startsolid = trace.startsolid;
    (*bsptrace).fraction = trace.fraction;
    VectorCopy(trace.endpos.as_ptr(), (*bsptrace).endpos.as_mut_ptr());
    (*bsptrace).plane.dist = trace.plane.dist;
    VectorCopy(trace.plane.normal.as_ptr(), (*bsptrace).plane.normal.as_mut_ptr());
    (*bsptrace).plane.signbits = trace.plane.signbits;
    (*bsptrace).plane.type_ = trace.plane.type_;
    (*bsptrace).surface.value = trace.surfaceFlags;
    (*bsptrace).ent = trace.entityNum;
    (*bsptrace).exp_dist = 0.0;
    (*bsptrace).sidenum = 0;
    (*bsptrace).contents = 0;
}

/*
==================
BotAI_GetClientState
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotAI_GetClientState(clientNum: c_int, state: *mut playerState_t) -> c_int {
    let ent: *mut gentity_t;

    ent = addr_of_mut!(g_entities[clientNum as usize]);
    if (*ent).inuse == 0 {
        return qfalse;
    }
    if (*ent).client.is_null() {
        return qfalse;
    }

    *state = (*(*ent).client).ps;
    qtrue
}

/*
==================
BotAI_GetEntityState
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotAI_GetEntityState(entityNum: c_int, state: *mut entityState_t) -> c_int {
    let ent: *mut gentity_t;

    ent = addr_of_mut!(g_entities[entityNum as usize]);
    memset(state as *mut c_void, 0, size_of::<entityState_t>());
    if (*ent).inuse == 0 {
        return qfalse;
    }
    if (*ent).r.linked == 0 {
        return qfalse;
    }
    if (*ent).r.svFlags & SVF_NOCLIENT != 0 {
        return qfalse;
    }
    *state = (*ent).s;
    qtrue
}

/*
==================
BotAI_GetSnapshotEntity
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotAI_GetSnapshotEntity(clientNum: c_int, sequence: c_int, state: *mut entityState_t) -> c_int {
    let entNum: c_int;

    entNum = trap_BotGetSnapshotEntity(clientNum, sequence);
    if entNum == -1 {
        memset(state as *mut c_void, 0, size_of::<entityState_t>());
        return -1;
    }

    BotAI_GetEntityState(entNum, state);

    sequence.wrapping_add(1)
}

/*
==================
BotTestAAS
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotTestAAS(origin: *mut vec_t) {
    let areanum: c_int;
    let mut info: aas_areainfo_t = core::mem::zeroed();

    trap_Cvar_Update(addr_of_mut!(bot_testsolid));
    trap_Cvar_Update(addr_of_mut!(bot_testclusters));
    if bot_testsolid.integer != 0 {
        if trap_AAS_Initialized() == 0 {
            return;
        }
        areanum = BotPointAreaNum(origin);
        if areanum != 0 {
            BotAI_Print(PRT_MESSAGE, c!("\remtpy area") as *mut c_char);
        } else {
            BotAI_Print(PRT_MESSAGE, c!("\r^1SOLID area") as *mut c_char);
        }
    } else if bot_testclusters.integer != 0 {
        if trap_AAS_Initialized() == 0 {
            return;
        }
        areanum = BotPointAreaNum(origin);
        if areanum == 0 {
            BotAI_Print(PRT_MESSAGE, c!("\r^1Solid!                              ") as *mut c_char);
        } else {
            trap_AAS_AreaInfo(areanum, &mut info as *mut aas_areainfo_t as *mut c_void);
            BotAI_Print(PRT_MESSAGE, c!("\rarea %d, cluster %d       ") as *mut c_char, areanum, info.cluster);
        }
    }
}

/*
==================
BotReportStatus
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotReportStatus(bs: *mut bot_state_t) {
    let mut goalname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut netname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let leader: *const c_char;
    let mut flagstatus = [0 as c_char; 32];
    //
    ClientName((*bs).client, netname.as_mut_ptr(), netname.len() as c_int);
    if Q_stricmp(netname.as_ptr(), (*bs).teamleader.as_ptr()) == 0 {
        leader = c!("L");
    } else {
        leader = c!(" ");
    }

    strcpy(flagstatus.as_mut_ptr(), c!("  "));
    if gametype == GT_CTF {
        if BotCTFCarryingFlag(bs) != 0 {
            if BotTeam(bs) == TEAM_RED {
                strcpy(flagstatus.as_mut_ptr(), c!("^1F "));
            } else {
                strcpy(flagstatus.as_mut_ptr(), c!("^4F "));
            }
        }
    }
    #[cfg(missionpack)]
    {
        if gametype == GT_CTF {
        } else if gametype == GT_1FCTF {
            if Bot1FCTFCarryingFlag(bs) != 0 {
                if BotTeam(bs) == TEAM_RED {
                    strcpy(flagstatus.as_mut_ptr(), c!("^1F "));
                } else {
                    strcpy(flagstatus.as_mut_ptr(), c!("^4F "));
                }
            }
        } else if gametype == GT_HARVESTER {
            if BotHarvesterCarryingCubes(bs) != 0 {
                if BotTeam(bs) == TEAM_RED {
                    Com_sprintf(
                        flagstatus.as_mut_ptr(),
                        flagstatus.len() as c_int,
                        c!("^1%2d"),
                        (*bs).inventory[INVENTORY_REDCUBE as usize],
                    );
                } else {
                    Com_sprintf(
                        flagstatus.as_mut_ptr(),
                        flagstatus.len() as c_int,
                        c!("^4%2d"),
                        (*bs).inventory[INVENTORY_BLUECUBE as usize],
                    );
                }
            }
        }
    }

    match (*bs).ltgtype {
        LTG_TEAMHELP => {
            EasyClientName((*bs).teammate, goalname.as_mut_ptr(), goalname.len() as c_int);
            BotAI_Print(
                PRT_MESSAGE,
                c!("%-20s%s%s: helping %s\n") as *mut c_char,
                netname.as_ptr(),
                leader,
                flagstatus.as_ptr(),
                goalname.as_ptr(),
            );
        }
        LTG_TEAMACCOMPANY => {
            EasyClientName((*bs).teammate, goalname.as_mut_ptr(), goalname.len() as c_int);
            BotAI_Print(
                PRT_MESSAGE,
                c!("%-20s%s%s: accompanying %s\n") as *mut c_char,
                netname.as_ptr(),
                leader,
                flagstatus.as_ptr(),
                goalname.as_ptr(),
            );
        }
        LTG_DEFENDKEYAREA => {
            trap_BotGoalName((*bs).teamgoal.number, goalname.as_mut_ptr(), goalname.len() as c_int);
            BotAI_Print(
                PRT_MESSAGE,
                c!("%-20s%s%s: defending %s\n") as *mut c_char,
                netname.as_ptr(),
                leader,
                flagstatus.as_ptr(),
                goalname.as_ptr(),
            );
        }
        LTG_GETITEM => {
            trap_BotGoalName((*bs).teamgoal.number, goalname.as_mut_ptr(), goalname.len() as c_int);
            BotAI_Print(
                PRT_MESSAGE,
                c!("%-20s%s%s: getting item %s\n") as *mut c_char,
                netname.as_ptr(),
                leader,
                flagstatus.as_ptr(),
                goalname.as_ptr(),
            );
        }
        LTG_KILL => {
            ClientName((*bs).teamgoal.entitynum, goalname.as_mut_ptr(), goalname.len() as c_int);
            BotAI_Print(
                PRT_MESSAGE,
                c!("%-20s%s%s: killing %s\n") as *mut c_char,
                netname.as_ptr(),
                leader,
                flagstatus.as_ptr(),
                goalname.as_ptr(),
            );
        }
        LTG_CAMP | LTG_CAMPORDER => {
            BotAI_Print(
                PRT_MESSAGE,
                c!("%-20s%s%s: camping\n") as *mut c_char,
                netname.as_ptr(),
                leader,
                flagstatus.as_ptr(),
            );
        }
        LTG_PATROL => {
            BotAI_Print(
                PRT_MESSAGE,
                c!("%-20s%s%s: patrolling\n") as *mut c_char,
                netname.as_ptr(),
                leader,
                flagstatus.as_ptr(),
            );
        }
        LTG_GETFLAG => {
            BotAI_Print(
                PRT_MESSAGE,
                c!("%-20s%s%s: capturing flag\n") as *mut c_char,
                netname.as_ptr(),
                leader,
                flagstatus.as_ptr(),
            );
        }
        LTG_RUSHBASE => {
            BotAI_Print(
                PRT_MESSAGE,
                c!("%-20s%s%s: rushing base\n") as *mut c_char,
                netname.as_ptr(),
                leader,
                flagstatus.as_ptr(),
            );
        }
        LTG_RETURNFLAG => {
            BotAI_Print(
                PRT_MESSAGE,
                c!("%-20s%s%s: returning flag\n") as *mut c_char,
                netname.as_ptr(),
                leader,
                flagstatus.as_ptr(),
            );
        }
        LTG_ATTACKENEMYBASE => {
            BotAI_Print(
                PRT_MESSAGE,
                c!("%-20s%s%s: attacking the enemy base\n") as *mut c_char,
                netname.as_ptr(),
                leader,
                flagstatus.as_ptr(),
            );
        }
        LTG_HARVEST => {
            BotAI_Print(
                PRT_MESSAGE,
                c!("%-20s%s%s: harvesting\n") as *mut c_char,
                netname.as_ptr(),
                leader,
                flagstatus.as_ptr(),
            );
        }
        _ => {
            BotAI_Print(
                PRT_MESSAGE,
                c!("%-20s%s%s: roaming\n") as *mut c_char,
                netname.as_ptr(),
                leader,
                flagstatus.as_ptr(),
            );
        }
    }
}

/*
==================
BotTeamplayReport
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotTeamplayReport() {
    let mut buf = [0 as c_char; MAX_INFO_STRING as usize];

    BotAI_Print(PRT_MESSAGE, c!("^1RED\n") as *mut c_char);
    for i in 0..MAX_CLIENTS {
        if i >= maxclients {
            break;
        }
        let bs = botstates[i as usize];
        //
        if bs.is_null() || (*bs).inuse == 0 {
            continue;
        }
        //
        trap_GetConfigstring(CS_PLAYERS + i, buf.as_mut_ptr(), buf.len() as c_int);
        //if no config string or no name
        if strlen(buf.as_ptr()) == 0 || strlen(Info_ValueForKey(buf.as_ptr(), c!("n"))) == 0 {
            continue;
        }
        //skip spectators
        if atoi(Info_ValueForKey(buf.as_ptr(), c!("t"))) == TEAM_RED {
            BotReportStatus(bs);
        }
    }
    BotAI_Print(PRT_MESSAGE, c!("^4BLUE\n") as *mut c_char);
    for i in 0..MAX_CLIENTS {
        if i >= maxclients {
            break;
        }
        let bs = botstates[i as usize];
        //
        if bs.is_null() || (*bs).inuse == 0 {
            continue;
        }
        //
        trap_GetConfigstring(CS_PLAYERS + i, buf.as_mut_ptr(), buf.len() as c_int);
        //if no config string or no name
        if strlen(buf.as_ptr()) == 0 || strlen(Info_ValueForKey(buf.as_ptr(), c!("n"))) == 0 {
            continue;
        }
        //skip spectators
        if atoi(Info_ValueForKey(buf.as_ptr(), c!("t"))) == TEAM_BLUE {
            BotReportStatus(bs);
        }
    }
}

/*
==================
BotSetInfoConfigString
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotSetInfoConfigString(bs: *mut bot_state_t) {
    let mut goalname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut netname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut action = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let leader: *const c_char;
    let mut carrying = [0 as c_char; 32];
    let cs: *mut c_char;
    let mut goal: bot_goal_t = core::mem::zeroed();
    //
    ClientName((*bs).client, netname.as_mut_ptr(), netname.len() as c_int);
    if Q_stricmp(netname.as_ptr(), (*bs).teamleader.as_ptr()) == 0 {
        leader = c!("L");
    } else {
        leader = c!(" ");
    }

    strcpy(carrying.as_mut_ptr(), c!("  "));
    if gametype == GT_CTF {
        if BotCTFCarryingFlag(bs) != 0 {
            strcpy(carrying.as_mut_ptr(), c!("F "));
        }
    }
    #[cfg(missionpack)]
    {
        if gametype == GT_CTF {
        } else if gametype == GT_1FCTF {
            if Bot1FCTFCarryingFlag(bs) != 0 {
                strcpy(carrying.as_mut_ptr(), c!("F "));
            }
        } else if gametype == GT_HARVESTER {
            if BotHarvesterCarryingCubes(bs) != 0 {
                if BotTeam(bs) == TEAM_RED {
                    Com_sprintf(
                        carrying.as_mut_ptr(),
                        carrying.len() as c_int,
                        c!("%2d"),
                        (*bs).inventory[INVENTORY_REDCUBE as usize],
                    );
                } else {
                    Com_sprintf(
                        carrying.as_mut_ptr(),
                        carrying.len() as c_int,
                        c!("%2d"),
                        (*bs).inventory[INVENTORY_BLUECUBE as usize],
                    );
                }
            }
        }
    }

    let action_len = action.len() as c_int;
    match (*bs).ltgtype {
        LTG_TEAMHELP => {
            EasyClientName((*bs).teammate, goalname.as_mut_ptr(), goalname.len() as c_int);
            Com_sprintf(action.as_mut_ptr(), action_len, c!("helping %s"), goalname.as_ptr());
        }
        LTG_TEAMACCOMPANY => {
            EasyClientName((*bs).teammate, goalname.as_mut_ptr(), goalname.len() as c_int);
            Com_sprintf(action.as_mut_ptr(), action_len, c!("accompanying %s"), goalname.as_ptr());
        }
        LTG_DEFENDKEYAREA => {
            trap_BotGoalName((*bs).teamgoal.number, goalname.as_mut_ptr(), goalname.len() as c_int);
            Com_sprintf(action.as_mut_ptr(), action_len, c!("defending %s"), goalname.as_ptr());
        }
        LTG_GETITEM => {
            trap_BotGoalName((*bs).teamgoal.number, goalname.as_mut_ptr(), goalname.len() as c_int);
            Com_sprintf(action.as_mut_ptr(), action_len, c!("getting item %s"), goalname.as_ptr());
        }
        LTG_KILL => {
            ClientName((*bs).teamgoal.entitynum, goalname.as_mut_ptr(), goalname.len() as c_int);
            Com_sprintf(action.as_mut_ptr(), action_len, c!("killing %s"), goalname.as_ptr());
        }
        LTG_CAMP | LTG_CAMPORDER => {
            Com_sprintf(action.as_mut_ptr(), action_len, c!("camping"));
        }
        LTG_PATROL => {
            Com_sprintf(action.as_mut_ptr(), action_len, c!("patrolling"));
        }
        LTG_GETFLAG => {
            Com_sprintf(action.as_mut_ptr(), action_len, c!("capturing flag"));
        }
        LTG_RUSHBASE => {
            Com_sprintf(action.as_mut_ptr(), action_len, c!("rushing base"));
        }
        LTG_RETURNFLAG => {
            Com_sprintf(action.as_mut_ptr(), action_len, c!("returning flag"));
        }
        LTG_ATTACKENEMYBASE => {
            Com_sprintf(action.as_mut_ptr(), action_len, c!("attacking the enemy base"));
        }
        LTG_HARVEST => {
            Com_sprintf(action.as_mut_ptr(), action_len, c!("harvesting"));
        }
        _ => {
            trap_BotGetTopGoal((*bs).gs, &mut goal as *mut bot_goal_t as *mut c_void);
            trap_BotGoalName(goal.number, goalname.as_mut_ptr(), goalname.len() as c_int);
            Com_sprintf(action.as_mut_ptr(), action_len, c!("roaming %s"), goalname.as_ptr());
        }
    }
    cs = va(c!("l\\%s\\c\\%s\\a\\%s"), leader, carrying.as_ptr(), action.as_ptr());
    trap_SetConfigstring(CS_BOTINFO + (*bs).client, cs);
}

/*
==============
BotUpdateInfoConfigStrings
==============
*/
#[no_mangle]
pub unsafe extern "C" fn BotUpdateInfoConfigStrings() {
    let mut buf = [0 as c_char; MAX_INFO_STRING as usize];

    for i in 0..MAX_CLIENTS {
        if i >= maxclients {
            break;
        }
        let bs = botstates[i as usize];
        //
        if bs.is_null() || (*bs).inuse == 0 {
            continue;
        }
        //
        trap_GetConfigstring(CS_PLAYERS + i, buf.as_mut_ptr(), buf.len() as c_int);
        //if no config string or no name
        if strlen(buf.as_ptr()) == 0 || strlen(Info_ValueForKey(buf.as_ptr(), c!("n"))) == 0 {
            continue;
        }
        BotSetInfoConfigString(bs);
    }
}

/*
==============
BotInterbreedBots
==============
*/
#[no_mangle]
pub unsafe extern "C" fn BotInterbreedBots() {
    let mut ranks = [0f32; MAX_CLIENTS as usize];
    let mut parent1: c_int = 0;
    let mut parent2: c_int = 0;
    let mut child: c_int = 0;

    // get rankings for all the bots
    for i in 0..MAX_CLIENTS as usize {
        if !botstates[i].is_null() && (*botstates[i]).inuse != 0 {
            ranks[i] = (*botstates[i]).num_kills.wrapping_mul(2).wrapping_sub((*botstates[i]).num_deaths) as f32;
        } else {
            ranks[i] = -1.0;
        }
    }

    if trap_GeneticParentsAndChildSelection(MAX_CLIENTS, ranks.as_mut_ptr(), &mut parent1, &mut parent2, &mut child)
        != 0
    {
        trap_BotInterbreedGoalFuzzyLogic(
            (*botstates[parent1 as usize]).gs,
            (*botstates[parent2 as usize]).gs,
            (*botstates[child as usize]).gs,
        );
        trap_BotMutateGoalFuzzyLogic((*botstates[child as usize]).gs, 1.0);
    }
    // reset the kills and deaths
    for i in 0..MAX_CLIENTS as usize {
        if !botstates[i].is_null() && (*botstates[i]).inuse != 0 {
            (*botstates[i]).num_kills = 0;
            (*botstates[i]).num_deaths = 0;
        }
    }
}

/*
==============
BotWriteInterbreeded
==============
*/
#[no_mangle]
pub unsafe extern "C" fn BotWriteInterbreeded(filename: *mut c_char) {
    let mut rank: f32;
    let mut bestrank: f32;
    let mut bestbot: c_int;

    bestrank = 0.0;
    bestbot = -1;
    // get the best bot
    for i in 0..MAX_CLIENTS {
        let bs = botstates[i as usize];
        if !bs.is_null() && (*bs).inuse != 0 {
            rank = (*bs).num_kills.wrapping_mul(2).wrapping_sub((*bs).num_deaths) as f32;
        } else {
            rank = -1.0;
        }
        if rank > bestrank {
            bestrank = rank;
            bestbot = i;
        }
    }
    if bestbot >= 0 {
        //write out the new goal fuzzy logic
        trap_BotSaveGoalFuzzyLogic((*botstates[bestbot as usize]).gs, filename);
    }
}

/*
==============
BotInterbreedEndMatch

add link back into ExitLevel?
==============
*/
#[no_mangle]
pub unsafe extern "C" fn BotInterbreedEndMatch() {
    if bot_interbreed == 0 {
        return;
    }
    bot_interbreedmatchcount = bot_interbreedmatchcount.wrapping_add(1);
    if bot_interbreedmatchcount >= bot_interbreedcycle.integer {
        bot_interbreedmatchcount = 0;
        //
        trap_Cvar_Update(addr_of_mut!(bot_interbreedwrite));
        if strlen(bot_interbreedwrite.string.as_ptr()) != 0 {
            BotWriteInterbreeded(bot_interbreedwrite.string.as_mut_ptr());
            trap_Cvar_Set(c!("bot_interbreedwrite"), c!(""));
        }
        BotInterbreedBots();
    }
}

/*
==============
BotInterbreeding
==============
*/
#[no_mangle]
pub unsafe extern "C" fn BotInterbreeding() {
    trap_Cvar_Update(addr_of_mut!(bot_interbreedchar));
    if strlen(bot_interbreedchar.string.as_ptr()) == 0 {
        return;
    }
    //make sure we are in tournament mode
    if gametype != GT_TOURNAMENT {
        trap_Cvar_Set(c!("g_gametype"), va(c!("%d"), GT_TOURNAMENT));
        ExitLevel();
        return;
    }
    //shutdown all the bots
    for i in 0..MAX_CLIENTS as usize {
        if !botstates[i].is_null() && (*botstates[i]).inuse != 0 {
            BotAIShutdownClient((*botstates[i]).client, qfalse);
        }
    }
    //make sure all item weight configs are reloaded and Not shared
    trap_BotLibVarSet(c!("bot_reloadcharacters") as *mut c_char, c!("1") as *mut c_char);
    //add a number of bots using the desired bot character
    let mut i: c_int = 0;
    while i < bot_interbreedbots.integer {
        trap_SendConsoleCommand(
            EXEC_INSERT,
            va(
                c!("addbot %s 4 free %i %s%d\n"),
                bot_interbreedchar.string.as_ptr(),
                i.wrapping_mul(50),
                bot_interbreedchar.string.as_ptr(),
                i,
            ),
        );
        i += 1;
    }
    //
    trap_Cvar_Set(c!("bot_interbreedchar"), c!(""));
    bot_interbreed = qtrue;
}

/*
==============
BotEntityInfo
==============
*/
#[no_mangle]
pub unsafe extern "C" fn BotEntityInfo(entnum: c_int, info: *mut aas_entityinfo_t) {
    trap_AAS_EntityInfo(entnum, info as *mut c_void);
}

/*
==============
NumBots
==============
*/
#[no_mangle]
pub unsafe extern "C" fn NumBots() -> c_int {
    numbots
}

/*
==============
BotTeamLeader
==============
*/
#[no_mangle]
pub unsafe extern "C" fn BotTeamLeader(bs: *mut bot_state_t) -> c_int {
    let leader: c_int;

    leader = ClientFromName((*bs).teamleader.as_mut_ptr());
    if leader < 0 {
        return qfalse;
    }
    if botstates[leader as usize].is_null() || (*botstates[leader as usize]).inuse == 0 {
        return qfalse;
    }
    qtrue
}

/*
==============
AngleDifference
==============
*/
#[no_mangle]
pub unsafe extern "C" fn AngleDifference(ang1: f32, ang2: f32) -> f32 {
    let mut diff: f32;

    diff = ang1 - ang2;
    if ang1 > ang2 {
        if diff as f64 > 180.0 {
            diff = (diff as f64 - 360.0) as f32;
        }
    } else if (diff as f64) < -180.0 {
        diff = (diff as f64 + 360.0) as f32;
    }
    diff
}

/*
==============
BotChangeViewAngle
==============
*/
#[no_mangle]
pub unsafe extern "C" fn BotChangeViewAngle(mut angle: f32, mut ideal_angle: f32, speed: f32) -> f32 {
    let mut move_: f32;

    angle = AngleMod(angle);
    ideal_angle = AngleMod(ideal_angle);
    if angle == ideal_angle {
        return angle;
    }
    move_ = ideal_angle - angle;
    if ideal_angle > angle {
        if move_ as f64 > 180.0 {
            move_ = (move_ as f64 - 360.0) as f32;
        }
    } else if (move_ as f64) < -180.0 {
        move_ = (move_ as f64 + 360.0) as f32;
    }
    if move_ > 0.0 {
        if move_ > speed {
            move_ = speed;
        }
    } else if move_ < -speed {
        move_ = -speed;
    }
    AngleMod(angle + move_)
}

/*
==============
BotChangeViewAngles
==============
*/
#[no_mangle]
pub unsafe extern "C" fn BotChangeViewAngles(bs: *mut bot_state_t, thinktime: f32) {
    let mut diff: f32;
    let factor: f32;
    let mut maxchange: f32;
    let mut anglespeed: f32;
    let mut disired_speed: f32;

    if (*bs).ideal_viewangles[PITCH] > 180.0 {
        (*bs).ideal_viewangles[PITCH] -= 360.0;
    }
    //
    if (*bs).enemy >= 0 {
        factor = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_VIEW_FACTOR, 0.01, 1.0);
        maxchange = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_VIEW_MAXCHANGE, 1.0, 1800.0);
    } else {
        factor = 0.05;
        maxchange = 360.0;
    }
    if maxchange < 240.0 {
        maxchange = 240.0;
    }
    maxchange *= thinktime;
    for i in 0..2usize {
        //
        if bot_challenge.integer != 0 {
            //smooth slowdown view model
            diff = c_ftoi(AngleDifference((*bs).viewangles[i], (*bs).ideal_viewangles[i])).wrapping_abs() as f32;
            anglespeed = diff * factor;
            if anglespeed > maxchange {
                anglespeed = maxchange;
            }
            (*bs).viewangles[i] = BotChangeViewAngle((*bs).viewangles[i], (*bs).ideal_viewangles[i], anglespeed);
        } else {
            //over reaction view model
            (*bs).viewangles[i] = AngleMod((*bs).viewangles[i]);
            (*bs).ideal_viewangles[i] = AngleMod((*bs).ideal_viewangles[i]);
            diff = AngleDifference((*bs).viewangles[i], (*bs).ideal_viewangles[i]);
            disired_speed = diff * factor;
            (*bs).viewanglespeed[i] += (*bs).viewanglespeed[i] - disired_speed;
            if (*bs).viewanglespeed[i] > 180.0 {
                (*bs).viewanglespeed[i] = maxchange;
            }
            if (*bs).viewanglespeed[i] < -180.0 {
                (*bs).viewanglespeed[i] = -maxchange;
            }
            anglespeed = (*bs).viewanglespeed[i];
            if anglespeed > maxchange {
                anglespeed = maxchange;
            }
            if anglespeed < -maxchange {
                anglespeed = -maxchange;
            }
            (*bs).viewangles[i] += anglespeed;
            (*bs).viewangles[i] = AngleMod((*bs).viewangles[i]);
            //demping
            (*bs).viewanglespeed[i] = ((*bs).viewanglespeed[i] as f64 * (0.45 * (1.0 - factor) as f64)) as f32;
        }
        //BotAI_Print(PRT_MESSAGE, "ideal_angles %f %f\n", bs->ideal_viewangles[0], bs->ideal_viewangles[1], bs->ideal_viewangles[2]);`
        //bs->viewangles[i] = bs->ideal_viewangles[i];
    }
    //bs->viewangles[PITCH] = 0;
    if (*bs).viewangles[PITCH] > 180.0 {
        (*bs).viewangles[PITCH] -= 360.0;
    }
    //elementary action: view
    trap_EA_View((*bs).client, (*bs).viewangles.as_mut_ptr());
}

/*
==============
BotInputToUserCommand
==============
*/
#[no_mangle]
pub unsafe extern "C" fn BotInputToUserCommand(
    bi: *mut bot_input_t,
    ucmd: *mut usercmd_t,
    delta_angles: *mut c_int,
    time: c_int,
) {
    let mut angles: vec3_t = [0.0; 3];
    let mut forward: vec3_t = [0.0; 3];
    let mut right: vec3_t = [0.0; 3];
    let mut temp: i16;

    //clear the whole structure
    memset(ucmd as *mut c_void, 0, size_of::<usercmd_t>());
    //
    //Com_Printf("dir = %f %f %f speed = %f\n", bi->dir[0], bi->dir[1], bi->dir[2], bi->speed);
    //the duration for the user command in milli seconds
    (*ucmd).serverTime = time;
    //
    if (*bi).actionflags & ACTION_DELAYEDJUMP != 0 {
        (*bi).actionflags |= ACTION_JUMP;
        (*bi).actionflags &= !ACTION_DELAYEDJUMP;
    }
    //set the buttons
    if (*bi).actionflags & ACTION_RESPAWN != 0 {
        (*ucmd).buttons = BUTTON_ATTACK;
    }
    if (*bi).actionflags & ACTION_ATTACK != 0 {
        (*ucmd).buttons |= BUTTON_ATTACK;
    }
    if (*bi).actionflags & ACTION_TALK != 0 {
        (*ucmd).buttons |= BUTTON_TALK;
    }
    if (*bi).actionflags & ACTION_GESTURE != 0 {
        (*ucmd).buttons |= BUTTON_GESTURE;
    }
    if (*bi).actionflags & ACTION_USE != 0 {
        (*ucmd).buttons |= BUTTON_USE_HOLDABLE;
    }
    if (*bi).actionflags & ACTION_WALK != 0 {
        (*ucmd).buttons |= BUTTON_WALKING;
    }
    if (*bi).actionflags & ACTION_AFFIRMATIVE != 0 {
        (*ucmd).buttons |= BUTTON_AFFIRMATIVE;
    }
    if (*bi).actionflags & ACTION_NEGATIVE != 0 {
        (*ucmd).buttons |= BUTTON_NEGATIVE;
    }
    if (*bi).actionflags & ACTION_GETFLAG != 0 {
        (*ucmd).buttons |= BUTTON_GETFLAG;
    }
    if (*bi).actionflags & ACTION_GUARDBASE != 0 {
        (*ucmd).buttons |= BUTTON_GUARDBASE;
    }
    if (*bi).actionflags & ACTION_PATROL != 0 {
        (*ucmd).buttons |= BUTTON_PATROL;
    }
    if (*bi).actionflags & ACTION_FOLLOWME != 0 {
        (*ucmd).buttons |= BUTTON_FOLLOWME;
    }
    //
    (*ucmd).weapon = (*bi).weapon as byte;
    //set the view angles
    //NOTE: the ucmd->angles are the angles WITHOUT the delta angles
    (*ucmd).angles[PITCH] = ANGLE2SHORT((*bi).viewangles[PITCH]);
    (*ucmd).angles[YAW] = ANGLE2SHORT((*bi).viewangles[YAW]);
    (*ucmd).angles[ROLL] = ANGLE2SHORT((*bi).viewangles[ROLL]);
    //subtract the delta angles
    for j in 0..3usize {
        temp = (*ucmd).angles[j].wrapping_sub(*delta_angles.add(j)) as i16;
        /*NOTE: disabled because temp should be mod first
        if ( j == PITCH ) {
            // don't let the player look up or down more than 90 degrees
            if ( temp > 16000 ) temp = 16000;
            else if ( temp < -16000 ) temp = -16000;
        }
        */
        (*ucmd).angles[j] = temp as c_int;
    }
    //NOTE: movement is relative to the REAL view angles
    //get the horizontal forward and right vector
    //get the pitch in the range [-180, 180]
    if (*bi).dir[2] != 0.0 {
        angles[PITCH] = (*bi).viewangles[PITCH];
    } else {
        angles[PITCH] = 0.0;
    }
    angles[YAW] = (*bi).viewangles[YAW];
    angles[ROLL] = 0.0;
    AngleVectors(angles.as_ptr(), forward.as_mut_ptr(), right.as_mut_ptr(), null_mut());
    //bot input speed is in the range [0, 400]
    (*bi).speed = (*bi).speed * 127.0 / 400.0;
    //set the view independent movement
    (*ucmd).forwardmove = c_ftoi(DotProduct(forward.as_ptr(), (*bi).dir.as_ptr()) * (*bi).speed) as c_schar;
    (*ucmd).rightmove = c_ftoi(DotProduct(right.as_ptr(), (*bi).dir.as_ptr()) * (*bi).speed) as c_schar;
    // abs() is the int abs: forward[2] goes through (int)
    (*ucmd).upmove = c_ftoi(c_ftoi(forward[2]).wrapping_abs() as f32 * (*bi).dir[2] * (*bi).speed) as c_schar;
    //normal keyboard movement
    if (*bi).actionflags & ACTION_MOVEFORWARD != 0 {
        (*ucmd).forwardmove = ((*ucmd).forwardmove as c_int + 127) as c_schar;
    }
    if (*bi).actionflags & ACTION_MOVEBACK != 0 {
        (*ucmd).forwardmove = ((*ucmd).forwardmove as c_int - 127) as c_schar;
    }
    if (*bi).actionflags & ACTION_MOVELEFT != 0 {
        (*ucmd).rightmove = ((*ucmd).rightmove as c_int - 127) as c_schar;
    }
    if (*bi).actionflags & ACTION_MOVERIGHT != 0 {
        (*ucmd).rightmove = ((*ucmd).rightmove as c_int + 127) as c_schar;
    }
    //jump/moveup
    if (*bi).actionflags & ACTION_JUMP != 0 {
        (*ucmd).upmove = ((*ucmd).upmove as c_int + 127) as c_schar;
    }
    //crouch/movedown
    if (*bi).actionflags & ACTION_CROUCH != 0 {
        (*ucmd).upmove = ((*ucmd).upmove as c_int - 127) as c_schar;
    }
    //
    //Com_Printf("forward = %d right = %d up = %d\n", ucmd.forwardmove, ucmd.rightmove, ucmd.upmove);
    //Com_Printf("ucmd->serverTime = %d\n", ucmd->serverTime);
}

/*
==============
BotUpdateInput
==============
*/
#[no_mangle]
pub unsafe extern "C" fn BotUpdateInput(bs: *mut bot_state_t, time: c_int, elapsed_time: c_int) {
    let mut bi: bot_input_t = core::mem::zeroed();

    //add the delta angles to the bot's current view angles
    for j in 0..3usize {
        (*bs).viewangles[j] =
            AngleMod(((*bs).viewangles[j] as f64 + SHORT2ANGLE((*bs).cur_ps.delta_angles[j])) as f32);
    }
    //change the bot view angles
    BotChangeViewAngles(bs, elapsed_time as f32 / 1000.0);
    //retrieve the bot input
    trap_EA_GetInput((*bs).client, time as f32 / 1000.0, &mut bi as *mut bot_input_t as *mut c_void);
    //respawn hack
    if bi.actionflags & ACTION_RESPAWN != 0 {
        if (*bs).lastucmd.buttons & BUTTON_ATTACK != 0 {
            bi.actionflags &= !(ACTION_RESPAWN | ACTION_ATTACK);
        }
    }
    //convert the bot input to a usercmd
    BotInputToUserCommand(&mut bi, &mut (*bs).lastucmd, (*bs).cur_ps.delta_angles.as_mut_ptr(), time);
    //subtract the delta angles
    for j in 0..3usize {
        (*bs).viewangles[j] =
            AngleMod(((*bs).viewangles[j] as f64 - SHORT2ANGLE((*bs).cur_ps.delta_angles[j])) as f32);
    }
}

/*
==============
BotAIRegularUpdate
==============
*/
#[no_mangle]
pub unsafe extern "C" fn BotAIRegularUpdate() {
    if regularupdate_time < FloatTime() {
        trap_BotUpdateEntityItems();
        regularupdate_time = (FloatTime() as f64 + 0.3) as f32;
    }
}

/*
==============
RemoveColorEscapeSequences
==============
*/
#[no_mangle]
pub unsafe extern "C" fn RemoveColorEscapeSequences(text: *mut c_char) {
    let mut i: isize;
    let mut l: isize;

    l = 0;
    i = 0;
    while *text.offset(i) != 0 {
        if Q_IsColorString(text.offset(i)) {
            i += 2;
            continue;
        }
        if *text.offset(i) > 0x7E {
            i += 1;
            continue;
        }
        *text.offset(l) = *text.offset(i);
        l += 1;
        i += 1;
    }
    *text.offset(l) = 0;
}

/// "remove first and last quote from the chat message": the C's memmove
/// and `args[strlen(args)-1] = '\0'` (for an empty string that is the
/// byte before args, the command's terminator, inside buf).
unsafe fn strip_quotes(args: *mut c_char) {
    memmove(args as *mut c_void, args.add(1) as *const c_void, strlen(args));
    *args.offset(strlen(args) as isize - 1) = 0;
}

/*
==============
BotAI
==============
*/
#[no_mangle]
pub unsafe extern "C" fn BotAI(client: c_int, thinktime: f32) -> c_int {
    let bs: *mut bot_state_t;
    let mut buf = [0 as c_char; 1024];
    let mut args: *mut c_char;

    trap_EA_ResetInput(client);
    //
    bs = botstates[client as usize];
    if bs.is_null() || (*bs).inuse == 0 {
        BotAI_Print(PRT_FATAL, c!("BotAI: client %d is not setup\n") as *mut c_char, client);
        return qfalse;
    }

    //retrieve the current client state
    BotAI_GetClientState(client, &mut (*bs).cur_ps);

    //retrieve any waiting server commands
    while trap_BotGetServerCommand(client, buf.as_mut_ptr(), buf.len() as c_int) != 0 {
        //have buf point to the command and args to the command arguments
        args = strchr(buf.as_ptr(), b' ' as c_int);
        if args.is_null() {
            continue;
        }
        *args = 0;
        args = args.add(1);

        //remove color espace sequences from the arguments
        RemoveColorEscapeSequences(args);

        if Q_stricmp(buf.as_ptr(), c!("cp ")) == 0 {
            /*CenterPrintf*/
        } else if Q_stricmp(buf.as_ptr(), c!("cs")) == 0 {
            /*ConfigStringModified*/
        } else if Q_stricmp(buf.as_ptr(), c!("print")) == 0 {
            //remove first and last quote from the chat message
            strip_quotes(args);
            trap_BotQueueConsoleMessage((*bs).cs, CMS_NORMAL, args);
        } else if Q_stricmp(buf.as_ptr(), c!("chat")) == 0 {
            //remove first and last quote from the chat message
            strip_quotes(args);
            trap_BotQueueConsoleMessage((*bs).cs, CMS_CHAT, args);
        } else if Q_stricmp(buf.as_ptr(), c!("tchat")) == 0 {
            //remove first and last quote from the chat message
            strip_quotes(args);
            trap_BotQueueConsoleMessage((*bs).cs, CMS_CHAT, args);
        } else if cfg!(missionpack) && Q_stricmp(buf.as_ptr(), c!("vchat")) == 0 {
            #[cfg(missionpack)]
            BotVoiceChatCommand(bs, SAY_ALL, args);
        } else if cfg!(missionpack) && Q_stricmp(buf.as_ptr(), c!("vtchat")) == 0 {
            #[cfg(missionpack)]
            BotVoiceChatCommand(bs, SAY_TEAM, args);
        } else if cfg!(missionpack) && Q_stricmp(buf.as_ptr(), c!("vtell")) == 0 {
            #[cfg(missionpack)]
            BotVoiceChatCommand(bs, SAY_TELL, args);
        } else if Q_stricmp(buf.as_ptr(), c!("scores")) == 0 {
            /*FIXME: parse scores?*/
        } else if Q_stricmp(buf.as_ptr(), c!("clientLevelShot")) == 0 {
            /*ignore*/
        }
    }
    //add the delta angles to the bot's current view angles
    for j in 0..3usize {
        (*bs).viewangles[j] =
            AngleMod(((*bs).viewangles[j] as f64 + SHORT2ANGLE((*bs).cur_ps.delta_angles[j])) as f32);
    }
    //increase the local time of the bot
    (*bs).ltime += thinktime;
    //
    (*bs).thinktime = thinktime;
    //origin of the bot
    VectorCopy((*bs).cur_ps.origin.as_ptr(), (*bs).origin.as_mut_ptr());
    //eye coordinates of the bot
    VectorCopy((*bs).cur_ps.origin.as_ptr(), (*bs).eye.as_mut_ptr());
    (*bs).eye[2] += (*bs).cur_ps.viewheight as f32;
    //get the area the bot is in
    (*bs).areanum = BotPointAreaNum((*bs).origin.as_mut_ptr());
    //the real AI
    BotDeathmatchAI(bs, thinktime);
    //set the weapon selection every AI frame
    trap_EA_SelectWeapon((*bs).client, (*bs).weaponnum);
    //subtract the delta angles
    for j in 0..3usize {
        (*bs).viewangles[j] =
            AngleMod(((*bs).viewangles[j] as f64 - SHORT2ANGLE((*bs).cur_ps.delta_angles[j])) as f32);
    }
    //everything was ok
    qtrue
}

/*
==================
BotScheduleBotThink
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotScheduleBotThink() {
    let mut botnum: c_int;

    botnum = 0;

    for i in 0..MAX_CLIENTS as usize {
        if botstates[i].is_null() || (*botstates[i]).inuse == 0 {
            continue;
        }
        //initialize the bot think residual time
        (*botstates[i]).botthink_residual = bot_thinktime.integer.wrapping_mul(botnum) / numbots;
        botnum += 1;
    }
}

/*
==============
BotWriteSessionData
==============
*/
#[no_mangle]
pub unsafe extern "C" fn BotWriteSessionData(bs: *mut bot_state_t) {
    let s: *const c_char;
    let var: *const c_char;

    s = va(
        c!("%i %i %i %i %i %i %i %i %f %f %f %f %f %f %f %f %f"),
        (*bs).lastgoal_decisionmaker,
        (*bs).lastgoal_ltgtype,
        (*bs).lastgoal_teammate,
        (*bs).lastgoal_teamgoal.areanum,
        (*bs).lastgoal_teamgoal.entitynum,
        (*bs).lastgoal_teamgoal.flags,
        (*bs).lastgoal_teamgoal.iteminfo,
        (*bs).lastgoal_teamgoal.number,
        (*bs).lastgoal_teamgoal.origin[0] as f64,
        (*bs).lastgoal_teamgoal.origin[1] as f64,
        (*bs).lastgoal_teamgoal.origin[2] as f64,
        (*bs).lastgoal_teamgoal.mins[0] as f64,
        (*bs).lastgoal_teamgoal.mins[1] as f64,
        (*bs).lastgoal_teamgoal.mins[2] as f64,
        (*bs).lastgoal_teamgoal.maxs[0] as f64,
        (*bs).lastgoal_teamgoal.maxs[1] as f64,
        (*bs).lastgoal_teamgoal.maxs[2] as f64,
    );

    var = va(c!("botsession%i"), (*bs).client);

    trap_Cvar_Set(var, s);
}

/*
==============
BotReadSessionData
==============
*/
#[no_mangle]
pub unsafe extern "C" fn BotReadSessionData(bs: *mut bot_state_t) {
    let mut s = [0 as c_char; MAX_STRING_CHARS as usize];
    let var: *const c_char;

    var = va(c!("botsession%i"), (*bs).client);
    trap_Cvar_VariableStringBuffer(var, s.as_mut_ptr(), s.len() as c_int);

    sscanf(
        s.as_ptr(),
        c!("%i %i %i %i %i %i %i %i %f %f %f %f %f %f %f %f %f"),
        &mut (*bs).lastgoal_decisionmaker as *mut c_int,
        &mut (*bs).lastgoal_ltgtype as *mut c_int,
        &mut (*bs).lastgoal_teammate as *mut c_int,
        &mut (*bs).lastgoal_teamgoal.areanum as *mut c_int,
        &mut (*bs).lastgoal_teamgoal.entitynum as *mut c_int,
        &mut (*bs).lastgoal_teamgoal.flags as *mut c_int,
        &mut (*bs).lastgoal_teamgoal.iteminfo as *mut c_int,
        &mut (*bs).lastgoal_teamgoal.number as *mut c_int,
        &mut (*bs).lastgoal_teamgoal.origin[0] as *mut f32,
        &mut (*bs).lastgoal_teamgoal.origin[1] as *mut f32,
        &mut (*bs).lastgoal_teamgoal.origin[2] as *mut f32,
        &mut (*bs).lastgoal_teamgoal.mins[0] as *mut f32,
        &mut (*bs).lastgoal_teamgoal.mins[1] as *mut f32,
        &mut (*bs).lastgoal_teamgoal.mins[2] as *mut f32,
        &mut (*bs).lastgoal_teamgoal.maxs[0] as *mut f32,
        &mut (*bs).lastgoal_teamgoal.maxs[1] as *mut f32,
        &mut (*bs).lastgoal_teamgoal.maxs[2] as *mut f32,
    );
}

/*
==============
BotAISetupClient
==============
*/
#[no_mangle]
pub unsafe extern "C" fn BotAISetupClient(client: c_int, settings: *mut bot_settings_s, restart: qboolean) -> c_int {
    let mut filename = [0 as c_char; MAX_PATH];
    let mut name = [0 as c_char; MAX_PATH];
    let mut gender = [0 as c_char; MAX_PATH];
    let bs: *mut bot_state_t;
    let mut errnum: c_int;

    if botstates[client as usize].is_null() {
        botstates[client as usize] = G_Alloc(size_of::<bot_state_t>() as c_int) as *mut bot_state_t;
    }
    bs = botstates[client as usize];

    if !bs.is_null() && (*bs).inuse != 0 {
        BotAI_Print(PRT_FATAL, c!("BotAISetupClient: client %d already setup\n") as *mut c_char, client);
        return qfalse;
    }

    if trap_AAS_Initialized() == 0 {
        BotAI_Print(PRT_FATAL, c!("AAS not initialized\n") as *mut c_char);
        return qfalse;
    }

    //load the bot character
    (*bs).character = trap_BotLoadCharacter((*settings).characterfile.as_mut_ptr(), (*settings).skill);
    if (*bs).character == 0 {
        BotAI_Print(
            PRT_FATAL,
            c!("couldn't load skill %f from %s\n") as *mut c_char,
            (*settings).skill as f64,
            (*settings).characterfile.as_ptr(),
        );
        return qfalse;
    }
    //copy the settings
    (*bs).settings = *settings;
    //allocate a goal state
    (*bs).gs = trap_BotAllocGoalState(client);
    //load the item weights
    trap_Characteristic_String((*bs).character, CHARACTERISTIC_ITEMWEIGHTS, filename.as_mut_ptr(), MAX_PATH as c_int);
    errnum = trap_BotLoadItemWeights((*bs).gs, filename.as_mut_ptr());
    if errnum != BLERR_NOERROR {
        trap_BotFreeGoalState((*bs).gs);
        return qfalse;
    }
    //allocate a weapon state
    (*bs).ws = trap_BotAllocWeaponState();
    //load the weapon weights
    trap_Characteristic_String((*bs).character, CHARACTERISTIC_WEAPONWEIGHTS, filename.as_mut_ptr(), MAX_PATH as c_int);
    errnum = trap_BotLoadWeaponWeights((*bs).ws, filename.as_mut_ptr());
    if errnum != BLERR_NOERROR {
        trap_BotFreeGoalState((*bs).gs);
        trap_BotFreeWeaponState((*bs).ws);
        return qfalse;
    }
    //allocate a chat state
    (*bs).cs = trap_BotAllocChatState();
    //load the chat file
    trap_Characteristic_String((*bs).character, CHARACTERISTIC_CHAT_FILE, filename.as_mut_ptr(), MAX_PATH as c_int);
    trap_Characteristic_String((*bs).character, CHARACTERISTIC_CHAT_NAME, name.as_mut_ptr(), MAX_PATH as c_int);
    errnum = trap_BotLoadChatFile((*bs).cs, filename.as_mut_ptr(), name.as_mut_ptr());
    if errnum != BLERR_NOERROR {
        trap_BotFreeChatState((*bs).cs);
        trap_BotFreeGoalState((*bs).gs);
        trap_BotFreeWeaponState((*bs).ws);
        return qfalse;
    }
    //get the gender characteristic
    trap_Characteristic_String((*bs).character, CHARACTERISTIC_GENDER, gender.as_mut_ptr(), MAX_PATH as c_int);
    //set the chat gender
    if gender[0] == b'f' as c_char || gender[0] == b'F' as c_char {
        trap_BotSetChatGender((*bs).cs, CHAT_GENDERFEMALE);
    } else if gender[0] == b'm' as c_char || gender[0] == b'M' as c_char {
        trap_BotSetChatGender((*bs).cs, CHAT_GENDERMALE);
    } else {
        trap_BotSetChatGender((*bs).cs, CHAT_GENDERLESS);
    }

    (*bs).inuse = qtrue;
    (*bs).client = client;
    (*bs).entitynum = client;
    (*bs).setupcount = 4;
    (*bs).entergame_time = FloatTime();
    (*bs).ms = trap_BotAllocMoveState();
    (*bs).walker = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_WALKER, 0.0, 1.0);
    numbots += 1;

    if trap_Cvar_VariableIntegerValue(c!("bot_testichat")) != 0 {
        trap_BotLibVarSet(c!("bot_testichat") as *mut c_char, c!("1") as *mut c_char);
        BotChatTest(bs);
    }
    //NOTE: reschedule the bot thinking
    BotScheduleBotThink();
    //if interbreeding start with a mutation
    if bot_interbreed != 0 {
        trap_BotMutateGoalFuzzyLogic((*bs).gs, 1.0);
    }
    // if we kept the bot client
    if restart != 0 {
        BotReadSessionData(bs);
    }
    //bot has been setup succesfully
    qtrue
}

/*
==============
BotAIShutdownClient
==============
*/
#[no_mangle]
pub unsafe extern "C" fn BotAIShutdownClient(client: c_int, restart: qboolean) -> c_int {
    let bs: *mut bot_state_t;

    bs = botstates[client as usize];
    if bs.is_null() || (*bs).inuse == 0 {
        //BotAI_Print(PRT_ERROR, "BotAIShutdownClient: client %d already shutdown\n", client);
        return qfalse;
    }

    if restart != 0 {
        BotWriteSessionData(bs);
    }

    if BotChat_ExitGame(bs) != 0 {
        trap_BotEnterChat((*bs).cs, (*bs).client, CHAT_ALL);
    }

    trap_BotFreeMoveState((*bs).ms);
    //free the goal state`
    trap_BotFreeGoalState((*bs).gs);
    //free the chat file
    trap_BotFreeChatState((*bs).cs);
    //free the weapon weights
    trap_BotFreeWeaponState((*bs).ws);
    //free the bot character
    trap_BotFreeCharacter((*bs).character);
    //
    BotFreeWaypoints((*bs).checkpoints);
    BotFreeWaypoints((*bs).patrolpoints);
    //clear activate goal stack
    BotClearActivateGoalStack(bs);
    //clear the bot state
    memset(bs as *mut c_void, 0, size_of::<bot_state_t>());
    //set the inuse flag to qfalse
    (*bs).inuse = qfalse;
    //there's one bot less
    numbots -= 1;
    //everything went ok
    qtrue
}

/*
==============
BotResetState

called when a bot enters the intermission or observer mode and
when the level is changed
==============
*/
#[no_mangle]
pub unsafe extern "C" fn BotResetState(bs: *mut bot_state_t) {
    let client: c_int;
    let entitynum: c_int;
    let inuse: c_int;
    let movestate: c_int;
    let goalstate: c_int;
    let chatstate: c_int;
    let weaponstate: c_int;
    let settings: bot_settings_t;
    let character: c_int;
    let ps: playerState_t; //current player state
    let entergame_time: f32;

    //save some things that should not be reset here
    settings = (*bs).settings;
    ps = (*bs).cur_ps;
    inuse = (*bs).inuse;
    client = (*bs).client;
    entitynum = (*bs).entitynum;
    character = (*bs).character;
    movestate = (*bs).ms;
    goalstate = (*bs).gs;
    chatstate = (*bs).cs;
    weaponstate = (*bs).ws;
    entergame_time = (*bs).entergame_time;
    //free checkpoints and patrol points
    BotFreeWaypoints((*bs).checkpoints);
    BotFreeWaypoints((*bs).patrolpoints);
    //reset the whole state
    memset(bs as *mut c_void, 0, size_of::<bot_state_t>());
    //copy back some state stuff that should not be reset
    (*bs).ms = movestate;
    (*bs).gs = goalstate;
    (*bs).cs = chatstate;
    (*bs).ws = weaponstate;
    (*bs).cur_ps = ps;
    (*bs).settings = settings;
    (*bs).inuse = inuse;
    (*bs).client = client;
    (*bs).entitynum = entitynum;
    (*bs).character = character;
    (*bs).entergame_time = entergame_time;
    //reset several states
    if (*bs).ms != 0 {
        trap_BotResetMoveState((*bs).ms);
    }
    if (*bs).gs != 0 {
        trap_BotResetGoalState((*bs).gs);
    }
    if (*bs).ws != 0 {
        trap_BotResetWeaponState((*bs).ws);
    }
    if (*bs).gs != 0 {
        trap_BotResetAvoidGoals((*bs).gs);
    }
    if (*bs).ms != 0 {
        trap_BotResetAvoidReach((*bs).ms);
    }
}

/*
==============
BotAILoadMap
==============
*/
#[no_mangle]
pub unsafe extern "C" fn BotAILoadMap(restart: c_int) -> c_int {
    let mut mapname: vmCvar_t = core::mem::zeroed();

    if restart == 0 {
        trap_Cvar_Register(&mut mapname, c!("mapname"), c!(""), CVAR_SERVERINFO | CVAR_ROM);
        trap_BotLibLoadMap(mapname.string.as_ptr());
    }

    for i in 0..MAX_CLIENTS as usize {
        if !botstates[i].is_null() && (*botstates[i]).inuse != 0 {
            BotResetState(botstates[i]);
            (*botstates[i]).setupcount = 4;
        }
    }

    BotSetupDeathmatchAI();

    qtrue
}

/*
==================
BotAIStartFrame
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotAIStartFrame(time: c_int) -> c_int {
    let mut ent: *mut gentity_t;
    let mut state: bot_entitystate_t = core::mem::zeroed();
    let elapsed_time: c_int;
    let thinktime: c_int;
    static mut local_time: c_int = 0;
    static mut botlib_residual: c_int = 0;
    static mut lastbotthink_time: c_int = 0;

    G_CheckBotSpawn();

    trap_Cvar_Update(addr_of_mut!(bot_rocketjump));
    trap_Cvar_Update(addr_of_mut!(bot_grapple));
    trap_Cvar_Update(addr_of_mut!(bot_fastchat));
    trap_Cvar_Update(addr_of_mut!(bot_nochat));
    trap_Cvar_Update(addr_of_mut!(bot_testrchat));
    trap_Cvar_Update(addr_of_mut!(bot_thinktime));
    trap_Cvar_Update(addr_of_mut!(bot_memorydump));
    trap_Cvar_Update(addr_of_mut!(bot_saveroutingcache));
    trap_Cvar_Update(addr_of_mut!(bot_pause));
    trap_Cvar_Update(addr_of_mut!(bot_report));

    if bot_report.integer != 0 {
        //		BotTeamplayReport();
        //		trap_Cvar_Set("bot_report", "0");
        BotUpdateInfoConfigStrings();
    }

    if bot_pause.integer != 0 {
        // execute bot user commands every frame
        for i in 0..MAX_CLIENTS as usize {
            if botstates[i].is_null() || (*botstates[i]).inuse == 0 {
                continue;
            }
            if (*g_entities[i].client).pers.connected != CON_CONNECTED {
                continue;
            }
            (*botstates[i]).lastucmd.forwardmove = 0;
            (*botstates[i]).lastucmd.rightmove = 0;
            (*botstates[i]).lastucmd.upmove = 0;
            (*botstates[i]).lastucmd.buttons = 0;
            (*botstates[i]).lastucmd.serverTime = time;
            trap_BotUserCommand((*botstates[i]).client, &mut (*botstates[i]).lastucmd);
        }
        return qtrue;
    }

    if bot_memorydump.integer != 0 {
        trap_BotLibVarSet(c!("memorydump") as *mut c_char, c!("1") as *mut c_char);
        trap_Cvar_Set(c!("bot_memorydump"), c!("0"));
    }
    if bot_saveroutingcache.integer != 0 {
        trap_BotLibVarSet(c!("saveroutingcache") as *mut c_char, c!("1") as *mut c_char);
        trap_Cvar_Set(c!("bot_saveroutingcache"), c!("0"));
    }
    //check if bot interbreeding is activated
    BotInterbreeding();
    //cap the bot think time
    if bot_thinktime.integer > 200 {
        trap_Cvar_Set(c!("bot_thinktime"), c!("200"));
    }
    //if the bot think time changed we should reschedule the bots
    if bot_thinktime.integer != lastbotthink_time {
        lastbotthink_time = bot_thinktime.integer;
        BotScheduleBotThink();
    }

    elapsed_time = time.wrapping_sub(local_time);
    local_time = time;

    botlib_residual = botlib_residual.wrapping_add(elapsed_time);

    if elapsed_time > bot_thinktime.integer {
        thinktime = elapsed_time;
    } else {
        thinktime = bot_thinktime.integer;
    }

    // update the bot library
    if botlib_residual >= thinktime {
        botlib_residual = botlib_residual.wrapping_sub(thinktime);

        trap_BotLibStartFrame(time as f32 / 1000.0);

        if trap_AAS_Initialized() == 0 {
            return qfalse;
        }

        //update entities in the botlib
        for i in 0..MAX_GENTITIES {
            ent = addr_of_mut!(g_entities[i as usize]);
            if (*ent).inuse == 0 {
                trap_BotLibUpdateEntity(i, null_mut());
                continue;
            }
            if (*ent).r.linked == 0 {
                trap_BotLibUpdateEntity(i, null_mut());
                continue;
            }
            if (*ent).r.svFlags & SVF_NOCLIENT != 0 {
                trap_BotLibUpdateEntity(i, null_mut());
                continue;
            }
            // do not update missiles
            if (*ent).s.eType == ET_MISSILE && (*ent).s.weapon != WP_GRAPPLING_HOOK {
                trap_BotLibUpdateEntity(i, null_mut());
                continue;
            }
            // do not update event only entities
            if (*ent).s.eType > ET_EVENTS {
                trap_BotLibUpdateEntity(i, null_mut());
                continue;
            }
            #[cfg(missionpack)]
            {
                // never link prox mine triggers
                if (*ent).r.contents == CONTENTS_TRIGGER {
                    if (*ent).touch.map(|f| f as *const () as usize) == Some(ProximityMine_Trigger as *const () as usize) {
                        trap_BotLibUpdateEntity(i, null_mut());
                        continue;
                    }
                }
            }
            //
            memset(&mut state as *mut bot_entitystate_t as *mut c_void, 0, size_of::<bot_entitystate_t>());
            //
            VectorCopy((*ent).r.currentOrigin.as_ptr(), state.origin.as_mut_ptr());
            if i < MAX_CLIENTS {
                VectorCopy((*ent).s.apos.trBase.as_ptr(), state.angles.as_mut_ptr());
            } else {
                VectorCopy((*ent).r.currentAngles.as_ptr(), state.angles.as_mut_ptr());
            }
            VectorCopy((*ent).s.origin2.as_ptr(), state.old_origin.as_mut_ptr());
            VectorCopy((*ent).r.mins.as_ptr(), state.mins.as_mut_ptr());
            VectorCopy((*ent).r.maxs.as_ptr(), state.maxs.as_mut_ptr());
            state.type_ = (*ent).s.eType;
            state.flags = (*ent).s.eFlags;
            if (*ent).r.bmodel != 0 {
                state.solid = SOLID_BSP;
            } else {
                state.solid = SOLID_BBOX;
            }
            state.groundent = (*ent).s.groundEntityNum;
            state.modelindex = (*ent).s.modelindex;
            state.modelindex2 = (*ent).s.modelindex2;
            state.frame = (*ent).s.frame;
            state.event = (*ent).s.event;
            state.eventParm = (*ent).s.eventParm;
            state.powerups = (*ent).s.powerups;
            state.legsAnim = (*ent).s.legsAnim;
            state.torsoAnim = (*ent).s.torsoAnim;
            state.weapon = (*ent).s.weapon;
            //
            trap_BotLibUpdateEntity(i, &mut state as *mut bot_entitystate_t as *mut c_void);
        }

        BotAIRegularUpdate();
    }

    floattime = trap_AAS_Time();

    // execute scheduled bot AI
    for i in 0..MAX_CLIENTS as usize {
        if botstates[i].is_null() || (*botstates[i]).inuse == 0 {
            continue;
        }
        //
        (*botstates[i]).botthink_residual = (*botstates[i]).botthink_residual.wrapping_add(elapsed_time);
        //
        if (*botstates[i]).botthink_residual >= thinktime {
            (*botstates[i]).botthink_residual = (*botstates[i]).botthink_residual.wrapping_sub(thinktime);

            if trap_AAS_Initialized() == 0 {
                return qfalse;
            }

            if (*g_entities[i].client).pers.connected == CON_CONNECTED {
                BotAI(i as c_int, thinktime as f32 / 1000.0);
            }
        }
    }

    // execute bot user commands every frame
    for i in 0..MAX_CLIENTS as usize {
        if botstates[i].is_null() || (*botstates[i]).inuse == 0 {
            continue;
        }
        if (*g_entities[i].client).pers.connected != CON_CONNECTED {
            continue;
        }

        BotUpdateInput(botstates[i], time, elapsed_time);
        trap_BotUserCommand((*botstates[i]).client, &mut (*botstates[i]).lastucmd);
    }

    qtrue
}

/*
==============
BotInitLibrary
==============
*/
#[no_mangle]
pub unsafe extern "C" fn BotInitLibrary() -> c_int {
    let mut buf = [0 as c_char; 144];
    let size = buf.len() as c_int;
    let b = buf.as_mut_ptr();

    //set the maxclients and maxentities library variables before calling BotSetupLibrary
    trap_Cvar_VariableStringBuffer(c!("sv_maxclients"), b, size);
    if strlen(b) == 0 {
        strcpy(b, c!("8"));
    }
    trap_BotLibVarSet(c!("maxclients") as *mut c_char, b);
    Com_sprintf(b, size, c!("%d"), MAX_GENTITIES);
    trap_BotLibVarSet(c!("maxentities") as *mut c_char, b);
    //bsp checksum
    trap_Cvar_VariableStringBuffer(c!("sv_mapChecksum"), b, size);
    if strlen(b) != 0 {
        trap_BotLibVarSet(c!("sv_mapChecksum") as *mut c_char, b);
    }
    //maximum number of aas links
    trap_Cvar_VariableStringBuffer(c!("max_aaslinks"), b, size);
    if strlen(b) != 0 {
        trap_BotLibVarSet(c!("max_aaslinks") as *mut c_char, b);
    }
    //maximum number of items in a level
    trap_Cvar_VariableStringBuffer(c!("max_levelitems"), b, size);
    if strlen(b) != 0 {
        trap_BotLibVarSet(c!("max_levelitems") as *mut c_char, b);
    }
    //game type
    trap_Cvar_VariableStringBuffer(c!("g_gametype"), b, size);
    if strlen(b) == 0 {
        strcpy(b, c!("0"));
    }
    trap_BotLibVarSet(c!("g_gametype") as *mut c_char, b);
    //bot developer mode and log file
    trap_BotLibVarSet(c!("bot_developer") as *mut c_char, bot_developer.string.as_mut_ptr());
    trap_BotLibVarSet(c!("log") as *mut c_char, b);
    //no chatting
    trap_Cvar_VariableStringBuffer(c!("bot_nochat"), b, size);
    if strlen(b) != 0 {
        trap_BotLibVarSet(c!("nochat") as *mut c_char, c!("0") as *mut c_char);
    }
    //visualize jump pads
    trap_Cvar_VariableStringBuffer(c!("bot_visualizejumppads"), b, size);
    if strlen(b) != 0 {
        trap_BotLibVarSet(c!("bot_visualizejumppads") as *mut c_char, b);
    }
    //forced clustering calculations
    trap_Cvar_VariableStringBuffer(c!("bot_forceclustering"), b, size);
    if strlen(b) != 0 {
        trap_BotLibVarSet(c!("forceclustering") as *mut c_char, b);
    }
    //forced reachability calculations
    trap_Cvar_VariableStringBuffer(c!("bot_forcereachability"), b, size);
    if strlen(b) != 0 {
        trap_BotLibVarSet(c!("forcereachability") as *mut c_char, b);
    }
    //force writing of AAS to file
    trap_Cvar_VariableStringBuffer(c!("bot_forcewrite"), b, size);
    if strlen(b) != 0 {
        trap_BotLibVarSet(c!("forcewrite") as *mut c_char, b);
    }
    //no AAS optimization
    trap_Cvar_VariableStringBuffer(c!("bot_aasoptimize"), b, size);
    if strlen(b) != 0 {
        trap_BotLibVarSet(c!("aasoptimize") as *mut c_char, b);
    }
    //
    trap_Cvar_VariableStringBuffer(c!("bot_saveroutingcache"), b, size);
    if strlen(b) != 0 {
        trap_BotLibVarSet(c!("saveroutingcache") as *mut c_char, b);
    }
    //reload instead of cache bot character files
    trap_Cvar_VariableStringBuffer(c!("bot_reloadcharacters"), b, size);
    if strlen(b) == 0 {
        strcpy(b, c!("0"));
    }
    trap_BotLibVarSet(c!("bot_reloadcharacters") as *mut c_char, b);
    //base directory
    trap_Cvar_VariableStringBuffer(c!("fs_basepath"), b, size);
    if strlen(b) != 0 {
        trap_BotLibVarSet(c!("basedir") as *mut c_char, b);
    }
    //game directory
    trap_Cvar_VariableStringBuffer(c!("fs_game"), b, size);
    if strlen(b) != 0 {
        trap_BotLibVarSet(c!("gamedir") as *mut c_char, b);
    }
    //cd directory
    trap_Cvar_VariableStringBuffer(c!("fs_cdpath"), b, size);
    if strlen(b) != 0 {
        trap_BotLibVarSet(c!("cddir") as *mut c_char, b);
    }
    //
    #[cfg(missionpack)]
    trap_BotLibDefine(c!("MISSIONPACK") as *mut c_char);
    //setup the bot library
    trap_BotLibSetup()
}

/*
==============
BotAISetup
==============
*/
#[no_mangle]
pub unsafe extern "C" fn BotAISetup(restart: c_int) -> c_int {
    let errnum: c_int;

    trap_Cvar_Register(addr_of_mut!(bot_thinktime), c!("bot_thinktime"), c!("100"), CVAR_CHEAT);
    trap_Cvar_Register(addr_of_mut!(bot_memorydump), c!("bot_memorydump"), c!("0"), CVAR_CHEAT);
    trap_Cvar_Register(addr_of_mut!(bot_saveroutingcache), c!("bot_saveroutingcache"), c!("0"), CVAR_CHEAT);
    trap_Cvar_Register(addr_of_mut!(bot_pause), c!("bot_pause"), c!("0"), CVAR_CHEAT);
    trap_Cvar_Register(addr_of_mut!(bot_report), c!("bot_report"), c!("0"), CVAR_CHEAT);
    trap_Cvar_Register(addr_of_mut!(bot_testsolid), c!("bot_testsolid"), c!("0"), CVAR_CHEAT);
    trap_Cvar_Register(addr_of_mut!(bot_testclusters), c!("bot_testclusters"), c!("0"), CVAR_CHEAT);
    trap_Cvar_Register(addr_of_mut!(bot_developer), c!("bot_developer"), c!("0"), CVAR_CHEAT);
    trap_Cvar_Register(addr_of_mut!(bot_interbreedchar), c!("bot_interbreedchar"), c!(""), 0);
    trap_Cvar_Register(addr_of_mut!(bot_interbreedbots), c!("bot_interbreedbots"), c!("10"), 0);
    trap_Cvar_Register(addr_of_mut!(bot_interbreedcycle), c!("bot_interbreedcycle"), c!("20"), 0);
    trap_Cvar_Register(addr_of_mut!(bot_interbreedwrite), c!("bot_interbreedwrite"), c!(""), 0);

    //if the game is restarted for a tournament
    if restart != 0 {
        return qtrue;
    }

    //initialize the bot states
    botstates = [null_mut(); MAX_CLIENTS as usize];

    errnum = BotInitLibrary();
    if errnum != BLERR_NOERROR {
        return qfalse;
    }
    qtrue
}

/*
==============
BotAIShutdown
==============
*/
#[no_mangle]
pub unsafe extern "C" fn BotAIShutdown(restart: c_int) -> c_int {
    //if the game is restarted for a tournament
    if restart != 0 {
        //shutdown all the bots in the botlib
        for i in 0..MAX_CLIENTS as usize {
            if !botstates[i].is_null() && (*botstates[i]).inuse != 0 {
                BotAIShutdownClient((*botstates[i]).client, restart);
            }
        }
        //don't shutdown the bot library
    } else {
        trap_BotLibShutdown();
    }
    qtrue
}

//! ai_main.c: the bot AI's entry points (BotAISetup, BotAILoadMap,
//! BotAIStartFrame, BotAISetupClient, BotAIShutdownClient ...), the bot
//! states (`botstates`, allocated with G_Alloc), the botlib entity updates,
//! turning the bot's view (BotChangeViewAngles), turning the botlib's input
//! into a usercmd, the server commands a bot gets, the bot session data,
//! the bot info config strings, interbreeding, and BotAI_Print and
//! BotAI_BotInitialChat.
//!
//! BotAI_Print and BotAI_BotInitialChat are C variadics: the calls are the
//! macros botai_print! (the format, formatted at the call site) and
//! botai_initial_chat! (the variables as a slice), defined in mod.rs.
//!
//! Found in the C:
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

/// The bots' state: the globals of ai_main.c, ai_dmq3.c, ai_dmnet.c,
/// ai_cmd.c, ai_team.c and ai_chat.c (and their functions' `static`s), in
/// [`Game`]'s `ai`. The vmCvar_t globals stay statics (the engine writes
/// them in trap_Cvar_Update).
pub struct Ai {
    pub botstates: [*mut bot_state_t; MAX_CLIENTS as usize],
    pub numbots: c_int,
    pub floattime: f32,
    pub regularupdate_time: f32,
    pub bot_interbreed: c_int,
    pub bot_interbreedmatchcount: c_int,
    /// BotAIStartFrame's `static` local_time
    pub BotAIStartFrame_local_time: c_int,
    /// BotAIStartFrame's `static` botlib_residual
    pub BotAIStartFrame_botlib_residual: c_int,
    /// BotAIStartFrame's `static` lastbotthink_time
    pub BotAIStartFrame_lastbotthink_time: c_int,
    pub botai_waypoints: [bot_waypoint_t; MAX_WAYPOINTS],
    /// the free list of botai_waypoints
    pub botai_freewaypoints: Idx,
    pub gametype: c_int,
    pub maxclients: c_int,
    pub lastteleport_origin: vec3_t,
    pub lastteleport_time: f32,
    pub max_bspmodelindex: c_int,
    pub ctf_redflag: bot_goal_t,
    pub ctf_blueflag: bot_goal_t,
    #[cfg(missionpack)]
    pub ctf_neutralflag: bot_goal_t,
    #[cfg(missionpack)]
    pub redobelisk: bot_goal_t,
    #[cfg(missionpack)]
    pub blueobelisk: bot_goal_t,
    #[cfg(missionpack)]
    pub neutralobelisk: bot_goal_t,
    pub altroutegoals_setup: c_int,
    pub red_altroutegoals: [aas_altroutegoal_t; MAX_ALTROUTEGOALS],
    pub red_numaltroutegoals: c_int,
    pub blue_altroutegoals: [aas_altroutegoal_t; MAX_ALTROUTEGOALS],
    pub blue_numaltroutegoals: c_int,
    /// ClientFromName's `static int maxclients`
    pub ClientFromName_maxclients: c_int,
    /// ClientOnSameTeamFromName's `static int maxclients`
    pub ClientOnSameTeamFromName_maxclients: c_int,
    pub numnodeswitches: c_int,
    pub nodeswitch: [[c_char; 144]; MAX_NODESWITCHES as usize + 1],
    pub notleader: [c_int; MAX_CLIENTS as usize],
    /// FindClientByName's `static` maxclients
    pub FindClientByName_maxclients: c_int,
    /// FindEnemyByName's `static` maxclients
    pub FindEnemyByName_maxclients: c_int,
    /// NumPlayersOnSameTeam's `static` maxclients
    pub NumPlayersOnSameTeam_maxclients: c_int,
    pub ctftaskpreferences: [bot_ctftaskpreference_t; MAX_CLIENTS as usize],
    /// BotNumTeamMates's `static` maxclients
    pub BotNumTeamMates_maxclients: c_int,
    /// BotSortTeamMatesByBaseTravelTime's `static` maxclients
    pub BotSortTeamMatesByBaseTravelTime_maxclients: c_int,
    /// BotTeamOrders's `static` maxclients
    pub BotTeamOrders_maxclients: c_int,
    /// BotNumActivePlayers's `static` maxclients
    pub BotNumActivePlayers_maxclients: c_int,
    /// BotIsFirstInRankings's `static` maxclients
    pub BotIsFirstInRankings_maxclients: c_int,
    /// BotIsLastInRankings's `static` maxclients
    pub BotIsLastInRankings_maxclients: c_int,
    /// BotFirstClientInRankings's `static` name
    pub BotFirstClientInRankings_name: [c_char; 32],
    /// BotFirstClientInRankings's `static` maxclients
    pub BotFirstClientInRankings_maxclients: c_int,
    /// BotLastClientInRankings's `static` name
    pub BotLastClientInRankings_name: [c_char; 32],
    /// BotLastClientInRankings's `static` maxclients
    pub BotLastClientInRankings_maxclients: c_int,
    /// BotRandomOpponentName's `static` maxclients
    pub BotRandomOpponentName_maxclients: c_int,
    /// BotRandomOpponentName's `static` name
    pub BotRandomOpponentName_name: [c_char; 32],
    /// BotMapTitle's `static` mapname
    pub BotMapTitle_mapname: [c_char; 128],
}

impl Ai {
    pub const fn new() -> Self {
        Ai {
            botstates: [null_mut(); MAX_CLIENTS as usize],
            numbots: 0,
            floattime: 0.0,
            regularupdate_time: 0.0,
            bot_interbreed: 0,
            bot_interbreedmatchcount: 0,
            BotAIStartFrame_local_time: 0,
            BotAIStartFrame_botlib_residual: 0,
            BotAIStartFrame_lastbotthink_time: 0,
            botai_waypoints: unsafe { core::mem::zeroed() },
            botai_freewaypoints: Idx::NONE,
            gametype: 0,
            maxclients: 0,
            lastteleport_origin: [0.0; 3],
            lastteleport_time: 0.0,
            max_bspmodelindex: 0,
            ctf_redflag: unsafe { core::mem::zeroed() },
            ctf_blueflag: unsafe { core::mem::zeroed() },
            #[cfg(missionpack)]
            ctf_neutralflag: unsafe { core::mem::zeroed() },
            #[cfg(missionpack)]
            redobelisk: unsafe { core::mem::zeroed() },
            #[cfg(missionpack)]
            blueobelisk: unsafe { core::mem::zeroed() },
            #[cfg(missionpack)]
            neutralobelisk: unsafe { core::mem::zeroed() },
            altroutegoals_setup: 0,
            red_altroutegoals: unsafe { core::mem::zeroed() },
            red_numaltroutegoals: 0,
            blue_altroutegoals: unsafe { core::mem::zeroed() },
            blue_numaltroutegoals: 0,
            ClientFromName_maxclients: 0,
            ClientOnSameTeamFromName_maxclients: 0,
            numnodeswitches: 0,
            nodeswitch: [[0; 144]; MAX_NODESWITCHES as usize + 1],
            notleader: [0; MAX_CLIENTS as usize],
            FindClientByName_maxclients: 0,
            FindEnemyByName_maxclients: 0,
            NumPlayersOnSameTeam_maxclients: 0,
            ctftaskpreferences: unsafe { core::mem::zeroed() },
            BotNumTeamMates_maxclients: 0,
            BotSortTeamMatesByBaseTravelTime_maxclients: 0,
            BotTeamOrders_maxclients: 0,
            BotNumActivePlayers_maxclients: 0,
            BotIsFirstInRankings_maxclients: 0,
            BotIsLastInRankings_maxclients: 0,
            BotFirstClientInRankings_name: [0; 32],
            BotFirstClientInRankings_maxclients: 0,
            BotLastClientInRankings_name: [0; 32],
            BotLastClientInRankings_maxclients: 0,
            BotRandomOpponentName_maxclients: 0,
            BotRandomOpponentName_name: [0; 32],
            BotMapTitle_mapname: [0; 128],
        }
    }
}

const MAX_PATH: usize = 144;

//bot states
//number of bots
//floating point time
//time to do a regular update
//
//
pub static mut bot_thinktime: vmCvar_t = unsafe { core::mem::zeroed() };
pub static mut bot_memorydump: vmCvar_t = unsafe { core::mem::zeroed() };
pub static mut bot_saveroutingcache: vmCvar_t = unsafe { core::mem::zeroed() };
pub static mut bot_pause: vmCvar_t = unsafe { core::mem::zeroed() };
pub static mut bot_report: vmCvar_t = unsafe { core::mem::zeroed() };
pub static mut bot_testsolid: vmCvar_t = unsafe { core::mem::zeroed() };
pub static mut bot_testclusters: vmCvar_t = unsafe { core::mem::zeroed() };
pub static mut bot_developer: vmCvar_t = unsafe { core::mem::zeroed() };
pub static mut bot_interbreedchar: vmCvar_t = unsafe { core::mem::zeroed() };
pub static mut bot_interbreedbots: vmCvar_t = unsafe { core::mem::zeroed() };
pub static mut bot_interbreedcycle: vmCvar_t = unsafe { core::mem::zeroed() };
pub static mut bot_interbreedwrite: vmCvar_t = unsafe { core::mem::zeroed() };

/*
==================
BotAI_Print
==================
*/
/// BotAI_Print (botai_print!)
pub unsafe fn BotAI_Print_fmt(type_: c_int, f: Fmt) {
    let mut str = [0 as c_char; 2048];

    f(str.as_mut_ptr(), str.len());

    match type_ {
        PRT_MESSAGE => {
            g_printf!(c!("%s"), str.as_ptr());
        }
        PRT_WARNING => {
            g_printf!(c!("^3Warning: %s"), str.as_ptr());
        }
        PRT_ERROR => {
            g_printf!(c!("^1Error: %s"), str.as_ptr());
        }
        PRT_FATAL => {
            g_printf!(c!("^1Fatal: %s"), str.as_ptr());
        }
        PRT_EXIT => {
            g_error!(c!("^1Exit: %s"), str.as_ptr());
        }
        _ => {
            g_printf!(c!("unknown print type\n"));
        }
    }
}

/*
==================
BotAI_BotInitialChat
==================
*/
/// BotAI_BotInitialChat (botai_initial_chat!): the C's variables are the
/// variadic arguments up to the first NULL, at most MAX_MATCHVARIABLES
pub unsafe fn BotAI_BotInitialChat(bs: *mut bot_state_t, type_: *mut c_char, args: &[*mut c_char], g: &mut Game) {
    let mcontext: c_int;
    let mut vars: [*mut c_char; MAX_MATCHVARIABLES as usize] = [null_mut(); MAX_MATCHVARIABLES as usize];

    for (v, &p) in vars.iter_mut().zip(args.iter().take_while(|p| !p.is_null())) {
        *v = p;
    }

    mcontext = BotSynonymContext(bs, g);

    trap_BotInitialChat((*bs).cs, cs(type_), mcontext, vars.map(|v| ocs(v)));
}

/*
==================
BotAI_Trace
==================
*/
pub unsafe extern "C-unwind" fn BotAI_Trace(
    bsptrace: *mut bsp_trace_t,
    start: *mut vec_t,
    mins: *mut vec_t,
    maxs: *mut vec_t,
    end: *mut vec_t,
    passent: c_int,
    contentmask: c_int,
) {
    let trace: trace_t;

    trace = trap_Trace(v3(start), ov3(mins), ov3(maxs), v3(end), passent, contentmask);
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
pub unsafe extern "C-unwind" fn BotAI_GetClientState(clientNum: c_int, state: *mut playerState_t) -> c_int {
    let ent: *mut gentity_t;

    ent = addr_of_mut!(g_entities[clientNum as usize]);
    if (*ent).inuse == 0 {
        return qfalse as c_int;
    }
    if (*ent).client.is_null() {
        return qfalse as c_int;
    }

    *state = (*(*ent).client).ps;
    qtrue as c_int
}

/*
==================
BotAI_GetEntityState
==================
*/
pub unsafe extern "C-unwind" fn BotAI_GetEntityState(entityNum: c_int, state: *mut entityState_t) -> c_int {
    let ent: *mut gentity_t;

    ent = addr_of_mut!(g_entities[entityNum as usize]);
    memset(state as *mut c_void, 0, size_of::<entityState_t>());
    if (*ent).inuse == 0 {
        return qfalse as c_int;
    }
    if (*ent).r.linked == 0 {
        return qfalse as c_int;
    }
    if (*ent).r.svFlags & SVF_NOCLIENT != 0 {
        return qfalse as c_int;
    }
    *state = (*ent).s;
    qtrue as c_int
}

/*
==================
BotAI_GetSnapshotEntity
==================
*/
pub unsafe extern "C-unwind" fn BotAI_GetSnapshotEntity(
    clientNum: c_int,
    sequence: c_int,
    state: *mut entityState_t,
) -> c_int {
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
pub unsafe extern "C-unwind" fn BotTestAAS(origin: *mut vec_t) {
    let areanum: c_int;
    let mut info: aas_areainfo_t = core::mem::zeroed();

    trap_Cvar_Update(&mut bot_testsolid);
    trap_Cvar_Update(&mut bot_testclusters);
    if bot_testsolid.integer != 0 {
        if trap_AAS_Initialized() == 0 {
            return;
        }
        areanum = BotPointAreaNum(origin);
        if areanum != 0 {
            botai_print!(PRT_MESSAGE, c!("\remtpy area") as *mut c_char);
        } else {
            botai_print!(PRT_MESSAGE, c!("\r^1SOLID area") as *mut c_char);
        }
    } else if bot_testclusters.integer != 0 {
        if trap_AAS_Initialized() == 0 {
            return;
        }
        areanum = BotPointAreaNum(origin);
        if areanum == 0 {
            botai_print!(PRT_MESSAGE, c!("\r^1Solid!                              ") as *mut c_char);
        } else {
            trap_AAS_AreaInfo(areanum, &mut info);
            botai_print!(PRT_MESSAGE, c!("\rarea %d, cluster %d       ") as *mut c_char, areanum, info.cluster);
        }
    }
}

/*
==================
BotSetInfoConfigString
==================
*/
pub unsafe fn BotSetInfoConfigString(bs: *mut bot_state_t, g: &mut Game) {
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
    if g.ai.gametype == GT_CTF {
        if BotCTFCarryingFlag(bs, g) != 0 {
            strcpy(carrying.as_mut_ptr(), c!("F "));
        }
    }
    #[cfg(missionpack)]
    {
        if g.ai.gametype == GT_CTF {
        } else if g.ai.gametype == GT_1FCTF {
            if Bot1FCTFCarryingFlag(bs, g) != 0 {
                strcpy(carrying.as_mut_ptr(), c!("F "));
            }
        } else if g.ai.gametype == GT_HARVESTER {
            if BotHarvesterCarryingCubes(bs, g) != 0 {
                if BotTeam(bs) == TEAM_RED {
                    com_sprintf!(
                        carrying.as_mut_ptr(),
                        carrying.len() as c_int,
                        c!("%2d"),
                        (*bs).inventory[INVENTORY_REDCUBE as usize],
                    );
                } else {
                    com_sprintf!(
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
            com_sprintf!(action.as_mut_ptr(), action_len, c!("helping %s"), goalname.as_ptr());
        }
        LTG_TEAMACCOMPANY => {
            EasyClientName((*bs).teammate, goalname.as_mut_ptr(), goalname.len() as c_int);
            com_sprintf!(action.as_mut_ptr(), action_len, c!("accompanying %s"), goalname.as_ptr());
        }
        LTG_DEFENDKEYAREA => {
            trap_BotGoalName((*bs).teamgoal.number, &mut goalname);
            com_sprintf!(action.as_mut_ptr(), action_len, c!("defending %s"), goalname.as_ptr());
        }
        LTG_GETITEM => {
            trap_BotGoalName((*bs).teamgoal.number, &mut goalname);
            com_sprintf!(action.as_mut_ptr(), action_len, c!("getting item %s"), goalname.as_ptr());
        }
        LTG_KILL => {
            ClientName((*bs).teamgoal.entitynum, goalname.as_mut_ptr(), goalname.len() as c_int);
            com_sprintf!(action.as_mut_ptr(), action_len, c!("killing %s"), goalname.as_ptr());
        }
        LTG_CAMP | LTG_CAMPORDER => {
            com_sprintf!(action.as_mut_ptr(), action_len, c!("camping"));
        }
        LTG_PATROL => {
            com_sprintf!(action.as_mut_ptr(), action_len, c!("patrolling"));
        }
        LTG_GETFLAG => {
            com_sprintf!(action.as_mut_ptr(), action_len, c!("capturing flag"));
        }
        LTG_RUSHBASE => {
            com_sprintf!(action.as_mut_ptr(), action_len, c!("rushing base"));
        }
        LTG_RETURNFLAG => {
            com_sprintf!(action.as_mut_ptr(), action_len, c!("returning flag"));
        }
        LTG_ATTACKENEMYBASE => {
            com_sprintf!(action.as_mut_ptr(), action_len, c!("attacking the enemy base"));
        }
        LTG_HARVEST => {
            com_sprintf!(action.as_mut_ptr(), action_len, c!("harvesting"));
        }
        _ => {
            trap_BotGetTopGoal((*bs).gs, &mut goal);
            trap_BotGoalName(goal.number, &mut goalname);
            com_sprintf!(action.as_mut_ptr(), action_len, c!("roaming %s"), goalname.as_ptr());
        }
    }
    cs = va!(c!("l\\%s\\c\\%s\\a\\%s"), leader, carrying.as_ptr(), action.as_ptr());
    trap_SetConfigstring(CS_BOTINFO + (*bs).client, g_syscalls::cs(cs));
}

/*
==============
BotUpdateInfoConfigStrings
==============
*/
pub unsafe fn BotUpdateInfoConfigStrings(g: &mut Game) {
    let mut buf = [0 as c_char; MAX_INFO_STRING as usize];

    for i in 0..MAX_CLIENTS {
        if i >= g.ai.maxclients {
            break;
        }
        let bs = g.ai.botstates[i as usize];
        //
        if bs.is_null() || (*bs).inuse == 0 {
            continue;
        }
        //
        trap_GetConfigstring(CS_PLAYERS + i, &mut buf);
        //if no config string or no name
        if strlen(buf.as_ptr()) == 0 || strlen(Info_ValueForKey(buf.as_ptr(), c!("n"))) == 0 {
            continue;
        }
        BotSetInfoConfigString(bs, g);
    }
}

/*
==============
BotInterbreedBots
==============
*/
pub unsafe fn BotInterbreedBots(g: &mut Game) {
    let mut ranks = [0f32; MAX_CLIENTS as usize];
    let mut parent1: c_int = 0;
    let mut parent2: c_int = 0;
    let mut child: c_int = 0;

    // get rankings for all the bots
    for i in 0..MAX_CLIENTS as usize {
        if !g.ai.botstates[i].is_null() && (*g.ai.botstates[i]).inuse != 0 {
            ranks[i] =
                (*g.ai.botstates[i]).num_kills.wrapping_mul(2).wrapping_sub((*g.ai.botstates[i]).num_deaths) as f32;
        } else {
            ranks[i] = -1.0;
        }
    }

    if trap_GeneticParentsAndChildSelection(&mut ranks, &mut parent1, &mut parent2, &mut child) != 0 {
        trap_BotInterbreedGoalFuzzyLogic(
            (*g.ai.botstates[parent1 as usize]).gs,
            (*g.ai.botstates[parent2 as usize]).gs,
            (*g.ai.botstates[child as usize]).gs,
        );
        trap_BotMutateGoalFuzzyLogic((*g.ai.botstates[child as usize]).gs, 1.0);
    }
    // reset the kills and deaths
    for i in 0..MAX_CLIENTS as usize {
        if !g.ai.botstates[i].is_null() && (*g.ai.botstates[i]).inuse != 0 {
            (*g.ai.botstates[i]).num_kills = 0;
            (*g.ai.botstates[i]).num_deaths = 0;
        }
    }
}

/*
==============
BotWriteInterbreeded
==============
*/
pub unsafe fn BotWriteInterbreeded(filename: *mut c_char, g: &mut Game) {
    let mut rank: f32;
    let mut bestrank: f32;
    let mut bestbot: c_int;

    bestrank = 0.0;
    bestbot = -1;
    // get the best bot
    for i in 0..MAX_CLIENTS {
        let bs = g.ai.botstates[i as usize];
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
        trap_BotSaveGoalFuzzyLogic((*g.ai.botstates[bestbot as usize]).gs, cs(filename));
    }
}

/*
==============
BotInterbreedEndMatch

add link back into ExitLevel?
==============
*/
pub unsafe fn BotInterbreedEndMatch(g: &mut Game) {
    if g.ai.bot_interbreed == 0 {
        return;
    }
    g.ai.bot_interbreedmatchcount = g.ai.bot_interbreedmatchcount.wrapping_add(1);
    if g.ai.bot_interbreedmatchcount >= bot_interbreedcycle.integer {
        g.ai.bot_interbreedmatchcount = 0;
        //
        trap_Cvar_Update(&mut bot_interbreedwrite);
        if strlen(bot_interbreedwrite.string.as_ptr()) != 0 {
            BotWriteInterbreeded(bot_interbreedwrite.string.as_mut_ptr(), g);
            trap_Cvar_Set(c"bot_interbreedwrite", c"");
        }
        BotInterbreedBots(g);
    }
}

/*
==============
BotInterbreeding
==============
*/
pub unsafe fn BotInterbreeding(g: &mut Game) {
    trap_Cvar_Update(&mut bot_interbreedchar);
    if strlen(bot_interbreedchar.string.as_ptr()) == 0 {
        return;
    }
    //make sure we are in tournament mode
    if g.ai.gametype != GT_TOURNAMENT {
        trap_Cvar_Set(c"g_gametype", cs(va!(c!("%d"), GT_TOURNAMENT)));
        ExitLevel(g);
        return;
    }
    //shutdown all the bots
    for i in 0..MAX_CLIENTS as usize {
        if !g.ai.botstates[i].is_null() && (*g.ai.botstates[i]).inuse != 0 {
            BotAIShutdownClient((*g.ai.botstates[i]).client, qfalse, g);
        }
    }
    //make sure all item weight configs are reloaded and Not shared
    trap_BotLibVarSet(c"bot_reloadcharacters", c"1");
    //add a number of bots using the desired bot character
    let mut i: c_int = 0;
    while i < bot_interbreedbots.integer {
        trap_SendConsoleCommand(
            EXEC_INSERT as c_int,
            cs(va!(
                c!("addbot %s 4 free %i %s%d\n"),
                bot_interbreedchar.string.as_ptr(),
                i.wrapping_mul(50),
                bot_interbreedchar.string.as_ptr(),
                i,
            )),
        );
        i += 1;
    }
    //
    trap_Cvar_Set(c"bot_interbreedchar", c"");
    g.ai.bot_interbreed = qtrue as c_int;
}

/*
==============
BotEntityInfo
==============
*/
pub unsafe extern "C-unwind" fn BotEntityInfo(entnum: c_int, info: *mut aas_entityinfo_t) {
    trap_AAS_EntityInfo(entnum, &mut *info);
}

/*
==============
NumBots
==============
*/
pub unsafe fn NumBots(g: &mut Game) -> c_int {
    g.ai.numbots
}

/*
==============
BotTeamLeader
==============
*/
pub unsafe fn BotTeamLeader(bs: *mut bot_state_t, g: &mut Game) -> c_int {
    let leader: c_int;

    leader = ClientFromName((*bs).teamleader.as_mut_ptr(), g);
    if leader < 0 {
        return qfalse as c_int;
    }
    if g.ai.botstates[leader as usize].is_null() || (*g.ai.botstates[leader as usize]).inuse == 0 {
        return qfalse as c_int;
    }
    qtrue as c_int
}

/*
==============
AngleDifference
==============
*/
pub unsafe extern "C-unwind" fn AngleDifference(ang1: f32, ang2: f32) -> f32 {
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
pub unsafe extern "C-unwind" fn BotChangeViewAngle(mut angle: f32, mut ideal_angle: f32, speed: f32) -> f32 {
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
pub unsafe extern "C-unwind" fn BotChangeViewAngles(bs: *mut bot_state_t, thinktime: f32) {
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
    trap_EA_View((*bs).client, &(*bs).viewangles);
}

/*
==============
BotInputToUserCommand
==============
*/
pub unsafe extern "C-unwind" fn BotInputToUserCommand(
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
pub unsafe extern "C-unwind" fn BotUpdateInput(bs: *mut bot_state_t, time: c_int, elapsed_time: c_int) {
    let mut bi: bot_input_t = core::mem::zeroed();

    //add the delta angles to the bot's current view angles
    for j in 0..3usize {
        (*bs).viewangles[j] = AngleMod(((*bs).viewangles[j] as f64 + SHORT2ANGLE((*bs).cur_ps.delta_angles[j])) as f32);
    }
    //change the bot view angles
    BotChangeViewAngles(bs, elapsed_time as f32 / 1000.0);
    //retrieve the bot input
    trap_EA_GetInput((*bs).client, time as f32 / 1000.0, &mut bi);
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
        (*bs).viewangles[j] = AngleMod(((*bs).viewangles[j] as f64 - SHORT2ANGLE((*bs).cur_ps.delta_angles[j])) as f32);
    }
}

/*
==============
BotAIRegularUpdate
==============
*/
pub unsafe fn BotAIRegularUpdate(g: &mut Game) {
    if g.ai.regularupdate_time < FloatTime(g) {
        trap_BotUpdateEntityItems();
        g.ai.regularupdate_time = (FloatTime(g) as f64 + 0.3) as f32;
    }
}

/*
==============
RemoveColorEscapeSequences
==============
*/
pub unsafe extern "C-unwind" fn RemoveColorEscapeSequences(text: *mut c_char) {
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
pub unsafe fn BotAI(client: c_int, thinktime: f32, g: &mut Game) -> c_int {
    let bs: *mut bot_state_t;
    let mut buf = [0 as c_char; 1024];
    let mut args: *mut c_char;

    trap_EA_ResetInput(client);
    //
    bs = g.ai.botstates[client as usize];
    if bs.is_null() || (*bs).inuse == 0 {
        botai_print!(PRT_FATAL, c!("BotAI: client %d is not setup\n") as *mut c_char, client);
        return qfalse as c_int;
    }

    //retrieve the current client state
    BotAI_GetClientState(client, &mut (*bs).cur_ps);

    //retrieve any waiting server commands
    while trap_BotGetServerCommand(client, &mut buf) != 0 {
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
            trap_BotQueueConsoleMessage((*bs).cs, CMS_NORMAL, cs(args));
        } else if Q_stricmp(buf.as_ptr(), c!("chat")) == 0 {
            //remove first and last quote from the chat message
            strip_quotes(args);
            trap_BotQueueConsoleMessage((*bs).cs, CMS_CHAT, cs(args));
        } else if Q_stricmp(buf.as_ptr(), c!("tchat")) == 0 {
            //remove first and last quote from the chat message
            strip_quotes(args);
            trap_BotQueueConsoleMessage((*bs).cs, CMS_CHAT, cs(args));
        } else if cfg!(missionpack) && Q_stricmp(buf.as_ptr(), c!("vchat")) == 0 {
            #[cfg(missionpack)]
            BotVoiceChatCommand(bs, SAY_ALL, args, g);
        } else if cfg!(missionpack) && Q_stricmp(buf.as_ptr(), c!("vtchat")) == 0 {
            #[cfg(missionpack)]
            BotVoiceChatCommand(bs, SAY_TEAM, args, g);
        } else if cfg!(missionpack) && Q_stricmp(buf.as_ptr(), c!("vtell")) == 0 {
            #[cfg(missionpack)]
            BotVoiceChatCommand(bs, SAY_TELL, args, g);
        } else if Q_stricmp(buf.as_ptr(), c!("scores")) == 0 {
            /*FIXME: parse scores?*/
        } else if Q_stricmp(buf.as_ptr(), c!("clientLevelShot")) == 0 {
            /*ignore*/
        }
    }
    //add the delta angles to the bot's current view angles
    for j in 0..3usize {
        (*bs).viewangles[j] = AngleMod(((*bs).viewangles[j] as f64 + SHORT2ANGLE((*bs).cur_ps.delta_angles[j])) as f32);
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
    BotDeathmatchAI(bs, thinktime, g);
    //set the weapon selection every AI frame
    trap_EA_SelectWeapon((*bs).client, (*bs).weaponnum);
    //subtract the delta angles
    for j in 0..3usize {
        (*bs).viewangles[j] = AngleMod(((*bs).viewangles[j] as f64 - SHORT2ANGLE((*bs).cur_ps.delta_angles[j])) as f32);
    }
    //everything was ok
    qtrue as c_int
}

/*
==================
BotScheduleBotThink
==================
*/
pub unsafe fn BotScheduleBotThink(g: &mut Game) {
    let mut botnum: c_int;

    botnum = 0;

    for i in 0..MAX_CLIENTS as usize {
        if g.ai.botstates[i].is_null() || (*g.ai.botstates[i]).inuse == 0 {
            continue;
        }
        //initialize the bot think residual time
        (*g.ai.botstates[i]).botthink_residual = bot_thinktime.integer.wrapping_mul(botnum) / g.ai.numbots;
        botnum += 1;
    }
}

/*
==============
BotWriteSessionData
==============
*/
pub unsafe extern "C-unwind" fn BotWriteSessionData(bs: *mut bot_state_t) {
    let s: *const c_char;
    let var: *const c_char;

    s = va!(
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

    var = va!(c!("botsession%i"), (*bs).client);

    trap_Cvar_Set(cs(var), cs(s));
}

/*
==============
BotReadSessionData
==============
*/
pub unsafe extern "C-unwind" fn BotReadSessionData(bs: *mut bot_state_t) {
    let mut s = [0 as c_char; MAX_STRING_CHARS as usize];
    let var: *const c_char;

    var = va!(c!("botsession%i"), (*bs).client);
    trap_Cvar_VariableStringBuffer(cs(var), &mut s);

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
pub unsafe fn BotAISetupClient(client: c_int, settings: *mut bot_settings_s, restart: qboolean, g: &mut Game) -> c_int {
    let mut filename = [0 as c_char; MAX_PATH];
    let mut name = [0 as c_char; MAX_PATH];
    let mut gender = [0 as c_char; MAX_PATH];
    let bs: *mut bot_state_t;
    let mut errnum: c_int;

    if g.ai.botstates[client as usize].is_null() {
        g.ai.botstates[client as usize] = G_Alloc(size_of::<bot_state_t>() as c_int, g) as *mut bot_state_t;
    }
    bs = g.ai.botstates[client as usize];

    if !bs.is_null() && (*bs).inuse != 0 {
        botai_print!(PRT_FATAL, c!("BotAISetupClient: client %d already setup\n") as *mut c_char, client);
        return qfalse as c_int;
    }

    if trap_AAS_Initialized() == 0 {
        botai_print!(PRT_FATAL, c!("AAS not initialized\n") as *mut c_char);
        return qfalse as c_int;
    }

    //load the bot character
    (*bs).character = trap_BotLoadCharacter(cs((*settings).characterfile.as_mut_ptr()), (*settings).skill);
    if (*bs).character == 0 {
        botai_print!(
            PRT_FATAL,
            c!("couldn't load skill %f from %s\n") as *mut c_char,
            (*settings).skill as f64,
            (*settings).characterfile.as_ptr(),
        );
        return qfalse as c_int;
    }
    //copy the settings
    (*bs).settings = *settings;
    //allocate a goal state
    (*bs).gs = trap_BotAllocGoalState(client);
    //load the item weights
    trap_Characteristic_String((*bs).character, CHARACTERISTIC_ITEMWEIGHTS, &mut filename);
    errnum = trap_BotLoadItemWeights((*bs).gs, cs(filename.as_mut_ptr()));
    if errnum != BLERR_NOERROR {
        trap_BotFreeGoalState((*bs).gs);
        return qfalse as c_int;
    }
    //allocate a weapon state
    (*bs).ws = trap_BotAllocWeaponState();
    //load the weapon weights
    trap_Characteristic_String((*bs).character, CHARACTERISTIC_WEAPONWEIGHTS, &mut filename);
    errnum = trap_BotLoadWeaponWeights((*bs).ws, cs(filename.as_mut_ptr()));
    if errnum != BLERR_NOERROR {
        trap_BotFreeGoalState((*bs).gs);
        trap_BotFreeWeaponState((*bs).ws);
        return qfalse as c_int;
    }
    //allocate a chat state
    (*bs).cs = trap_BotAllocChatState();
    //load the chat file
    trap_Characteristic_String((*bs).character, CHARACTERISTIC_CHAT_FILE, &mut filename);
    trap_Characteristic_String((*bs).character, CHARACTERISTIC_CHAT_NAME, &mut name);
    errnum = trap_BotLoadChatFile((*bs).cs, cs(filename.as_mut_ptr()), cs(name.as_mut_ptr()));
    if errnum != BLERR_NOERROR {
        trap_BotFreeChatState((*bs).cs);
        trap_BotFreeGoalState((*bs).gs);
        trap_BotFreeWeaponState((*bs).ws);
        return qfalse as c_int;
    }
    //get the gender characteristic
    trap_Characteristic_String((*bs).character, CHARACTERISTIC_GENDER, &mut gender);
    //set the chat gender
    if gender[0] == b'f' as c_char || gender[0] == b'F' as c_char {
        trap_BotSetChatGender((*bs).cs, CHAT_GENDERFEMALE);
    } else if gender[0] == b'm' as c_char || gender[0] == b'M' as c_char {
        trap_BotSetChatGender((*bs).cs, CHAT_GENDERMALE);
    } else {
        trap_BotSetChatGender((*bs).cs, CHAT_GENDERLESS);
    }

    (*bs).inuse = qtrue as c_int;
    (*bs).client = client;
    (*bs).entitynum = client;
    (*bs).setupcount = 4;
    (*bs).entergame_time = FloatTime(g);
    (*bs).ms = trap_BotAllocMoveState();
    (*bs).walker = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_WALKER, 0.0, 1.0);
    g.ai.numbots += 1;

    if trap_Cvar_VariableIntegerValue(c"bot_testichat") != 0 {
        trap_BotLibVarSet(c"bot_testichat", c"1");
        BotChatTest(bs, g);
    }
    //NOTE: reschedule the bot thinking
    BotScheduleBotThink(g);
    //if interbreeding start with a mutation
    if g.ai.bot_interbreed != 0 {
        trap_BotMutateGoalFuzzyLogic((*bs).gs, 1.0);
    }
    // if we kept the bot client
    if restart != 0 {
        BotReadSessionData(bs);
    }
    //bot has been setup succesfully
    qtrue as c_int
}

/*
==============
BotAIShutdownClient
==============
*/
pub unsafe fn BotAIShutdownClient(client: c_int, restart: qboolean, g: &mut Game) -> c_int {
    let bs: *mut bot_state_t;

    bs = g.ai.botstates[client as usize];
    if bs.is_null() || (*bs).inuse == 0 {
        //BotAI_Print(PRT_ERROR, "BotAIShutdownClient: client %d already shutdown\n", client);
        return qfalse as c_int;
    }

    if restart != 0 {
        BotWriteSessionData(bs);
    }

    if BotChat_ExitGame(bs, g) != 0 {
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
    BotFreeWaypoints((*bs).checkpoints, g);
    BotFreeWaypoints((*bs).patrolpoints, g);
    //clear activate goal stack
    BotClearActivateGoalStack(bs, g);
    //clear the bot state
    memset(bs as *mut c_void, 0, size_of::<bot_state_t>());
    //set the inuse flag to qfalse
    (*bs).inuse = qfalse as c_int;
    //there's one bot less
    g.ai.numbots -= 1;
    //everything went ok
    qtrue as c_int
}

/*
==============
BotResetState

called when a bot enters the intermission or observer mode and
when the level is changed
==============
*/
pub unsafe fn BotResetState(bs: *mut bot_state_t, g: &mut Game) {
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
    BotFreeWaypoints((*bs).checkpoints, g);
    BotFreeWaypoints((*bs).patrolpoints, g);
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
pub unsafe fn BotAILoadMap(restart: c_int, g: &mut Game) -> c_int {
    let mut mapname: vmCvar_t = core::mem::zeroed();

    if restart == 0 {
        trap_Cvar_Register(Some(&mut mapname), c"mapname", c"", CVAR_SERVERINFO | CVAR_ROM);
        trap_BotLibLoadMap(cs(mapname.string.as_ptr()));
    }

    for i in 0..MAX_CLIENTS as usize {
        if !g.ai.botstates[i].is_null() && (*g.ai.botstates[i]).inuse != 0 {
            BotResetState(g.ai.botstates[i], g);
            (*g.ai.botstates[i]).setupcount = 4;
        }
    }

    BotSetupDeathmatchAI(g);

    qtrue as c_int
}

/*
==================
BotAIStartFrame
==================
*/
pub unsafe fn BotAIStartFrame(time: c_int, g: &mut Game) -> c_int {
    let mut ent: *mut gentity_t;
    let mut state: bot_entitystate_t = core::mem::zeroed();
    let elapsed_time: c_int;
    let thinktime: c_int;

    G_CheckBotSpawn(g);

    trap_Cvar_Update(&mut bot_rocketjump);
    trap_Cvar_Update(&mut bot_grapple);
    trap_Cvar_Update(&mut bot_fastchat);
    trap_Cvar_Update(&mut bot_nochat);
    trap_Cvar_Update(&mut bot_testrchat);
    trap_Cvar_Update(&mut bot_thinktime);
    trap_Cvar_Update(&mut bot_memorydump);
    trap_Cvar_Update(&mut bot_saveroutingcache);
    trap_Cvar_Update(&mut bot_pause);
    trap_Cvar_Update(&mut bot_report);

    if bot_report.integer != 0 {
        //		BotTeamplayReport();
        //		trap_Cvar_Set("bot_report", "0");
        BotUpdateInfoConfigStrings(g);
    }

    if bot_pause.integer != 0 {
        // execute bot user commands every frame
        for i in 0..MAX_CLIENTS as usize {
            if g.ai.botstates[i].is_null() || (*g.ai.botstates[i]).inuse == 0 {
                continue;
            }
            if (*g_entities[i].client).pers.connected != CON_CONNECTED {
                continue;
            }
            (*g.ai.botstates[i]).lastucmd.forwardmove = 0;
            (*g.ai.botstates[i]).lastucmd.rightmove = 0;
            (*g.ai.botstates[i]).lastucmd.upmove = 0;
            (*g.ai.botstates[i]).lastucmd.buttons = 0;
            (*g.ai.botstates[i]).lastucmd.serverTime = time;
            trap_BotUserCommand((*g.ai.botstates[i]).client, &(*g.ai.botstates[i]).lastucmd, g);
        }
        return qtrue as c_int;
    }

    if bot_memorydump.integer != 0 {
        trap_BotLibVarSet(c"memorydump", c"1");
        trap_Cvar_Set(c"bot_memorydump", c"0");
    }
    if bot_saveroutingcache.integer != 0 {
        trap_BotLibVarSet(c"saveroutingcache", c"1");
        trap_Cvar_Set(c"bot_saveroutingcache", c"0");
    }
    //check if bot interbreeding is activated
    BotInterbreeding(g);
    //cap the bot think time
    if bot_thinktime.integer > 200 {
        trap_Cvar_Set(c"bot_thinktime", c"200");
    }
    //if the bot think time changed we should reschedule the bots
    if bot_thinktime.integer != g.ai.BotAIStartFrame_lastbotthink_time {
        g.ai.BotAIStartFrame_lastbotthink_time = bot_thinktime.integer;
        BotScheduleBotThink(g);
    }

    elapsed_time = time.wrapping_sub(g.ai.BotAIStartFrame_local_time);
    g.ai.BotAIStartFrame_local_time = time;

    g.ai.BotAIStartFrame_botlib_residual = g.ai.BotAIStartFrame_botlib_residual.wrapping_add(elapsed_time);

    if elapsed_time > bot_thinktime.integer {
        thinktime = elapsed_time;
    } else {
        thinktime = bot_thinktime.integer;
    }

    // update the bot library
    if g.ai.BotAIStartFrame_botlib_residual >= thinktime {
        g.ai.BotAIStartFrame_botlib_residual = g.ai.BotAIStartFrame_botlib_residual.wrapping_sub(thinktime);

        trap_BotLibStartFrame(time as f32 / 1000.0);

        if trap_AAS_Initialized() == 0 {
            return qfalse as c_int;
        }

        //update entities in the botlib
        for i in 0..MAX_GENTITIES {
            ent = addr_of_mut!(g_entities[i as usize]);
            if (*ent).inuse == 0 {
                trap_BotLibUpdateEntity(i, None);
                continue;
            }
            if (*ent).r.linked == 0 {
                trap_BotLibUpdateEntity(i, None);
                continue;
            }
            if (*ent).r.svFlags & SVF_NOCLIENT != 0 {
                trap_BotLibUpdateEntity(i, None);
                continue;
            }
            // do not update missiles
            if (*ent).s.eType == ET_MISSILE && (*ent).s.weapon != WP_GRAPPLING_HOOK {
                trap_BotLibUpdateEntity(i, None);
                continue;
            }
            // do not update event only entities
            if (*ent).s.eType > ET_EVENTS {
                trap_BotLibUpdateEntity(i, None);
                continue;
            }
            #[cfg(missionpack)]
            {
                // never link prox mine triggers
                if (*ent).r.contents == CONTENTS_TRIGGER {
                    if (*ent).touch.map(|f| f as *const () as usize)
                        == Some(ProximityMine_Trigger as *const () as usize)
                    {
                        trap_BotLibUpdateEntity(i, None);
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
                state.solid = SOLID_BSP as c_int;
            } else {
                state.solid = SOLID_BBOX as c_int;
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
            trap_BotLibUpdateEntity(i, Some(&state));
        }

        BotAIRegularUpdate(g);
    }

    g.ai.floattime = trap_AAS_Time();

    // execute scheduled bot AI
    for i in 0..MAX_CLIENTS as usize {
        if g.ai.botstates[i].is_null() || (*g.ai.botstates[i]).inuse == 0 {
            continue;
        }
        //
        (*g.ai.botstates[i]).botthink_residual = (*g.ai.botstates[i]).botthink_residual.wrapping_add(elapsed_time);
        //
        if (*g.ai.botstates[i]).botthink_residual >= thinktime {
            (*g.ai.botstates[i]).botthink_residual = (*g.ai.botstates[i]).botthink_residual.wrapping_sub(thinktime);

            if trap_AAS_Initialized() == 0 {
                return qfalse as c_int;
            }

            if (*g_entities[i].client).pers.connected == CON_CONNECTED {
                BotAI(i as c_int, thinktime as f32 / 1000.0, g);
            }
        }
    }

    // execute bot user commands every frame
    for i in 0..MAX_CLIENTS as usize {
        if g.ai.botstates[i].is_null() || (*g.ai.botstates[i]).inuse == 0 {
            continue;
        }
        if (*g_entities[i].client).pers.connected != CON_CONNECTED {
            continue;
        }

        BotUpdateInput(g.ai.botstates[i], time, elapsed_time);
        trap_BotUserCommand((*g.ai.botstates[i]).client, &(*g.ai.botstates[i]).lastucmd, g);
    }

    qtrue as c_int
}

/*
==============
BotInitLibrary
==============
*/
pub unsafe extern "C-unwind" fn BotInitLibrary() -> c_int {
    let mut buf = [0 as c_char; 144];
    let size = buf.len() as c_int;
    let b = buf.as_mut_ptr();

    //set the maxclients and maxentities library variables before calling BotSetupLibrary
    trap_Cvar_VariableStringBuffer(c"sv_maxclients", buf_mut(b, size));
    if strlen(b) == 0 {
        strcpy(b, c!("8"));
    }
    trap_BotLibVarSet(c"maxclients", cs(b));
    com_sprintf!(b, size, c!("%d"), MAX_GENTITIES);
    trap_BotLibVarSet(c"maxentities", cs(b));
    //bsp checksum
    trap_Cvar_VariableStringBuffer(c"sv_mapChecksum", buf_mut(b, size));
    if strlen(b) != 0 {
        trap_BotLibVarSet(c"sv_mapChecksum", cs(b));
    }
    //maximum number of aas links
    trap_Cvar_VariableStringBuffer(c"max_aaslinks", buf_mut(b, size));
    if strlen(b) != 0 {
        trap_BotLibVarSet(c"max_aaslinks", cs(b));
    }
    //maximum number of items in a level
    trap_Cvar_VariableStringBuffer(c"max_levelitems", buf_mut(b, size));
    if strlen(b) != 0 {
        trap_BotLibVarSet(c"max_levelitems", cs(b));
    }
    //game type
    trap_Cvar_VariableStringBuffer(c"g_gametype", buf_mut(b, size));
    if strlen(b) == 0 {
        strcpy(b, c!("0"));
    }
    trap_BotLibVarSet(c"g_gametype", cs(b));
    //bot developer mode and log file
    trap_BotLibVarSet(c"bot_developer", cs(bot_developer.string.as_mut_ptr()));
    trap_BotLibVarSet(c"log", cs(b));
    //no chatting
    trap_Cvar_VariableStringBuffer(c"bot_nochat", buf_mut(b, size));
    if strlen(b) != 0 {
        trap_BotLibVarSet(c"nochat", c"0");
    }
    //visualize jump pads
    trap_Cvar_VariableStringBuffer(c"bot_visualizejumppads", buf_mut(b, size));
    if strlen(b) != 0 {
        trap_BotLibVarSet(c"bot_visualizejumppads", cs(b));
    }
    //forced clustering calculations
    trap_Cvar_VariableStringBuffer(c"bot_forceclustering", buf_mut(b, size));
    if strlen(b) != 0 {
        trap_BotLibVarSet(c"forceclustering", cs(b));
    }
    //forced reachability calculations
    trap_Cvar_VariableStringBuffer(c"bot_forcereachability", buf_mut(b, size));
    if strlen(b) != 0 {
        trap_BotLibVarSet(c"forcereachability", cs(b));
    }
    //force writing of AAS to file
    trap_Cvar_VariableStringBuffer(c"bot_forcewrite", buf_mut(b, size));
    if strlen(b) != 0 {
        trap_BotLibVarSet(c"forcewrite", cs(b));
    }
    //no AAS optimization
    trap_Cvar_VariableStringBuffer(c"bot_aasoptimize", buf_mut(b, size));
    if strlen(b) != 0 {
        trap_BotLibVarSet(c"aasoptimize", cs(b));
    }
    //
    trap_Cvar_VariableStringBuffer(c"bot_saveroutingcache", buf_mut(b, size));
    if strlen(b) != 0 {
        trap_BotLibVarSet(c"saveroutingcache", cs(b));
    }
    //reload instead of cache bot character files
    trap_Cvar_VariableStringBuffer(c"bot_reloadcharacters", buf_mut(b, size));
    if strlen(b) == 0 {
        strcpy(b, c!("0"));
    }
    trap_BotLibVarSet(c"bot_reloadcharacters", cs(b));
    //base directory
    trap_Cvar_VariableStringBuffer(c"fs_basepath", buf_mut(b, size));
    if strlen(b) != 0 {
        trap_BotLibVarSet(c"basedir", cs(b));
    }
    //game directory
    trap_Cvar_VariableStringBuffer(c"fs_game", buf_mut(b, size));
    if strlen(b) != 0 {
        trap_BotLibVarSet(c"gamedir", cs(b));
    }
    //cd directory
    trap_Cvar_VariableStringBuffer(c"fs_cdpath", buf_mut(b, size));
    if strlen(b) != 0 {
        trap_BotLibVarSet(c"cddir", cs(b));
    }
    //
    #[cfg(missionpack)]
    trap_BotLibDefine(c"MISSIONPACK");
    //setup the bot library
    trap_BotLibSetup()
}

/*
==============
BotAISetup
==============
*/
pub unsafe fn BotAISetup(restart: c_int, g: &mut Game) -> c_int {
    let errnum: c_int;

    trap_Cvar_Register(Some(&mut bot_thinktime), c"bot_thinktime", c"100", CVAR_CHEAT);
    trap_Cvar_Register(Some(&mut bot_memorydump), c"bot_memorydump", c"0", CVAR_CHEAT);
    trap_Cvar_Register(Some(&mut bot_saveroutingcache), c"bot_saveroutingcache", c"0", CVAR_CHEAT);
    trap_Cvar_Register(Some(&mut bot_pause), c"bot_pause", c"0", CVAR_CHEAT);
    trap_Cvar_Register(Some(&mut bot_report), c"bot_report", c"0", CVAR_CHEAT);
    trap_Cvar_Register(Some(&mut bot_testsolid), c"bot_testsolid", c"0", CVAR_CHEAT);
    trap_Cvar_Register(Some(&mut bot_testclusters), c"bot_testclusters", c"0", CVAR_CHEAT);
    trap_Cvar_Register(Some(&mut bot_developer), c"bot_developer", c"0", CVAR_CHEAT);
    trap_Cvar_Register(Some(&mut bot_interbreedchar), c"bot_interbreedchar", c"", 0);
    trap_Cvar_Register(Some(&mut bot_interbreedbots), c"bot_interbreedbots", c"10", 0);
    trap_Cvar_Register(Some(&mut bot_interbreedcycle), c"bot_interbreedcycle", c"20", 0);
    trap_Cvar_Register(Some(&mut bot_interbreedwrite), c"bot_interbreedwrite", c"", 0);

    //if the game is restarted for a tournament
    if restart != 0 {
        return qtrue as c_int;
    }

    //initialize the bot states
    g.ai.botstates = [null_mut(); MAX_CLIENTS as usize];

    errnum = BotInitLibrary();
    if errnum != BLERR_NOERROR {
        return qfalse as c_int;
    }
    qtrue as c_int
}

/*
==============
BotAIShutdown
==============
*/
pub unsafe fn BotAIShutdown(restart: c_int, g: &mut Game) -> c_int {
    //if the game is restarted for a tournament
    if restart != 0 {
        //shutdown all the bots in the botlib
        for i in 0..MAX_CLIENTS as usize {
            if !g.ai.botstates[i].is_null() && (*g.ai.botstates[i]).inuse != 0 {
                BotAIShutdownClient((*g.ai.botstates[i]).client, restart as qboolean, g);
            }
        }
        //don't shutdown the bot library
    } else {
        trap_BotLibShutdown();
    }
    qtrue as c_int
}

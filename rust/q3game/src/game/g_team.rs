//! g_team.c: team play: the team names and colours, team scores, the CTF
//! flags (status configstring, pickup, return, capture and their sounds),
//! the bonuses for fragging, defending and assisting, the team spawn
//! points, target_location lookups and the team overlay (tinfo) messages.
//! Under MISSIONPACK also One Flag CTF and the obelisks of Overload and
//! Harvester.
//!
//! Found in the C:
//! - PrintMsg formats with vsprintf into a 1024-byte buffer and only then
//!   checks the length: a message of 1024 characters or more has already
//!   run over the buffer (by one byte at exactly 1024, then G_Error above
//!   it). Here it is formatted with vsnprintf: exactly 1024 characters
//!   are cut to 1023, longer ones G_Error as in the C without the overrun.
//! - Team_SetFlagStatus indexes ctfFlagStatusRemap / oneFlagStatusRemap
//!   with the stored statuses. Team_InitGame sets both CTF statuses to -1
//!   ("invalid to force update") and then sets red alone, so the first
//!   call reads the blue entry at -1: flagStatus_t is an unsigned enum to
//!   GCC, so on x86-64 that is the table plus 4294967295, and the C
//!   module crashes (SIGSEGV) in Team_InitGame on every CTF map (a QVM or
//!   a 32-bit build reads the byte before the table). Here a status
//!   outside the table gives 0, so the first CS_FLAGSTATUS is "0", then
//!   "00" from the second call, as soon as the blue status is set.
//! - ObeliskRegen and ObeliskPain divide by g_obeliskHealth: with the
//!   cvar at 0 the C faults (SIGFPE). Here that is a G_Error.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

q3zero::zeroable! {
#[repr(C)]
#[derive(Copy, Clone)]
pub struct teamgame_s {
    pub last_flag_capture: f32,
    pub last_capture_team: c_int,
    /// CTF
    pub redStatus: flagStatus_t,
    /// CTF
    pub blueStatus: flagStatus_t,
    /// One Flag CTF
    pub flagStatus: flagStatus_t,
    pub redTakenTime: c_int,
    pub blueTakenTime: c_int,
    pub redObeliskAttackedTime: c_int,
    pub blueObeliskAttackedTime: c_int,
}
}
pub type teamgame_t = teamgame_s;

// The C's message formats `"%s" S_COLOR_WHITE " ..."` are written below
// with S_COLOR_WHITE spelled out: "%s^7 ...".

pub fn Team_InitGame(g: &mut Game) {
    g.teamgame = q3zero::zeroed();

    match g.cv.g_gametype.integer {
        GT_CTF => {
            g.teamgame.blueStatus = -1i32 as flagStatus_t; // Invalid to force update
            g.teamgame.redStatus = g.teamgame.blueStatus;
            Team_SetFlagStatus(TEAM_RED as c_int, FLAG_ATBASE, g);
            Team_SetFlagStatus(TEAM_BLUE as c_int, FLAG_ATBASE, g);
        }
        #[cfg(missionpack)]
        GT_1FCTF => {
            g.teamgame.flagStatus = -1i32 as flagStatus_t; // Invalid to force update
            Team_SetFlagStatus(TEAM_FREE as c_int, FLAG_ATBASE, g);
        }
        _ => {}
    }
}

pub fn OtherTeam(team: c_int) -> c_int {
    if team == TEAM_RED as c_int {
        return TEAM_BLUE as c_int;
    } else if team == TEAM_BLUE as c_int {
        return TEAM_RED as c_int;
    }
    team
}

pub fn TeamName(team: c_int) -> &'static CStr {
    if team == TEAM_RED as c_int {
        return c"RED";
    } else if team == TEAM_BLUE as c_int {
        return c"BLUE";
    } else if team == TEAM_SPECTATOR as c_int {
        return c"SPECTATOR";
    }
    c"FREE"
}

// NULL for everyone
/// PrintMsg (print_msg!; a C variadic): `text` is what it formatted
pub fn PrintMsg(ent: Option<EntNum>, text: &CStr) {
    let mut msg = [0 as c_char; 1024];

    // the C's vsprintf runs over msg before this check (see the module doc)
    if text.to_bytes().len() > msg.len() {
        g_error!(c"PrintMsg overrun");
    }
    Q_strncpyz(&mut msg, text);

    // double quotes are bad
    for c in msg.iter_mut() {
        if *c == b'"' as c_char {
            *c = b'\'' as c_char;
        }
    }

    trap_SendServerCommand(ent.map_or(-1, |e| e as c_int), &va!(c"print \"%s\"", msg));
}

/*
==============
AddTeamScore

 used for gametype > GT_TEAM
 for gametype GT_TEAM the level.teamScores is updated in AddScore in g_combat.c
==============
*/
pub fn AddTeamScore(origin: &vec3_t, team: c_int, score: c_int, g: &mut Game) {
    let te = G_TempEntity(origin, EV_GLOBAL_TEAM_SOUND as c_int, g);
    g.ents[te].r.svFlags |= SVF_BROADCAST;

    let red = g.level.teamScores[TEAM_RED as usize];
    let blue = g.level.teamScores[TEAM_BLUE as usize];
    if team == TEAM_RED as c_int {
        if red.wrapping_add(score) == blue {
            //teams are tied sound
            g.ents[te].s.eventParm = GTS_TEAMS_ARE_TIED as c_int;
        } else if red <= blue && red.wrapping_add(score) > blue {
            // red took the lead sound
            g.ents[te].s.eventParm = GTS_REDTEAM_TOOK_LEAD as c_int;
        } else {
            // red scored sound
            g.ents[te].s.eventParm = GTS_REDTEAM_SCORED as c_int;
        }
    } else if blue.wrapping_add(score) == red {
        //teams are tied sound
        g.ents[te].s.eventParm = GTS_TEAMS_ARE_TIED as c_int;
    } else if blue <= red && blue.wrapping_add(score) > red {
        // blue took the lead sound
        g.ents[te].s.eventParm = GTS_BLUETEAM_TOOK_LEAD as c_int;
    } else {
        // blue scored sound
        g.ents[te].s.eventParm = GTS_BLUETEAM_SCORED as c_int;
    }
    let s = &mut g.level.teamScores[team as usize];
    *s = s.wrapping_add(score);
}

/*
==============
OnSameTeam
==============
*/
pub fn OnSameTeam(ent1: EntNum, ent2: EntNum, g: &Game) -> qboolean {
    let (Some(c1), Some(c2)) = (g.ents[ent1].client.get(), g.ents[ent2].client.get()) else {
        return qfalse;
    };

    if g.cv.g_gametype.integer < GT_TEAM as c_int {
        return qfalse;
    }

    if g.clients[c1].sess.sessionTeam == g.clients[c2].sess.sessionTeam {
        return qtrue;
    }

    qfalse
}

static ctfFlagStatusRemap: [c_char; 5] =
    [b'0' as c_char, b'1' as c_char, b'*' as c_char, b'*' as c_char, b'2' as c_char];
static oneFlagStatusRemap: [c_char; 5] =
    [b'0' as c_char, b'1' as c_char, b'2' as c_char, b'3' as c_char, b'4' as c_char];

/// `table[status]`. A status outside the table (the -1 Team_InitGame
/// stores, see the module doc) reads outside it in the C; here it gives
/// 0, which ends the configstring there.
fn flag_status_char(table: &[c_char; 5], status: flagStatus_t) -> c_char {
    match table.get(status as u32 as usize) {
        Some(&c) => c,
        None => 0,
    }
}

pub fn Team_SetFlagStatus(team: c_int, status: flagStatus_t, g: &mut Game) {
    let mut modified: qboolean = qfalse;

    match team {
        TEAM_RED => {
            // CTF
            if g.teamgame.redStatus != status {
                g.teamgame.redStatus = status;
                modified = qtrue;
            }
        }

        TEAM_BLUE => {
            // CTF
            if g.teamgame.blueStatus != status {
                g.teamgame.blueStatus = status;
                modified = qtrue;
            }
        }

        TEAM_FREE => {
            // One Flag CTF
            if g.teamgame.flagStatus != status {
                g.teamgame.flagStatus = status;
                modified = qtrue;
            }
        }
        _ => {}
    }

    if modified != 0 {
        let mut st = [0 as c_char; 4];

        if g.cv.g_gametype.integer == GT_CTF as c_int {
            st[0] = flag_status_char(&ctfFlagStatusRemap, g.teamgame.redStatus);
            st[1] = flag_status_char(&ctfFlagStatusRemap, g.teamgame.blueStatus);
            st[2] = 0;
        } else {
            // GT_1FCTF
            st[0] = flag_status_char(&oneFlagStatusRemap, g.teamgame.flagStatus);
            st[1] = 0;
        }

        trap_SetConfigstring(CS_FLAGSTATUS, cstr(&st).as_c_str());
    }
}

pub fn Team_CheckDroppedItem(dropped: EntNum, g: &mut Game) {
    let giTag = bg_itemlist[g.ents[dropped].item.n()].giTag;
    if giTag == PW_REDFLAG as c_int {
        Team_SetFlagStatus(TEAM_RED as c_int, FLAG_DROPPED, g);
    } else if giTag == PW_BLUEFLAG as c_int {
        Team_SetFlagStatus(TEAM_BLUE as c_int, FLAG_DROPPED, g);
    } else if giTag == PW_NEUTRALFLAG as c_int {
        Team_SetFlagStatus(TEAM_FREE as c_int, FLAG_DROPPED, g);
    }
}

/*
================
Team_ForceGesture
================
*/
pub fn Team_ForceGesture(team: c_int, g: &mut Game) {
    let mut i: c_int = 0;
    while i < MAX_CLIENTS {
        let ent = i as usize;
        i += 1;
        if g.ents[ent].inuse == 0 {
            continue;
        }
        let Some(client) = g.ents[ent].client.get() else {
            continue;
        };
        if g.clients[client].sess.sessionTeam != team {
            continue;
        }
        //
        g.ents[ent].flags |= FL_FORCE_GESTURE;
    }
}

/// The award bits a new award sprite replaces.
const EF_AWARDS: c_int =
    EF_AWARD_IMPRESSIVE | EF_AWARD_EXCELLENT | EF_AWARD_GAUNTLET | EF_AWARD_ASSIST | EF_AWARD_DEFEND | EF_AWARD_CAP;

/// The sprite over the player's head for a defense award
fn defend_award(acl: usize, g: &mut Game) {
    let time = g.level.time;
    let cl = &mut g.clients[acl];
    let p = &mut cl.ps.persistant[PERS_DEFEND_COUNT as usize];
    *p = p.wrapping_add(1);
    // add the sprite over the player's head
    cl.ps.eFlags &= !EF_AWARDS;
    cl.ps.eFlags |= EF_AWARD_DEFEND;
    cl.rewardTime = time.wrapping_add(REWARD_SPRITE_TIME);
}

/*
================
Team_FragBonuses

Calculate the bonuses for flag defense, flag carrier defense, etc.
Note that bonuses are not cumulative.  You get one, they are in importance
order.
================
*/
pub fn Team_FragBonuses(targ: EntNum, _inflictor: EntNum, attacker: EntNum, g: &mut Game) {
    let mut i: c_int;
    let flag_pw: c_int;
    let mut enemy_flag_pw: c_int;
    #[cfg_attr(not(missionpack), allow(unused_mut))]
    let mut tokens: c_int;
    let mut carrier: Option<EntNum> = None;
    let c: &CStr;
    let mut v1: vec3_t = [0.0; 3];
    let mut v2: vec3_t = [0.0; 3];
    let team: c_int;

    // no bonus for fragging yourself or team mates
    let (Some(tcl), Some(acl)) = (g.ents[targ].client.get(), g.ents[attacker].client.get()) else {
        return;
    };
    if targ == attacker || OnSameTeam(targ, attacker, g) != 0 {
        return;
    }

    team = g.clients[tcl].sess.sessionTeam;
    let otherteam = OtherTeam(g.clients[tcl].sess.sessionTeam);
    if otherteam < 0 {
        return; // whoever died isn't on a team
    }

    // same team, if the flag at base, check to he has the enemy flag
    if team == TEAM_RED as c_int {
        flag_pw = PW_REDFLAG as c_int;
        enemy_flag_pw = PW_BLUEFLAG as c_int;
    } else {
        flag_pw = PW_BLUEFLAG as c_int;
        enemy_flag_pw = PW_REDFLAG as c_int;
    }

    if g.cv.g_gametype.integer == GT_1FCTF as c_int {
        enemy_flag_pw = PW_NEUTRALFLAG as c_int;
    }

    let targ_origin = g.ents[targ].r.currentOrigin;

    // did the attacker frag the flag carrier?
    tokens = 0;
    #[cfg(missionpack)]
    if g.cv.g_gametype.integer == GT_HARVESTER as c_int {
        tokens = g.clients[tcl].ps.generic1;
    }
    if g.clients[tcl].ps.powerups[enemy_flag_pw as usize] != 0 {
        g.clients[acl].pers.teamState.lastfraggedcarrier = g.level.time as f32;
        AddScore(attacker, &targ_origin, CTF_FRAG_CARRIER_BONUS, g);
        let ts = &mut g.clients[acl].pers.teamState;
        ts.fragcarrier = ts.fragcarrier.wrapping_add(1);
        print_msg!(None, c"%s^7 fragged %s's flag carrier!\n", g.clients[acl].pers.netname, TeamName(team));

        // the target had the flag, clear the hurt carrier
        // field on the other team
        i = 0;
        while i < g.cv.g_maxclients.integer {
            let ent = i as usize;
            if g.ents[ent].inuse != 0 {
                let cl = g.ents[ent].client.n();
                if g.clients[cl].sess.sessionTeam == otherteam {
                    g.clients[cl].pers.teamState.lasthurtcarrier = 0.0;
                }
            }
            i += 1;
        }
        return;
    }

    // did the attacker frag a head carrier? other->client->ps.generic1
    if tokens != 0 {
        g.clients[acl].pers.teamState.lastfraggedcarrier = g.level.time as f32;
        AddScore(attacker, &targ_origin, CTF_FRAG_CARRIER_BONUS.wrapping_mul(tokens).wrapping_mul(tokens), g);
        let ts = &mut g.clients[acl].pers.teamState;
        ts.fragcarrier = ts.fragcarrier.wrapping_add(1);
        print_msg!(None, c"%s^7 fragged %s's skull carrier!\n", g.clients[acl].pers.netname, TeamName(team));

        // the target had the flag, clear the hurt carrier
        // field on the other team
        i = 0;
        while i < g.cv.g_maxclients.integer {
            let ent = i as usize;
            if g.ents[ent].inuse != 0 {
                let cl = g.ents[ent].client.n();
                if g.clients[cl].sess.sessionTeam == otherteam {
                    g.clients[cl].pers.teamState.lasthurtcarrier = 0.0;
                }
            }
            i += 1;
        }
        return;
    }

    if g.clients[tcl].pers.teamState.lasthurtcarrier != 0.0
        && (g.level.time as f32 - g.clients[tcl].pers.teamState.lasthurtcarrier)
            < CTF_CARRIER_DANGER_PROTECT_TIMEOUT as f32
        && g.clients[acl].ps.powerups[flag_pw as usize] == 0
    {
        // attacker is on the same team as the flag carrier and
        // fragged a guy who hurt our flag carrier
        AddScore(attacker, &targ_origin, CTF_CARRIER_DANGER_PROTECT_BONUS, g);

        let ts = &mut g.clients[acl].pers.teamState;
        ts.carrierdefense = ts.carrierdefense.wrapping_add(1);
        g.clients[tcl].pers.teamState.lasthurtcarrier = 0.0;

        defend_award(acl, g);

        return;
    }

    if g.clients[tcl].pers.teamState.lasthurtcarrier != 0.0
        && (g.level.time as f32 - g.clients[tcl].pers.teamState.lasthurtcarrier)
            < CTF_CARRIER_DANGER_PROTECT_TIMEOUT as f32
    {
        // attacker is on the same team as the skull carrier and
        AddScore(attacker, &targ_origin, CTF_CARRIER_DANGER_PROTECT_BONUS, g);

        let ts = &mut g.clients[acl].pers.teamState;
        ts.carrierdefense = ts.carrierdefense.wrapping_add(1);
        g.clients[tcl].pers.teamState.lasthurtcarrier = 0.0;

        defend_award(acl, g);

        return;
    }

    // flag and flag carrier area defense bonuses

    // we have to find the flag and carrier entities

    #[cfg(missionpack)]
    let mp_obelisk = g.cv.g_gametype.integer == GT_OBELISK as c_int || g.cv.g_gametype.integer == GT_HARVESTER as c_int;
    #[cfg(not(missionpack))]
    let mp_obelisk = false;
    if mp_obelisk {
        if g.cv.g_gametype.integer == GT_OBELISK as c_int {
            // find the team obelisk
            match g.clients[acl].sess.sessionTeam {
                TEAM_RED => c = c"team_redobelisk",
                TEAM_BLUE => c = c"team_blueobelisk",
                _ => return,
            }
        } else {
            // GT_HARVESTER
            // find the center obelisk
            c = c"team_neutralobelisk";
        }
    } else {
        // find the flag
        match g.clients[acl].sess.sessionTeam {
            TEAM_RED => c = c"team_CTF_redflag",
            TEAM_BLUE => c = c"team_CTF_blueflag",
            _ => return,
        }
        // find attacker's team's flag carrier
        i = 0;
        while i < g.cv.g_maxclients.integer {
            let e = i as usize;
            if g.ents[e].inuse != 0 && g.clients[g.ents[e].client.n()].ps.powerups[flag_pw as usize] != 0 {
                carrier = Some(e);
                break;
            }
            i += 1;
        }
    }
    let mut flag = None;
    loop {
        flag = G_Find(flag, |e| e.classname, c, g);
        let Some(f) = flag else {
            break;
        };
        if g.ents[f].flags & FL_DROPPED_ITEM == 0 {
            break;
        }
    }

    let Some(flag) = flag else {
        return; // can't find attacker's flag
    };

    // ok we have the attackers flag and a pointer to the carrier

    // check to see if we are defending the base's flag
    let flag_origin = g.ents[flag].r.currentOrigin;
    let attacker_origin = g.ents[attacker].r.currentOrigin;
    VectorSubtract(&targ_origin, &flag_origin, &mut v1);
    VectorSubtract(&attacker_origin, &flag_origin, &mut v2);

    if ((VectorLength(&v1) < CTF_TARGET_PROTECT_RADIUS as f32 && trap_InPVS(&flag_origin, &targ_origin))
        || (VectorLength(&v2) < CTF_TARGET_PROTECT_RADIUS as f32 && trap_InPVS(&flag_origin, &attacker_origin)))
        && g.clients[acl].sess.sessionTeam != g.clients[tcl].sess.sessionTeam
    {
        // we defended the base flag
        AddScore(attacker, &targ_origin, CTF_FLAG_DEFENSE_BONUS, g);
        let ts = &mut g.clients[acl].pers.teamState;
        ts.basedefense = ts.basedefense.wrapping_add(1);

        defend_award(acl, g);

        return;
    }

    if let Some(carrier) = carrier {
        if carrier != attacker {
            let carrier_origin = g.ents[carrier].r.currentOrigin;
            VectorSubtract(&targ_origin, &carrier_origin, &mut v1);
            VectorSubtract(&attacker_origin, &carrier_origin, &mut v1);

            if ((VectorLength(&v1) < CTF_ATTACKER_PROTECT_RADIUS as f32 && trap_InPVS(&carrier_origin, &targ_origin))
                || (VectorLength(&v2) < CTF_ATTACKER_PROTECT_RADIUS as f32
                    && trap_InPVS(&carrier_origin, &attacker_origin)))
                && g.clients[acl].sess.sessionTeam != g.clients[tcl].sess.sessionTeam
            {
                AddScore(attacker, &targ_origin, CTF_CARRIER_PROTECT_BONUS, g);
                let ts = &mut g.clients[acl].pers.teamState;
                ts.carrierdefense = ts.carrierdefense.wrapping_add(1);

                defend_award(acl, g);
            }
        }
    }
}

/*
================
Team_CheckHurtCarrier

Check to see if attacker hurt the flag carrier.  Needed when handing out bonuses for assistance to flag
carrier defense.
================
*/
pub fn Team_CheckHurtCarrier(targ: EntNum, attacker: EntNum, g: &mut Game) {
    let flag_pw: c_int;

    let (Some(tcl), Some(acl)) = (g.ents[targ].client.get(), g.ents[attacker].client.get()) else {
        return;
    };

    if g.clients[tcl].sess.sessionTeam == TEAM_RED as c_int {
        flag_pw = PW_BLUEFLAG as c_int;
    } else {
        flag_pw = PW_REDFLAG as c_int;
    }

    let time = g.level.time as f32;

    // flags
    if g.clients[tcl].ps.powerups[flag_pw as usize] != 0
        && g.clients[tcl].sess.sessionTeam != g.clients[acl].sess.sessionTeam
    {
        g.clients[acl].pers.teamState.lasthurtcarrier = time;
    }

    // skulls
    if g.clients[tcl].ps.generic1 != 0 && g.clients[tcl].sess.sessionTeam != g.clients[acl].sess.sessionTeam {
        g.clients[acl].pers.teamState.lasthurtcarrier = time;
    }
}

pub fn Team_ResetFlag(team: c_int, g: &mut Game) -> Option<EntNum> {
    let c: &CStr;
    let mut rent: Option<EntNum> = None;

    match team {
        TEAM_RED => c = c"team_CTF_redflag",
        TEAM_BLUE => c = c"team_CTF_blueflag",
        TEAM_FREE => c = c"team_CTF_neutralflag",
        _ => return None,
    }

    let mut ent = None;
    loop {
        ent = G_Find(ent, |e| e.classname, c, g);
        let Some(e) = ent else {
            break;
        };
        if g.ents[e].flags & FL_DROPPED_ITEM != 0 {
            G_FreeEntity(e, g);
        } else {
            rent = Some(e);
            RespawnItem(e, g);
        }
    }

    Team_SetFlagStatus(team, FLAG_ATBASE, g);

    rent
}

pub fn Team_ResetFlags(g: &mut Game) {
    if g.cv.g_gametype.integer == GT_CTF as c_int {
        Team_ResetFlag(TEAM_RED as c_int, g);
        Team_ResetFlag(TEAM_BLUE as c_int, g);
    } else {
        #[cfg(missionpack)]
        if g.cv.g_gametype.integer == GT_1FCTF as c_int {
            Team_ResetFlag(TEAM_FREE as c_int, g);
        }
    }
}

pub fn Team_ReturnFlagSound(ent: Option<EntNum>, team: c_int, g: &mut Game) {
    let Some(ent) = ent else {
        g_printf!(c"Warning:  NULL passed to Team_ReturnFlagSound\n");
        return;
    };

    let origin = g.ents[ent].s.pos.trBase;
    let te = G_TempEntity(&origin, EV_GLOBAL_TEAM_SOUND as c_int, g);
    if team == TEAM_BLUE as c_int {
        g.ents[te].s.eventParm = GTS_RED_RETURN as c_int;
    } else {
        g.ents[te].s.eventParm = GTS_BLUE_RETURN as c_int;
    }
    g.ents[te].r.svFlags |= SVF_BROADCAST;
}

pub fn Team_TakeFlagSound(ent: EntNum, team: c_int, g: &mut Game) {
    // only play sound when the flag was at the base
    // or not picked up the last 10 seconds
    match team {
        TEAM_RED => {
            if g.teamgame.blueStatus != FLAG_ATBASE {
                if g.teamgame.blueTakenTime > g.level.time.wrapping_sub(10000) {
                    return;
                }
            }
            g.teamgame.blueTakenTime = g.level.time;
        }

        TEAM_BLUE => {
            // CTF
            if g.teamgame.redStatus != FLAG_ATBASE {
                if g.teamgame.redTakenTime > g.level.time.wrapping_sub(10000) {
                    return;
                }
            }
            g.teamgame.redTakenTime = g.level.time;
        }
        _ => {}
    }

    let origin = g.ents[ent].s.pos.trBase;
    let te = G_TempEntity(&origin, EV_GLOBAL_TEAM_SOUND as c_int, g);
    if team == TEAM_BLUE as c_int {
        g.ents[te].s.eventParm = GTS_RED_TAKEN as c_int;
    } else {
        g.ents[te].s.eventParm = GTS_BLUE_TAKEN as c_int;
    }
    g.ents[te].r.svFlags |= SVF_BROADCAST;
}

pub fn Team_CaptureFlagSound(ent: EntNum, team: c_int, g: &mut Game) {
    let origin = g.ents[ent].s.pos.trBase;
    let te = G_TempEntity(&origin, EV_GLOBAL_TEAM_SOUND as c_int, g);
    if team == TEAM_BLUE as c_int {
        g.ents[te].s.eventParm = GTS_BLUE_CAPTURE as c_int;
    } else {
        g.ents[te].s.eventParm = GTS_RED_CAPTURE as c_int;
    }
    g.ents[te].r.svFlags |= SVF_BROADCAST;
}

pub fn Team_ReturnFlag(team: c_int, g: &mut Game) {
    let flag = Team_ResetFlag(team, g);
    Team_ReturnFlagSound(flag, team, g);
    if team == TEAM_FREE as c_int {
        print_msg!(None, c"The flag has returned!\n");
    } else {
        print_msg!(None, c"The %s flag has returned!\n", TeamName(team));
    }
}

pub fn Team_FreeEntity(ent: EntNum, g: &mut Game) {
    let giTag = bg_itemlist[g.ents[ent].item.n()].giTag;
    if giTag == PW_REDFLAG as c_int {
        Team_ReturnFlag(TEAM_RED as c_int, g);
    } else if giTag == PW_BLUEFLAG as c_int {
        Team_ReturnFlag(TEAM_BLUE as c_int, g);
    } else if giTag == PW_NEUTRALFLAG as c_int {
        Team_ReturnFlag(TEAM_FREE as c_int, g);
    }
}

/*
==============
Team_DroppedFlagThink

Automatically set in Launch_Item if the item is one of the flags

Flags are unique in that if they are dropped, the base flag must be respawned when they time out
==============
*/
pub fn Team_DroppedFlagThink(ent: EntNum, g: &mut Game) {
    let mut team: c_int = TEAM_FREE as c_int;

    let giTag = bg_itemlist[g.ents[ent].item.n()].giTag;
    if giTag == PW_REDFLAG as c_int {
        team = TEAM_RED as c_int;
    } else if giTag == PW_BLUEFLAG as c_int {
        team = TEAM_BLUE as c_int;
    } else if giTag == PW_NEUTRALFLAG as c_int {
        team = TEAM_FREE as c_int;
    }

    let flag = Team_ResetFlag(team, g);
    Team_ReturnFlagSound(flag, team, g);
    // Reset Flag will delete this entity
}

/*
==============
Team_DroppedFlagThink
==============
*/
pub fn Team_TouchOurFlag(ent: EntNum, other: EntNum, team: c_int, g: &mut Game) -> c_int {
    let cl = g.ents[other].client.n();
    let enemy_flag: c_int;

    #[cfg(missionpack)]
    let one_flag = g.cv.g_gametype.integer == GT_1FCTF as c_int;
    #[cfg(not(missionpack))]
    let one_flag = false;
    let ent_origin = g.ents[ent].r.currentOrigin;
    if one_flag {
        enemy_flag = PW_NEUTRALFLAG as c_int;
    } else {
        if g.clients[cl].sess.sessionTeam == TEAM_RED as c_int {
            enemy_flag = PW_BLUEFLAG as c_int;
        } else {
            enemy_flag = PW_REDFLAG as c_int;
        }

        if g.ents[ent].flags & FL_DROPPED_ITEM != 0 {
            // hey, its not home.  return it by teleporting it back
            print_msg!(None, c"%s^7 returned the %s flag!\n", g.clients[cl].pers.netname, TeamName(team));
            AddScore(other, &ent_origin, CTF_RECOVERY_BONUS, g);
            let ts = &mut g.clients[cl].pers.teamState;
            ts.flagrecovery = ts.flagrecovery.wrapping_add(1);
            ts.lastreturnedflag = g.level.time as f32;
            //ResetFlag will remove this entity!  We must return zero
            let flag = Team_ResetFlag(team, g);
            Team_ReturnFlagSound(flag, team, g);
            return 0;
        }
    }

    // the flag is at home base.  if the player has the enemy
    // flag, he's just won!
    if g.clients[cl].ps.powerups[enemy_flag as usize] == 0 {
        return 0; // We don't have the flag
    }
    if one_flag {
        print_msg!(None, c"%s^7 captured the flag!\n", g.clients[cl].pers.netname);
    } else {
        print_msg!(None, c"%s^7 captured the %s flag!\n", g.clients[cl].pers.netname, TeamName(OtherTeam(team)));
    }

    g.clients[cl].ps.powerups[enemy_flag as usize] = 0;

    g.teamgame.last_flag_capture = g.level.time as f32;
    g.teamgame.last_capture_team = team;

    // Increase the team's score
    let ent_trbase = g.ents[ent].s.pos.trBase;
    let session_team = g.clients[cl].sess.sessionTeam;
    AddTeamScore(&ent_trbase, session_team, 1, g);
    Team_ForceGesture(session_team, g);

    let time = g.level.time;
    {
        let ocl = &mut g.clients[cl];
        ocl.pers.teamState.captures = ocl.pers.teamState.captures.wrapping_add(1);
        // add the sprite over the player's head
        ocl.ps.eFlags &= !EF_AWARDS;
        ocl.ps.eFlags |= EF_AWARD_CAP;
        ocl.rewardTime = time.wrapping_add(REWARD_SPRITE_TIME);
        let p = &mut ocl.ps.persistant[PERS_CAPTURES as usize];
        *p = p.wrapping_add(1);
    }

    // other gets another 10 frag bonus
    AddScore(other, &ent_origin, CTF_CAPTURE_BONUS, g);

    Team_CaptureFlagSound(ent, team, g);

    // Ok, let's do the player loop, hand out the bonuses
    let mut i: c_int = 0;
    while i < g.cv.g_maxclients.integer {
        let player = i as usize;
        i += 1;
        if g.ents[player].inuse == 0 {
            continue;
        }
        let pcl = g.ents[player].client.n();

        if g.clients[pcl].sess.sessionTeam != g.clients[cl].sess.sessionTeam {
            g.clients[pcl].pers.teamState.lasthurtcarrier = -5.0;
        } else if g.clients[pcl].sess.sessionTeam == g.clients[cl].sess.sessionTeam {
            if player != other {
                AddScore(player, &ent_origin, CTF_TEAM_BONUS, g);
            }
            // award extra points for capture assists
            if g.clients[pcl].pers.teamState.lastreturnedflag + CTF_RETURN_FLAG_ASSIST_TIMEOUT as f32
                > g.level.time as f32
            {
                AddScore(player, &ent_origin, CTF_RETURN_FLAG_ASSIST_BONUS, g);
                let ts = &mut g.clients[cl].pers.teamState;
                ts.assists = ts.assists.wrapping_add(1);

                let time = g.level.time;
                let pc = &mut g.clients[pcl];
                let p = &mut pc.ps.persistant[PERS_ASSIST_COUNT as usize];
                *p = p.wrapping_add(1);
                // add the sprite over the player's head
                pc.ps.eFlags &= !EF_AWARDS;
                pc.ps.eFlags |= EF_AWARD_ASSIST;
                pc.rewardTime = time.wrapping_add(REWARD_SPRITE_TIME);
            } else if g.clients[pcl].pers.teamState.lastfraggedcarrier + CTF_FRAG_CARRIER_ASSIST_TIMEOUT as f32
                > g.level.time as f32
            {
                AddScore(player, &ent_origin, CTF_FRAG_CARRIER_ASSIST_BONUS, g);
                let ts = &mut g.clients[cl].pers.teamState;
                ts.assists = ts.assists.wrapping_add(1);
                let time = g.level.time;
                let pc = &mut g.clients[pcl];
                let p = &mut pc.ps.persistant[PERS_ASSIST_COUNT as usize];
                *p = p.wrapping_add(1);
                // add the sprite over the player's head
                pc.ps.eFlags &= !EF_AWARDS;
                pc.ps.eFlags |= EF_AWARD_ASSIST;
                pc.rewardTime = time.wrapping_add(REWARD_SPRITE_TIME);
            }
        }
    }
    Team_ResetFlags(g);

    CalculateRanks(g);

    0 // Do not respawn this automatically
}

pub fn Team_TouchEnemyFlag(ent: EntNum, other: EntNum, team: c_int, g: &mut Game) -> c_int {
    let cl = g.ents[other].client.n();

    #[cfg(missionpack)]
    let one_flag = g.cv.g_gametype.integer == GT_1FCTF as c_int;
    #[cfg(not(missionpack))]
    let one_flag = false;
    if one_flag {
        print_msg!(None, c"%s^7 got the flag!\n", g.clients[cl].pers.netname);

        g.clients[cl].ps.powerups[PW_NEUTRALFLAG as usize] = c_int::MAX; // flags never expire

        if team == TEAM_RED as c_int {
            Team_SetFlagStatus(TEAM_FREE as c_int, FLAG_TAKEN_RED, g);
        } else {
            Team_SetFlagStatus(TEAM_FREE as c_int, FLAG_TAKEN_BLUE, g);
        }
    } else {
        print_msg!(None, c"%s^7 got the %s flag!\n", g.clients[cl].pers.netname, TeamName(team));

        if team == TEAM_RED as c_int {
            g.clients[cl].ps.powerups[PW_REDFLAG as usize] = c_int::MAX; // flags never expire
        } else {
            g.clients[cl].ps.powerups[PW_BLUEFLAG as usize] = c_int::MAX; // flags never expire
        }

        Team_SetFlagStatus(team, FLAG_TAKEN, g);
    }

    let ent_origin = g.ents[ent].r.currentOrigin;
    AddScore(other, &ent_origin, CTF_FLAG_BONUS, g);
    g.clients[cl].pers.teamState.flagsince = g.level.time as f32;
    Team_TakeFlagSound(ent, team, g);

    -1 // Do not respawn this automatically, but do delete it if it was FL_DROPPED
}

pub fn Pickup_Team(ent: EntNum, other: EntNum, g: &mut Game) -> c_int {
    let team: c_int;
    let cl = g.ents[other].client.n();

    #[cfg(missionpack)]
    {
        if g.cv.g_gametype.integer == GT_OBELISK as c_int {
            // there are no team items that can be picked up in obelisk
            G_FreeEntity(ent, g);
            return 0;
        }

        if g.cv.g_gametype.integer == GT_HARVESTER as c_int {
            // the only team items that can be picked up in harvester are the cubes
            if g.ents[ent].spawnflags != g.clients[cl].sess.sessionTeam {
                g.clients[cl].ps.generic1 = g.clients[cl].ps.generic1.wrapping_add(1);
            }
            G_FreeEntity(ent, g);
            return 0;
        }
    }
    // figure out what team this flag is
    let classname = g.ents[ent].classname;
    if classname == Some(c"team_CTF_redflag") {
        team = TEAM_RED as c_int;
    } else if classname == Some(c"team_CTF_blueflag") {
        team = TEAM_BLUE as c_int;
    } else if cfg!(missionpack) && classname == Some(c"team_CTF_neutralflag") {
        team = TEAM_FREE as c_int;
    } else {
        print_msg!(Some(other), c"Don't know what team the flag is on.\n");
        return 0;
    }
    #[cfg(missionpack)]
    if g.cv.g_gametype.integer == GT_1FCTF as c_int {
        if team == TEAM_FREE as c_int {
            return Team_TouchEnemyFlag(ent, other, g.clients[cl].sess.sessionTeam, g);
        }
        if team != g.clients[cl].sess.sessionTeam {
            return Team_TouchOurFlag(ent, other, g.clients[cl].sess.sessionTeam, g);
        }
        return 0;
    }
    // GT_CTF
    if team == g.clients[cl].sess.sessionTeam {
        return Team_TouchOurFlag(ent, other, team, g);
    }
    Team_TouchEnemyFlag(ent, other, team, g)
}

/*
===========
Team_GetLocation

Report a location for the player. Uses placed nearby target_location entities
============
*/
pub fn Team_GetLocation(ent: EntNum, g: &Game) -> Option<EntNum> {
    let mut best: Option<EntNum>;
    let mut bestlen: f32;
    let mut len: f32;
    let origin: vec3_t;

    best = None;
    bestlen = (3.0 * 8192.0 * 8192.0) as f32;

    origin = g.ents[ent].r.currentOrigin;

    let mut eloc = g.level.locationHead.get();
    while let Some(el) = eloc {
        let e = &g.ents[el].r.currentOrigin;
        len = (origin[0] - e[0]) * (origin[0] - e[0])
            + (origin[1] - e[1]) * (origin[1] - e[1])
            + (origin[2] - e[2]) * (origin[2] - e[2]);

        if len > bestlen {
            eloc = g.ents[el].nextTrain.get();
            continue;
        }

        if !trap_InPVS(&origin, &g.ents[el].r.currentOrigin) {
            eloc = g.ents[el].nextTrain.get();
            continue;
        }

        bestlen = len;
        best = Some(el);
        eloc = g.ents[el].nextTrain.get();
    }

    best
}

/*
===========
Team_GetLocation

Report a location for the player. Uses placed nearby target_location entities
============
*/
pub fn Team_GetLocationMsg(ent: EntNum, loc: &mut [c_char], g: &mut Game) -> qboolean {
    let Some(best) = Team_GetLocation(ent, g) else {
        return qfalse;
    };

    let message = g.ents[best].message.unwrap_or(c"(null)");
    if g.ents[best].count != 0 {
        if g.ents[best].count < 0 {
            g.ents[best].count = 0;
        }
        if g.ents[best].count > 7 {
            g.ents[best].count = 7;
        }
        com_sprintf!(loc, c"%c%c%s^7", q_shared_h::Q_COLOR_ESCAPE as c_int, g.ents[best].count + b'0' as c_int, message);
    } else {
        com_sprintf!(loc, c"%s", message);
    }

    qtrue
}

/*---------------------------------------------------------------------------*/

/*
================
SelectRandomDeathmatchSpawnPoint

go to a random point that doesn't telefrag
================
*/
const MAX_TEAM_SPAWN_POINTS: usize = 32;

pub fn SelectRandomTeamSpawnPoint(teamstate: c_int, team: team_t, g: &mut Game) -> Option<EntNum> {
    let mut count: c_int;
    let mut spots: [EntNum; MAX_TEAM_SPAWN_POINTS] = [0; MAX_TEAM_SPAWN_POINTS];
    let classname: &CStr;

    if teamstate == TEAM_BEGIN as c_int {
        if team == TEAM_RED {
            classname = c"team_CTF_redplayer";
        } else if team == TEAM_BLUE {
            classname = c"team_CTF_blueplayer";
        } else {
            return None;
        }
    } else if team == TEAM_RED {
        classname = c"team_CTF_redspawn";
    } else if team == TEAM_BLUE {
        classname = c"team_CTF_bluespawn";
    } else {
        return None;
    }
    count = 0;

    let mut spot = None;

    loop {
        spot = G_Find(spot, |e| e.classname, classname, g);
        let Some(sp) = spot else {
            break;
        };
        if SpotWouldTelefrag(sp, g) != 0 {
            continue;
        }
        spots[count as usize] = sp;
        count += 1;
        if count == MAX_TEAM_SPAWN_POINTS as c_int {
            break;
        }
    }

    if count == 0 {
        // no spots that won't telefrag
        return G_Find(None, |e| e.classname, classname, g);
    }

    let selection = rand() % count;
    Some(spots[selection as usize])
}

/*
===========
SelectCTFSpawnPoint

============
*/
pub fn SelectCTFSpawnPoint(
    team: team_t,
    teamstate: c_int,
    origin: &mut vec3_t,
    angles: &mut vec3_t,
    g: &mut Game,
) -> Option<EntNum> {
    let Some(spot) = SelectRandomTeamSpawnPoint(teamstate, team, g) else {
        // (SelectSpawnPoint: an EntNum or an Option<EntNum>)
        let spawn: Option<EntNum> = SelectSpawnPoint(&vec3_origin, origin, angles, g).into();
        return spawn;
    };

    VectorCopy(&g.ents[spot].s.origin, origin);
    origin[2] += 9.0;
    VectorCopy(&g.ents[spot].s.angles, angles);

    Some(spot)
}

/*---------------------------------------------------------------------------*/

/*
==================
TeamplayLocationsMessage

Format:
    clientNum location health armor weapon powerups

==================
*/
pub fn TeamplayInfoMessage(ent: EntNum, g: &mut Game) {
    let mut entry = [0 as c_char; 1024];
    let mut string: Vec<u8> = Vec::new();
    let mut stringlength: c_int;
    let mut i: c_int;
    let mut j: c_int;
    let mut cnt: c_int;
    let mut h: c_int;
    let mut a: c_int;
    let mut clients = [0 as c_int; TEAM_MAXOVERLAY as usize];

    let ecl = g.ents[ent].client.n();
    if g.clients[ecl].pers.teamInfo == 0 {
        return;
    }

    // figure out what client should be on the display
    // we are limited to 8, but we want to use the top eight players
    // but in client order (so they don't keep changing position on the overlay)
    i = 0;
    cnt = 0;
    while i < g.cv.g_maxclients.integer && cnt < TEAM_MAXOVERLAY {
        let player = g.level.sortedClients[i as usize] as usize;
        if g.ents[player].inuse != 0
            && g.clients[g.ents[player].client.n()].sess.sessionTeam == g.clients[ecl].sess.sessionTeam
        {
            clients[cnt as usize] = g.level.sortedClients[i as usize];
            cnt += 1;
        }
        i += 1;
    }

    // We have the top eight players, sort them by clientNum
    // (glibc's qsort is a stable merge sort)
    clients[..cnt as usize].sort_by(|a, b| a.wrapping_sub(*b).cmp(&0));

    // send the latest information on all clients
    stringlength = 0;

    i = 0;
    cnt = 0;
    while i < g.cv.g_maxclients.integer && cnt < TEAM_MAXOVERLAY {
        let player = i as usize;
        if g.ents[player].inuse != 0
            && g.clients[g.ents[player].client.n()].sess.sessionTeam == g.clients[ecl].sess.sessionTeam
        {
            let pcl = &g.clients[g.ents[player].client.n()];
            h = pcl.ps.stats[STAT_HEALTH as usize];
            a = pcl.ps.stats[STAT_ARMOR as usize];
            if h < 0 {
                h = 0;
            }
            if a < 0 {
                a = 0;
            }

            com_sprintf!(
                &mut entry,
                c" %i %i %i %i %i %i",
                //				level.sortedClients[i], player->client->pers.teamState.location, h, a,
                i,
                pcl.pers.teamState.location,
                h,
                a,
                pcl.ps.weapon,
                g.ents[player].s.powerups,
            );
            j = cstr(&entry).to_bytes().len() as c_int;
            if (stringlength + j) as usize > 8192 {
                break;
            }
            string.extend_from_slice(cstr(&entry).to_bytes());
            stringlength += j;
            cnt += 1;
        }
        i += 1;
    }

    trap_SendServerCommand(ent as c_int, &va!(c"tinfo %i %s", cnt, CString::new(string).unwrap()));
}

pub fn CheckTeamStatus(g: &mut Game) {
    let mut i: c_int;

    if g.level.time.wrapping_sub(g.level.lastTeamLocationTime) > TEAM_LOCATION_UPDATE_TIME {
        g.level.lastTeamLocationTime = g.level.time;

        i = 0;
        while i < g.cv.g_maxclients.integer {
            let ent = i as usize;
            i += 1;

            let cl = g.ents[ent].client.n();
            if g.clients[cl].pers.connected != CON_CONNECTED {
                continue;
            }

            if g.ents[ent].inuse != 0
                && (g.clients[cl].sess.sessionTeam == TEAM_RED as c_int
                    || g.clients[cl].sess.sessionTeam == TEAM_BLUE as c_int)
            {
                let loc = Team_GetLocation(ent, g);
                g.clients[cl].pers.teamState.location = match loc {
                    Some(loc) => g.ents[loc].health,
                    None => 0,
                };
            }
        }

        i = 0;
        while i < g.cv.g_maxclients.integer {
            let ent = i as usize;
            i += 1;

            let cl = g.ents[ent].client.n();
            if g.clients[cl].pers.connected != CON_CONNECTED {
                continue;
            }

            if g.ents[ent].inuse != 0
                && (g.clients[cl].sess.sessionTeam == TEAM_RED as c_int
                    || g.clients[cl].sess.sessionTeam == TEAM_BLUE as c_int)
            {
                TeamplayInfoMessage(ent, g);
            }
        }
    }
}

/*-----------------------------------------------------------------*/

/*QUAKED team_CTF_redplayer (1 0 0) (-16 -16 -16) (16 16 32)
Only in CTF games.  Red players spawn here at game start.
*/
pub fn SP_team_CTF_redplayer(_ent: EntNum, _g: &mut Game) {}

/*QUAKED team_CTF_blueplayer (0 0 1) (-16 -16 -16) (16 16 32)
Only in CTF games.  Blue players spawn here at game start.
*/
pub fn SP_team_CTF_blueplayer(_ent: EntNum, _g: &mut Game) {}

/*QUAKED team_CTF_redspawn (1 0 0) (-16 -16 -24) (16 16 32)
potential spawning position for red team in CTF games.
Targets will be fired when someone spawns in on them.
*/
pub fn SP_team_CTF_redspawn(_ent: EntNum, _g: &mut Game) {}

/*QUAKED team_CTF_bluespawn (0 0 1) (-16 -16 -24) (16 16 32)
potential spawning position for blue team in CTF games.
Targets will be fired when someone spawns in on them.
*/
pub fn SP_team_CTF_bluespawn(_ent: EntNum, _g: &mut Game) {}

/*
================
Obelisks
================
*/

/// `a * 0xff / g_obeliskHealth.integer`: the C faults on a zero cvar
/// (see the module doc).
#[cfg(missionpack)]
fn obelisk_health_scale(health: c_int, g: &Game) -> c_int {
    if g.cv.g_obeliskHealth.integer == 0 {
        g_error!(c"g_obeliskHealth is 0");
    }
    health.wrapping_mul(0xff).wrapping_div(g.cv.g_obeliskHealth.integer)
}

#[cfg(missionpack)]
fn ObeliskRegen(self_: EntNum, g: &mut Game) {
    g.ents[self_].nextthink = g.level.time.wrapping_add(g.cv.g_obeliskRegenPeriod.integer.wrapping_mul(1000));
    if g.ents[self_].health >= g.cv.g_obeliskHealth.integer {
        return;
    }

    G_AddEvent(self_, EV_POWERUP_REGEN as c_int, 0, g);
    g.ents[self_].health = g.ents[self_].health.wrapping_add(g.cv.g_obeliskRegenAmount.integer);
    if g.ents[self_].health > g.cv.g_obeliskHealth.integer {
        g.ents[self_].health = g.cv.g_obeliskHealth.integer;
    }

    let activator = g.ents[self_].activator.n();
    g.ents[activator].s.modelindex2 = obelisk_health_scale(g.ents[self_].health, g);
    g.ents[activator].s.frame = 0;
}

#[cfg(missionpack)]
fn ObeliskRespawn(self_: EntNum, g: &mut Game) {
    g.ents[self_].takedamage = qtrue;
    g.ents[self_].health = g.cv.g_obeliskHealth.integer;

    g.ents[self_].think = Some(ObeliskRegen);
    g.ents[self_].nextthink = g.level.time.wrapping_add(g.cv.g_obeliskRegenPeriod.integer.wrapping_mul(1000));

    let activator = g.ents[self_].activator.n();
    g.ents[activator].s.frame = 0;
}

#[cfg(missionpack)]
fn ObeliskDie(self_: EntNum, _inflictor: EntNum, attacker: EntNum, _damage: c_int, _mod: c_int, g: &mut Game) {
    let otherTeam = OtherTeam(g.ents[self_].spawnflags);
    let trbase = g.ents[self_].s.pos.trBase;
    AddTeamScore(&trbase, otherTeam, 1, g);
    Team_ForceGesture(otherTeam, g);

    CalculateRanks(g);

    g.ents[self_].takedamage = qfalse;
    g.ents[self_].think = Some(ObeliskRespawn);
    g.ents[self_].nextthink = g.level.time.wrapping_add(g.cv.g_obeliskRespawnDelay.integer.wrapping_mul(1000));

    let activator = g.ents[self_].activator.n();
    g.ents[activator].s.modelindex2 = 0xff;
    g.ents[activator].s.frame = 2;

    G_AddEvent(activator, EV_OBELISKEXPLODE as c_int, 0, g);

    let origin = g.ents[self_].r.currentOrigin;
    AddScore(attacker, &origin, CTF_CAPTURE_BONUS, g);

    // add the sprite over the player's head
    let time = g.level.time;
    let acl = &mut g.clients[g.ents[attacker].client.n()];
    acl.ps.eFlags &= !EF_AWARDS;
    acl.ps.eFlags |= EF_AWARD_CAP;
    acl.rewardTime = time.wrapping_add(REWARD_SPRITE_TIME);
    let p = &mut acl.ps.persistant[PERS_CAPTURES as usize];
    *p = p.wrapping_add(1);

    g.teamgame.redObeliskAttackedTime = 0;
    g.teamgame.blueObeliskAttackedTime = 0;
}

#[cfg(missionpack)]
fn ObeliskTouch(self_: EntNum, other: EntNum, _trace: Option<&trace_t>, g: &mut Game) {
    let Some(ocl) = g.ents[other].client.get() else {
        return;
    };

    if OtherTeam(g.clients[ocl].sess.sessionTeam) != g.ents[self_].spawnflags {
        return;
    }

    let tokens = g.clients[ocl].ps.generic1;
    if tokens <= 0 {
        return;
    }

    print_msg!(
        None,
        c"%s^7 brought in %i skull%s.\n",
        g.clients[ocl].pers.netname,
        tokens,
        if tokens != 0 { c"s" } else { c"" },
    );

    let trbase = g.ents[self_].s.pos.trBase;
    let session_team = g.clients[ocl].sess.sessionTeam;
    AddTeamScore(&trbase, session_team, tokens, g);
    Team_ForceGesture(session_team, g);

    let origin = g.ents[self_].r.currentOrigin;
    AddScore(other, &origin, CTF_CAPTURE_BONUS.wrapping_mul(tokens), g);

    // add the sprite over the player's head
    let time = g.level.time;
    let cl = &mut g.clients[ocl];
    cl.ps.eFlags &= !EF_AWARDS;
    cl.ps.eFlags |= EF_AWARD_CAP;
    cl.rewardTime = time.wrapping_add(REWARD_SPRITE_TIME);
    let p = &mut cl.ps.persistant[PERS_CAPTURES as usize];
    *p = p.wrapping_add(tokens);

    cl.ps.generic1 = 0;
    CalculateRanks(g);

    let team = g.ents[self_].spawnflags;
    Team_CaptureFlagSound(self_, team, g);
}

#[cfg(missionpack)]
fn ObeliskPain(self_: EntNum, attacker: EntNum, damage: c_int, g: &mut Game) {
    let mut actualDamage = damage.wrapping_div(10);
    if actualDamage <= 0 {
        actualDamage = 1;
    }
    let activator = g.ents[self_].activator.n();
    g.ents[activator].s.modelindex2 = obelisk_health_scale(g.ents[self_].health, g);
    if g.ents[activator].s.frame == 0 {
        G_AddEvent(self_, EV_OBELISKPAIN as c_int, 0, g);
    }
    g.ents[activator].s.frame = 1;
    let origin = g.ents[self_].r.currentOrigin;
    AddScore(attacker, &origin, actualDamage, g);
}

#[cfg(missionpack)]
pub fn SpawnObelisk(origin: &vec3_t, team: c_int, spawnflags: c_int, g: &mut Game) -> EntNum {
    let tr: trace_t;
    let mut dest: vec3_t = [0.0; 3];

    let ent = G_Spawn(g);

    let time = g.level.time;
    let obelisk_health = g.cv.g_obeliskHealth.integer;
    let regen_period = g.cv.g_obeliskRegenPeriod.integer;
    let gametype = g.cv.g_gametype.integer;
    {
        let e = &mut g.ents[ent];
        VectorCopy(origin, &mut e.s.origin);
        VectorCopy(origin, &mut e.s.pos.trBase);
        VectorCopy(origin, &mut e.r.currentOrigin);

        VectorSet(&mut e.r.mins, -15.0, -15.0, 0.0);
        VectorSet(&mut e.r.maxs, 15.0, 15.0, 87.0);

        e.s.eType = ET_GENERAL as c_int;
        e.flags = FL_NO_KNOCKBACK;

        if gametype == GT_OBELISK as c_int {
            e.r.contents = CONTENTS_SOLID;
            e.takedamage = qtrue;
            e.health = obelisk_health;
            e.die = Some(ObeliskDie);
            e.pain = Some(ObeliskPain);
            e.think = Some(ObeliskRegen);
            e.nextthink = time.wrapping_add(regen_period.wrapping_mul(1000));
        }
        if gametype == GT_HARVESTER as c_int {
            e.r.contents = CONTENTS_TRIGGER;
            e.touch = Some(ObeliskTouch);
        }
    }

    if spawnflags & 1 != 0 {
        // suspended
        let o = g.ents[ent].s.origin;
        G_SetOrigin(ent, &o, g);
    } else {
        // mappers like to put them exactly on the floor, but being coplanar
        // will sometimes show up as starting in solid, so lif it up one pixel
        g.ents[ent].s.origin[2] += 1.0;

        // drop to floor
        let e = &g.ents[ent];
        VectorSet(&mut dest, e.s.origin[0], e.s.origin[1], e.s.origin[2] - 4096.0);
        let (eo, emins, emaxs, enum_) = (e.s.origin, e.r.mins, e.r.maxs, e.s.number);
        tr = trap_Trace(&eo, Some(&emins), Some(&emaxs), &dest, enum_, MASK_SOLID, g);
        if tr.startsolid != 0 {
            g.ents[ent].s.origin[2] -= 1.0;
            let e = &g.ents[ent];
            g_printf!(c"SpawnObelisk: %s startsolid at %s\n", e.classname.unwrap_or(c"(null)"), vtos(&e.s.origin));

            g.ents[ent].s.groundEntityNum = ENTITYNUM_NONE;
            let o = g.ents[ent].s.origin;
            G_SetOrigin(ent, &o, g);
        } else {
            // allow to ride movers
            g.ents[ent].s.groundEntityNum = tr.entityNum;
            G_SetOrigin(ent, &tr.endpos, g);
        }
    }

    g.ents[ent].spawnflags = team;

    trap_LinkEntity(&mut g.ents[ent]);

    ent
}

/*QUAKED team_redobelisk (1 0 0) (-16 -16 0) (16 16 8)
*/
#[cfg(missionpack)]
pub fn SP_team_redobelisk(ent: EntNum, g: &mut Game) {
    if g.cv.g_gametype.integer <= GT_TEAM as c_int {
        G_FreeEntity(ent, g);
        return;
    }
    g.ents[ent].s.eType = ET_TEAM as c_int;
    let origin = g.ents[ent].s.origin;
    let spawnflags = g.ents[ent].spawnflags;
    if g.cv.g_gametype.integer == GT_OBELISK as c_int {
        let obelisk = SpawnObelisk(&origin, TEAM_RED as c_int, spawnflags, g);
        g.ents[obelisk].activator = EntIdx::some(ent);
        // initial obelisk health value
        g.ents[ent].s.modelindex2 = 0xff;
        g.ents[ent].s.frame = 0;
    }
    if g.cv.g_gametype.integer == GT_HARVESTER as c_int {
        let obelisk = SpawnObelisk(&origin, TEAM_RED as c_int, spawnflags, g);
        g.ents[obelisk].activator = EntIdx::some(ent);
    }
    g.ents[ent].s.modelindex = TEAM_RED as c_int;
    trap_LinkEntity(&mut g.ents[ent]);
}

/*QUAKED team_blueobelisk (0 0 1) (-16 -16 0) (16 16 88)
*/
#[cfg(missionpack)]
pub fn SP_team_blueobelisk(ent: EntNum, g: &mut Game) {
    if g.cv.g_gametype.integer <= GT_TEAM as c_int {
        G_FreeEntity(ent, g);
        return;
    }
    g.ents[ent].s.eType = ET_TEAM as c_int;
    let origin = g.ents[ent].s.origin;
    let spawnflags = g.ents[ent].spawnflags;
    if g.cv.g_gametype.integer == GT_OBELISK as c_int {
        let obelisk = SpawnObelisk(&origin, TEAM_BLUE as c_int, spawnflags, g);
        g.ents[obelisk].activator = EntIdx::some(ent);
        // initial obelisk health value
        g.ents[ent].s.modelindex2 = 0xff;
        g.ents[ent].s.frame = 0;
    }
    if g.cv.g_gametype.integer == GT_HARVESTER as c_int {
        let obelisk = SpawnObelisk(&origin, TEAM_BLUE as c_int, spawnflags, g);
        g.ents[obelisk].activator = EntIdx::some(ent);
    }
    g.ents[ent].s.modelindex = TEAM_BLUE as c_int;
    trap_LinkEntity(&mut g.ents[ent]);
}

/*QUAKED team_neutralobelisk (0 0 1) (-16 -16 0) (16 16 88)
*/
#[cfg(missionpack)]
pub fn SP_team_neutralobelisk(ent: EntNum, g: &mut Game) {
    if g.cv.g_gametype.integer != GT_1FCTF as c_int && g.cv.g_gametype.integer != GT_HARVESTER as c_int {
        G_FreeEntity(ent, g);
        return;
    }
    g.ents[ent].s.eType = ET_TEAM as c_int;
    if g.cv.g_gametype.integer == GT_HARVESTER as c_int {
        let origin = g.ents[ent].s.origin;
        let spawnflags = g.ents[ent].spawnflags;
        let obelisk = SpawnObelisk(&origin, TEAM_FREE as c_int, spawnflags, g);
        g.neutralObelisk = EntIdx::some(obelisk);
        g.ents[obelisk].spawnflags = TEAM_FREE as c_int;
    }
    g.ents[ent].s.modelindex = TEAM_FREE as c_int;
    trap_LinkEntity(&mut g.ents[ent]);
}

/*
================
CheckObeliskAttack
================
*/
#[cfg(missionpack)]
pub fn CheckObeliskAttack(obelisk: EntNum, attacker: EntNum, g: &mut Game) -> qboolean {
    // if this really is an obelisk
    if g.ents[obelisk].die.map(|f| f as *const () as usize) != Some(ObeliskDie as *const () as usize) {
        return qfalse;
    }

    // if the attacker is a client
    let Some(acl) = g.ents[attacker].client.get() else {
        return qfalse;
    };

    // if the obelisk is on the same team as the attacker then don't hurt it
    if g.ents[obelisk].spawnflags == g.clients[acl].sess.sessionTeam {
        return qtrue;
    }

    // obelisk may be hurt

    // if not played any sounds recently
    let spawnflags = g.ents[obelisk].spawnflags;
    if (spawnflags == TEAM_RED as c_int
        && g.teamgame.redObeliskAttackedTime < g.level.time.wrapping_sub(OVERLOAD_ATTACK_BASE_SOUND_TIME))
        || (spawnflags == TEAM_BLUE as c_int
            && g.teamgame.blueObeliskAttackedTime < g.level.time.wrapping_sub(OVERLOAD_ATTACK_BASE_SOUND_TIME))
    {
        // tell which obelisk is under attack
        let trbase = g.ents[obelisk].s.pos.trBase;
        let te = G_TempEntity(&trbase, EV_GLOBAL_TEAM_SOUND as c_int, g);
        if spawnflags == TEAM_RED as c_int {
            g.ents[te].s.eventParm = GTS_REDOBELISK_ATTACKED as c_int;
            g.teamgame.redObeliskAttackedTime = g.level.time;
        } else {
            g.ents[te].s.eventParm = GTS_BLUEOBELISK_ATTACKED as c_int;
            g.teamgame.blueObeliskAttackedTime = g.level.time;
        }
        g.ents[te].r.svFlags |= SVF_BROADCAST;
    }

    qfalse
}


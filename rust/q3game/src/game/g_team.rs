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
pub type teamgame_t = teamgame_s;

#[no_mangle]
pub static mut teamgame: teamgame_t = unsafe { core::mem::zeroed() };

#[no_mangle]
pub static mut neutralObelisk: *mut gentity_t = null_mut();

/// FOFS(x): the offset of a gentity_t field
macro_rules! FOFS {
    ($f:ident) => {
        core::mem::offset_of!(gentity_t, $f) as c_int
    };
}

extern "C" {
    // PrintMsg is defined below (mod def); Rust calls it through this.
    fn PrintMsg(ent: *mut gentity_t, fmt: *const c_char, ...);
    // TeamplayInfoMessage sorts with libc's qsort, as the C.
    fn qsort(base: *mut c_void, nmemb: usize, size: usize, compar: Option<unsafe extern "C" fn(*const c_void, *const c_void) -> c_int>);
}

// The C's message formats `"%s" S_COLOR_WHITE " ..."` are written below
// with S_COLOR_WHITE spelled out: "%s^7 ...".

#[no_mangle]
pub unsafe extern "C" fn Team_InitGame() {
    memset(addr_of_mut!(teamgame) as *mut c_void, 0, size_of::<teamgame_t>());

    match g_gametype.integer {
        GT_CTF => {
            teamgame.blueStatus = -1; // Invalid to force update
            teamgame.redStatus = teamgame.blueStatus;
            Team_SetFlagStatus(TEAM_RED as c_int, FLAG_ATBASE);
            Team_SetFlagStatus(TEAM_BLUE as c_int, FLAG_ATBASE);
        }
        #[cfg(missionpack)]
        GT_1FCTF => {
            teamgame.flagStatus = -1; // Invalid to force update
            Team_SetFlagStatus(TEAM_FREE as c_int, FLAG_ATBASE);
        }
        _ => {}
    }
}

#[no_mangle]
pub extern "C" fn OtherTeam(team: c_int) -> c_int {
    if team == TEAM_RED as c_int {
        return TEAM_BLUE as c_int;
    } else if team == TEAM_BLUE as c_int {
        return TEAM_RED as c_int;
    }
    team
}

#[no_mangle]
pub extern "C" fn TeamName(team: c_int) -> *const c_char {
    if team == TEAM_RED as c_int {
        return c!("RED");
    } else if team == TEAM_BLUE as c_int {
        return c!("BLUE");
    } else if team == TEAM_SPECTATOR as c_int {
        return c!("SPECTATOR");
    }
    c!("FREE")
}

#[no_mangle]
pub extern "C" fn OtherTeamName(team: c_int) -> *const c_char {
    if team == TEAM_RED as c_int {
        return c!("BLUE");
    } else if team == TEAM_BLUE as c_int {
        return c!("RED");
    } else if team == TEAM_SPECTATOR as c_int {
        return c!("SPECTATOR");
    }
    c!("FREE")
}

#[no_mangle]
pub extern "C" fn TeamColorString(team: c_int) -> *const c_char {
    if team == TEAM_RED as c_int {
        return S_COLOR_RED.as_ptr() as *const c_char;
    } else if team == TEAM_BLUE as c_int {
        return S_COLOR_BLUE.as_ptr() as *const c_char;
    } else if team == TEAM_SPECTATOR as c_int {
        return S_COLOR_YELLOW.as_ptr() as *const c_char;
    }
    S_COLOR_WHITE.as_ptr() as *const c_char
}

// NULL for everyone
unsafe extern "C" fn PrintMsg_v(ent: *mut gentity_t, fmt: *const c_char, ap: VaList) {
    let mut msg = [0 as c_char; 1024];

    // the C's vsprintf runs over msg before this check (see the module doc)
    if vsnprintf(msg.as_mut_ptr(), size_of_val(&msg), fmt, ap) as usize > size_of_val(&msg) {
        G_Error(c!("PrintMsg overrun"));
    }

    // double quotes are bad
    loop {
        let p = strchr(msg.as_ptr(), b'"' as c_int);
        if p.is_null() {
            break;
        }
        *p = b'\'' as c_char;
    }

    trap_SendServerCommand(
        if ent.is_null() { -1 } else { ent.offset_from(addr_of_mut!(g_entities) as *mut gentity_t) as c_int },
        va(c!("print \"%s\""), msg.as_ptr()),
    );
}

mod def {
    q3shared::variadic!(PrintMsg / 2 => super::PrintMsg_v);
}

/*
==============
AddTeamScore

 used for gametype > GT_TEAM
 for gametype GT_TEAM the level.teamScores is updated in AddScore in g_combat.c
==============
*/
#[no_mangle]
pub unsafe extern "C" fn AddTeamScore(origin: *mut vec_t, team: c_int, score: c_int) {
    let te = G_TempEntity(origin, EV_GLOBAL_TEAM_SOUND as c_int);
    (*te).r.svFlags |= SVF_BROADCAST;

    let red = level.teamScores[TEAM_RED as usize];
    let blue = level.teamScores[TEAM_BLUE as usize];
    if team == TEAM_RED as c_int {
        if red.wrapping_add(score) == blue {
            //teams are tied sound
            (*te).s.eventParm = GTS_TEAMS_ARE_TIED as c_int;
        } else if red <= blue && red.wrapping_add(score) > blue {
            // red took the lead sound
            (*te).s.eventParm = GTS_REDTEAM_TOOK_LEAD as c_int;
        } else {
            // red scored sound
            (*te).s.eventParm = GTS_REDTEAM_SCORED as c_int;
        }
    } else if blue.wrapping_add(score) == red {
        //teams are tied sound
        (*te).s.eventParm = GTS_TEAMS_ARE_TIED as c_int;
    } else if blue <= red && blue.wrapping_add(score) > red {
        // blue took the lead sound
        (*te).s.eventParm = GTS_BLUETEAM_TOOK_LEAD as c_int;
    } else {
        // blue scored sound
        (*te).s.eventParm = GTS_BLUETEAM_SCORED as c_int;
    }
    let s = addr_of_mut!(level.teamScores[0]).offset(team as isize);
    *s = (*s).wrapping_add(score);
}

/*
==============
OnSameTeam
==============
*/
#[no_mangle]
pub unsafe extern "C" fn OnSameTeam(ent1: *mut gentity_t, ent2: *mut gentity_t) -> qboolean {
    if (*ent1).client.is_null() || (*ent2).client.is_null() {
        return qfalse;
    }

    if g_gametype.integer < GT_TEAM as c_int {
        return qfalse;
    }

    if (*(*ent1).client).sess.sessionTeam == (*(*ent2).client).sess.sessionTeam {
        return qtrue;
    }

    qfalse
}

static ctfFlagStatusRemap: [c_char; 5] = [b'0' as c_char, b'1' as c_char, b'*' as c_char, b'*' as c_char, b'2' as c_char];
static oneFlagStatusRemap: [c_char; 5] = [b'0' as c_char, b'1' as c_char, b'2' as c_char, b'3' as c_char, b'4' as c_char];

/// `table[status]`. A status outside the table (the -1 Team_InitGame
/// stores, see the module doc) reads outside it in the C; here it gives
/// 0, which ends the configstring there.
fn flag_status_char(table: &[c_char; 5], status: flagStatus_t) -> c_char {
    match table.get(status as u32 as usize) {
        Some(&c) => c,
        None => 0,
    }
}

#[no_mangle]
pub unsafe extern "C" fn Team_SetFlagStatus(team: c_int, status: flagStatus_t) {
    let mut modified: qboolean = qfalse;

    match team {
        TEAM_RED => {
            // CTF
            if teamgame.redStatus != status {
                teamgame.redStatus = status;
                modified = qtrue;
            }
        }

        TEAM_BLUE => {
            // CTF
            if teamgame.blueStatus != status {
                teamgame.blueStatus = status;
                modified = qtrue;
            }
        }

        TEAM_FREE => {
            // One Flag CTF
            if teamgame.flagStatus != status {
                teamgame.flagStatus = status;
                modified = qtrue;
            }
        }
        _ => {}
    }

    if modified != 0 {
        let mut st = [0 as c_char; 4];

        if g_gametype.integer == GT_CTF as c_int {
            st[0] = flag_status_char(&ctfFlagStatusRemap, teamgame.redStatus);
            st[1] = flag_status_char(&ctfFlagStatusRemap, teamgame.blueStatus);
            st[2] = 0;
        } else {
            // GT_1FCTF
            st[0] = flag_status_char(&oneFlagStatusRemap, teamgame.flagStatus);
            st[1] = 0;
        }

        trap_SetConfigstring(CS_FLAGSTATUS, st.as_ptr());
    }
}

#[no_mangle]
pub unsafe extern "C" fn Team_CheckDroppedItem(dropped: *mut gentity_t) {
    if (*(*dropped).item).giTag == PW_REDFLAG as c_int {
        Team_SetFlagStatus(TEAM_RED as c_int, FLAG_DROPPED);
    } else if (*(*dropped).item).giTag == PW_BLUEFLAG as c_int {
        Team_SetFlagStatus(TEAM_BLUE as c_int, FLAG_DROPPED);
    } else if (*(*dropped).item).giTag == PW_NEUTRALFLAG as c_int {
        Team_SetFlagStatus(TEAM_FREE as c_int, FLAG_DROPPED);
    }
}

/*
================
Team_ForceGesture
================
*/
#[no_mangle]
pub unsafe extern "C" fn Team_ForceGesture(team: c_int) {
    let ents = addr_of_mut!(g_entities) as *mut gentity_t;
    let mut i: c_int = 0;
    while i < MAX_CLIENTS {
        let ent = ents.add(i as usize);
        i += 1;
        if (*ent).inuse == 0 {
            continue;
        }
        if (*ent).client.is_null() {
            continue;
        }
        if (*(*ent).client).sess.sessionTeam != team {
            continue;
        }
        //
        (*ent).flags |= FL_FORCE_GESTURE;
    }
}

/// The award bits a new award sprite replaces.
const EF_AWARDS: c_int =
    EF_AWARD_IMPRESSIVE | EF_AWARD_EXCELLENT | EF_AWARD_GAUNTLET | EF_AWARD_ASSIST | EF_AWARD_DEFEND | EF_AWARD_CAP;

/*
================
Team_FragBonuses

Calculate the bonuses for flag defense, flag carrier defense, etc.
Note that bonuses are not cumulative.  You get one, they are in importance
order.
================
*/
#[no_mangle]
pub unsafe extern "C" fn Team_FragBonuses(targ: *mut gentity_t, _inflictor: *mut gentity_t, attacker: *mut gentity_t) {
    let ents = addr_of_mut!(g_entities) as *mut gentity_t;
    let mut i: c_int;
    let mut ent: *mut gentity_t;
    let flag_pw: c_int;
    let mut enemy_flag_pw: c_int;
    #[cfg_attr(not(missionpack), allow(unused_mut))]
    let mut tokens: c_int;
    let mut flag: *mut gentity_t;
    let mut carrier: *mut gentity_t = null_mut();
    let c: *const c_char;
    let mut v1: vec3_t = [0.0; 3];
    let mut v2: vec3_t = [0.0; 3];
    let mut team: c_int;

    // no bonus for fragging yourself or team mates
    if (*targ).client.is_null() || (*attacker).client.is_null() || targ == attacker || OnSameTeam(targ, attacker) != 0 {
        return;
    }
    let tcl = (*targ).client;
    let acl = (*attacker).client;

    team = (*tcl).sess.sessionTeam;
    let otherteam = OtherTeam((*tcl).sess.sessionTeam);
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

    if g_gametype.integer == GT_1FCTF as c_int {
        enemy_flag_pw = PW_NEUTRALFLAG as c_int;
    }

    // did the attacker frag the flag carrier?
    tokens = 0;
    #[cfg(missionpack)]
    if g_gametype.integer == GT_HARVESTER as c_int {
        tokens = (*tcl).ps.generic1;
    }
    if (*tcl).ps.powerups[enemy_flag_pw as usize] != 0 {
        (*acl).pers.teamState.lastfraggedcarrier = level.time as f32;
        AddScore(attacker, (*targ).r.currentOrigin.as_mut_ptr(), CTF_FRAG_CARRIER_BONUS);
        (*acl).pers.teamState.fragcarrier = (*acl).pers.teamState.fragcarrier.wrapping_add(1);
        PrintMsg(null_mut(), c!("%s^7 fragged %s's flag carrier!\n"), (*acl).pers.netname.as_ptr(), TeamName(team));

        // the target had the flag, clear the hurt carrier
        // field on the other team
        i = 0;
        while i < g_maxclients.integer {
            ent = ents.offset(i as isize);
            if (*ent).inuse != 0 && (*(*ent).client).sess.sessionTeam == otherteam {
                (*(*ent).client).pers.teamState.lasthurtcarrier = 0.0;
            }
            i += 1;
        }
        return;
    }

    // did the attacker frag a head carrier? other->client->ps.generic1
    if tokens != 0 {
        (*acl).pers.teamState.lastfraggedcarrier = level.time as f32;
        AddScore(
            attacker,
            (*targ).r.currentOrigin.as_mut_ptr(),
            CTF_FRAG_CARRIER_BONUS.wrapping_mul(tokens).wrapping_mul(tokens),
        );
        (*acl).pers.teamState.fragcarrier = (*acl).pers.teamState.fragcarrier.wrapping_add(1);
        PrintMsg(null_mut(), c!("%s^7 fragged %s's skull carrier!\n"), (*acl).pers.netname.as_ptr(), TeamName(team));

        // the target had the flag, clear the hurt carrier
        // field on the other team
        i = 0;
        while i < g_maxclients.integer {
            ent = ents.offset(i as isize);
            if (*ent).inuse != 0 && (*(*ent).client).sess.sessionTeam == otherteam {
                (*(*ent).client).pers.teamState.lasthurtcarrier = 0.0;
            }
            i += 1;
        }
        return;
    }

    if (*tcl).pers.teamState.lasthurtcarrier != 0.0
        && (level.time as f32 - (*tcl).pers.teamState.lasthurtcarrier) < CTF_CARRIER_DANGER_PROTECT_TIMEOUT as f32
        && (*acl).ps.powerups[flag_pw as usize] == 0
    {
        // attacker is on the same team as the flag carrier and
        // fragged a guy who hurt our flag carrier
        AddScore(attacker, (*targ).r.currentOrigin.as_mut_ptr(), CTF_CARRIER_DANGER_PROTECT_BONUS);

        (*acl).pers.teamState.carrierdefense = (*acl).pers.teamState.carrierdefense.wrapping_add(1);
        (*tcl).pers.teamState.lasthurtcarrier = 0.0;

        let p = &mut (*acl).ps.persistant[PERS_DEFEND_COUNT as usize];
        *p = (*p).wrapping_add(1);
        team = (*acl).sess.sessionTeam;
        let _ = team;
        // add the sprite over the player's head
        (*acl).ps.eFlags &= !EF_AWARDS;
        (*acl).ps.eFlags |= EF_AWARD_DEFEND;
        (*acl).rewardTime = level.time.wrapping_add(REWARD_SPRITE_TIME);

        return;
    }

    if (*tcl).pers.teamState.lasthurtcarrier != 0.0
        && (level.time as f32 - (*tcl).pers.teamState.lasthurtcarrier) < CTF_CARRIER_DANGER_PROTECT_TIMEOUT as f32
    {
        // attacker is on the same team as the skull carrier and
        AddScore(attacker, (*targ).r.currentOrigin.as_mut_ptr(), CTF_CARRIER_DANGER_PROTECT_BONUS);

        (*acl).pers.teamState.carrierdefense = (*acl).pers.teamState.carrierdefense.wrapping_add(1);
        (*tcl).pers.teamState.lasthurtcarrier = 0.0;

        let p = &mut (*acl).ps.persistant[PERS_DEFEND_COUNT as usize];
        *p = (*p).wrapping_add(1);
        team = (*acl).sess.sessionTeam;
        let _ = team;
        // add the sprite over the player's head
        (*acl).ps.eFlags &= !EF_AWARDS;
        (*acl).ps.eFlags |= EF_AWARD_DEFEND;
        (*acl).rewardTime = level.time.wrapping_add(REWARD_SPRITE_TIME);

        return;
    }

    // flag and flag carrier area defense bonuses

    // we have to find the flag and carrier entities

    #[cfg(missionpack)]
    let mp_obelisk = g_gametype.integer == GT_OBELISK as c_int || g_gametype.integer == GT_HARVESTER as c_int;
    #[cfg(not(missionpack))]
    let mp_obelisk = false;
    if mp_obelisk {
        if g_gametype.integer == GT_OBELISK as c_int {
            // find the team obelisk
            match (*acl).sess.sessionTeam {
                TEAM_RED => c = c!("team_redobelisk"),
                TEAM_BLUE => c = c!("team_blueobelisk"),
                _ => return,
            }
        } else {
            // GT_HARVESTER
            // find the center obelisk
            c = c!("team_neutralobelisk");
        }
    } else {
        // find the flag
        match (*acl).sess.sessionTeam {
            TEAM_RED => c = c!("team_CTF_redflag"),
            TEAM_BLUE => c = c!("team_CTF_blueflag"),
            _ => return,
        }
        // find attacker's team's flag carrier
        i = 0;
        while i < g_maxclients.integer {
            carrier = ents.offset(i as isize);
            if (*carrier).inuse != 0 && (*(*carrier).client).ps.powerups[flag_pw as usize] != 0 {
                break;
            }
            carrier = null_mut();
            i += 1;
        }
    }
    flag = null_mut();
    loop {
        flag = G_Find(flag, FOFS!(classname), c);
        if flag.is_null() {
            break;
        }
        if (*flag).flags & FL_DROPPED_ITEM == 0 {
            break;
        }
    }

    if flag.is_null() {
        return; // can't find attacker's flag
    }

    // ok we have the attackers flag and a pointer to the carrier

    // check to see if we are defending the base's flag
    VectorSubtract((*targ).r.currentOrigin.as_ptr(), (*flag).r.currentOrigin.as_ptr(), v1.as_mut_ptr());
    VectorSubtract((*attacker).r.currentOrigin.as_ptr(), (*flag).r.currentOrigin.as_ptr(), v2.as_mut_ptr());

    if ((VectorLength(v1.as_ptr()) < CTF_TARGET_PROTECT_RADIUS as f32
        && trap_InPVS((*flag).r.currentOrigin.as_ptr(), (*targ).r.currentOrigin.as_ptr()) != 0)
        || (VectorLength(v2.as_ptr()) < CTF_TARGET_PROTECT_RADIUS as f32
            && trap_InPVS((*flag).r.currentOrigin.as_ptr(), (*attacker).r.currentOrigin.as_ptr()) != 0))
        && (*acl).sess.sessionTeam != (*tcl).sess.sessionTeam
    {
        // we defended the base flag
        AddScore(attacker, (*targ).r.currentOrigin.as_mut_ptr(), CTF_FLAG_DEFENSE_BONUS);
        (*acl).pers.teamState.basedefense = (*acl).pers.teamState.basedefense.wrapping_add(1);

        let p = &mut (*acl).ps.persistant[PERS_DEFEND_COUNT as usize];
        *p = (*p).wrapping_add(1);
        // add the sprite over the player's head
        (*acl).ps.eFlags &= !EF_AWARDS;
        (*acl).ps.eFlags |= EF_AWARD_DEFEND;
        (*acl).rewardTime = level.time.wrapping_add(REWARD_SPRITE_TIME);

        return;
    }

    if !carrier.is_null() && carrier != attacker {
        VectorSubtract((*targ).r.currentOrigin.as_ptr(), (*carrier).r.currentOrigin.as_ptr(), v1.as_mut_ptr());
        VectorSubtract((*attacker).r.currentOrigin.as_ptr(), (*carrier).r.currentOrigin.as_ptr(), v1.as_mut_ptr());

        if ((VectorLength(v1.as_ptr()) < CTF_ATTACKER_PROTECT_RADIUS as f32
            && trap_InPVS((*carrier).r.currentOrigin.as_ptr(), (*targ).r.currentOrigin.as_ptr()) != 0)
            || (VectorLength(v2.as_ptr()) < CTF_ATTACKER_PROTECT_RADIUS as f32
                && trap_InPVS((*carrier).r.currentOrigin.as_ptr(), (*attacker).r.currentOrigin.as_ptr()) != 0))
            && (*acl).sess.sessionTeam != (*tcl).sess.sessionTeam
        {
            AddScore(attacker, (*targ).r.currentOrigin.as_mut_ptr(), CTF_CARRIER_PROTECT_BONUS);
            (*acl).pers.teamState.carrierdefense = (*acl).pers.teamState.carrierdefense.wrapping_add(1);

            let p = &mut (*acl).ps.persistant[PERS_DEFEND_COUNT as usize];
            *p = (*p).wrapping_add(1);
            // add the sprite over the player's head
            (*acl).ps.eFlags &= !EF_AWARDS;
            (*acl).ps.eFlags |= EF_AWARD_DEFEND;
            (*acl).rewardTime = level.time.wrapping_add(REWARD_SPRITE_TIME);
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
#[no_mangle]
pub unsafe extern "C" fn Team_CheckHurtCarrier(targ: *mut gentity_t, attacker: *mut gentity_t) {
    let flag_pw: c_int;

    if (*targ).client.is_null() || (*attacker).client.is_null() {
        return;
    }
    let tcl = (*targ).client;
    let acl = (*attacker).client;

    if (*tcl).sess.sessionTeam == TEAM_RED as c_int {
        flag_pw = PW_BLUEFLAG as c_int;
    } else {
        flag_pw = PW_REDFLAG as c_int;
    }

    // flags
    if (*tcl).ps.powerups[flag_pw as usize] != 0 && (*tcl).sess.sessionTeam != (*acl).sess.sessionTeam {
        (*acl).pers.teamState.lasthurtcarrier = level.time as f32;
    }

    // skulls
    if (*tcl).ps.generic1 != 0 && (*tcl).sess.sessionTeam != (*acl).sess.sessionTeam {
        (*acl).pers.teamState.lasthurtcarrier = level.time as f32;
    }
}

#[no_mangle]
pub unsafe extern "C" fn Team_ResetFlag(team: c_int) -> *mut gentity_t {
    let c: *const c_char;
    let mut ent: *mut gentity_t;
    let mut rent: *mut gentity_t = null_mut();

    match team {
        TEAM_RED => c = c!("team_CTF_redflag"),
        TEAM_BLUE => c = c!("team_CTF_blueflag"),
        TEAM_FREE => c = c!("team_CTF_neutralflag"),
        _ => return null_mut(),
    }

    ent = null_mut();
    loop {
        ent = G_Find(ent, FOFS!(classname), c);
        if ent.is_null() {
            break;
        }
        if (*ent).flags & FL_DROPPED_ITEM != 0 {
            G_FreeEntity(ent);
        } else {
            rent = ent;
            RespawnItem(ent);
        }
    }

    Team_SetFlagStatus(team, FLAG_ATBASE);

    rent
}

#[no_mangle]
pub unsafe extern "C" fn Team_ResetFlags() {
    if g_gametype.integer == GT_CTF as c_int {
        Team_ResetFlag(TEAM_RED as c_int);
        Team_ResetFlag(TEAM_BLUE as c_int);
    } else {
        #[cfg(missionpack)]
        if g_gametype.integer == GT_1FCTF as c_int {
            Team_ResetFlag(TEAM_FREE as c_int);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn Team_ReturnFlagSound(ent: *mut gentity_t, team: c_int) {
    if ent.is_null() {
        G_Printf(c!("Warning:  NULL passed to Team_ReturnFlagSound\n"));
        return;
    }

    let te = G_TempEntity((*ent).s.pos.trBase.as_mut_ptr(), EV_GLOBAL_TEAM_SOUND as c_int);
    if team == TEAM_BLUE as c_int {
        (*te).s.eventParm = GTS_RED_RETURN as c_int;
    } else {
        (*te).s.eventParm = GTS_BLUE_RETURN as c_int;
    }
    (*te).r.svFlags |= SVF_BROADCAST;
}

#[no_mangle]
pub unsafe extern "C" fn Team_TakeFlagSound(ent: *mut gentity_t, team: c_int) {
    if ent.is_null() {
        G_Printf(c!("Warning:  NULL passed to Team_TakeFlagSound\n"));
        return;
    }

    // only play sound when the flag was at the base
    // or not picked up the last 10 seconds
    match team {
        TEAM_RED => {
            if teamgame.blueStatus != FLAG_ATBASE {
                if teamgame.blueTakenTime > level.time.wrapping_sub(10000) {
                    return;
                }
            }
            teamgame.blueTakenTime = level.time;
        }

        TEAM_BLUE => {
            // CTF
            if teamgame.redStatus != FLAG_ATBASE {
                if teamgame.redTakenTime > level.time.wrapping_sub(10000) {
                    return;
                }
            }
            teamgame.redTakenTime = level.time;
        }
        _ => {}
    }

    let te = G_TempEntity((*ent).s.pos.trBase.as_mut_ptr(), EV_GLOBAL_TEAM_SOUND as c_int);
    if team == TEAM_BLUE as c_int {
        (*te).s.eventParm = GTS_RED_TAKEN as c_int;
    } else {
        (*te).s.eventParm = GTS_BLUE_TAKEN as c_int;
    }
    (*te).r.svFlags |= SVF_BROADCAST;
}

#[no_mangle]
pub unsafe extern "C" fn Team_CaptureFlagSound(ent: *mut gentity_t, team: c_int) {
    if ent.is_null() {
        G_Printf(c!("Warning:  NULL passed to Team_CaptureFlagSound\n"));
        return;
    }

    let te = G_TempEntity((*ent).s.pos.trBase.as_mut_ptr(), EV_GLOBAL_TEAM_SOUND as c_int);
    if team == TEAM_BLUE as c_int {
        (*te).s.eventParm = GTS_BLUE_CAPTURE as c_int;
    } else {
        (*te).s.eventParm = GTS_RED_CAPTURE as c_int;
    }
    (*te).r.svFlags |= SVF_BROADCAST;
}

#[no_mangle]
pub unsafe extern "C" fn Team_ReturnFlag(team: c_int) {
    Team_ReturnFlagSound(Team_ResetFlag(team), team);
    if team == TEAM_FREE as c_int {
        PrintMsg(null_mut(), c!("The flag has returned!\n"));
    } else {
        PrintMsg(null_mut(), c!("The %s flag has returned!\n"), TeamName(team));
    }
}

#[no_mangle]
pub unsafe extern "C" fn Team_FreeEntity(ent: *mut gentity_t) {
    if (*(*ent).item).giTag == PW_REDFLAG as c_int {
        Team_ReturnFlag(TEAM_RED as c_int);
    } else if (*(*ent).item).giTag == PW_BLUEFLAG as c_int {
        Team_ReturnFlag(TEAM_BLUE as c_int);
    } else if (*(*ent).item).giTag == PW_NEUTRALFLAG as c_int {
        Team_ReturnFlag(TEAM_FREE as c_int);
    }
}

/*
==============
Team_DroppedFlagThink

Automatically set in Launch_Item if the item is one of the flags

Flags are unique in that if they are dropped, the base flag must be respawned when they time out
==============
*/
#[no_mangle]
pub unsafe extern "C" fn Team_DroppedFlagThink(ent: *mut gentity_t) {
    let mut team: c_int = TEAM_FREE as c_int;

    if (*(*ent).item).giTag == PW_REDFLAG as c_int {
        team = TEAM_RED as c_int;
    } else if (*(*ent).item).giTag == PW_BLUEFLAG as c_int {
        team = TEAM_BLUE as c_int;
    } else if (*(*ent).item).giTag == PW_NEUTRALFLAG as c_int {
        team = TEAM_FREE as c_int;
    }

    Team_ReturnFlagSound(Team_ResetFlag(team), team);
    // Reset Flag will delete this entity
}

/*
==============
Team_DroppedFlagThink
==============
*/
#[no_mangle]
pub unsafe extern "C" fn Team_TouchOurFlag(ent: *mut gentity_t, other: *mut gentity_t, team: c_int) -> c_int {
    let ents = addr_of_mut!(g_entities) as *mut gentity_t;
    let cl: *mut gclient_t = (*other).client;
    let enemy_flag: c_int;

    #[cfg(missionpack)]
    let one_flag = g_gametype.integer == GT_1FCTF as c_int;
    #[cfg(not(missionpack))]
    let one_flag = false;
    if one_flag {
        enemy_flag = PW_NEUTRALFLAG as c_int;
    } else {
        if (*cl).sess.sessionTeam == TEAM_RED as c_int {
            enemy_flag = PW_BLUEFLAG as c_int;
        } else {
            enemy_flag = PW_REDFLAG as c_int;
        }

        if (*ent).flags & FL_DROPPED_ITEM != 0 {
            // hey, its not home.  return it by teleporting it back
            PrintMsg(null_mut(), c!("%s^7 returned the %s flag!\n"), (*cl).pers.netname.as_ptr(), TeamName(team));
            AddScore(other, (*ent).r.currentOrigin.as_mut_ptr(), CTF_RECOVERY_BONUS);
            let ocl = (*other).client;
            (*ocl).pers.teamState.flagrecovery = (*ocl).pers.teamState.flagrecovery.wrapping_add(1);
            (*ocl).pers.teamState.lastreturnedflag = level.time as f32;
            //ResetFlag will remove this entity!  We must return zero
            Team_ReturnFlagSound(Team_ResetFlag(team), team);
            return 0;
        }
    }

    // the flag is at home base.  if the player has the enemy
    // flag, he's just won!
    if (*cl).ps.powerups[enemy_flag as usize] == 0 {
        return 0; // We don't have the flag
    }
    if one_flag {
        PrintMsg(null_mut(), c!("%s^7 captured the flag!\n"), (*cl).pers.netname.as_ptr());
    } else {
        PrintMsg(
            null_mut(),
            c!("%s^7 captured the %s flag!\n"),
            (*cl).pers.netname.as_ptr(),
            TeamName(OtherTeam(team)),
        );
    }

    (*cl).ps.powerups[enemy_flag as usize] = 0;

    teamgame.last_flag_capture = level.time as f32;
    teamgame.last_capture_team = team;

    let ocl = (*other).client;
    // Increase the team's score
    AddTeamScore((*ent).s.pos.trBase.as_mut_ptr(), (*ocl).sess.sessionTeam, 1);
    Team_ForceGesture((*ocl).sess.sessionTeam);

    (*ocl).pers.teamState.captures = (*ocl).pers.teamState.captures.wrapping_add(1);
    // add the sprite over the player's head
    (*ocl).ps.eFlags &= !EF_AWARDS;
    (*ocl).ps.eFlags |= EF_AWARD_CAP;
    (*ocl).rewardTime = level.time.wrapping_add(REWARD_SPRITE_TIME);
    let p = &mut (*ocl).ps.persistant[PERS_CAPTURES as usize];
    *p = (*p).wrapping_add(1);

    // other gets another 10 frag bonus
    AddScore(other, (*ent).r.currentOrigin.as_mut_ptr(), CTF_CAPTURE_BONUS);

    Team_CaptureFlagSound(ent, team);

    // Ok, let's do the player loop, hand out the bonuses
    let mut i: c_int = 0;
    while i < g_maxclients.integer {
        let player = ents.offset(i as isize);
        i += 1;
        if (*player).inuse == 0 {
            continue;
        }
        let pcl = (*player).client;

        if (*pcl).sess.sessionTeam != (*cl).sess.sessionTeam {
            (*pcl).pers.teamState.lasthurtcarrier = -5.0;
        } else if (*pcl).sess.sessionTeam == (*cl).sess.sessionTeam {
            if player != other {
                AddScore(player, (*ent).r.currentOrigin.as_mut_ptr(), CTF_TEAM_BONUS);
            }
            // award extra points for capture assists
            if (*pcl).pers.teamState.lastreturnedflag + CTF_RETURN_FLAG_ASSIST_TIMEOUT as f32 > level.time as f32 {
                AddScore(player, (*ent).r.currentOrigin.as_mut_ptr(), CTF_RETURN_FLAG_ASSIST_BONUS);
                (*ocl).pers.teamState.assists = (*ocl).pers.teamState.assists.wrapping_add(1);

                let p = &mut (*pcl).ps.persistant[PERS_ASSIST_COUNT as usize];
                *p = (*p).wrapping_add(1);
                // add the sprite over the player's head
                (*pcl).ps.eFlags &= !EF_AWARDS;
                (*pcl).ps.eFlags |= EF_AWARD_ASSIST;
                (*pcl).rewardTime = level.time.wrapping_add(REWARD_SPRITE_TIME);
            } else if (*pcl).pers.teamState.lastfraggedcarrier + CTF_FRAG_CARRIER_ASSIST_TIMEOUT as f32 > level.time as f32 {
                AddScore(player, (*ent).r.currentOrigin.as_mut_ptr(), CTF_FRAG_CARRIER_ASSIST_BONUS);
                (*ocl).pers.teamState.assists = (*ocl).pers.teamState.assists.wrapping_add(1);
                let p = &mut (*pcl).ps.persistant[PERS_ASSIST_COUNT as usize];
                *p = (*p).wrapping_add(1);
                // add the sprite over the player's head
                (*pcl).ps.eFlags &= !EF_AWARDS;
                (*pcl).ps.eFlags |= EF_AWARD_ASSIST;
                (*pcl).rewardTime = level.time.wrapping_add(REWARD_SPRITE_TIME);
            }
        }
    }
    Team_ResetFlags();

    CalculateRanks();

    0 // Do not respawn this automatically
}

#[no_mangle]
pub unsafe extern "C" fn Team_TouchEnemyFlag(ent: *mut gentity_t, other: *mut gentity_t, team: c_int) -> c_int {
    let cl: *mut gclient_t = (*other).client;

    #[cfg(missionpack)]
    let one_flag = g_gametype.integer == GT_1FCTF as c_int;
    #[cfg(not(missionpack))]
    let one_flag = false;
    if one_flag {
        PrintMsg(null_mut(), c!("%s^7 got the flag!\n"), (*(*other).client).pers.netname.as_ptr());

        (*cl).ps.powerups[PW_NEUTRALFLAG as usize] = c_int::MAX; // flags never expire

        if team == TEAM_RED as c_int {
            Team_SetFlagStatus(TEAM_FREE as c_int, FLAG_TAKEN_RED);
        } else {
            Team_SetFlagStatus(TEAM_FREE as c_int, FLAG_TAKEN_BLUE);
        }
    } else {
        PrintMsg(
            null_mut(),
            c!("%s^7 got the %s flag!\n"),
            (*(*other).client).pers.netname.as_ptr(),
            TeamName(team),
        );

        if team == TEAM_RED as c_int {
            (*cl).ps.powerups[PW_REDFLAG as usize] = c_int::MAX; // flags never expire
        } else {
            (*cl).ps.powerups[PW_BLUEFLAG as usize] = c_int::MAX; // flags never expire
        }

        Team_SetFlagStatus(team, FLAG_TAKEN);
    }

    AddScore(other, (*ent).r.currentOrigin.as_mut_ptr(), CTF_FLAG_BONUS);
    (*cl).pers.teamState.flagsince = level.time as f32;
    Team_TakeFlagSound(ent, team);

    -1 // Do not respawn this automatically, but do delete it if it was FL_DROPPED
}

#[no_mangle]
pub unsafe extern "C" fn Pickup_Team(ent: *mut gentity_t, other: *mut gentity_t) -> c_int {
    let team: c_int;
    let cl: *mut gclient_t = (*other).client;

    #[cfg(missionpack)]
    {
        if g_gametype.integer == GT_OBELISK as c_int {
            // there are no team items that can be picked up in obelisk
            G_FreeEntity(ent);
            return 0;
        }

        if g_gametype.integer == GT_HARVESTER as c_int {
            // the only team items that can be picked up in harvester are the cubes
            if (*ent).spawnflags != (*cl).sess.sessionTeam {
                (*cl).ps.generic1 = (*cl).ps.generic1.wrapping_add(1);
            }
            G_FreeEntity(ent);
            return 0;
        }
    }
    // figure out what team this flag is
    if strcmp((*ent).classname, c!("team_CTF_redflag")) == 0 {
        team = TEAM_RED as c_int;
    } else if strcmp((*ent).classname, c!("team_CTF_blueflag")) == 0 {
        team = TEAM_BLUE as c_int;
    } else if cfg!(missionpack) && strcmp((*ent).classname, c!("team_CTF_neutralflag")) == 0 {
        team = TEAM_FREE as c_int;
    } else {
        PrintMsg(other, c!("Don't know what team the flag is on.\n"));
        return 0;
    }
    #[cfg(missionpack)]
    if g_gametype.integer == GT_1FCTF as c_int {
        if team == TEAM_FREE as c_int {
            return Team_TouchEnemyFlag(ent, other, (*cl).sess.sessionTeam);
        }
        if team != (*cl).sess.sessionTeam {
            return Team_TouchOurFlag(ent, other, (*cl).sess.sessionTeam);
        }
        return 0;
    }
    // GT_CTF
    if team == (*cl).sess.sessionTeam {
        return Team_TouchOurFlag(ent, other, team);
    }
    Team_TouchEnemyFlag(ent, other, team)
}

/*
===========
Team_GetLocation

Report a location for the player. Uses placed nearby target_location entities
============
*/
#[no_mangle]
pub unsafe extern "C" fn Team_GetLocation(ent: *mut gentity_t) -> *mut gentity_t {
    let mut best: *mut gentity_t;
    let mut bestlen: f32;
    let mut len: f32;
    let mut origin: vec3_t = [0.0; 3];

    best = null_mut();
    bestlen = (3.0 * 8192.0 * 8192.0) as f32;

    VectorCopy((*ent).r.currentOrigin.as_ptr(), origin.as_mut_ptr());

    let mut eloc = level.locationHead;
    while !eloc.is_null() {
        let e = &(*eloc).r.currentOrigin;
        len = (origin[0] - e[0]) * (origin[0] - e[0])
            + (origin[1] - e[1]) * (origin[1] - e[1])
            + (origin[2] - e[2]) * (origin[2] - e[2]);

        if len > bestlen {
            eloc = (*eloc).nextTrain;
            continue;
        }

        if trap_InPVS(origin.as_ptr(), (*eloc).r.currentOrigin.as_ptr()) == 0 {
            eloc = (*eloc).nextTrain;
            continue;
        }

        bestlen = len;
        best = eloc;
        eloc = (*eloc).nextTrain;
    }

    best
}

/*
===========
Team_GetLocation

Report a location for the player. Uses placed nearby target_location entities
============
*/
#[no_mangle]
pub unsafe extern "C" fn Team_GetLocationMsg(ent: *mut gentity_t, loc: *mut c_char, loclen: c_int) -> qboolean {
    let best = Team_GetLocation(ent);

    if best.is_null() {
        return qfalse;
    }

    if (*best).count != 0 {
        if (*best).count < 0 {
            (*best).count = 0;
        }
        if (*best).count > 7 {
            (*best).count = 7;
        }
        Com_sprintf(
            loc,
            loclen,
            c!("%c%c%s^7"),
            Q_COLOR_ESCAPE as c_int,
            (*best).count + b'0' as c_int,
            (*best).message,
        );
    } else {
        Com_sprintf(loc, loclen, c!("%s"), (*best).message);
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

#[no_mangle]
pub unsafe extern "C" fn SelectRandomTeamSpawnPoint(teamstate: c_int, team: team_t) -> *mut gentity_t {
    let mut spot: *mut gentity_t;
    let mut count: c_int;
    let mut spots: [*mut gentity_t; MAX_TEAM_SPAWN_POINTS] = [null_mut(); MAX_TEAM_SPAWN_POINTS];
    let classname: *const c_char;

    if teamstate == TEAM_BEGIN as c_int {
        if team == TEAM_RED {
            classname = c!("team_CTF_redplayer");
        } else if team == TEAM_BLUE {
            classname = c!("team_CTF_blueplayer");
        } else {
            return null_mut();
        }
    } else if team == TEAM_RED {
        classname = c!("team_CTF_redspawn");
    } else if team == TEAM_BLUE {
        classname = c!("team_CTF_bluespawn");
    } else {
        return null_mut();
    }
    count = 0;

    spot = null_mut();

    loop {
        spot = G_Find(spot, FOFS!(classname), classname);
        if spot.is_null() {
            break;
        }
        if SpotWouldTelefrag(spot) != 0 {
            continue;
        }
        spots[count as usize] = spot;
        count += 1;
        if count == MAX_TEAM_SPAWN_POINTS as c_int {
            break;
        }
    }

    if count == 0 {
        // no spots that won't telefrag
        return G_Find(null_mut(), FOFS!(classname), classname);
    }

    let selection = rand() % count;
    spots[selection as usize]
}

/*
===========
SelectCTFSpawnPoint

============
*/
#[no_mangle]
pub unsafe extern "C" fn SelectCTFSpawnPoint(team: team_t, teamstate: c_int, origin: *mut vec_t, angles: *mut vec_t) -> *mut gentity_t {
    let spot = SelectRandomTeamSpawnPoint(teamstate, team);

    if spot.is_null() {
        return SelectSpawnPoint(addr_of_mut!(vec3_origin) as *mut vec_t, origin, angles);
    }

    VectorCopy((*spot).s.origin.as_ptr(), origin);
    *origin.add(2) += 9.0;
    VectorCopy((*spot).s.angles.as_ptr(), angles);

    spot
}

/*---------------------------------------------------------------------------*/

unsafe extern "C" fn SortClients(a: *const c_void, b: *const c_void) -> c_int {
    (*(a as *const c_int)).wrapping_sub(*(b as *const c_int))
}

/*
==================
TeamplayLocationsMessage

Format:
	clientNum location health armor weapon powerups

==================
*/
#[no_mangle]
pub unsafe extern "C" fn TeamplayInfoMessage(ent: *mut gentity_t) {
    let ents = addr_of_mut!(g_entities) as *mut gentity_t;
    let mut entry = [0 as c_char; 1024];
    let mut string = [0 as c_char; 8192];
    let mut stringlength: c_int;
    let mut i: c_int;
    let mut j: c_int;
    let mut player: *mut gentity_t;
    let mut cnt: c_int;
    let mut h: c_int;
    let mut a: c_int;
    let mut clients = [0 as c_int; TEAM_MAXOVERLAY as usize];

    if (*(*ent).client).pers.teamInfo == 0 {
        return;
    }

    // figure out what client should be on the display
    // we are limited to 8, but we want to use the top eight players
    // but in client order (so they don't keep changing position on the overlay)
    i = 0;
    cnt = 0;
    while i < g_maxclients.integer && cnt < TEAM_MAXOVERLAY {
        player = ents.offset(level.sortedClients[i as usize] as isize);
        if (*player).inuse != 0 && (*(*player).client).sess.sessionTeam == (*(*ent).client).sess.sessionTeam {
            clients[cnt as usize] = level.sortedClients[i as usize];
            cnt += 1;
        }
        i += 1;
    }

    // We have the top eight players, sort them by clientNum
    qsort(clients.as_mut_ptr() as *mut c_void, cnt as usize, size_of::<c_int>(), Some(SortClients));

    // send the latest information on all clients
    string[0] = 0;
    stringlength = 0;

    i = 0;
    cnt = 0;
    while i < g_maxclients.integer && cnt < TEAM_MAXOVERLAY {
        player = ents.offset(i as isize);
        if (*player).inuse != 0 && (*(*player).client).sess.sessionTeam == (*(*ent).client).sess.sessionTeam {
            let pcl = (*player).client;
            h = (*pcl).ps.stats[STAT_HEALTH as usize];
            a = (*pcl).ps.stats[STAT_ARMOR as usize];
            if h < 0 {
                h = 0;
            }
            if a < 0 {
                a = 0;
            }

            Com_sprintf(
                entry.as_mut_ptr(),
                size_of_val(&entry) as c_int,
                c!(" %i %i %i %i %i %i"),
                //				level.sortedClients[i], player->client->pers.teamState.location, h, a,
                i,
                (*pcl).pers.teamState.location,
                h,
                a,
                (*pcl).ps.weapon,
                (*player).s.powerups,
            );
            j = strlen(entry.as_ptr()) as c_int;
            if (stringlength + j) as usize > size_of_val(&string) {
                break;
            }
            strcpy(string.as_mut_ptr().add(stringlength as usize), entry.as_ptr());
            stringlength += j;
            cnt += 1;
        }
        i += 1;
    }

    trap_SendServerCommand(
        ent.offset_from(ents) as c_int,
        va(c!("tinfo %i %s"), cnt, string.as_ptr()),
    );
}

#[no_mangle]
pub unsafe extern "C" fn CheckTeamStatus() {
    let ents = addr_of_mut!(g_entities) as *mut gentity_t;
    let mut i: c_int;
    let mut loc: *mut gentity_t;
    let mut ent: *mut gentity_t;

    if level.time.wrapping_sub(level.lastTeamLocationTime) > TEAM_LOCATION_UPDATE_TIME {
        level.lastTeamLocationTime = level.time;

        i = 0;
        while i < g_maxclients.integer {
            ent = ents.offset(i as isize);
            i += 1;

            if (*(*ent).client).pers.connected != CON_CONNECTED {
                continue;
            }

            if (*ent).inuse != 0
                && ((*(*ent).client).sess.sessionTeam == TEAM_RED as c_int
                    || (*(*ent).client).sess.sessionTeam == TEAM_BLUE as c_int)
            {
                loc = Team_GetLocation(ent);
                if !loc.is_null() {
                    (*(*ent).client).pers.teamState.location = (*loc).health;
                } else {
                    (*(*ent).client).pers.teamState.location = 0;
                }
            }
        }

        i = 0;
        while i < g_maxclients.integer {
            ent = ents.offset(i as isize);
            i += 1;

            if (*(*ent).client).pers.connected != CON_CONNECTED {
                continue;
            }

            if (*ent).inuse != 0
                && ((*(*ent).client).sess.sessionTeam == TEAM_RED as c_int
                    || (*(*ent).client).sess.sessionTeam == TEAM_BLUE as c_int)
            {
                TeamplayInfoMessage(ent);
            }
        }
    }
}

/*-----------------------------------------------------------------*/

/*QUAKED team_CTF_redplayer (1 0 0) (-16 -16 -16) (16 16 32)
Only in CTF games.  Red players spawn here at game start.
*/
#[no_mangle]
pub unsafe extern "C" fn SP_team_CTF_redplayer(_ent: *mut gentity_t) {}

/*QUAKED team_CTF_blueplayer (0 0 1) (-16 -16 -16) (16 16 32)
Only in CTF games.  Blue players spawn here at game start.
*/
#[no_mangle]
pub unsafe extern "C" fn SP_team_CTF_blueplayer(_ent: *mut gentity_t) {}

/*QUAKED team_CTF_redspawn (1 0 0) (-16 -16 -24) (16 16 32)
potential spawning position for red team in CTF games.
Targets will be fired when someone spawns in on them.
*/
#[no_mangle]
pub unsafe extern "C" fn SP_team_CTF_redspawn(_ent: *mut gentity_t) {}

/*QUAKED team_CTF_bluespawn (0 0 1) (-16 -16 -24) (16 16 32)
potential spawning position for blue team in CTF games.
Targets will be fired when someone spawns in on them.
*/
#[no_mangle]
pub unsafe extern "C" fn SP_team_CTF_bluespawn(_ent: *mut gentity_t) {}

/*
================
Obelisks
================
*/

/// `a * 0xff / g_obeliskHealth.integer`: the C faults on a zero cvar
/// (see the module doc).
#[cfg(missionpack)]
unsafe fn obelisk_health_scale(health: c_int) -> c_int {
    if g_obeliskHealth.integer == 0 {
        G_Error(c!("g_obeliskHealth is 0"));
    }
    health.wrapping_mul(0xff).wrapping_div(g_obeliskHealth.integer)
}

#[cfg(missionpack)]
unsafe extern "C" fn ObeliskRegen(self_: *mut gentity_t) {
    (*self_).nextthink = level.time.wrapping_add(g_obeliskRegenPeriod.integer.wrapping_mul(1000));
    if (*self_).health >= g_obeliskHealth.integer {
        return;
    }

    G_AddEvent(self_, EV_POWERUP_REGEN as c_int, 0);
    (*self_).health = (*self_).health.wrapping_add(g_obeliskRegenAmount.integer);
    if (*self_).health > g_obeliskHealth.integer {
        (*self_).health = g_obeliskHealth.integer;
    }

    (*(*self_).activator).s.modelindex2 = obelisk_health_scale((*self_).health);
    (*(*self_).activator).s.frame = 0;
}

#[cfg(missionpack)]
unsafe extern "C" fn ObeliskRespawn(self_: *mut gentity_t) {
    (*self_).takedamage = qtrue;
    (*self_).health = g_obeliskHealth.integer;

    (*self_).think = Some(ObeliskRegen);
    (*self_).nextthink = level.time.wrapping_add(g_obeliskRegenPeriod.integer.wrapping_mul(1000));

    (*(*self_).activator).s.frame = 0;
}

#[cfg(missionpack)]
unsafe extern "C" fn ObeliskDie(
    self_: *mut gentity_t,
    _inflictor: *mut gentity_t,
    attacker: *mut gentity_t,
    _damage: c_int,
    _mod: c_int,
) {
    let otherTeam = OtherTeam((*self_).spawnflags);
    AddTeamScore((*self_).s.pos.trBase.as_mut_ptr(), otherTeam, 1);
    Team_ForceGesture(otherTeam);

    CalculateRanks();

    (*self_).takedamage = qfalse;
    (*self_).think = Some(ObeliskRespawn);
    (*self_).nextthink = level.time.wrapping_add(g_obeliskRespawnDelay.integer.wrapping_mul(1000));

    (*(*self_).activator).s.modelindex2 = 0xff;
    (*(*self_).activator).s.frame = 2;

    G_AddEvent((*self_).activator, EV_OBELISKEXPLODE as c_int, 0);

    AddScore(attacker, (*self_).r.currentOrigin.as_mut_ptr(), CTF_CAPTURE_BONUS);

    // add the sprite over the player's head
    let acl = (*attacker).client;
    (*acl).ps.eFlags &= !EF_AWARDS;
    (*acl).ps.eFlags |= EF_AWARD_CAP;
    (*acl).rewardTime = level.time.wrapping_add(REWARD_SPRITE_TIME);
    let p = &mut (*acl).ps.persistant[PERS_CAPTURES as usize];
    *p = (*p).wrapping_add(1);

    teamgame.redObeliskAttackedTime = 0;
    teamgame.blueObeliskAttackedTime = 0;
}

#[cfg(missionpack)]
unsafe extern "C" fn ObeliskTouch(self_: *mut gentity_t, other: *mut gentity_t, _trace: *mut trace_t) {
    if (*other).client.is_null() {
        return;
    }
    let ocl = (*other).client;

    if OtherTeam((*ocl).sess.sessionTeam) != (*self_).spawnflags {
        return;
    }

    let tokens = (*ocl).ps.generic1;
    if tokens <= 0 {
        return;
    }

    PrintMsg(
        null_mut(),
        c!("%s^7 brought in %i skull%s.\n"),
        (*ocl).pers.netname.as_ptr(),
        tokens,
        if tokens != 0 { c!("s") } else { c!("") },
    );

    AddTeamScore((*self_).s.pos.trBase.as_mut_ptr(), (*ocl).sess.sessionTeam, tokens);
    Team_ForceGesture((*ocl).sess.sessionTeam);

    AddScore(other, (*self_).r.currentOrigin.as_mut_ptr(), CTF_CAPTURE_BONUS.wrapping_mul(tokens));

    // add the sprite over the player's head
    (*ocl).ps.eFlags &= !EF_AWARDS;
    (*ocl).ps.eFlags |= EF_AWARD_CAP;
    (*ocl).rewardTime = level.time.wrapping_add(REWARD_SPRITE_TIME);
    let p = &mut (*ocl).ps.persistant[PERS_CAPTURES as usize];
    *p = (*p).wrapping_add(tokens);

    (*ocl).ps.generic1 = 0;
    CalculateRanks();

    Team_CaptureFlagSound(self_, (*self_).spawnflags);
}

#[cfg(missionpack)]
unsafe extern "C" fn ObeliskPain(self_: *mut gentity_t, attacker: *mut gentity_t, damage: c_int) {
    let mut actualDamage = damage.wrapping_div(10);
    if actualDamage <= 0 {
        actualDamage = 1;
    }
    (*(*self_).activator).s.modelindex2 = obelisk_health_scale((*self_).health);
    if (*(*self_).activator).s.frame == 0 {
        G_AddEvent(self_, EV_OBELISKPAIN as c_int, 0);
    }
    (*(*self_).activator).s.frame = 1;
    AddScore(attacker, (*self_).r.currentOrigin.as_mut_ptr(), actualDamage);
}

#[cfg(missionpack)]
#[no_mangle]
pub unsafe extern "C" fn SpawnObelisk(origin: *mut vec_t, team: c_int, spawnflags: c_int) -> *mut gentity_t {
    let mut tr: trace_t = core::mem::zeroed();
    let mut dest: vec3_t = [0.0; 3];

    let ent = G_Spawn();

    VectorCopy(origin, (*ent).s.origin.as_mut_ptr());
    VectorCopy(origin, (*ent).s.pos.trBase.as_mut_ptr());
    VectorCopy(origin, (*ent).r.currentOrigin.as_mut_ptr());

    VectorSet((*ent).r.mins.as_mut_ptr(), -15.0, -15.0, 0.0);
    VectorSet((*ent).r.maxs.as_mut_ptr(), 15.0, 15.0, 87.0);

    (*ent).s.eType = ET_GENERAL as c_int;
    (*ent).flags = FL_NO_KNOCKBACK;

    if g_gametype.integer == GT_OBELISK as c_int {
        (*ent).r.contents = CONTENTS_SOLID;
        (*ent).takedamage = qtrue;
        (*ent).health = g_obeliskHealth.integer;
        (*ent).die = Some(ObeliskDie);
        (*ent).pain = Some(ObeliskPain);
        (*ent).think = Some(ObeliskRegen);
        (*ent).nextthink = level.time.wrapping_add(g_obeliskRegenPeriod.integer.wrapping_mul(1000));
    }
    if g_gametype.integer == GT_HARVESTER as c_int {
        (*ent).r.contents = CONTENTS_TRIGGER;
        (*ent).touch = Some(ObeliskTouch);
    }

    if spawnflags & 1 != 0 {
        // suspended
        G_SetOrigin(ent, (*ent).s.origin.as_mut_ptr());
    } else {
        // mappers like to put them exactly on the floor, but being coplanar
        // will sometimes show up as starting in solid, so lif it up one pixel
        (*ent).s.origin[2] += 1.0;

        // drop to floor
        VectorSet(dest.as_mut_ptr(), (*ent).s.origin[0], (*ent).s.origin[1], (*ent).s.origin[2] - 4096.0);
        trap_Trace(
            &mut tr,
            (*ent).s.origin.as_ptr(),
            (*ent).r.mins.as_ptr(),
            (*ent).r.maxs.as_ptr(),
            dest.as_ptr(),
            (*ent).s.number,
            MASK_SOLID,
        );
        if tr.startsolid != 0 {
            (*ent).s.origin[2] -= 1.0;
            G_Printf(c!("SpawnObelisk: %s startsolid at %s\n"), (*ent).classname, vtos((*ent).s.origin.as_ptr()));

            (*ent).s.groundEntityNum = ENTITYNUM_NONE;
            G_SetOrigin(ent, (*ent).s.origin.as_mut_ptr());
        } else {
            // allow to ride movers
            (*ent).s.groundEntityNum = tr.entityNum;
            G_SetOrigin(ent, tr.endpos.as_mut_ptr());
        }
    }

    (*ent).spawnflags = team;

    trap_LinkEntity(ent);

    ent
}

/*QUAKED team_redobelisk (1 0 0) (-16 -16 0) (16 16 8)
*/
#[cfg(missionpack)]
#[no_mangle]
pub unsafe extern "C" fn SP_team_redobelisk(ent: *mut gentity_t) {
    let obelisk: *mut gentity_t;

    if g_gametype.integer <= GT_TEAM as c_int {
        G_FreeEntity(ent);
        return;
    }
    (*ent).s.eType = ET_TEAM as c_int;
    if g_gametype.integer == GT_OBELISK as c_int {
        obelisk = SpawnObelisk((*ent).s.origin.as_mut_ptr(), TEAM_RED as c_int, (*ent).spawnflags);
        (*obelisk).activator = ent;
        // initial obelisk health value
        (*ent).s.modelindex2 = 0xff;
        (*ent).s.frame = 0;
    }
    if g_gametype.integer == GT_HARVESTER as c_int {
        let obelisk = SpawnObelisk((*ent).s.origin.as_mut_ptr(), TEAM_RED as c_int, (*ent).spawnflags);
        (*obelisk).activator = ent;
    }
    (*ent).s.modelindex = TEAM_RED as c_int;
    trap_LinkEntity(ent);
}

/*QUAKED team_blueobelisk (0 0 1) (-16 -16 0) (16 16 88)
*/
#[cfg(missionpack)]
#[no_mangle]
pub unsafe extern "C" fn SP_team_blueobelisk(ent: *mut gentity_t) {
    let obelisk: *mut gentity_t;

    if g_gametype.integer <= GT_TEAM as c_int {
        G_FreeEntity(ent);
        return;
    }
    (*ent).s.eType = ET_TEAM as c_int;
    if g_gametype.integer == GT_OBELISK as c_int {
        obelisk = SpawnObelisk((*ent).s.origin.as_mut_ptr(), TEAM_BLUE as c_int, (*ent).spawnflags);
        (*obelisk).activator = ent;
        // initial obelisk health value
        (*ent).s.modelindex2 = 0xff;
        (*ent).s.frame = 0;
    }
    if g_gametype.integer == GT_HARVESTER as c_int {
        let obelisk = SpawnObelisk((*ent).s.origin.as_mut_ptr(), TEAM_BLUE as c_int, (*ent).spawnflags);
        (*obelisk).activator = ent;
    }
    (*ent).s.modelindex = TEAM_BLUE as c_int;
    trap_LinkEntity(ent);
}

/*QUAKED team_neutralobelisk (0 0 1) (-16 -16 0) (16 16 88)
*/
#[cfg(missionpack)]
#[no_mangle]
pub unsafe extern "C" fn SP_team_neutralobelisk(ent: *mut gentity_t) {
    if g_gametype.integer != GT_1FCTF as c_int && g_gametype.integer != GT_HARVESTER as c_int {
        G_FreeEntity(ent);
        return;
    }
    (*ent).s.eType = ET_TEAM as c_int;
    if g_gametype.integer == GT_HARVESTER as c_int {
        neutralObelisk = SpawnObelisk((*ent).s.origin.as_mut_ptr(), TEAM_FREE as c_int, (*ent).spawnflags);
        (*neutralObelisk).spawnflags = TEAM_FREE as c_int;
    }
    (*ent).s.modelindex = TEAM_FREE as c_int;
    trap_LinkEntity(ent);
}

/*
================
CheckObeliskAttack
================
*/
#[cfg(missionpack)]
#[no_mangle]
pub unsafe extern "C" fn CheckObeliskAttack(obelisk: *mut gentity_t, attacker: *mut gentity_t) -> qboolean {
    // if this really is an obelisk
    if (*obelisk).die.map(|f| f as usize) != Some(ObeliskDie as *const () as usize) {
        return qfalse;
    }

    // if the attacker is a client
    if (*attacker).client.is_null() {
        return qfalse;
    }

    // if the obelisk is on the same team as the attacker then don't hurt it
    if (*obelisk).spawnflags == (*(*attacker).client).sess.sessionTeam {
        return qtrue;
    }

    // obelisk may be hurt

    // if not played any sounds recently
    if ((*obelisk).spawnflags == TEAM_RED as c_int
        && teamgame.redObeliskAttackedTime < level.time.wrapping_sub(OVERLOAD_ATTACK_BASE_SOUND_TIME))
        || ((*obelisk).spawnflags == TEAM_BLUE as c_int
            && teamgame.blueObeliskAttackedTime < level.time.wrapping_sub(OVERLOAD_ATTACK_BASE_SOUND_TIME))
    {
        // tell which obelisk is under attack
        let te = G_TempEntity((*obelisk).s.pos.trBase.as_mut_ptr(), EV_GLOBAL_TEAM_SOUND as c_int);
        if (*obelisk).spawnflags == TEAM_RED as c_int {
            (*te).s.eventParm = GTS_REDOBELISK_ATTACKED as c_int;
            teamgame.redObeliskAttackedTime = level.time;
        } else {
            (*te).s.eventParm = GTS_BLUEOBELISK_ATTACKED as c_int;
            teamgame.blueObeliskAttackedTime = level.time;
        }
        (*te).r.svFlags |= SVF_BROADCAST;
    }

    qfalse
}

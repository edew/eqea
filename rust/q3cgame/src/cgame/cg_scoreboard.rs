//! cg_scoreboard.c: draw the scoreboard on top of the game screen (the
//! old, non-menu one): the fragged-by and rank lines, one line per client
//! (interleaved when there are many), team backgrounds, and the oversize
//! tournament scoreboard.
//!
//! Found in the C:
//! - CG_DrawClientScore tests `stats[STAT_CLIENTS_READY] & (1 << client)`
//!   for clients up to 63: a shift of 32 or more is undefined; x86 masks
//!   the count to 5 bits, and so does `wrapping_shl` here.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

const SCOREBOARD_X: c_int = 0;

const SB_HEADER: c_int = 86;
const SB_TOP: c_int = SB_HEADER + 32;

// Where the status bar starts, so we don't overwrite it
const SB_STATUSBAR: c_int = 420;

const SB_NORMAL_HEIGHT: c_int = 40;
const SB_INTER_HEIGHT: c_int = 16; // interleaved height

const SB_MAXCLIENTS_NORMAL: c_int = (SB_STATUSBAR - SB_TOP) / SB_NORMAL_HEIGHT;
const SB_MAXCLIENTS_INTER: c_int = (SB_STATUSBAR - SB_TOP) / SB_INTER_HEIGHT - 1;

// Normal
const SB_BOTICON_X: c_int = SCOREBOARD_X + 32;
const SB_HEAD_X: c_int = SCOREBOARD_X + 64;

const SB_SCORELINE_X: c_int = 112;

const SB_RATING_WIDTH: c_int = 6 * BIGCHAR_WIDTH; // width 6
const SB_SCORE_X: c_int = SB_SCORELINE_X + BIGCHAR_WIDTH; // width 6
const SB_PING_X: c_int = SB_SCORELINE_X + 12 * BIGCHAR_WIDTH + 8; // width 5
const SB_TIME_X: c_int = SB_SCORELINE_X + 17 * BIGCHAR_WIDTH + 8; // width 5
const SB_NAME_X: c_int = SB_SCORELINE_X + 22 * BIGCHAR_WIDTH; // width 15

// The new and improved score board
//
// In cases where the number of clients is high, the score board heads are interleaved
// here's the layout
//
//	0   32   80  112  144   240  320  400   <-- pixel position
//  bot head bot head score ping time name
//
//  wins/losses are drawn on bot icon now

unsafe fn clientinfo(mut cx: Cx, n: c_int) -> *mut clientInfo_t {
    // wrapping: CG_BreathPuffs forms &cgs.clientinfo[65] for a corpse and
    // never reads it (the C's pointer; .offset() past the array is UB in Rust)
    (addr_of_mut!(cx.cgs.clientinfo) as *mut clientInfo_t).wrapping_offset(n as isize)
}

unsafe fn CG_DrawClientScore(
    mut cx: Cx,
    y: c_int,
    score: *mut score_t,
    color: *mut f32,
    fade: f32,
    largeFormat: qboolean,
) {
    let mut string = [0 as c_char; 1024];
    let mut headAngles: vec3_t = [0.0; 3];

    if (*score).client < 0 || (*score).client >= cx.cgs.maxclients {
        com_printf!(c!("Bad score->client: %i\n"), (*score).client);
        return;
    }

    let ci = clientinfo(cx, (*score).client);

    let iconx = SB_BOTICON_X + (SB_RATING_WIDTH / 2);
    let headx = SB_HEAD_X + (SB_RATING_WIDTH / 2);

    // draw the handicap or bot skill marker (unless player has flag)
    let flag = |team: c_int| {
        if largeFormat != 0 {
            CG_DrawFlagModel(cx, iconx as f32, (y - (32 - BIGCHAR_HEIGHT) / 2) as f32, 32.0, 32.0, team, qfalse);
        } else {
            CG_DrawFlagModel(cx, iconx as f32, y as f32, 16.0, 16.0, team, qfalse);
        }
    };
    if (*ci).powerups & (1 << PW_NEUTRALFLAG) != 0 {
        flag(TEAM_FREE);
    } else if (*ci).powerups & (1 << PW_REDFLAG) != 0 {
        flag(TEAM_RED);
    } else if (*ci).powerups & (1 << PW_BLUEFLAG) != 0 {
        flag(TEAM_BLUE);
    } else {
        if (*ci).botSkill > 0 && (*ci).botSkill <= 5 {
            if cx.cv.cg_drawIcons.integer != 0 {
                let shader = cx.cgs.media.botSkillShaders[((*ci).botSkill - 1) as usize];
                if largeFormat != 0 {
                    CG_DrawPic(cx, iconx as f32, (y - (32 - BIGCHAR_HEIGHT) / 2) as f32, 32.0, 32.0, shader);
                } else {
                    CG_DrawPic(cx, iconx as f32, y as f32, 16.0, 16.0, shader);
                }
            }
        } else if (*ci).handicap < 100 {
            com_sprintf!(string.as_mut_ptr(), size_of_val(&string) as c_int, c!("%i"), (*ci).handicap);
            if cx.cgs.gametype == GT_TOURNAMENT {
                CG_DrawSmallStringColor(cx, iconx, y - SMALLCHAR_HEIGHT / 2, string.as_ptr(), color);
            } else {
                CG_DrawSmallStringColor(cx, iconx, y, string.as_ptr(), color);
            }
        }

        // draw the wins / losses
        if cx.cgs.gametype == GT_TOURNAMENT {
            com_sprintf!(string.as_mut_ptr(), size_of_val(&string) as c_int, c!("%i/%i"), (*ci).wins, (*ci).losses);
            if (*ci).handicap < 100 && (*ci).botSkill == 0 {
                CG_DrawSmallStringColor(cx, iconx, y + SMALLCHAR_HEIGHT / 2, string.as_ptr(), color);
            } else {
                CG_DrawSmallStringColor(cx, iconx, y, string.as_ptr(), color);
            }
        }
    }

    // draw the face
    VectorClear(headAngles.as_mut_ptr());
    headAngles[YAW] = 180.0;
    if largeFormat != 0 {
        CG_DrawHead(
            cx,
            headx as f32,
            (y - (ICON_SIZE - BIGCHAR_HEIGHT) / 2) as f32,
            ICON_SIZE as f32,
            ICON_SIZE as f32,
            (*score).client,
            headAngles.as_mut_ptr(),
        );
    } else {
        CG_DrawHead(cx, headx as f32, y as f32, 16.0, 16.0, (*score).client, headAngles.as_mut_ptr());
    }

    #[cfg(missionpack)]
    {
        // draw the team task
        if (*ci).teamTask != TEAMTASK_NONE as c_int {
            if (*ci).teamTask == TEAMTASK_OFFENSE as c_int {
                CG_DrawPic(cx, (headx + 48) as f32, y as f32, 16.0, 16.0, cx.cgs.media.assaultShader);
            } else if (*ci).teamTask == TEAMTASK_DEFENSE as c_int {
                CG_DrawPic(cx, (headx + 48) as f32, y as f32, 16.0, 16.0, cx.cgs.media.defendShader);
            }
        }
    }
    // draw the score line
    if (*score).ping == -1 {
        com_sprintf!(string.as_mut_ptr(), size_of_val(&string) as c_int, c!(" connecting    %s"), (*ci).name.as_ptr());
    } else if (*ci).team == TEAM_SPECTATOR {
        com_sprintf!(
            string.as_mut_ptr(),
            size_of_val(&string) as c_int,
            c!(" SPECT %3i %4i %s"),
            (*score).ping,
            (*score).time,
            (*ci).name.as_ptr(),
        );
    } else {
        com_sprintf!(
            string.as_mut_ptr(),
            size_of_val(&string) as c_int,
            c!("%5i %4i %4i %s"),
            (*score).score,
            (*score).ping,
            (*score).time,
            (*ci).name.as_ptr(),
        );
    }

    // highlight your position
    if (*score).client == (*cx.cg.snap).ps.clientNum {
        let mut hcolor = [0f32; 4];

        cx.localClient = qtrue;

        let rank = if (*cx.cg.snap).ps.persistant[PERS_TEAM as usize] == TEAM_SPECTATOR || cx.cgs.gametype >= GT_TEAM {
            -1
        } else {
            (*cx.cg.snap).ps.persistant[PERS_RANK as usize] & !RANK_TIED_FLAG
        };
        if rank == 0 {
            hcolor[0] = 0.0;
            hcolor[1] = 0.0;
            hcolor[2] = 0.7;
        } else if rank == 1 {
            hcolor[0] = 0.7;
            hcolor[1] = 0.0;
            hcolor[2] = 0.0;
        } else if rank == 2 {
            hcolor[0] = 0.7;
            hcolor[1] = 0.7;
            hcolor[2] = 0.0;
        } else {
            hcolor[0] = 0.7;
            hcolor[1] = 0.7;
            hcolor[2] = 0.7;
        }

        hcolor[3] = (fade as f64 * 0.7) as f32;
        CG_FillRect(
            cx,
            (SB_SCORELINE_X + BIGCHAR_WIDTH + (SB_RATING_WIDTH / 2)) as f32,
            y as f32,
            (640 - SB_SCORELINE_X - BIGCHAR_WIDTH) as f32,
            (BIGCHAR_HEIGHT + 1) as f32,
            hcolor.as_ptr(),
        );
    }

    CG_DrawBigString(cx, SB_SCORELINE_X + (SB_RATING_WIDTH / 2), y, string.as_ptr(), fade);

    // add the "ready" marker for intermission exiting
    if (*cx.cg.snap).ps.stats[STAT_CLIENTS_READY as usize] & 1i32.wrapping_shl((*score).client as u32) != 0 {
        CG_DrawBigStringColor(cx, iconx, y, c!("READY"), color);
    }
}

unsafe fn CG_TeamScoreboard(
    mut cx: Cx,
    y: c_int,
    team: team_t,
    fade: f32,
    maxClients: c_int,
    lineHeight: c_int,
) -> c_int {
    let mut color: [f32; 4] = [1.0, 1.0, 1.0, fade];

    let mut count: c_int = 0;
    let mut i: c_int = 0;
    while i < cx.cg.numScores && count < maxClients {
        let score = (addr_of_mut!(cx.cg.scores) as *mut score_t).offset(i as isize);
        let ci = clientinfo(cx, (*score).client);
        i += 1;

        if team != (*ci).team {
            continue;
        }

        CG_DrawClientScore(
            cx,
            y + lineHeight * count,
            score,
            color.as_mut_ptr(),
            fade,
            (lineHeight == SB_NORMAL_HEIGHT) as qboolean,
        );

        count += 1;
    }

    count
}

/// CG_DrawOldScoreboard: draw the normal in-game scoreboard
pub unsafe extern "C-unwind" fn CG_DrawOldScoreboard(mut cx: Cx) -> qboolean {
    let fade: f32;
    let fadeColor: *mut f32;
    let mut s: *const c_char;
    let mut x: c_int;
    let mut y: c_int;
    let mut w: c_int;
    let mut n1: c_int;
    let n2: c_int;
    let mut maxClients: c_int;
    let lineHeight: c_int;
    let topBorderSize: c_int;
    let bottomBorderSize: c_int;

    // don't draw amuthing if the menu or console is up
    if cx.cv.cg_paused.integer != 0 {
        cx.cg.deferredPlayerLoading = 0;
        return qfalse;
    }

    if cx.cgs.gametype == GT_SINGLE_PLAYER && cx.cg.predictedPlayerState.pm_type == PM_INTERMISSION as c_int {
        cx.cg.deferredPlayerLoading = 0;
        return qfalse;
    }

    // don't draw scoreboard during death while warmup up
    if cx.cg.warmup != 0 && cx.cg.showScores == 0 {
        return qfalse;
    }

    if cx.cg.showScores != 0
        || cx.cg.predictedPlayerState.pm_type == PM_DEAD as c_int
        || cx.cg.predictedPlayerState.pm_type == PM_INTERMISSION as c_int
    {
        fade = 1.0;
        fadeColor = addr_of_mut!(colorWhite) as *mut f32;
    } else {
        fadeColor = CG_FadeColor(cx, cx.cg.scoreFadeTime, FADE_TIME);

        if fadeColor.is_null() {
            // next time scoreboard comes up, don't print killer
            cx.cg.deferredPlayerLoading = 0;
            cx.cg.killerName[0] = 0;
            return qfalse;
        }
        fade = *fadeColor;
    }

    // fragged by ... line
    if cx.cg.killerName[0] != 0 {
        s = va!(c!("Fragged by %s"), cx.cg.killerName.as_ptr());
        w = CG_DrawStrlen(s) * BIGCHAR_WIDTH;
        x = (SCREEN_WIDTH - w) / 2;
        y = 40;
        CG_DrawBigString(cx, x, y, s, fade);
    }

    // current rank
    if cx.cgs.gametype < GT_TEAM {
        if (*cx.cg.snap).ps.persistant[PERS_TEAM as usize] != TEAM_SPECTATOR {
            s = va!(
                c!("%s place with %i"),
                CG_PlaceString(cx, (*cx.cg.snap).ps.persistant[PERS_RANK as usize] + 1),
                (*cx.cg.snap).ps.persistant[PERS_SCORE as usize],
            );
            w = CG_DrawStrlen(s) * BIGCHAR_WIDTH;
            x = (SCREEN_WIDTH - w) / 2;
            y = 60;
            CG_DrawBigString(cx, x, y, s, fade);
        }
    } else {
        if cx.cg.teamScores[0] == cx.cg.teamScores[1] {
            s = va!(c!("Teams are tied at %i"), cx.cg.teamScores[0]);
        } else if cx.cg.teamScores[0] >= cx.cg.teamScores[1] {
            s = va!(c!("Red leads %i to %i"), cx.cg.teamScores[0], cx.cg.teamScores[1]);
        } else {
            s = va!(c!("Blue leads %i to %i"), cx.cg.teamScores[1], cx.cg.teamScores[0]);
        }

        w = CG_DrawStrlen(s) * BIGCHAR_WIDTH;
        x = (SCREEN_WIDTH - w) / 2;
        y = 60;
        CG_DrawBigString(cx, x, y, s, fade);
    }

    // scoreboard
    y = SB_HEADER;

    CG_DrawPic(cx, (SB_SCORE_X + (SB_RATING_WIDTH / 2)) as f32, y as f32, 64.0, 32.0, cx.cgs.media.scoreboardScore);
    CG_DrawPic(cx, (SB_PING_X - (SB_RATING_WIDTH / 2)) as f32, y as f32, 64.0, 32.0, cx.cgs.media.scoreboardPing);
    CG_DrawPic(cx, (SB_TIME_X - (SB_RATING_WIDTH / 2)) as f32, y as f32, 64.0, 32.0, cx.cgs.media.scoreboardTime);
    CG_DrawPic(cx, (SB_NAME_X - (SB_RATING_WIDTH / 2)) as f32, y as f32, 64.0, 32.0, cx.cgs.media.scoreboardName);

    y = SB_TOP;

    // If there are more than SB_MAXCLIENTS_NORMAL, use the interleaved scores
    if cx.cg.numScores > SB_MAXCLIENTS_NORMAL {
        maxClients = SB_MAXCLIENTS_INTER;
        lineHeight = SB_INTER_HEIGHT;
        topBorderSize = 8;
        bottomBorderSize = 16;
    } else {
        maxClients = SB_MAXCLIENTS_NORMAL;
        lineHeight = SB_NORMAL_HEIGHT;
        topBorderSize = 16;
        bottomBorderSize = 16;
    }

    cx.localClient = qfalse;

    if cx.cgs.gametype >= GT_TEAM {
        //
        // teamplay scoreboard
        //
        y += lineHeight / 2;

        let (first, second) =
            if cx.cg.teamScores[0] >= cx.cg.teamScores[1] { (TEAM_RED, TEAM_BLUE) } else { (TEAM_BLUE, TEAM_RED) };
        n1 = CG_TeamScoreboard(cx, y, first, fade, maxClients, lineHeight);
        CG_DrawTeamBackground(cx, 0, y - topBorderSize, 640, n1 * lineHeight + bottomBorderSize, 0.33, first);
        y += (n1 * lineHeight) + BIGCHAR_HEIGHT;
        maxClients -= n1;
        n2 = CG_TeamScoreboard(cx, y, second, fade, maxClients, lineHeight);
        CG_DrawTeamBackground(cx, 0, y - topBorderSize, 640, n2 * lineHeight + bottomBorderSize, 0.33, second);
        y += (n2 * lineHeight) + BIGCHAR_HEIGHT;
        maxClients -= n2;
        n1 = CG_TeamScoreboard(cx, y, TEAM_SPECTATOR, fade, maxClients, lineHeight);
        y += (n1 * lineHeight) + BIGCHAR_HEIGHT;
    } else {
        //
        // free for all scoreboard
        //
        n1 = CG_TeamScoreboard(cx, y, TEAM_FREE, fade, maxClients, lineHeight);
        y += (n1 * lineHeight) + BIGCHAR_HEIGHT;
        n2 = CG_TeamScoreboard(cx, y, TEAM_SPECTATOR, fade, maxClients - n1, lineHeight);
        y += (n2 * lineHeight) + BIGCHAR_HEIGHT;
    }

    if cx.localClient == 0 {
        // draw local client at the bottom
        let mut i: c_int = 0;
        while i < cx.cg.numScores {
            let score = (addr_of_mut!(cx.cg.scores) as *mut score_t).offset(i as isize);
            if (*score).client == (*cx.cg.snap).ps.clientNum {
                CG_DrawClientScore(cx, y, score, fadeColor, fade, (lineHeight == SB_NORMAL_HEIGHT) as qboolean);
                break;
            }
            i += 1;
        }
    }

    // load any models that have been deferred
    cx.cg.deferredPlayerLoading += 1;
    if cx.cg.deferredPlayerLoading > 10 {
        CG_LoadDeferredPlayers(cx);
    }

    qtrue
}

//================================================================================

unsafe fn CG_CenterGiantLine(cx: Cx, y: f32, string: *const c_char) {
    let color: vec4_t = [1.0, 1.0, 1.0, 1.0];

    let x = (0.5 * (640 - GIANT_WIDTH * CG_DrawStrlen(string)) as f64) as f32;

    CG_DrawStringExt(cx, c_ftoi(x), c_ftoi(y), string, color.as_ptr(), qtrue, qtrue, GIANT_WIDTH, GIANT_HEIGHT, 0);
}

/// 632 - GIANT_WIDTH * strlen(s): size_t arithmetic, passed as an int
unsafe fn right_x(s: *const c_char) -> c_int {
    632usize.wrapping_sub((GIANT_WIDTH as usize).wrapping_mul(strlen(s))) as c_int
}

/// CG_DrawOldTourneyScoreboard: draw the oversize scoreboard for
/// tournements
pub unsafe extern "C-unwind" fn CG_DrawOldTourneyScoreboard(mut cx: Cx) {
    let mut s: *const c_char;
    let color: vec4_t;

    // request more scores regularly
    if cx.cg.scoresRequestTime.wrapping_add(2000) < cx.cg.time {
        cx.cg.scoresRequestTime = cx.cg.time;
        trap_SendClientCommand(c"score");
    }

    // draw the dialog background
    color = [0.0, 0.0, 0.0, 1.0];
    CG_FillRect(cx, 0.0, 0.0, SCREEN_WIDTH as f32, SCREEN_HEIGHT as f32, color.as_ptr());

    // print the mesage of the day
    s = CG_ConfigString(cx, CS_MOTD as c_int);
    if *s == 0 {
        s = c!("Scoreboard");
    }

    // print optional title
    CG_CenterGiantLine(cx, 8.0, s);

    // print server time
    let mut ones = cx.cg.time / 1000;
    let min = ones / 60;
    ones %= 60;
    let tens = ones / 10;
    ones %= 10;
    s = va!(c!("%i:%i%i"), min, tens, ones);

    CG_CenterGiantLine(cx, 64.0, s);

    // print the two scores

    let mut y: c_int = 160;
    if cx.cgs.gametype >= GT_TEAM {
        //
        // teamplay scoreboard
        //
        CG_DrawStringExt(cx, 8, y, c!("Red Team"), color.as_ptr(), qtrue, qtrue, GIANT_WIDTH, GIANT_HEIGHT, 0);
        s = va!(c!("%i"), cx.cg.teamScores[0]);
        CG_DrawStringExt(cx, right_x(s), y, s, color.as_ptr(), qtrue, qtrue, GIANT_WIDTH, GIANT_HEIGHT, 0);

        y += 64;

        CG_DrawStringExt(cx, 8, y, c!("Blue Team"), color.as_ptr(), qtrue, qtrue, GIANT_WIDTH, GIANT_HEIGHT, 0);
        s = va!(c!("%i"), cx.cg.teamScores[1]);
        CG_DrawStringExt(cx, right_x(s), y, s, color.as_ptr(), qtrue, qtrue, GIANT_WIDTH, GIANT_HEIGHT, 0);
    } else {
        //
        // free for all scoreboard
        //
        for i in 0..MAX_CLIENTS as c_int {
            let ci = clientinfo(cx, i);
            if (*ci).infoValid == 0 {
                continue;
            }
            if (*ci).team != TEAM_FREE {
                continue;
            }

            CG_DrawStringExt(cx, 8, y, (*ci).name.as_ptr(), color.as_ptr(), qtrue, qtrue, GIANT_WIDTH, GIANT_HEIGHT, 0);
            s = va!(c!("%i"), (*ci).score);
            CG_DrawStringExt(cx, right_x(s), y, s, color.as_ptr(), qtrue, qtrue, GIANT_WIDTH, GIANT_HEIGHT, 0);
            y += 64;
        }
    }
}

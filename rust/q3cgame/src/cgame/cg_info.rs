//! cg_info.c: display information while data is being loading: the
//! levelshot, the icons of the players and items as they are registered,
//! and the server's and the map's information.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;
use std::ffi::CString;

pub const MAX_LOADING_PLAYER_ICONS: usize = 16;
pub const MAX_LOADING_ITEM_ICONS: usize = 26;

fn CG_DrawLoadingIcons(cx: Cx) {
    let mut n: c_int = 0;
    while n < cx.loadingPlayerIconCount {
        let x = 16 + n * 78;
        let y = 324 - 40;
        CG_DrawPic(cx, x as f32, y as f32, 64.0, 64.0, cx.loadingPlayerIcons[n as usize]);
        n += 1;
    }

    n = 0;
    while n < cx.loadingItemIconCount {
        let mut y = 400 - 40;
        if n >= 13 {
            y += 40;
        }
        let x = 16 + n % 13 * 48;
        CG_DrawPic(cx, x as f32, y as f32, 32.0, 32.0, cx.loadingItemIcons[n as usize]);
        n += 1;
    }
}

pub fn CG_LoadingString(mut cx: Cx, s: &CStr) {
    Q_strncpyz(&mut cx.cg.infoScreenText, s);

    update_screen(cx);
}

pub fn CG_LoadingItem(mut cx: Cx, itemNum: c_int) {
    let item = &bg_itemlist[itemNum as usize];

    if let Some(icon) = item.icon {
        if cx.loadingItemIconCount < MAX_LOADING_ITEM_ICONS as c_int {
            let slot = cx.loadingItemIconCount as usize;
            cx.loadingItemIcons[slot] = trap_R_RegisterShaderNoMip(icon);
            cx.loadingItemIconCount += 1;
        }
    }

    // pickup_name is never NULL for the items the server lists
    CG_LoadingString(cx, item.pickup_name.unwrap_or(c""));
}

pub fn CG_LoadingClient(mut cx: Cx, clientNum: c_int) {
    let mut personality = [0 as c_char; MAX_QPATH as usize];
    let mut model = [0 as c_char; MAX_QPATH as usize];
    let mut iconName = [0 as c_char; MAX_QPATH as usize];

    let info = CG_ConfigString(cx, CS_PLAYERS as c_int + clientNum);

    if cx.loadingPlayerIconCount < MAX_LOADING_PLAYER_ICONS as c_int {
        let k = cx.loadingPlayerIconCount as usize;
        Q_strncpyz(&mut model, &Info_ValueForKey(&info, c"model"));
        // the skin is what follows the last '/' of the model, which is cut there
        let skin: CString = match Q_strrchr(cstr(&model), b'/' as c_int) {
            Some(off) => {
                model[off] = 0;
                cstr(&model[off + 1..]).to_owned()
            }
            None => c"default".to_owned(),
        };

        com_sprintf!(&mut iconName, c"models/players/%s/icon_%s.tga", cstr(&model), &skin);

        cx.loadingPlayerIcons[k] = trap_R_RegisterShaderNoMip(cstr(&iconName));
        if cx.loadingPlayerIcons[k] == 0 {
            com_sprintf!(&mut iconName, c"models/players/characters/%s/icon_%s.tga", cstr(&model), &skin);
            cx.loadingPlayerIcons[k] = trap_R_RegisterShaderNoMip(cstr(&iconName));
        }
        if cx.loadingPlayerIcons[k] == 0 {
            com_sprintf!(&mut iconName, c"models/players/%s/icon_%s.tga", DEFAULT_MODEL, c"default");
            cx.loadingPlayerIcons[k] = trap_R_RegisterShaderNoMip(cstr(&iconName));
        }
        if cx.loadingPlayerIcons[k] != 0 {
            cx.loadingPlayerIconCount += 1;
        }
    }

    Q_strncpyz(&mut personality, &Info_ValueForKey(&info, c"n"));
    Q_CleanStr(&mut personality);

    if cx.cgs.gametype == GT_SINGLE_PLAYER {
        trap_S_RegisterSound(&va!(c"sound/player/announce/%s.wav", cstr(&personality)), true);
    }

    CG_LoadingString(cx, cstr(&personality));
}

/// The style of every line of CG_DrawInformation
const INFO_STYLE: c_int = UI_CENTER | UI_SMALLFONT | UI_DROPSHADOW;

/// CG_DrawInformation: draw all the status / pacifier stuff during level
/// loading
pub fn CG_DrawInformation(cx: Cx) {
    let mut buf = [0 as c_char; 1024];
    let white = &colorWhite;

    let info = CG_ConfigString(cx, CS_SERVERINFO as c_int);
    let sysInfo = CG_ConfigString(cx, CS_SYSTEMINFO as c_int);

    let mapname = Info_ValueForKey(&info, c"mapname");
    let mut levelshot = trap_R_RegisterShaderNoMip(&va!(c"levelshots/%s.tga", &mapname));
    if levelshot == 0 {
        levelshot = trap_R_RegisterShaderNoMip(c"menu/art/unknownmap");
    }
    trap_R_SetColor(None);
    CG_DrawPic(cx, 0.0, 0.0, SCREEN_WIDTH as f32, SCREEN_HEIGHT as f32, levelshot);

    // blend a detail texture over it
    let detail = trap_R_RegisterShader(c"levelShotDetail");
    trap_R_DrawStretchPic(
        0.0,
        0.0,
        cx.cgs.glconfig.vidWidth as f32,
        cx.cgs.glconfig.vidHeight as f32,
        0.0,
        0.0,
        2.5,
        2.0,
        detail,
    );

    // draw the icons of things as they are loaded
    CG_DrawLoadingIcons(cx);

    // the first 150 rows are reserved for the client connection
    // screen to write into
    if cx.cg.infoScreenText[0] != 0 {
        UI_DrawProportionalString(
            cx,
            320,
            128 - 32,
            &va!(c"Loading... %s", cstr(&cx.cg.infoScreenText)),
            INFO_STYLE,
            white,
        );
    } else {
        UI_DrawProportionalString(cx, 320, 128 - 32, c"Awaiting snapshot...", INFO_STYLE, white);
    }

    // draw info string information

    let mut y: c_int = 180 - 32;

    // don't print server lines if playing a local game
    trap_Cvar_VariableStringBuffer(c"sv_running", &mut buf);
    if atoi(cstr(&buf)) == 0 {
        // server hostname
        Q_strncpyz(&mut buf, &Info_ValueForKey(&info, c"sv_hostname"));
        Q_CleanStr(&mut buf);
        UI_DrawProportionalString(cx, 320, y, cstr(&buf), INFO_STYLE, white);
        y += PROP_HEIGHT;

        // pure server
        let s = Info_ValueForKey(&sysInfo, c"sv_pure");
        if s.to_bytes().first() == Some(&b'1') {
            UI_DrawProportionalString(cx, 320, y, c"Pure Server", INFO_STYLE, white);
            y += PROP_HEIGHT;
        }

        // server-specific message of the day
        let s = CG_ConfigString(cx, CS_MOTD as c_int);
        if !s.is_empty() {
            UI_DrawProportionalString(cx, 320, y, &s, INFO_STYLE, white);
            y += PROP_HEIGHT;
        }

        // some extra space after hostname and motd
        y += 10;
    }

    // map-specific message (long map name)
    let s = CG_ConfigString(cx, CS_MESSAGE as c_int);
    if !s.is_empty() {
        UI_DrawProportionalString(cx, 320, y, &s, INFO_STYLE, white);
        y += PROP_HEIGHT;
    }

    // cheats warning
    let s = Info_ValueForKey(&sysInfo, c"sv_cheats");
    if s.to_bytes().first() == Some(&b'1') {
        UI_DrawProportionalString(cx, 320, y, c"CHEATS ARE ENABLED", INFO_STYLE, white);
        y += PROP_HEIGHT;
    }

    // game type
    let s = match cx.cgs.gametype {
        GT_FFA => c"Free For All",
        GT_SINGLE_PLAYER => c"Single Player",
        GT_TOURNAMENT => c"Tournament",
        GT_TEAM => c"Team Deathmatch",
        GT_CTF => c"Capture The Flag",
        #[cfg(missionpack)]
        GT_1FCTF => c"One Flag CTF",
        #[cfg(missionpack)]
        GT_OBELISK => c"Overload",
        #[cfg(missionpack)]
        GT_HARVESTER => c"Harvester",
        _ => c"Unknown Gametype",
    };
    UI_DrawProportionalString(cx, 320, y, s, INFO_STYLE, white);
    y += PROP_HEIGHT;

    let mut value = atoi(&Info_ValueForKey(&info, c"timelimit"));
    if value != 0 {
        UI_DrawProportionalString(cx, 320, y, &va!(c"timelimit %i", value), INFO_STYLE, white);
        y += PROP_HEIGHT;
    }

    if cx.cgs.gametype < GT_CTF {
        value = atoi(&Info_ValueForKey(&info, c"fraglimit"));
        if value != 0 {
            UI_DrawProportionalString(cx, 320, y, &va!(c"fraglimit %i", value), INFO_STYLE, white);
            y += PROP_HEIGHT;
        }
    }

    if cx.cgs.gametype >= GT_CTF {
        value = atoi(&Info_ValueForKey(&info, c"capturelimit"));
        if value != 0 {
            UI_DrawProportionalString(cx, 320, y, &va!(c"capturelimit %i", value), INFO_STYLE, white);
            #[allow(unused_assignments)]
            {
                y += PROP_HEIGHT;
            }
        }
    }
}

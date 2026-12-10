//! cg_info.c: display information while data is being loading: the
//! levelshot, the icons of the players and items as they are registered,
//! and the server's and the map's information.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

pub const MAX_LOADING_PLAYER_ICONS: usize = 16;
pub const MAX_LOADING_ITEM_ICONS: usize = 26;

unsafe fn CG_DrawLoadingIcons(cx: Cx) {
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

pub unsafe extern "C-unwind" fn CG_LoadingString(mut cx: Cx, s: *const c_char) {
    Q_strncpyz(cx.cg.infoScreenText.as_mut_ptr(), s, size_of_val(&cx.cg.infoScreenText) as c_int);

    trap_UpdateScreen();
}

pub unsafe extern "C-unwind" fn CG_LoadingItem(mut cx: Cx, itemNum: c_int) {
    let item = (addr_of_mut!(bg_itemlist) as *mut gitem_t).offset(itemNum as isize);

    if !(*item).icon.is_null() && cx.loadingItemIconCount < MAX_LOADING_ITEM_ICONS as c_int {
        let slot = cx.loadingItemIconCount as usize;
        cx.loadingItemIcons[slot] = trap_R_RegisterShaderNoMip(cstr((*item).icon));
        cx.loadingItemIconCount += 1;
    }

    CG_LoadingString(cx, (*item).pickup_name);
}

pub unsafe extern "C-unwind" fn CG_LoadingClient(mut cx: Cx, clientNum: c_int) {
    let mut personality = [0 as c_char; MAX_QPATH as usize];
    let mut model = [0 as c_char; MAX_QPATH as usize];
    let mut iconName = [0 as c_char; MAX_QPATH as usize];

    let info = CG_ConfigString(cx, CS_PLAYERS as c_int + clientNum);

    if cx.loadingPlayerIconCount < MAX_LOADING_PLAYER_ICONS as c_int {
        let k = cx.loadingPlayerIconCount as usize;
        Q_strncpyz(model.as_mut_ptr(), Info_ValueForKey(info, c!("model")), size_of_val(&model) as c_int);
        let mut skin = Q_strrchr(model.as_ptr(), b'/' as c_int) as *const c_char;
        if !skin.is_null() {
            *(skin as *mut c_char) = 0;
            skin = skin.add(1);
        } else {
            skin = c!("default");
        }

        com_sprintf!(
            iconName.as_mut_ptr(),
            MAX_QPATH as c_int,
            c!("models/players/%s/icon_%s.tga"),
            model.as_ptr(),
            skin
        );

        cx.loadingPlayerIcons[k] = trap_R_RegisterShaderNoMip(cstr(iconName.as_ptr()));
        if cx.loadingPlayerIcons[k] == 0 {
            com_sprintf!(
                iconName.as_mut_ptr(),
                MAX_QPATH as c_int,
                c!("models/players/characters/%s/icon_%s.tga"),
                model.as_ptr(),
                skin,
            );
            cx.loadingPlayerIcons[k] = trap_R_RegisterShaderNoMip(cstr(iconName.as_ptr()));
        }
        if cx.loadingPlayerIcons[k] == 0 {
            com_sprintf!(
                iconName.as_mut_ptr(),
                MAX_QPATH as c_int,
                c!("models/players/%s/icon_%s.tga"),
                DEFAULT_MODEL.as_ptr() as *const c_char,
                c!("default"),
            );
            cx.loadingPlayerIcons[k] = trap_R_RegisterShaderNoMip(cstr(iconName.as_ptr()));
        }
        if cx.loadingPlayerIcons[k] != 0 {
            cx.loadingPlayerIconCount += 1;
        }
    }

    Q_strncpyz(personality.as_mut_ptr(), Info_ValueForKey(info, c!("n")), size_of_val(&personality) as c_int);
    Q_CleanStr(personality.as_mut_ptr());

    if cx.cgs.gametype == GT_SINGLE_PLAYER {
        trap_S_RegisterSound(cstr(va!(c!("sound/player/announce/%s.wav"), personality.as_ptr())), true);
    }

    CG_LoadingString(cx, personality.as_ptr());
}

/// The style of every line of CG_DrawInformation
const INFO_STYLE: c_int = UI_CENTER | UI_SMALLFONT | UI_DROPSHADOW;

/// CG_DrawInformation: draw all the status / pacifier stuff during level
/// loading
pub unsafe extern "C-unwind" fn CG_DrawInformation(cx: Cx) {
    let mut buf = [0 as c_char; 1024];
    let white = addr_of_mut!(colorWhite) as *mut vec_t;

    let info = CG_ConfigString(cx, CS_SERVERINFO as c_int);
    let sysInfo = CG_ConfigString(cx, CS_SYSTEMINFO as c_int);

    let mut s: *const c_char = Info_ValueForKey(info, c!("mapname"));
    let mut levelshot = trap_R_RegisterShaderNoMip(cstr(va!(c!("levelshots/%s.tga"), s)));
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
            va!(c!("Loading... %s"), cx.cg.infoScreenText.as_ptr()),
            INFO_STYLE,
            white,
        );
    } else {
        UI_DrawProportionalString(cx, 320, 128 - 32, c!("Awaiting snapshot..."), INFO_STYLE, white);
    }

    // draw info string information

    let mut y: c_int = 180 - 32;

    // don't print server lines if playing a local game
    trap_Cvar_VariableStringBuffer(c"sv_running", &mut buf);
    if atoi(buf.as_ptr()) == 0 {
        // server hostname
        Q_strncpyz(buf.as_mut_ptr(), Info_ValueForKey(info, c!("sv_hostname")), 1024);
        Q_CleanStr(buf.as_mut_ptr());
        UI_DrawProportionalString(cx, 320, y, buf.as_ptr(), INFO_STYLE, white);
        y += PROP_HEIGHT;

        // pure server
        s = Info_ValueForKey(sysInfo, c!("sv_pure"));
        if *s == b'1' as c_char {
            UI_DrawProportionalString(cx, 320, y, c!("Pure Server"), INFO_STYLE, white);
            y += PROP_HEIGHT;
        }

        // server-specific message of the day
        s = CG_ConfigString(cx, CS_MOTD as c_int);
        if *s != 0 {
            UI_DrawProportionalString(cx, 320, y, s, INFO_STYLE, white);
            y += PROP_HEIGHT;
        }

        // some extra space after hostname and motd
        y += 10;
    }

    // map-specific message (long map name)
    s = CG_ConfigString(cx, CS_MESSAGE as c_int);
    if *s != 0 {
        UI_DrawProportionalString(cx, 320, y, s, INFO_STYLE, white);
        y += PROP_HEIGHT;
    }

    // cheats warning
    s = Info_ValueForKey(sysInfo, c!("sv_cheats"));
    if *s == b'1' as c_char {
        UI_DrawProportionalString(cx, 320, y, c!("CHEATS ARE ENABLED"), INFO_STYLE, white);
        y += PROP_HEIGHT;
    }

    // game type
    s = match cx.cgs.gametype {
        GT_FFA => c!("Free For All"),
        GT_SINGLE_PLAYER => c!("Single Player"),
        GT_TOURNAMENT => c!("Tournament"),
        GT_TEAM => c!("Team Deathmatch"),
        GT_CTF => c!("Capture The Flag"),
        #[cfg(missionpack)]
        GT_1FCTF => c!("One Flag CTF"),
        #[cfg(missionpack)]
        GT_OBELISK => c!("Overload"),
        #[cfg(missionpack)]
        GT_HARVESTER => c!("Harvester"),
        _ => c!("Unknown Gametype"),
    };
    UI_DrawProportionalString(cx, 320, y, s, INFO_STYLE, white);
    y += PROP_HEIGHT;

    let mut value = atoi(Info_ValueForKey(info, c!("timelimit")));
    if value != 0 {
        UI_DrawProportionalString(cx, 320, y, va!(c!("timelimit %i"), value), INFO_STYLE, white);
        y += PROP_HEIGHT;
    }

    if cx.cgs.gametype < GT_CTF {
        value = atoi(Info_ValueForKey(info, c!("fraglimit")));
        if value != 0 {
            UI_DrawProportionalString(cx, 320, y, va!(c!("fraglimit %i"), value), INFO_STYLE, white);
            y += PROP_HEIGHT;
        }
    }

    if cx.cgs.gametype >= GT_CTF {
        value = atoi(Info_ValueForKey(info, c!("capturelimit")));
        if value != 0 {
            UI_DrawProportionalString(cx, 320, y, va!(c!("capturelimit %i"), value), INFO_STYLE, white);
            #[allow(unused_assignments)]
            {
                y += PROP_HEIGHT;
            }
        }
    }
}

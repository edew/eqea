//! cg_info.c: display information while data is being loading: the
//! levelshot, the icons of the players and items as they are registered,
//! and the server's and the map's information.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

const MAX_LOADING_PLAYER_ICONS: usize = 16;
const MAX_LOADING_ITEM_ICONS: usize = 26;

static mut loadingPlayerIconCount: c_int = 0;
static mut loadingItemIconCount: c_int = 0;
static mut loadingPlayerIcons: [qhandle_t; MAX_LOADING_PLAYER_ICONS] = [0; MAX_LOADING_PLAYER_ICONS];
static mut loadingItemIcons: [qhandle_t; MAX_LOADING_ITEM_ICONS] = [0; MAX_LOADING_ITEM_ICONS];

unsafe fn CG_DrawLoadingIcons() {
    let mut n: c_int = 0;
    while n < loadingPlayerIconCount {
        let x = 16 + n * 78;
        let y = 324 - 40;
        CG_DrawPic(x as f32, y as f32, 64.0, 64.0, loadingPlayerIcons[n as usize]);
        n += 1;
    }

    n = 0;
    while n < loadingItemIconCount {
        let mut y = 400 - 40;
        if n >= 13 {
            y += 40;
        }
        let x = 16 + n % 13 * 48;
        CG_DrawPic(x as f32, y as f32, 32.0, 32.0, loadingItemIcons[n as usize]);
        n += 1;
    }
}

#[no_mangle]
pub unsafe extern "C" fn CG_LoadingString(s: *const c_char) {
    Q_strncpyz(cg.infoScreenText.as_mut_ptr(), s, size_of_val(&cg.infoScreenText) as c_int);

    trap_UpdateScreen();
}

#[no_mangle]
pub unsafe extern "C" fn CG_LoadingItem(itemNum: c_int) {
    let item = (addr_of_mut!(bg_itemlist) as *mut gitem_t).offset(itemNum as isize);

    if !(*item).icon.is_null() && loadingItemIconCount < MAX_LOADING_ITEM_ICONS as c_int {
        loadingItemIcons[loadingItemIconCount as usize] = trap_R_RegisterShaderNoMip((*item).icon);
        loadingItemIconCount += 1;
    }

    CG_LoadingString((*item).pickup_name);
}

#[no_mangle]
pub unsafe extern "C" fn CG_LoadingClient(clientNum: c_int) {
    let mut personality = [0 as c_char; MAX_QPATH as usize];
    let mut model = [0 as c_char; MAX_QPATH as usize];
    let mut iconName = [0 as c_char; MAX_QPATH as usize];

    let info = CG_ConfigString(CS_PLAYERS as c_int + clientNum);

    if loadingPlayerIconCount < MAX_LOADING_PLAYER_ICONS as c_int {
        let k = loadingPlayerIconCount as usize;
        Q_strncpyz(model.as_mut_ptr(), Info_ValueForKey(info, c!("model")), size_of_val(&model) as c_int);
        let mut skin = Q_strrchr(model.as_ptr(), b'/' as c_int) as *const c_char;
        if !skin.is_null() {
            *(skin as *mut c_char) = 0;
            skin = skin.add(1);
        } else {
            skin = c!("default");
        }

        Com_sprintf(iconName.as_mut_ptr(), MAX_QPATH as c_int, c!("models/players/%s/icon_%s.tga"), model.as_ptr(), skin);

        loadingPlayerIcons[k] = trap_R_RegisterShaderNoMip(iconName.as_ptr());
        if loadingPlayerIcons[k] == 0 {
            Com_sprintf(
                iconName.as_mut_ptr(),
                MAX_QPATH as c_int,
                c!("models/players/characters/%s/icon_%s.tga"),
                model.as_ptr(),
                skin,
            );
            loadingPlayerIcons[k] = trap_R_RegisterShaderNoMip(iconName.as_ptr());
        }
        if loadingPlayerIcons[k] == 0 {
            Com_sprintf(
                iconName.as_mut_ptr(),
                MAX_QPATH as c_int,
                c!("models/players/%s/icon_%s.tga"),
                DEFAULT_MODEL.as_ptr() as *const c_char,
                c!("default"),
            );
            loadingPlayerIcons[k] = trap_R_RegisterShaderNoMip(iconName.as_ptr());
        }
        if loadingPlayerIcons[k] != 0 {
            loadingPlayerIconCount += 1;
        }
    }

    Q_strncpyz(personality.as_mut_ptr(), Info_ValueForKey(info, c!("n")), size_of_val(&personality) as c_int);
    Q_CleanStr(personality.as_mut_ptr());

    if cgs.gametype == GT_SINGLE_PLAYER {
        trap_S_RegisterSound(va(c!("sound/player/announce/%s.wav"), personality.as_ptr()), qtrue);
    }

    CG_LoadingString(personality.as_ptr());
}

/// The style of every line of CG_DrawInformation
const INFO_STYLE: c_int = UI_CENTER | UI_SMALLFONT | UI_DROPSHADOW;

/// CG_DrawInformation: draw all the status / pacifier stuff during level
/// loading
#[no_mangle]
pub unsafe extern "C" fn CG_DrawInformation() {
    let mut buf = [0 as c_char; 1024];
    let white = addr_of_mut!(colorWhite) as *mut vec_t;

    let info = CG_ConfigString(CS_SERVERINFO as c_int);
    let sysInfo = CG_ConfigString(CS_SYSTEMINFO as c_int);

    let mut s: *const c_char = Info_ValueForKey(info, c!("mapname"));
    let mut levelshot = trap_R_RegisterShaderNoMip(va(c!("levelshots/%s.tga"), s));
    if levelshot == 0 {
        levelshot = trap_R_RegisterShaderNoMip(c!("menu/art/unknownmap"));
    }
    trap_R_SetColor(null());
    CG_DrawPic(0.0, 0.0, SCREEN_WIDTH as f32, SCREEN_HEIGHT as f32, levelshot);

    // blend a detail texture over it
    let detail = trap_R_RegisterShader(c!("levelShotDetail"));
    trap_R_DrawStretchPic(0.0, 0.0, cgs.glconfig.vidWidth as f32, cgs.glconfig.vidHeight as f32, 0.0, 0.0, 2.5, 2.0, detail);

    // draw the icons of things as they are loaded
    CG_DrawLoadingIcons();

    // the first 150 rows are reserved for the client connection
    // screen to write into
    if cg.infoScreenText[0] != 0 {
        UI_DrawProportionalString(320, 128 - 32, va(c!("Loading... %s"), cg.infoScreenText.as_ptr()), INFO_STYLE, white);
    } else {
        UI_DrawProportionalString(320, 128 - 32, c!("Awaiting snapshot..."), INFO_STYLE, white);
    }

    // draw info string information

    let mut y: c_int = 180 - 32;

    // don't print server lines if playing a local game
    trap_Cvar_VariableStringBuffer(c!("sv_running"), buf.as_mut_ptr(), size_of_val(&buf) as c_int);
    if atoi(buf.as_ptr()) == 0 {
        // server hostname
        Q_strncpyz(buf.as_mut_ptr(), Info_ValueForKey(info, c!("sv_hostname")), 1024);
        Q_CleanStr(buf.as_mut_ptr());
        UI_DrawProportionalString(320, y, buf.as_ptr(), INFO_STYLE, white);
        y += PROP_HEIGHT;

        // pure server
        s = Info_ValueForKey(sysInfo, c!("sv_pure"));
        if *s == b'1' as c_char {
            UI_DrawProportionalString(320, y, c!("Pure Server"), INFO_STYLE, white);
            y += PROP_HEIGHT;
        }

        // server-specific message of the day
        s = CG_ConfigString(CS_MOTD as c_int);
        if *s != 0 {
            UI_DrawProportionalString(320, y, s, INFO_STYLE, white);
            y += PROP_HEIGHT;
        }

        // some extra space after hostname and motd
        y += 10;
    }

    // map-specific message (long map name)
    s = CG_ConfigString(CS_MESSAGE as c_int);
    if *s != 0 {
        UI_DrawProportionalString(320, y, s, INFO_STYLE, white);
        y += PROP_HEIGHT;
    }

    // cheats warning
    s = Info_ValueForKey(sysInfo, c!("sv_cheats"));
    if *s == b'1' as c_char {
        UI_DrawProportionalString(320, y, c!("CHEATS ARE ENABLED"), INFO_STYLE, white);
        y += PROP_HEIGHT;
    }

    // game type
    s = match cgs.gametype {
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
    UI_DrawProportionalString(320, y, s, INFO_STYLE, white);
    y += PROP_HEIGHT;

    let mut value = atoi(Info_ValueForKey(info, c!("timelimit")));
    if value != 0 {
        UI_DrawProportionalString(320, y, va(c!("timelimit %i"), value), INFO_STYLE, white);
        y += PROP_HEIGHT;
    }

    if cgs.gametype < GT_CTF {
        value = atoi(Info_ValueForKey(info, c!("fraglimit")));
        if value != 0 {
            UI_DrawProportionalString(320, y, va(c!("fraglimit %i"), value), INFO_STYLE, white);
            y += PROP_HEIGHT;
        }
    }

    if cgs.gametype >= GT_CTF {
        value = atoi(Info_ValueForKey(info, c!("capturelimit")));
        if value != 0 {
            UI_DrawProportionalString(320, y, va(c!("capturelimit %i"), value), INFO_STYLE, white);
            #[allow(unused_assignments)]
            {
                y += PROP_HEIGHT;
            }
        }
    }
}

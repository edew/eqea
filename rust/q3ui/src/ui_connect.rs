//! ui_connect.c: the connection screen.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

/// What the connect screen showed last
pub struct ConnectState {
    lastConnState: connstate_t,
    lastLoadingText: [c_char; MAX_INFO_VALUE as usize],
}

impl ConnectState {
    pub const fn new() -> ConnectState {
        ConnectState { lastConnState: 0, lastLoadingText: [0; MAX_INFO_VALUE as usize] }
    }
}

unsafe fn UI_ReadableSize(buf: *mut c_char, bufsize: c_int, value: c_int) {
    if value > 1024 * 1024 * 1024 {
        // gigs
        com_sprintf!(buf, bufsize, c!("%d"), value / (1024 * 1024 * 1024));
        com_sprintf!(
            buf.add(strlen(buf)),
            bufsize - strlen(buf) as c_int,
            c!(".%02d GB"),
            (value % (1024 * 1024 * 1024)).wrapping_mul(100) / (1024 * 1024 * 1024),
        );
    } else if value > 1024 * 1024 {
        // megs
        com_sprintf!(buf, bufsize, c!("%d"), value / (1024 * 1024));
        com_sprintf!(
            buf.add(strlen(buf)),
            bufsize - strlen(buf) as c_int,
            c!(".%02d MB"),
            (value % (1024 * 1024)) * 100 / (1024 * 1024),
        );
    } else if value > 1024 {
        // kilos
        com_sprintf!(buf, bufsize, c!("%d KB"), value / 1024);
    } else {
        // bytes
        com_sprintf!(buf, bufsize, c!("%d bytes"), value);
    }
}

// Assumes time is in msec
unsafe fn UI_PrintTime(buf: *mut c_char, bufsize: c_int, mut time: c_int) {
    time /= 1000; // change to seconds

    if time > 3600 {
        // in the hours range
        com_sprintf!(buf, bufsize, c!("%d hr %d min"), time / 3600, (time % 3600) / 60);
    } else if time > 60 {
        // mins
        com_sprintf!(buf, bufsize, c!("%d min %d sec"), time / 60, time % 60);
    } else {
        // secs
        com_sprintf!(buf, bufsize, c!("%d sec"), time);
    }
}

unsafe fn UI_DisplayDownloadInfo(ui: &mut Ui, downloadName: *const c_char) {
    static dlText: [u8; 13] = *b"Downloading:\0";
    static etaText: [u8; 21] = *b"Estimated time left:\0";
    static xferText: [u8; 15] = *b"Transfer rate:\0";

    let downloadSize: c_int;
    let downloadCount: c_int;
    let downloadTime: c_int;
    let mut dlSizeBuf = [0 as c_char; 64];
    let mut totalSizeBuf = [0 as c_char; 64];
    let mut xferRateBuf = [0 as c_char; 64];
    let mut dlTimeBuf = [0 as c_char; 64];
    let xferRate: c_int;
    let mut width: c_int;
    let mut leftWidth: c_int;
    let style: c_int = UI_LEFT | UI_SMALLFONT | UI_DROPSHADOW;
    let s: *const c_char;
    let dl = dlText.as_ptr() as *const c_char;
    let eta = etaText.as_ptr() as *const c_char;
    let xfer = xferText.as_ptr() as *const c_char;

    downloadSize = c_ftoi(trap_Cvar_VariableValue(c"cl_downloadSize"));
    downloadCount = c_ftoi(trap_Cvar_VariableValue(c"cl_downloadCount"));
    downloadTime = c_ftoi(trap_Cvar_VariableValue(c"cl_downloadTime"));

    // (#if 0 bk010104: the values to stderr)

    width = c_ftoi(UI_ProportionalStringWidth(dl) as f32 * UI_ProportionalSizeScale(style));
    leftWidth = width;
    width = c_ftoi(UI_ProportionalStringWidth(eta) as f32 * UI_ProportionalSizeScale(style));
    if width > leftWidth {
        leftWidth = width;
    }
    width = c_ftoi(UI_ProportionalStringWidth(xfer) as f32 * UI_ProportionalSizeScale(style));
    if width > leftWidth {
        leftWidth = width;
    }
    leftWidth += 16;

    UI_DrawProportionalString(ui, 8, 128, dl, style, color_white.as_ptr().cast_mut());
    UI_DrawProportionalString(ui, 8, 160, eta, style, color_white.as_ptr().cast_mut());
    UI_DrawProportionalString(ui, 8, 224, xfer, style, color_white.as_ptr().cast_mut());

    if downloadSize > 0 {
        s = va!(c!("%s (%d%%)"), downloadName, downloadCount.wrapping_mul(100) / downloadSize);
    } else {
        s = downloadName;
    }

    UI_DrawProportionalString(ui, leftWidth, 128, s, style, color_white.as_ptr().cast_mut());

    UI_ReadableSize(dlSizeBuf.as_mut_ptr(), dlSizeBuf.len() as c_int, downloadCount);
    UI_ReadableSize(totalSizeBuf.as_mut_ptr(), totalSizeBuf.len() as c_int, downloadSize);

    if downloadCount < 4096 || downloadTime == 0 {
        UI_DrawProportionalString(ui, leftWidth, 160, c!("estimating"), style, color_white.as_ptr().cast_mut());
        UI_DrawProportionalString(
            ui,
            leftWidth,
            192,
            va!(c!("(%s of %s copied)"), dlSizeBuf.as_ptr(), totalSizeBuf.as_ptr()),
            style,
            color_white.as_ptr().cast_mut(),
        );
    } else {
        // bk010108
        //float elapsedTime = (float)(uis.realtime - downloadTime); // current - start (msecs)
        //elapsedTime = elapsedTime * 0.001f; // in seconds
        //if ( elapsedTime <= 0.0f ) elapsedTime == 0.0f;
        if ui.uis.realtime.wrapping_sub(downloadTime) / 1000 != 0 {
            xferRate = c_div(downloadCount, ui.uis.realtime.wrapping_sub(downloadTime) / 1000);
            //xferRate = (int)( ((float)downloadCount) / elapsedTime);
        } else {
            xferRate = 0;
        }

        UI_ReadableSize(xferRateBuf.as_mut_ptr(), xferRateBuf.len() as c_int, xferRate);

        // Extrapolate estimated completion time
        if downloadSize != 0 && xferRate != 0 {
            let mut n: c_int = c_div(downloadSize, xferRate); // estimated time for entire d/l in secs

            // We do it in K (/1024) because we'd overflow around 4MB
            n = n.wrapping_sub(c_div((downloadCount / 1024).wrapping_mul(n), downloadSize / 1024)).wrapping_mul(1000);

            UI_PrintTime(dlTimeBuf.as_mut_ptr(), dlTimeBuf.len() as c_int, n); // bk010104
                                                                               //(n - (((downloadCount/1024) * n) / (downloadSize/1024))) * 1000);

            UI_DrawProportionalString(ui, leftWidth, 160, dlTimeBuf.as_ptr(), style, color_white.as_ptr().cast_mut());
            UI_DrawProportionalString(
                ui,
                leftWidth,
                192,
                va!(c!("(%s of %s copied)"), dlSizeBuf.as_ptr(), totalSizeBuf.as_ptr()),
                style,
                color_white.as_ptr().cast_mut(),
            );
        } else {
            UI_DrawProportionalString(ui, leftWidth, 160, c!("estimating"), style, color_white.as_ptr().cast_mut());
            if downloadSize != 0 {
                UI_DrawProportionalString(
                    ui,
                    leftWidth,
                    192,
                    va!(c!("(%s of %s copied)"), dlSizeBuf.as_ptr(), totalSizeBuf.as_ptr()),
                    style,
                    color_white.as_ptr().cast_mut(),
                );
            } else {
                UI_DrawProportionalString(
                    ui,
                    leftWidth,
                    192,
                    va!(c!("(%s copied)"), dlSizeBuf.as_ptr()),
                    style,
                    color_white.as_ptr().cast_mut(),
                );
            }
        }

        if xferRate != 0 {
            UI_DrawProportionalString(
                ui,
                leftWidth,
                224,
                va!(c!("%s/Sec"), xferRateBuf.as_ptr()),
                style,
                color_white.as_ptr().cast_mut(),
            );
        }
    }
}

/*
========================
UI_DrawConnectScreen

This will also be overlaid on the cgame info screen during loading
to prevent it from blinking away too rapidly on local or lan games.
========================
*/
pub unsafe fn UI_DrawConnectScreen(ui: &mut Ui, overlay: qboolean) {
    let s: *const c_char;
    let mut cstate: uiClientState_t = std::mem::zeroed();
    let mut info = [0 as c_char; MAX_INFO_VALUE as usize];

    Menu_Cache(ui);

    if overlay == 0 {
        // draw the dialog background
        UI_SetColor(color_white.as_ptr());
        UI_DrawHandlePic(ui, 0.0, 0.0, SCREEN_WIDTH as f32, SCREEN_HEIGHT as f32, ui.uis.menuBackShader);
    }

    // see what information we should display
    trap_GetClientState(&mut cstate);

    info[0] = 0;
    if trap_GetConfigString(CS_SERVERINFO as c_int, &mut info) != 0 {
        UI_DrawProportionalString(
            ui,
            320,
            16,
            va!(c!("Loading %s"), Info_ValueForKey(info.as_ptr(), c!("mapname"))),
            UI_BIGFONT | UI_CENTER | UI_DROPSHADOW,
            color_white.as_ptr().cast_mut(),
        );
    }

    UI_DrawProportionalString(
        ui,
        320,
        64,
        va!(c!("Connecting to %s"), cstate.servername.as_ptr()),
        UI_CENTER | UI_SMALLFONT | UI_DROPSHADOW,
        menu_text_color.as_ptr().cast_mut(),
    );
    //UI_DrawProportionalString( 320, 96, "Press Esc to abort", UI_CENTER|UI_SMALLFONT|UI_DROPSHADOW, menu_text_color );

    // display global MOTD at bottom
    UI_DrawProportionalString(
        ui,
        SCREEN_WIDTH / 2,
        SCREEN_HEIGHT - 32,
        Info_ValueForKey(cstate.updateInfoString.as_ptr(), c!("motd")),
        UI_CENTER | UI_SMALLFONT | UI_DROPSHADOW,
        menu_text_color.as_ptr().cast_mut(),
    );

    // print any server info (server full, bad version, etc)
    // ordered comparisons of connstate_t as ints, as the port had them
    // (q3types' enum is unsigned)
    if (cstate.connState as c_int) < CA_CONNECTED as c_int {
        UI_DrawProportionalString_AutoWrapped(
            ui,
            320,
            192,
            630,
            20,
            cstate.messageString.as_ptr(),
            UI_CENTER | UI_SMALLFONT | UI_DROPSHADOW,
            menu_text_color.as_ptr().cast_mut(),
        );
    }

    // (#if 0: the password field)

    if ui.connect.lastConnState as c_int > cstate.connState as c_int {
        ui.connect.lastLoadingText[0] = 0;
    }
    ui.connect.lastConnState = cstate.connState;

    match cstate.connState {
        CA_CONNECTING => {
            s = va!(c!("Awaiting challenge...%i"), cstate.connectPacketCount);
        }
        CA_CHALLENGING => {
            s = va!(c!("Awaiting connection...%i"), cstate.connectPacketCount);
        }
        CA_CONNECTED => {
            let mut downloadName = [0 as c_char; MAX_INFO_VALUE as usize];

            trap_Cvar_VariableStringBuffer(c"cl_downloadName", &mut downloadName);
            if downloadName[0] != 0 {
                UI_DisplayDownloadInfo(ui, downloadName.as_ptr());
                return;
            }
            s = c!("Awaiting gamestate...");
        }
        // CA_LOADING, CA_PRIMED, default
        _ => return,
    }

    UI_DrawProportionalString(
        ui,
        320,
        128,
        s,
        UI_CENTER | UI_SMALLFONT | UI_DROPSHADOW,
        color_white.as_ptr().cast_mut(),
    );

    // password required / connection rejected information goes here
}

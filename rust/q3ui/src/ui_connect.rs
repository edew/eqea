//! ui_connect.c: the connection screen.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

#[no_mangle]
pub static mut passwordNeeded: qboolean = qtrue;
#[no_mangle]
pub static mut passwordField: menufield_s = unsafe { std::mem::zeroed() };

#[used] // else LLVM shrinks it (it is only compared)
static mut lastConnState: connstate_t = 0;
static mut lastLoadingText: [c_char; MAX_INFO_VALUE as usize] = [0; MAX_INFO_VALUE as usize];

unsafe fn UI_ReadableSize(buf: *mut c_char, bufsize: c_int, value: c_int) {
    if value > 1024 * 1024 * 1024 {
        // gigs
        Com_sprintf(buf, bufsize, c!("%d"), value / (1024 * 1024 * 1024));
        Com_sprintf(
            buf.add(strlen(buf)),
            bufsize - strlen(buf) as c_int,
            c!(".%02d GB"),
            (value % (1024 * 1024 * 1024)).wrapping_mul(100) / (1024 * 1024 * 1024),
        );
    } else if value > 1024 * 1024 {
        // megs
        Com_sprintf(buf, bufsize, c!("%d"), value / (1024 * 1024));
        Com_sprintf(
            buf.add(strlen(buf)),
            bufsize - strlen(buf) as c_int,
            c!(".%02d MB"),
            (value % (1024 * 1024)) * 100 / (1024 * 1024),
        );
    } else if value > 1024 {
        // kilos
        Com_sprintf(buf, bufsize, c!("%d KB"), value / 1024);
    } else {
        // bytes
        Com_sprintf(buf, bufsize, c!("%d bytes"), value);
    }
}

// Assumes time is in msec
unsafe fn UI_PrintTime(buf: *mut c_char, bufsize: c_int, mut time: c_int) {
    time /= 1000; // change to seconds

    if time > 3600 {
        // in the hours range
        Com_sprintf(buf, bufsize, c!("%d hr %d min"), time / 3600, (time % 3600) / 60);
    } else if time > 60 {
        // mins
        Com_sprintf(buf, bufsize, c!("%d min %d sec"), time / 60, time % 60);
    } else {
        // secs
        Com_sprintf(buf, bufsize, c!("%d sec"), time);
    }
}

unsafe fn UI_DisplayDownloadInfo(downloadName: *const c_char) {
    static mut dlText: [u8; 13] = *b"Downloading:\0";
    static mut etaText: [u8; 21] = *b"Estimated time left:\0";
    static mut xferText: [u8; 15] = *b"Transfer rate:\0";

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

    downloadSize = c_ftoi(trap_Cvar_VariableValue(c!("cl_downloadSize")));
    downloadCount = c_ftoi(trap_Cvar_VariableValue(c!("cl_downloadCount")));
    downloadTime = c_ftoi(trap_Cvar_VariableValue(c!("cl_downloadTime")));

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

    UI_DrawProportionalString(8, 128, dl, style, color_white.as_mut_ptr());
    UI_DrawProportionalString(8, 160, eta, style, color_white.as_mut_ptr());
    UI_DrawProportionalString(8, 224, xfer, style, color_white.as_mut_ptr());

    if downloadSize > 0 {
        s = va(c!("%s (%d%%)"), downloadName, downloadCount.wrapping_mul(100) / downloadSize);
    } else {
        s = downloadName;
    }

    UI_DrawProportionalString(leftWidth, 128, s, style, color_white.as_mut_ptr());

    UI_ReadableSize(dlSizeBuf.as_mut_ptr(), dlSizeBuf.len() as c_int, downloadCount);
    UI_ReadableSize(totalSizeBuf.as_mut_ptr(), totalSizeBuf.len() as c_int, downloadSize);

    if downloadCount < 4096 || downloadTime == 0 {
        UI_DrawProportionalString(leftWidth, 160, c!("estimating"), style, color_white.as_mut_ptr());
        UI_DrawProportionalString(
            leftWidth,
            192,
            va(c!("(%s of %s copied)"), dlSizeBuf.as_ptr(), totalSizeBuf.as_ptr()),
            style,
            color_white.as_mut_ptr(),
        );
    } else {
        // bk010108
        //float elapsedTime = (float)(uis.realtime - downloadTime); // current - start (msecs)
        //elapsedTime = elapsedTime * 0.001f; // in seconds
        //if ( elapsedTime <= 0.0f ) elapsedTime == 0.0f;
        if uis.realtime.wrapping_sub(downloadTime) / 1000 != 0 {
            xferRate = c_div(downloadCount, uis.realtime.wrapping_sub(downloadTime) / 1000);
            //xferRate = (int)( ((float)downloadCount) / elapsedTime);
        } else {
            xferRate = 0;
        }

        UI_ReadableSize(xferRateBuf.as_mut_ptr(), xferRateBuf.len() as c_int, xferRate);

        // Extrapolate estimated completion time
        if downloadSize != 0 && xferRate != 0 {
            let mut n: c_int = c_div(downloadSize, xferRate); // estimated time for entire d/l in secs

            // We do it in K (/1024) because we'd overflow around 4MB
            n = n
                .wrapping_sub(c_div((downloadCount / 1024).wrapping_mul(n), downloadSize / 1024))
                .wrapping_mul(1000);

            UI_PrintTime(dlTimeBuf.as_mut_ptr(), dlTimeBuf.len() as c_int, n); // bk010104
            //(n - (((downloadCount/1024) * n) / (downloadSize/1024))) * 1000);

            UI_DrawProportionalString(leftWidth, 160, dlTimeBuf.as_ptr(), style, color_white.as_mut_ptr());
            UI_DrawProportionalString(
                leftWidth,
                192,
                va(c!("(%s of %s copied)"), dlSizeBuf.as_ptr(), totalSizeBuf.as_ptr()),
                style,
                color_white.as_mut_ptr(),
            );
        } else {
            UI_DrawProportionalString(leftWidth, 160, c!("estimating"), style, color_white.as_mut_ptr());
            if downloadSize != 0 {
                UI_DrawProportionalString(
                    leftWidth,
                    192,
                    va(c!("(%s of %s copied)"), dlSizeBuf.as_ptr(), totalSizeBuf.as_ptr()),
                    style,
                    color_white.as_mut_ptr(),
                );
            } else {
                UI_DrawProportionalString(
                    leftWidth,
                    192,
                    va(c!("(%s copied)"), dlSizeBuf.as_ptr()),
                    style,
                    color_white.as_mut_ptr(),
                );
            }
        }

        if xferRate != 0 {
            UI_DrawProportionalString(leftWidth, 224, va(c!("%s/Sec"), xferRateBuf.as_ptr()), style, color_white.as_mut_ptr());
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
#[no_mangle]
pub unsafe extern "C" fn UI_DrawConnectScreen(overlay: qboolean) {
    let s: *const c_char;
    let mut cstate: uiClientState_t = std::mem::zeroed();
    let mut info = [0 as c_char; MAX_INFO_VALUE as usize];

    Menu_Cache();

    if overlay == 0 {
        // draw the dialog background
        UI_SetColor(color_white.as_ptr());
        UI_DrawHandlePic(0.0, 0.0, SCREEN_WIDTH as f32, SCREEN_HEIGHT as f32, uis.menuBackShader);
    }

    // see what information we should display
    trap_GetClientState(&mut cstate);

    info[0] = 0;
    if trap_GetConfigString(CS_SERVERINFO as c_int, info.as_mut_ptr(), info.len() as c_int) != 0 {
        UI_DrawProportionalString(
            320,
            16,
            va(c!("Loading %s"), Info_ValueForKey(info.as_ptr(), c!("mapname"))),
            UI_BIGFONT | UI_CENTER | UI_DROPSHADOW,
            color_white.as_mut_ptr(),
        );
    }

    UI_DrawProportionalString(
        320,
        64,
        va(c!("Connecting to %s"), cstate.servername.as_ptr()),
        UI_CENTER | UI_SMALLFONT | UI_DROPSHADOW,
        menu_text_color.as_mut_ptr(),
    );
    //UI_DrawProportionalString( 320, 96, "Press Esc to abort", UI_CENTER|UI_SMALLFONT|UI_DROPSHADOW, menu_text_color );

    // display global MOTD at bottom
    UI_DrawProportionalString(
        SCREEN_WIDTH / 2,
        SCREEN_HEIGHT - 32,
        Info_ValueForKey(cstate.updateInfoString.as_ptr(), c!("motd")),
        UI_CENTER | UI_SMALLFONT | UI_DROPSHADOW,
        menu_text_color.as_mut_ptr(),
    );

    // print any server info (server full, bad version, etc)
    if cstate.connState < CA_CONNECTED {
        UI_DrawProportionalString_AutoWrapped(
            320,
            192,
            630,
            20,
            cstate.messageString.as_ptr(),
            UI_CENTER | UI_SMALLFONT | UI_DROPSHADOW,
            menu_text_color.as_mut_ptr(),
        );
    }

    // (#if 0: the password field)

    if lastConnState > cstate.connState {
        lastLoadingText[0] = 0;
    }
    lastConnState = cstate.connState;

    match cstate.connState {
        CA_CONNECTING => {
            s = va(c!("Awaiting challenge...%i"), cstate.connectPacketCount);
        }
        CA_CHALLENGING => {
            s = va(c!("Awaiting connection...%i"), cstate.connectPacketCount);
        }
        CA_CONNECTED => {
            let mut downloadName = [0 as c_char; MAX_INFO_VALUE as usize];

            trap_Cvar_VariableStringBuffer(c!("cl_downloadName"), downloadName.as_mut_ptr(), downloadName.len() as c_int);
            if downloadName[0] != 0 {
                UI_DisplayDownloadInfo(downloadName.as_ptr());
                return;
            }
            s = c!("Awaiting gamestate...");
        }
        // CA_LOADING, CA_PRIMED, default
        _ => return,
    }

    UI_DrawProportionalString(320, 128, s, UI_CENTER | UI_SMALLFONT | UI_DROPSHADOW, color_white.as_mut_ptr());

    // password required / connection rejected information goes here
}

/*
===================
UI_KeyConnect
===================
*/
#[no_mangle]
pub unsafe extern "C" fn UI_KeyConnect(key: c_int) {
    if key == K_ESCAPE {
        trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c!("disconnect\n"));
    }
}

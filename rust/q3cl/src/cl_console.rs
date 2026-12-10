//! cl_console.c: the console: its scrollback text (CL_ConsolePrint, word
//! wrap, colors, the notify times), the commands (toggleconsole,
//! messagemode 1-4, clear, condump), drawing the solid console and the
//! notify lines, and scrolling it in and out.
//!
//! Ported line for line. `float = int * float` arithmetic stays in f32;
//! Con_RunConsole's `*0.001` widens to double at the same point, as the C
//! does. Positions computed in float and passed to an int parameter go
//! through c_ftoi.
//!
//! Found in the C (bounds the port stops at):
//! - Con_CheckResize reads `tbuf[((con.current - i + oldtotallines) %
//!   oldtotallines) * oldwidth + j]`, a negative index when con.current <
//!   i - oldtotallines (only reachable with a hand-set console). The port
//!   leaves those characters blank.
//! - Con_Dump_f before the console is initialised (totallines 0) takes a
//!   remainder by zero (SIGFPE in the C). The port writes no lines (the
//!   file is still opened and closed).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use crate::cl_main::client;
use q3shared::cvar::{CvarCell, CvarRef};
use q3shared::error::ComResult;
use std::ffi::{c_char, c_int, c_short};

use q3shared::q_math::g_color_table;
use q3shared::q_shared::Q_IsColorString;

use crate::cl_keys::{Field_BigDraw, Field_Draw, KEYS};
use crate::cl_main::{cl_conXOffset, cl_noprint, CL_StartDemoLoop};
use crate::cl_scrn::{SCR_AdjustFrom640, SCR_DrawBigString, SCR_DrawPic, SCR_DrawSmallChar, SCR_FillRect};
use crate::shared::*;

pub const NUM_CON_TIMES: c_int = 4;

pub const CON_TEXTSIZE: c_int = 32768;

/// cl_console.c's globals: the console, and the width its input line
/// gets (the screen's, from CL_InitRenderer)
pub struct Console {
    pub con: console_t,
    pub g_console_field_width: c_int,
}

pub static CON: Global<Console> = Global::new(Console {
    // SAFETY: console_t is plain integers and floats
    con: unsafe { std::mem::zeroed() },
    g_console_field_width: 78,
});

pub static con_conspeed: CvarCell = CvarCell::new();
pub static con_notifytime: CvarCell = CvarCell::new();

pub const DEFAULT_CONSOLE_WIDTH: c_int = 78;

/// q_shared.h's ColorIndex
#[inline]
fn ColorIndex(c: c_int) -> c_int {
    c.wrapping_sub(b'0' as c_int) & 7
}

/// `(ColorIndex(COLOR_WHITE)<<8) | ' '`, a blank console character
const BLANK: c_short = ((((COLOR_WHITE as c_int - b'0' as c_int) & 7) << 8) | b' ' as c_int) as c_short;

/// `g_color_table[i]` as the C's `float *`
#[inline]
unsafe fn color_table(i: c_int) -> *const f32 {
    addr_of!(g_color_table[i as usize]) as *const f32
}

/*
================
Con_ToggleConsole_f
================
*/
pub unsafe fn Con_ToggleConsole_f() -> ComResult<()> {
    // closing a full screen console restarts the demo loop
    if client!().cls.state == CA_DISCONNECTED && client!().cls.keyCatchers == KEYCATCH_CONSOLE {
        CL_StartDemoLoop();
        return Ok(());
    }

    let k = KEYS.get();
    let c = CON.get();
    Field_Clear(&mut k.g_consoleField);
    k.g_consoleField.widthInChars = c.g_console_field_width;

    Con_ClearNotify(&mut c.con);
    client!().cls.keyCatchers ^= KEYCATCH_CONSOLE;
    Ok(())
}

/*
================
Con_MessageMode_f
================
*/
pub unsafe fn Con_MessageMode_f() -> ComResult<()> {
    let k = KEYS.get();
    k.chat_playerNum = -1;
    k.chat_team = QFALSE as qboolean;
    Field_Clear(&mut k.chatField);
    k.chatField.widthInChars = 30;

    client!().cls.keyCatchers ^= KEYCATCH_MESSAGE;
    Ok(())
}

/*
================
Con_MessageMode2_f
================
*/
pub unsafe fn Con_MessageMode2_f() -> ComResult<()> {
    let k = KEYS.get();
    k.chat_playerNum = -1;
    k.chat_team = QTRUE as qboolean;
    Field_Clear(&mut k.chatField);
    k.chatField.widthInChars = 25;
    client!().cls.keyCatchers ^= KEYCATCH_MESSAGE;
    Ok(())
}

/*
================
Con_MessageMode3_f
================
*/
pub unsafe fn Con_MessageMode3_f() -> ComResult<()> {
    let player = vm_call(client!().cgvm, CG_CROSSHAIR_PLAYER as c_int, &[])? as c_int;
    let k = KEYS.get();
    k.chat_playerNum = player;
    if k.chat_playerNum < 0 || k.chat_playerNum >= MAX_CLIENTS {
        k.chat_playerNum = -1;
        return Ok(());
    }
    k.chat_team = QFALSE as qboolean;
    Field_Clear(&mut k.chatField);
    k.chatField.widthInChars = 30;
    client!().cls.keyCatchers ^= KEYCATCH_MESSAGE;
    Ok(())
}

/*
================
Con_MessageMode4_f
================
*/
pub unsafe fn Con_MessageMode4_f() -> ComResult<()> {
    let player = vm_call(client!().cgvm, CG_LAST_ATTACKER as c_int, &[])? as c_int;
    let k = KEYS.get();
    k.chat_playerNum = player;
    if k.chat_playerNum < 0 || k.chat_playerNum >= MAX_CLIENTS {
        k.chat_playerNum = -1;
        return Ok(());
    }
    k.chat_team = QFALSE as qboolean;
    Field_Clear(&mut k.chatField);
    k.chatField.widthInChars = 30;
    client!().cls.keyCatchers ^= KEYCATCH_MESSAGE;
    Ok(())
}

/*
================
Con_Clear_f
================
*/
pub unsafe fn Con_Clear_f() -> ComResult<()> {
    let con = &mut CON.get().con;
    let mut i: c_int = 0;

    while i < CON_TEXTSIZE {
        con.text[i as usize] = BLANK;
        i += 1;
    }

    Con_Bottom(con); // go to end;
    Ok(())
}

/*
================
Con_Dump_f

Save the console contents out to a file
================
*/
pub unsafe fn Con_Dump_f() -> ComResult<()> {
    if Cmd_Argc() != 2 {
        com_printf!(c!("usage: condump <filename>\n"));
        return Ok(());
    }

    com_printf!(c!("Dumped console text to %s.\n"), Cmd_Argv(1));

    let f: fileHandle_t = FS_FOpenFileWrite(Cmd_Argv(1))?;
    if f == 0 {
        com_printf!(c!("ERROR: couldn't open.\n"));
        return Ok(());
    }

    // the lines are taken first: FS_Write can print, into the console
    let lines = dump_lines(&CON.get().con);
    for line in &lines {
        FS_Write(line.as_ptr() as *const _, line.len() as c_int, f)?;
    }

    FS_FCloseFile(f)?;
    Ok(())
}

/// Con_Dump_f's lines: the console text from the first non-empty line,
/// trailing blanks cut, each with its "\n"
fn dump_lines(con: &console_t) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let mut l: c_int;
    let mut x: c_int;

    // the C takes l % 0 here before the console is initialised
    if con.totallines == 0 {
        return out;
    }
    let line = |l: c_int| {
        let at = ((l % con.totallines) * con.linewidth) as usize;
        &con.text[at..at + con.linewidth as usize]
    };

    // skip empty lines
    l = con.current.wrapping_sub(con.totallines).wrapping_add(1);
    while l <= con.current {
        if line(l).iter().any(|&c| (c as c_int & 0xff) != b' ' as c_int) {
            break;
        }
        l += 1;
    }

    // write the remaining lines
    while l <= con.current {
        let mut buffer: Vec<u8> = line(l).iter().map(|&c| (c as c_int & 0xff) as u8).collect();
        x = con.linewidth - 1;
        while x >= 0 {
            if buffer[x as usize] == b' ' {
                buffer[x as usize] = 0;
            } else {
                break;
            }
            x -= 1;
        }
        // the C's strlen: up to the first NUL
        let n = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
        buffer.truncate(n);
        buffer.push(b'\n');
        out.push(buffer);
        l += 1;
    }
    out
}

/*
================
Con_ClearNotify
================
*/
pub fn Con_ClearNotify(con: &mut console_t) {
    let mut i: c_int = 0;

    while i < NUM_CON_TIMES {
        con.times[i as usize] = 0;
        i += 1;
    }
}

/*
================
Con_CheckResize

If the line width has changed, reformat the buffer.
================
*/
pub fn Con_CheckResize(con: &mut console_t) {
    let mut i: c_int;
    let mut j: c_int;
    let mut width: c_int;
    let oldwidth: c_int;
    let oldtotallines: c_int;
    let mut numlines: c_int;
    let mut numchars: c_int;
    let mut tbuf: [c_short; CON_TEXTSIZE as usize] = [0; CON_TEXTSIZE as usize];

    width = (SCREEN_WIDTH / SMALLCHAR_WIDTH) - 2;

    if width == con.linewidth {
        return;
    }

    if width < 1 {
        // video hasn't been initialized yet
        width = DEFAULT_CONSOLE_WIDTH;
        con.linewidth = width;
        con.totallines = CON_TEXTSIZE / con.linewidth;
        i = 0;
        while i < CON_TEXTSIZE {
            con.text[i as usize] = BLANK;
            i += 1;
        }
    } else {
        oldwidth = con.linewidth;
        con.linewidth = width;
        oldtotallines = con.totallines;
        con.totallines = CON_TEXTSIZE / con.linewidth;
        numlines = oldtotallines;

        if con.totallines < numlines {
            numlines = con.totallines;
        }

        numchars = oldwidth;

        if con.linewidth < numchars {
            numchars = con.linewidth;
        }

        tbuf.copy_from_slice(&con.text);
        i = 0;
        while i < CON_TEXTSIZE {
            con.text[i as usize] = BLANK;
            i += 1;
        }

        i = 0;
        while i < numlines {
            j = 0;
            while j < numchars {
                let from = (con.current.wrapping_sub(i).wrapping_add(oldtotallines) % oldtotallines)
                    .wrapping_mul(oldwidth)
                    .wrapping_add(j);
                // the C reads before tbuf for a negative row
                if (0..CON_TEXTSIZE).contains(&from) {
                    con.text[((con.totallines - 1 - i) * con.linewidth + j) as usize] = tbuf[from as usize];
                }
                j += 1;
            }
            i += 1;
        }

        Con_ClearNotify(con);
    }

    con.current = con.totallines - 1;
    con.display = con.current;
}

/*
================
Con_Init
================
*/
pub unsafe fn Con_Init() -> ComResult<()> {
    let mut i: c_int;

    con_notifytime.set(CvarRef::from_ptr(Cvar_Get(c!("con_notifytime"), c!("3"), 0)?));
    con_conspeed.set(CvarRef::from_ptr(Cvar_Get(c!("scr_conspeed"), c!("3"), 0)?));

    let k = KEYS.get();
    let width = CON.get().g_console_field_width;
    Field_Clear(&mut k.g_consoleField);
    k.g_consoleField.widthInChars = width;
    i = 0;
    while i < COMMAND_HISTORY {
        Field_Clear(&mut k.historyEditLines[i as usize]);
        k.historyEditLines[i as usize].widthInChars = width;
        i += 1;
    }

    cmd_add_command(c!("toggleconsole"), Some(Con_ToggleConsole_f));
    cmd_add_command(c!("messagemode"), Some(Con_MessageMode_f));
    cmd_add_command(c!("messagemode2"), Some(Con_MessageMode2_f));
    cmd_add_command(c!("messagemode3"), Some(Con_MessageMode3_f));
    cmd_add_command(c!("messagemode4"), Some(Con_MessageMode4_f));
    cmd_add_command(c!("clear"), Some(Con_Clear_f));
    cmd_add_command(c!("condump"), Some(Con_Dump_f));
    Ok(())
}

/*
===============
Con_Linefeed
===============
*/
pub fn Con_Linefeed(con: &mut console_t, skipnotify: c_int, realtime: c_int) {
    let mut i: c_int;

    // mark time for transparent overlay
    if con.current >= 0 {
        if skipnotify != 0 {
            con.times[(con.current % NUM_CON_TIMES) as usize] = 0;
        } else {
            con.times[(con.current % NUM_CON_TIMES) as usize] = realtime;
        }
    }

    con.x = 0;
    if con.display == con.current {
        con.display = con.display.wrapping_add(1);
    }
    con.current = con.current.wrapping_add(1);
    i = 0;
    while i < con.linewidth {
        con.text[((con.current % con.totallines) * con.linewidth + i) as usize] = BLANK;
        i += 1;
    }
}

/*
================
CL_ConsolePrint

Handles cursor positioning, line wrapping, etc
All console printing must go through this in order to be logged to disk
If no console is visible, the text will appear at the top of the game window
================
*/
pub unsafe extern "C-unwind" fn CL_ConsolePrint(mut txt: *mut c_char) {
    let mut y: c_int;
    let mut c: c_int;
    let mut l: c_int;
    let mut color: c_int;
    let mut skipnotify: c_int = QFALSE; // NERVE - SMF
    let mut prev: c_int; // NERVE - SMF

    // TTimo - prefix for text that shows up in console but not in notify
    // backported from RTCW
    if Q_strncmp(txt, c!("[skipnotify]"), 12) == 0 {
        skipnotify = QTRUE;
        txt = txt.add(12);
    }

    // for some demos we don't want to ever show anything on the console
    if cl_noprint.try_get().is_some_and(|c| c.integer() != 0) {
        return;
    }

    let con = &mut CON.get().con;
    // a read of cls, not a borrow: this runs inside any client code
    let realtime = (*addr_of!(client!().cls)).realtime;
    if con.initialized == 0 {
        con.color[3] = 1.0f32;
        con.color[2] = con.color[3];
        con.color[1] = con.color[2];
        con.color[0] = con.color[1];
        con.linewidth = -1;
        Con_CheckResize(con);
        con.initialized = QTRUE as qboolean;
    }

    color = ColorIndex(COLOR_WHITE as c_int);

    loop {
        c = *txt as c_int;
        if c == 0 {
            break;
        }
        if Q_IsColorString(txt) {
            color = ColorIndex(*txt.add(1) as c_int);
            txt = txt.add(2);
            continue;
        }

        // count word length
        l = 0;
        while l < con.linewidth {
            if *txt.offset(l as isize) <= b' ' as c_char {
                break;
            }
            l += 1;
        }

        // word wrap
        if l != con.linewidth && (con.x.wrapping_add(l) >= con.linewidth) {
            Con_Linefeed(con, skipnotify, realtime);
        }

        txt = txt.add(1);

        match c {
            0x0a /* '\n' */ => {
                Con_Linefeed(con, skipnotify, realtime);
            }
            0x0d /* '\r' */ => {
                con.x = 0;
            }
            _ => {
                // display character and advance
                y = con.current % con.totallines;
                con.text[(y * con.linewidth + con.x) as usize] = ((color << 8) | c) as c_short;
                con.x += 1;
                if con.x >= con.linewidth {
                    Con_Linefeed(con, skipnotify, realtime);
                    con.x = 0;
                }
            }
        }
    }

    // mark time for transparent overlay
    if con.current >= 0 {
        // NERVE - SMF
        if skipnotify != 0 {
            prev = con.current % NUM_CON_TIMES - 1;
            if prev < 0 {
                prev = NUM_CON_TIMES - 1;
            }
            con.times[prev as usize] = 0;
        } else {
            // -NERVE - SMF
            con.times[(con.current % NUM_CON_TIMES) as usize] = realtime;
        }
    }
}

/*
==============================================================================

DRAWING

==============================================================================
*/

/*
================
Con_DrawInput

Draw the editline after a ] prompt
================
*/
pub unsafe fn Con_DrawInput(con: &mut console_t) -> ComResult<()> {
    let y: c_int;

    if client!().cls.state != CA_DISCONNECTED && (client!().cls.keyCatchers & KEYCATCH_CONSOLE) == 0 {
        return Ok(());
    }

    y = con.vislines.wrapping_sub(SMALLCHAR_HEIGHT * 2);

    (client!().re.SetColor.unwrap())(con.color.as_ptr());

    SCR_DrawSmallChar(c_ftoi(con.xadjust + (1 * SMALLCHAR_WIDTH) as f32), y, b']' as c_int);

    let k = KEYS.get();
    Field_Draw(
        &mut k.g_consoleField,
        k.key_overstrikeMode,
        c_ftoi(con.xadjust + (2 * SMALLCHAR_WIDTH) as f32),
        y,
        SCREEN_WIDTH - 3 * SMALLCHAR_WIDTH,
        QTRUE,
    )?;
    Ok(())
}

/*
================
Con_DrawNotify

Draws the last few lines of output transparently over the game top
================
*/
pub unsafe fn Con_DrawNotify(con: &mut console_t) -> ComResult<()> {
    let mut x: c_int;
    let mut v: c_int;
    let mut text: *const c_short;
    let mut i: c_int;
    let mut time: c_int;
    let skip: c_int;
    let mut currentColor: c_int;

    currentColor = 7;
    (client!().re.SetColor.unwrap())(color_table(currentColor));

    v = 0;
    i = con.current.wrapping_sub(NUM_CON_TIMES).wrapping_add(1);
    while i <= con.current {
        'line: {
            if i < 0 {
                break 'line;
            }
            time = con.times[(i % NUM_CON_TIMES) as usize];
            if time == 0 {
                break 'line;
            }
            time = client!().cls.realtime.wrapping_sub(time);
            if time as f32 > con_notifytime.get().value() * 1000.0 {
                break 'line;
            }
            text = con.text.as_ptr().offset(((i % con.totallines) * con.linewidth) as isize);

            if client!().cl.snap.ps.pm_type != PM_INTERMISSION as c_int
                && (client!().cls.keyCatchers & (KEYCATCH_UI | KEYCATCH_CGAME)) != 0
            {
                break 'line;
            }

            x = 0;
            while x < con.linewidth {
                let t = *text.offset(x as isize) as c_int;
                if (t & 0xff) == b' ' as c_int {
                    x += 1;
                    continue;
                }
                if ((t >> 8) & 7) != currentColor {
                    currentColor = (t >> 8) & 7;
                    (client!().re.SetColor.unwrap())(color_table(currentColor));
                }
                SCR_DrawSmallChar(
                    c_ftoi(cl_conXOffset.get().integer() as f32 + con.xadjust + ((x + 1) * SMALLCHAR_WIDTH) as f32),
                    v,
                    t & 0xff,
                );
                x += 1;
            }

            v = v.wrapping_add(SMALLCHAR_HEIGHT);
        }
        i = i.wrapping_add(1);
    }

    (client!().re.SetColor.unwrap())(null());

    if (client!().cls.keyCatchers & (KEYCATCH_UI | KEYCATCH_CGAME)) != 0 {
        return Ok(());
    }

    // draw the chat line
    if (client!().cls.keyCatchers & KEYCATCH_MESSAGE) != 0 {
        let k = KEYS.get();
        if k.chat_team != 0 {
            SCR_DrawBigString(8, v, c!("say_team:"), 1.0f32);
            skip = 11;
        } else {
            SCR_DrawBigString(8, v, c!("say:"), 1.0f32);
            skip = 5;
        }

        Field_BigDraw(
            &mut k.chatField,
            k.key_overstrikeMode,
            skip * BIGCHAR_WIDTH,
            v,
            SCREEN_WIDTH - (skip + 1) * BIGCHAR_WIDTH,
            QTRUE,
        )?;

        v = v.wrapping_add(BIGCHAR_HEIGHT);
    }
    let _ = v;
    Ok(())
}

/*
================
Con_DrawSolidConsole

Draws the console with the solid background
================
*/
pub unsafe fn Con_DrawSolidConsole(con: &mut console_t, frac: f32) -> ComResult<()> {
    let mut i: c_int;
    let mut x: c_int;
    let mut y: c_int;
    let mut rows: c_int;
    let mut text: *const c_short;
    let mut row: c_int;
    let mut lines: c_int;
    //	qhandle_t		conShader;
    let mut currentColor: c_int;
    let mut color: vec4_t = [0.0; 4];

    lines = c_ftoi(client!().cls.glconfig.vidHeight as f32 * frac);
    if lines <= 0 {
        return Ok(());
    }

    if lines > client!().cls.glconfig.vidHeight {
        lines = client!().cls.glconfig.vidHeight;
    }

    // on wide screens, we will center the text
    con.xadjust = 0.0;
    SCR_AdjustFrom640(addr_of_mut!(con.xadjust), null_mut(), null_mut(), null_mut());

    // draw the background
    y = c_ftoi(frac * SCREEN_HEIGHT as f32 - 2.0);
    if y < 1 {
        y = 0;
    } else {
        SCR_DrawPic(0.0, 0.0, SCREEN_WIDTH as f32, y as f32, client!().cls.consoleShader);
    }

    color[0] = 1.0;
    color[1] = 0.0;
    color[2] = 0.0;
    color[3] = 1.0;
    SCR_FillRect(0.0, y as f32, SCREEN_WIDTH as f32, 2.0, color.as_ptr());

    // draw the version number

    (client!().re.SetColor.unwrap())(color_table(ColorIndex(COLOR_RED as c_int)));

    i = strlen(Q3_VERSION.as_ptr() as *const c_char) as c_int;

    x = 0;
    while x < i {
        SCR_DrawSmallChar(
            client!().cls.glconfig.vidWidth.wrapping_sub((i - x) * SMALLCHAR_WIDTH),
            lines.wrapping_sub(SMALLCHAR_HEIGHT + SMALLCHAR_HEIGHT / 2),
            Q3_VERSION[x as usize] as c_char as c_int,
        );
        x += 1;
    }

    // draw the text
    con.vislines = lines;
    rows = (lines - SMALLCHAR_WIDTH) / SMALLCHAR_WIDTH; // rows of text to draw

    y = lines - (SMALLCHAR_HEIGHT * 3);

    // draw from the bottom up
    if con.display != con.current {
        // draw arrows to show the buffer is backscrolled
        (client!().re.SetColor.unwrap())(color_table(ColorIndex(COLOR_RED as c_int)));
        x = 0;
        while x < con.linewidth {
            SCR_DrawSmallChar(c_ftoi(con.xadjust + ((x + 1) * SMALLCHAR_WIDTH) as f32), y, b'^' as c_int);
            x += 4;
        }
        y -= SMALLCHAR_HEIGHT;
        rows -= 1;
    }

    row = con.display;

    if con.x == 0 {
        row = row.wrapping_sub(1);
    }

    currentColor = 7;
    (client!().re.SetColor.unwrap())(color_table(currentColor));

    i = 0;
    while i < rows {
        if row < 0 {
            break;
        }
        // past scrollback wrap point: skipped
        if con.current.wrapping_sub(row) < con.totallines {
            text = con.text.as_ptr().offset(((row % con.totallines) * con.linewidth) as isize);

            x = 0;
            while x < con.linewidth {
                let t = *text.offset(x as isize) as c_int;
                if (t & 0xff) == b' ' as c_int {
                    x += 1;
                    continue;
                }

                if ((t >> 8) & 7) != currentColor {
                    currentColor = (t >> 8) & 7;
                    (client!().re.SetColor.unwrap())(color_table(currentColor));
                }
                SCR_DrawSmallChar(c_ftoi(con.xadjust + ((x + 1) * SMALLCHAR_WIDTH) as f32), y, t & 0xff);
                x += 1;
            }
        }
        i += 1;
        y = y.wrapping_sub(SMALLCHAR_HEIGHT);
        row -= 1;
    }

    // draw the input prompt, user text, and cursor if desired
    Con_DrawInput(con)?;

    (client!().re.SetColor.unwrap())(null());
    Ok(())
}

/*
==================
Con_DrawConsole
==================
*/
pub unsafe fn Con_DrawConsole() -> ComResult<()> {
    let con = &mut CON.get().con;
    // check for console width changes from a vid mode change
    Con_CheckResize(con);

    // if disconnected, render console full screen
    if client!().cls.state == CA_DISCONNECTED {
        if (client!().cls.keyCatchers & (KEYCATCH_UI | KEYCATCH_CGAME)) == 0 {
            Con_DrawSolidConsole(con, 1.0)?;
            return Ok(());
        }
    }

    if con.displayFrac != 0.0 {
        Con_DrawSolidConsole(con, con.displayFrac)?;
    } else {
        // draw notify lines
        if client!().cls.state == CA_ACTIVE {
            Con_DrawNotify(con)?;
        }
    }
    Ok(())
}

//================================================================

/*
==================
Con_RunConsole

Scroll it up or down
==================
*/
pub unsafe fn Con_RunConsole() {
    let con = &mut CON.get().con;
    // decide on the destination height of the console
    if (client!().cls.keyCatchers & KEYCATCH_CONSOLE) != 0 {
        con.finalFrac = 0.5; // half screen
    } else {
        con.finalFrac = 0.0; // none visible
    }

    // scroll towards the destination height
    if con.finalFrac < con.displayFrac {
        con.displayFrac = (con.displayFrac as f64
            - (con_conspeed.get().value() * client!().cls.realFrametime as f32) as f64 * 0.001)
            as f32;
        if con.finalFrac > con.displayFrac {
            con.displayFrac = con.finalFrac;
        }
    } else if con.finalFrac > con.displayFrac {
        con.displayFrac = (con.displayFrac as f64
            + (con_conspeed.get().value() * client!().cls.realFrametime as f32) as f64 * 0.001)
            as f32;
        if con.finalFrac < con.displayFrac {
            con.displayFrac = con.finalFrac;
        }
    }
}

pub fn Con_PageUp(con: &mut console_t) {
    con.display = con.display.wrapping_sub(2);
    if con.current.wrapping_sub(con.display) >= con.totallines {
        con.display = con.current.wrapping_sub(con.totallines).wrapping_add(1);
    }
}

pub fn Con_PageDown(con: &mut console_t) {
    con.display = con.display.wrapping_add(2);
    if con.display > con.current {
        con.display = con.current;
    }
}

pub fn Con_Top(con: &mut console_t) {
    con.display = con.totallines;
    if con.current.wrapping_sub(con.display) >= con.totallines {
        con.display = con.current.wrapping_sub(con.totallines).wrapping_add(1);
    }
}

pub fn Con_Bottom(con: &mut console_t) {
    con.display = con.current;
}

pub unsafe fn Con_Close() {
    if com_cl_running.get().integer() == 0 {
        return;
    }
    let con = &mut CON.get().con;
    Field_Clear(&mut KEYS.get().g_consoleField);
    Con_ClearNotify(con);
    client!().cls.keyCatchers &= !KEYCATCH_CONSOLE;
    con.finalFrac = 0.0; // none visible
    con.displayFrac = 0.0;
}

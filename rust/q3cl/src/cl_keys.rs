//! cl_keys.c: key state and bindings (bind/unbind/bindlist, the key name
//! table), the edit fields (console line, chat line: drawing, paste, key
//! and char events), the console's line editing and history, chat message
//! entry, and the dispatch of key and char events to the console, the UI,
//! cgame, chat or the bound commands.
//!
//! "key up events are sent even if in console mode"
//!
//! Ported line for line.
//!
//! Found in the C (bounds the port stops at, and oddities kept):
//! - Key_IsDown, Key_SetBinding, Key_GetBinding and CL_KeyEvent index
//!   keys[] with whatever they are given; only -1 is checked.
//!   Key_StringToKeynum returns a one-character name's char, negative for a
//!   byte >= 0x80, so "bind <byte 0x80+> x" reaches keys[-n]. The port
//!   treats a key outside 0..MAX_KEYS-1 as -1 (not down, unbound; bindings
//!   and events for it are ignored; Key_Bind_f prints "is not bound").
//! - Key_Bind_f strcats the arguments into cmd[1024] unchecked (a tokenized
//!   line can be longer); CL_KeyEvent and CL_AddKeyUpCommands copy a
//!   binding's commands into button[1024] unchecked (a binding set by the
//!   UI can be longer). The port cuts at 1023 characters.
//! - Field_KeyDownEvent / Field_CharEvent memmove with a negative length
//!   when the cursor is past the end of the text (reachable when overstrike
//!   mode writes a char >= 256, whose low byte is 0). The port moves
//!   nothing there.
//! - Field_VariableSizeDraw copies from `edit->buffer + edit->scroll`; ctrl-e
//!   sets scroll to `cursor - widthInChars`, negative for a short line, so
//!   a later draw of a line longer than the field reads before the buffer.
//!   The port reads 0 for bytes outside the buffer (the string ends
//!   there). A field with widthInChars < 0 would also write before str[];
//!   the port draws an empty string.
//! - CL_AddKeyUpCommands passes `time` to "%i", but has no `time` in scope:
//!   it is libc's time() (from <time.h>), so the C prints the low 32 bits
//!   of that function's address, and IN_KeyUp's subframe correction gets
//!   garbage. Fixed: it gets the key event's time, as the key-down command
//!   does.
//! - anykeydown is a qboolean (unsigned), so CL_KeyEvent's `anykeydown < 0`
//!   never holds: a key up without a down wraps it to 0xffffffff. Kept.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use crate::cl_main::client;
use q3shared::com_err;
use q3shared::error::ComResult;
use std::ffi::{c_char, c_int, c_uint, c_void, CStr};
use std::sync::atomic::Ordering::Relaxed;

use crate::cl_console::{Con_Bottom, Con_PageDown, Con_PageUp, Con_ToggleConsole_f, Con_Top, CON};
use crate::cl_main::{CL_AddReliableCommand, CL_Disconnect_f};
use crate::cl_scrn::{SCR_DrawBigString, SCR_DrawSmallChar, SCR_DrawSmallStringExt, SCR_UpdateScreen};
use crate::shared::*;
use crate::snd_dma::S_StopAllSounds;

const ZERO_FIELD: field_t = field_t { cursor: 0, scroll: 0, widthInChars: 0, buffer: [0; MAX_EDIT_LINE as usize] };

/// cl_keys.c's globals: the keys and their bindings, and the console and
/// chat edit lines with the console's history
pub struct Keys {
    pub keys: [qkey_t; MAX_KEYS as usize],
    pub anykeydown: qboolean,
    pub key_overstrikeMode: qboolean,
    pub historyEditLines: [field_t; COMMAND_HISTORY as usize],
    /// the last line in the history buffer, not masked
    pub nextHistoryLine: c_int,
    /// the line being displayed from history buffer will be <= nextHistoryLine
    pub historyLine: c_int,
    pub g_consoleField: field_t,
    pub chatField: field_t,
    pub chat_team: qboolean,
    pub chat_playerNum: c_int,
    /// Key_KeynumToString's returned buffer
    pub tinystr: [c_char; 5],
}

pub static KEYS: Global<Keys> = Global::new(Keys {
    keys: [qkey_t { down: 0, repeats: 0, binding: std::ptr::null_mut() }; MAX_KEYS as usize],
    anykeydown: 0,
    key_overstrikeMode: 0,
    historyEditLines: [ZERO_FIELD; COMMAND_HISTORY as usize],
    nextHistoryLine: 0,
    historyLine: 0,
    g_consoleField: ZERO_FIELD,
    chatField: ZERO_FIELD,
    chat_team: 0,
    chat_playerNum: 0,
    tinystr: [0; 5],
});

macro_rules! kn {
    ($n:literal, $k:expr) => {
        (
            match CStr::from_bytes_with_nul(concat!($n, "\0").as_bytes()) {
                Ok(n) => n,
                Err(_) => panic!(),
            },
            $k as c_int,
        )
    };
}

// names not in this list can either be lowercase ascii, or '0xnn' hex sequences
pub static keynames: [(&CStr, c_int); 107] = [
    kn!("TAB", K_TAB),
    kn!("ENTER", K_ENTER),
    kn!("ESCAPE", K_ESCAPE),
    kn!("SPACE", K_SPACE),
    kn!("BACKSPACE", K_BACKSPACE),
    kn!("UPARROW", K_UPARROW),
    kn!("DOWNARROW", K_DOWNARROW),
    kn!("LEFTARROW", K_LEFTARROW),
    kn!("RIGHTARROW", K_RIGHTARROW),
    kn!("ALT", K_ALT),
    kn!("CTRL", K_CTRL),
    kn!("SHIFT", K_SHIFT),
    kn!("COMMAND", K_COMMAND),
    kn!("CAPSLOCK", K_CAPSLOCK),
    kn!("F1", K_F1),
    kn!("F2", K_F2),
    kn!("F3", K_F3),
    kn!("F4", K_F4),
    kn!("F5", K_F5),
    kn!("F6", K_F6),
    kn!("F7", K_F7),
    kn!("F8", K_F8),
    kn!("F9", K_F9),
    kn!("F10", K_F10),
    kn!("F11", K_F11),
    kn!("F12", K_F12),
    kn!("INS", K_INS),
    kn!("DEL", K_DEL),
    kn!("PGDN", K_PGDN),
    kn!("PGUP", K_PGUP),
    kn!("HOME", K_HOME),
    kn!("END", K_END),
    kn!("MOUSE1", K_MOUSE1),
    kn!("MOUSE2", K_MOUSE2),
    kn!("MOUSE3", K_MOUSE3),
    kn!("MOUSE4", K_MOUSE4),
    kn!("MOUSE5", K_MOUSE5),
    kn!("MWHEELUP", K_MWHEELUP),
    kn!("MWHEELDOWN", K_MWHEELDOWN),
    kn!("JOY1", K_JOY1),
    kn!("JOY2", K_JOY2),
    kn!("JOY3", K_JOY3),
    kn!("JOY4", K_JOY4),
    kn!("JOY5", K_JOY5),
    kn!("JOY6", K_JOY6),
    kn!("JOY7", K_JOY7),
    kn!("JOY8", K_JOY8),
    kn!("JOY9", K_JOY9),
    kn!("JOY10", K_JOY10),
    kn!("JOY11", K_JOY11),
    kn!("JOY12", K_JOY12),
    kn!("JOY13", K_JOY13),
    kn!("JOY14", K_JOY14),
    kn!("JOY15", K_JOY15),
    kn!("JOY16", K_JOY16),
    kn!("JOY17", K_JOY17),
    kn!("JOY18", K_JOY18),
    kn!("JOY19", K_JOY19),
    kn!("JOY20", K_JOY20),
    kn!("JOY21", K_JOY21),
    kn!("JOY22", K_JOY22),
    kn!("JOY23", K_JOY23),
    kn!("JOY24", K_JOY24),
    kn!("JOY25", K_JOY25),
    kn!("JOY26", K_JOY26),
    kn!("JOY27", K_JOY27),
    kn!("JOY28", K_JOY28),
    kn!("JOY29", K_JOY29),
    kn!("JOY30", K_JOY30),
    kn!("JOY31", K_JOY31),
    kn!("JOY32", K_JOY32),
    kn!("AUX1", K_AUX1),
    kn!("AUX2", K_AUX2),
    kn!("AUX3", K_AUX3),
    kn!("AUX4", K_AUX4),
    kn!("AUX5", K_AUX5),
    kn!("AUX6", K_AUX6),
    kn!("AUX7", K_AUX7),
    kn!("AUX8", K_AUX8),
    kn!("AUX9", K_AUX9),
    kn!("AUX10", K_AUX10),
    kn!("AUX11", K_AUX11),
    kn!("AUX12", K_AUX12),
    kn!("AUX13", K_AUX13),
    kn!("AUX14", K_AUX14),
    kn!("AUX15", K_AUX15),
    kn!("AUX16", K_AUX16),
    kn!("KP_HOME", K_KP_HOME),
    kn!("KP_UPARROW", K_KP_UPARROW),
    kn!("KP_PGUP", K_KP_PGUP),
    kn!("KP_LEFTARROW", K_KP_LEFTARROW),
    kn!("KP_5", K_KP_5),
    kn!("KP_RIGHTARROW", K_KP_RIGHTARROW),
    kn!("KP_END", K_KP_END),
    kn!("KP_DOWNARROW", K_KP_DOWNARROW),
    kn!("KP_PGDN", K_KP_PGDN),
    kn!("KP_ENTER", K_KP_ENTER),
    kn!("KP_INS", K_KP_INS),
    kn!("KP_DEL", K_KP_DEL),
    kn!("KP_SLASH", K_KP_SLASH),
    kn!("KP_MINUS", K_KP_MINUS),
    kn!("KP_PLUS", K_KP_PLUS),
    kn!("KP_NUMLOCK", K_KP_NUMLOCK),
    kn!("KP_STAR", K_KP_STAR),
    kn!("KP_EQUALS", K_KP_EQUALS),
    kn!("PAUSE", K_PAUSE),
    kn!("SEMICOLON", b';'),
];

/// keys[keynum], or None where the C would index outside keys[]
#[inline]
fn key_at(keys: &mut [qkey_t; MAX_KEYS as usize], keynum: c_int) -> Option<&mut qkey_t> {
    keys.get_mut(usize::try_from(keynum).ok()?)
}

#[inline]
fn key_down(keys: &[qkey_t; MAX_KEYS as usize], k: keyNum_t) -> bool {
    keys[k as usize].down != 0
}

/// The C's memmove inside edit->buffer, `n` bytes from `src` to `dst`;
/// nothing where the C's length is negative or the move leaves the buffer.
fn field_move(edit: &mut field_t, dst: c_int, src: c_int, n: c_int) {
    if n < 0 || dst < 0 || src < 0 || dst + n > MAX_EDIT_LINE || src + n > MAX_EDIT_LINE {
        return;
    }
    edit.buffer.copy_within(src as usize..(src + n) as usize, dst as usize);
}

/// `strcat( dest, src )` into a 1024-byte buffer, cut at 1023 characters
unsafe fn strcat_1024(dest: *mut c_char, src: *const c_char) {
    let l1 = strlen(dest);
    let mut i = 0usize;
    while l1 + i < 1023 && *src.add(i) != 0 {
        *dest.add(l1 + i) = *src.add(i);
        i += 1;
    }
    *dest.add(l1 + i) = 0;
}

/*
=============================================================================

EDIT FIELDS

=============================================================================
*/

/*
===================
Field_Draw

Handles horizontal scrolling and cursor blinking
x, y, amd width are in pixels
===================
*/
pub unsafe fn Field_VariableSizeDraw(
    edit: &mut field_t,
    overstrike: qboolean,
    x: c_int,
    y: c_int,
    _width: c_int,
    size: c_int,
    showCursor: c_int,
) -> ComResult<()> {
    let len: c_int;
    let mut drawLen: c_int;
    let prestep: c_int;
    let cursorChar: c_int;
    let mut str: [c_char; MAX_STRING_CHARS as usize] = [0; MAX_STRING_CHARS as usize];
    let i: c_int;

    drawLen = (*edit).widthInChars;
    len = strlen((*edit).buffer.as_ptr()) as c_int + 1;

    // guarantee that cursor will be visible
    if len <= drawLen {
        prestep = 0;
    } else {
        if (*edit).scroll.wrapping_add(drawLen) > len {
            (*edit).scroll = len.wrapping_sub(drawLen);
            if (*edit).scroll < 0 {
                (*edit).scroll = 0;
            }
        }
        prestep = (*edit).scroll;

        /*
        if ( edit->cursor < len - drawLen ) {
            prestep = edit->cursor;	// cursor at start
        } else {
            prestep = len - drawLen;
        }
        */
    }

    if prestep.wrapping_add(drawLen) > len {
        drawLen = len.wrapping_sub(prestep);
    }

    // extract <drawLen> characters from the field at <prestep>
    if drawLen >= MAX_STRING_CHARS {
        return com_err!(ERR_DROP as c_int, c!("drawLen >= MAX_STRING_CHARS"));
    }

    // Com_Memcpy( str, edit->buffer + prestep, drawLen ): bytes outside
    // the buffer read as 0 (see the module doc)
    let mut k: c_int = 0;
    while k < drawLen {
        let at = prestep.wrapping_add(k);
        str[k as usize] = if (0..MAX_EDIT_LINE).contains(&at) { (*edit).buffer[at as usize] } else { 0 };
        k += 1;
    }
    str[if drawLen < 0 { 0 } else { drawLen as usize }] = 0;

    // draw it
    if size == SMALLCHAR_WIDTH {
        let mut color: [f32; 4] = [0.0; 4];

        color[3] = 1.0;
        color[2] = color[3];
        color[1] = color[2];
        color[0] = color[1];
        SCR_DrawSmallStringExt(x, y, str.as_ptr(), color.as_mut_ptr(), QFALSE);
    } else {
        // draw big string with drop shadow
        SCR_DrawBigString(x, y, str.as_ptr(), 1.0);
    }

    // draw the cursor
    if showCursor == 0 {
        return Ok(());
    }

    if ((client!().cls.realtime >> 8) & 1) != 0 {
        return Ok(()); // off blink
    }

    if overstrike != 0 {
        cursorChar = 11;
    } else {
        cursorChar = 10;
    }

    i = drawLen.wrapping_sub(Q_PrintStrlen(str.as_ptr()).wrapping_add(1));

    let cx = x.wrapping_add((*edit).cursor.wrapping_sub(prestep).wrapping_sub(i).wrapping_mul(size));
    if size == SMALLCHAR_WIDTH {
        SCR_DrawSmallChar(cx, y, cursorChar);
    } else {
        str[0] = cursorChar as c_char;
        str[1] = 0;
        SCR_DrawBigString(cx, y, str.as_ptr(), 1.0);
    }
    Ok(())
}

pub unsafe fn Field_Draw(
    edit: &mut field_t,
    overstrike: qboolean,
    x: c_int,
    y: c_int,
    width: c_int,
    showCursor: c_int,
) -> ComResult<()> {
    Field_VariableSizeDraw(edit, overstrike, x, y, width, SMALLCHAR_WIDTH, showCursor)?;
    Ok(())
}

pub unsafe fn Field_BigDraw(
    edit: &mut field_t,
    overstrike: qboolean,
    x: c_int,
    y: c_int,
    width: c_int,
    showCursor: c_int,
) -> ComResult<()> {
    Field_VariableSizeDraw(edit, overstrike, x, y, width, BIGCHAR_WIDTH, showCursor)?;
    Ok(())
}

/*
================
Field_Paste
================
*/
pub unsafe fn Field_Paste(edit: &mut field_t, overstrike: qboolean) -> ComResult<()> {
    let cbd: *mut c_char;
    let pasteLen: c_int;
    let mut i: c_int;

    cbd = Sys_GetClipboardData();

    if cbd.is_null() {
        return Ok(());
    }

    // send as if typed, so insert / overstrike works properly
    pasteLen = strlen(cbd) as c_int;
    i = 0;
    while i < pasteLen {
        Field_CharEvent(edit, overstrike, *cbd.offset(i as isize) as c_int)?;
        i += 1;
    }

    Z_Free(cbd as *mut c_void);
    Ok(())
}

/*
=================
Field_KeyDownEvent

Performs the basic line editing functions for the console,
in-game talk, and menu fields

Key events are used for non-printable characters, others are gotten from char events.
=================
*/
pub unsafe fn Field_KeyDownEvent(
    edit: &mut field_t,
    keys: &[qkey_t; MAX_KEYS as usize],
    overstrike: &mut qboolean,
    key: c_int,
) -> ComResult<()> {
    let len: c_int;

    // shift-insert is paste
    if ((key == K_INS as c_int) || (key == K_KP_INS as c_int)) && key_down(keys, K_SHIFT) {
        Field_Paste(edit, *overstrike)?;
        return Ok(());
    }

    len = strlen((*edit).buffer.as_ptr()) as c_int;

    if key == K_DEL as c_int {
        if (*edit).cursor < len {
            field_move(edit, (*edit).cursor, (*edit).cursor + 1, len - (*edit).cursor);
        }
        return Ok(());
    }

    if key == K_RIGHTARROW as c_int {
        if (*edit).cursor < len {
            (*edit).cursor += 1;
        }

        if (*edit).cursor >= (*edit).scroll.wrapping_add((*edit).widthInChars) && (*edit).cursor <= len {
            (*edit).scroll = (*edit).scroll.wrapping_add(1);
        }
        return Ok(());
    }

    if key == K_LEFTARROW as c_int {
        if (*edit).cursor > 0 {
            (*edit).cursor -= 1;
        }
        if (*edit).cursor < (*edit).scroll {
            (*edit).scroll = (*edit).scroll.wrapping_sub(1);
        }
        return Ok(());
    }

    if key == K_HOME as c_int || (tolower(key) == b'a' as c_int && key_down(keys, K_CTRL)) {
        (*edit).cursor = 0;
        return Ok(());
    }

    if key == K_END as c_int || (tolower(key) == b'e' as c_int && key_down(keys, K_CTRL)) {
        (*edit).cursor = len;
        return Ok(());
    }

    if key == K_INS as c_int {
        *overstrike = (*overstrike == 0) as qboolean;
    }
    Ok(())
}

/*
==================
Field_CharEvent
==================
*/
pub unsafe fn Field_CharEvent(edit: &mut field_t, overstrike: qboolean, ch: c_int) -> ComResult<()> {
    let len: c_int;

    if ch == (b'v' - b'a' + 1) as c_int {
        // ctrl-v is paste
        Field_Paste(edit, overstrike)?;
        return Ok(());
    }

    if ch == (b'c' - b'a' + 1) as c_int {
        // ctrl-c clears the field
        Field_Clear(edit);
        return Ok(());
    }

    len = strlen((*edit).buffer.as_ptr()) as c_int;

    if ch == (b'h' - b'a' + 1) as c_int {
        // ctrl-h is backspace
        if (*edit).cursor > 0 {
            field_move(edit, (*edit).cursor - 1, (*edit).cursor, len + 1 - (*edit).cursor);
            (*edit).cursor -= 1;
            if (*edit).cursor < (*edit).scroll {
                (*edit).scroll = (*edit).scroll.wrapping_sub(1);
            }
        }
        return Ok(());
    }

    if ch == (b'a' - b'a' + 1) as c_int {
        // ctrl-a is home
        (*edit).cursor = 0;
        (*edit).scroll = 0;
        return Ok(());
    }

    if ch == (b'e' - b'a' + 1) as c_int {
        // ctrl-e is end
        (*edit).cursor = len;
        (*edit).scroll = (*edit).cursor.wrapping_sub((*edit).widthInChars);
        return Ok(());
    }

    //
    // ignore any other non printable chars
    //
    if ch < 32 {
        return Ok(());
    }

    if overstrike != 0 {
        if (*edit).cursor == MAX_EDIT_LINE - 1 {
            return Ok(());
        }
        (*edit).buffer[(*edit).cursor as usize] = ch as c_char;
        (*edit).cursor += 1;
    } else {
        // insert mode
        if len == MAX_EDIT_LINE - 1 {
            return Ok(()); // all full
        }
        field_move(edit, (*edit).cursor + 1, (*edit).cursor, len + 1 - (*edit).cursor);
        (*edit).buffer[(*edit).cursor as usize] = ch as c_char;
        (*edit).cursor += 1;
    }

    if (*edit).cursor >= (*edit).widthInChars {
        (*edit).scroll = (*edit).scroll.wrapping_add(1);
    }

    if (*edit).cursor == len + 1 {
        (*edit).buffer[(*edit).cursor as usize] = 0;
    }
    Ok(())
}

/*
=============================================================================

CONSOLE LINE EDITING

==============================================================================
*/

/*
====================
Console_Key

Handles history and console scrollback
====================
*/
pub unsafe fn Console_Key(key: c_int) -> ComResult<()> {
    let k = KEYS.get();
    // ctrl-L clears screen
    if key == b'l' as c_int && key_down(&k.keys, K_CTRL) {
        Cbuf_AddText(c!("clear\n"));
        return Ok(());
    }

    // enter finishes the line
    if key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        // if not in the game explicitly prepent a slash if needed
        if client!().cls.state != CA_ACTIVE
            && k.g_consoleField.buffer[0] != b'\\' as c_char
            && k.g_consoleField.buffer[0] != b'/' as c_char
        {
            let mut temp: [c_char; MAX_STRING_CHARS as usize] = [0; MAX_STRING_CHARS as usize];

            Q_strncpyz(temp.as_mut_ptr(), k.g_consoleField.buffer.as_ptr(), MAX_STRING_CHARS);
            com_sprintf!(k.g_consoleField.buffer.as_mut_ptr(), MAX_EDIT_LINE, c!("\\%s"), temp.as_ptr());
            k.g_consoleField.cursor = k.g_consoleField.cursor.wrapping_add(1);
        }

        com_printf!(c!("]%s\n"), k.g_consoleField.buffer.as_ptr());

        // leading slash is an explicit command
        if k.g_consoleField.buffer[0] == b'\\' as c_char || k.g_consoleField.buffer[0] == b'/' as c_char {
            Cbuf_AddText(k.g_consoleField.buffer.as_ptr().add(1)); // valid command
            Cbuf_AddText(c!("\n"));
        } else {
            // other text will be chat messages
            if k.g_consoleField.buffer[0] == 0 {
                return Ok(()); // empty lines just scroll the console without adding to history
            } else {
                Cbuf_AddText(c!("cmd say "));
                Cbuf_AddText(k.g_consoleField.buffer.as_ptr());
                Cbuf_AddText(c!("\n"));
            }
        }

        // copy line to history buffer
        k.historyEditLines[(k.nextHistoryLine % COMMAND_HISTORY) as usize] = k.g_consoleField;
        k.nextHistoryLine = k.nextHistoryLine.wrapping_add(1);
        k.historyLine = k.nextHistoryLine;

        Field_Clear(&mut k.g_consoleField);

        k.g_consoleField.widthInChars = CON.get().g_console_field_width;

        if client!().cls.state == CA_DISCONNECTED {
            SCR_UpdateScreen()?; // force an update, because the command
        } // may take some time
        return Ok(());
    }

    // command completion

    if key == K_TAB as c_int {
        Field_CompleteCommand(&mut k.g_consoleField);
        return Ok(());
    }

    // command history (ctrl-p ctrl-n for unix style)

    if (key == K_MWHEELUP as c_int && key_down(&k.keys, K_SHIFT))
        || (key == K_UPARROW as c_int)
        || (key == K_KP_UPARROW as c_int)
        || ((tolower(key) == b'p' as c_int) && key_down(&k.keys, K_CTRL))
    {
        if k.nextHistoryLine.wrapping_sub(k.historyLine) < COMMAND_HISTORY && k.historyLine > 0 {
            k.historyLine -= 1;
        }
        k.g_consoleField = k.historyEditLines[(k.historyLine % COMMAND_HISTORY) as usize];
        return Ok(());
    }

    if (key == K_MWHEELDOWN as c_int && key_down(&k.keys, K_SHIFT))
        || (key == K_DOWNARROW as c_int)
        || (key == K_KP_DOWNARROW as c_int)
        || ((tolower(key) == b'n' as c_int) && key_down(&k.keys, K_CTRL))
    {
        if k.historyLine == k.nextHistoryLine {
            return Ok(());
        }
        k.historyLine = k.historyLine.wrapping_add(1);
        k.g_consoleField = k.historyEditLines[(k.historyLine % COMMAND_HISTORY) as usize];
        return Ok(());
    }

    // console scrolling
    if key == K_PGUP as c_int {
        Con_PageUp(&mut CON.get().con);
        return Ok(());
    }

    if key == K_PGDN as c_int {
        Con_PageDown(&mut CON.get().con);
        return Ok(());
    }

    if key == K_MWHEELUP as c_int {
        //----(SA)	added some mousewheel functionality to the console
        Con_PageUp(&mut CON.get().con);
        if key_down(&k.keys, K_CTRL) {
            // hold <ctrl> to accelerate scrolling
            Con_PageUp(&mut CON.get().con);
            Con_PageUp(&mut CON.get().con);
        }
        return Ok(());
    }

    if key == K_MWHEELDOWN as c_int {
        //----(SA)	added some mousewheel functionality to the console
        Con_PageDown(&mut CON.get().con);
        if key_down(&k.keys, K_CTRL) {
            // hold <ctrl> to accelerate scrolling
            Con_PageDown(&mut CON.get().con);
            Con_PageDown(&mut CON.get().con);
        }
        return Ok(());
    }

    // ctrl-home = top of console
    if key == K_HOME as c_int && key_down(&k.keys, K_CTRL) {
        Con_Top(&mut CON.get().con);
        return Ok(());
    }

    // ctrl-end = bottom of console
    if key == K_END as c_int && key_down(&k.keys, K_CTRL) {
        Con_Bottom(&mut CON.get().con);
        return Ok(());
    }

    // pass to the normal editline routine
    Field_KeyDownEvent(&mut k.g_consoleField, &k.keys, &mut k.key_overstrikeMode, key)?;
    Ok(())
}

//============================================================================

/*
================
Message_Key

In game talk message
================
*/
pub unsafe fn Message_Key(key: c_int) -> ComResult<()> {
    let k = KEYS.get();
    let mut buffer: [c_char; MAX_STRING_CHARS as usize] = [0; MAX_STRING_CHARS as usize];

    if key == K_ESCAPE as c_int {
        client!().cls.keyCatchers &= !KEYCATCH_MESSAGE;
        Field_Clear(&mut k.chatField);
        return Ok(());
    }

    if key == K_ENTER as c_int || key == K_KP_ENTER as c_int {
        if k.chatField.buffer[0] != 0 && client!().cls.state == CA_ACTIVE {
            if k.chat_playerNum != -1 {
                com_sprintf!(
                    buffer.as_mut_ptr(),
                    MAX_STRING_CHARS,
                    c!("tell %i \"%s\"\n"),
                    k.chat_playerNum,
                    k.chatField.buffer.as_ptr(),
                );
            } else if k.chat_team != 0 {
                com_sprintf!(
                    buffer.as_mut_ptr(),
                    MAX_STRING_CHARS,
                    c!("say_team \"%s\"\n"),
                    k.chatField.buffer.as_ptr()
                );
            } else {
                com_sprintf!(buffer.as_mut_ptr(), MAX_STRING_CHARS, c!("say \"%s\"\n"), k.chatField.buffer.as_ptr());
            }

            CL_AddReliableCommand(buffer.as_ptr())?;
        }
        client!().cls.keyCatchers &= !KEYCATCH_MESSAGE;
        Field_Clear(&mut k.chatField);
        return Ok(());
    }

    Field_KeyDownEvent(&mut k.chatField, &k.keys, &mut k.key_overstrikeMode, key)?;
    Ok(())
}

//============================================================================

pub unsafe fn Key_GetOverstrikeMode() -> c_int {
    KEYS.get().key_overstrikeMode as c_int
}

pub unsafe fn Key_SetOverstrikeMode(state: c_int) {
    KEYS.get().key_overstrikeMode = state as qboolean;
}

/*
===================
Key_IsDown
===================
*/
pub unsafe fn Key_IsDown(keynum: c_int) -> c_int {
    let k = KEYS.get();
    if keynum == -1 {
        return QFALSE;
    }

    match key_at(&mut k.keys, keynum) {
        Some(k) => k.down as c_int,
        None => QFALSE,
    }
}

/*
===================
Key_StringToKeynum

Returns a key number to be used to index keys[] by looking at
the given string.  Single ascii characters return themselves, while
the K_* names are matched up.

0x11 will be interpreted as raw hex, which will allow new controlers

to be configured even if they don't have defined names.
===================
*/
pub unsafe fn Key_StringToKeynum(str: *mut c_char) -> c_int {
    if str.is_null() || *str == 0 {
        return -1;
    }
    if *str.add(1) == 0 {
        return *str as c_int;
    }

    // check for hex code
    if *str == b'0' as c_char && *str.add(1) == b'x' as c_char && strlen(str) == 4 {
        let mut n1: c_int;
        let mut n2: c_int;

        n1 = *str.add(2) as c_int;
        if n1 >= b'0' as c_int && n1 <= b'9' as c_int {
            n1 -= b'0' as c_int;
        } else if n1 >= b'a' as c_int && n1 <= b'f' as c_int {
            n1 = n1 - b'a' as c_int + 10;
        } else {
            n1 = 0;
        }

        n2 = *str.add(3) as c_int;
        if n2 >= b'0' as c_int && n2 <= b'9' as c_int {
            n2 -= b'0' as c_int;
        } else if n2 >= b'a' as c_int && n2 <= b'f' as c_int {
            n2 = n2 - b'a' as c_int + 10;
        } else {
            n2 = 0;
        }

        return n1 * 16 + n2;
    }

    // scan for a text match
    for &(name, keynum) in &keynames {
        if Q_stricmp(str, name.as_ptr()) == 0 {
            return keynum;
        }
    }

    -1
}

/*
===================
Key_KeynumToString

Returns a string (either a single ascii char, a K_* name, or a 0x11 hex string) for the
given keynum.
===================
*/
pub unsafe extern "C-unwind" fn Key_KeynumToString(keynum: c_int) -> *mut c_char {
    keynum_to_string(&mut KEYS.get().tinystr, keynum)
}

/// Key_KeynumToString into the given tinystr
unsafe fn keynum_to_string(tinystr: &mut [c_char; 5], keynum: c_int) -> *mut c_char {
    let i: c_int;
    let j: c_int;

    if keynum == -1 {
        return crate::cs!("<KEY NOT FOUND>");
    }

    if !(0..=255).contains(&keynum) {
        return crate::cs!("<OUT OF RANGE>");
    }

    // check for printable ascii (don't use quote)
    if keynum > 32 && keynum < 127 && keynum != b'"' as c_int && keynum != b';' as c_int {
        tinystr[0] = keynum as c_char;
        tinystr[1] = 0;
        return tinystr.as_mut_ptr();
    }

    // check for a key string
    for &(name, n) in &keynames {
        if keynum == n {
            return name.as_ptr() as *mut c_char;
        }
    }

    // make a hex string
    i = keynum >> 4;
    j = keynum & 15;

    tinystr[0] = b'0' as c_char;
    tinystr[1] = b'x' as c_char;
    tinystr[2] = (if i > 9 { i - 10 + b'a' as c_int } else { i + b'0' as c_int }) as c_char;
    tinystr[3] = (if j > 9 { j - 10 + b'a' as c_int } else { j + b'0' as c_int }) as c_char;
    tinystr[4] = 0;

    tinystr.as_mut_ptr()
}

/*
===================
Key_SetBinding
===================
*/
pub unsafe fn Key_SetBinding(keynum: c_int, binding: *const c_char) -> ComResult<()> {
    set_binding(&mut KEYS.get().keys, keynum, binding)
}

unsafe fn set_binding(keys: &mut [qkey_t; MAX_KEYS as usize], keynum: c_int, binding: *const c_char) -> ComResult<()> {
    if keynum == -1 {
        return Ok(());
    }
    // outside keys[]: see the module doc
    let Some(k) = key_at(keys, keynum) else {
        return Ok(());
    };

    // free old bindings
    if !k.binding.is_null() {
        Z_Free(k.binding as *mut c_void);
    }

    // allocate memory for new binding
    k.binding = CopyString(binding)?;

    // consider this like modifying an archived cvar, so the
    // file write will be triggered at the next oportunity
    cvar_modifiedFlags.fetch_or(CVAR_ARCHIVE, Relaxed);
    Ok(())
}

/*
===================
Key_GetBinding
===================
*/
pub unsafe fn Key_GetBinding(keynum: c_int) -> *mut c_char {
    let k = KEYS.get();
    if keynum == -1 {
        return crate::cs!("");
    }

    match key_at(&mut k.keys, keynum) {
        Some(k) => k.binding,
        None => crate::cs!(""),
    }
}

/*
===================
Key_GetKey
===================
*/
pub unsafe fn Key_GetKey(binding: *const c_char) -> c_int {
    let k = KEYS.get();
    let mut i: c_int;

    if !binding.is_null() {
        i = 0;
        while i < 256 {
            if !k.keys[i as usize].binding.is_null() && Q_stricmp(binding, k.keys[i as usize].binding) == 0 {
                return i;
            }
            i += 1;
        }
    }
    -1
}

/*
===================
Key_Unbind_f
===================
*/
pub unsafe fn Key_Unbind_f() -> ComResult<()> {
    let b: c_int;

    if Cmd_Argc() != 2 {
        com_printf!(c!("unbind <key> : remove commands from a key\n"));
        return Ok(());
    }

    b = Key_StringToKeynum(Cmd_Argv(1));
    if b == -1 {
        com_printf!(c!("\"%s\" isn't a valid key\n"), Cmd_Argv(1));
        return Ok(());
    }

    Key_SetBinding(b, c!(""))?;
    Ok(())
}

/*
===================
Key_Unbindall_f
===================
*/
pub unsafe fn Key_Unbindall_f() -> ComResult<()> {
    let keys = &mut KEYS.get().keys;
    let mut i: c_int = 0;

    while i < 256 {
        if !keys[i as usize].binding.is_null() {
            set_binding(keys, i, c!(""))?;
        }
        i += 1;
    }
    Ok(())
}

/*
===================
Key_Bind_f
===================
*/
pub unsafe fn Key_Bind_f() -> ComResult<()> {
    let mut i: c_int;
    let c: c_int;
    let b: c_int;
    let mut cmd: [c_char; 1024] = [0; 1024];

    c = Cmd_Argc();

    if c < 2 {
        com_printf!(c!("bind <key> [command] : attach a command to a key\n"));
        return Ok(());
    }
    b = Key_StringToKeynum(Cmd_Argv(1));
    if b == -1 {
        com_printf!(c!("\"%s\" isn't a valid key\n"), Cmd_Argv(1));
        return Ok(());
    }

    if c == 2 {
        match key_at(&mut KEYS.get().keys, b) {
            Some(k) if !k.binding.is_null() => {
                com_printf!(c!("\"%s\" = \"%s\"\n"), Cmd_Argv(1), k.binding);
            }
            _ => {
                com_printf!(c!("\"%s\" is not bound\n"), Cmd_Argv(1));
            }
        }
        return Ok(());
    }

    // copy the rest of the command line
    cmd[0] = 0; // start out with a null string
    i = 2;
    while i < c {
        strcat_1024(cmd.as_mut_ptr(), Cmd_Argv(i));
        if i != (c - 1) {
            strcat_1024(cmd.as_mut_ptr(), c!(" "));
        }
        i += 1;
    }

    Key_SetBinding(b, cmd.as_ptr())?;
    Ok(())
}

/*
============
Key_WriteBindings

Writes lines containing "bind key value"
============
*/
pub unsafe fn Key_WriteBindings(f: fileHandle_t) -> ComResult<()> {
    let Keys { keys, tinystr, .. } = KEYS.get();
    let mut i: c_int;

    fs_printf!(f, c!("unbindall\n"))?;

    i = 0;
    while i < 256 {
        if !keys[i as usize].binding.is_null() && *keys[i as usize].binding != 0 {
            fs_printf!(f, c!("bind %s \"%s\"\n"), keynum_to_string(tinystr, i), keys[i as usize].binding)?;
        }
        i += 1;
    }
    Ok(())
}

/*
============
Key_Bindlist_f

============
*/
pub unsafe fn Key_Bindlist_f() -> ComResult<()> {
    let Keys { keys, tinystr, .. } = KEYS.get();
    let mut i: c_int = 0;

    while i < 256 {
        if !keys[i as usize].binding.is_null() && *keys[i as usize].binding != 0 {
            com_printf!(c!("%s \"%s\"\n"), keynum_to_string(tinystr, i), keys[i as usize].binding);
        }
        i += 1;
    }
    Ok(())
}

/*
===================
CL_InitKeyCommands
===================
*/
pub unsafe extern "C-unwind" fn CL_InitKeyCommands() {
    // register our functions
    cmd_add_command(c!("bind"), Some(Key_Bind_f));
    cmd_add_command(c!("unbind"), Some(Key_Unbind_f));
    cmd_add_command(c!("unbindall"), Some(Key_Unbindall_f));
    cmd_add_command(c!("bindlist"), Some(Key_Bindlist_f));
}

/*
===================
CL_AddKeyUpCommands
===================
*/
pub unsafe fn CL_AddKeyUpCommands(key: c_int, kb: *mut c_char, time: c_uint) {
    let mut i: isize;
    let mut button: [c_char; 1024] = [0; 1024];
    let mut buttonPtr: usize;
    let mut cmd: [c_char; 1024] = [0; 1024];
    let mut keyevent: bool;

    if kb.is_null() {
        return;
    }
    keyevent = false;
    buttonPtr = 0;
    i = 0;
    loop {
        if *kb.offset(i) == b';' as c_char || *kb.offset(i) == 0 {
            button[buttonPtr] = 0;
            if button[0] == b'+' as c_char {
                // button commands add keynum and time as parms so that multiple
                // sources can be discriminated and subframe corrected
                com_sprintf!(
                    cmd.as_mut_ptr(),
                    cmd.len() as c_int,
                    c!("-%s %i %i\n"),
                    button.as_ptr().add(1),
                    key,
                    time as c_int,
                );
                Cbuf_AddText(cmd.as_ptr());
                keyevent = true;
            } else if keyevent {
                // down-only command
                Cbuf_AddText(button.as_ptr());
                Cbuf_AddText(c!("\n"));
            }
            buttonPtr = 0;
            while (*kb.offset(i) <= b' ' as c_char || *kb.offset(i) == b';' as c_char) && *kb.offset(i) != 0 {
                i += 1;
            }
        }
        // button[1024]: cut at 1023 characters (see the module doc)
        if buttonPtr < button.len() - 1 {
            button[buttonPtr] = *kb.offset(i);
            buttonPtr += 1;
        }
        if *kb.offset(i) == 0 {
            break;
        }
        i += 1;
    }
}

/*
===================
CL_KeyEvent

Called by the system for both key up and key down events
===================
*/
pub unsafe fn CL_KeyEvent(mut key: c_int, down: c_int, time: c_uint) -> ComResult<()> {
    let k = KEYS.get();
    let kb: *mut c_char;
    let mut cmd: [c_char; 1024] = [0; 1024];

    // outside k.keys[]: see the module doc
    if key_at(&mut k.keys, key).is_none() {
        return Ok(());
    }

    // update auto-repeat status and BUTTON_ANY status
    k.keys[key as usize].down = down as qboolean;

    if down != 0 {
        k.keys[key as usize].repeats = k.keys[key as usize].repeats.wrapping_add(1);
        if k.keys[key as usize].repeats == 1 {
            k.anykeydown = k.anykeydown.wrapping_add(1);
        }
    } else {
        k.keys[key as usize].repeats = 0;
        k.anykeydown = k.anykeydown.wrapping_sub(1);
        // k.anykeydown is unsigned: `k.anykeydown < 0` never holds (module doc)
        #[allow(unused_comparisons, clippy::absurd_extreme_comparisons)]
        if k.anykeydown < 0 {
            k.anykeydown = 0;
        }
    }

    #[cfg(target_os = "linux")]
    {
        if key == K_ENTER as c_int {
            if down != 0 {
                if key_down(&k.keys, K_ALT) {
                    Key_ClearStates()?;
                    if Cvar_VariableValue(c!("r_fullscreen")) == 0.0 {
                        com_printf!(c!("Switching to fullscreen rendering\n"));
                        Cvar_Set(c!("r_fullscreen"), c!("1"))?;
                    } else {
                        com_printf!(c!("Switching to windowed rendering\n"));
                        Cvar_Set(c!("r_fullscreen"), c!("0"))?;
                    }
                    Cbuf_ExecuteText(EXEC_APPEND as c_int, c!("vid_restart\n"));
                    return Ok(());
                }
            }
        }
    }

    // console key is hardcoded, so the user can never unbind it
    if key == b'`' as c_int || key == b'~' as c_int {
        if down == 0 {
            return Ok(());
        }
        Con_ToggleConsole_f()?;
        return Ok(());
    }

    // k.keys can still be used for bound actions
    if down != 0
        && (key < 128 || key == K_MOUSE1 as c_int)
        && (client!().clc.demoplaying != 0 || client!().cls.state == CA_CINEMATIC)
        && client!().cls.keyCatchers == 0
    {
        if Cvar_VariableValue(c!("com_cameraMode")) == 0.0 {
            Cvar_Set(c!("nextdemo"), c!(""))?;
            key = K_ESCAPE as c_int;
        }
    }

    // escape is always handled special
    if key == K_ESCAPE as c_int && down != 0 {
        if (client!().cls.keyCatchers & KEYCATCH_MESSAGE) != 0 {
            // clear message mode
            Message_Key(key)?;
            return Ok(());
        }

        // escape always gets out of CGAME stuff
        if (client!().cls.keyCatchers & KEYCATCH_CGAME) != 0 {
            client!().cls.keyCatchers &= !KEYCATCH_CGAME;
            vm_call(client!().cgvm, CG_EVENT_HANDLING as c_int, &[CGAME_EVENT_NONE as c_int])?;
            return Ok(());
        }

        if (client!().cls.keyCatchers & KEYCATCH_UI) == 0 {
            if client!().cls.state == CA_ACTIVE && client!().clc.demoplaying == 0 {
                vm_call(client!().uivm, UI_SET_ACTIVE_MENU as c_int, &[UIMENU_INGAME as c_int])?;
            } else {
                CL_Disconnect_f()?;
                S_StopAllSounds()?;
                vm_call(client!().uivm, UI_SET_ACTIVE_MENU as c_int, &[UIMENU_MAIN as c_int])?;
            }
            return Ok(());
        }

        vm_call(client!().uivm, UI_KEY_EVENT as c_int, &[key, down])?;
        return Ok(());
    }

    //
    // key up events only perform actions if the game key binding is
    // a button command (leading + sign).  These will be processed even in
    // console mode and menu mode, to keep the character from continuing
    // an action started before a mode switch.
    //
    if down == 0 {
        kb = k.keys[key as usize].binding;

        CL_AddKeyUpCommands(key, kb, time);

        if (client!().cls.keyCatchers & KEYCATCH_UI) != 0 && !client!().uivm.is_null() {
            vm_call(client!().uivm, UI_KEY_EVENT as c_int, &[key, down])?;
        } else if (client!().cls.keyCatchers & KEYCATCH_CGAME) != 0 && !client!().cgvm.is_null() {
            vm_call(client!().cgvm, CG_KEY_EVENT as c_int, &[key, down])?;
        }

        return Ok(());
    }

    // distribute the key down event to the apropriate handler
    if (client!().cls.keyCatchers & KEYCATCH_CONSOLE) != 0 {
        Console_Key(key)?;
    } else if (client!().cls.keyCatchers & KEYCATCH_UI) != 0 {
        if !client!().uivm.is_null() {
            vm_call(client!().uivm, UI_KEY_EVENT as c_int, &[key, down])?;
        }
    } else if (client!().cls.keyCatchers & KEYCATCH_CGAME) != 0 {
        if !client!().cgvm.is_null() {
            vm_call(client!().cgvm, CG_KEY_EVENT as c_int, &[key, down])?;
        }
    } else if (client!().cls.keyCatchers & KEYCATCH_MESSAGE) != 0 {
        Message_Key(key)?;
    } else if client!().cls.state == CA_DISCONNECTED {
        Console_Key(key)?;
    } else {
        // send the bound action
        kb = k.keys[key as usize].binding;
        if kb.is_null() {
            if key >= 200 {
                com_printf!(c!("%s is unbound, use controls menu to set.\n"), Key_KeynumToString(key));
            }
        } else if *kb == b'+' as c_char {
            let mut i: isize;
            let mut button: [c_char; 1024] = [0; 1024];
            let mut buttonPtr: usize;
            buttonPtr = 0;
            i = 0;
            loop {
                if *kb.offset(i) == b';' as c_char || *kb.offset(i) == 0 {
                    button[buttonPtr] = 0;
                    if button[0] == b'+' as c_char {
                        // button commands add keynum and time as parms so that multiple
                        // sources can be discriminated and subframe corrected
                        com_sprintf!(
                            cmd.as_mut_ptr(),
                            cmd.len() as c_int,
                            c!("%s %i %i\n"),
                            button.as_ptr(),
                            key,
                            time as c_int,
                        );
                        Cbuf_AddText(cmd.as_ptr());
                    } else {
                        // down-only command
                        Cbuf_AddText(button.as_ptr());
                        Cbuf_AddText(c!("\n"));
                    }
                    buttonPtr = 0;
                    while (*kb.offset(i) <= b' ' as c_char || *kb.offset(i) == b';' as c_char) && *kb.offset(i) != 0 {
                        i += 1;
                    }
                }
                // button[1024]: cut at 1023 characters (see the module doc)
                if buttonPtr < button.len() - 1 {
                    button[buttonPtr] = *kb.offset(i);
                    buttonPtr += 1;
                }
                if *kb.offset(i) == 0 {
                    break;
                }
                i += 1;
            }
        } else {
            // down-only command
            Cbuf_AddText(kb);
            Cbuf_AddText(c!("\n"));
        }
    }
    Ok(())
}

/*
===================
CL_CharEvent

Normal keyboard characters, already shifted / capslocked / etc
===================
*/
pub unsafe fn CL_CharEvent(key: c_int) -> ComResult<()> {
    let k = KEYS.get();
    // the console key should never be used as a char
    if key == b'`' as c_int || key == b'~' as c_int {
        return Ok(());
    }

    // distribute the key down event to the apropriate handler
    if (client!().cls.keyCatchers & KEYCATCH_CONSOLE) != 0 {
        Field_CharEvent(&mut k.g_consoleField, k.key_overstrikeMode, key)?;
    } else if (client!().cls.keyCatchers & KEYCATCH_UI) != 0 {
        vm_call(client!().uivm, UI_KEY_EVENT as c_int, &[key | K_CHAR_FLAG, QTRUE])?;
    } else if (client!().cls.keyCatchers & KEYCATCH_MESSAGE) != 0 {
        Field_CharEvent(&mut k.chatField, k.key_overstrikeMode, key)?;
    } else if client!().cls.state == CA_DISCONNECTED {
        Field_CharEvent(&mut k.g_consoleField, k.key_overstrikeMode, key)?;
    }
    Ok(())
}

/*
===================
Key_ClearStates
===================
*/
pub unsafe fn Key_ClearStates() -> ComResult<()> {
    let mut i: c_int;

    KEYS.get().anykeydown = QFALSE as qboolean;

    i = 0;
    while i < MAX_KEYS {
        // CL_KeyEvent borrows KEYS itself (and can reach the VMs)
        if KEYS.get().keys[i as usize].down != 0 {
            CL_KeyEvent(i, QFALSE, 0)?;
        }
        let k = KEYS.get();
        k.keys[i as usize].down = 0;
        k.keys[i as usize].repeats = 0;
        i += 1;
    }
    Ok(())
}

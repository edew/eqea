//! ui_mfield.c: the edit field widget and its line editing.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

/// C's tolower() in the C locale
fn tolower(c: c_int) -> c_int {
    if (b'A' as c_int..=b'Z' as c_int).contains(&c) {
        c + (b'a' - b'A') as c_int
    } else {
        c
    }
}

/// strlen of an edit line
fn line_len(buffer: &[c_char]) -> c_int {
    cstr(buffer).to_bytes().len() as c_int
}

/*
===================
MField_Draw

Handles horizontal scrolling and cursor blinking
x, y, are in pixels
===================
*/
pub fn MField_Draw(ui: &mut Ui, edit: &mut mfield_t, mut x: c_int, y: c_int, mut style: c_int, color: &vec4_t) {
    let mut len: c_int;
    let charw: c_int;
    let mut drawLen: c_int;
    let prestep: c_int;
    let cursorChar: c_int;
    let mut str_ = [0 as c_char; MAX_STRING_CHARS as usize];

    drawLen = edit.widthInChars;
    len = line_len(&edit.buffer) + 1;

    // guarantee that cursor will be visible
    if len <= drawLen {
        prestep = 0;
    } else {
        if edit.scroll + drawLen > len {
            edit.scroll = len - drawLen;
            if edit.scroll < 0 {
                edit.scroll = 0;
            }
        }
        prestep = edit.scroll;
    }

    if prestep + drawLen > len {
        drawLen = len - prestep;
    }

    // extract <drawLen> characters from the field at <prestep>
    if drawLen >= MAX_STRING_CHARS {
        trap_Error(c"drawLen >= MAX_STRING_CHARS");
    }
    str_[..drawLen as usize].copy_from_slice(&edit.buffer[prestep as usize..(prestep + drawLen) as usize]);
    str_[drawLen as usize] = 0;

    UI_DrawString(ui, x, y, &cstr(&str_), style, color);

    // draw the cursor
    if style & UI_PULSE == 0 {
        return;
    }

    if trap_Key_GetOverstrikeMode() {
        cursorChar = 11;
    } else {
        cursorChar = 10;
    }

    style &= !UI_PULSE;
    style |= UI_BLINK;

    if style & UI_SMALLFONT != 0 {
        charw = SMALLCHAR_WIDTH;
    } else if style & UI_GIANTFONT != 0 {
        charw = GIANTCHAR_WIDTH;
    } else {
        charw = BIGCHAR_WIDTH;
    }

    if style & UI_CENTER != 0 {
        len = line_len(&str_);
        x = x - len * charw / 2;
    } else if style & UI_RIGHT != 0 {
        len = line_len(&str_);
        x = x - len * charw;
    }

    UI_DrawChar(ui, x + (edit.cursor - prestep) * charw, y, cursorChar, style & !(UI_CENTER | UI_RIGHT), color);
}

/*
================
MField_Paste
================
*/
pub fn MField_Paste(edit: &mut mfield_t) {
    let mut pasteBuffer = [0 as c_char; 64];
    let pasteLen: c_int;

    trap_GetClipboardData(&mut pasteBuffer);

    // send as if typed, so insert / overstrike works properly
    pasteLen = line_len(&pasteBuffer);
    for i in 0..pasteLen {
        MField_CharEvent(edit, pasteBuffer[i as usize] as c_int);
    }
}

/*
=================
MField_KeyDownEvent

Performs the basic line editing functions for the console,
in-game talk, and menu fields

Key events are used for non-printable characters, others are gotten from char events.
=================
*/
pub fn MField_KeyDownEvent(edit: &mut mfield_t, key: c_int) {
    let len: c_int;

    // shift-insert is paste
    if ((key == K_INS as c_int) || (key == K_KP_INS as c_int)) && trap_Key_IsDown(K_SHIFT as c_int) {
        MField_Paste(edit);
        return;
    }

    len = line_len(&edit.buffer);

    if key == K_DEL as c_int || key == K_KP_DEL as c_int {
        if edit.cursor < len {
            let c = edit.cursor as usize;
            edit.buffer.copy_within(c + 1..c + 1 + (len - edit.cursor) as usize, c);
        }
        return;
    }

    if key == K_RIGHTARROW as c_int || key == K_KP_RIGHTARROW as c_int {
        if edit.cursor < len {
            edit.cursor += 1;
        }
        if edit.cursor >= edit.scroll + edit.widthInChars && edit.cursor <= len {
            edit.scroll += 1;
        }
        return;
    }

    if key == K_LEFTARROW as c_int || key == K_KP_LEFTARROW as c_int {
        if edit.cursor > 0 {
            edit.cursor -= 1;
        }
        if edit.cursor < edit.scroll {
            edit.scroll -= 1;
        }
        return;
    }

    if key == K_HOME as c_int
        || key == K_KP_HOME as c_int
        || (tolower(key) == b'a' as c_int && trap_Key_IsDown(K_CTRL as c_int))
    {
        edit.cursor = 0;
        edit.scroll = 0;
        return;
    }

    if key == K_END as c_int
        || key == K_KP_END as c_int
        || (tolower(key) == b'e' as c_int && trap_Key_IsDown(K_CTRL as c_int))
    {
        edit.cursor = len;
        edit.scroll = len - edit.widthInChars + 1;
        if edit.scroll < 0 {
            edit.scroll = 0;
        }
        return;
    }

    if key == K_INS as c_int || key == K_KP_INS as c_int {
        trap_Key_SetOverstrikeMode(!trap_Key_GetOverstrikeMode());
    }
}

/*
==================
MField_CharEvent
==================
*/
pub fn MField_CharEvent(edit: &mut mfield_t, ch: c_int) {
    let len: c_int;

    if ch == b'v' as c_int - b'a' as c_int + 1 {
        // ctrl-v is paste
        MField_Paste(edit);
        return;
    }

    if ch == b'c' as c_int - b'a' as c_int + 1 {
        // ctrl-c clears the field
        MField_Clear(edit);
        return;
    }

    len = line_len(&edit.buffer);

    if ch == b'h' as c_int - b'a' as c_int + 1 {
        // ctrl-h is backspace
        if edit.cursor > 0 {
            let c = edit.cursor as usize;
            edit.buffer.copy_within(c..c + (len + 1 - edit.cursor) as usize, c - 1);
            edit.cursor -= 1;
            if edit.cursor < edit.scroll {
                edit.scroll -= 1;
            }
        }
        return;
    }

    if ch == b'a' as c_int - b'a' as c_int + 1 {
        // ctrl-a is home
        edit.cursor = 0;
        edit.scroll = 0;
        return;
    }

    if ch == b'e' as c_int - b'a' as c_int + 1 {
        // ctrl-e is end
        edit.cursor = len;
        edit.scroll = edit.cursor - edit.widthInChars + 1;
        if edit.scroll < 0 {
            edit.scroll = 0;
        }
        return;
    }

    //
    // ignore any other non printable chars
    //
    if ch < 32 {
        return;
    }

    if !trap_Key_GetOverstrikeMode() {
        if (edit.cursor == MAX_EDIT_LINE - 1) || (edit.maxchars != 0 && edit.cursor >= edit.maxchars) {
            return;
        }
    } else {
        // insert mode
        if (len == MAX_EDIT_LINE - 1) || (edit.maxchars != 0 && len >= edit.maxchars) {
            return;
        }
        let c = edit.cursor as usize;
        edit.buffer.copy_within(c..c + (len + 1 - edit.cursor) as usize, c + 1);
    }

    edit.buffer[edit.cursor as usize] = ch as c_char;
    if edit.maxchars == 0 || edit.cursor < edit.maxchars - 1 {
        edit.cursor += 1;
    }

    if edit.cursor >= edit.widthInChars {
        edit.scroll += 1;
    }

    if edit.cursor == len + 1 {
        edit.buffer[edit.cursor as usize] = 0;
    }
}

/*
==================
MField_Clear
==================
*/
pub fn MField_Clear(edit: &mut mfield_t) {
    edit.buffer[0] = 0;
    edit.cursor = 0;
    edit.scroll = 0;
}

/*
==================
MenuField_Init
==================
*/
pub fn MenuField_Init(menu: &mut dyn MenuItems, id: ItemId) {
    let l: c_int;
    let w: c_int;
    let h: c_int;

    let name = menu.common(id).name;
    let namelen = menu.str(name).map(|s| s.to_bytes().len() as c_int);

    let m = menu.item(id).field();
    MField_Clear(&mut m.field);

    if m.generic.flags & QMF_SMALLFONT != 0 {
        w = SMALLCHAR_WIDTH;
        h = SMALLCHAR_HEIGHT;
    } else {
        w = BIGCHAR_WIDTH;
        h = BIGCHAR_HEIGHT;
    }

    if let Some(n) = namelen {
        l = (n + 1) * w;
    } else {
        l = 0;
    }

    m.generic.left = m.generic.x - l;
    m.generic.top = m.generic.y;
    m.generic.right = m.generic.x + w + m.field.widthInChars * w;
    m.generic.bottom = m.generic.y + h;
}

/*
==================
MenuField_Draw
==================
*/
pub fn MenuField_Draw(ui: &mut Ui, menu: &mut dyn MenuItems, id: ItemId) {
    let mut f = *menu.item(id).field();
    let x: c_int;
    let y: c_int;
    let w: c_int;
    let mut style: c_int;
    let focus: bool;
    let color: &vec4_t;

    x = f.generic.x;
    y = f.generic.y;

    if f.generic.flags & QMF_SMALLFONT != 0 {
        w = SMALLCHAR_WIDTH;
        style = UI_SMALLFONT;
    } else {
        w = BIGCHAR_WIDTH;
        style = UI_BIGFONT;
    }

    if Menu_ItemAtCursor(menu.frame()) == Some(id) {
        focus = true;
        style |= UI_PULSE;
    } else {
        focus = false;
    }

    if f.generic.flags & QMF_GRAYED != 0 {
        color = &text_color_disabled;
    } else if focus {
        color = &text_color_highlight;
    } else {
        color = &text_color_normal;
    }

    if focus {
        // draw cursor
        UI_FillRect(
            ui,
            f.generic.left as f32,
            f.generic.top as f32,
            (f.generic.right - f.generic.left + 1) as f32,
            (f.generic.bottom - f.generic.top + 1) as f32,
            &listbar_color,
        );
        UI_DrawChar(ui, x, y, 13, UI_CENTER | UI_BLINK | style, color);
    }

    if let Some(name) = menu.str(f.generic.name) {
        UI_DrawString(ui, x - w, y, &name, style | UI_RIGHT, color);
    }

    MField_Draw(ui, &mut f.field, x + w, y, style, color);
    // MField_Draw scrolls the field
    menu.item(id).field().field = f.field;
}

/*
==================
MenuField_Key
==================
*/
pub fn MenuField_Key(ui: &mut Ui, menu: &mut dyn MenuItems, id: ItemId, key: &mut c_int) -> sfxHandle_t {
    let mut keycode: c_int;

    keycode = *key;

    match keycode as keyNum_t {
        K_KP_ENTER | K_ENTER | K_JOY1 | K_JOY2 | K_JOY3 | K_JOY4 => {
            // have enter go to next cursor point
            *key = K_TAB as c_int;
        }

        K_TAB | K_KP_DOWNARROW | K_DOWNARROW | K_KP_UPARROW | K_UPARROW => {}

        _ => {
            if keycode & K_CHAR_FLAG != 0 {
                keycode &= !K_CHAR_FLAG;

                let flags = menu.common(id).flags;
                if (flags & QMF_UPPERCASE) != 0 && Q_islower(keycode) != 0 {
                    keycode -= b'a' as c_int - b'A' as c_int;
                } else if (flags & QMF_LOWERCASE) != 0 && Q_isupper(keycode) != 0 {
                    keycode -= b'A' as c_int - b'a' as c_int;
                } else if (flags & QMF_NUMBERSONLY) != 0 && Q_isalpha(keycode) != 0 {
                    return ui.qm.menu_buzz_sound;
                }

                MField_CharEvent(&mut menu.item(id).field().field, keycode);
            } else {
                MField_KeyDownEvent(&mut menu.item(id).field().field, keycode);
            }
        }
    }

    0
}

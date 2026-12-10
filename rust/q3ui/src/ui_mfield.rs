//! ui_mfield.c: the edit field widget and its line editing.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

/*
===================
MField_Draw

Handles horizontal scrolling and cursor blinking
x, y, are in pixels
===================
*/
pub unsafe fn MField_Draw(
    ui: &mut Ui,
    edit: *mut mfield_t,
    mut x: c_int,
    y: c_int,
    mut style: c_int,
    color: *mut vec_t,
) {
    let mut len: c_int;
    let charw: c_int;
    let mut drawLen: c_int;
    let prestep: c_int;
    let cursorChar: c_int;
    let mut str_ = [0 as c_char; MAX_STRING_CHARS as usize];

    drawLen = (*edit).widthInChars;
    len = strlen((*edit).buffer.as_ptr()) as c_int + 1;

    // guarantee that cursor will be visible
    if len <= drawLen {
        prestep = 0;
    } else {
        if (*edit).scroll + drawLen > len {
            (*edit).scroll = len - drawLen;
            if (*edit).scroll < 0 {
                (*edit).scroll = 0;
            }
        }
        prestep = (*edit).scroll;
    }

    if prestep + drawLen > len {
        drawLen = len - prestep;
    }

    // extract <drawLen> characters from the field at <prestep>
    if drawLen >= MAX_STRING_CHARS {
        trap_Error(c"drawLen >= MAX_STRING_CHARS");
    }
    memcpy(
        str_.as_mut_ptr() as *mut c_void,
        (*edit).buffer.as_ptr().offset(prestep as isize) as *const c_void,
        drawLen as usize,
    );
    str_[drawLen as usize] = 0;

    UI_DrawString(ui, x, y, str_.as_ptr(), style, color);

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
        len = strlen(str_.as_ptr()) as c_int;
        x = x - len * charw / 2;
    } else if style & UI_RIGHT != 0 {
        len = strlen(str_.as_ptr()) as c_int;
        x = x - len * charw;
    }

    UI_DrawChar(ui, x + ((*edit).cursor - prestep) * charw, y, cursorChar, style & !(UI_CENTER | UI_RIGHT), color);
}

/*
================
MField_Paste
================
*/
pub unsafe fn MField_Paste(edit: *mut mfield_t) {
    let mut pasteBuffer = [0 as c_char; 64];
    let pasteLen: c_int;

    trap_GetClipboardData(&mut pasteBuffer[..64]);

    // send as if typed, so insert / overstrike works properly
    pasteLen = strlen(pasteBuffer.as_ptr()) as c_int;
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
pub unsafe fn MField_KeyDownEvent(edit: *mut mfield_t, key: c_int) {
    let len: c_int;
    let buf = (*edit).buffer.as_mut_ptr();

    // shift-insert is paste
    if ((key == K_INS as c_int) || (key == K_KP_INS as c_int)) && trap_Key_IsDown(K_SHIFT as c_int) {
        MField_Paste(edit);
        return;
    }

    len = strlen(buf) as c_int;

    if key == K_DEL as c_int || key == K_KP_DEL as c_int {
        if (*edit).cursor < len {
            memmove(
                buf.offset((*edit).cursor as isize) as *mut c_void,
                buf.offset((*edit).cursor as isize + 1) as *const c_void,
                (len - (*edit).cursor) as usize,
            );
        }
        return;
    }

    if key == K_RIGHTARROW as c_int || key == K_KP_RIGHTARROW as c_int {
        if (*edit).cursor < len {
            (*edit).cursor += 1;
        }
        if (*edit).cursor >= (*edit).scroll + (*edit).widthInChars && (*edit).cursor <= len {
            (*edit).scroll += 1;
        }
        return;
    }

    if key == K_LEFTARROW as c_int || key == K_KP_LEFTARROW as c_int {
        if (*edit).cursor > 0 {
            (*edit).cursor -= 1;
        }
        if (*edit).cursor < (*edit).scroll {
            (*edit).scroll -= 1;
        }
        return;
    }

    if key == K_HOME as c_int
        || key == K_KP_HOME as c_int
        || (tolower(key) == b'a' as c_int && trap_Key_IsDown(K_CTRL as c_int))
    {
        (*edit).cursor = 0;
        (*edit).scroll = 0;
        return;
    }

    if key == K_END as c_int
        || key == K_KP_END as c_int
        || (tolower(key) == b'e' as c_int && trap_Key_IsDown(K_CTRL as c_int))
    {
        (*edit).cursor = len;
        (*edit).scroll = len - (*edit).widthInChars + 1;
        if (*edit).scroll < 0 {
            (*edit).scroll = 0;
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
pub unsafe fn MField_CharEvent(edit: *mut mfield_t, ch: c_int) {
    let len: c_int;
    let buf = (*edit).buffer.as_mut_ptr();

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

    len = strlen(buf) as c_int;

    if ch == b'h' as c_int - b'a' as c_int + 1 {
        // ctrl-h is backspace
        if (*edit).cursor > 0 {
            memmove(
                buf.offset((*edit).cursor as isize - 1) as *mut c_void,
                buf.offset((*edit).cursor as isize) as *const c_void,
                (len + 1 - (*edit).cursor) as usize,
            );
            (*edit).cursor -= 1;
            if (*edit).cursor < (*edit).scroll {
                (*edit).scroll -= 1;
            }
        }
        return;
    }

    if ch == b'a' as c_int - b'a' as c_int + 1 {
        // ctrl-a is home
        (*edit).cursor = 0;
        (*edit).scroll = 0;
        return;
    }

    if ch == b'e' as c_int - b'a' as c_int + 1 {
        // ctrl-e is end
        (*edit).cursor = len;
        (*edit).scroll = (*edit).cursor - (*edit).widthInChars + 1;
        if (*edit).scroll < 0 {
            (*edit).scroll = 0;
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
        if ((*edit).cursor == MAX_EDIT_LINE - 1) || ((*edit).maxchars != 0 && (*edit).cursor >= (*edit).maxchars) {
            return;
        }
    } else {
        // insert mode
        if (len == MAX_EDIT_LINE - 1) || ((*edit).maxchars != 0 && len >= (*edit).maxchars) {
            return;
        }
        memmove(
            buf.offset((*edit).cursor as isize + 1) as *mut c_void,
            buf.offset((*edit).cursor as isize) as *const c_void,
            (len + 1 - (*edit).cursor) as usize,
        );
    }

    *buf.offset((*edit).cursor as isize) = ch as c_char;
    if (*edit).maxchars == 0 || (*edit).cursor < (*edit).maxchars - 1 {
        (*edit).cursor += 1;
    }

    if (*edit).cursor >= (*edit).widthInChars {
        (*edit).scroll += 1;
    }

    if (*edit).cursor == len + 1 {
        *buf.offset((*edit).cursor as isize) = 0;
    }
}

/*
==================
MField_Clear
==================
*/
pub unsafe fn MField_Clear(edit: *mut mfield_t) {
    (*edit).buffer[0] = 0;
    (*edit).cursor = 0;
    (*edit).scroll = 0;
}

/*
==================
MenuField_Init
==================
*/
pub unsafe fn MenuField_Init(m: *mut menufield_s) {
    let l: c_int;
    let w: c_int;
    let h: c_int;

    MField_Clear(&mut (*m).field);

    if (*m).generic.flags & QMF_SMALLFONT != 0 {
        w = SMALLCHAR_WIDTH;
        h = SMALLCHAR_HEIGHT;
    } else {
        w = BIGCHAR_WIDTH;
        h = BIGCHAR_HEIGHT;
    }

    if !(*m).generic.name.is_null() {
        l = (strlen((*m).generic.name) as c_int + 1) * w;
    } else {
        l = 0;
    }

    (*m).generic.left = (*m).generic.x - l;
    (*m).generic.top = (*m).generic.y;
    (*m).generic.right = (*m).generic.x + w + (*m).field.widthInChars * w;
    (*m).generic.bottom = (*m).generic.y + h;
}

/*
==================
MenuField_Draw
==================
*/
pub unsafe fn MenuField_Draw(ui: &mut Ui, f: *mut menufield_s) {
    let x: c_int;
    let y: c_int;
    let w: c_int;
    let mut style: c_int;
    let focus: bool;
    let color: *mut f32;

    x = (*f).generic.x;
    y = (*f).generic.y;

    if (*f).generic.flags & QMF_SMALLFONT != 0 {
        w = SMALLCHAR_WIDTH;
        style = UI_SMALLFONT;
    } else {
        w = BIGCHAR_WIDTH;
        style = UI_BIGFONT;
    }

    if Menu_ItemAtCursor((*f).generic.parent) == f as *mut c_void {
        focus = true;
        style |= UI_PULSE;
    } else {
        focus = false;
    }

    if (*f).generic.flags & QMF_GRAYED != 0 {
        color = text_color_disabled.as_ptr().cast_mut();
    } else if focus {
        color = text_color_highlight.as_ptr().cast_mut();
    } else {
        color = text_color_normal.as_ptr().cast_mut();
    }

    if focus {
        // draw cursor
        UI_FillRect(
            ui,
            (*f).generic.left as f32,
            (*f).generic.top as f32,
            ((*f).generic.right - (*f).generic.left + 1) as f32,
            ((*f).generic.bottom - (*f).generic.top + 1) as f32,
            listbar_color.as_ptr(),
        );
        UI_DrawChar(ui, x, y, 13, UI_CENTER | UI_BLINK | style, color);
    }

    if !(*f).generic.name.is_null() {
        UI_DrawString(ui, x - w, y, (*f).generic.name, style | UI_RIGHT, color);
    }

    MField_Draw(ui, &mut (*f).field, x + w, y, style, color);
}

/*
==================
MenuField_Key
==================
*/
pub unsafe fn MenuField_Key(ui: &mut Ui, m: *mut menufield_s, key: *mut c_int) -> sfxHandle_t {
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

                if ((*m).generic.flags & QMF_UPPERCASE) != 0 && Q_islower(keycode) != 0 {
                    keycode -= b'a' as c_int - b'A' as c_int;
                } else if ((*m).generic.flags & QMF_LOWERCASE) != 0 && Q_isupper(keycode) != 0 {
                    keycode -= b'A' as c_int - b'a' as c_int;
                } else if ((*m).generic.flags & QMF_NUMBERSONLY) != 0 && Q_isalpha(keycode) != 0 {
                    return ui.qm.menu_buzz_sound;
                }

                MField_CharEvent(&mut (*m).field, keycode);
            } else {
                MField_KeyDownEvent(&mut (*m).field, keycode);
            }
        }
    }

    0
}

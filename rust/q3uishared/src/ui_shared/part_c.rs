// ui_shared.c lines 2908-4307: painting the items (text, wrapped text,
// edit fields, yes/no, multi, slider, bind, model, image, listbox, owner
// draw), the key bindings table g_bindings and the Controls_* functions
// that read and write it, binding a key in an ITEM_TYPE_BIND item, item
// transitions and orbits in Item_Paint, menu focus/feeder/activate helpers,
// Menu_HandleMouseMove, Menu_Paint and Item_ValidateTypeData.
// (The `#ifndef MISSIONPACK` g_configcvars table is not compiled.)
//
// Found in the C (this part):
// - Item_Text_Wrapped_Paint copies each '\r'-separated line into a
//   1024-byte buffer with q3shared::libc::strncpy(buff, start, p-start+1) and no bound: a
//   line of 1024 bytes or more overruns it. The port copies at most 1024
//   bytes and terminates at 1023.
// - BindingFromName appends " or " and the second key name to the 32-byte
//   g_nameBind1 with strcat and no bound. The port stops at 31 bytes.
// - Item_ListBox_Paint reads optionalImage after feederItemText, which
//   might not write it: the port starts it at -1 (no image).
// - Item_Paint reads item->parent before testing item for NULL. The port
//   tests first.
// - Item_ValidateTypeData memsets (and writes maxPaintChars through) the
//   pointer UI_Alloc returns, which is NULL once the pool is used up. The
//   port skips those writes and leaves typeData NULL.


/// 0.8 times a colour: the dimmer end of the focus pulse
fn lowlight(c: &vec4_t) -> vec4_t {
    [0.8 * c[0], 0.8 * c[1], 0.8 * c[2], 0.8 * c[3]]
}

/// The colour pulsing between `a` and `low` (the C's repeated LerpColor of
/// the focus colour)
fn focus_pulse(dc: &mut dyn UiHost, a: &vec4_t, low: &vec4_t, out: &mut vec4_t) {
    let t = 0.5 + 0.5 * sin((dc.sh().DC.realTime / PULSE_DIVISOR) as f32);
    LerpColor(a, low, out, t);
}

/// The text an item shows: its text, else its cvar's value (None: neither)
fn item_text_or_cvar(dc: &mut dyn UiHost, item: ItemRef) -> Option<CString> {
    let (text, cvar) = {
        let it = dc.sh().item(item);
        (it.text, it.cvar)
    };
    match text {
        Some(t) => Some(dc.sh().str(t).to_owned()),
        None => match cvar {
            None => None,
            Some(c) => {
                let cvar = dc.sh().str(c).to_owned();
                let mut text = [0 as c_char; 1024];
                dc.getCVarString(&cvar, &mut text);
                Some(q3core::cstr_raw::cstr(&text).to_owned())
            }
        },
    }
}

pub fn Item_Text_Wrapped_Paint(dc: &mut dyn UiHost, item: ItemRef) {
    let mut width: c_int = 0;
    let mut height: c_int = 0;
    let mut color: vec4_t = [0.0; 4];

    // now paint the text and/or any optional images
    // default to left

    let Some(text) = item_text_or_cvar(dc, item) else {
        return;
    };
    if text.as_bytes().is_empty() {
        return;
    }

    Item_TextColor(dc, item, &mut color);
    Item_SetTextExtents(dc, item, &mut width, &mut height, &text);

    let (x, mut y, textscale, textStyle) = {
        let it = dc.sh().item(item);
        (it.textRect.x, it.textRect.y, it.textscale, it.textStyle)
    };
    let bytes = text.as_bytes();
    let mut start = 0usize;
    while let Some(rel) = bytes[start..].iter().position(|&c| c == b'\r') {
        let n = rel;
        // Found in the C: strncpy(buff, start, p-start+1) with no bound on
        // the 1024-byte buff; stop at the buffer.
        let line = CString::new(&bytes[start..start + n.min(1023)]).unwrap();
        dc.drawText(x, y, textscale, &color, &line, 0.0, 0, textStyle);
        y += height.wrapping_add(5) as f32;
        start += n + 1;
    }
    let rest = CString::new(&bytes[start..]).unwrap();
    dc.drawText(x, y, textscale, &color, &rest, 0.0, 0, textStyle);
}

pub fn Item_Text_Paint(dc: &mut dyn UiHost, item: ItemRef) {
    let mut height: c_int = 0;
    let mut width: c_int = 0;
    let mut color: vec4_t = [0.0; 4];

    let flags = dc.sh().item(item).window.flags;
    if flags & WINDOW_WRAPPED != 0 {
        Item_Text_Wrapped_Paint(dc, item);
        return;
    }
    if flags & WINDOW_AUTOWRAPPED != 0 {
        Item_Text_AutoWrapped_Paint(dc, item);
        return;
    }

    let Some(text) = item_text_or_cvar(dc, item) else {
        return;
    };

    // this needs to go here as it sets extents for cvar types as well
    Item_SetTextExtents(dc, item, &mut width, &mut height, &text);

    if text.as_bytes().is_empty() {
        return;
    }

    Item_TextColor(dc, item, &mut color);

    //FIXME: this is a fucking mess
    // (the C has the shadowed/outlined text drawing here commented out)

    let (x, y, scale, style) = {
        let it = dc.sh().item(item);
        (it.textRect.x, it.textRect.y, it.textscale, it.textStyle)
    };
    dc.drawText(x, y, scale, &color, &text, 0.0, 0, style);
}

//float			trap_Cvar_VariableValue( const char *var_name );
//void			trap_Cvar_VariableStringBuffer( const char *var_name, char *buffer, int bufsize );

pub fn Item_TextField_Paint(dc: &mut dyn UiHost, item: ItemRef) {
    let mut buff = [0 as c_char; 1024];
    let mut newColor: vec4_t = [0.0; 4];

    Item_Text_Paint(dc, item);

    buff[0] = 0;

    let cvar = dc.sh().item(item).cvar;
    if let Some(c) = cvar {
        let cvar = dc.sh().str(c).to_owned();
        dc.getCVarString(&cvar, &mut buff);
    }

    let it = dc.sh().item(item).clone();
    let focusColor = dc.sh().menu(item.menu()).focusColor;
    let edit = match it.typeData {
        TypeData::EditField(e) => e,
        _ => editFieldDef_t::default(),
    };

    if it.window.flags & WINDOW_HASFOCUS != 0 {
        let lowLight = lowlight(&focusColor);
        focus_pulse(dc, &focusColor, &lowLight, &mut newColor);
    } else {
        newColor = it.window.foreColor;
    }

    let offset: c_int = match it.text {
        Some(t) if !dc.sh().str(t).to_bytes().is_empty() => 8,
        _ => 0,
    };
    // the text from paintOffset on (the C's pointer arithmetic)
    let shown = match usize::try_from(edit.paintOffset).ok().and_then(|o| buff.get(o..)) {
        Some(s) => q3core::cstr_raw::cstr(s).to_owned(),
        None => CString::default(),
    };
    if it.window.flags & WINDOW_HASFOCUS != 0 && dc.sh().g_editingField != 0 {
        let cursor: c_char = if dc.getOverstrikeMode() != 0 { b'_' as c_char } else { b'|' as c_char };
        dc.drawTextWithCursor(
            it.textRect.x + it.textRect.w + offset as f32,
            it.textRect.y,
            it.textscale,
            &newColor,
            &shown,
            it.cursorPos.wrapping_sub(edit.paintOffset),
            cursor,
            edit.maxPaintChars,
            it.textStyle,
        );
    } else {
        dc.drawText(
            it.textRect.x + it.textRect.w + offset as f32,
            it.textRect.y,
            it.textscale,
            &newColor,
            &shown,
            0.0,
            edit.maxPaintChars,
            it.textStyle,
        );
    }
}

pub fn Item_YesNo_Paint(dc: &mut dyn UiHost, item: ItemRef) {
    let mut newColor: vec4_t = [0.0; 4];
    let focusColor = dc.sh().menu(item.menu()).focusColor;

    let cvar = dc.sh().item(item).cvar;
    let value: f32 = match cvar {
        Some(c) => {
            let cvar = dc.sh().str(c).to_owned();
            dc.getCVarValue(&cvar)
        }
        None => 0.0,
    };

    if dc.sh().item(item).window.flags & WINDOW_HASFOCUS != 0 {
        let lowLight = lowlight(&focusColor);
        focus_pulse(dc, &focusColor, &lowLight, &mut newColor);
    } else {
        newColor = dc.sh().item(item).window.foreColor;
    }

    let yesno = if value != 0.0 { c"Yes" } else { c"No" };
    if dc.sh().item(item).text.is_some() {
        Item_Text_Paint(dc, item);
        let it = dc.sh().item(item).clone();
        dc.drawText(it.textRect.x + it.textRect.w + 8.0, it.textRect.y, it.textscale, &newColor, yesno, 0.0, 0, it.textStyle);
    } else {
        let it = dc.sh().item(item).clone();
        dc.drawText(it.textRect.x, it.textRect.y, it.textscale, &newColor, yesno, 0.0, 0, it.textStyle);
    }
}

pub fn Item_Multi_Paint(dc: &mut dyn UiHost, item: ItemRef) {
    let mut newColor: vec4_t = [0.0; 4];
    let focusColor = dc.sh().menu(item.menu()).focusColor;

    if dc.sh().item(item).window.flags & WINDOW_HASFOCUS != 0 {
        let lowLight = lowlight(&focusColor);
        focus_pulse(dc, &focusColor, &lowLight, &mut newColor);
    } else {
        newColor = dc.sh().item(item).window.foreColor;
    }

    let setting = Item_Multi_Setting(dc, item);
    let text = match setting {
        Some(s) => dc.sh().str(s).to_owned(),
        None => CString::default(),
    };

    if dc.sh().item(item).text.is_some() {
        Item_Text_Paint(dc, item);
        let it = dc.sh().item(item).clone();
        dc.drawText(it.textRect.x + it.textRect.w + 8.0, it.textRect.y, it.textscale, &newColor, &text, 0.0, 0, it.textStyle);
    } else {
        let it = dc.sh().item(item).clone();
        dc.drawText(it.textRect.x, it.textRect.y, it.textscale, &newColor, &text, 0.0, 0, it.textStyle);
    }
}

#[derive(Copy, Clone)]
pub struct bind_t {
    command: &'static CStr,
    id: c_int,
    defaultbind1: c_int,
    defaultbind2: c_int,
    bind1: c_int,
    bind2: c_int,
}

// (configcvar_t is used only by the `#ifndef MISSIONPACK` g_configcvars)

const G_BINDINGS: [bind_t; 60] = [
    bind_t { command: c"+scores", id: K_TAB as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"+button2", id: K_ENTER as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"+speed", id: K_SHIFT as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"+forward", id: K_UPARROW as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"+back", id: K_DOWNARROW as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"+moveleft", id: b',' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"+moveright", id: b'.' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"+moveup", id: K_SPACE as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"+movedown", id: b'c' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"+left", id: K_LEFTARROW as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"+right", id: K_RIGHTARROW as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"+strafe", id: K_ALT as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"+lookup", id: K_PGDN as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"+lookdown", id: K_DEL as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"+mlook", id: b'/' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"centerview", id: K_END as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"+zoom", id: -1, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"weapon 1", id: b'1' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"weapon 2", id: b'2' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"weapon 3", id: b'3' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"weapon 4", id: b'4' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"weapon 5", id: b'5' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"weapon 6", id: b'6' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"weapon 7", id: b'7' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"weapon 8", id: b'8' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"weapon 9", id: b'9' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"weapon 10", id: b'0' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"weapon 11", id: -1, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"weapon 12", id: -1, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"weapon 13", id: -1, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"+attack", id: K_CTRL as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"weapprev", id: b'[' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"weapnext", id: b']' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"+button3", id: K_MOUSE3 as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"+button4", id: K_MOUSE4 as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"prevTeamMember", id: b'w' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"nextTeamMember", id: b'r' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"nextOrder", id: b't' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"confirmOrder", id: b'y' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"denyOrder", id: b'n' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"taskOffense", id: b'o' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"taskDefense", id: b'd' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"taskPatrol", id: b'p' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"taskCamp", id: b'c' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"taskFollow", id: b'f' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"taskRetrieve", id: b'v' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"taskEscort", id: b'e' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"taskOwnFlag", id: b'i' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"taskSuicide", id: b'k' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"tauntKillInsult", id: K_F1 as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"tauntPraise", id: K_F2 as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"tauntTaunt", id: K_F3 as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"tauntDeathInsult", id: K_F4 as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"tauntGauntlet", id: K_F5 as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"scoresUp", id: K_KP_PGUP as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"scoresDown", id: K_KP_PGDN as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    // bk001205 - this one below was:  '-1'
    bind_t { command: c"messagemode", id: -1, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"messagemode2", id: -1, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"messagemode3", id: -1, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c"messagemode4", id: -1, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
];

const g_bindCount: c_int = G_BINDINGS.len() as c_int;

/*
=================
Controls_GetKeyAssignment
=================
*/
fn Controls_GetKeyAssignment(dc: &mut dyn UiHost, command: &CStr, twokeys: &mut [c_int; 2]) {
    let mut count: usize;
    let mut b = [0 as c_char; 256];

    twokeys[1] = -1;
    twokeys[0] = -1;
    count = 0;

    for j in 0..256 {
        dc.getBindingBuf(j, &mut b);
        if b[0] == 0 {
            continue;
        }
        if Q_stricmp(&q3core::cstr_raw::cstr(&b), command) == 0 {
            twokeys[count] = j;
            count += 1;
            if count == 2 {
                break;
            }
        }
    }
}

/*
=================
Controls_GetConfig
=================
*/
pub fn Controls_GetConfig(dc: &mut dyn UiHost) {
    let mut twokeys: [c_int; 2] = [0; 2];

    // iterate each command, get its numeric binding
    for i in 0..g_bindCount as usize {
        let command = dc.sh().g_bindings[i].command;
        Controls_GetKeyAssignment(dc, command, &mut twokeys);

        dc.sh().g_bindings[i].bind1 = twokeys[0];
        dc.sh().g_bindings[i].bind2 = twokeys[1];
    }

    //s_controls.invertmouse.curvalue  = DC->getCVarValue( "m_pitch" ) < 0;
    //s_controls.smoothmouse.curvalue  = UI_ClampCvar( 0, 1, Controls_GetCvarValue( "m_filter" ) );
    //s_controls.alwaysrun.curvalue    = UI_ClampCvar( 0, 1, Controls_GetCvarValue( "cl_run" ) );
    //s_controls.autoswitch.curvalue   = UI_ClampCvar( 0, 1, Controls_GetCvarValue( "cg_autoswitch" ) );
    //s_controls.sensitivity.curvalue  = UI_ClampCvar( 2, 30, Controls_GetCvarValue( "sensitivity" ) );
    //s_controls.joyenable.curvalue    = UI_ClampCvar( 0, 1, Controls_GetCvarValue( "in_joystick" ) );
    //s_controls.joythreshold.curvalue = UI_ClampCvar( 0.05, 0.75, Controls_GetCvarValue( "joy_threshold" ) );
    //s_controls.freelook.curvalue     = UI_ClampCvar( 0, 1, Controls_GetCvarValue( "cl_freelook" ) );
}

/*
=================
Controls_SetConfig
=================
*/
pub fn Controls_SetConfig(dc: &mut dyn UiHost, _restart: qboolean) {
    // iterate each command, get its numeric binding
    for i in 0..g_bindCount as usize {
        let b = dc.sh().g_bindings[i];
        if b.bind1 != -1 {
            dc.setBinding(b.bind1, b.command);

            if b.bind2 != -1 {
                dc.setBinding(b.bind2, b.command);
            }
        }
    }

    // (the C sets the mouse/joystick cvars here, commented out)
    dc.executeText(EXEC_APPEND as c_int, c"in_restart\n");
    //trap_Cmd_ExecuteText( EXEC_APPEND, "in_restart\n" );
}

/*
=================
Controls_SetDefaults
=================
*/
#[allow(dead_code)] // the ui's (q3ui-mp); the missionpack cgame does not call it
pub fn Controls_SetDefaults(dc: &mut dyn UiHost) {
    // iterate each command, set its default binding
    for b in dc.sh().g_bindings.iter_mut() {
        b.bind1 = b.defaultbind1;
        b.bind2 = b.defaultbind2;
    }

    // (the C resets the mouse/joystick settings here, commented out)
}

pub fn BindingIDFromName(dc: &mut dyn UiHost, name: &CStr) -> c_int {
    for i in 0..g_bindCount {
        if Q_stricmp(name, dc.sh().g_bindings[i as usize].command) == 0 {
            return i;
        }
    }
    -1
}

pub fn BindingFromName(dc: &mut dyn UiHost, cvar: &CStr) {
    // iterate each command, set its default binding
    for i in 0..g_bindCount as usize {
        let b = dc.sh().g_bindings[i];
        if Q_stricmp(cvar, b.command) == 0 {
            let b1 = b.bind1;
            if b1 == -1 {
                break;
            }
            let mut name1 = [0 as c_char; 32];
            dc.keynumToStringBuf(b1, &mut name1);
            q3shared::q_shared::Q_strupr(&mut name1);
            dc.sh().g_nameBind1 = name1;

            let b2 = b.bind2;
            if b2 != -1 {
                let mut name2 = [0 as c_char; 32];
                dc.keynumToStringBuf(b2, &mut name2);
                q3shared::q_shared::Q_strupr(&mut name2);
                dc.sh().g_nameBind2 = name2;
                // Found in the C: strcat into the 32-byte g_nameBind1 with
                // no bound; Q_strcat appends what fits (31 bytes and the
                // terminator), which is strcat whenever the C stays in
                // bounds.
                Q_strcat(&mut dc.sh().g_nameBind1, c" or ");
                Q_strcat(&mut dc.sh().g_nameBind1, &q3core::cstr_raw::cstr(&name2));
            }
            return;
        }
    }
    Q_strncpyz(&mut dc.sh().g_nameBind1, c"???");
}

pub fn Item_Slider_Paint(dc: &mut dyn UiHost, item: ItemRef) {
    let mut newColor: vec4_t = [0.0; 4];
    let mut x: f32;
    let y: f32;
    let focusColor = dc.sh().menu(item.menu()).focusColor;

    let cvar = dc.sh().item(item).cvar;
    if let Some(c) = cvar {
        // (the C reads the value into an unused local)
        let cvar = dc.sh().str(c).to_owned();
        dc.getCVarValue(&cvar);
    }

    if dc.sh().item(item).window.flags & WINDOW_HASFOCUS != 0 {
        let lowLight = lowlight(&focusColor);
        focus_pulse(dc, &focusColor, &lowLight, &mut newColor);
    } else {
        newColor = dc.sh().item(item).window.foreColor;
    }

    y = dc.sh().item(item).window.rect.y;
    if dc.sh().item(item).text.is_some() {
        Item_Text_Paint(dc, item);
        let it = dc.sh().item(item);
        x = it.textRect.x + it.textRect.w + 8.0;
    } else {
        x = dc.sh().item(item).window.rect.x;
    }
    dc.setColor(Some(&newColor));
    let sliderBar = dc.sh().DC.Assets.sliderBar;
    dc.drawHandlePic(x, y, SLIDER_WIDTH as f32, SLIDER_HEIGHT as f32, sliderBar);

    x = Item_Slider_ThumbPosition(dc, item);
    let sliderThumb = dc.sh().DC.Assets.sliderThumb;
    dc.drawHandlePic(x - (SLIDER_THUMB_WIDTH / 2.0), y - 2.0, SLIDER_THUMB_WIDTH as f32, SLIDER_THUMB_HEIGHT as f32, sliderThumb);
}

pub fn Item_Bind_Paint(dc: &mut dyn UiHost, item: ItemRef) {
    let mut newColor: vec4_t = [0.0; 4];
    let lowLight: vec4_t;
    let mut maxChars: c_int = 0;
    let focusColor = dc.sh().menu(item.menu()).focusColor;
    if let TypeData::EditField(e) = dc.sh().item(item).typeData {
        maxChars = e.maxPaintChars;
    }

    let cvar = dc.sh().item(item).cvar;
    let value: f32 = match cvar {
        Some(c) => {
            let cvar = dc.sh().str(c).to_owned();
            dc.getCVarValue(&cvar)
        }
        None => 0.0,
    };

    if dc.sh().item(item).window.flags & WINDOW_HASFOCUS != 0 {
        if dc.sh().g_bindItem == Some(item) {
            lowLight = [0.8f32 * 1.0f32, 0.8f32 * 0.0f32, 0.8f32 * 0.0f32, 0.8f32 * 1.0f32];
        } else {
            lowLight = lowlight(&focusColor);
        }
        focus_pulse(dc, &focusColor, &lowLight, &mut newColor);
    } else {
        newColor = dc.sh().item(item).window.foreColor;
    }

    if dc.sh().item(item).text.is_some() {
        Item_Text_Paint(dc, item);
        let cvar = match cvar {
            Some(c) => dc.sh().str(c).to_owned(),
            None => CString::default(),
        };
        BindingFromName(dc, &cvar);
        let name = q3core::cstr_raw::cstr(&dc.sh().g_nameBind1).to_owned();
        let it = dc.sh().item(item).clone();
        dc.drawText(it.textRect.x + it.textRect.w + 8.0, it.textRect.y, it.textscale, &newColor, &name, 0.0, maxChars, it.textStyle);
    } else {
        let it = dc.sh().item(item).clone();
        dc.drawText(it.textRect.x, it.textRect.y, it.textscale, &newColor, c"FIXME", 0.0, maxChars, it.textStyle);
    }
    let _ = value;
}

#[allow(dead_code)] // the ui's (q3ui-mp); the missionpack cgame does not call it
pub fn Display_KeyBindPending(dc: &mut dyn UiHost) -> qboolean {
    dc.sh().g_waitingForKey
}

pub fn Item_Bind_HandleKey(dc: &mut dyn UiHost, item: ItemRef, key: c_int, down: qboolean) -> qboolean {
    let id: c_int;

    let cvar = match dc.sh().item(item).cvar {
        Some(c) => dc.sh().str(c).to_owned(),
        None => CString::default(),
    };
    let rect = dc.sh().item(item).window.rect;
    let (cx, cy) = (dc.sh().DC.cursorx as f32, dc.sh().DC.cursory as f32);

    if Rect_ContainsPoint(&rect, cx, cy) != 0 && dc.sh().g_waitingForKey == 0 {
        if down != 0 && (key == K_MOUSE1 as c_int || key == K_ENTER as c_int) {
            dc.sh().g_waitingForKey = qtrue;
            dc.sh().g_bindItem = Some(item);
        }
        return qtrue;
    } else {
        if dc.sh().g_waitingForKey == 0 || dc.sh().g_bindItem.is_none() {
            return qtrue;
        }

        if key & K_CHAR_FLAG != 0 {
            return qtrue;
        }

        match key as keyNum_t {
            K_ESCAPE => {
                dc.sh().g_waitingForKey = qfalse;
                return qtrue;
            }

            K_BACKSPACE => {
                let id = BindingIDFromName(dc, &cvar);
                if id != -1 {
                    dc.sh().g_bindings[id as usize].bind1 = -1;
                    dc.sh().g_bindings[id as usize].bind2 = -1;
                }
                Controls_SetConfig(dc, qtrue);
                dc.sh().g_waitingForKey = qfalse;
                dc.sh().g_bindItem = None;
                return qtrue;
            }

            0x60 /* '`' */ => {
                return qtrue;
            }
            _ => {}
        }
    }

    if key != -1 {
        for b in dc.sh().g_bindings.iter_mut() {
            if b.bind2 == key {
                b.bind2 = -1;
            }

            if b.bind1 == key {
                b.bind1 = b.bind2;
                b.bind2 = -1;
            }
        }
    }

    id = BindingIDFromName(dc, &cvar);

    if id != -1 {
        let id = id as usize;
        let b = dc.sh().g_bindings[id];
        if key == -1 {
            if b.bind1 != -1 {
                dc.setBinding(b.bind1, c"");
                dc.sh().g_bindings[id].bind1 = -1;
            }
            if b.bind2 != -1 {
                dc.setBinding(b.bind2, c"");
                dc.sh().g_bindings[id].bind2 = -1;
            }
        } else if b.bind1 == -1 {
            dc.sh().g_bindings[id].bind1 = key;
        } else if b.bind1 != key && b.bind2 == -1 {
            dc.sh().g_bindings[id].bind2 = key;
        } else {
            dc.setBinding(b.bind1, c"");
            dc.setBinding(b.bind2, c"");
            dc.sh().g_bindings[id].bind1 = key;
            dc.sh().g_bindings[id].bind2 = -1;
        }
    }

    Controls_SetConfig(dc, qtrue);
    dc.sh().g_waitingForKey = qfalse;

    qtrue
}

pub fn AdjustFrom640(dc: &mut dyn UiHost, x: &mut f32, y: &mut f32, w: &mut f32, h: &mut f32) {
    let d = &dc.sh().DC;
    //*x = *x * DC->scale + DC->bias;
    *x *= d.xscale;
    *y *= d.yscale;
    *w *= d.xscale;
    *h *= d.yscale;
}

pub fn Item_Model_Paint(dc: &mut dyn UiHost, item: ItemRef) {
    let mut x: f32;
    let mut y: f32;
    let mut w: f32;
    let mut h: f32;
    let mut refdef: refdef_t;
    let mut ent: refEntity_t;
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];
    let mut origin: vec3_t = [0.0; 3];
    let angles: vec3_t;
    let it = dc.sh().item(item).clone();
    let mut model = match it.typeData {
        TypeData::Model(m) => m,
        _ => return,
    };

    // setup the refdef
    refdef = refdef_t::default();
    refdef.rdflags = RDF_NOWORLDMODEL;
    q3shared::q_math::AxisClear(&mut refdef.viewaxis);
    x = it.window.rect.x + 1.0;
    y = it.window.rect.y + 1.0;
    w = it.window.rect.w - 2.0;
    h = it.window.rect.h - 2.0;

    AdjustFrom640(dc, &mut x, &mut y, &mut w, &mut h);

    refdef.x = q3shared::c_ftoi(x);
    refdef.y = q3shared::c_ftoi(y);
    refdef.width = q3shared::c_ftoi(w);
    refdef.height = q3shared::c_ftoi(h);

    dc.modelBounds(it.asset, &mut mins, &mut maxs);

    origin[2] = -0.5 * (mins[2] + maxs[2]);
    origin[1] = 0.5 * (mins[1] + maxs[1]);

    // calculate distance so the model nearly fills the box
    {
        let len: f32 = 0.5 * (maxs[2] - mins[2]);
        origin[0] = len / 0.268; // len / tan( fov/2 )
        //origin[0] = len / tan(w/2);
    }
    refdef.fov_x = if model.fov_x != 0.0 { model.fov_x } else { w };
    refdef.fov_y = if model.fov_y != 0.0 { model.fov_y } else { h };

    //refdef.fov_x = (int)((float)refdef.width / 640.0f * 90.0f);
    //xx = refdef.width / tan( refdef.fov_x / 360 * M_PI );
    //refdef.fov_y = atan2( refdef.height, xx );
    //refdef.fov_y *= ( 360 / M_PI );

    dc.clearScene();

    let realTime = dc.sh().DC.realTime;
    refdef.time = realTime;

    // add the model

    ent = refEntity_t::default();

    //adjust = 5.0 * sin( (float)uis.realtime / 500 );
    //adjust = 360 % (int)((float)uis.realtime / 1000);
    //VectorSet( angles, 0, 0, 1 );

    // use item storage to track
    if model.rotationSpeed != 0 {
        if realTime > it.window.nextTime {
            let s = dc.sh();
            let i = s.item_mut(item);
            i.window.nextTime = realTime.wrapping_add(model.rotationSpeed);
            model.angle = model.angle.wrapping_add(1) % 360;
            i.typeData = TypeData::Model(model);
        }
    }
    angles = [0.0, model.angle as f32, 0.0];
    q3shared::q_math::AnglesToAxis(&angles, &mut ent.axis);

    ent.hModel = it.asset;
    ent.origin = origin;
    ent.lightingOrigin = origin;
    ent.renderfx = RF_LIGHTING_ORIGIN | RF_NOSHADOW;
    ent.oldorigin = ent.origin;

    dc.addRefEntityToScene(&ent);
    dc.renderScene(&refdef);
}

pub fn Item_ListBox_Paint(dc: &mut dyn UiHost, item: ItemRef) {
    let mut x: f32;
    let mut y: f32;
    let mut size: f32;
    let count: f32;
    let mut i: f32;
    let mut thumb: f32;
    let mut image: qhandle_t;
    // Found in the C: optionalImage is read after feederItemText, which
    // need not write it; start it at -1 (no image).
    let mut optionalImage: qhandle_t = -1;
    let it = dc.sh().item(item).clone();
    let mut lb = match it.typeData {
        TypeData::ListBox(l) => l,
        _ => return,
    };
    let assets = dc.sh().DC.Assets;

    // the listbox is horizontal or vertical and has a fixed size scroll bar going either direction
    // elements are enumerated from the DC and either text or image handles are acquired from the DC as well
    // textscale is used to size the text, textalignx and textaligny are used to size image elements
    // there is no clipping available so only the last completely visible item is painted
    count = dc.feederCount(it.special) as f32;
    // default is vertical if horizontal flag is not here
    if it.window.flags & WINDOW_HORIZONTAL != 0 {
        // draw scrollbar in bottom of the window
        // bar
        x = it.window.rect.x + 1.0;
        y = (it.window.rect.y + it.window.rect.h) - SCROLLBAR_SIZE - 1.0;
        dc.drawHandlePic(x, y, SCROLLBAR_SIZE, SCROLLBAR_SIZE, assets.scrollBarArrowLeft);
        x = x + (SCROLLBAR_SIZE - 1.0);
        size = it.window.rect.w - (SCROLLBAR_SIZE * 2.0);
        dc.drawHandlePic(x, y, size + 1.0, SCROLLBAR_SIZE, assets.scrollBar);
        x += size - 1.0;
        dc.drawHandlePic(x, y, SCROLLBAR_SIZE, SCROLLBAR_SIZE, assets.scrollBarArrowRight);
        // thumb
        thumb = Item_ListBox_ThumbDrawPosition(dc, item) as f32; //Item_ListBox_ThumbPosition(item);
        if thumb > x - SCROLLBAR_SIZE - 1.0 {
            thumb = x - SCROLLBAR_SIZE - 1.0;
        }
        dc.drawHandlePic(thumb, y, SCROLLBAR_SIZE, SCROLLBAR_SIZE, assets.scrollBarThumb);
        //
        lb.endPos = lb.startPos;
        size = it.window.rect.w - 2.0;
        // items
        // size contains max available space
        if lb.elementStyle == LISTBOX_IMAGE {
            // fit = 0;
            x = it.window.rect.x + 1.0;
            y = it.window.rect.y + 1.0;
            i = lb.startPos as f32;
            while i < count {
                // always draw at least one
                // which may overdraw the box if it is too small for the element
                image = dc.feederItemImage(it.special, q3shared::c_ftoi(i));
                if image != 0 {
                    dc.drawHandlePic(x + 1.0, y + 1.0, lb.elementWidth - 2.0, lb.elementHeight - 2.0, image);
                }

                if i == it.cursorPos as f32 {
                    dc.drawRect(x, y, lb.elementWidth - 1.0, lb.elementHeight - 1.0, it.window.borderSize, &it.window.borderColor);
                }

                size -= lb.elementWidth;
                if size < lb.elementWidth {
                    lb.drawPadding = q3shared::c_ftoi(size); //listPtr->elementWidth - size;
                    break;
                }
                x += lb.elementWidth;
                lb.endPos = lb.endPos.wrapping_add(1);
                // fit++;
                i += 1.0;
            }
        } else {
            //
        }
    } else {
        // draw scrollbar to right side of the window
        x = (it.window.rect.x + it.window.rect.w) - SCROLLBAR_SIZE - 1.0;
        y = it.window.rect.y + 1.0;
        dc.drawHandlePic(x, y, SCROLLBAR_SIZE, SCROLLBAR_SIZE, assets.scrollBarArrowUp);
        y = y + (SCROLLBAR_SIZE - 1.0);

        lb.endPos = lb.startPos;
        size = it.window.rect.h - (SCROLLBAR_SIZE * 2.0);
        dc.drawHandlePic(x, y, SCROLLBAR_SIZE, size + 1.0, assets.scrollBar);
        y += size - 1.0;
        dc.drawHandlePic(x, y, SCROLLBAR_SIZE, SCROLLBAR_SIZE, assets.scrollBarArrowDown);
        // thumb
        thumb = Item_ListBox_ThumbDrawPosition(dc, item) as f32; //Item_ListBox_ThumbPosition(item);
        if thumb > y - SCROLLBAR_SIZE - 1.0 {
            thumb = y - SCROLLBAR_SIZE - 1.0;
        }
        dc.drawHandlePic(x, thumb, SCROLLBAR_SIZE, SCROLLBAR_SIZE, assets.scrollBarThumb);

        // adjust size for item painting
        size = it.window.rect.h - 2.0;
        if lb.elementStyle == LISTBOX_IMAGE {
            // fit = 0;
            x = it.window.rect.x + 1.0;
            y = it.window.rect.y + 1.0;
            i = lb.startPos as f32;
            while i < count {
                // always draw at least one
                // which may overdraw the box if it is too small for the element
                image = dc.feederItemImage(it.special, q3shared::c_ftoi(i));
                if image != 0 {
                    dc.drawHandlePic(x + 1.0, y + 1.0, lb.elementWidth - 2.0, lb.elementHeight - 2.0, image);
                }

                if i == it.cursorPos as f32 {
                    dc.drawRect(x, y, lb.elementWidth - 1.0, lb.elementHeight - 1.0, it.window.borderSize, &it.window.borderColor);
                }

                lb.endPos = lb.endPos.wrapping_add(1);
                size -= lb.elementWidth;
                if size < lb.elementHeight {
                    lb.drawPadding = q3shared::c_ftoi(lb.elementHeight - size);
                    break;
                }
                y += lb.elementHeight;
                // fit++;
                i += 1.0;
            }
        } else {
            x = it.window.rect.x + 1.0;
            y = it.window.rect.y + 1.0;
            i = lb.startPos as f32;
            while i < count {
                // always draw at least one
                // which may overdraw the box if it is too small for the element

                if lb.numColumns > 0 {
                    let mut j: c_int = 0;
                    while j < lb.numColumns {
                        let col = lb.columnInfo[j as usize];
                        let text = dc.feederItemText(it.special, q3shared::c_ftoi(i), j, &mut optionalImage);
                        if optionalImage >= 0 {
                            dc.drawHandlePic(
                                x + 4.0 + col.pos as f32,
                                y - 1.0 + lb.elementHeight / 2.0,
                                col.width as f32,
                                col.width as f32,
                                optionalImage,
                            );
                        } else {
                            dc.drawText(
                                x + 4.0 + col.pos as f32,
                                y + lb.elementHeight,
                                it.textscale,
                                &it.window.foreColor,
                                &text,
                                0.0,
                                col.maxChars,
                                it.textStyle,
                            );
                        }
                        j += 1;
                    }
                } else {
                    let text = dc.feederItemText(it.special, q3shared::c_ftoi(i), 0, &mut optionalImage);
                    if optionalImage >= 0 {
                        //DC->drawHandlePic(x + 4 + listPtr->elementHeight, y, listPtr->columnInfo[j].width, listPtr->columnInfo[j].width, optionalImage);
                    } else {
                        dc.drawText(x + 4.0, y + lb.elementHeight, it.textscale, &it.window.foreColor, &text, 0.0, 0, it.textStyle);
                    }
                }

                if i == it.cursorPos as f32 {
                    dc.fillRect(x + 2.0, y + 2.0, it.window.rect.w - SCROLLBAR_SIZE - 4.0, lb.elementHeight, &it.window.outlineColor);
                }

                size -= lb.elementHeight;
                if size < lb.elementHeight {
                    lb.drawPadding = q3shared::c_ftoi(lb.elementHeight - size);
                    break;
                }
                lb.endPos = lb.endPos.wrapping_add(1);
                y += lb.elementHeight;
                // fit++;
                i += 1.0;
            }
        }
    }

    // the fields the painting sets
    if let TypeData::ListBox(l) = &mut dc.sh().item_mut(item).typeData {
        l.endPos = lb.endPos;
        l.drawPadding = lb.drawPadding;
    }
}

pub fn Item_OwnerDraw_Paint(dc: &mut dyn UiHost, item: ItemRef) {
    let lowLight: vec4_t;
    let parent = dc.sh().menu(item.menu());
    let (fadeClamp, fadeCycle, fadeAmount, focusColor, disableColor) =
        (parent.fadeClamp, parent.fadeCycle, parent.fadeAmount, parent.focusColor, parent.disableColor);

    let realTime = dc.sh().DC.realTime;
    {
        let w = &mut dc.sh().item_mut(item).window;
        Fade(realTime, &mut w.flags, &mut w.foreColor[3], fadeClamp, &mut w.nextTime, fadeCycle, qtrue, fadeAmount);
    }
    let it = dc.sh().item(item).clone();
    let mut color: vec4_t = it.window.foreColor;
    if it.numColors > 0 {
        // if the value is within one of the ranges then set color to that, otherwise leave at default
        let f = dc.getValue(it.window.ownerDraw);
        let mut i: c_int = 0;
        while i < it.numColors {
            let Some(range) = it.colorRanges.get(i as usize) else {
                break;
            };
            if f >= range.low && f <= range.high {
                color = range.color;
                break;
            }
            i += 1;
        }
    }

    if it.window.flags & WINDOW_HASFOCUS != 0 {
        lowLight = lowlight(&focusColor);
        focus_pulse(dc, &focusColor, &lowLight, &mut color);
    } else if it.textStyle == ITEM_TEXTSTYLE_BLINK && (realTime / BLINK_DIVISOR) & 1 == 0 {
        lowLight = lowlight(&it.window.foreColor);
        focus_pulse(dc, &it.window.foreColor, &lowLight, &mut color);
    }

    if it.cvarFlags & (CVAR_ENABLE | CVAR_DISABLE) != 0 && Item_EnableShowViaCvar(dc, item, CVAR_ENABLE) == 0 {
        color = disableColor; // bk001207 - FIXME: Com_Memcpy
    }

    if let Some(t) = it.text {
        Item_Text_Paint(dc, item);
        let it = dc.sh().item(item).clone();
        // (the text is read after Item_Text_Paint, as the C does)
        let nonEmpty = !dc.sh().str(t).to_bytes().is_empty();
        if nonEmpty {
            // +8 is an offset kludge to properly align owner draw items that have text combined with them
            dc.ownerDrawItem(
                it.textRect.x + it.textRect.w + 8.0,
                it.window.rect.y,
                it.window.rect.w,
                it.window.rect.h,
                0.0,
                it.textaligny,
                it.window.ownerDraw,
                it.window.ownerDrawFlags,
                it.alignment,
                it.special,
                it.textscale,
                &color,
                it.window.background,
                it.textStyle,
            );
        } else {
            dc.ownerDrawItem(
                it.textRect.x + it.textRect.w,
                it.window.rect.y,
                it.window.rect.w,
                it.window.rect.h,
                0.0,
                it.textaligny,
                it.window.ownerDraw,
                it.window.ownerDrawFlags,
                it.alignment,
                it.special,
                it.textscale,
                &color,
                it.window.background,
                it.textStyle,
            );
        }
    } else {
        dc.ownerDrawItem(
            it.window.rect.x,
            it.window.rect.y,
            it.window.rect.w,
            it.window.rect.h,
            it.textalignx,
            it.textaligny,
            it.window.ownerDraw,
            it.window.ownerDrawFlags,
            it.alignment,
            it.special,
            it.textscale,
            &color,
            it.window.background,
            it.textStyle,
        );
    }
}

/// One coordinate of an item's transition: `c` moves towards `e` by `step`,
/// never past it; 1 once it is there
fn transition_step(c: &mut f32, e: f32, step: f32) -> c_int {
    if *c == e {
        1
    } else if *c < e {
        *c += step;
        if *c > e {
            *c = e;
            1
        } else {
            0
        }
    } else {
        *c -= step;
        if *c < e {
            *c = e;
            1
        } else {
            0
        }
    }
}

pub fn Item_Paint(dc: &mut dyn UiHost, item: ItemRef) {
    let parent = item.menu();

    if dc.sh().item(item).window.flags & WINDOW_ORBITING != 0 {
        let realTime = dc.sh().DC.realTime;
        if realTime > dc.sh().item(item).window.nextTime {
            let rx: f32;
            let ry: f32;
            let a: f32;
            let c: f32;
            let s: f32;
            let w: f32;
            let h: f32;

            {
                let win = &mut dc.sh().item_mut(item).window;
                win.nextTime = realTime.wrapping_add(win.offsetTime);
                // translate
                w = win.rectClient.w / 2.0;
                h = win.rectClient.h / 2.0;
                rx = win.rectClient.x + w - win.rectEffects.x;
                ry = win.rectClient.y + h - win.rectEffects.y;
                a = (3.0 * q3shared::q_math::M_PI / 180.0) as f32; // folded
                c = cos(a);
                s = sin(a);
                win.rectClient.x = (rx * c - ry * s) + win.rectEffects.x - w;
                win.rectClient.y = (rx * s + ry * c) + win.rectEffects.y - h;
            }
            Item_UpdatePosition(dc, item);
        }
    }

    if dc.sh().item(item).window.flags & WINDOW_INTRANSITION != 0 {
        let realTime = dc.sh().DC.realTime;
        if realTime > dc.sh().item(item).window.nextTime {
            let mut done: c_int = 0;
            {
                let win = &mut dc.sh().item_mut(item).window;
                win.nextTime = realTime.wrapping_add(win.offsetTime);
                // transition the x,y
                done += transition_step(&mut win.rectClient.x, win.rectEffects.x, win.rectEffects2.x);
                done += transition_step(&mut win.rectClient.y, win.rectEffects.y, win.rectEffects2.y);
                done += transition_step(&mut win.rectClient.w, win.rectEffects.w, win.rectEffects2.w);
                done += transition_step(&mut win.rectClient.h, win.rectEffects.h, win.rectEffects2.h);
            }

            Item_UpdatePosition(dc, item);

            if done == 4 {
                dc.sh().item_mut(item).window.flags &= !WINDOW_INTRANSITION;
            }
        }
    }

    let ownerDrawFlags = dc.sh().item(item).window.ownerDrawFlags;
    if ownerDrawFlags != 0 {
        if dc.ownerDrawVisible(ownerDrawFlags) == 0 {
            dc.sh().item_mut(item).window.flags &= !WINDOW_VISIBLE;
        } else {
            dc.sh().item_mut(item).window.flags |= WINDOW_VISIBLE;
        }
    }

    if dc.sh().item(item).cvarFlags & (CVAR_SHOW | CVAR_HIDE) != 0 {
        if Item_EnableShowViaCvar(dc, item, CVAR_SHOW) == 0 {
            return;
        }
    }

    if dc.sh().item(item).window.flags & WINDOW_VISIBLE == 0 {
        return;
    }

    // paint the rect first..
    let (fadeAmount, fadeClamp, fadeCycle) = {
        let p = dc.sh().menu(parent);
        (p.fadeAmount, p.fadeClamp, p.fadeCycle)
    };
    Window_Paint(dc, WinRef::Item(item), fadeAmount, fadeClamp, fadeCycle as f32);

    if dc.sh().debugMode != 0 {
        let r = Item_CorrectedTextRect(dc, item);
        let color: vec4_t = [0.0, 1.0, 0.0, 1.0];
        dc.drawRect(r.x, r.y, r.w, r.h, 1.0, &color);
    }

    //DC->drawRect(item->window.rect.x, item->window.rect.y, item->window.rect.w, item->window.rect.h, 1, red);

    match dc.sh().item(item).type_ {
        ITEM_TYPE_OWNERDRAW => Item_OwnerDraw_Paint(dc, item),
        ITEM_TYPE_TEXT | ITEM_TYPE_BUTTON => Item_Text_Paint(dc, item),
        ITEM_TYPE_RADIOBUTTON => {}
        ITEM_TYPE_CHECKBOX => {}
        ITEM_TYPE_EDITFIELD | ITEM_TYPE_NUMERICFIELD => Item_TextField_Paint(dc, item),
        ITEM_TYPE_COMBO => {}
        ITEM_TYPE_LISTBOX => Item_ListBox_Paint(dc, item),
        //case ITEM_TYPE_IMAGE:
        //  Item_Image_Paint(item);
        //  break;
        ITEM_TYPE_MODEL => Item_Model_Paint(dc, item),
        ITEM_TYPE_YESNO => Item_YesNo_Paint(dc, item),
        ITEM_TYPE_MULTI => Item_Multi_Paint(dc, item),
        ITEM_TYPE_BIND => Item_Bind_Paint(dc, item),
        ITEM_TYPE_SLIDER => Item_Slider_Paint(dc, item),
        _ => {}
    }
}

pub fn Menu_Init(dc: &mut dyn UiHost, menu: MenuRef) {
    let s = dc.sh();
    let (amount, clamp, cycle) = (s.DC.Assets.fadeAmount, s.DC.Assets.fadeClamp, s.DC.Assets.fadeCycle);
    let m = s.menu_mut(menu);
    *m = menuDef_t::default();
    m.cursorItem = -1;
    m.fadeAmount = amount;
    m.fadeClamp = clamp;
    m.fadeCycle = cycle;
    Window_Init(&mut m.window);
}

pub fn Menu_GetFocused(dc: &mut dyn UiHost) -> Option<MenuRef> {
    let s = dc.sh();
    for i in 0..s.menuCount as usize {
        let m = &s.Menus[i];
        if m.window.flags & WINDOW_HASFOCUS != 0 && m.window.flags & WINDOW_VISIBLE != 0 {
            return Some(i);
        }
    }
    None
}

#[allow(dead_code)] // the missionpack cgame's; the ui (q3ui-mp) does not call it
pub fn Menu_ScrollFeeder(dc: &mut dyn UiHost, menu: MenuRef, feeder: c_int, down: qboolean) {
    let mut i: c_int = 0;
    while i < dc.sh().menu(menu).itemCount {
        let it = ItemRef::new(menu, i as usize);
        if dc.sh().item(it).special == feeder as f32 {
            Item_ListBox_HandleKey(dc, it, if down != 0 { K_DOWNARROW as c_int } else { K_UPARROW as c_int }, qtrue, qtrue);
            return;
        }
        i += 1;
    }
}

pub fn Menu_SetFeederSelection(dc: &mut dyn UiHost, mut menu: Option<MenuRef>, feeder: c_int, index: c_int, name: Option<&CStr>) {
    if menu.is_none() {
        match name {
            None => menu = Menu_GetFocused(dc),
            Some(name) => menu = Menus_FindByName(dc, name),
        }
    }

    if let Some(menu) = menu {
        let mut i: c_int = 0;
        while i < dc.sh().menu(menu).itemCount {
            let it = ItemRef::new(menu, i as usize);
            if dc.sh().item(it).special == feeder as f32 {
                if index == 0 {
                    if let TypeData::ListBox(l) = &mut dc.sh().item_mut(it).typeData {
                        l.cursorPos = 0;
                        l.startPos = 0;
                    }
                }
                dc.sh().item_mut(it).cursorPos = index;
                let (special, cursorPos) = {
                    let i = dc.sh().item(it);
                    (i.special, i.cursorPos)
                };
                dc.feederSelection(special, cursorPos);
                return;
            }
            i += 1;
        }
    }
}

#[allow(dead_code)] // the ui's (q3ui-mp); the missionpack cgame does not call it
pub fn Menus_AnyFullScreenVisible(dc: &mut dyn UiHost) -> qboolean {
    let s = dc.sh();
    for m in &s.Menus[..s.menuCount as usize] {
        if m.window.flags & WINDOW_VISIBLE != 0 && m.fullScreen != 0 {
            return qtrue;
        }
    }
    qfalse
}

pub fn Menus_ActivateByName(dc: &mut dyn UiHost, p: &CStr) -> Option<MenuRef> {
    let mut m: Option<MenuRef> = None;
    let mut i: c_int = 0;
    while i < dc.sh().menuCount {
        let name = dc.sh().Menus[i as usize].window.name;
        // (a menu with no name matches none)
        let same = match name {
            Some(n) => Q_stricmp(dc.sh().str(n), p) == 0,
            None => false,
        };
        if same {
            m = Some(i as usize);
            Menus_Activate(dc, i as usize);
        } else {
            dc.sh().Menus[i as usize].window.flags &= !WINDOW_HASFOCUS;
        }
        i += 1;
    }
    Display_CloseCinematics(dc);
    m
}

pub fn Item_Init(dc: &mut dyn UiHost, item: ItemRef) {
    let it = dc.sh().item_mut(item);
    *it = itemDef_t::default();
    it.textscale = 0.55f32;
    Window_Init(&mut it.window);
}

pub fn Menu_HandleMouseMove(dc: &mut dyn UiHost, menu: MenuRef, x: f32, y: f32) {
    let mut focusSet: qboolean = qfalse;

    if dc.sh().menu(menu).window.flags & (WINDOW_VISIBLE | WINDOW_FORCED) == 0 {
        return;
    }

    if dc.sh().itemCapture.is_some() {
        //Item_MouseMove(itemCapture, x, y);
        return;
    }

    if dc.sh().g_waitingForKey != 0 || dc.sh().g_editingField != 0 {
        return;
    }

    // FIXME: this is the whole issue of focus vs. mouse over..
    // need a better overall solution as i don't like going through everything twice
    for pass in 0..2 {
        let mut i: c_int = 0;
        while i < dc.sh().menu(menu).itemCount {
            let it = ItemRef::new(menu, i as usize);
            i += 1;
            // turn off focus each item
            // menu->items[i].window.flags &= ~WINDOW_HASFOCUS;

            let (flags, cvarFlags, rect) = {
                let d = dc.sh().item(it);
                (d.window.flags, d.cvarFlags, d.window.rect)
            };
            if flags & (WINDOW_VISIBLE | WINDOW_FORCED) == 0 {
                continue;
            }

            // items can be enabled and disabled based on cvars
            if cvarFlags & (CVAR_ENABLE | CVAR_DISABLE) != 0 && Item_EnableShowViaCvar(dc, it, CVAR_ENABLE) == 0 {
                continue;
            }

            if cvarFlags & (CVAR_SHOW | CVAR_HIDE) != 0 && Item_EnableShowViaCvar(dc, it, CVAR_SHOW) == 0 {
                continue;
            }

            if Rect_ContainsPoint(&rect, x, y) != 0 {
                if pass == 1 {
                    let overItem = it;
                    let d = dc.sh().item(overItem);
                    if d.type_ == ITEM_TYPE_TEXT && d.text.is_some() {
                        let r = Item_CorrectedTextRect(dc, overItem);
                        if Rect_ContainsPoint(&r, x, y) == 0 {
                            continue;
                        }
                    }
                    // if we are over an item
                    if IsVisible(dc.sh().item(overItem).window.flags) != 0 {
                        // different one
                        Item_MouseEnter(dc, overItem, x, y);
                        // Item_SetMouseOver(overItem, qtrue);

                        // if item is not a decoration see if it can take focus
                        if focusSet == 0 {
                            focusSet = Item_SetFocus(dc, overItem, x, y);
                        }
                    }
                }
            } else if flags & WINDOW_MOUSEOVER != 0 {
                Item_MouseLeave(dc, it);
                Item_SetMouseOver(dc, it, qfalse);
            }
        }
    }
}

pub fn Menu_Paint(dc: &mut dyn UiHost, menu: MenuRef, forcePaint: qboolean) {
    let m = dc.sh().menu(menu);
    if m.window.flags & WINDOW_VISIBLE == 0 && forcePaint == 0 {
        return;
    }

    let ownerDrawFlags = m.window.ownerDrawFlags;
    if ownerDrawFlags != 0 && dc.ownerDrawVisible(ownerDrawFlags) == 0 {
        return;
    }

    if forcePaint != 0 {
        dc.sh().menu_mut(menu).window.flags |= WINDOW_FORCED;
    }

    // draw the background if necessary
    let (fullScreen, background) = {
        let m = dc.sh().menu(menu);
        (m.fullScreen, m.window.background)
    };
    if fullScreen != 0 {
        // implies a background shader
        // FIXME: make sure we have a default shader if fullscreen is set with no background
        dc.drawHandlePic(0.0, 0.0, SCREEN_WIDTH as f32, SCREEN_HEIGHT as f32, background);
    } else if background != 0 {
        // this allows a background shader without being full screen
        //UI_DrawHandlePic(menu->window.rect.x, menu->window.rect.y, menu->window.rect.w, menu->window.rect.h, menu->backgroundShader);
    }

    // paint the background and or border
    let (fadeAmount, fadeClamp, fadeCycle) = {
        let m = dc.sh().menu(menu);
        (m.fadeAmount, m.fadeClamp, m.fadeCycle)
    };
    Window_Paint(dc, WinRef::Menu(menu), fadeAmount, fadeClamp, fadeCycle as f32);

    let mut i: c_int = 0;
    while i < dc.sh().menu(menu).itemCount {
        Item_Paint(dc, ItemRef::new(menu, i as usize));
        i += 1;
    }

    if dc.sh().debugMode != 0 {
        let color: vec4_t = [1.0, 0.0, 1.0, 1.0];
        let r = dc.sh().menu(menu).window.rect;
        dc.drawRect(r.x, r.y, r.w, r.h, 1.0, &color);
    }
}

/*
===============
Item_ValidateTypeData
===============
*/
pub fn Item_ValidateTypeData(dc: &mut dyn UiHost, item: ItemRef) {
    if !matches!(dc.sh().item(item).typeData, TypeData::None) {
        return;
    }

    // Found in the C: UI_Alloc returns NULL once the pool is used up and
    // the C then memsets (and writes maxPaintChars through) NULL; the port
    // skips those writes and leaves typeData None.
    let t = dc.sh().item(item).type_;
    let data = if t == ITEM_TYPE_LISTBOX {
        UI_Alloc(dc, 240 /* the C's sizeof(listBoxDef_t) */).then(|| TypeData::ListBox(listBoxDef_t::default()))
    } else if t == ITEM_TYPE_EDITFIELD
        || t == ITEM_TYPE_NUMERICFIELD
        || t == ITEM_TYPE_YESNO
        || t == ITEM_TYPE_BIND
        || t == ITEM_TYPE_SLIDER
        || t == ITEM_TYPE_TEXT
    {
        UI_Alloc(dc, 28 /* sizeof(editFieldDef_t) */).then(|| {
            let mut e = editFieldDef_t::default();
            if t == ITEM_TYPE_EDITFIELD && e.maxPaintChars == 0 {
                e.maxPaintChars = MAX_EDITFIELD;
            }
            TypeData::EditField(e)
        })
    } else if t == ITEM_TYPE_MULTI {
        UI_Alloc(dc, 648 /* sizeof(multiDef_t) */).then(|| TypeData::Multi(multiDef_t::default()))
    } else if t == ITEM_TYPE_MODEL {
        UI_Alloc(dc, 28 /* sizeof(modelDef_t) */).then(|| TypeData::Model(modelDef_t::default()))
    } else {
        None
    };
    if let Some(d) = data {
        dc.sh().item_mut(item).typeData = d;
    }
}

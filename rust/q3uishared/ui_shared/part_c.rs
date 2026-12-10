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
//   1024-byte buffer with strncpy(buff, start, p-start+1) and no bound: a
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

pub unsafe extern "C-unwind" fn Item_Text_Wrapped_Paint(item: *mut itemDef_t) {
    let mut text = [0 as c_char; 1024];
    let mut p: *const c_char;
    let mut start: *const c_char;
    let textPtr: *const c_char;
    let mut buff = [0 as c_char; 1024];
    let mut width: c_int = 0;
    let mut height: c_int = 0;
    let x: f32;
    let mut y: f32;
    let mut color: vec4_t = [0.0; 4];

    // now paint the text and/or any optional images
    // default to left

    if (*item).text.is_null() {
        if (*item).cvar.is_null() {
            return;
        } else {
            (*sh().DC).getCVarString.unwrap()((*item).cvar, text.as_mut_ptr(), core::mem::size_of::<[c_char; 1024]>() as c_int);
            textPtr = text.as_ptr();
        }
    } else {
        textPtr = (*item).text;
    }
    if *textPtr == 0 {
        return;
    }

    Item_TextColor(item, &mut color);
    Item_SetTextExtents(item, &mut width, &mut height, textPtr);

    x = (*item).textRect.x;
    y = (*item).textRect.y;
    start = textPtr;
    p = strchr(textPtr, b'\r' as c_int);
    while !p.is_null() && *p != 0 {
        let n = p.offset_from(start);
        // Found in the C: strncpy(buff, start, p-start+1) with no bound on
        // the 1024-byte buff; stop at the buffer.
        strncpy(buff.as_mut_ptr(), start, ((n + 1) as usize).min(1024));
        buff[(n as usize).min(1023)] = 0;
        (*sh().DC).drawText.unwrap()(x, y, (*item).textscale, color.as_mut_ptr(), buff.as_ptr(), 0.0, 0, (*item).textStyle);
        y += height.wrapping_add(5) as f32;
        start = start.offset(n + 1);
        p = strchr(p.add(1), b'\r' as c_int);
    }
    (*sh().DC).drawText.unwrap()(x, y, (*item).textscale, color.as_mut_ptr(), start, 0.0, 0, (*item).textStyle);
}

pub unsafe extern "C-unwind" fn Item_Text_Paint(item: *mut itemDef_t) {
    let mut text = [0 as c_char; 1024];
    let textPtr: *const c_char;
    let mut height: c_int = 0;
    let mut width: c_int = 0;
    let mut color: vec4_t = [0.0; 4];

    if (*item).window.flags & WINDOW_WRAPPED != 0 {
        Item_Text_Wrapped_Paint(item);
        return;
    }
    if (*item).window.flags & WINDOW_AUTOWRAPPED != 0 {
        Item_Text_AutoWrapped_Paint(item);
        return;
    }

    if (*item).text.is_null() {
        if (*item).cvar.is_null() {
            return;
        } else {
            (*sh().DC).getCVarString.unwrap()((*item).cvar, text.as_mut_ptr(), core::mem::size_of::<[c_char; 1024]>() as c_int);
            textPtr = text.as_ptr();
        }
    } else {
        textPtr = (*item).text;
    }

    // this needs to go here as it sets extents for cvar types as well
    Item_SetTextExtents(item, &mut width, &mut height, textPtr);

    if *textPtr == 0 {
        return;
    }

    Item_TextColor(item, &mut color);

    //FIXME: this is a fucking mess
    // (the C has the shadowed/outlined text drawing here commented out)

    (*sh().DC).drawText.unwrap()(
        (*item).textRect.x,
        (*item).textRect.y,
        (*item).textscale,
        color.as_mut_ptr(),
        textPtr,
        0.0,
        0,
        (*item).textStyle,
    );
}

//float			trap_Cvar_VariableValue( const char *var_name );
//void			trap_Cvar_VariableStringBuffer( const char *var_name, char *buffer, int bufsize );

pub unsafe extern "C-unwind" fn Item_TextField_Paint(item: *mut itemDef_t) {
    let mut buff = [0 as c_char; 1024];
    let mut newColor: vec4_t = [0.0; 4];
    let mut lowLight: vec4_t = [0.0; 4];
    let offset: c_int;
    let parent: *mut menuDef_t; // (the C also sets it here, to the same value)
    let editPtr = (*item).typeData as *mut editFieldDef_t;

    Item_Text_Paint(item);

    buff[0] = 0;

    if !(*item).cvar.is_null() {
        (*sh().DC).getCVarString.unwrap()((*item).cvar, buff.as_mut_ptr(), core::mem::size_of::<[c_char; 1024]>() as c_int);
    }

    parent = (*item).parent as *mut menuDef_t;

    if (*item).window.flags & WINDOW_HASFOCUS != 0 {
        lowLight[0] = (0.8 * (*parent).focusColor[0] as f64) as f32;
        lowLight[1] = (0.8 * (*parent).focusColor[1] as f64) as f32;
        lowLight[2] = (0.8 * (*parent).focusColor[2] as f64) as f32;
        lowLight[3] = (0.8 * (*parent).focusColor[3] as f64) as f32;
        LerpColor(
            (*parent).focusColor.as_mut_ptr(),
            lowLight.as_mut_ptr(),
            newColor.as_mut_ptr(),
            (0.5 + 0.5 * (((*sh().DC).realTime / PULSE_DIVISOR) as f64).sin()) as f32,
        );
    } else {
        newColor = (*item).window.foreColor;
    }

    offset = if !(*item).text.is_null() && *(*item).text != 0 { 8 } else { 0 };
    if (*item).window.flags & WINDOW_HASFOCUS != 0 && sh().g_editingField != 0 {
        let cursor: c_char = if (*sh().DC).getOverstrikeMode.unwrap()() != 0 { b'_' as c_char } else { b'|' as c_char };
        (*sh().DC).drawTextWithCursor.unwrap()(
            (*item).textRect.x + (*item).textRect.w + offset as f32,
            (*item).textRect.y,
            (*item).textscale,
            newColor.as_mut_ptr(),
            buff.as_ptr().offset((*editPtr).paintOffset as isize),
            (*item).cursorPos.wrapping_sub((*editPtr).paintOffset),
            cursor,
            (*editPtr).maxPaintChars,
            (*item).textStyle,
        );
    } else {
        (*sh().DC).drawText.unwrap()(
            (*item).textRect.x + (*item).textRect.w + offset as f32,
            (*item).textRect.y,
            (*item).textscale,
            newColor.as_mut_ptr(),
            buff.as_ptr().offset((*editPtr).paintOffset as isize),
            0.0,
            (*editPtr).maxPaintChars,
            (*item).textStyle,
        );
    }
}

pub unsafe extern "C-unwind" fn Item_YesNo_Paint(item: *mut itemDef_t) {
    let mut newColor: vec4_t = [0.0; 4];
    let mut lowLight: vec4_t = [0.0; 4];
    let value: f32;
    let parent = (*item).parent as *mut menuDef_t;

    value = if !(*item).cvar.is_null() { (*sh().DC).getCVarValue.unwrap()((*item).cvar) } else { 0.0 };

    if (*item).window.flags & WINDOW_HASFOCUS != 0 {
        lowLight[0] = (0.8 * (*parent).focusColor[0] as f64) as f32;
        lowLight[1] = (0.8 * (*parent).focusColor[1] as f64) as f32;
        lowLight[2] = (0.8 * (*parent).focusColor[2] as f64) as f32;
        lowLight[3] = (0.8 * (*parent).focusColor[3] as f64) as f32;
        LerpColor(
            (*parent).focusColor.as_mut_ptr(),
            lowLight.as_mut_ptr(),
            newColor.as_mut_ptr(),
            (0.5 + 0.5 * (((*sh().DC).realTime / PULSE_DIVISOR) as f64).sin()) as f32,
        );
    } else {
        newColor = (*item).window.foreColor;
    }

    let yesno = if value != 0.0 { c!("Yes") } else { c!("No") };
    if !(*item).text.is_null() {
        Item_Text_Paint(item);
        (*sh().DC).drawText.unwrap()(
            (*item).textRect.x + (*item).textRect.w + 8.0,
            (*item).textRect.y,
            (*item).textscale,
            newColor.as_mut_ptr(),
            yesno,
            0.0,
            0,
            (*item).textStyle,
        );
    } else {
        (*sh().DC).drawText.unwrap()((*item).textRect.x, (*item).textRect.y, (*item).textscale, newColor.as_mut_ptr(), yesno, 0.0, 0, (*item).textStyle);
    }
}

pub unsafe extern "C-unwind" fn Item_Multi_Paint(item: *mut itemDef_t) {
    let mut newColor: vec4_t = [0.0; 4];
    let mut lowLight: vec4_t = [0.0; 4];
    let text: *const c_char;
    let parent = (*item).parent as *mut menuDef_t;

    if (*item).window.flags & WINDOW_HASFOCUS != 0 {
        lowLight[0] = (0.8 * (*parent).focusColor[0] as f64) as f32;
        lowLight[1] = (0.8 * (*parent).focusColor[1] as f64) as f32;
        lowLight[2] = (0.8 * (*parent).focusColor[2] as f64) as f32;
        lowLight[3] = (0.8 * (*parent).focusColor[3] as f64) as f32;
        LerpColor(
            (*parent).focusColor.as_mut_ptr(),
            lowLight.as_mut_ptr(),
            newColor.as_mut_ptr(),
            (0.5 + 0.5 * (((*sh().DC).realTime / PULSE_DIVISOR) as f64).sin()) as f32,
        );
    } else {
        newColor = (*item).window.foreColor;
    }

    text = Item_Multi_Setting(item);

    if !(*item).text.is_null() {
        Item_Text_Paint(item);
        (*sh().DC).drawText.unwrap()(
            (*item).textRect.x + (*item).textRect.w + 8.0,
            (*item).textRect.y,
            (*item).textscale,
            newColor.as_mut_ptr(),
            text,
            0.0,
            0,
            (*item).textStyle,
        );
    } else {
        (*sh().DC).drawText.unwrap()((*item).textRect.x, (*item).textRect.y, (*item).textscale, newColor.as_mut_ptr(), text, 0.0, 0, (*item).textStyle);
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
#[allow(non_camel_case_types)]
struct bind_t {
    command: *mut c_char,
    id: c_int,
    defaultbind1: c_int,
    defaultbind2: c_int,
    bind1: c_int,
    bind2: c_int,
}

// (configcvar_t is used only by the `#ifndef MISSIONPACK` g_configcvars)

const G_BINDINGS: [bind_t; 60] = [
    bind_t { command: c!("+scores") as *mut c_char, id: K_TAB as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("+button2") as *mut c_char, id: K_ENTER as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("+speed") as *mut c_char, id: K_SHIFT as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("+forward") as *mut c_char, id: K_UPARROW as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("+back") as *mut c_char, id: K_DOWNARROW as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("+moveleft") as *mut c_char, id: b',' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("+moveright") as *mut c_char, id: b'.' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("+moveup") as *mut c_char, id: K_SPACE as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("+movedown") as *mut c_char, id: b'c' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("+left") as *mut c_char, id: K_LEFTARROW as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("+right") as *mut c_char, id: K_RIGHTARROW as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("+strafe") as *mut c_char, id: K_ALT as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("+lookup") as *mut c_char, id: K_PGDN as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("+lookdown") as *mut c_char, id: K_DEL as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("+mlook") as *mut c_char, id: b'/' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("centerview") as *mut c_char, id: K_END as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("+zoom") as *mut c_char, id: -1, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("weapon 1") as *mut c_char, id: b'1' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("weapon 2") as *mut c_char, id: b'2' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("weapon 3") as *mut c_char, id: b'3' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("weapon 4") as *mut c_char, id: b'4' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("weapon 5") as *mut c_char, id: b'5' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("weapon 6") as *mut c_char, id: b'6' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("weapon 7") as *mut c_char, id: b'7' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("weapon 8") as *mut c_char, id: b'8' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("weapon 9") as *mut c_char, id: b'9' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("weapon 10") as *mut c_char, id: b'0' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("weapon 11") as *mut c_char, id: -1, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("weapon 12") as *mut c_char, id: -1, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("weapon 13") as *mut c_char, id: -1, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("+attack") as *mut c_char, id: K_CTRL as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("weapprev") as *mut c_char, id: b'[' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("weapnext") as *mut c_char, id: b']' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("+button3") as *mut c_char, id: K_MOUSE3 as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("+button4") as *mut c_char, id: K_MOUSE4 as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("prevTeamMember") as *mut c_char, id: b'w' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("nextTeamMember") as *mut c_char, id: b'r' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("nextOrder") as *mut c_char, id: b't' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("confirmOrder") as *mut c_char, id: b'y' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("denyOrder") as *mut c_char, id: b'n' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("taskOffense") as *mut c_char, id: b'o' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("taskDefense") as *mut c_char, id: b'd' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("taskPatrol") as *mut c_char, id: b'p' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("taskCamp") as *mut c_char, id: b'c' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("taskFollow") as *mut c_char, id: b'f' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("taskRetrieve") as *mut c_char, id: b'v' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("taskEscort") as *mut c_char, id: b'e' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("taskOwnFlag") as *mut c_char, id: b'i' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("taskSuicide") as *mut c_char, id: b'k' as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("tauntKillInsult") as *mut c_char, id: K_F1 as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("tauntPraise") as *mut c_char, id: K_F2 as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("tauntTaunt") as *mut c_char, id: K_F3 as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("tauntDeathInsult") as *mut c_char, id: K_F4 as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("tauntGauntlet") as *mut c_char, id: K_F5 as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("scoresUp") as *mut c_char, id: K_KP_PGUP as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("scoresDown") as *mut c_char, id: K_KP_PGDN as c_int, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    // bk001205 - this one below was:  '-1'
    bind_t { command: c!("messagemode") as *mut c_char, id: -1, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("messagemode2") as *mut c_char, id: -1, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("messagemode3") as *mut c_char, id: -1, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
    bind_t { command: c!("messagemode4") as *mut c_char, id: -1, defaultbind1: -1, defaultbind2: -1, bind1: -1, bind2: 0 },
];

#[used]
static g_bindCount: c_int = (core::mem::size_of::<[bind_t; 60]>() / core::mem::size_of::<bind_t>()) as c_int;

/// g_bindings[i] by raw pointer.
#[inline]
unsafe fn g_binding(i: c_int) -> *mut bind_t {
    sh().g_bindings.as_mut_ptr().offset(i as isize)
}

/*
=================
Controls_GetKeyAssignment
=================
*/
unsafe fn Controls_GetKeyAssignment(command: *mut c_char, twokeys: *mut c_int) {
    let mut count: c_int;
    let mut b = [0 as c_char; 256];

    *twokeys.add(1) = -1;
    *twokeys = -1;
    count = 0;

    for j in 0..256 {
        (*sh().DC).getBindingBuf.unwrap()(j, b.as_mut_ptr(), 256);
        if b[0] == 0 {
            continue;
        }
        if Q_stricmp(b.as_ptr(), command) == 0 {
            *twokeys.offset(count as isize) = j;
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
pub unsafe extern "C-unwind" fn Controls_GetConfig() {
    let mut twokeys: [c_int; 2] = [0; 2];

    // iterate each command, get its numeric binding
    for i in 0..g_bindCount {
        Controls_GetKeyAssignment((*g_binding(i)).command, twokeys.as_mut_ptr());

        (*g_binding(i)).bind1 = twokeys[0];
        (*g_binding(i)).bind2 = twokeys[1];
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
pub unsafe extern "C-unwind" fn Controls_SetConfig(_restart: qboolean) {
    // iterate each command, get its numeric binding
    for i in 0..g_bindCount {
        let b = g_binding(i);
        if (*b).bind1 != -1 {
            (*sh().DC).setBinding.unwrap()((*b).bind1, (*b).command);

            if (*b).bind2 != -1 {
                (*sh().DC).setBinding.unwrap()((*b).bind2, (*b).command);
            }
        }
    }

    // (the C sets the mouse/joystick cvars here, commented out)
    (*sh().DC).executeText.unwrap()(EXEC_APPEND as c_int, c!("in_restart\n"));
    //trap_Cmd_ExecuteText( EXEC_APPEND, "in_restart\n" );
}

/*
=================
Controls_SetDefaults
=================
*/
#[allow(dead_code)] // the ui's (q3ui-mp); the missionpack cgame does not call it
pub unsafe extern "C-unwind" fn Controls_SetDefaults() {
    // iterate each command, set its default binding
    for i in 0..g_bindCount {
        let b = g_binding(i);
        (*b).bind1 = (*b).defaultbind1;
        (*b).bind2 = (*b).defaultbind2;
    }

    // (the C resets the mouse/joystick settings here, commented out)
}

pub unsafe extern "C-unwind" fn BindingIDFromName(name: *const c_char) -> c_int {
    for i in 0..g_bindCount {
        if Q_stricmp(name, (*g_binding(i)).command) == 0 {
            return i;
        }
    }
    -1
}


pub unsafe extern "C-unwind" fn BindingFromName(cvar: *const c_char) {
    let nameBind1 = addr_of_mut!(sh().g_nameBind1) as *mut c_char;
    let nameBind2 = addr_of_mut!(sh().g_nameBind2) as *mut c_char;

    // Found in the C: strcat into the 32-byte g_nameBind1 with no bound;
    // the port appends what fits (31 bytes and the terminator), which is
    // strcat whenever the C stays in bounds.
    let append = |src: *const c_char| {
        let mut l = strlen(nameBind1);
        let mut s = src;
        while *s != 0 && l < 31 {
            *nameBind1.add(l) = *s;
            l += 1;
            s = s.add(1);
        }
        *nameBind1.add(l) = 0;
    };

    // iterate each command, set its default binding
    for i in 0..g_bindCount {
        let b = g_binding(i);
        if Q_stricmp(cvar, (*b).command) == 0 {
            let b1 = (*b).bind1;
            if b1 == -1 {
                break;
            }
            (*sh().DC).keynumToStringBuf.unwrap()(b1, nameBind1, 32);
            Q_strupr(nameBind1);

            let b2 = (*b).bind2;
            if b2 != -1 {
                (*sh().DC).keynumToStringBuf.unwrap()(b2, nameBind2, 32);
                Q_strupr(nameBind2);
                append(c!(" or "));
                append(nameBind2);
            }
            return;
        }
    }
    strcpy(nameBind1, c!("???"));
}

pub unsafe extern "C-unwind" fn Item_Slider_Paint(item: *mut itemDef_t) {
    let mut newColor: vec4_t = [0.0; 4];
    let mut lowLight: vec4_t = [0.0; 4];
    let mut x: f32;
    let y: f32;
    let parent = (*item).parent as *mut menuDef_t;

    let _value: f32 = if !(*item).cvar.is_null() { (*sh().DC).getCVarValue.unwrap()((*item).cvar) } else { 0.0 };

    if (*item).window.flags & WINDOW_HASFOCUS != 0 {
        lowLight[0] = (0.8 * (*parent).focusColor[0] as f64) as f32;
        lowLight[1] = (0.8 * (*parent).focusColor[1] as f64) as f32;
        lowLight[2] = (0.8 * (*parent).focusColor[2] as f64) as f32;
        lowLight[3] = (0.8 * (*parent).focusColor[3] as f64) as f32;
        LerpColor(
            (*parent).focusColor.as_mut_ptr(),
            lowLight.as_mut_ptr(),
            newColor.as_mut_ptr(),
            (0.5 + 0.5 * (((*sh().DC).realTime / PULSE_DIVISOR) as f64).sin()) as f32,
        );
    } else {
        newColor = (*item).window.foreColor;
    }

    y = (*item).window.rect.y;
    if !(*item).text.is_null() {
        Item_Text_Paint(item);
        x = (*item).textRect.x + (*item).textRect.w + 8.0;
    } else {
        x = (*item).window.rect.x;
    }
    (*sh().DC).setColor.unwrap()(newColor.as_ptr());
    (*sh().DC).drawHandlePic.unwrap()(x, y, SLIDER_WIDTH as f32, SLIDER_HEIGHT as f32, (*sh().DC).Assets.sliderBar);

    x = Item_Slider_ThumbPosition(item);
    (*sh().DC).drawHandlePic.unwrap()(
        (x as f64 - (SLIDER_THUMB_WIDTH / 2.0)) as f32,
        y - 2.0,
        SLIDER_THUMB_WIDTH as f32,
        SLIDER_THUMB_HEIGHT as f32,
        (*sh().DC).Assets.sliderThumb,
    );
}

pub unsafe extern "C-unwind" fn Item_Bind_Paint(item: *mut itemDef_t) {
    let mut newColor: vec4_t = [0.0; 4];
    let mut lowLight: vec4_t = [0.0; 4];
    let value: f32;
    let mut maxChars: c_int = 0;
    let parent = (*item).parent as *mut menuDef_t;
    let editPtr = (*item).typeData as *mut editFieldDef_t;
    if !editPtr.is_null() {
        maxChars = (*editPtr).maxPaintChars;
    }

    value = if !(*item).cvar.is_null() { (*sh().DC).getCVarValue.unwrap()((*item).cvar) } else { 0.0 };

    if (*item).window.flags & WINDOW_HASFOCUS != 0 {
        if sh().g_bindItem == item {
            lowLight[0] = 0.8f32 * 1.0f32;
            lowLight[1] = 0.8f32 * 0.0f32;
            lowLight[2] = 0.8f32 * 0.0f32;
            lowLight[3] = 0.8f32 * 1.0f32;
        } else {
            lowLight[0] = 0.8f32 * (*parent).focusColor[0];
            lowLight[1] = 0.8f32 * (*parent).focusColor[1];
            lowLight[2] = 0.8f32 * (*parent).focusColor[2];
            lowLight[3] = 0.8f32 * (*parent).focusColor[3];
        }
        LerpColor(
            (*parent).focusColor.as_mut_ptr(),
            lowLight.as_mut_ptr(),
            newColor.as_mut_ptr(),
            (0.5 + 0.5 * (((*sh().DC).realTime / PULSE_DIVISOR) as f64).sin()) as f32,
        );
    } else {
        newColor = (*item).window.foreColor;
    }

    if !(*item).text.is_null() {
        Item_Text_Paint(item);
        BindingFromName((*item).cvar);
        (*sh().DC).drawText.unwrap()(
            (*item).textRect.x + (*item).textRect.w + 8.0,
            (*item).textRect.y,
            (*item).textscale,
            newColor.as_mut_ptr(),
            addr_of!(sh().g_nameBind1) as *const c_char,
            0.0,
            maxChars,
            (*item).textStyle,
        );
    } else {
        (*sh().DC).drawText.unwrap()(
            (*item).textRect.x,
            (*item).textRect.y,
            (*item).textscale,
            newColor.as_mut_ptr(),
            if value != 0.0 { c!("FIXME") } else { c!("FIXME") },
            0.0,
            maxChars,
            (*item).textStyle,
        );
    }
}

#[allow(dead_code)] // the ui's (q3ui-mp); the missionpack cgame does not call it
pub unsafe extern "C-unwind" fn Display_KeyBindPending() -> qboolean {
    sh().g_waitingForKey
}

pub unsafe extern "C-unwind" fn Item_Bind_HandleKey(item: *mut itemDef_t, key: c_int, down: qboolean) -> qboolean {
    let id: c_int;

    if Rect_ContainsPoint(addr_of_mut!((*item).window.rect), (*sh().DC).cursorx as f32, (*sh().DC).cursory as f32) != 0
        && sh().g_waitingForKey == 0
    {
        if down != 0 && (key == K_MOUSE1 as c_int || key == K_ENTER as c_int) {
            sh().g_waitingForKey = qtrue;
            sh().g_bindItem = item;
        }
        return qtrue;
    } else {
        if sh().g_waitingForKey == 0 || sh().g_bindItem.is_null() {
            return qtrue;
        }

        if key & K_CHAR_FLAG != 0 {
            return qtrue;
        }

        match key as keyNum_t {
            K_ESCAPE => {
                sh().g_waitingForKey = qfalse;
                return qtrue;
            }

            K_BACKSPACE => {
                let id = BindingIDFromName((*item).cvar);
                if id != -1 {
                    (*g_binding(id)).bind1 = -1;
                    (*g_binding(id)).bind2 = -1;
                }
                Controls_SetConfig(qtrue);
                sh().g_waitingForKey = qfalse;
                sh().g_bindItem = null_mut();
                return qtrue;
            }

            0x60 /* '`' */ => {
                return qtrue;
            }
            _ => {}
        }
    }

    if key != -1 {
        for i in 0..g_bindCount {
            let b = g_binding(i);

            if (*b).bind2 == key {
                (*b).bind2 = -1;
            }

            if (*b).bind1 == key {
                (*b).bind1 = (*b).bind2;
                (*b).bind2 = -1;
            }
        }
    }

    id = BindingIDFromName((*item).cvar);

    if id != -1 {
        let b = g_binding(id);
        if key == -1 {
            if (*b).bind1 != -1 {
                (*sh().DC).setBinding.unwrap()((*b).bind1, c!(""));
                (*b).bind1 = -1;
            }
            if (*b).bind2 != -1 {
                (*sh().DC).setBinding.unwrap()((*b).bind2, c!(""));
                (*b).bind2 = -1;
            }
        } else if (*b).bind1 == -1 {
            (*b).bind1 = key;
        } else if (*b).bind1 != key && (*b).bind2 == -1 {
            (*b).bind2 = key;
        } else {
            (*sh().DC).setBinding.unwrap()((*b).bind1, c!(""));
            (*sh().DC).setBinding.unwrap()((*b).bind2, c!(""));
            (*b).bind1 = key;
            (*b).bind2 = -1;
        }
    }

    Controls_SetConfig(qtrue);
    sh().g_waitingForKey = qfalse;

    qtrue
}

pub unsafe extern "C-unwind" fn AdjustFrom640(x: *mut f32, y: *mut f32, w: *mut f32, h: *mut f32) {
    //*x = *x * DC->scale + DC->bias;
    *x *= (*sh().DC).xscale;
    *y *= (*sh().DC).yscale;
    *w *= (*sh().DC).xscale;
    *h *= (*sh().DC).yscale;
}

pub unsafe extern "C-unwind" fn Item_Model_Paint(item: *mut itemDef_t) {
    let mut x: f32;
    let mut y: f32;
    let mut w: f32;
    let mut h: f32;
    let mut refdef: refdef_t;
    let mut ent: refEntity_t;
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];
    let mut origin: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0; 3];
    let modelPtr = (*item).typeData as *mut modelDef_t;

    if modelPtr.is_null() {
        return;
    }

    // setup the refdef
    refdef = core::mem::zeroed();
    refdef.rdflags = RDF_NOWORLDMODEL;
    AxisClear(refdef.viewaxis.as_mut_ptr());
    x = (*item).window.rect.x + 1.0;
    y = (*item).window.rect.y + 1.0;
    w = (*item).window.rect.w - 2.0;
    h = (*item).window.rect.h - 2.0;

    AdjustFrom640(&mut x, &mut y, &mut w, &mut h);

    refdef.x = c_ftoi(x);
    refdef.y = c_ftoi(y);
    refdef.width = c_ftoi(w);
    refdef.height = c_ftoi(h);

    (*sh().DC).modelBounds.unwrap()((*item).asset, mins.as_mut_ptr(), maxs.as_mut_ptr());

    origin[2] = (-0.5 * (mins[2] + maxs[2]) as f64) as f32;
    origin[1] = (0.5 * (mins[1] + maxs[1]) as f64) as f32;

    // calculate distance so the model nearly fills the box
    {
        let len: f32 = (0.5 * (maxs[2] - mins[2]) as f64) as f32;
        origin[0] = (len as f64 / 0.268) as f32; // len / tan( fov/2 )
        //origin[0] = len / tan(w/2);
    }
    refdef.fov_x = if (*modelPtr).fov_x != 0.0 { (*modelPtr).fov_x } else { w };
    refdef.fov_y = if (*modelPtr).fov_y != 0.0 { (*modelPtr).fov_y } else { h };

    //refdef.fov_x = (int)((float)refdef.width / 640.0f * 90.0f);
    //xx = refdef.width / tan( refdef.fov_x / 360 * M_PI );
    //refdef.fov_y = atan2( refdef.height, xx );
    //refdef.fov_y *= ( 360 / M_PI );

    (*sh().DC).clearScene.unwrap()();

    refdef.time = (*sh().DC).realTime;

    // add the model

    ent = core::mem::zeroed();

    //adjust = 5.0 * sin( (float)uis.realtime / 500 );
    //adjust = 360 % (int)((float)uis.realtime / 1000);
    //VectorSet( angles, 0, 0, 1 );

    // use item storage to track
    if (*modelPtr).rotationSpeed != 0 {
        if (*sh().DC).realTime > (*item).window.nextTime {
            (*item).window.nextTime = (*sh().DC).realTime.wrapping_add((*modelPtr).rotationSpeed);
            (*modelPtr).angle = (*modelPtr).angle.wrapping_add(1) % 360;
        }
    }
    VectorSet(angles.as_mut_ptr(), 0.0, (*modelPtr).angle as f32, 0.0);
    AnglesToAxis(angles.as_ptr(), ent.axis.as_mut_ptr());

    ent.hModel = (*item).asset;
    VectorCopy(origin.as_ptr(), ent.origin.as_mut_ptr());
    VectorCopy(origin.as_ptr(), ent.lightingOrigin.as_mut_ptr());
    ent.renderfx = RF_LIGHTING_ORIGIN | RF_NOSHADOW;
    VectorCopy(ent.origin.as_ptr(), ent.oldorigin.as_mut_ptr());

    (*sh().DC).addRefEntityToScene.unwrap()(&ent);
    (*sh().DC).renderScene.unwrap()(&refdef);
}

pub unsafe extern "C-unwind" fn Item_ListBox_Paint(item: *mut itemDef_t) {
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
    let listPtr = (*item).typeData as *mut listBoxDef_t;

    // the listbox is horizontal or vertical and has a fixed size scroll bar going either direction
    // elements are enumerated from the DC and either text or image handles are acquired from the DC as well
    // textscale is used to size the text, textalignx and textaligny are used to size image elements
    // there is no clipping available so only the last completely visible item is painted
    count = (*sh().DC).feederCount.unwrap()((*item).special) as f32;
    // default is vertical if horizontal flag is not here
    if (*item).window.flags & WINDOW_HORIZONTAL != 0 {
        // draw scrollbar in bottom of the window
        // bar
        x = (*item).window.rect.x + 1.0;
        y = (((*item).window.rect.y + (*item).window.rect.h) as f64 - SCROLLBAR_SIZE - 1.0) as f32;
        (*sh().DC).drawHandlePic.unwrap()(x, y, SCROLLBAR_SIZE as f32, SCROLLBAR_SIZE as f32, (*sh().DC).Assets.scrollBarArrowLeft);
        x = (x as f64 + (SCROLLBAR_SIZE - 1.0)) as f32;
        size = ((*item).window.rect.w as f64 - (SCROLLBAR_SIZE * 2.0)) as f32;
        (*sh().DC).drawHandlePic.unwrap()(x, y, size + 1.0, SCROLLBAR_SIZE as f32, (*sh().DC).Assets.scrollBar);
        x += size - 1.0;
        (*sh().DC).drawHandlePic.unwrap()(x, y, SCROLLBAR_SIZE as f32, SCROLLBAR_SIZE as f32, (*sh().DC).Assets.scrollBarArrowRight);
        // thumb
        thumb = Item_ListBox_ThumbDrawPosition(item) as f32; //Item_ListBox_ThumbPosition(item);
        if thumb as f64 > x as f64 - SCROLLBAR_SIZE - 1.0 {
            thumb = (x as f64 - SCROLLBAR_SIZE - 1.0) as f32;
        }
        (*sh().DC).drawHandlePic.unwrap()(thumb, y, SCROLLBAR_SIZE as f32, SCROLLBAR_SIZE as f32, (*sh().DC).Assets.scrollBarThumb);
        //
        (*listPtr).endPos = (*listPtr).startPos;
        size = (*item).window.rect.w - 2.0;
        // items
        // size contains max available space
        if (*listPtr).elementStyle == LISTBOX_IMAGE {
            // fit = 0;
            x = (*item).window.rect.x + 1.0;
            y = (*item).window.rect.y + 1.0;
            i = (*listPtr).startPos as f32;
            while i < count {
                // always draw at least one
                // which may overdraw the box if it is too small for the element
                image = (*sh().DC).feederItemImage.unwrap()((*item).special, c_ftoi(i));
                if image != 0 {
                    (*sh().DC).drawHandlePic.unwrap()(
                        x + 1.0,
                        y + 1.0,
                        (*listPtr).elementWidth - 2.0,
                        (*listPtr).elementHeight - 2.0,
                        image,
                    );
                }

                if i == (*item).cursorPos as f32 {
                    (*sh().DC).drawRect.unwrap()(
                        x,
                        y,
                        (*listPtr).elementWidth - 1.0,
                        (*listPtr).elementHeight - 1.0,
                        (*item).window.borderSize,
                        (*item).window.borderColor.as_ptr(),
                    );
                }

                size -= (*listPtr).elementWidth;
                if size < (*listPtr).elementWidth {
                    (*listPtr).drawPadding = c_ftoi(size); //listPtr->elementWidth - size;
                    break;
                }
                x += (*listPtr).elementWidth;
                (*listPtr).endPos = (*listPtr).endPos.wrapping_add(1);
                // fit++;
                i += 1.0;
            }
        } else {
            //
        }
    } else {
        // draw scrollbar to right side of the window
        x = (((*item).window.rect.x + (*item).window.rect.w) as f64 - SCROLLBAR_SIZE - 1.0) as f32;
        y = (*item).window.rect.y + 1.0;
        (*sh().DC).drawHandlePic.unwrap()(x, y, SCROLLBAR_SIZE as f32, SCROLLBAR_SIZE as f32, (*sh().DC).Assets.scrollBarArrowUp);
        y = (y as f64 + (SCROLLBAR_SIZE - 1.0)) as f32;

        (*listPtr).endPos = (*listPtr).startPos;
        size = ((*item).window.rect.h as f64 - (SCROLLBAR_SIZE * 2.0)) as f32;
        (*sh().DC).drawHandlePic.unwrap()(x, y, SCROLLBAR_SIZE as f32, size + 1.0, (*sh().DC).Assets.scrollBar);
        y += size - 1.0;
        (*sh().DC).drawHandlePic.unwrap()(x, y, SCROLLBAR_SIZE as f32, SCROLLBAR_SIZE as f32, (*sh().DC).Assets.scrollBarArrowDown);
        // thumb
        thumb = Item_ListBox_ThumbDrawPosition(item) as f32; //Item_ListBox_ThumbPosition(item);
        if thumb as f64 > y as f64 - SCROLLBAR_SIZE - 1.0 {
            thumb = (y as f64 - SCROLLBAR_SIZE - 1.0) as f32;
        }
        (*sh().DC).drawHandlePic.unwrap()(x, thumb, SCROLLBAR_SIZE as f32, SCROLLBAR_SIZE as f32, (*sh().DC).Assets.scrollBarThumb);

        // adjust size for item painting
        size = (*item).window.rect.h - 2.0;
        if (*listPtr).elementStyle == LISTBOX_IMAGE {
            // fit = 0;
            x = (*item).window.rect.x + 1.0;
            y = (*item).window.rect.y + 1.0;
            i = (*listPtr).startPos as f32;
            while i < count {
                // always draw at least one
                // which may overdraw the box if it is too small for the element
                image = (*sh().DC).feederItemImage.unwrap()((*item).special, c_ftoi(i));
                if image != 0 {
                    (*sh().DC).drawHandlePic.unwrap()(
                        x + 1.0,
                        y + 1.0,
                        (*listPtr).elementWidth - 2.0,
                        (*listPtr).elementHeight - 2.0,
                        image,
                    );
                }

                if i == (*item).cursorPos as f32 {
                    (*sh().DC).drawRect.unwrap()(
                        x,
                        y,
                        (*listPtr).elementWidth - 1.0,
                        (*listPtr).elementHeight - 1.0,
                        (*item).window.borderSize,
                        (*item).window.borderColor.as_ptr(),
                    );
                }

                (*listPtr).endPos = (*listPtr).endPos.wrapping_add(1);
                size -= (*listPtr).elementWidth;
                if size < (*listPtr).elementHeight {
                    (*listPtr).drawPadding = c_ftoi((*listPtr).elementHeight - size);
                    break;
                }
                y += (*listPtr).elementHeight;
                // fit++;
                i += 1.0;
            }
        } else {
            x = (*item).window.rect.x + 1.0;
            y = (*item).window.rect.y + 1.0;
            i = (*listPtr).startPos as f32;
            while i < count {
                let mut text: *const c_char;
                // always draw at least one
                // which may overdraw the box if it is too small for the element

                if (*listPtr).numColumns > 0 {
                    let mut j: c_int = 0;
                    while j < (*listPtr).numColumns {
                        let col = (*listPtr).columnInfo[j as usize];
                        text = (*sh().DC).feederItemText.unwrap()((*item).special, c_ftoi(i), j, &mut optionalImage);
                        if optionalImage >= 0 {
                            (*sh().DC).drawHandlePic.unwrap()(
                                x + 4.0 + col.pos as f32,
                                y - 1.0 + (*listPtr).elementHeight / 2.0,
                                col.width as f32,
                                col.width as f32,
                                optionalImage,
                            );
                        } else if !text.is_null() {
                            (*sh().DC).drawText.unwrap()(
                                x + 4.0 + col.pos as f32,
                                y + (*listPtr).elementHeight,
                                (*item).textscale,
                                (*item).window.foreColor.as_mut_ptr(),
                                text,
                                0.0,
                                col.maxChars,
                                (*item).textStyle,
                            );
                        }
                        j += 1;
                    }
                } else {
                    text = (*sh().DC).feederItemText.unwrap()((*item).special, c_ftoi(i), 0, &mut optionalImage);
                    if optionalImage >= 0 {
                        //DC->drawHandlePic(x + 4 + listPtr->elementHeight, y, listPtr->columnInfo[j].width, listPtr->columnInfo[j].width, optionalImage);
                    } else if !text.is_null() {
                        (*sh().DC).drawText.unwrap()(
                            x + 4.0,
                            y + (*listPtr).elementHeight,
                            (*item).textscale,
                            (*item).window.foreColor.as_mut_ptr(),
                            text,
                            0.0,
                            0,
                            (*item).textStyle,
                        );
                    }
                }

                if i == (*item).cursorPos as f32 {
                    (*sh().DC).fillRect.unwrap()(
                        x + 2.0,
                        y + 2.0,
                        ((*item).window.rect.w as f64 - SCROLLBAR_SIZE - 4.0) as f32,
                        (*listPtr).elementHeight,
                        (*item).window.outlineColor.as_ptr(),
                    );
                }

                size -= (*listPtr).elementHeight;
                if size < (*listPtr).elementHeight {
                    (*listPtr).drawPadding = c_ftoi((*listPtr).elementHeight - size);
                    break;
                }
                (*listPtr).endPos = (*listPtr).endPos.wrapping_add(1);
                y += (*listPtr).elementHeight;
                // fit++;
                i += 1.0;
            }
        }
    }
}

pub unsafe extern "C-unwind" fn Item_OwnerDraw_Paint(item: *mut itemDef_t) {
    if item.is_null() {
        return;
    }
    let _parent = (*item).parent as *mut menuDef_t;

    if let Some(ownerDrawItem) = (*sh().DC).ownerDrawItem {
        let mut color: vec4_t;
        let mut lowLight: vec4_t = [0.0; 4];
        let parent = (*item).parent as *mut menuDef_t;
        Fade(
            addr_of_mut!((*item).window.flags),
            addr_of_mut!((*item).window.foreColor[3]),
            (*parent).fadeClamp,
            addr_of_mut!((*item).window.nextTime),
            (*parent).fadeCycle,
            qtrue,
            (*parent).fadeAmount,
        );
        color = (*item).window.foreColor;
        if (*item).numColors > 0 && (*sh().DC).getValue.is_some() {
            // if the value is within one of the ranges then set color to that, otherwise leave at default
            let f = (*sh().DC).getValue.unwrap()((*item).window.ownerDraw);
            let mut i: c_int = 0;
            while i < (*item).numColors {
                let range = (addr_of_mut!((*item).colorRanges) as *mut colorRangeDef_t).offset(i as isize);
                if f >= (*range).low && f <= (*range).high {
                    color = (*range).color;
                    break;
                }
                i += 1;
            }
        }

        if (*item).window.flags & WINDOW_HASFOCUS != 0 {
            lowLight[0] = (0.8 * (*parent).focusColor[0] as f64) as f32;
            lowLight[1] = (0.8 * (*parent).focusColor[1] as f64) as f32;
            lowLight[2] = (0.8 * (*parent).focusColor[2] as f64) as f32;
            lowLight[3] = (0.8 * (*parent).focusColor[3] as f64) as f32;
            LerpColor(
                (*parent).focusColor.as_mut_ptr(),
                lowLight.as_mut_ptr(),
                color.as_mut_ptr(),
                (0.5 + 0.5 * (((*sh().DC).realTime / PULSE_DIVISOR) as f64).sin()) as f32,
            );
        } else if (*item).textStyle == ITEM_TEXTSTYLE_BLINK && ((*sh().DC).realTime / BLINK_DIVISOR) & 1 == 0 {
            lowLight[0] = (0.8 * (*item).window.foreColor[0] as f64) as f32;
            lowLight[1] = (0.8 * (*item).window.foreColor[1] as f64) as f32;
            lowLight[2] = (0.8 * (*item).window.foreColor[2] as f64) as f32;
            lowLight[3] = (0.8 * (*item).window.foreColor[3] as f64) as f32;
            LerpColor(
                (*item).window.foreColor.as_mut_ptr(),
                lowLight.as_mut_ptr(),
                color.as_mut_ptr(),
                (0.5 + 0.5 * (((*sh().DC).realTime / PULSE_DIVISOR) as f64).sin()) as f32,
            );
        }

        if (*item).cvarFlags & (CVAR_ENABLE | CVAR_DISABLE) != 0 && Item_EnableShowViaCvar(item, CVAR_ENABLE) == 0 {
            color = (*parent).disableColor; // bk001207 - FIXME: Com_Memcpy
        }

        if !(*item).text.is_null() {
            Item_Text_Paint(item);
            if *(*item).text != 0 {
                // +8 is an offset kludge to properly align owner draw items that have text combined with them
                ownerDrawItem(
                    (*item).textRect.x + (*item).textRect.w + 8.0,
                    (*item).window.rect.y,
                    (*item).window.rect.w,
                    (*item).window.rect.h,
                    0.0,
                    (*item).textaligny,
                    (*item).window.ownerDraw,
                    (*item).window.ownerDrawFlags,
                    (*item).alignment,
                    (*item).special,
                    (*item).textscale,
                    color.as_mut_ptr(),
                    (*item).window.background,
                    (*item).textStyle,
                );
            } else {
                ownerDrawItem(
                    (*item).textRect.x + (*item).textRect.w,
                    (*item).window.rect.y,
                    (*item).window.rect.w,
                    (*item).window.rect.h,
                    0.0,
                    (*item).textaligny,
                    (*item).window.ownerDraw,
                    (*item).window.ownerDrawFlags,
                    (*item).alignment,
                    (*item).special,
                    (*item).textscale,
                    color.as_mut_ptr(),
                    (*item).window.background,
                    (*item).textStyle,
                );
            }
        } else {
            ownerDrawItem(
                (*item).window.rect.x,
                (*item).window.rect.y,
                (*item).window.rect.w,
                (*item).window.rect.h,
                (*item).textalignx,
                (*item).textaligny,
                (*item).window.ownerDraw,
                (*item).window.ownerDrawFlags,
                (*item).alignment,
                (*item).special,
                (*item).textscale,
                color.as_mut_ptr(),
                (*item).window.background,
                (*item).textStyle,
            );
        }
    }
}

pub unsafe extern "C-unwind" fn Item_Paint(item: *mut itemDef_t) {
    let mut red: vec4_t = [0.0; 4];
    // Found in the C: item->parent is read before the NULL test below;
    // test first.
    if item.is_null() {
        return;
    }
    let parent = (*item).parent as *mut menuDef_t;
    red[3] = 1.0;
    red[0] = red[3];
    red[2] = 0.0;
    red[1] = red[2];
    let _ = red;

    if (*item).window.flags & WINDOW_ORBITING != 0 {
        if (*sh().DC).realTime > (*item).window.nextTime {
            let rx: f32;
            let ry: f32;
            let a: f32;
            let c: f32;
            let s: f32;
            let w: f32;
            let h: f32;

            (*item).window.nextTime = (*sh().DC).realTime.wrapping_add((*item).window.offsetTime);
            // translate
            w = (*item).window.rectClient.w / 2.0;
            h = (*item).window.rectClient.h / 2.0;
            rx = (*item).window.rectClient.x + w - (*item).window.rectEffects.x;
            ry = (*item).window.rectClient.y + h - (*item).window.rectEffects.y;
            a = (3.0 * M_PI / 180.0) as f32;
            c = (a as f64).cos() as f32;
            s = (a as f64).sin() as f32;
            (*item).window.rectClient.x = (rx * c - ry * s) + (*item).window.rectEffects.x - w;
            (*item).window.rectClient.y = (rx * s + ry * c) + (*item).window.rectEffects.y - h;
            Item_UpdatePosition(item);
        }
    }

    if (*item).window.flags & WINDOW_INTRANSITION != 0 {
        if (*sh().DC).realTime > (*item).window.nextTime {
            let mut done: c_int = 0;
            let win = addr_of_mut!((*item).window);
            (*win).nextTime = (*sh().DC).realTime.wrapping_add((*win).offsetTime);
            // transition the x,y
            if (*win).rectClient.x == (*win).rectEffects.x {
                done += 1;
            } else {
                if (*win).rectClient.x < (*win).rectEffects.x {
                    (*win).rectClient.x += (*win).rectEffects2.x;
                    if (*win).rectClient.x > (*win).rectEffects.x {
                        (*win).rectClient.x = (*win).rectEffects.x;
                        done += 1;
                    }
                } else {
                    (*win).rectClient.x -= (*win).rectEffects2.x;
                    if (*win).rectClient.x < (*win).rectEffects.x {
                        (*win).rectClient.x = (*win).rectEffects.x;
                        done += 1;
                    }
                }
            }
            if (*win).rectClient.y == (*win).rectEffects.y {
                done += 1;
            } else {
                if (*win).rectClient.y < (*win).rectEffects.y {
                    (*win).rectClient.y += (*win).rectEffects2.y;
                    if (*win).rectClient.y > (*win).rectEffects.y {
                        (*win).rectClient.y = (*win).rectEffects.y;
                        done += 1;
                    }
                } else {
                    (*win).rectClient.y -= (*win).rectEffects2.y;
                    if (*win).rectClient.y < (*win).rectEffects.y {
                        (*win).rectClient.y = (*win).rectEffects.y;
                        done += 1;
                    }
                }
            }
            if (*win).rectClient.w == (*win).rectEffects.w {
                done += 1;
            } else {
                if (*win).rectClient.w < (*win).rectEffects.w {
                    (*win).rectClient.w += (*win).rectEffects2.w;
                    if (*win).rectClient.w > (*win).rectEffects.w {
                        (*win).rectClient.w = (*win).rectEffects.w;
                        done += 1;
                    }
                } else {
                    (*win).rectClient.w -= (*win).rectEffects2.w;
                    if (*win).rectClient.w < (*win).rectEffects.w {
                        (*win).rectClient.w = (*win).rectEffects.w;
                        done += 1;
                    }
                }
            }
            if (*win).rectClient.h == (*win).rectEffects.h {
                done += 1;
            } else {
                if (*win).rectClient.h < (*win).rectEffects.h {
                    (*win).rectClient.h += (*win).rectEffects2.h;
                    if (*win).rectClient.h > (*win).rectEffects.h {
                        (*win).rectClient.h = (*win).rectEffects.h;
                        done += 1;
                    }
                } else {
                    (*win).rectClient.h -= (*win).rectEffects2.h;
                    if (*win).rectClient.h < (*win).rectEffects.h {
                        (*win).rectClient.h = (*win).rectEffects.h;
                        done += 1;
                    }
                }
            }

            Item_UpdatePosition(item);

            if done == 4 {
                (*item).window.flags &= !WINDOW_INTRANSITION;
            }
        }
    }

    if (*item).window.ownerDrawFlags != 0 && (*sh().DC).ownerDrawVisible.is_some() {
        if (*sh().DC).ownerDrawVisible.unwrap()((*item).window.ownerDrawFlags) == 0 {
            (*item).window.flags &= !WINDOW_VISIBLE;
        } else {
            (*item).window.flags |= WINDOW_VISIBLE;
        }
    }

    if (*item).cvarFlags & (CVAR_SHOW | CVAR_HIDE) != 0 {
        if Item_EnableShowViaCvar(item, CVAR_SHOW) == 0 {
            return;
        }
    }

    if (*item).window.flags & WINDOW_TIMEDVISIBLE != 0 {}

    if (*item).window.flags & WINDOW_VISIBLE == 0 {
        return;
    }

    // paint the rect first..
    Window_Paint(addr_of_mut!((*item).window), (*parent).fadeAmount, (*parent).fadeClamp, (*parent).fadeCycle as f32);

    if sh().debugMode != 0 {
        let mut color: vec4_t = [0.0; 4];
        let r = Item_CorrectedTextRect(item);
        color[3] = 1.0;
        color[1] = color[3];
        color[2] = 0.0;
        color[0] = color[2];
        (*sh().DC).drawRect.unwrap()((*r).x, (*r).y, (*r).w, (*r).h, 1.0, color.as_ptr());
    }

    //DC->drawRect(item->window.rect.x, item->window.rect.y, item->window.rect.w, item->window.rect.h, 1, red);

    match (*item).type_ {
        ITEM_TYPE_OWNERDRAW => Item_OwnerDraw_Paint(item),
        ITEM_TYPE_TEXT | ITEM_TYPE_BUTTON => Item_Text_Paint(item),
        ITEM_TYPE_RADIOBUTTON => {}
        ITEM_TYPE_CHECKBOX => {}
        ITEM_TYPE_EDITFIELD | ITEM_TYPE_NUMERICFIELD => Item_TextField_Paint(item),
        ITEM_TYPE_COMBO => {}
        ITEM_TYPE_LISTBOX => Item_ListBox_Paint(item),
        //case ITEM_TYPE_IMAGE:
        //  Item_Image_Paint(item);
        //  break;
        ITEM_TYPE_MODEL => Item_Model_Paint(item),
        ITEM_TYPE_YESNO => Item_YesNo_Paint(item),
        ITEM_TYPE_MULTI => Item_Multi_Paint(item),
        ITEM_TYPE_BIND => Item_Bind_Paint(item),
        ITEM_TYPE_SLIDER => Item_Slider_Paint(item),
        _ => {}
    }
}

pub unsafe extern "C-unwind" fn Menu_Init(menu: *mut menuDef_t) {
    core::ptr::write_bytes(menu as *mut u8, 0, core::mem::size_of::<menuDef_t>());
    (*menu).cursorItem = -1;
    (*menu).fadeAmount = (*sh().DC).Assets.fadeAmount;
    (*menu).fadeClamp = (*sh().DC).Assets.fadeClamp;
    (*menu).fadeCycle = (*sh().DC).Assets.fadeCycle;
    Window_Init(addr_of_mut!((*menu).window));
}

pub unsafe extern "C-unwind" fn Menu_GetFocused() -> *mut menuDef_t {
    let menus = addr_of_mut!(sh().Menus) as *mut menuDef_t;
    let mut i: c_int = 0;
    while i < sh().menuCount {
        let m = menus.offset(i as isize);
        if (*m).window.flags & WINDOW_HASFOCUS != 0 && (*m).window.flags & WINDOW_VISIBLE != 0 {
            return m;
        }
        i += 1;
    }
    null_mut()
}

#[allow(dead_code)] // the missionpack cgame's; the ui (q3ui-mp) does not call it
pub unsafe extern "C-unwind" fn Menu_ScrollFeeder(menu: *mut menuDef_t, feeder: c_int, down: qboolean) {
    if !menu.is_null() {
        let mut i: c_int = 0;
        while i < (*menu).itemCount {
            if (*(*menu).items[i as usize]).special == feeder as f32 {
                Item_ListBox_HandleKey((*menu).items[i as usize], if down != 0 { K_DOWNARROW as c_int } else { K_UPARROW as c_int }, qtrue, qtrue);
                return;
            }
            i += 1;
        }
    }
}

pub unsafe extern "C-unwind" fn Menu_SetFeederSelection(mut menu: *mut menuDef_t, feeder: c_int, index: c_int, name: *const c_char) {
    if menu.is_null() {
        if name.is_null() {
            menu = Menu_GetFocused();
        } else {
            menu = Menus_FindByName(name);
        }
    }

    if !menu.is_null() {
        let mut i: c_int = 0;
        while i < (*menu).itemCount {
            let it = (*menu).items[i as usize];
            if (*it).special == feeder as f32 {
                if index == 0 {
                    let listPtr = (*it).typeData as *mut listBoxDef_t;
                    (*listPtr).cursorPos = 0;
                    (*listPtr).startPos = 0;
                }
                (*it).cursorPos = index;
                (*sh().DC).feederSelection.unwrap()((*it).special, (*it).cursorPos);
                return;
            }
            i += 1;
        }
    }
}

#[allow(dead_code)] // the ui's (q3ui-mp); the missionpack cgame does not call it
pub unsafe extern "C-unwind" fn Menus_AnyFullScreenVisible() -> qboolean {
    let menus = addr_of_mut!(sh().Menus) as *mut menuDef_t;
    let mut i: c_int = 0;
    while i < sh().menuCount {
        let m = menus.offset(i as isize);
        if (*m).window.flags & WINDOW_VISIBLE != 0 && (*m).fullScreen != 0 {
            return qtrue;
        }
        i += 1;
    }
    qfalse
}

pub unsafe extern "C-unwind" fn Menus_ActivateByName(p: *const c_char) -> *mut menuDef_t {
    let menus = addr_of_mut!(sh().Menus) as *mut menuDef_t;
    let mut m: *mut menuDef_t = null_mut();
    let focus = Menu_GetFocused();
    let mut i: c_int = 0;
    while i < sh().menuCount {
        let mi = menus.offset(i as isize);
        if Q_stricmp((*mi).window.name, p) == 0 {
            m = mi;
            Menus_Activate(m);
            if sh().openMenuCount < MAX_OPEN_MENUS && !focus.is_null() {
                sh().menuStack[sh().openMenuCount as usize] = focus;
                sh().openMenuCount += 1;
            }
        } else {
            (*mi).window.flags &= !WINDOW_HASFOCUS;
        }
        i += 1;
    }
    Display_CloseCinematics();
    m
}

pub unsafe extern "C-unwind" fn Item_Init(item: *mut itemDef_t) {
    core::ptr::write_bytes(item as *mut u8, 0, core::mem::size_of::<itemDef_t>());
    (*item).textscale = 0.55f32;
    Window_Init(addr_of_mut!((*item).window));
}

pub unsafe extern "C-unwind" fn Menu_HandleMouseMove(menu: *mut menuDef_t, x: f32, y: f32) {
    let mut focusSet: qboolean = qfalse;

    let mut overItem: *mut itemDef_t;
    if menu.is_null() {
        return;
    }

    if (*menu).window.flags & (WINDOW_VISIBLE | WINDOW_FORCED) == 0 {
        return;
    }

    if !sh().itemCapture.is_null() {
        //Item_MouseMove(itemCapture, x, y);
        return;
    }

    if sh().g_waitingForKey != 0 || sh().g_editingField != 0 {
        return;
    }

    // FIXME: this is the whole issue of focus vs. mouse over..
    // need a better overall solution as i don't like going through everything twice
    for pass in 0..2 {
        let mut i: c_int = 0;
        while i < (*menu).itemCount {
            let it = (*menu).items[i as usize];
            i += 1;
            // turn off focus each item
            // menu->items[i].window.flags &= ~WINDOW_HASFOCUS;

            if (*it).window.flags & (WINDOW_VISIBLE | WINDOW_FORCED) == 0 {
                continue;
            }

            // items can be enabled and disabled based on cvars
            if (*it).cvarFlags & (CVAR_ENABLE | CVAR_DISABLE) != 0 && Item_EnableShowViaCvar(it, CVAR_ENABLE) == 0 {
                continue;
            }

            if (*it).cvarFlags & (CVAR_SHOW | CVAR_HIDE) != 0 && Item_EnableShowViaCvar(it, CVAR_SHOW) == 0 {
                continue;
            }

            if Rect_ContainsPoint(addr_of_mut!((*it).window.rect), x, y) != 0 {
                if pass == 1 {
                    overItem = it;
                    if (*overItem).type_ == ITEM_TYPE_TEXT && !(*overItem).text.is_null() {
                        if Rect_ContainsPoint(Item_CorrectedTextRect(overItem), x, y) == 0 {
                            continue;
                        }
                    }
                    // if we are over an item
                    if IsVisible((*overItem).window.flags) != 0 {
                        // different one
                        Item_MouseEnter(overItem, x, y);
                        // Item_SetMouseOver(overItem, qtrue);

                        // if item is not a decoration see if it can take focus
                        if focusSet == 0 {
                            focusSet = Item_SetFocus(overItem, x, y);
                        }
                    }
                }
            } else if (*it).window.flags & WINDOW_MOUSEOVER != 0 {
                Item_MouseLeave(it);
                Item_SetMouseOver(it, qfalse);
            }
        }
    }
}

pub unsafe extern "C-unwind" fn Menu_Paint(menu: *mut menuDef_t, forcePaint: qboolean) {
    if menu.is_null() {
        return;
    }

    if (*menu).window.flags & WINDOW_VISIBLE == 0 && forcePaint == 0 {
        return;
    }

    if (*menu).window.ownerDrawFlags != 0
        && (*sh().DC).ownerDrawVisible.is_some()
        && (*sh().DC).ownerDrawVisible.unwrap()((*menu).window.ownerDrawFlags) == 0
    {
        return;
    }

    if forcePaint != 0 {
        (*menu).window.flags |= WINDOW_FORCED;
    }

    // draw the background if necessary
    if (*menu).fullScreen != 0 {
        // implies a background shader
        // FIXME: make sure we have a default shader if fullscreen is set with no background
        (*sh().DC).drawHandlePic.unwrap()(0.0, 0.0, SCREEN_WIDTH as f32, SCREEN_HEIGHT as f32, (*menu).window.background);
    } else if (*menu).window.background != 0 {
        // this allows a background shader without being full screen
        //UI_DrawHandlePic(menu->window.rect.x, menu->window.rect.y, menu->window.rect.w, menu->window.rect.h, menu->backgroundShader);
    }

    // paint the background and or border
    Window_Paint(addr_of_mut!((*menu).window), (*menu).fadeAmount, (*menu).fadeClamp, (*menu).fadeCycle as f32);

    let mut i: c_int = 0;
    while i < (*menu).itemCount {
        Item_Paint((*menu).items[i as usize]);
        i += 1;
    }

    if sh().debugMode != 0 {
        let mut color: vec4_t = [0.0; 4];
        color[3] = 1.0;
        color[2] = color[3];
        color[0] = color[2];
        color[1] = 0.0;
        (*sh().DC).drawRect.unwrap()(
            (*menu).window.rect.x,
            (*menu).window.rect.y,
            (*menu).window.rect.w,
            (*menu).window.rect.h,
            1.0,
            color.as_ptr(),
        );
    }
}

/*
===============
Item_ValidateTypeData
===============
*/
pub unsafe extern "C-unwind" fn Item_ValidateTypeData(item: *mut itemDef_t) {
    if !(*item).typeData.is_null() {
        return;
    }

    // Found in the C: UI_Alloc returns NULL once the pool is used up and
    // the C then memsets (and writes maxPaintChars through) NULL; the port
    // skips those writes and leaves typeData NULL.
    let t = (*item).type_;
    if t == ITEM_TYPE_LISTBOX {
        (*item).typeData = UI_Alloc(core::mem::size_of::<listBoxDef_t>() as c_int);
        if !(*item).typeData.is_null() {
            memset((*item).typeData, 0, core::mem::size_of::<listBoxDef_t>());
        }
    } else if t == ITEM_TYPE_EDITFIELD
        || t == ITEM_TYPE_NUMERICFIELD
        || t == ITEM_TYPE_YESNO
        || t == ITEM_TYPE_BIND
        || t == ITEM_TYPE_SLIDER
        || t == ITEM_TYPE_TEXT
    {
        (*item).typeData = UI_Alloc(core::mem::size_of::<editFieldDef_t>() as c_int);
        if !(*item).typeData.is_null() {
            memset((*item).typeData, 0, core::mem::size_of::<editFieldDef_t>());
            if t == ITEM_TYPE_EDITFIELD {
                let editPtr = (*item).typeData as *mut editFieldDef_t;
                if (*editPtr).maxPaintChars == 0 {
                    (*editPtr).maxPaintChars = MAX_EDITFIELD;
                }
            }
        }
    } else if t == ITEM_TYPE_MULTI {
        (*item).typeData = UI_Alloc(core::mem::size_of::<multiDef_t>() as c_int);
    } else if t == ITEM_TYPE_MODEL {
        (*item).typeData = UI_Alloc(core::mem::size_of::<modelDef_t>() as c_int);
    }
}

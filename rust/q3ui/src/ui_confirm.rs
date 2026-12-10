//! ui_confirm.c: the confirmation menu (and UI_Message, hacked over from it).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

const ART_CONFIRM_FRAME: *const c_char = c!("menu/art/cut_frame");

const ID_CONFIRM_NO: c_int = 10;
const ID_CONFIRM_YES: c_int = 11;

#[repr(C)]
#[derive(Copy, Clone)]
pub struct confirmMenu_t {
    pub menu: menuframework_s,

    no: menutext_s,
    yes: menutext_s,

    slashX: c_int,
    question: *const c_char,
    draw: Option<unsafe fn(&mut Ui)>,
    action: Option<unsafe fn(&mut Ui, result: qboolean)>,

    style: c_int,
    lines: *mut *const c_char,
}

/*
=================
ConfirmMenu_Event
=================
*/
unsafe fn ConfirmMenu_Event(ui: &mut Ui, ptr: *mut c_void, event: c_int) {
    let s_confirm: *mut confirmMenu_t = ui.menu::<confirmMenu_t>();
    let result: qboolean;

    if event != QM_ACTIVATED {
        return;
    }

    UI_PopMenu(ui);

    if (*(ptr as *mut menucommon_s)).id == ID_CONFIRM_NO {
        result = qfalse;
    } else {
        result = qtrue;
    }

    if let Some(action) = (*s_confirm).action {
        action(ui, result);
    }
}

/*
=================
ConfirmMenu_Key
=================
*/
unsafe fn ConfirmMenu_Key(ui: &mut Ui, mut key: c_int) -> sfxHandle_t {
    let s_confirm: *mut confirmMenu_t = ui.menu::<confirmMenu_t>();
    match key as keyNum_t {
        K_KP_LEFTARROW | K_LEFTARROW | K_KP_RIGHTARROW | K_RIGHTARROW => {
            key = K_TAB as c_int;
        }

        0x6e /* 'n' */ | 0x4e /* 'N' */ => {
            ConfirmMenu_Event(ui, addr_of_mut!((*s_confirm).no) as *mut c_void, QM_ACTIVATED);
        }

        0x79 /* 'y' */ | 0x59 /* 'Y' */ => {
            ConfirmMenu_Event(ui, addr_of_mut!((*s_confirm).yes) as *mut c_void, QM_ACTIVATED);
        }
        _ => {}
    }

    Menu_DefaultKey(ui, &mut (*s_confirm).menu, key)
}

/*
=================
MessaheMenu_Draw
=================
*/
unsafe fn MessageMenu_Draw(ui: &mut Ui) {
    let s_confirm: *mut confirmMenu_t = ui.menu::<confirmMenu_t>();
    let mut y: c_int;

    UI_DrawNamedPic(ui, 142.0, 118.0, 359.0, 256.0, ART_CONFIRM_FRAME);

    y = 188;
    let mut i = 0;
    while !(*(*s_confirm).lines.add(i)).is_null() {
        UI_DrawProportionalString(
            ui,
            320,
            y,
            *(*s_confirm).lines.add(i),
            (*s_confirm).style,
            color_red.as_ptr().cast_mut(),
        );
        y += 18;
        i += 1;
    }

    Menu_Draw(ui, &mut (*s_confirm).menu);

    if let Some(draw) = (*s_confirm).draw {
        draw(ui);
    }
}

/*
=================
ConfirmMenu_Draw
=================
*/
unsafe fn ConfirmMenu_Draw(ui: &mut Ui) {
    let s_confirm: *mut confirmMenu_t = ui.menu::<confirmMenu_t>();
    UI_DrawNamedPic(ui, 142.0, 118.0, 359.0, 256.0, ART_CONFIRM_FRAME);
    UI_DrawProportionalString(ui, 320, 204, (*s_confirm).question, (*s_confirm).style, color_red.as_ptr().cast_mut());
    UI_DrawProportionalString(
        ui,
        (*s_confirm).slashX,
        265,
        c!("/"),
        UI_LEFT | UI_INVERSE,
        color_red.as_ptr().cast_mut(),
    );

    Menu_Draw(ui, &mut (*s_confirm).menu);

    if let Some(draw) = (*s_confirm).draw {
        draw(ui);
    }
}

/*
=================
ConfirmMenu_Cache
=================
*/
pub unsafe fn ConfirmMenu_Cache() {
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_CONFIRM_FRAME));
}

/// The YES / NO / OK button.
unsafe fn ConfirmMenu_Button(t: *mut menutext_s, id: c_int, x: c_int, y: c_int, string: *const c_char) {
    (*t).generic.type_ = MTYPE_PTEXT;
    (*t).generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    (*t).generic.callback = Some(ConfirmMenu_Event);
    (*t).generic.id = id;
    (*t).generic.x = x;
    (*t).generic.y = y;
    (*t).string = string as *mut c_char;
    (*t).color = color_red.as_ptr().cast_mut();
    (*t).style = UI_LEFT;
}

/*
=================
UI_ConfirmMenu_Stlye
=================
*/
pub unsafe fn UI_ConfirmMenu_Style(
    ui: &mut Ui,
    question: *const c_char,
    style: c_int,
    draw: Option<unsafe fn(&mut Ui)>,
    action: Option<unsafe fn(&mut Ui, result: qboolean)>,
) {
    let mut cstate: uiClientState_t = std::mem::zeroed();
    let n1: c_int;
    let n2: c_int;
    let n3: c_int;
    let l1: c_int;
    let l2: c_int;
    let l3: c_int;

    // zero set all our globals
    let mut s_confirm_box: Box<confirmMenu_t> = Box::<confirmMenu_t>::new_zeroed().assume_init();
    let s_confirm: *mut confirmMenu_t = &mut *s_confirm_box;

    ConfirmMenu_Cache();

    n1 = UI_ProportionalStringWidth(c!("YES/NO"));
    n2 = UI_ProportionalStringWidth(c!("YES")) + PROP_GAP_WIDTH;
    n3 = UI_ProportionalStringWidth(c!("/")) + PROP_GAP_WIDTH;
    l1 = 320 - (n1 / 2);
    l2 = l1 + n2;
    l3 = l2 + n3;
    (*s_confirm).slashX = l2;

    (*s_confirm).question = question;
    (*s_confirm).draw = draw;
    (*s_confirm).action = action;
    (*s_confirm).style = style;

    (*s_confirm).menu.draw = Some(ConfirmMenu_Draw);
    (*s_confirm).menu.key = Some(ConfirmMenu_Key);
    (*s_confirm).menu.wrapAround = qtrue;

    trap_GetClientState(&mut cstate);
    if (cstate.connState as c_int) >= CA_CONNECTED as c_int {
        (*s_confirm).menu.fullscreen = qfalse;
    } else {
        (*s_confirm).menu.fullscreen = qtrue;
    }

    ConfirmMenu_Button(&mut (*s_confirm).yes, ID_CONFIRM_YES, l1, 264, c!("YES"));

    ConfirmMenu_Button(&mut (*s_confirm).no, ID_CONFIRM_NO, l3, 264, c!("NO"));

    Menu_AddItem(&mut (*s_confirm).menu, addr_of_mut!((*s_confirm).yes) as *mut c_void);
    Menu_AddItem(&mut (*s_confirm).menu, addr_of_mut!((*s_confirm).no) as *mut c_void);

    UI_PushMenu(ui, Menu::from(s_confirm_box));

    Menu_SetCursorToItem(ui, &mut (*s_confirm).menu, addr_of_mut!((*s_confirm).no) as *mut c_void);
}

/*
=================
UI_ConfirmMenu
=================
*/
pub unsafe fn UI_ConfirmMenu(
    ui: &mut Ui,
    question: *const c_char,
    draw: Option<unsafe fn(&mut Ui)>,
    action: Option<unsafe fn(&mut Ui, result: qboolean)>,
) {
    UI_ConfirmMenu_Style(ui, question, UI_CENTER | UI_INVERSE, draw, action);
}

/*
=================
UI_Message
hacked over from Confirm stuff
=================
*/
pub unsafe fn UI_Message(ui: &mut Ui, lines: *mut *const c_char) {
    let mut cstate: uiClientState_t = std::mem::zeroed();
    let n1: c_int;
    let l1: c_int;

    // zero set all our globals
    let mut s_confirm_box: Box<confirmMenu_t> = Box::<confirmMenu_t>::new_zeroed().assume_init();
    let s_confirm: *mut confirmMenu_t = &mut *s_confirm_box;

    ConfirmMenu_Cache();

    n1 = UI_ProportionalStringWidth(c!("OK"));
    l1 = 320 - (n1 / 2);

    (*s_confirm).lines = lines;
    (*s_confirm).style = UI_CENTER | UI_INVERSE | UI_SMALLFONT;

    (*s_confirm).menu.draw = Some(MessageMenu_Draw);
    (*s_confirm).menu.key = Some(ConfirmMenu_Key);
    (*s_confirm).menu.wrapAround = qtrue;

    trap_GetClientState(&mut cstate);
    if (cstate.connState as c_int) >= CA_CONNECTED as c_int {
        (*s_confirm).menu.fullscreen = qfalse;
    } else {
        (*s_confirm).menu.fullscreen = qtrue;
    }

    ConfirmMenu_Button(&mut (*s_confirm).yes, ID_CONFIRM_YES, l1, 280, c!("OK"));

    Menu_AddItem(&mut (*s_confirm).menu, addr_of_mut!((*s_confirm).yes) as *mut c_void);

    UI_PushMenu(ui, Menu::from(s_confirm_box));

    Menu_SetCursorToItem(ui, &mut (*s_confirm).menu, addr_of_mut!((*s_confirm).yes) as *mut c_void);
}

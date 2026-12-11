//! ui_confirm.c: the confirmation menu (and UI_Message, hacked over from it).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

const ART_CONFIRM_FRAME: &CStr = c"menu/art/cut_frame";

const ID_CONFIRM_NO: c_int = 10;
const ID_CONFIRM_YES: c_int = 11;

#[derive(Copy, Clone)]
pub struct confirmMenu_t {
    pub menu: menuframework_s,

    no: menutext_s,
    yes: menutext_s,

    slashX: c_int,
    question: Option<&'static CStr>,
    draw: Option<fn(&mut Ui)>,
    action: Option<fn(&mut Ui, result: qboolean)>,

    style: c_int,
    lines: Option<&'static [&'static CStr]>,
}
q3zero::zeroable!(confirmMenu_t);
menu_items! { confirmMenu_t { no: Text, yes: Text } }

/*
=================
ConfirmMenu_Event
=================
*/
fn ConfirmMenu_Event(ui: &mut Ui, m: &mut dyn MenuItems, id: ItemId, event: c_int) {
    let result: qboolean;

    if event != QM_ACTIVATED {
        return;
    }

    UI_PopMenu(ui);

    if m.common(id).id == ID_CONFIRM_NO {
        result = qfalse;
    } else {
        result = qtrue;
    }

    if let Some(action) = m.state::<confirmMenu_t>().action {
        action(ui, result);
    }
}

/*
=================
ConfirmMenu_Key
=================
*/
fn ConfirmMenu_Key(ui: &mut Ui, m: &mut dyn MenuItems, mut key: c_int) -> sfxHandle_t {
    match key as keyNum_t {
        K_KP_LEFTARROW | K_LEFTARROW | K_KP_RIGHTARROW | K_RIGHTARROW => {
            key = K_TAB as c_int;
        }

        0x6e /* 'n' */ | 0x4e /* 'N' */ => {
            ConfirmMenu_Event(ui, m, confirmMenu_t::no, QM_ACTIVATED);
        }

        0x79 /* 'y' */ | 0x59 /* 'Y' */ => {
            ConfirmMenu_Event(ui, m, confirmMenu_t::yes, QM_ACTIVATED);
        }
        _ => {}
    }

    Menu_DefaultKey(ui, m, key)
}

/*
=================
MessaheMenu_Draw
=================
*/
fn MessageMenu_Draw(ui: &mut Ui, m: &mut dyn MenuItems) {
    let s_confirm = m.state::<confirmMenu_t>();
    let (lines, style, draw) = (s_confirm.lines, s_confirm.style, s_confirm.draw);
    let mut y: c_int;

    UI_DrawNamedPic(ui, 142.0, 118.0, 359.0, 256.0, ART_CONFIRM_FRAME);

    y = 188;
    for line in lines.unwrap_or(&[]) {
        UI_DrawProportionalString(ui, 320, y, line, style, &color_red);
        y += 18;
    }

    Menu_Draw(ui, m);

    if let Some(draw) = draw {
        draw(ui);
    }
}

/*
=================
ConfirmMenu_Draw
=================
*/
fn ConfirmMenu_Draw(ui: &mut Ui, m: &mut dyn MenuItems) {
    let s_confirm = m.state::<confirmMenu_t>();
    let (question, style, slashX, draw) = (s_confirm.question, s_confirm.style, s_confirm.slashX, s_confirm.draw);
    UI_DrawNamedPic(ui, 142.0, 118.0, 359.0, 256.0, ART_CONFIRM_FRAME);
    UI_DrawProportionalString(ui, 320, 204, question.unwrap(), style, &color_red);
    UI_DrawProportionalString(ui, slashX, 265, c"/", UI_LEFT | UI_INVERSE, &color_red);

    Menu_Draw(ui, m);

    if let Some(draw) = draw {
        draw(ui);
    }
}

/*
=================
ConfirmMenu_Cache
=================
*/
pub fn ConfirmMenu_Cache(_ui: &mut Ui) {
    trap_R_RegisterShaderNoMip(ART_CONFIRM_FRAME);
}

/// The YES / NO / OK button.
fn ConfirmMenu_Button(t: &mut menutext_s, id: c_int, x: c_int, y: c_int, string: &'static CStr) {
    t.generic.type_ = MTYPE_PTEXT;
    t.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    t.generic.callback = Some(ConfirmMenu_Event);
    t.generic.id = id;
    t.generic.x = x;
    t.generic.y = y;
    t.string = ItemStr::Static(string);
    t.color = Some(&color_red);
    t.style = UI_LEFT;
}

/*
=================
UI_ConfirmMenu_Stlye
=================
*/
pub fn UI_ConfirmMenu_Style(
    ui: &mut Ui,
    question: &'static CStr,
    style: c_int,
    draw: Option<fn(&mut Ui)>,
    action: Option<fn(&mut Ui, result: qboolean)>,
) {
    let mut cstate: uiClientState_t = q3zero::zeroed();
    let n1: c_int;
    let n2: c_int;
    let n3: c_int;
    let l1: c_int;
    let l2: c_int;
    let l3: c_int;

    // zero set all our globals
    let mut s_confirm: Box<confirmMenu_t> = Box::new(q3zero::zeroed());

    ConfirmMenu_Cache(ui);

    n1 = UI_ProportionalStringWidth(c"YES/NO");
    n2 = UI_ProportionalStringWidth(c"YES") + PROP_GAP_WIDTH;
    n3 = UI_ProportionalStringWidth(c"/") + PROP_GAP_WIDTH;
    l1 = 320 - (n1 / 2);
    l2 = l1 + n2;
    l3 = l2 + n3;
    s_confirm.slashX = l2;

    s_confirm.question = Some(question);
    s_confirm.draw = draw;
    s_confirm.action = action;
    s_confirm.style = style;

    s_confirm.menu.draw = Some(ConfirmMenu_Draw);
    s_confirm.menu.key = Some(ConfirmMenu_Key);
    s_confirm.menu.wrapAround = qtrue;

    trap_GetClientState(&mut cstate);
    if (cstate.connState as c_int) >= CA_CONNECTED as c_int {
        s_confirm.menu.fullscreen = qfalse;
    } else {
        s_confirm.menu.fullscreen = qtrue;
    }

    ConfirmMenu_Button(&mut s_confirm.yes, ID_CONFIRM_YES, l1, 264, c"YES");

    ConfirmMenu_Button(&mut s_confirm.no, ID_CONFIRM_NO, l3, 264, c"NO");

    Menu_AddItem(&mut *s_confirm, confirmMenu_t::yes);
    Menu_AddItem(&mut *s_confirm, confirmMenu_t::no);

    UI_PushMenu(ui, Menu::from(s_confirm));

    ui.with_top(|ui, m| Menu_SetCursorToItem(ui, m, confirmMenu_t::no));
}

/*
=================
UI_ConfirmMenu
=================
*/
pub fn UI_ConfirmMenu(
    ui: &mut Ui,
    question: &'static CStr,
    draw: Option<fn(&mut Ui)>,
    action: Option<fn(&mut Ui, result: qboolean)>,
) {
    UI_ConfirmMenu_Style(ui, question, UI_CENTER | UI_INVERSE, draw, action);
}

/*
=================
UI_Message
hacked over from Confirm stuff
=================
*/
pub fn UI_Message(ui: &mut Ui, lines: &'static [&'static CStr]) {
    let mut cstate: uiClientState_t = q3zero::zeroed();
    let n1: c_int;
    let l1: c_int;

    // zero set all our globals
    let mut s_confirm: Box<confirmMenu_t> = Box::new(q3zero::zeroed());

    ConfirmMenu_Cache(ui);

    n1 = UI_ProportionalStringWidth(c"OK");
    l1 = 320 - (n1 / 2);

    s_confirm.lines = Some(lines);
    s_confirm.style = UI_CENTER | UI_INVERSE | UI_SMALLFONT;

    s_confirm.menu.draw = Some(MessageMenu_Draw);
    s_confirm.menu.key = Some(ConfirmMenu_Key);
    s_confirm.menu.wrapAround = qtrue;

    trap_GetClientState(&mut cstate);
    if (cstate.connState as c_int) >= CA_CONNECTED as c_int {
        s_confirm.menu.fullscreen = qfalse;
    } else {
        s_confirm.menu.fullscreen = qtrue;
    }

    ConfirmMenu_Button(&mut s_confirm.yes, ID_CONFIRM_YES, l1, 280, c"OK");

    Menu_AddItem(&mut *s_confirm, confirmMenu_t::yes);

    UI_PushMenu(ui, Menu::from(s_confirm));

    ui.with_top(|ui, m| Menu_SetCursorToItem(ui, m, confirmMenu_t::yes));
}

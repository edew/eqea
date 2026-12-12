//! ui_qmenu.c: Quake's menu framework system.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use std::borrow::Cow;
use super::*;

/// The framework's sounds and slider shaders (Menu_Cache)
pub struct QMenu {
    pub menu_in_sound: sfxHandle_t,
    pub menu_move_sound: sfxHandle_t,
    pub menu_out_sound: sfxHandle_t,
    pub menu_buzz_sound: sfxHandle_t,
    pub menu_null_sound: sfxHandle_t,
    pub weaponChangeSound: sfxHandle_t,
    pub sliderBar: qhandle_t,
    pub sliderButton_0: qhandle_t,
    pub sliderButton_1: qhandle_t,
}

impl QMenu {
    pub const fn new() -> QMenu {
        QMenu {
            menu_in_sound: 0,
            menu_move_sound: 0,
            menu_out_sound: 0,
            menu_buzz_sound: 0,
            menu_null_sound: 0,
            weaponChangeSound: 0,
            sliderBar: 0,
            sliderButton_0: 0,
            sliderButton_1: 0,
        }
    }
}

pub static menu_text_color: vec4_t = [1.0, 1.0, 1.0, 1.0];
pub static color_black: vec4_t = [0.00, 0.00, 0.00, 1.00];
pub static color_white: vec4_t = [1.00, 1.00, 1.00, 1.00];
pub static color_yellow: vec4_t = [1.00, 1.00, 0.00, 1.00];
pub static color_orange: vec4_t = [1.00, 0.43, 0.00, 1.00];
pub static color_red: vec4_t = [1.00, 0.00, 0.00, 1.00];

// current color scheme
pub static pulse_color: vec4_t = [1.00, 1.00, 1.00, 1.00];
pub static text_color_disabled: vec4_t = [0.50, 0.50, 0.50, 1.00]; // light gray
pub static text_color_normal: vec4_t = [1.00, 0.43, 0.00, 1.00]; // light orange
pub static text_color_highlight: vec4_t = [1.00, 1.00, 0.00, 1.00]; // bright yellow
pub static listbar_color: vec4_t = [1.00, 0.43, 0.00, 0.30]; // transluscent orange

/// The callback of an item, called with the menu and the item (the C's
/// `self`). False if the item has none.
fn callback(ui: &mut Ui, m: &mut dyn MenuItems, id: ItemId, notification: c_int) -> bool {
    match m.common(id).callback {
        Some(cb) => {
            cb(ui, m, id, notification);
            true
        }
        None => false,
    }
}

/// An item's colour (the C's NULL draws white)
fn color_or_white(c: Option<&'static vec4_t>) -> &'static vec4_t {
    c.unwrap_or(&color_white)
}

/*
=================
Text_Init
=================
*/
fn Text_Init(m: &mut dyn MenuItems, id: ItemId) {
    m.item(id).text().generic.flags |= QMF_INACTIVE;
}

/*
=================
Text_Draw
=================
*/
fn Text_Draw(ui: &mut Ui, m: &mut dyn MenuItems, id: ItemId) {
    let t = *m.item(id).text();
    let mut buff = [0 as c_char; 512];
    let color: &vec4_t;

    let x = t.generic.x;
    let y = t.generic.y;

    buff[0] = 0;

    // possible label
    if let Some(name) = m.str(t.generic.name) {
        Q_strncpyz(&mut buff, &name);
    }

    // possible value
    if let Some(string) = m.str(t.string) {
        Q_strcat(&mut buff, &string);
    }

    if t.generic.flags & QMF_GRAYED != 0 {
        color = &text_color_disabled;
    } else {
        color = color_or_white(t.color);
    }

    UI_DrawString(ui, x, y, &cstr(&buff), t.style, color);
}

/*
=================
BText_Init
=================
*/
fn BText_Init(m: &mut dyn MenuItems, id: ItemId) {
    m.item(id).text().generic.flags |= QMF_INACTIVE;
}

/*
=================
BText_Draw
=================
*/
fn BText_Draw(ui: &mut Ui, m: &mut dyn MenuItems, id: ItemId) {
    let t = *m.item(id).text();
    let color: &vec4_t;

    let x = t.generic.x;
    let y = t.generic.y;

    if t.generic.flags & QMF_GRAYED != 0 {
        color = &text_color_disabled;
    } else {
        color = color_or_white(t.color);
    }

    if let Some(string) = m.str(t.string) {
        UI_DrawBannerString(ui, x, y, &string, t.style, color);
    }
}

/*
=================
PText_Init
=================
*/
fn PText_Init(m: &mut dyn MenuItems, id: ItemId) {
    let t = *m.item(id).text();
    let mut x: c_int;
    let y: c_int;
    let w: c_int;
    let h: c_int;
    let sizeScale: f32;

    sizeScale = UI_ProportionalSizeScale(t.style);

    x = t.generic.x;
    y = t.generic.y;
    w = c_ftoi(UI_ProportionalStringWidth(&m.str(t.string).unwrap_or(Cow::Borrowed(c""))) as f32 * sizeScale);
    h = c_ftoi(PROP_HEIGHT as f32 * sizeScale);

    if t.generic.flags & QMF_RIGHT_JUSTIFY != 0 {
        x -= w;
    } else if t.generic.flags & QMF_CENTER_JUSTIFY != 0 {
        x -= w / 2;
    }

    let t = m.item(id).text();
    t.generic.left = c_ftoi(x as f32 - PROP_GAP_WIDTH as f32 * sizeScale);
    t.generic.right = c_ftoi((x + w) as f32 + PROP_GAP_WIDTH as f32 * sizeScale);
    t.generic.top = y;
    t.generic.bottom = y + h;
}

/*
=================
PText_Draw
=================
*/
fn PText_Draw(ui: &mut Ui, m: &mut dyn MenuItems, id: ItemId) {
    let t = *m.item(id).text();
    let x: c_int;
    let y: c_int;
    let color: &vec4_t;
    let mut style: c_int;

    x = t.generic.x;
    y = t.generic.y;

    if t.generic.flags & QMF_GRAYED != 0 {
        color = &text_color_disabled;
    } else {
        color = color_or_white(t.color);
    }

    style = t.style;
    if t.generic.flags & QMF_PULSEIFFOCUS != 0 {
        if Menu_ItemAtCursor(m.frame()) == Some(id) {
            style |= UI_PULSE;
        } else {
            style |= UI_INVERSE;
        }
    }

    UI_DrawProportionalString(ui, x, y, &m.str(t.string).unwrap_or(Cow::Borrowed(c"")), style, color);
}

/*
=================
Bitmap_Init
=================
*/
pub fn Bitmap_Init(m: &mut dyn MenuItems, id: ItemId) {
    let b = m.item(id).bitmap();
    let mut x: c_int;
    let y: c_int;
    let mut w: c_int;
    let mut h: c_int;

    x = b.generic.x;
    y = b.generic.y;
    w = b.width;
    h = b.height;
    if w < 0 {
        w = -w;
    }
    if h < 0 {
        h = -h;
    }

    if b.generic.flags & QMF_RIGHT_JUSTIFY != 0 {
        x = x - w;
    } else if b.generic.flags & QMF_CENTER_JUSTIFY != 0 {
        x = x - w / 2;
    }

    b.generic.left = x;
    b.generic.right = x + w;
    b.generic.top = y;
    b.generic.bottom = y + h;

    b.shader = 0;
    b.focusshader = 0;
}

/*
=================
Bitmap_Draw
=================
*/
pub fn Bitmap_Draw(ui: &mut Ui, m: &mut dyn MenuItems, id: ItemId) {
    let mut b = *m.item(id).bitmap();
    let mut x: f32;
    let y: f32;
    let w: f32;
    let h: f32;
    let mut tempcolor: vec4_t;

    x = b.generic.x as f32;
    y = b.generic.y as f32;
    w = b.width as f32;
    h = b.height as f32;

    if b.generic.flags & QMF_RIGHT_JUSTIFY != 0 {
        x = x - w;
    } else if b.generic.flags & QMF_CENTER_JUSTIFY != 0 {
        x = x - w / 2.0;
    }

    // used to refresh shader
    if let Some(name) = m.str(b.generic.name) {
        if b.shader == 0 {
            b.shader = trap_R_RegisterShaderNoMip(&name);
            if b.shader == 0 {
                if let Some(errorpic) = b.errorpic {
                    b.shader = trap_R_RegisterShaderNoMip(errorpic);
                }
            }
        }
    }

    if let Some(focuspic) = b.focuspic {
        if b.focusshader == 0 {
            b.focusshader = trap_R_RegisterShaderNoMip(focuspic);
        }
    }

    {
        let it = m.item(id).bitmap();
        it.shader = b.shader;
        it.focusshader = b.focusshader;
    }

    if b.generic.flags & QMF_GRAYED != 0 {
        if b.shader != 0 {
            trap_R_SetColor(Some(&colorMdGrey));
            UI_DrawHandlePic(ui, x, y, w, h, b.shader);
            trap_R_SetColor(None);
        }
    } else {
        if b.shader != 0 {
            UI_DrawHandlePic(ui, x, y, w, h, b.shader);
        }

        // bk001204 - parentheses
        if ((b.generic.flags & QMF_PULSE) != 0 || (b.generic.flags & QMF_PULSEIFFOCUS) != 0)
            && (Menu_ItemAtCursor(m.frame()) == Some(id))
        {
            if let Some(focuscolor) = b.focuscolor {
                tempcolor = [0.0; 4];
                tempcolor[0] = focuscolor[0];
                tempcolor[1] = focuscolor[1];
                tempcolor[2] = focuscolor[2];
            } else {
                // the C wrote the alpha into pulse_color itself; nothing
                // else reads it, so a copy draws the same
                tempcolor = pulse_color;
            }
            tempcolor[3] = 0.5 + 0.5 * sin((ui.uis.realtime / PULSE_DIVISOR) as f32);

            trap_R_SetColor(Some(&tempcolor));
            UI_DrawHandlePic(ui, x, y, w, h, b.focusshader);
            trap_R_SetColor(None);
        } else if (b.generic.flags & QMF_HIGHLIGHT) != 0
            || ((b.generic.flags & QMF_HIGHLIGHT_IF_FOCUS) != 0 && (Menu_ItemAtCursor(m.frame()) == Some(id)))
        {
            if let Some(focuscolor) = b.focuscolor {
                trap_R_SetColor(Some(focuscolor));
                UI_DrawHandlePic(ui, x, y, w, h, b.focusshader);
                trap_R_SetColor(None);
            } else {
                UI_DrawHandlePic(ui, x, y, w, h, b.focusshader);
            }
        }
    }
}

/*
=================
Action_Init
=================
*/
fn Action_Init(m: &mut dyn MenuItems, id: ItemId) {
    let name = m.common(id).name;
    let len: c_int;

    // calculate bounds
    if let Some(name) = m.str(name) {
        len = name.to_bytes().len() as c_int;
    } else {
        len = 0;
    }

    // left justify text
    let a = m.item(id).action();
    a.generic.left = a.generic.x;
    a.generic.right = a.generic.x + len * BIGCHAR_WIDTH;
    a.generic.top = a.generic.y;
    a.generic.bottom = a.generic.y + BIGCHAR_HEIGHT;
}

/*
=================
Action_Draw
=================
*/
fn Action_Draw(ui: &mut Ui, m: &mut dyn MenuItems, id: ItemId) {
    let a = *m.item(id).action();
    let cursor = m.frame().cursor;
    let x: c_int;
    let y: c_int;
    let mut style: c_int;
    let mut color: &vec4_t;

    style = 0;
    color = &menu_text_color;
    if a.generic.flags & QMF_GRAYED != 0 {
        color = &text_color_disabled;
    } else if (a.generic.flags & QMF_PULSEIFFOCUS) != 0 && (cursor == a.generic.menuPosition) {
        color = &text_color_highlight;
        style = UI_PULSE;
    } else if (a.generic.flags & QMF_HIGHLIGHT_IF_FOCUS) != 0 && (cursor == a.generic.menuPosition) {
        color = &text_color_highlight;
    } else if a.generic.flags & QMF_BLINK != 0 {
        style = UI_BLINK;
        color = &text_color_highlight;
    }

    x = a.generic.x;
    y = a.generic.y;

    if let Some(name) = m.str(a.generic.name) {
        UI_DrawString(ui, x, y, &name, UI_LEFT | style, color);
    }

    if cursor == a.generic.menuPosition {
        // draw cursor
        UI_DrawChar(ui, x - BIGCHAR_WIDTH, y, 13, UI_LEFT | UI_BLINK, color);
    }
}

/*
=================
RadioButton_Init
=================
*/
fn RadioButton_Init(m: &mut dyn MenuItems, id: ItemId) {
    let name = m.common(id).name;
    let len: c_int;

    // calculate bounds
    if let Some(name) = m.str(name) {
        len = name.to_bytes().len() as c_int;
    } else {
        len = 0;
    }

    let rb = m.item(id).radiobutton();
    rb.generic.left = rb.generic.x - (len + 1) * SMALLCHAR_WIDTH;
    rb.generic.right = rb.generic.x + 6 * SMALLCHAR_WIDTH;
    rb.generic.top = rb.generic.y;
    rb.generic.bottom = rb.generic.y + SMALLCHAR_HEIGHT;
}

/*
=================
RadioButton_Key
=================
*/
fn RadioButton_Key(ui: &mut Ui, m: &mut dyn MenuItems, id: ItemId, key: c_int) -> sfxHandle_t {
    let toggle = match key as keyNum_t {
        K_MOUSE1 => m.common(id).flags & QMF_HASMOUSEFOCUS != 0,

        K_JOY1 | K_JOY2 | K_JOY3 | K_JOY4 | K_ENTER | K_KP_ENTER | K_KP_LEFTARROW | K_LEFTARROW | K_KP_RIGHTARROW
        | K_RIGHTARROW => true,

        _ => false,
    };
    if toggle {
        let rb = m.item(id).radiobutton();
        rb.curvalue = (rb.curvalue == 0) as c_int;
        callback(ui, m, id, QM_ACTIVATED);

        return ui.qm.menu_move_sound;
    }

    // key not handled
    0
}

/*
=================
RadioButton_Draw
=================
*/
fn RadioButton_Draw(ui: &mut Ui, m: &mut dyn MenuItems, id: ItemId) {
    let rb = *m.item(id).radiobutton();
    let x: c_int;
    let y: c_int;
    let color: &vec4_t;
    let style: c_int;
    let focus: bool;

    x = rb.generic.x;
    y = rb.generic.y;

    focus = m.frame().cursor == rb.generic.menuPosition;

    if rb.generic.flags & QMF_GRAYED != 0 {
        color = &text_color_disabled;
        style = UI_LEFT | UI_SMALLFONT;
    } else if focus {
        color = &text_color_highlight;
        style = UI_LEFT | UI_PULSE | UI_SMALLFONT;
    } else {
        color = &text_color_normal;
        style = UI_LEFT | UI_SMALLFONT;
    }

    if focus {
        // draw cursor
        UI_FillRect(
            ui,
            rb.generic.left as f32,
            rb.generic.top as f32,
            (rb.generic.right - rb.generic.left + 1) as f32,
            (rb.generic.bottom - rb.generic.top + 1) as f32,
            &listbar_color,
        );
        UI_DrawChar(ui, x, y, 13, UI_CENTER | UI_BLINK | UI_SMALLFONT, color);
    }

    if let Some(name) = m.str(rb.generic.name) {
        UI_DrawString(ui, x - SMALLCHAR_WIDTH, y, &name, UI_RIGHT | UI_SMALLFONT, color);
    }

    if rb.curvalue == 0 {
        UI_DrawHandlePic(ui, (x + SMALLCHAR_WIDTH) as f32, (y + 2) as f32, 16.0, 16.0, ui.uis.rb_off);
        UI_DrawString(ui, x + SMALLCHAR_WIDTH + 16, y, c"off", style, color);
    } else {
        UI_DrawHandlePic(ui, (x + SMALLCHAR_WIDTH) as f32, (y + 2) as f32, 16.0, 16.0, ui.uis.rb_on);
        UI_DrawString(ui, x + SMALLCHAR_WIDTH + 16, y, c"on", style, color);
    }
}

/*
=================
Slider_Init
=================
*/
fn Slider_Init(m: &mut dyn MenuItems, id: ItemId) {
    let name = m.common(id).name;
    let len: c_int;

    // calculate bounds
    if let Some(name) = m.str(name) {
        len = name.to_bytes().len() as c_int;
    } else {
        len = 0;
    }

    let s = m.item(id).slider();
    s.generic.left = s.generic.x - (len + 1) * SMALLCHAR_WIDTH;
    s.generic.right = s.generic.x + (SLIDER_RANGE + 2 + 1) * SMALLCHAR_WIDTH;
    s.generic.top = s.generic.y;
    s.generic.bottom = s.generic.y + SMALLCHAR_HEIGHT;
}

/*
=================
Slider_Key
=================
*/
fn Slider_Key(ui: &mut Ui, m: &mut dyn MenuItems, id: ItemId, key: c_int) -> sfxHandle_t {
    let s = m.item(id).slider();
    let sound: sfxHandle_t;
    let x: c_int;
    let oldvalue: c_int;

    match key as keyNum_t {
        K_MOUSE1 => {
            x = ui.uis.cursorx - s.generic.x - 2 * SMALLCHAR_WIDTH;
            oldvalue = c_ftoi(s.curvalue);
            s.curvalue = (x as f32 / (SLIDER_RANGE * SMALLCHAR_WIDTH) as f32) * (s.maxvalue - s.minvalue) + s.minvalue;

            if s.curvalue < s.minvalue {
                s.curvalue = s.minvalue;
            } else if s.curvalue > s.maxvalue {
                s.curvalue = s.maxvalue;
            }
            if s.curvalue != oldvalue as f32 {
                sound = ui.qm.menu_move_sound;
            } else {
                sound = 0;
            }
        }

        K_KP_LEFTARROW | K_LEFTARROW => {
            if s.curvalue > s.minvalue {
                s.curvalue -= 1.0;
                sound = ui.qm.menu_move_sound;
            } else {
                sound = ui.qm.menu_buzz_sound;
            }
        }

        K_KP_RIGHTARROW | K_RIGHTARROW => {
            if s.curvalue < s.maxvalue {
                s.curvalue += 1.0;
                sound = ui.qm.menu_move_sound;
            } else {
                sound = ui.qm.menu_buzz_sound;
            }
        }

        _ => {
            // key not handled
            sound = 0;
        }
    }

    if sound != 0 {
        callback(ui, m, id, QM_ACTIVATED);
    }

    sound
}

/*
=================
Slider_Draw
=================
*/
fn Slider_Draw(ui: &mut Ui, m: &mut dyn MenuItems, id: ItemId) {
    let mut s = *m.item(id).slider();
    let x: c_int;
    let y: c_int;
    let style: c_int;
    let color: &vec4_t;
    let button: c_int;
    let focus: bool;

    x = s.generic.x;
    y = s.generic.y;
    focus = m.frame().cursor == s.generic.menuPosition;

    if s.generic.flags & QMF_GRAYED != 0 {
        color = &text_color_disabled;
        style = UI_SMALLFONT;
    } else if focus {
        color = &text_color_highlight;
        style = UI_SMALLFONT | UI_PULSE;
    } else {
        color = &text_color_normal;
        style = UI_SMALLFONT;
    }

    // draw label
    if let Some(name) = m.str(s.generic.name) {
        UI_DrawString(ui, x - SMALLCHAR_WIDTH, y, &name, UI_RIGHT | style, color);
    }

    // draw slider
    UI_SetColor(Some(color));
    UI_DrawHandlePic(ui, (x + SMALLCHAR_WIDTH) as f32, y as f32, 96.0, 16.0, ui.qm.sliderBar);
    UI_SetColor(None);

    // clamp thumb
    if s.maxvalue > s.minvalue {
        s.range = (s.curvalue - s.minvalue) / (s.maxvalue - s.minvalue);
        if s.range < 0.0 {
            s.range = 0.0;
        } else if s.range > 1.0 {
            s.range = 1.0;
        }
    } else {
        s.range = 0.0;
    }
    m.item(id).slider().range = s.range;

    // draw thumb
    if style & UI_PULSE != 0 {
        button = ui.qm.sliderButton_1;
    } else {
        button = ui.qm.sliderButton_0;
    }

    UI_DrawHandlePic(
        ui,
        (c_ftoi((x + 2 * SMALLCHAR_WIDTH) as f32 + ((SLIDER_RANGE - 1) * SMALLCHAR_WIDTH) as f32 * s.range) - 2) as f32,
        (y - 2) as f32,
        12.0,
        20.0,
        button,
    );
}

/*
=================
SpinControl_Init
=================
*/
fn SpinControl_Init(m: &mut dyn MenuItems, id: ItemId) {
    let s0 = *m.item(id).list();
    let mut len: c_int;
    let mut l: c_int;
    let mut numitems: c_int;

    if let Some(name) = m.str(s0.generic.name) {
        len = name.to_bytes().len() as c_int * SMALLCHAR_WIDTH;
    } else {
        len = 0;
    }

    let left = s0.generic.x - SMALLCHAR_WIDTH - len;

    // the names end where the C's NULL was: a constant table's length; a
    // table of the menu's own has its count in numitems, set by the menu
    numitems = match s0.itemnames {
        ItemNames::Static(t) => t.len() as c_int,
        _ => s0.numitems,
    };
    len = 0;
    let mut i = 0;
    while i < numitems {
        l = m.item_name(s0.itemnames, i as usize).to_bytes().len() as c_int;
        if l > len {
            len = l;
        }
        i += 1;
    }
    numitems = numitems.max(0);

    let s = m.item(id).list();
    s.generic.left = left;
    s.numitems = numitems;
    s.generic.top = s.generic.y;
    s.generic.right = s.generic.x + (len + 1) * SMALLCHAR_WIDTH;
    s.generic.bottom = s.generic.y + SMALLCHAR_HEIGHT;
}

/*
=================
SpinControl_Key
=================
*/
fn SpinControl_Key(ui: &mut Ui, m: &mut dyn MenuItems, id: ItemId, key: c_int) -> sfxHandle_t {
    let s = m.item(id).list();
    let mut sound: sfxHandle_t;

    sound = 0;
    match key as keyNum_t {
        K_MOUSE1 => {
            s.curvalue += 1;
            if s.curvalue >= s.numitems {
                s.curvalue = 0;
            }
            sound = ui.qm.menu_move_sound;
        }

        K_KP_LEFTARROW | K_LEFTARROW => {
            if s.curvalue > 0 {
                s.curvalue -= 1;
                sound = ui.qm.menu_move_sound;
            } else {
                sound = ui.qm.menu_buzz_sound;
            }
        }

        K_KP_RIGHTARROW | K_RIGHTARROW => {
            if s.curvalue < s.numitems - 1 {
                s.curvalue += 1;
                sound = ui.qm.menu_move_sound;
            } else {
                sound = ui.qm.menu_buzz_sound;
            }
        }
        _ => {}
    }

    if sound != 0 {
        callback(ui, m, id, QM_ACTIVATED);
    }

    sound
}

/*
=================
SpinControl_Draw
=================
*/
fn SpinControl_Draw(ui: &mut Ui, m: &mut dyn MenuItems, id: ItemId) {
    let s = *m.item(id).list();
    let color: &vec4_t;
    let x: c_int;
    let y: c_int;
    let mut style: c_int;
    let focus: bool;

    x = s.generic.x;
    y = s.generic.y;

    style = UI_SMALLFONT;
    focus = m.frame().cursor == s.generic.menuPosition;

    if s.generic.flags & QMF_GRAYED != 0 {
        color = &text_color_disabled;
    } else if focus {
        color = &text_color_highlight;
        style |= UI_PULSE;
    } else if s.generic.flags & QMF_BLINK != 0 {
        color = &text_color_highlight;
        style |= UI_BLINK;
    } else {
        color = &text_color_normal;
    }

    if focus {
        // draw cursor
        UI_FillRect(
            ui,
            s.generic.left as f32,
            s.generic.top as f32,
            (s.generic.right - s.generic.left + 1) as f32,
            (s.generic.bottom - s.generic.top + 1) as f32,
            &listbar_color,
        );
        UI_DrawChar(ui, x, y, 13, UI_CENTER | UI_BLINK | UI_SMALLFONT, color);
    }

    if let Some(name) = m.str(s.generic.name) {
        UI_DrawString(ui, x - SMALLCHAR_WIDTH, y, &name, style | UI_RIGHT, color);
    }
    UI_DrawString(ui, x + SMALLCHAR_WIDTH, y, &m.item_name(s.itemnames, s.curvalue as usize), style | UI_LEFT, color);
}

/*
=================
ScrollList_Init
=================
*/
fn ScrollList_Init(m: &mut dyn MenuItems, id: ItemId) {
    let l = m.item(id).list();
    let w: c_int;

    l.oldvalue = 0;
    l.curvalue = 0;
    l.top = 0;

    if l.columns == 0 {
        l.columns = 1;
        l.seperation = 0;
    } else if l.seperation == 0 {
        l.seperation = 3;
    }

    w = ((l.width + l.seperation) * l.columns - l.seperation) * SMALLCHAR_WIDTH;

    l.generic.left = l.generic.x;
    l.generic.top = l.generic.y;
    l.generic.right = l.generic.x + w;
    l.generic.bottom = l.generic.y + l.height * SMALLCHAR_HEIGHT;

    if l.generic.flags & QMF_CENTER_JUSTIFY != 0 {
        l.generic.left -= w / 2;
        l.generic.right -= w / 2;
    }
}

/*
=================
ScrollList_Key
=================
*/
pub fn ScrollList_Key(ui: &mut Ui, m: &mut dyn MenuItems, id: ItemId, mut key: c_int) -> sfxHandle_t {
    let mut x: c_int;
    let y: c_int;
    let w: c_int;
    let mut j: c_int;
    let mut c: c_int;
    let cursorx: c_int;
    let cursory: c_int;
    let column: c_int;
    let index: c_int;

    match key as keyNum_t {
        K_MOUSE1 => {
            let l = m.item(id).list();
            if l.generic.flags & QMF_HASMOUSEFOCUS != 0 {
                // check scroll region
                x = l.generic.x;
                y = l.generic.y;
                w = ((l.width + l.seperation) * l.columns - l.seperation) * SMALLCHAR_WIDTH;
                if l.generic.flags & QMF_CENTER_JUSTIFY != 0 {
                    x -= w / 2;
                }
                if UI_CursorInRect(ui, x, y, w, l.height * SMALLCHAR_HEIGHT) != 0 {
                    cursorx = (ui.uis.cursorx - x) / SMALLCHAR_WIDTH;
                    column = cursorx / (l.width + l.seperation);
                    cursory = (ui.uis.cursory - y) / SMALLCHAR_HEIGHT;
                    index = column * l.height + cursory;
                    if l.top + index < l.numitems {
                        l.oldvalue = l.curvalue;
                        l.curvalue = l.top + index;

                        if l.oldvalue != l.curvalue && callback(ui, m, id, QM_GOTFOCUS) {
                            return ui.qm.menu_move_sound;
                        }
                    }
                }

                // absorbed, silent sound effect
                return ui.qm.menu_null_sound;
            }
        }

        K_KP_HOME | K_HOME => {
            let l = m.item(id).list();
            l.oldvalue = l.curvalue;
            l.curvalue = 0;
            l.top = 0;

            if l.oldvalue != l.curvalue && callback(ui, m, id, QM_GOTFOCUS) {
                return ui.qm.menu_move_sound;
            }
            return ui.qm.menu_buzz_sound;
        }

        K_KP_END | K_END => {
            let l = m.item(id).list();
            l.oldvalue = l.curvalue;
            l.curvalue = l.numitems - 1;
            if l.columns > 1 {
                c = (l.curvalue / l.height + 1) * l.height;
                l.top = c - (l.columns * l.height);
            } else {
                l.top = l.curvalue - (l.height - 1);
            }
            if l.top < 0 {
                l.top = 0;
            }

            if l.oldvalue != l.curvalue && callback(ui, m, id, QM_GOTFOCUS) {
                return ui.qm.menu_move_sound;
            }
            return ui.qm.menu_buzz_sound;
        }

        K_PGUP | K_KP_PGUP => {
            let l = m.item(id).list();
            if l.columns > 1 {
                return ui.qm.menu_null_sound;
            }

            if l.curvalue > 0 {
                l.oldvalue = l.curvalue;
                l.curvalue -= l.height - 1;
                if l.curvalue < 0 {
                    l.curvalue = 0;
                }
                l.top = l.curvalue;
                if l.top < 0 {
                    l.top = 0;
                }

                callback(ui, m, id, QM_GOTFOCUS);

                return ui.qm.menu_move_sound;
            }
            return ui.qm.menu_buzz_sound;
        }

        K_PGDN | K_KP_PGDN => {
            let l = m.item(id).list();
            if l.columns > 1 {
                return ui.qm.menu_null_sound;
            }

            if l.curvalue < l.numitems - 1 {
                l.oldvalue = l.curvalue;
                l.curvalue += l.height - 1;
                if l.curvalue > l.numitems - 1 {
                    l.curvalue = l.numitems - 1;
                }
                l.top = l.curvalue - (l.height - 1);
                if l.top < 0 {
                    l.top = 0;
                }

                callback(ui, m, id, QM_GOTFOCUS);

                return ui.qm.menu_move_sound;
            }
            return ui.qm.menu_buzz_sound;
        }

        K_KP_UPARROW | K_UPARROW => {
            let l = m.item(id).list();
            if l.curvalue == 0 {
                return ui.qm.menu_buzz_sound;
            }

            l.oldvalue = l.curvalue;
            l.curvalue -= 1;

            if l.curvalue < l.top {
                if l.columns == 1 {
                    l.top -= 1;
                } else {
                    l.top -= l.height;
                }
            }

            callback(ui, m, id, QM_GOTFOCUS);

            return ui.qm.menu_move_sound;
        }

        K_KP_DOWNARROW | K_DOWNARROW => {
            let l = m.item(id).list();
            if l.curvalue == l.numitems - 1 {
                return ui.qm.menu_buzz_sound;
            }

            l.oldvalue = l.curvalue;
            l.curvalue += 1;

            if l.curvalue >= l.top + l.columns * l.height {
                if l.columns == 1 {
                    l.top += 1;
                } else {
                    l.top += l.height;
                }
            }

            callback(ui, m, id, QM_GOTFOCUS);

            return ui.qm.menu_move_sound;
        }

        K_KP_LEFTARROW | K_LEFTARROW => {
            let l = m.item(id).list();
            if l.columns == 1 {
                return ui.qm.menu_null_sound;
            }

            if l.curvalue < l.height {
                return ui.qm.menu_buzz_sound;
            }

            l.oldvalue = l.curvalue;
            l.curvalue -= l.height;

            if l.curvalue < l.top {
                l.top -= l.height;
            }

            callback(ui, m, id, QM_GOTFOCUS);

            return ui.qm.menu_move_sound;
        }

        K_KP_RIGHTARROW | K_RIGHTARROW => {
            let l = m.item(id).list();
            if l.columns == 1 {
                return ui.qm.menu_null_sound;
            }

            c = l.curvalue + l.height;

            if c >= l.numitems {
                return ui.qm.menu_buzz_sound;
            }

            l.oldvalue = l.curvalue;
            l.curvalue = c;

            if l.curvalue > l.top + l.columns * l.height - 1 {
                l.top += l.height;
            }

            callback(ui, m, id, QM_GOTFOCUS);

            return ui.qm.menu_move_sound;
        }
        _ => {}
    }

    // cycle look for ascii key inside list items
    if Q_isprint(key) == 0 {
        return 0;
    }

    // force to lower for case insensitive compare
    if Q_isupper(key) != 0 {
        key -= b'A' as c_int - b'a' as c_int;
    }

    // iterate list items
    let l = *m.item(id).list();
    let mut i: c_int = 1;
    while i <= l.numitems {
        j = (l.curvalue + i) % l.numitems;
        c = chars(&m.item_name(l.itemnames, j as usize)).first().copied().unwrap_or(0) as c_int;
        if Q_isupper(c) != 0 {
            c -= b'A' as c_int - b'a' as c_int;
        }

        if c == key {
            // set current item, mimic windows listbox scroll behavior
            let l = m.item(id).list();
            if j < l.top {
                // behind top most item, set this as new top
                l.top = j;
            } else if j > l.top + l.height - 1 {
                // past end of list box, do page down
                l.top = (j + 1) - l.height;
            }

            if l.curvalue != j {
                l.oldvalue = l.curvalue;
                l.curvalue = j;
                callback(ui, m, id, QM_GOTFOCUS);
                return ui.qm.menu_move_sound;
            }

            return ui.qm.menu_buzz_sound;
        }
        i += 1;
    }

    ui.qm.menu_buzz_sound
}

/*
=================
ScrollList_Draw
=================
*/
pub fn ScrollList_Draw(ui: &mut Ui, m: &mut dyn MenuItems, id: ItemId) {
    let l = *m.item(id).list();
    let mut x: c_int;
    let mut u: c_int;
    let mut y: c_int;
    let mut base: c_int;
    let mut color: &vec4_t;
    let hasfocus: bool;
    let mut style: c_int;

    hasfocus = m.frame().cursor == l.generic.menuPosition;

    x = l.generic.x;
    let mut column: c_int = 0;
    while column < l.columns {
        y = l.generic.y;
        base = l.top + column * l.height;
        let mut i = base;
        while i < base + l.height {
            if i >= l.numitems {
                break;
            }

            if i == l.curvalue {
                u = x - 2;
                if l.generic.flags & QMF_CENTER_JUSTIFY != 0 {
                    u -= (l.width * SMALLCHAR_WIDTH) / 2 + 1;
                }

                UI_FillRect(
                    ui,
                    u as f32,
                    y as f32,
                    (l.width * SMALLCHAR_WIDTH) as f32,
                    (SMALLCHAR_HEIGHT + 2) as f32,
                    &listbar_color,
                );
                color = &text_color_highlight;

                if hasfocus {
                    style = UI_PULSE | UI_LEFT | UI_SMALLFONT;
                } else {
                    style = UI_LEFT | UI_SMALLFONT;
                }
            } else {
                color = &text_color_normal;
                style = UI_LEFT | UI_SMALLFONT;
            }
            if l.generic.flags & QMF_CENTER_JUSTIFY != 0 {
                style |= UI_CENTER;
            }

            UI_DrawString(ui, x, y, &m.item_name(l.itemnames, i as usize), style, color);

            y += SMALLCHAR_HEIGHT;
            i += 1;
        }
        x += (l.width + l.seperation) * SMALLCHAR_WIDTH;
        column += 1;
    }
}

/*
=================
Menu_AddItem
=================
*/
pub fn Menu_AddItem(menu: &mut dyn MenuItems, item: ItemId) {
    let n = menu.frame().nitems;
    if n >= MAX_MENUITEMS {
        trap_Error(c"Menu_AddItem: excessive items");
    }

    menu.frame().items[n as usize] = item;
    let it = menu.common(item);
    it.menuPosition = n;
    it.flags &= !QMF_HASMOUSEFOCUS;

    // perform any item specific initializations
    let (flags, type_) = (it.flags, it.type_);
    if flags & QMF_NODEFAULTINIT == 0 {
        match type_ {
            MTYPE_ACTION => Action_Init(menu, item),

            MTYPE_FIELD => MenuField_Init(menu, item),

            MTYPE_SPINCONTROL => SpinControl_Init(menu, item),

            MTYPE_RADIOBUTTON => RadioButton_Init(menu, item),

            MTYPE_SLIDER => Slider_Init(menu, item),

            MTYPE_BITMAP => Bitmap_Init(menu, item),

            MTYPE_TEXT => Text_Init(menu, item),

            MTYPE_SCROLLLIST => ScrollList_Init(menu, item),

            MTYPE_PTEXT => PText_Init(menu, item),

            MTYPE_BTEXT => BText_Init(menu, item),

            _ => trap_Error(&va!(c"Menu_Init: unknown type %d", type_)),
        }
    }

    menu.frame().nitems += 1;
}

/*
=================
Menu_CursorMoved
=================
*/
pub fn Menu_CursorMoved(ui: &mut Ui, m: &mut dyn MenuItems) {
    let f = m.frame();
    if f.cursor_prev == f.cursor {
        return;
    }

    let f = m.frame();
    if f.cursor_prev >= 0 && f.cursor_prev < f.nitems {
        let it = f.items[f.cursor_prev as usize];
        callback(ui, m, it, QM_LOSTFOCUS);
    }

    let f = m.frame();
    if f.cursor >= 0 && f.cursor < f.nitems {
        let it = f.items[f.cursor as usize];
        callback(ui, m, it, QM_GOTFOCUS);
    }
}

/*
=================
Menu_SetCursor
=================
*/
pub fn Menu_SetCursor(ui: &mut Ui, m: &mut dyn MenuItems, cursor: c_int) {
    let it = m.frame().items[cursor as usize];
    if m.common(it).flags & (QMF_GRAYED | QMF_INACTIVE) != 0 {
        // cursor can't go there
        return;
    }

    let f = m.frame();
    f.cursor_prev = f.cursor;
    f.cursor = cursor;

    Menu_CursorMoved(ui, m);
}

/*
=================
Menu_SetCursorToItem
=================
*/
pub fn Menu_SetCursorToItem(ui: &mut Ui, m: &mut dyn MenuItems, ptr: ItemId) {
    for i in 0..m.frame().nitems {
        if m.frame().items[i as usize] == ptr {
            Menu_SetCursor(ui, m, i);
            return;
        }
    }
}

/*
** Menu_AdjustCursor
**
** This function takes the given menu, the direction, and attempts
** to adjust the menu's cursor so that it's at the next available
** slot.
*/
pub fn Menu_AdjustCursor(m: &mut dyn MenuItems, dir: c_int) {
    let mut wrapped = false;

    // wrap:
    loop {
        while m.frame().cursor >= 0 && m.frame().cursor < m.frame().nitems {
            let f = m.frame();
            let it = f.items[f.cursor as usize];
            if m.common(it).flags & (QMF_GRAYED | QMF_MOUSEONLY | QMF_INACTIVE) != 0 {
                m.frame().cursor += dir;
            } else {
                break;
            }
        }

        let f = m.frame();
        if dir == 1 {
            if f.cursor >= f.nitems {
                if f.wrapAround != 0 {
                    if wrapped {
                        f.cursor = f.cursor_prev;
                        return;
                    }
                    f.cursor = 0;
                    wrapped = true;
                    continue;
                }
                f.cursor = f.cursor_prev;
            }
        } else if f.cursor < 0 {
            if f.wrapAround != 0 {
                if wrapped {
                    f.cursor = f.cursor_prev;
                    return;
                }
                f.cursor = f.nitems - 1;
                wrapped = true;
                continue;
            }
            f.cursor = f.cursor_prev;
        }
        return;
    }
}

/*
=================
Menu_Draw
=================
*/
pub fn Menu_Draw(ui: &mut Ui, menu: &mut dyn MenuItems) {
    // draw menu
    for i in 0..menu.frame().nitems {
        let id = menu.frame().items[i as usize];
        let it = *menu.common(id);

        if it.flags & QMF_HIDDEN != 0 {
            continue;
        }

        if let Some(ownerdraw) = it.ownerdraw {
            // total subclassing, owner draws everything
            ownerdraw(ui, menu, id);
        } else {
            match it.type_ {
                MTYPE_RADIOBUTTON => RadioButton_Draw(ui, menu, id),

                MTYPE_FIELD => MenuField_Draw(ui, menu, id),

                MTYPE_SLIDER => Slider_Draw(ui, menu, id),

                MTYPE_SPINCONTROL => SpinControl_Draw(ui, menu, id),

                MTYPE_ACTION => Action_Draw(ui, menu, id),

                MTYPE_BITMAP => Bitmap_Draw(ui, menu, id),

                MTYPE_TEXT => Text_Draw(ui, menu, id),

                MTYPE_SCROLLLIST => ScrollList_Draw(ui, menu, id),

                MTYPE_PTEXT => PText_Draw(ui, menu, id),

                MTYPE_BTEXT => BText_Draw(ui, menu, id),

                _ => trap_Error(&va!(c"Menu_Draw: unknown type %d", it.type_)),
            }
        }
        // (#ifndef NDEBUG: the item rectangles when uis.debug)
    }

    if let Some(id) = Menu_ItemAtCursor(menu.frame()) {
        if let Some(statusbar) = menu.common(id).statusbar {
            statusbar(ui, menu, id);
        }
    }
}

/*
=================
Menu_ItemAtCursor
=================
*/
/// None: the C's NULL (the cursor is not on an item)
pub fn Menu_ItemAtCursor(m: &menuframework_s) -> Option<ItemId> {
    if m.cursor < 0 || m.cursor >= m.nitems {
        return None;
    }

    Some(m.items[m.cursor as usize])
}

/*
=================
Menu_ActivateItem
=================
*/
pub fn Menu_ActivateItem(ui: &mut Ui, m: &mut dyn MenuItems, item: ItemId) -> sfxHandle_t {
    if callback(ui, m, item, QM_ACTIVATED) {
        if m.common(item).flags & QMF_SILENT == 0 {
            return ui.qm.menu_move_sound;
        }
    }

    0
}

/*
=================
Menu_DefaultKey
=================
*/
pub fn Menu_DefaultKey(ui: &mut Ui, m: &mut dyn MenuItems, mut key: c_int) -> sfxHandle_t {
    let mut sound: sfxHandle_t = 0;
    let item: Option<ItemId>;
    let cursor_prev: c_int;

    // menu system keys
    match key as keyNum_t {
        K_MOUSE2 | K_ESCAPE => {
            UI_PopMenu(ui);
            return ui.qm.menu_out_sound;
        }
        _ => {}
    }

    if m.frame().nitems == 0 {
        return 0;
    }

    // route key stimulus to widget
    item = Menu_ItemAtCursor(m.frame());
    if let Some(it) = item {
        let c = *m.common(it);
        if c.flags & (QMF_GRAYED | QMF_INACTIVE) == 0 {
            match c.type_ {
                MTYPE_SPINCONTROL => sound = SpinControl_Key(ui, m, it, key),

                MTYPE_RADIOBUTTON => sound = RadioButton_Key(ui, m, it, key),

                MTYPE_SLIDER => sound = Slider_Key(ui, m, it, key),

                MTYPE_SCROLLLIST => sound = ScrollList_Key(ui, m, it, key),

                MTYPE_FIELD => sound = MenuField_Key(ui, m, it, &mut key),
                _ => {}
            }

            if sound != 0 {
                // key was handled
                return sound;
            }
        }
    }

    // default handling
    match key as keyNum_t {
        // (#ifndef NDEBUG: K_F11 toggles uis.debug, K_F12 takes a screenshot)
        K_KP_UPARROW | K_UPARROW => {
            cursor_prev = m.frame().cursor;
            m.frame().cursor_prev = m.frame().cursor;
            m.frame().cursor -= 1;
            Menu_AdjustCursor(m, -1);
            if cursor_prev != m.frame().cursor {
                Menu_CursorMoved(ui, m);
                sound = ui.qm.menu_move_sound;
            }
        }

        K_TAB | K_KP_DOWNARROW | K_DOWNARROW => {
            cursor_prev = m.frame().cursor;
            m.frame().cursor_prev = m.frame().cursor;
            m.frame().cursor += 1;
            Menu_AdjustCursor(m, 1);
            if cursor_prev != m.frame().cursor {
                Menu_CursorMoved(ui, m);
                sound = ui.qm.menu_move_sound;
            }
        }

        K_MOUSE1 | K_MOUSE3 => {
            if let Some(it) = item {
                let flags = m.common(it).flags;
                if (flags & QMF_HASMOUSEFOCUS) != 0 && flags & (QMF_GRAYED | QMF_INACTIVE) == 0 {
                    return Menu_ActivateItem(ui, m, it);
                }
            }
        }

        K_JOY1 | K_JOY2 | K_JOY3 | K_JOY4 | K_AUX1 | K_AUX2 | K_AUX3 | K_AUX4 | K_AUX5 | K_AUX6 | K_AUX7 | K_AUX8
        | K_AUX9 | K_AUX10 | K_AUX11 | K_AUX12 | K_AUX13 | K_AUX14 | K_AUX15 | K_AUX16 | K_KP_ENTER | K_ENTER => {
            if let Some(it) = item {
                if m.common(it).flags & (QMF_MOUSEONLY | QMF_GRAYED | QMF_INACTIVE) == 0 {
                    return Menu_ActivateItem(ui, m, it);
                }
            }
        }
        _ => {}
    }

    sound
}

/*
=================
Menu_Cache
=================
*/
pub fn Menu_Cache(ui: &mut Ui) {
    ui.uis.charset = trap_R_RegisterShaderNoMip(c"gfx/2d/bigchars");
    ui.uis.charsetProp = trap_R_RegisterShaderNoMip(c"menu/art/font1_prop.tga");
    ui.uis.charsetPropGlow = trap_R_RegisterShaderNoMip(c"menu/art/font1_prop_glo.tga");
    ui.uis.charsetPropB = trap_R_RegisterShaderNoMip(c"menu/art/font2_prop.tga");
    ui.uis.cursor = trap_R_RegisterShaderNoMip(c"menu/art/3_cursor2");
    ui.uis.rb_on = trap_R_RegisterShaderNoMip(c"menu/art/switch_on");
    ui.uis.rb_off = trap_R_RegisterShaderNoMip(c"menu/art/switch_off");

    ui.uis.whiteShader = trap_R_RegisterShaderNoMip(c"white");
    ui.uis.menuBackShader = trap_R_RegisterShaderNoMip(c"menuback");
    ui.uis.menuBackNoLogoShader = trap_R_RegisterShaderNoMip(c"menubacknologo");

    ui.qm.menu_in_sound = trap_S_RegisterSound(c"sound/misc/menu1.wav", false);
    ui.qm.menu_move_sound = trap_S_RegisterSound(c"sound/misc/menu2.wav", false);
    ui.qm.menu_out_sound = trap_S_RegisterSound(c"sound/misc/menu3.wav", false);
    ui.qm.menu_buzz_sound = trap_S_RegisterSound(c"sound/misc/menu4.wav", false);
    ui.qm.weaponChangeSound = trap_S_RegisterSound(c"sound/weapons/change.wav", false);

    // need a nonzero sound, make an empty sound for this
    ui.qm.menu_null_sound = -1;

    ui.qm.sliderBar = trap_R_RegisterShaderNoMip(c"menu/art/slider2");
    ui.qm.sliderButton_0 = trap_R_RegisterShaderNoMip(c"menu/art/sliderbutt_0");
    ui.qm.sliderButton_1 = trap_R_RegisterShaderNoMip(c"menu/art/sliderbutt_1");
}

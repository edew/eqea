//! ui_qmenu.c: Quake's menu framework system.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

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

/// The callback of an item, called with the item (void *self).
unsafe fn callback(ui: &mut Ui, g: *mut menucommon_s, notification: c_int) -> bool {
    match (*g).callback {
        Some(cb) => {
            cb(ui, g as *mut c_void, notification);
            true
        }
        None => false,
    }
}

/*
=================
Text_Init
=================
*/
unsafe fn Text_Init(t: *mut menutext_s) {
    (*t).generic.flags |= QMF_INACTIVE;
}

/*
=================
Text_Draw
=================
*/
unsafe fn Text_Draw(ui: &mut Ui, t: *mut menutext_s) {
    let x: c_int;
    let y: c_int;
    let mut buff = [0 as c_char; 512];
    let color: *mut f32;

    x = (*t).generic.x;
    y = (*t).generic.y;

    buff[0] = 0;

    // possible label
    if !(*t).generic.name.is_null() {
        strcpy(buff.as_mut_ptr(), (*t).generic.name);
    }

    // possible value
    if !(*t).string.is_null() {
        strcat(buff.as_mut_ptr(), (*t).string);
    }

    if (*t).generic.flags & QMF_GRAYED != 0 {
        color = text_color_disabled.as_ptr().cast_mut();
    } else {
        color = (*t).color;
    }

    UI_DrawString(ui, x, y, buff.as_ptr(), (*t).style, color);
}

/*
=================
BText_Init
=================
*/
unsafe fn BText_Init(t: *mut menutext_s) {
    (*t).generic.flags |= QMF_INACTIVE;
}

/*
=================
BText_Draw
=================
*/
unsafe fn BText_Draw(ui: &mut Ui, t: *mut menutext_s) {
    let x: c_int;
    let y: c_int;
    let color: *mut f32;

    x = (*t).generic.x;
    y = (*t).generic.y;

    if (*t).generic.flags & QMF_GRAYED != 0 {
        color = text_color_disabled.as_ptr().cast_mut();
    } else {
        color = (*t).color;
    }

    UI_DrawBannerString(ui, x, y, (*t).string, (*t).style, color);
}

/*
=================
PText_Init
=================
*/
unsafe fn PText_Init(t: *mut menutext_s) {
    let mut x: c_int;
    let y: c_int;
    let w: c_int;
    let h: c_int;
    let sizeScale: f32;

    sizeScale = UI_ProportionalSizeScale((*t).style);

    x = (*t).generic.x;
    y = (*t).generic.y;
    w = c_ftoi(UI_ProportionalStringWidth((*t).string) as f32 * sizeScale);
    h = c_ftoi(PROP_HEIGHT as f32 * sizeScale);

    if (*t).generic.flags & QMF_RIGHT_JUSTIFY != 0 {
        x -= w;
    } else if (*t).generic.flags & QMF_CENTER_JUSTIFY != 0 {
        x -= w / 2;
    }

    (*t).generic.left = c_ftoi(x as f32 - PROP_GAP_WIDTH as f32 * sizeScale);
    (*t).generic.right = c_ftoi((x + w) as f32 + PROP_GAP_WIDTH as f32 * sizeScale);
    (*t).generic.top = y;
    (*t).generic.bottom = y + h;
}

/*
=================
PText_Draw
=================
*/
unsafe fn PText_Draw(ui: &mut Ui, t: *mut menutext_s) {
    let x: c_int;
    let y: c_int;
    let color: *mut f32;
    let mut style: c_int;

    x = (*t).generic.x;
    y = (*t).generic.y;

    if (*t).generic.flags & QMF_GRAYED != 0 {
        color = text_color_disabled.as_ptr().cast_mut();
    } else {
        color = (*t).color;
    }

    style = (*t).style;
    if (*t).generic.flags & QMF_PULSEIFFOCUS != 0 {
        if Menu_ItemAtCursor((*t).generic.parent) == t as *mut c_void {
            style |= UI_PULSE;
        } else {
            style |= UI_INVERSE;
        }
    }

    UI_DrawProportionalString(ui, x, y, (*t).string, style, color);
}

/*
=================
Bitmap_Init
=================
*/
pub unsafe fn Bitmap_Init(b: *mut menubitmap_s) {
    let mut x: c_int;
    let y: c_int;
    let mut w: c_int;
    let mut h: c_int;

    x = (*b).generic.x;
    y = (*b).generic.y;
    w = (*b).width;
    h = (*b).height;
    if w < 0 {
        w = -w;
    }
    if h < 0 {
        h = -h;
    }

    if (*b).generic.flags & QMF_RIGHT_JUSTIFY != 0 {
        x = x - w;
    } else if (*b).generic.flags & QMF_CENTER_JUSTIFY != 0 {
        x = x - w / 2;
    }

    (*b).generic.left = x;
    (*b).generic.right = x + w;
    (*b).generic.top = y;
    (*b).generic.bottom = y + h;

    (*b).shader = 0;
    (*b).focusshader = 0;
}

/*
=================
Bitmap_Draw
=================
*/
pub unsafe fn Bitmap_Draw(ui: &mut Ui, b: *mut menubitmap_s) {
    let mut x: f32;
    let y: f32;
    let w: f32;
    let h: f32;
    let mut tempcolor: vec4_t = [0.0; 4];
    let color: *mut f32;

    x = (*b).generic.x as f32;
    y = (*b).generic.y as f32;
    w = (*b).width as f32;
    h = (*b).height as f32;

    if (*b).generic.flags & QMF_RIGHT_JUSTIFY != 0 {
        x = x - w;
    } else if (*b).generic.flags & QMF_CENTER_JUSTIFY != 0 {
        x = x - w / 2.0;
    }

    // used to refresh shader
    if !(*b).generic.name.is_null() && (*b).shader == 0 {
        (*b).shader = trap_R_RegisterShaderNoMip(cstr_ptr((*b).generic.name));
        if (*b).shader == 0 && !(*b).errorpic.is_null() {
            (*b).shader = trap_R_RegisterShaderNoMip(cstr_ptr((*b).errorpic));
        }
    }

    if !(*b).focuspic.is_null() && (*b).focusshader == 0 {
        (*b).focusshader = trap_R_RegisterShaderNoMip(cstr_ptr((*b).focuspic));
    }

    if (*b).generic.flags & QMF_GRAYED != 0 {
        if (*b).shader != 0 {
            trap_R_SetColor(Some(&colorMdGrey));
            UI_DrawHandlePic(ui, x, y, w, h, (*b).shader);
            trap_R_SetColor(None);
        }
    } else {
        if (*b).shader != 0 {
            UI_DrawHandlePic(ui, x, y, w, h, (*b).shader);
        }

        // bk001204 - parentheses
        if (((*b).generic.flags & QMF_PULSE) != 0 || ((*b).generic.flags & QMF_PULSEIFFOCUS) != 0)
            && (Menu_ItemAtCursor((*b).generic.parent) == b as *mut c_void)
        {
            if !(*b).focuscolor.is_null() {
                tempcolor[0] = *(*b).focuscolor.add(0);
                tempcolor[1] = *(*b).focuscolor.add(1);
                tempcolor[2] = *(*b).focuscolor.add(2);
                color = tempcolor.as_mut_ptr();
            } else {
                // the C wrote the alpha into pulse_color itself; nothing
                // else reads it, so a copy draws the same
                tempcolor = pulse_color;
                color = tempcolor.as_mut_ptr();
            }
            *color.add(3) = (0.5 + 0.5 * ((ui.uis.realtime / PULSE_DIVISOR) as f64).sin()) as f32;

            trap_R_SetColor(v4(color));
            UI_DrawHandlePic(ui, x, y, w, h, (*b).focusshader);
            trap_R_SetColor(None);
        } else if ((*b).generic.flags & QMF_HIGHLIGHT) != 0
            || (((*b).generic.flags & QMF_HIGHLIGHT_IF_FOCUS) != 0
                && (Menu_ItemAtCursor((*b).generic.parent) == b as *mut c_void))
        {
            if !(*b).focuscolor.is_null() {
                trap_R_SetColor(v4((*b).focuscolor));
                UI_DrawHandlePic(ui, x, y, w, h, (*b).focusshader);
                trap_R_SetColor(None);
            } else {
                UI_DrawHandlePic(ui, x, y, w, h, (*b).focusshader);
            }
        }
    }
}

/*
=================
Action_Init
=================
*/
unsafe fn Action_Init(a: *mut menuaction_s) {
    let len: c_int;

    // calculate bounds
    if !(*a).generic.name.is_null() {
        len = strlen((*a).generic.name) as c_int;
    } else {
        len = 0;
    }

    // left justify text
    (*a).generic.left = (*a).generic.x;
    (*a).generic.right = (*a).generic.x + len * BIGCHAR_WIDTH;
    (*a).generic.top = (*a).generic.y;
    (*a).generic.bottom = (*a).generic.y + BIGCHAR_HEIGHT;
}

/*
=================
Action_Draw
=================
*/
unsafe fn Action_Draw(ui: &mut Ui, a: *mut menuaction_s) {
    let x: c_int;
    let y: c_int;
    let mut style: c_int;
    let mut color: *mut f32;

    style = 0;
    color = menu_text_color.as_ptr().cast_mut();
    if (*a).generic.flags & QMF_GRAYED != 0 {
        color = text_color_disabled.as_ptr().cast_mut();
    } else if ((*a).generic.flags & QMF_PULSEIFFOCUS) != 0
        && ((*(*a).generic.parent).cursor == (*a).generic.menuPosition)
    {
        color = text_color_highlight.as_ptr().cast_mut();
        style = UI_PULSE;
    } else if ((*a).generic.flags & QMF_HIGHLIGHT_IF_FOCUS) != 0
        && ((*(*a).generic.parent).cursor == (*a).generic.menuPosition)
    {
        color = text_color_highlight.as_ptr().cast_mut();
    } else if (*a).generic.flags & QMF_BLINK != 0 {
        style = UI_BLINK;
        color = text_color_highlight.as_ptr().cast_mut();
    }

    x = (*a).generic.x;
    y = (*a).generic.y;

    UI_DrawString(ui, x, y, (*a).generic.name, UI_LEFT | style, color);

    if (*(*a).generic.parent).cursor == (*a).generic.menuPosition {
        // draw cursor
        UI_DrawChar(ui, x - BIGCHAR_WIDTH, y, 13, UI_LEFT | UI_BLINK, color);
    }
}

/*
=================
RadioButton_Init
=================
*/
unsafe fn RadioButton_Init(rb: *mut menuradiobutton_s) {
    let len: c_int;

    // calculate bounds
    if !(*rb).generic.name.is_null() {
        len = strlen((*rb).generic.name) as c_int;
    } else {
        len = 0;
    }

    (*rb).generic.left = (*rb).generic.x - (len + 1) * SMALLCHAR_WIDTH;
    (*rb).generic.right = (*rb).generic.x + 6 * SMALLCHAR_WIDTH;
    (*rb).generic.top = (*rb).generic.y;
    (*rb).generic.bottom = (*rb).generic.y + SMALLCHAR_HEIGHT;
}

/*
=================
RadioButton_Key
=================
*/
unsafe fn RadioButton_Key(ui: &mut Ui, rb: *mut menuradiobutton_s, key: c_int) -> sfxHandle_t {
    let toggle = match key as keyNum_t {
        K_MOUSE1 => (*rb).generic.flags & QMF_HASMOUSEFOCUS != 0,

        K_JOY1 | K_JOY2 | K_JOY3 | K_JOY4 | K_ENTER | K_KP_ENTER | K_KP_LEFTARROW | K_LEFTARROW | K_KP_RIGHTARROW
        | K_RIGHTARROW => true,

        _ => false,
    };
    if toggle {
        (*rb).curvalue = ((*rb).curvalue == 0) as c_int;
        callback(ui, &mut (*rb).generic, QM_ACTIVATED);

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
unsafe fn RadioButton_Draw(ui: &mut Ui, rb: *mut menuradiobutton_s) {
    let x: c_int;
    let y: c_int;
    let color: *mut f32;
    let style: c_int;
    let focus: bool;

    x = (*rb).generic.x;
    y = (*rb).generic.y;

    focus = (*(*rb).generic.parent).cursor == (*rb).generic.menuPosition;

    if (*rb).generic.flags & QMF_GRAYED != 0 {
        color = text_color_disabled.as_ptr().cast_mut();
        style = UI_LEFT | UI_SMALLFONT;
    } else if focus {
        color = text_color_highlight.as_ptr().cast_mut();
        style = UI_LEFT | UI_PULSE | UI_SMALLFONT;
    } else {
        color = text_color_normal.as_ptr().cast_mut();
        style = UI_LEFT | UI_SMALLFONT;
    }

    if focus {
        // draw cursor
        UI_FillRect(
            ui,
            (*rb).generic.left as f32,
            (*rb).generic.top as f32,
            ((*rb).generic.right - (*rb).generic.left + 1) as f32,
            ((*rb).generic.bottom - (*rb).generic.top + 1) as f32,
            listbar_color.as_ptr(),
        );
        UI_DrawChar(ui, x, y, 13, UI_CENTER | UI_BLINK | UI_SMALLFONT, color);
    }

    if !(*rb).generic.name.is_null() {
        UI_DrawString(ui, x - SMALLCHAR_WIDTH, y, (*rb).generic.name, UI_RIGHT | UI_SMALLFONT, color);
    }

    if (*rb).curvalue == 0 {
        UI_DrawHandlePic(ui, (x + SMALLCHAR_WIDTH) as f32, (y + 2) as f32, 16.0, 16.0, ui.uis.rb_off);
        UI_DrawString(ui, x + SMALLCHAR_WIDTH + 16, y, c!("off"), style, color);
    } else {
        UI_DrawHandlePic(ui, (x + SMALLCHAR_WIDTH) as f32, (y + 2) as f32, 16.0, 16.0, ui.uis.rb_on);
        UI_DrawString(ui, x + SMALLCHAR_WIDTH + 16, y, c!("on"), style, color);
    }
}

/*
=================
Slider_Init
=================
*/
unsafe fn Slider_Init(s: *mut menuslider_s) {
    let len: c_int;

    // calculate bounds
    if !(*s).generic.name.is_null() {
        len = strlen((*s).generic.name) as c_int;
    } else {
        len = 0;
    }

    (*s).generic.left = (*s).generic.x - (len + 1) * SMALLCHAR_WIDTH;
    (*s).generic.right = (*s).generic.x + (SLIDER_RANGE + 2 + 1) * SMALLCHAR_WIDTH;
    (*s).generic.top = (*s).generic.y;
    (*s).generic.bottom = (*s).generic.y + SMALLCHAR_HEIGHT;
}

/*
=================
Slider_Key
=================
*/
unsafe fn Slider_Key(ui: &mut Ui, s: *mut menuslider_s, key: c_int) -> sfxHandle_t {
    let sound: sfxHandle_t;
    let x: c_int;
    let oldvalue: c_int;

    match key as keyNum_t {
        K_MOUSE1 => {
            x = ui.uis.cursorx - (*s).generic.x - 2 * SMALLCHAR_WIDTH;
            oldvalue = c_ftoi((*s).curvalue);
            (*s).curvalue =
                (x as f32 / (SLIDER_RANGE * SMALLCHAR_WIDTH) as f32) * ((*s).maxvalue - (*s).minvalue) + (*s).minvalue;

            if (*s).curvalue < (*s).minvalue {
                (*s).curvalue = (*s).minvalue;
            } else if (*s).curvalue > (*s).maxvalue {
                (*s).curvalue = (*s).maxvalue;
            }
            if (*s).curvalue != oldvalue as f32 {
                sound = ui.qm.menu_move_sound;
            } else {
                sound = 0;
            }
        }

        K_KP_LEFTARROW | K_LEFTARROW => {
            if (*s).curvalue > (*s).minvalue {
                (*s).curvalue -= 1.0;
                sound = ui.qm.menu_move_sound;
            } else {
                sound = ui.qm.menu_buzz_sound;
            }
        }

        K_KP_RIGHTARROW | K_RIGHTARROW => {
            if (*s).curvalue < (*s).maxvalue {
                (*s).curvalue += 1.0;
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
        callback(ui, &mut (*s).generic, QM_ACTIVATED);
    }

    sound
}

/*
=================
Slider_Draw
=================
*/
unsafe fn Slider_Draw(ui: &mut Ui, s: *mut menuslider_s) {
    let x: c_int;
    let y: c_int;
    let style: c_int;
    let color: *mut f32;
    let button: c_int;
    let focus: bool;

    x = (*s).generic.x;
    y = (*s).generic.y;
    focus = (*(*s).generic.parent).cursor == (*s).generic.menuPosition;

    if (*s).generic.flags & QMF_GRAYED != 0 {
        color = text_color_disabled.as_ptr().cast_mut();
        style = UI_SMALLFONT;
    } else if focus {
        color = text_color_highlight.as_ptr().cast_mut();
        style = UI_SMALLFONT | UI_PULSE;
    } else {
        color = text_color_normal.as_ptr().cast_mut();
        style = UI_SMALLFONT;
    }

    // draw label
    UI_DrawString(ui, x - SMALLCHAR_WIDTH, y, (*s).generic.name, UI_RIGHT | style, color);

    // draw slider
    UI_SetColor(color);
    UI_DrawHandlePic(ui, (x + SMALLCHAR_WIDTH) as f32, y as f32, 96.0, 16.0, ui.qm.sliderBar);
    UI_SetColor(null());

    // clamp thumb
    if (*s).maxvalue > (*s).minvalue {
        (*s).range = ((*s).curvalue - (*s).minvalue) / ((*s).maxvalue - (*s).minvalue);
        if (*s).range < 0.0 {
            (*s).range = 0.0;
        } else if (*s).range > 1.0 {
            (*s).range = 1.0;
        }
    } else {
        (*s).range = 0.0;
    }

    // draw thumb
    if style & UI_PULSE != 0 {
        button = ui.qm.sliderButton_1;
    } else {
        button = ui.qm.sliderButton_0;
    }

    UI_DrawHandlePic(
        ui,
        (c_ftoi((x + 2 * SMALLCHAR_WIDTH) as f32 + ((SLIDER_RANGE - 1) * SMALLCHAR_WIDTH) as f32 * (*s).range) - 2)
            as f32,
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
unsafe fn SpinControl_Init(s: *mut menulist_s) {
    let mut len: c_int;
    let mut l: c_int;
    let mut str_: *const c_char;

    if !(*s).generic.name.is_null() {
        len = strlen((*s).generic.name) as c_int * SMALLCHAR_WIDTH;
    } else {
        len = 0;
    }

    (*s).generic.left = (*s).generic.x - SMALLCHAR_WIDTH - len;

    (*s).numitems = 0;
    len = 0;
    loop {
        str_ = *(*s).itemnames.add((*s).numitems as usize);
        if str_.is_null() {
            break;
        }
        l = strlen(str_) as c_int;
        if l > len {
            len = l;
        }

        (*s).numitems += 1;
    }

    (*s).generic.top = (*s).generic.y;
    (*s).generic.right = (*s).generic.x + (len + 1) * SMALLCHAR_WIDTH;
    (*s).generic.bottom = (*s).generic.y + SMALLCHAR_HEIGHT;
}

/*
=================
SpinControl_Key
=================
*/
unsafe fn SpinControl_Key(ui: &mut Ui, s: *mut menulist_s, key: c_int) -> sfxHandle_t {
    let mut sound: sfxHandle_t;

    sound = 0;
    match key as keyNum_t {
        K_MOUSE1 => {
            (*s).curvalue += 1;
            if (*s).curvalue >= (*s).numitems {
                (*s).curvalue = 0;
            }
            sound = ui.qm.menu_move_sound;
        }

        K_KP_LEFTARROW | K_LEFTARROW => {
            if (*s).curvalue > 0 {
                (*s).curvalue -= 1;
                sound = ui.qm.menu_move_sound;
            } else {
                sound = ui.qm.menu_buzz_sound;
            }
        }

        K_KP_RIGHTARROW | K_RIGHTARROW => {
            if (*s).curvalue < (*s).numitems - 1 {
                (*s).curvalue += 1;
                sound = ui.qm.menu_move_sound;
            } else {
                sound = ui.qm.menu_buzz_sound;
            }
        }
        _ => {}
    }

    if sound != 0 {
        callback(ui, &mut (*s).generic, QM_ACTIVATED);
    }

    sound
}

/*
=================
SpinControl_Draw
=================
*/
unsafe fn SpinControl_Draw(ui: &mut Ui, s: *mut menulist_s) {
    let color: *mut f32;
    let x: c_int;
    let y: c_int;
    let mut style: c_int;
    let focus: bool;

    x = (*s).generic.x;
    y = (*s).generic.y;

    style = UI_SMALLFONT;
    focus = (*(*s).generic.parent).cursor == (*s).generic.menuPosition;

    if (*s).generic.flags & QMF_GRAYED != 0 {
        color = text_color_disabled.as_ptr().cast_mut();
    } else if focus {
        color = text_color_highlight.as_ptr().cast_mut();
        style |= UI_PULSE;
    } else if (*s).generic.flags & QMF_BLINK != 0 {
        color = text_color_highlight.as_ptr().cast_mut();
        style |= UI_BLINK;
    } else {
        color = text_color_normal.as_ptr().cast_mut();
    }

    if focus {
        // draw cursor
        UI_FillRect(
            ui,
            (*s).generic.left as f32,
            (*s).generic.top as f32,
            ((*s).generic.right - (*s).generic.left + 1) as f32,
            ((*s).generic.bottom - (*s).generic.top + 1) as f32,
            listbar_color.as_ptr(),
        );
        UI_DrawChar(ui, x, y, 13, UI_CENTER | UI_BLINK | UI_SMALLFONT, color);
    }

    UI_DrawString(ui, x - SMALLCHAR_WIDTH, y, (*s).generic.name, style | UI_RIGHT, color);
    UI_DrawString(ui, x + SMALLCHAR_WIDTH, y, *(*s).itemnames.offset((*s).curvalue as isize), style | UI_LEFT, color);
}

/*
=================
ScrollList_Init
=================
*/
unsafe fn ScrollList_Init(l: *mut menulist_s) {
    let w: c_int;

    (*l).oldvalue = 0;
    (*l).curvalue = 0;
    (*l).top = 0;

    if (*l).columns == 0 {
        (*l).columns = 1;
        (*l).seperation = 0;
    } else if (*l).seperation == 0 {
        (*l).seperation = 3;
    }

    w = (((*l).width + (*l).seperation) * (*l).columns - (*l).seperation) * SMALLCHAR_WIDTH;

    (*l).generic.left = (*l).generic.x;
    (*l).generic.top = (*l).generic.y;
    (*l).generic.right = (*l).generic.x + w;
    (*l).generic.bottom = (*l).generic.y + (*l).height * SMALLCHAR_HEIGHT;

    if (*l).generic.flags & QMF_CENTER_JUSTIFY != 0 {
        (*l).generic.left -= w / 2;
        (*l).generic.right -= w / 2;
    }
}

/*
=================
ScrollList_Key
=================
*/
pub unsafe fn ScrollList_Key(ui: &mut Ui, l: *mut menulist_s, mut key: c_int) -> sfxHandle_t {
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
            if (*l).generic.flags & QMF_HASMOUSEFOCUS != 0 {
                // check scroll region
                x = (*l).generic.x;
                y = (*l).generic.y;
                w = (((*l).width + (*l).seperation) * (*l).columns - (*l).seperation) * SMALLCHAR_WIDTH;
                if (*l).generic.flags & QMF_CENTER_JUSTIFY != 0 {
                    x -= w / 2;
                }
                if UI_CursorInRect(ui, x, y, w, (*l).height * SMALLCHAR_HEIGHT) != 0 {
                    cursorx = (ui.uis.cursorx - x) / SMALLCHAR_WIDTH;
                    column = cursorx / ((*l).width + (*l).seperation);
                    cursory = (ui.uis.cursory - y) / SMALLCHAR_HEIGHT;
                    index = column * (*l).height + cursory;
                    if (*l).top + index < (*l).numitems {
                        (*l).oldvalue = (*l).curvalue;
                        (*l).curvalue = (*l).top + index;

                        if (*l).oldvalue != (*l).curvalue && callback(ui, &mut (*l).generic, QM_GOTFOCUS) {
                            return ui.qm.menu_move_sound;
                        }
                    }
                }

                // absorbed, silent sound effect
                return ui.qm.menu_null_sound;
            }
        }

        K_KP_HOME | K_HOME => {
            (*l).oldvalue = (*l).curvalue;
            (*l).curvalue = 0;
            (*l).top = 0;

            if (*l).oldvalue != (*l).curvalue && callback(ui, &mut (*l).generic, QM_GOTFOCUS) {
                return ui.qm.menu_move_sound;
            }
            return ui.qm.menu_buzz_sound;
        }

        K_KP_END | K_END => {
            (*l).oldvalue = (*l).curvalue;
            (*l).curvalue = (*l).numitems - 1;
            if (*l).columns > 1 {
                c = ((*l).curvalue / (*l).height + 1) * (*l).height;
                (*l).top = c - ((*l).columns * (*l).height);
            } else {
                (*l).top = (*l).curvalue - ((*l).height - 1);
            }
            if (*l).top < 0 {
                (*l).top = 0;
            }

            if (*l).oldvalue != (*l).curvalue && callback(ui, &mut (*l).generic, QM_GOTFOCUS) {
                return ui.qm.menu_move_sound;
            }
            return ui.qm.menu_buzz_sound;
        }

        K_PGUP | K_KP_PGUP => {
            if (*l).columns > 1 {
                return ui.qm.menu_null_sound;
            }

            if (*l).curvalue > 0 {
                (*l).oldvalue = (*l).curvalue;
                (*l).curvalue -= (*l).height - 1;
                if (*l).curvalue < 0 {
                    (*l).curvalue = 0;
                }
                (*l).top = (*l).curvalue;
                if (*l).top < 0 {
                    (*l).top = 0;
                }

                callback(ui, &mut (*l).generic, QM_GOTFOCUS);

                return ui.qm.menu_move_sound;
            }
            return ui.qm.menu_buzz_sound;
        }

        K_PGDN | K_KP_PGDN => {
            if (*l).columns > 1 {
                return ui.qm.menu_null_sound;
            }

            if (*l).curvalue < (*l).numitems - 1 {
                (*l).oldvalue = (*l).curvalue;
                (*l).curvalue += (*l).height - 1;
                if (*l).curvalue > (*l).numitems - 1 {
                    (*l).curvalue = (*l).numitems - 1;
                }
                (*l).top = (*l).curvalue - ((*l).height - 1);
                if (*l).top < 0 {
                    (*l).top = 0;
                }

                callback(ui, &mut (*l).generic, QM_GOTFOCUS);

                return ui.qm.menu_move_sound;
            }
            return ui.qm.menu_buzz_sound;
        }

        K_KP_UPARROW | K_UPARROW => {
            if (*l).curvalue == 0 {
                return ui.qm.menu_buzz_sound;
            }

            (*l).oldvalue = (*l).curvalue;
            (*l).curvalue -= 1;

            if (*l).curvalue < (*l).top {
                if (*l).columns == 1 {
                    (*l).top -= 1;
                } else {
                    (*l).top -= (*l).height;
                }
            }

            callback(ui, &mut (*l).generic, QM_GOTFOCUS);

            return ui.qm.menu_move_sound;
        }

        K_KP_DOWNARROW | K_DOWNARROW => {
            if (*l).curvalue == (*l).numitems - 1 {
                return ui.qm.menu_buzz_sound;
            }

            (*l).oldvalue = (*l).curvalue;
            (*l).curvalue += 1;

            if (*l).curvalue >= (*l).top + (*l).columns * (*l).height {
                if (*l).columns == 1 {
                    (*l).top += 1;
                } else {
                    (*l).top += (*l).height;
                }
            }

            callback(ui, &mut (*l).generic, QM_GOTFOCUS);

            return ui.qm.menu_move_sound;
        }

        K_KP_LEFTARROW | K_LEFTARROW => {
            if (*l).columns == 1 {
                return ui.qm.menu_null_sound;
            }

            if (*l).curvalue < (*l).height {
                return ui.qm.menu_buzz_sound;
            }

            (*l).oldvalue = (*l).curvalue;
            (*l).curvalue -= (*l).height;

            if (*l).curvalue < (*l).top {
                (*l).top -= (*l).height;
            }

            callback(ui, &mut (*l).generic, QM_GOTFOCUS);

            return ui.qm.menu_move_sound;
        }

        K_KP_RIGHTARROW | K_RIGHTARROW => {
            if (*l).columns == 1 {
                return ui.qm.menu_null_sound;
            }

            c = (*l).curvalue + (*l).height;

            if c >= (*l).numitems {
                return ui.qm.menu_buzz_sound;
            }

            (*l).oldvalue = (*l).curvalue;
            (*l).curvalue = c;

            if (*l).curvalue > (*l).top + (*l).columns * (*l).height - 1 {
                (*l).top += (*l).height;
            }

            callback(ui, &mut (*l).generic, QM_GOTFOCUS);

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
    let mut i: c_int = 1;
    while i <= (*l).numitems {
        j = ((*l).curvalue + i) % (*l).numitems;
        c = **(*l).itemnames.add(j as usize) as c_int;
        if Q_isupper(c) != 0 {
            c -= b'A' as c_int - b'a' as c_int;
        }

        if c == key {
            // set current item, mimic windows listbox scroll behavior
            if j < (*l).top {
                // behind top most item, set this as new top
                (*l).top = j;
            } else if j > (*l).top + (*l).height - 1 {
                // past end of list box, do page down
                (*l).top = (j + 1) - (*l).height;
            }

            if (*l).curvalue != j {
                (*l).oldvalue = (*l).curvalue;
                (*l).curvalue = j;
                callback(ui, &mut (*l).generic, QM_GOTFOCUS);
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
pub unsafe fn ScrollList_Draw(ui: &mut Ui, l: *mut menulist_s) {
    let mut x: c_int;
    let mut u: c_int;
    let mut y: c_int;
    let mut base: c_int;
    let mut color: *mut f32;
    let hasfocus: bool;
    let mut style: c_int;

    hasfocus = (*(*l).generic.parent).cursor == (*l).generic.menuPosition;

    x = (*l).generic.x;
    let mut column: c_int = 0;
    while column < (*l).columns {
        y = (*l).generic.y;
        base = (*l).top + column * (*l).height;
        let mut i = base;
        while i < base + (*l).height {
            if i >= (*l).numitems {
                break;
            }

            if i == (*l).curvalue {
                u = x - 2;
                if (*l).generic.flags & QMF_CENTER_JUSTIFY != 0 {
                    u -= ((*l).width * SMALLCHAR_WIDTH) / 2 + 1;
                }

                UI_FillRect(
                    ui,
                    u as f32,
                    y as f32,
                    ((*l).width * SMALLCHAR_WIDTH) as f32,
                    (SMALLCHAR_HEIGHT + 2) as f32,
                    listbar_color.as_ptr(),
                );
                color = text_color_highlight.as_ptr().cast_mut();

                if hasfocus {
                    style = UI_PULSE | UI_LEFT | UI_SMALLFONT;
                } else {
                    style = UI_LEFT | UI_SMALLFONT;
                }
            } else {
                color = text_color_normal.as_ptr().cast_mut();
                style = UI_LEFT | UI_SMALLFONT;
            }
            if (*l).generic.flags & QMF_CENTER_JUSTIFY != 0 {
                style |= UI_CENTER;
            }

            UI_DrawString(ui, x, y, *(*l).itemnames.offset(i as isize), style, color);

            y += SMALLCHAR_HEIGHT;
            i += 1;
        }
        x += ((*l).width + (*l).seperation) * SMALLCHAR_WIDTH;
        column += 1;
    }
}

/*
=================
Menu_AddItem
=================
*/
pub unsafe fn Menu_AddItem(menu: *mut menuframework_s, item: *mut c_void) {
    let itemptr: *mut menucommon_s;

    if (*menu).nitems >= MAX_MENUITEMS {
        trap_Error(c"Menu_AddItem: excessive items");
    }

    (*menu).items[(*menu).nitems as usize] = item;
    let it = (*menu).items[(*menu).nitems as usize] as *mut menucommon_s;
    (*it).parent = menu;
    (*it).menuPosition = (*menu).nitems;
    (*it).flags &= !QMF_HASMOUSEFOCUS;

    // perform any item specific initializations
    itemptr = item as *mut menucommon_s;
    if (*itemptr).flags & QMF_NODEFAULTINIT == 0 {
        match (*itemptr).type_ {
            MTYPE_ACTION => Action_Init(item as *mut menuaction_s),

            MTYPE_FIELD => MenuField_Init(item as *mut menufield_s),

            MTYPE_SPINCONTROL => SpinControl_Init(item as *mut menulist_s),

            MTYPE_RADIOBUTTON => RadioButton_Init(item as *mut menuradiobutton_s),

            MTYPE_SLIDER => Slider_Init(item as *mut menuslider_s),

            MTYPE_BITMAP => Bitmap_Init(item as *mut menubitmap_s),

            MTYPE_TEXT => Text_Init(item as *mut menutext_s),

            MTYPE_SCROLLLIST => ScrollList_Init(item as *mut menulist_s),

            MTYPE_PTEXT => PText_Init(item as *mut menutext_s),

            MTYPE_BTEXT => BText_Init(item as *mut menutext_s),

            _ => trap_Error(cstr_ptr(va!(c!("Menu_Init: unknown type %d"), (*itemptr).type_))),
        }
    }

    (*menu).nitems += 1;
}

/*
=================
Menu_CursorMoved
=================
*/
pub unsafe fn Menu_CursorMoved(ui: &mut Ui, m: *mut menuframework_s) {
    if (*m).cursor_prev == (*m).cursor {
        return;
    }

    if (*m).cursor_prev >= 0 && (*m).cursor_prev < (*m).nitems {
        let it = (*m).items[(*m).cursor_prev as usize];
        if let Some(callback) = (*(it as *mut menucommon_s)).callback {
            callback(ui, it, QM_LOSTFOCUS);
        }
    }

    if (*m).cursor >= 0 && (*m).cursor < (*m).nitems {
        let it = (*m).items[(*m).cursor as usize];
        if let Some(callback) = (*(it as *mut menucommon_s)).callback {
            callback(ui, it, QM_GOTFOCUS);
        }
    }
}

/*
=================
Menu_SetCursor
=================
*/
pub unsafe fn Menu_SetCursor(ui: &mut Ui, m: *mut menuframework_s, cursor: c_int) {
    if (*((*m).items[cursor as usize] as *mut menucommon_s)).flags & (QMF_GRAYED | QMF_INACTIVE) != 0 {
        // cursor can't go there
        return;
    }

    (*m).cursor_prev = (*m).cursor;
    (*m).cursor = cursor;

    Menu_CursorMoved(ui, m);
}

/*
=================
Menu_SetCursorToItem
=================
*/
pub unsafe fn Menu_SetCursorToItem(ui: &mut Ui, m: *mut menuframework_s, ptr: *mut c_void) {
    for i in 0..(*m).nitems {
        if (*m).items[i as usize] == ptr {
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
pub unsafe fn Menu_AdjustCursor(m: *mut menuframework_s, dir: c_int) {
    let mut item: *mut menucommon_s;
    let mut wrapped = false;

    // wrap:
    loop {
        while (*m).cursor >= 0 && (*m).cursor < (*m).nitems {
            item = (*m).items[(*m).cursor as usize] as *mut menucommon_s;
            if (*item).flags & (QMF_GRAYED | QMF_MOUSEONLY | QMF_INACTIVE) != 0 {
                (*m).cursor += dir;
            } else {
                break;
            }
        }

        if dir == 1 {
            if (*m).cursor >= (*m).nitems {
                if (*m).wrapAround != 0 {
                    if wrapped {
                        (*m).cursor = (*m).cursor_prev;
                        return;
                    }
                    (*m).cursor = 0;
                    wrapped = true;
                    continue;
                }
                (*m).cursor = (*m).cursor_prev;
            }
        } else if (*m).cursor < 0 {
            if (*m).wrapAround != 0 {
                if wrapped {
                    (*m).cursor = (*m).cursor_prev;
                    return;
                }
                (*m).cursor = (*m).nitems - 1;
                wrapped = true;
                continue;
            }
            (*m).cursor = (*m).cursor_prev;
        }
        return;
    }
}

/*
=================
Menu_Draw
=================
*/
pub unsafe fn Menu_Draw(ui: &mut Ui, menu: *mut menuframework_s) {
    let mut itemptr: *mut menucommon_s;

    // draw menu
    for i in 0..(*menu).nitems {
        itemptr = (*menu).items[i as usize] as *mut menucommon_s;

        if (*itemptr).flags & QMF_HIDDEN != 0 {
            continue;
        }

        if let Some(ownerdraw) = (*itemptr).ownerdraw {
            // total subclassing, owner draws everything
            ownerdraw(ui, itemptr as *mut c_void);
        } else {
            match (*itemptr).type_ {
                MTYPE_RADIOBUTTON => RadioButton_Draw(ui, itemptr as *mut menuradiobutton_s),

                MTYPE_FIELD => MenuField_Draw(ui, itemptr as *mut menufield_s),

                MTYPE_SLIDER => Slider_Draw(ui, itemptr as *mut menuslider_s),

                MTYPE_SPINCONTROL => SpinControl_Draw(ui, itemptr as *mut menulist_s),

                MTYPE_ACTION => Action_Draw(ui, itemptr as *mut menuaction_s),

                MTYPE_BITMAP => Bitmap_Draw(ui, itemptr as *mut menubitmap_s),

                MTYPE_TEXT => Text_Draw(ui, itemptr as *mut menutext_s),

                MTYPE_SCROLLLIST => ScrollList_Draw(ui, itemptr as *mut menulist_s),

                MTYPE_PTEXT => PText_Draw(ui, itemptr as *mut menutext_s),

                MTYPE_BTEXT => BText_Draw(ui, itemptr as *mut menutext_s),

                _ => trap_Error(cstr_ptr(va!(c!("Menu_Draw: unknown type %d"), (*itemptr).type_))),
            }
        }
        // (#ifndef NDEBUG: the item rectangles when uis.debug)
    }

    itemptr = Menu_ItemAtCursor(menu) as *mut menucommon_s;
    if !itemptr.is_null() {
        if let Some(statusbar) = (*itemptr).statusbar {
            statusbar(ui, itemptr as *mut c_void);
        }
    }
}

/*
=================
Menu_ItemAtCursor
=================
*/
pub unsafe fn Menu_ItemAtCursor(m: *mut menuframework_s) -> *mut c_void {
    if (*m).cursor < 0 || (*m).cursor >= (*m).nitems {
        return null_mut();
    }

    (*m).items[(*m).cursor as usize]
}

/*
=================
Menu_ActivateItem
=================
*/
pub unsafe fn Menu_ActivateItem(ui: &mut Ui, _s: *mut menuframework_s, item: *mut menucommon_s) -> sfxHandle_t {
    if callback(ui, item, QM_ACTIVATED) {
        if (*item).flags & QMF_SILENT == 0 {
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
pub unsafe fn Menu_DefaultKey(ui: &mut Ui, m: *mut menuframework_s, mut key: c_int) -> sfxHandle_t {
    let mut sound: sfxHandle_t = 0;
    let item: *mut menucommon_s;
    let cursor_prev: c_int;

    // menu system keys
    match key as keyNum_t {
        K_MOUSE2 | K_ESCAPE => {
            UI_PopMenu(ui);
            return ui.qm.menu_out_sound;
        }
        _ => {}
    }

    if m.is_null() || (*m).nitems == 0 {
        return 0;
    }

    // route key stimulus to widget
    item = Menu_ItemAtCursor(m) as *mut menucommon_s;
    if !item.is_null() && (*item).flags & (QMF_GRAYED | QMF_INACTIVE) == 0 {
        match (*item).type_ {
            MTYPE_SPINCONTROL => sound = SpinControl_Key(ui, item as *mut menulist_s, key),

            MTYPE_RADIOBUTTON => sound = RadioButton_Key(ui, item as *mut menuradiobutton_s, key),

            MTYPE_SLIDER => sound = Slider_Key(ui, item as *mut menuslider_s, key),

            MTYPE_SCROLLLIST => sound = ScrollList_Key(ui, item as *mut menulist_s, key),

            MTYPE_FIELD => sound = MenuField_Key(ui, item as *mut menufield_s, &mut key),
            _ => {}
        }

        if sound != 0 {
            // key was handled
            return sound;
        }
    }

    // default handling
    match key as keyNum_t {
        // (#ifndef NDEBUG: K_F11 toggles uis.debug, K_F12 takes a screenshot)
        K_KP_UPARROW | K_UPARROW => {
            cursor_prev = (*m).cursor;
            (*m).cursor_prev = (*m).cursor;
            (*m).cursor -= 1;
            Menu_AdjustCursor(m, -1);
            if cursor_prev != (*m).cursor {
                Menu_CursorMoved(ui, m);
                sound = ui.qm.menu_move_sound;
            }
        }

        K_TAB | K_KP_DOWNARROW | K_DOWNARROW => {
            cursor_prev = (*m).cursor;
            (*m).cursor_prev = (*m).cursor;
            (*m).cursor += 1;
            Menu_AdjustCursor(m, 1);
            if cursor_prev != (*m).cursor {
                Menu_CursorMoved(ui, m);
                sound = ui.qm.menu_move_sound;
            }
        }

        K_MOUSE1 | K_MOUSE3 => {
            if !item.is_null()
                && ((*item).flags & QMF_HASMOUSEFOCUS) != 0
                && (*item).flags & (QMF_GRAYED | QMF_INACTIVE) == 0
            {
                return Menu_ActivateItem(ui, m, item);
            }
        }

        K_JOY1 | K_JOY2 | K_JOY3 | K_JOY4 | K_AUX1 | K_AUX2 | K_AUX3 | K_AUX4 | K_AUX5 | K_AUX6 | K_AUX7 | K_AUX8
        | K_AUX9 | K_AUX10 | K_AUX11 | K_AUX12 | K_AUX13 | K_AUX14 | K_AUX15 | K_AUX16 | K_KP_ENTER | K_ENTER => {
            if !item.is_null() && (*item).flags & (QMF_MOUSEONLY | QMF_GRAYED | QMF_INACTIVE) == 0 {
                return Menu_ActivateItem(ui, m, item);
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
    if ui.uis.glconfig.hardwareType == GLHW_RAGEPRO {
        // the blend effect turns to shit with the normal
        ui.uis.menuBackShader = trap_R_RegisterShaderNoMip(c"menubackRagePro");
    } else {
        ui.uis.menuBackShader = trap_R_RegisterShaderNoMip(c"menuback");
    }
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

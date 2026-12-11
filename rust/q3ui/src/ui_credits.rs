//! ui_credits.c: the credits, shown on the way out.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

#[repr(C)]
#[derive(Copy, Clone)]
pub struct creditsmenu_t {
    pub menu: menuframework_s,
}

/*
=================
UI_CreditMenu_Key
=================
*/
fn UI_CreditMenu_Key(_ui: &mut Ui, key: c_int) -> sfxHandle_t {
    if key & K_CHAR_FLAG != 0 {
        return 0;
    }

    trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"quit\n");
    0
}

/*
===============
UI_CreditMenu_Draw
===============
*/
unsafe fn UI_CreditMenu_Draw(ui: &mut Ui) {
    let mut y: c_int;
    // y += k * PROP_HEIGHT * PROP_SMALL_SIZE_SCALE, the product folded
    let adv = |y: c_int, k: f64| c_ftoi(y as f32 + (k * PROP_HEIGHT as f64 * PROP_SMALL_SIZE_SCALE) as f32);
    let mut line = |y: c_int, s: *const c_char| {
        UI_DrawProportionalString(ui, 320, y, s, UI_CENTER | UI_SMALLFONT, color_white.as_ptr().cast_mut())
    };

    y = 12;
    line(y, c!("id Software is:"));

    y = adv(y, 1.42);
    line(y, c!("Programming"));
    y = adv(y, 1.0);
    line(y, c!("John Carmack, Robert A. Duffy, Jim Dose'"));

    y = adv(y, 1.42);
    line(y, c!("Art"));
    y = adv(y, 1.0);
    line(y, c!("Adrian Carmack, Kevin Cloud,"));
    y = adv(y, 1.0);
    line(y, c!("Kenneth Scott, Seneca Menard, Fred Nilsson"));

    y = adv(y, 1.42);
    line(y, c!("Game Designer"));
    y = adv(y, 1.0);
    line(y, c!("Graeme Devine"));

    y = adv(y, 1.42);
    line(y, c!("Level Design"));
    y = adv(y, 1.0);
    line(y, c!("Tim Willits, Christian Antkow, Paul Jaquays"));

    y = adv(y, 1.42);
    line(y, c!("CEO"));
    y = adv(y, 1.0);
    line(y, c!("Todd Hollenshead"));

    y = adv(y, 1.42);
    line(y, c!("Director of Business Development"));
    y = adv(y, 1.0);
    line(y, c!("Marty Stratton"));

    y = adv(y, 1.42);
    line(y, c!("Biz Assist and id Mom"));
    y = adv(y, 1.0);
    line(y, c!("Donna Jackson"));

    y = adv(y, 1.42);
    line(y, c!("Development Assistance"));
    y = adv(y, 1.0);
    line(y, c!("Eric Webb"));

    y = adv(y, 1.35);
    UI_DrawString(
        ui,
        320,
        y,
        c!("To order: 1-800-idgames     www.quake3arena.com     www.idsoftware.com"),
        UI_CENTER | UI_SMALLFONT,
        color_red.as_ptr().cast_mut(),
    );
    y += SMALLCHAR_HEIGHT;
    UI_DrawString(
        ui,
        320,
        y,
        c!("Quake III Arena(c) 1999-2000, Id Software, Inc.  All Rights Reserved"),
        UI_CENTER | UI_SMALLFONT,
        color_red.as_ptr().cast_mut(),
    );
}

/*
===============
UI_CreditMenu
===============
*/
pub unsafe fn UI_CreditMenu(ui: &mut Ui) {
    let mut s_credits_box: Box<creditsmenu_t> = Box::<creditsmenu_t>::new_zeroed().assume_init();
    let s_credits: *mut creditsmenu_t = &mut *s_credits_box;

    (*s_credits).menu.draw = Some(UI_CreditMenu_Draw);
    (*s_credits).menu.key = Some(UI_CreditMenu_Key);
    (*s_credits).menu.fullscreen = qtrue;
    UI_PushMenu(ui, Menu::from(s_credits_box));
}

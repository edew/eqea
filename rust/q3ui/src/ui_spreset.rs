//! ui_spreset.c: the reset game menu (single player). Nothing in q3_ui
//! brings it up.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

const ART_FRAME: *const c_char = c!("menu/art/cut_frame");

const ID_NO: c_int = 100;
const ID_YES: c_int = 101;

#[repr(C)]
#[derive(Copy, Clone)]
struct resetMenu_t {
    menu: menuframework_s,
    no: menutext_s,
    yes: menutext_s,
    slashX: c_int,
}

static mut s_reset: resetMenu_t = unsafe { std::mem::zeroed() };

/*
=================
Reset_MenuEvent
=================
*/
pub unsafe extern "C" fn Reset_MenuEvent(ptr: *mut c_void, event: c_int) {
    if event != QM_ACTIVATED {
        return;
    }

    UI_PopMenu();

    if (*(ptr as *mut menucommon_s)).id == ID_NO {
        return;
    }

    // reset the game, pop the level menu and restart it so it updates
    UI_NewGame();
    trap_Cvar_SetValue(c!("ui_spSelection"), 0.0);
    UI_PopMenu();
    UI_SPLevelMenu();
}

/*
=================
Reset_MenuKey
=================
*/
unsafe extern "C" fn Reset_MenuKey(mut key: c_int) -> sfxHandle_t {
    match key as keyNum_t {
        K_KP_LEFTARROW | K_LEFTARROW | K_KP_RIGHTARROW | K_RIGHTARROW => {
            key = K_TAB as c_int;
        }

        0x6e /* 'n' */ | 0x4e /* 'N' */ => {
            Reset_MenuEvent(addr_of_mut!(s_reset.no) as *mut c_void, QM_ACTIVATED);
        }

        0x79 /* 'y' */ | 0x59 /* 'Y' */ => {
            Reset_MenuEvent(addr_of_mut!(s_reset.yes) as *mut c_void, QM_ACTIVATED);
        }
        _ => {}
    }

    Menu_DefaultKey(addr_of_mut!(s_reset.menu), key)
}

/*
=================
Reset_MenuDraw
=================
*/
unsafe extern "C" fn Reset_MenuDraw() {
    UI_DrawNamedPic(142.0, 118.0, 359.0, 256.0, ART_FRAME);
    UI_DrawProportionalString(320, 194 + 10, c!("RESET GAME?"), UI_CENTER | UI_INVERSE, color_red.as_mut_ptr());
    UI_DrawProportionalString(s_reset.slashX, 265, c!("/"), UI_LEFT | UI_INVERSE, color_red.as_mut_ptr());
    Menu_Draw(addr_of_mut!(s_reset.menu));

    let y = color_yellow.as_mut_ptr();
    UI_DrawProportionalString(SCREEN_WIDTH / 2, 356 + PROP_HEIGHT * 0, c!("WARNING: This resets all of the"), UI_CENTER | UI_SMALLFONT, y);
    UI_DrawProportionalString(SCREEN_WIDTH / 2, 356 + PROP_HEIGHT * 1, c!("single player game variables."), UI_CENTER | UI_SMALLFONT, y);
    UI_DrawProportionalString(SCREEN_WIDTH / 2, 356 + PROP_HEIGHT * 2, c!("Do this only if you want to"), UI_CENTER | UI_SMALLFONT, y);
    UI_DrawProportionalString(SCREEN_WIDTH / 2, 356 + PROP_HEIGHT * 3, c!("start over from the beginning."), UI_CENTER | UI_SMALLFONT, y);
}

/*
=================
Reset_Cache
=================
*/
pub unsafe extern "C" fn Reset_Cache() {
    trap_R_RegisterShaderNoMip(ART_FRAME);
}

/*
=================
UI_ResetMenu
=================
*/
#[no_mangle]
pub unsafe extern "C" fn UI_ResetMenu() {
    let mut cstate: uiClientState_t = std::mem::zeroed();

    // zero set all our globals
    s_reset = std::mem::zeroed();
    let s = &mut *addr_of_mut!(s_reset);

    Reset_Cache();

    let n1 = UI_ProportionalStringWidth(c!("YES/NO"));
    let n2 = UI_ProportionalStringWidth(c!("YES")) + PROP_GAP_WIDTH;
    let n3 = UI_ProportionalStringWidth(c!("/")) + PROP_GAP_WIDTH;
    let l1 = 320 - (n1 / 2);
    let l2 = l1 + n2;
    let l3 = l2 + n3;
    s.slashX = l2;

    s.menu.draw = Some(Reset_MenuDraw);
    s.menu.key = Some(Reset_MenuKey);
    s.menu.wrapAround = qtrue;

    trap_GetClientState(&mut cstate);

    if (cstate.connState as c_int) >= CA_CONNECTED as c_int {
        // float on top of running game
        s.menu.fullscreen = qfalse;
    } else {
        // game not running
        s.menu.fullscreen = qtrue;
    }

    s.yes.generic.type_ = MTYPE_PTEXT;
    s.yes.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    s.yes.generic.callback = Some(Reset_MenuEvent);
    s.yes.generic.id = ID_YES;
    s.yes.generic.x = l1;
    s.yes.generic.y = 264;
    s.yes.string = c!("YES") as *mut c_char;
    s.yes.color = color_red.as_mut_ptr();
    s.yes.style = UI_LEFT;

    s.no.generic.type_ = MTYPE_PTEXT;
    s.no.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    s.no.generic.callback = Some(Reset_MenuEvent);
    s.no.generic.id = ID_NO;
    s.no.generic.x = l3;
    s.no.generic.y = 264;
    s.no.string = c!("NO") as *mut c_char;
    s.no.color = color_red.as_mut_ptr();
    s.no.style = UI_LEFT;

    Menu_AddItem(&mut s.menu, addr_of_mut!(s.yes) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.no) as *mut c_void);

    UI_PushMenu(&mut s.menu);

    Menu_SetCursorToItem(&mut s.menu, addr_of_mut!(s.no) as *mut c_void);
}

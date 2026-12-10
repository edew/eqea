//! ui_specifyserver.c: the specify server menu.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

/*********************************************************************************
    SPECIFY SERVER
*********************************************************************************/

const SPECIFYSERVER_FRAMEL: *const c_char = c!("menu/art/frame2_l");
const SPECIFYSERVER_FRAMER: *const c_char = c!("menu/art/frame1_r");
const SPECIFYSERVER_BACK0: *const c_char = c!("menu/art/back_0");
const SPECIFYSERVER_BACK1: *const c_char = c!("menu/art/back_1");
const SPECIFYSERVER_FIGHT0: *const c_char = c!("menu/art/fight_0");
const SPECIFYSERVER_FIGHT1: *const c_char = c!("menu/art/fight_1");

const ID_SPECIFYSERVERBACK: c_int = 102;
const ID_SPECIFYSERVERGO: c_int = 103;

#[used] // else LLVM may fold it into a lookup table and the C's array is gone
static specifyserver_artlist: Table<[*const c_char; 7]> = Table([
    SPECIFYSERVER_FRAMEL,
    SPECIFYSERVER_FRAMER,
    SPECIFYSERVER_BACK0,
    SPECIFYSERVER_BACK1,
    SPECIFYSERVER_FIGHT0,
    SPECIFYSERVER_FIGHT1,
    null(),
]);

#[repr(C)]
#[derive(Copy, Clone)]
pub struct specifyserver_t {
    pub menu: menuframework_s,
    banner: menutext_s,
    framel: menubitmap_s,
    framer: menubitmap_s,
    domain: menufield_s,
    port: menufield_s,
    go: menubitmap_s,
    back: menubitmap_s,
}


/*
=================
SpecifyServer_Event
=================
*/
unsafe fn SpecifyServer_Event(ui: &mut Ui, ptr: *mut c_void, event: c_int) {
    let s_specifyserver: *mut specifyserver_t = ui.menu::<specifyserver_t>();
    let mut buff = [0 as c_char; 256];

    match (*(ptr as *mut menucommon_s)).id {
        ID_SPECIFYSERVERGO => {
            if event != QM_ACTIVATED {
                return;
            }

            if (*s_specifyserver).domain.field.buffer[0] != 0 {
                strcpy(buff.as_mut_ptr(), (*s_specifyserver).domain.field.buffer.as_ptr());
                if (*s_specifyserver).port.field.buffer[0] != 0 {
                    com_sprintf!(
                        buff.as_mut_ptr().add(strlen(buff.as_ptr())),
                        128,
                        c!(":%s"),
                        (*s_specifyserver).port.field.buffer.as_ptr(),
                    );
                }
                trap_Cmd_ExecuteText(EXEC_APPEND as c_int, cstr_ptr(va!(c!("connect %s\n"), buff.as_ptr())));
            }
        }

        ID_SPECIFYSERVERBACK => {
            if event != QM_ACTIVATED {
                return;
            }

            UI_PopMenu(ui);
        }
        _ => {}
    }
}

/*
=================
SpecifyServer_MenuInit
=================
*/
pub unsafe fn SpecifyServer_MenuInit() -> Box<specifyserver_t> {
    // zero set all our globals
    let mut s_specifyserver_box: Box<specifyserver_t> = Box::<specifyserver_t>::new_zeroed().assume_init();
    let s_specifyserver: *mut specifyserver_t = &mut *s_specifyserver_box;

    SpecifyServer_Cache();

    let m = &mut (*s_specifyserver);
    m.menu.wrapAround = qtrue;
    m.menu.fullscreen = qtrue;

    m.banner.generic.type_ = MTYPE_BTEXT;
    m.banner.generic.x = 320;
    m.banner.generic.y = 16;
    m.banner.string = c!("SPECIFY SERVER") as *mut c_char;
    m.banner.color = color_white.as_ptr().cast_mut();
    m.banner.style = UI_CENTER;

    m.framel.generic.type_ = MTYPE_BITMAP;
    m.framel.generic.name = SPECIFYSERVER_FRAMEL;
    m.framel.generic.flags = QMF_INACTIVE;
    m.framel.generic.x = 0;
    m.framel.generic.y = 78;
    m.framel.width = 256;
    m.framel.height = 329;

    m.framer.generic.type_ = MTYPE_BITMAP;
    m.framer.generic.name = SPECIFYSERVER_FRAMER;
    m.framer.generic.flags = QMF_INACTIVE;
    m.framer.generic.x = 376;
    m.framer.generic.y = 76;
    m.framer.width = 256;
    m.framer.height = 334;

    m.domain.generic.type_ = MTYPE_FIELD;
    m.domain.generic.name = c!("Address:");
    m.domain.generic.flags = QMF_PULSEIFFOCUS | QMF_SMALLFONT;
    m.domain.generic.x = 206;
    m.domain.generic.y = 220;
    m.domain.field.widthInChars = 38;
    m.domain.field.maxchars = 80;

    m.port.generic.type_ = MTYPE_FIELD;
    m.port.generic.name = c!("Port:");
    m.port.generic.flags = QMF_PULSEIFFOCUS | QMF_SMALLFONT | QMF_NUMBERSONLY;
    m.port.generic.x = 206;
    m.port.generic.y = 250;
    m.port.field.widthInChars = 6;
    m.port.field.maxchars = 5;

    m.go.generic.type_ = MTYPE_BITMAP;
    m.go.generic.name = SPECIFYSERVER_FIGHT0;
    m.go.generic.flags = QMF_RIGHT_JUSTIFY | QMF_PULSEIFFOCUS;
    m.go.generic.callback = Some(SpecifyServer_Event);
    m.go.generic.id = ID_SPECIFYSERVERGO;
    m.go.generic.x = 640;
    m.go.generic.y = 480 - 64;
    m.go.width = 128;
    m.go.height = 64;
    m.go.focuspic = SPECIFYSERVER_FIGHT1 as *mut c_char;

    m.back.generic.type_ = MTYPE_BITMAP;
    m.back.generic.name = SPECIFYSERVER_BACK0;
    m.back.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    m.back.generic.callback = Some(SpecifyServer_Event);
    m.back.generic.id = ID_SPECIFYSERVERBACK;
    m.back.generic.x = 0;
    m.back.generic.y = 480 - 64;
    m.back.width = 128;
    m.back.height = 64;
    m.back.focuspic = SPECIFYSERVER_BACK1 as *mut c_char;

    Menu_AddItem(&mut m.menu, addr_of_mut!(m.banner) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.framel) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.framer) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.domain) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.port) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.go) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.back) as *mut c_void);

    com_sprintf!(m.port.field.buffer.as_mut_ptr(), 6, c!("%i"), 27960);

    s_specifyserver_box
}

/*
=================
SpecifyServer_Cache
=================
*/
pub unsafe fn SpecifyServer_Cache() {
    // touch all our pics
    let mut i = 0;
    while !specifyserver_artlist[i].is_null() {
        trap_R_RegisterShaderNoMip(cstr_ptr(specifyserver_artlist[i]));
        i += 1;
    }
}

/*
=================
UI_SpecifyServerMenu
=================
*/
pub unsafe fn UI_SpecifyServerMenu(ui: &mut Ui) {
    let s_specifyserver_box = SpecifyServer_MenuInit();
    UI_PushMenu(ui, Menu::from(s_specifyserver_box));
}
